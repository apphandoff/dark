use crate::desktop::{Pixel, Scene};
use std::{cmp::Reverse, collections::BinaryHeap};

type Point = [i32; 2];

pub struct Band {
    color: [u8; 3],
    span: i32,
    reference: Vec<Option<(Point, i32)>>,
}

impl Band {
    pub fn read(scene: &Scene, line: &[Point]) -> Option<Self> {
        let mut band = Self::fit(scene, line)?;
        band.reference = (0..line.len())
            .map(|i| band.section(scene, line, i))
            .collect();
        Some(band)
    }
    fn fit(scene: &Scene, line: &[Point]) -> Option<Self> {
        if line.len() < 5 || line.iter().any(|p| !scene.area.contains(p[0], p[1])) {
            return None;
        }
        let color = std::array::from_fn(|i| {
            let mut values: Vec<_> = line
                .iter()
                .filter_map(|p| scene.sample(p[0], p[1]).map(|v| v[i]))
                .collect();
            values.sort_unstable();
            values[values.len() / 2]
        });
        let band = Self {
            color,
            span: ((scene.area.w.max(scene.area.h) + 639) / 640).max(2) * 32,
            reference: Vec::new(),
        };
        let matching = line.iter().filter(|p| band.inside(scene, **p)).count();
        (matching * 2 >= line.len()).then_some(band)
    }
    fn inside(&self, scene: &Scene, p: Point) -> bool {
        scene.sample(p[0], p[1]).is_some_and(|v| {
            (0..3)
                .map(|i| v[i].abs_diff(self.color[i]) as i32)
                .sum::<i32>()
                < 32
        })
    }
    pub fn center(&self, scene: &Scene, line: &[Point], i: usize) -> Point {
        let p = line[i];
        if i == 0 || i + 1 == line.len() || line.len() != self.reference.len() {
            return p;
        }
        let shift = |j| {
            let (old, width) = self.reference[j]?;
            let (new, size) = self.section(scene, line, j)?;
            if width.min(size) * 3 < width.max(size) * 2
                || (old[0] - new[0]).abs().max((old[1] - new[1]).abs()) * 2 > width
            {
                return None;
            }
            Some([new[0] - old[0], new[1] - old[1]])
        };
        let Some(delta) = shift(i) else {
            return p;
        };
        if delta == [0, 0] {
            return p;
        }
        let a = shift(i - 1).unwrap_or_default();
        let b = shift(i + 1).unwrap_or_default();
        let next = std::array::from_fn(|k| p[k] + delta[k].clamp(a[k].min(b[k]), a[k].max(b[k])));
        if scene.area.contains(next[0], next[1]) {
            next
        } else {
            p
        }
    }
    fn section(&self, scene: &Scene, line: &[Point], i: usize) -> Option<(Point, i32)> {
        let p = line[i];
        if i + 1 == line.len() {
            return None;
        }
        let prev = line[i.saturating_sub(2)];
        let next = line[(i + 2).min(line.len() - 1)];
        let dx = (next[0] - prev[0]) as f64;
        let dy = (next[1] - prev[1]) as f64;
        let len = dx.hypot(dy);
        if len < 1. {
            return None;
        }
        let point = |k: i32| {
            [
                p[0] - (dy * k as f64 / len).round() as i32,
                p[1] + (dx * k as f64 / len).round() as i32,
            ]
        };
        let mut hits = (-self.span..=self.span)
            .filter(|&k| self.inside(scene, point(k)))
            .peekable();
        let mut center = None;
        while let Some(left) = hits.next() {
            let mut right = left;
            let mut count = 1;
            while let Some(&next) = hits.peek() {
                if next - right > self.span / 8 {
                    break;
                }
                right = next;
                count += 1;
                hits.next();
            }
            let width = right - left + 1;
            if left <= -self.span || right >= self.span || count < 6 || count * 3 < width * 2 {
                continue;
            }
            if center.is_some() {
                return None;
            }
            center = Some((point((left + right) / 2), width));
        }
        center
    }
}

fn vote(pixels: &[Pixel], scores: &mut [u32], w: i32, dx: i32, dy: i32) {
    let diff = |a: Pixel, b: Pixel| std::array::from_fn::<_, 3, _>(|k| a[k] as i32 - b[k] as i32);
    let strength = |a: [i32; 3], b: [i32; 3]| {
        a.into_iter()
            .zip(b)
            .filter(|(x, y)| x.signum() == y.signum())
            .map(|(x, y)| x.abs().min(y.abs()))
            .sum::<i32>()
    };
    let mut previous_edge = vec![-1; pixels.len()];
    let dir = dx + w * dy;
    for j in w * dy..pixels.len() as i32 {
        if !(0..w).contains(&(j % w - dx)) {
            continue;
        }
        let prev = (j - dir) as usize;
        let outer = pixels[j as usize];
        let leaving = diff(pixels[prev], outer);
        let change = leaving.iter().map(|n| n.abs()).sum::<i32>();
        let mut p = previous_edge[prev];
        previous_edge[j as usize] = if change >= 30 { prev as i32 } else { p };
        if change < 24 {
            continue;
        }
        while p >= 0 && j - p <= 48 * dir {
            let i = p;
            p = previous_edge[i as usize];
            let at = |k: i32| pixels[(i + k * dir) as usize];
            let entering = diff(at(1), at(0));
            if strength(entering, leaving) < 24 {
                continue;
            }
            let end = (j - i) / dir;
            let middle = at(end / 2);
            let contrast = strength(diff(middle, at(0)), diff(middle, outer));
            if contrast < 24 {
                continue;
            }
            let score = contrast.min(96) as u32 * end.min(12) as u32;
            for k in [end / 2, (end + 1) / 2] {
                let v = &mut scores[(i + k * dir) as usize];
                *v = (*v).max(score);
            }
        }
    }
}

pub fn trace(scene: &Scene, from: Point, to: Point, hints: &[Point]) -> Option<Vec<Point>> {
    let a = scene.area;
    if !a.contains(from[0], from[1]) || !a.contains(to[0], to[1]) {
        return None;
    }
    let step = ((a.w.max(a.h) + 639) / 640).max(2);
    let (w, h) = ((a.w - 1) / step + 1, (a.h - 1) / step + 1);
    let n = (w * h) as usize;
    let index = |[x, y]: Point| (((y - a.y) / step) * w + (x - a.x) / step) as usize;
    let xy = |i: usize| [a.x + (i as i32 % w) * step, a.y + (i as i32 / w) * step];
    let (src, dst) = (index(from), index(to));
    let pixels: Vec<_> = (0..n)
        .map(|i| {
            let [x, y] = xy(i);
            scene.pixels[((y - a.y) * a.w + x - a.x) as usize]
        })
        .collect();
    let mut evidence = vec![0; n];
    for (dx, dy) in [(1, 0), (0, 1), (-1, 1), (1, 1)] {
        vote(&pixels, &mut evidence, w, dx, dy);
    }
    let mut parent = vec![usize::MAX; n];
    for &[u, v] in hints {
        let (x, y) = ((u - a.x) / step, (v - a.y) / step);
        for j in (y - 24).max(0)..=(y + 24).min(h - 1) {
            for i in (x - 24).max(0)..=(x + 24).min(w - 1) {
                let support = &mut evidence[(j * w + i) as usize];
                let proximity = (24 - (x - i).abs().max((y - j).abs())) as u32;
                *support += (*support).min(1152) * proximity / 48;
            }
        }
    }
    let mut cost = vec![u32::MAX; n];
    let mut queue = BinaryHeap::from([Reverse((0u32, src))]);
    cost[src] = 0;
    while let Some(Reverse((price, i))) = queue.pop() {
        if i == dst {
            break;
        }
        if price != cost[i] {
            continue;
        }
        let (x, y) = (i as i32 % w, i as i32 / w);
        for dy in -1..=1 {
            for dx in -1..=1 {
                if !(0..w).contains(&(x + dx)) || !(0..h).contains(&(y + dy)) {
                    continue;
                }
                let j = (i as i32 + dy * w + dx) as usize;
                let length = if dx * dy == 0 { 10 } else { 14 };
                let next = price + length * (1 + 5760 / (evidence[j] + 60));
                if next < cost[j] {
                    cost[j] = next;
                    parent[j] = i;
                    queue.push(Reverse((next, j)));
                }
            }
        }
    }
    let mut i = dst;
    let mut line = Vec::new();
    let mut supported = 0;
    while i != src {
        if i == usize::MAX {
            return None;
        }
        supported += usize::from(evidence[i] >= 60);
        line.push(xy(i));
        i = parent[i];
    }
    if line.len() < 12 || supported * 2 < line.len() {
        return None;
    }
    line.reverse();
    let mut points = Vec::new();
    for run in line.windows(9).step_by(6) {
        points.push(std::array::from_fn(|k| {
            run.iter().map(|p| p[k]).sum::<i32>() / run.len() as i32
        }));
    }
    points.push(to);
    if let Some(band) = Band::fit(scene, &points) {
        for _ in 0..3 {
            let refined: Vec<_> = (0..points.len())
                .map(|i| band.section(scene, &points, i).map_or(points[i], |s| s.0))
                .collect();
            let last = points.len() - 1;
            for i in 0..last {
                let prev = if i == 0 { from } else { refined[i - 1] };
                points[i] = std::array::from_fn(|k| {
                    (prev[k] + 2 * refined[i][k] + refined[i + 1][k] + 2).div_euclid(4)
                });
            }
        }
    }
    Some(points)
}

#[cfg(test)]
#[test]
fn steer_by_change_in_the_visible_band() {
    let area = crate::desktop::Area {
        x: -80,
        y: -90,
        w: 160,
        h: 180,
    };
    let scene = |offset: i32, twin: bool, local: bool| {
        let mut s = Scene {
            area,
            pixels: vec![[40; 4]; (area.w * area.h) as usize],
        };
        for y in area.y..area.y + area.h {
            for x in area.x..area.x + area.w {
                let dy = if local && x.abs() > 4 { 0 } else { offset };
                let width = 9 + x.abs() / 16;
                if (y - dy).abs() <= width || twin && (y - 38).abs() <= width {
                    s.pixels[((y - area.y) * area.w + x - area.x) as usize] = [175; 4];
                }
            }
        }
        s
    };
    let mut line: Vec<_> = (-4..=4).map(|i| [16 * i, 2]).collect();
    for _ in 0..2 {
        let reference = scene(0, false, false);
        let band = Band::read(&reference, &line).unwrap();
        assert_eq!(band.center(&reference, &line, 4), line[4]);
        assert_eq!(band.center(&scene(5, false, false), &line, 4), [0, 7]);
        assert_eq!(band.center(&scene(5, true, false), &line, 4), line[4]);
        assert_eq!(band.center(&scene(5, false, true), &line, 4), line[4]);
        assert_eq!(band.center(&scene(38, false, false), &line, 4), line[4]);
        assert_eq!(band.center(&scene(5, false, false), &line, 8), line[8]);
        line.reverse();
    }
}

#[cfg(test)]
#[test]
fn center_of_a_curved_stroke() {
    let area = crate::desktop::Area {
        x: 0,
        y: 0,
        w: 480,
        h: 240,
    };
    let mid = |x: i32| 120 + (60. * (x as f64 / 60.).sin()).round() as i32;
    let mut s = Scene {
        area,
        pixels: vec![[40; 4]; (area.w * area.h) as usize],
    };
    let endpoints = ([24, mid(24)], [450, mid(450)]);
    assert!(trace(&s, endpoints.0, endpoints.1, &[]).is_none());
    for y in 0..area.h {
        for x in 0..area.w {
            if (y - mid(x)).abs() < 16 {
                s.pixels[(y * area.w + x) as usize] = [210; 4];
            }
        }
    }
    for border in [false, true] {
        if border {
            for y in 0..area.h {
                for x in 0..area.w {
                    let d = (y - mid(x)).abs();
                    if d <= 16 {
                        s.pixels[(y * area.w + x) as usize] =
                            if d == 16 { [255; 4] } else { [80; 4] };
                    }
                }
            }
        }
        let route = trace(&s, endpoints.0, endpoints.1, &[[250, 94]]).unwrap();
        assert_eq!(route.last(), Some(&endpoints.1));
        assert!(route.iter().all(|[x, y]| (y - mid(*x)).abs() < 6));
        let reverse = trace(&s, endpoints.1, endpoints.0, &[]).unwrap();
        assert_eq!(reverse.last(), Some(&endpoints.0));
        assert!(reverse.iter().all(|[x, y]| (y - mid(*x)).abs() < 6));
    }
}
