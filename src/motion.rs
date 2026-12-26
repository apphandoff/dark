use crate::desktop::{Area, Owner, Scene};
use anyhow::{Context, Result, ensure};
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};
use tokio::time::Instant;

type Point = [i32; 2];

fn distance(a: Point, b: Point) -> f64 {
    f64::from(a[0] - b[0]).hypot(f64::from(a[1] - b[1]))
}

#[derive(Clone, Copy, Debug)]
struct Feature {
    id: u64,
    point: Point,
    radius: i32,
    contrast: i32,
    color: [i32; 3],
    core: [i32; 3],
    velocity: [f64; 2],
    samples: u32,
    travel: f64,
}

impl Feature {
    fn moving(&self) -> bool {
        self.travel >= 2. * f64::from(self.radius)
            && self.velocity[0].hypot(self.velocity[1]) > 0.05
    }
}

#[derive(Clone, Default)]
pub struct Features(Vec<Feature>, Vec<(Feature, f64)>);

impl Features {
    fn detect(scene: &Scene) -> Self {
        let area = scene.area;
        let scale = if area.w * area.h > 3000000 { 4 } else { 2 };
        let w = (area.w / scale) as usize;
        let h = (area.h / scale) as usize;
        if w < 64 || h < 64 {
            return Self::default();
        }
        let mut sum = vec![0i32; (w + 1) * (h + 1)];
        let pitch = w + 1;
        for y in 0..h {
            let row = &scene.pixels[y * scale as usize * area.w as usize..];
            let mut run = 0;
            for x in 0..w {
                let [b, g, r, _] = row[x * scale as usize];
                run += (b as i32 + 2 * g as i32 + r as i32) / 4;
                sum[(y + 1) * pitch + x + 1] = sum[y * pitch + x + 1] + run;
            }
        }
        let mean = |i: usize, r: usize| {
            let edge = r * pitch;
            (sum[i - edge - r] + sum[i + edge + r] - sum[i - edge + r] - sum[i + edge - r])
                / (4 * r * r) as i32
        };
        let mut peaks = Vec::new();
        for r in [3usize, 5, 8, 13] {
            let outer = 2 * r;
            let stride = (r / 2).max(2);
            for y in (outer..h - outer).step_by(stride) {
                for x in (outer..w - outer).step_by(stride) {
                    let i = y * pitch + x;
                    let inner = mean(i, r);
                    let delta = inner - mean(i, outer);
                    if delta.abs() < 30 {
                        continue;
                    }
                    let around = [i - r, i + r, i - r * pitch, i + r * pitch];
                    if around
                        .iter()
                        .any(|&j| (inner - mean(j, r)) * delta.signum() < 4)
                    {
                        continue;
                    }
                    peaks.push((delta.abs(), x, y, r, inner, delta));
                }
            }
        }
        peaks.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        let mut found = Vec::<Feature>::new();
        for (_, x, y, r, inner, delta) in peaks.into_iter().take(1024) {
            let seed = [area.x + x as i32 * scale, area.y + y as i32 * scale];
            let radius = r as i32 * scale;
            if found
                .iter()
                .any(|f| distance(f.point, seed) < f64::from(f.radius + radius))
            {
                continue;
            }
            let mut mass = 0;
            let mut moment = [0; 2];
            let mut color = [0; 3];
            let side = radius * 3 / 2;
            let baseline = inner - delta;
            for j in (-side..=side).step_by(2) {
                let index = ((seed[1] - area.y + j) * area.w + seed[0] - area.x) as usize;
                for i in (-side..=side).step_by(2) {
                    let p = scene.pixels[index.wrapping_add_signed(i as isize)];
                    let lum = (p[0] as i32 + 2 * p[1] as i32 + p[2] as i32) / 4;
                    let weight = ((lum - baseline) * delta.signum()).clamp(0, delta.abs());
                    mass += weight;
                    moment[0] += weight * i;
                    moment[1] += weight * j;
                    for c in 0..3 {
                        color[c] += weight * p[c] as i32;
                    }
                }
            }
            if mass == 0 {
                continue;
            }
            let point =
                std::array::from_fn(|i| seed[i] + (moment[i] as f64 / mass as f64).round() as i32);
            let mut core = [0; 3];
            for dy in -3..=3 {
                for dx in -3..=3 {
                    if let Some(p) = scene.sample(point[0] + dx * scale, point[1] + dy * scale) {
                        for c in 0..3 {
                            core[c] += p[c] as i32;
                        }
                    }
                }
            }
            found.push(Feature {
                id: 0,
                point,
                radius,
                contrast: delta,
                color: color.map(|v| v / mass),
                core: core.map(|v| v / 49),
                velocity: [0.; 2],
                samples: 1,
                travel: 0.,
            });
            if found.len() == 128 {
                break;
            }
        }
        Self(found, Vec::new())
    }

    fn associate(&mut self, old: &Self, dt: f64, next: &mut u64) {
        let history: Vec<_> = old
            .0
            .iter()
            .map(|f| (f, 0.))
            .chain(old.1.iter().map(|(f, gap)| (f, *gap)))
            .collect();
        let mut pairs = Vec::new();
        if dt > 0. && dt < 180. {
            for (i, &(a, gap)) in history.iter().enumerate() {
                let dt = dt + gap;
                if gap > 0. && dt > 80. {
                    continue;
                }
                let expect =
                    std::array::from_fn(|k| a.point[k] + (dt * a.velocity[k]).round() as i32);
                for (j, b) in self.0.iter().enumerate() {
                    if a.contrast.signum() != b.contrast.signum()
                        || a.radius.max(b.radius) > 2 * a.radius.min(b.radius)
                    {
                        continue;
                    }
                    let d = distance(expect, b.point);
                    let limit = if gap > 0. {
                        2. * f64::from(a.radius)
                    } else {
                        f64::from(a.radius) + dt
                    };
                    if d > limit {
                        continue;
                    }
                    let (ca, cb) = if a.radius == b.radius {
                        (a.color, b.color)
                    } else {
                        (a.core, b.core)
                    };
                    let color: i32 = (0..3).map(|i| (ca[i] - cb[i]).abs()).sum();
                    if color > 140 {
                        continue;
                    }
                    pairs.push((
                        (d * 8.) as i32 + color + 3 * (a.radius - b.radius).abs(),
                        i,
                        j,
                    ));
                }
            }
        }
        let mut src = vec![(i32::MAX, i32::MAX); history.len()];
        let mut dst = vec![(i32::MAX, i32::MAX); self.0.len()];
        let mut visible = vec![false; self.0.len()];
        for &(cost, i, j) in &pairs {
            if i < old.0.len() {
                visible[j] = true;
            } else if visible[j] {
                src[i] = (0, 0);
                continue;
            }
            for v in [&mut src[i], &mut dst[j]] {
                *v = (v.0.min(cost), v.1.min(v.0.max(cost)));
            }
        }
        for (cost, i, j) in pairs {
            if [src[i], dst[j]]
                .iter()
                .any(|&(best, second)| cost != best || second - best < 28)
            {
                continue;
            }
            let (a, gap) = history[i];
            let dt = dt + gap;
            let b = &mut self.0[j];
            if gap > 0.
                && (src[i].1 != i32::MAX
                    || dst[j].1 != i32::MAX
                    || cost > 8 * a.radius.min(b.radius) + 48)
            {
                continue;
            }
            b.id = a.id;
            b.samples = a.samples + 1;
            let delta = distance(a.point, b.point);
            b.travel = a.travel + delta;
            let alpha = if a.samples == 1 { 1. } else { dt / (dt + 24.) };
            b.velocity = std::array::from_fn(|k| {
                let v = f64::from(b.point[k] - a.point[k]) / dt;
                a.velocity[k] + alpha * (v - a.velocity[k])
            });
        }
        if dt > 0. {
            for ((a, gap), (cost, _)) in history.into_iter().zip(src) {
                if cost == i32::MAX && a.samples >= 3 && gap + dt < 80. && self.1.len() < 128 {
                    self.1.push((*a, gap + dt));
                }
            }
        }
        for f in &mut self.0 {
            if f.id == 0 {
                *next += 1;
                f.id = *next;
            }
        }
    }

    fn by_id(&self, id: u64) -> Option<&Feature> {
        self.0.iter().find(|f| f.id == id)
    }
}

#[derive(Clone)]
pub struct Observation {
    pub at: Instant,
    pub image: Arc<Scene>,
    pub features: Arc<Features>,
}

#[derive(Default)]
struct Tape {
    owner: Option<Owner>,
    latest: Option<Observation>,
}

pub struct Grip {
    at: Instant,
    last: Instant,
    samples: usize,
    min_similar: usize,
    peak: Option<(f64, Point)>,
    motion: Arc<Motion>,
    area: Area,
    owner: Option<Owner>,
    point: Point,
    patch: Scene,
    feature: Option<Feature>,
    observed: Option<Point>,
    previous: Option<(Instant, Point)>,
    tip: Point,
    confirmed: bool,
    trail: std::collections::VecDeque<(Instant, Point)>,
    lag: Duration,
    pub waited: Duration,
    pub waits: usize,
}

impl Grip {
    pub fn record(&mut self, at: Instant, point: Point) {
        while self.trail.len() >= 96
            || self
                .trail
                .front()
                .is_some_and(|(t, _)| at.saturating_duration_since(*t) > Duration::from_millis(230))
        {
            self.trail.pop_front();
        }
        self.trail.push_back((at, point));
    }
    fn follows(&self, grab: Point) -> bool {
        self.confirmed
            && self.last.elapsed() < Duration::from_millis(50)
            && self.trail.iter().rev().any(|&(at, p)| {
                at <= self.last
                    && self.last - at <= self.lag
                    && distance(grab, p) <= self.pilot() * 1.5
            })
    }
    fn similar(&self, scene: &Scene) -> usize {
        let a = self.patch.area;
        let mut n = 0;
        for (i, p) in self.patch.pixels.iter().enumerate() {
            let x = a.x + i as i32 % a.w;
            let y = a.y + i as i32 / a.w;
            if scene
                .sample(x, y)
                .is_some_and(|q| (0..3).all(|j| p[j].abs_diff(q[j]) <= 24))
            {
                n += 1;
            }
        }
        100 * n / self.patch.pixels.len().max(1)
    }
    fn reacquire(&self, obs: &Observation, f: Feature) -> Option<u64> {
        let expected = std::array::from_fn(|i| f.point[i] + self.tip[i] - self.point[i]);
        let mut found = None;
        for candidate in &obs.features.0 {
            if candidate.contrast.signum() != f.contrast.signum()
                || (distance(candidate.point, expected) > self.pilot() * 4.
                    && !self.follows(std::array::from_fn(|i| {
                        self.point[i] + candidate.point[i] - f.point[i]
                    })))
                || f.radius.max(candidate.radius) > 2 * f.radius.min(candidate.radius)
            {
                continue;
            }
            let [dx, dy] = std::array::from_fn(|i| candidate.point[i] - f.point[i]);
            let a = self.patch.area;
            let mut compared = 0;
            let mut similar = 0;
            for y in (a.y..a.y + a.h).step_by(3) {
                for x in (a.x..a.x + a.w).step_by(3) {
                    let p = self.patch.sample(x, y)?;
                    let q = obs.image.sample(x + dx, y + dy)?;
                    compared += 1;
                    if (0..3).all(|i| p[i].abs_diff(q[i]) <= 36) {
                        similar += 1;
                    }
                }
            }
            if similar * 4 >= compared * 3 {
                if found.is_some() {
                    return None;
                }
                found = Some(candidate.id);
            }
        }
        found
    }
    pub fn sample(&mut self) {
        let obs = {
            let tape = self.motion.tape.lock().unwrap();
            let Some(obs) = &tape.latest else { return };
            if tape.owner != self.owner || obs.image.area != self.area || obs.at <= self.last {
                return;
            }
            obs.clone()
        };
        self.previous = self.observed.map(|p| (self.last, p));
        self.last = obs.at;
        self.samples += 1;
        self.min_similar = self.min_similar.min(self.similar(&obs.image));
        self.observed = None;
        if let Some(mut f) = self.feature
            && obs.features.by_id(f.id).is_none()
            && let Some(id) = self.reacquire(&obs, f)
        {
            let _ = crate::config::trace(
                "gripReacquired",
                &serde_json::json!({"old":f.id,"current":id,"tip":self.tip}),
            );
            f.id = id;
            self.feature = Some(f);
        }
        if let Some(f) = self.feature
            && let Some(now) = obs.features.by_id(f.id)
        {
            self.observed = Some(std::array::from_fn(|i| {
                self.point[i] + now.point[i] - f.point[i]
            }));
            let d = distance(f.point, now.point);
            if self.peak.is_none_or(|p| d > p.0) {
                self.peak = Some((d, [now.point[0] - f.point[0], now.point[1] - f.point[1]]));
            }
        }
    }
    pub fn pilot(&self) -> f64 {
        self.feature
            .map_or(10., |f| (f.radius as f64 * 0.6).clamp(8., 16.))
    }
    pub fn wait_for_sample(&self, limit: Duration) {
        let tape = self.motion.tape.lock().unwrap();
        let _wait = self
            .motion
            .ready
            .wait_timeout_while(tape, limit, |t| {
                t.owner != self.owner
                    || t.latest
                        .as_ref()
                        .is_none_or(|obs| obs.image.area != self.area || obs.at <= self.last)
            })
            .unwrap();
    }
    pub fn permits(&mut self, tip: Point, settle: bool, after: Instant) -> bool {
        self.tip = tip;
        self.sample();
        let Some(grab) = self.observed else {
            return false;
        };
        if self.last.elapsed() > Duration::from_millis(100) || (settle && self.last <= after) {
            return false;
        }
        let gap = distance(grab, tip);
        let travel = distance(self.point, tip);
        let along = (0..2)
            .map(|i| f64::from(grab[i] - self.point[i]) * f64::from(tip[i] - self.point[i]))
            .sum::<f64>()
            / travel.max(1.);
        if !self.confirmed && along >= 4f64.min(travel * 0.6) && gap <= self.pilot() && travel >= 2.
        {
            self.confirmed = true;
            if let Some(&(sent, _)) = self.trail.front() {
                self.lag = (self.last.saturating_duration_since(sent) + Duration::from_millis(34))
                    .min(Duration::from_millis(180));
            }
            let _ = crate::config::trace(
                "gripEngaged",
                &serde_json::json!({"tip":tip,"grip":grab,"atMs":(self.last-self.at).as_millis()}),
            );
        }
        if !self.confirmed {
            return !settle && travel < self.pilot() && gap <= self.pilot();
        }
        if !settle {
            return gap <= self.pilot() * 3. || self.follows(grab);
        }
        let Some(f) = self.feature else { return false };
        let center = std::array::from_fn(|i| grab[i] + f.point[i] - self.point[i]);
        let snapped = self
            .previous
            .is_some_and(|(at, p)| at > after && distance(p, grab) <= 2.)
            && distance(center, tip) <= f64::from(f.radius)
            && gap <= f64::from(f.radius);
        gap <= self.pilot() * 0.5 || snapped
    }
    pub fn evidence(&self, tip: Point) -> serde_json::Value {
        serde_json::json!({"tip":tip,"grip":self.observed,"radiusPx":self.feature.map(|f|f.radius),"gapPx":self.observed.map(|p|distance(tip,p)),"confirmed":self.confirmed,"samples":self.samples,"frameAgeMs":self.last.elapsed().as_millis(),"evidenceWaitUs":self.waited.as_micros(),"waitedWaypoints":self.waits,"trailWindowMs":self.lag.as_millis()})
    }
    pub fn compare(&self, frame: &crate::Frame) -> serde_json::Value {
        if frame.owner != self.owner || frame.area != self.area || frame.at <= self.at {
            return serde_json::Value::Null;
        }
        let delta = |a: Point, b: Point| [b[0] - a[0], b[1] - a[1]];
        let travel = self.feature.and_then(|f| {
            frame
                .features
                .by_id(f.id)
                .map(|now| delta(f.point, now.point))
        });
        serde_json::json!({
            "cursorDeltaPx":frame.pointer.map(|p|delta(self.point,p)),
            "trackedFeatureDeltaPx":travel,
            "motionFrames":self.samples,
            "peakTrackedFeatureDeltaPx":self.peak.map(|p|p.1),
            "minOriginSimilarityDuringMovePct":(self.samples>0).then_some(self.min_similar),
            "similarPixelsAtOriginPct":self.similar(&frame.image),
            "sampleIntervalMs":(frame.at-self.at).as_millis()
        })
    }
}

struct Probe {
    id: u64,
    start: Instant,
    pressed: Point,
    previous: u64,
}
#[derive(Default)]
struct ResponseTime {
    pending: Vec<Probe>,
    observed: Vec<(u64, u64)>,
    last_input: Option<(Instant, Arc<Scene>, Option<Point>)>,
}
impl ResponseTime {
    fn lead(&self) -> u64 {
        let mut values: Vec<_> = self.observed.iter().map(|p| p.0).collect();
        values.sort_unstable();
        values
            .get(values.len().saturating_sub(1) / 2)
            .copied()
            .unwrap_or(0)
    }
    fn repaint(&self) -> Duration {
        let mut values: Vec<_> = self.observed.iter().map(|p| p.1).collect();
        values.sort_unstable();
        Duration::from_micros(values.get(values.len() / 2).copied().unwrap_or(80_000))
    }
}
#[derive(Default)]
pub struct Motion {
    active: AtomicBool,
    demand: AtomicU64,
    lag_us: AtomicU64,
    response: Mutex<ResponseTime>,
    tape: Mutex<Tape>,
    ready: Condvar,
}

impl Motion {
    #[cfg(test)]
    pub fn publish_test(&self, obs: Observation) {
        self.tape.lock().unwrap().latest = Some(obs);
        self.ready.notify_all();
    }
    pub fn start() -> Arc<Self> {
        let stream = Arc::new(Self::default());
        stream.active(crate::config::scoped());
        let weak = Arc::downgrade(&stream);
        if let Err(e) = thread::Builder::new()
            .name("desktop".into())
            .spawn(move || Self::pump(weak))
        {
            crate::config::log("capture", e);
        }
        stream
    }

    fn pump(weak: std::sync::Weak<Self>) {
        let mut source = None;
        let mut geometry = None;
        let mut last_log = Instant::now();
        let mut published = 0u64;
        let mut age_ms = 0u128;
        let mut next = 0;
        let mut refreshed = Instant::now();
        let mut in_motion = None;
        while let Some(stream) = weak.upgrade() {
            if !stream.active.load(Relaxed) || crate::config::check_scope().is_err() {
                if source.take().is_some() {
                    crate::config::log("capture", "stream released");
                }
                geometry = None;
                *stream.tape.lock().unwrap() = Tape::default();
                drop(stream);
                thread::sleep(Duration::from_millis(40));
                continue;
            }
            let area = crate::config::area();
            if geometry != Some(area) {
                in_motion = None;
                *stream.tape.lock().unwrap() = Tape::default();
                geometry = Some(area);
                source = crate::capture::Stream::open(area)
                    .map_err(|e| {
                        crate::config::log(
                            "capture",
                            format!("Graphics Capture unavailable: {e:#}"),
                        )
                    })
                    .ok();
                if source.is_none() && crate::config::scoped() {
                    return;
                }
                let _ = crate::config::trace(
                    "captureSource",
                    &serde_json::json!({"engine":if source.is_some(){"WGC"}else{"GDI"},"windowOnly":crate::config::scoped(),"size":[area.w,area.h]}),
                );
                published = 0;
                age_ms = 0;
                last_log = Instant::now();
            }
            let owner = Owner::current();
            let begin = Instant::now();
            let result = if let Some(dx) = &mut source {
                dx.next().and_then(|frame| {
                    let stalled = in_motion.is_some_and(|stamp: Instant| stamp.elapsed() >= Duration::from_millis(64));
                    if frame.is_none()
                        && (stream.demand.load(Relaxed) > 0 || stalled)
                        && refreshed.elapsed() >= Duration::from_millis(160)
                    {
                        in_motion = None;
                        dx.refresh().context("Restart inactive capture pool")?;
                        refreshed = Instant::now();
                        let _ = crate::config::trace(
                            "refresh",
                            &serde_json::json!({"windowOnly":crate::config::scoped(),"stalledMotion":stalled}),
                        );
                    }
                    Ok(frame)
                })
            } else {
                Scene::read(area).map(|s| Some((begin, s)))
            };
            match result {
                Ok(frame) if owner == Owner::current() && crate::config::check_scope().is_ok() => {
                    if let Some((stamp, scene)) = frame {
                        let mut features = Features::detect(&scene);
                        let previous = {
                            let tape = stream.tape.lock().unwrap();
                            tape.latest.clone().filter(|_| tape.owner == owner)
                        };
                        if let Some(old) = &previous {
                            features.associate(
                                &old.features,
                                stamp.saturating_duration_since(old.at).as_secs_f64() * 1000.,
                                &mut next,
                            );
                        } else {
                            features.associate(&Features::default(), 0., &mut next);
                        }
                        in_motion = features.0.iter().any(Feature::moving).then_some(stamp);
                        let observation = Observation {
                            at: stamp,
                            image: Arc::new(scene),
                            features: Arc::new(features),
                        };
                        let mut tape = stream.tape.lock().unwrap();
                        if !stream.active.load(Relaxed)
                            || (previous.is_some() && tape.latest.is_none())
                        {
                            continue;
                        }
                        if tape.owner != owner {
                            *stream.response.lock().unwrap() = ResponseTime::default();
                        }
                        tape.owner = owner;
                        let old = tape.latest.replace(observation.clone());
                        drop(tape);
                        stream.ready.notify_all();
                        drop(old);
                        drop(previous);
                        stream.measure(&observation);
                        age_ms += stamp.elapsed().as_millis();
                        published += 1;
                    }
                    if last_log.elapsed() >= Duration::from_secs(1) {
                        let _ = crate::config::trace(
                            "localStream",
                            &serde_json::json!({"published":published,"meanAgeMs":age_ms/u128::from(published.max(1)),"ms":last_log.elapsed().as_millis()}),
                        );
                        last_log = Instant::now();
                        published = 0;
                        age_ms = 0;
                    }
                }
                Ok(_) => {
                    *stream.tape.lock().unwrap() = Tape::default();
                }
                Err(e) => {
                    crate::config::log("capture", format!("Stream interrupted: {e:#}"));
                    source = None;
                    *stream.tape.lock().unwrap() = Tape::default();
                    if crate::config::scoped() {
                        geometry = None;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
            drop(stream);
            if source.is_none() {
                thread::sleep(Duration::from_millis(40).saturating_sub(begin.elapsed()));
            }
        }
    }

    pub fn active(&self, on: bool) {
        self.active.store(on, Relaxed);
        if !on {
            let old = std::mem::take(&mut *self.tape.lock().unwrap());
            *self.response.lock().unwrap() = ResponseTime::default();
            if let Some(obs) = old.latest
                && let Err(e) = crate::config::still("end.png", &obs.image)
            {
                crate::config::log("trace", e);
            }
        }
    }

    pub fn snapshot(
        &self,
        area: Area,
        owner: Option<Owner>,
        after: Instant,
    ) -> Result<Observation> {
        if self.active.load(Relaxed) {
            let lock = self.tape.lock().unwrap();
            let timeout = if !crate::config::scoped() {
                80
            } else if lock.latest.is_none() {
                3000
            } else {
                450
            };
            self.demand.fetch_add(1, Relaxed);
            let (tape, _) = self
                .ready
                .wait_timeout_while(lock, Duration::from_millis(timeout), |t| {
                    t.owner != owner || t.latest.as_ref().is_none_or(|o| o.at < after)
                })
                .unwrap();
            self.demand.fetch_sub(1, Relaxed);
            if tape.owner == owner
                && let Some(o) = &tape.latest
                && o.at >= after
                && o.image.area == area
            {
                return Ok(o.clone());
            }
        }
        ensure!(
            !crate::config::scoped(),
            "No fresh window video. Desktop capture forbidden"
        );
        Ok(Observation {
            at: Instant::now(),
            image: Arc::new(Scene::read(area)?),
            features: Arc::default(),
        })
    }

    pub fn baseline(&self) -> Option<Arc<Scene>> {
        self.tape
            .lock()
            .unwrap()
            .latest
            .as_ref()
            .map(|v| v.image.clone())
    }
    pub fn input_sent(&self, before: Option<Arc<Scene>>, click: Option<Point>) {
        if let Some(image) = before.or_else(|| self.baseline()) {
            self.response.lock().unwrap().last_input = Some((Instant::now(), image, click));
        }
    }
    pub fn feedback(
        &self,
        area: Area,
        owner: Option<Owner>,
        after: Instant,
    ) -> Result<Observation> {
        let (last, delay) = {
            let mut r = self.response.lock().unwrap();
            let delay = if r.pending.is_empty() {
                Duration::ZERO
            } else {
                r.repaint()
            };
            (r.last_input.take(), delay)
        };
        let Some((sent, before, click)) = last else {
            return self.snapshot(area, owner, after);
        };
        let mut obs = self.snapshot(area, owner, sent + delay)?;
        let shifting = |a: &Scene, b: &Scene| {
            if a.area != b.area {
                return false;
            }
            let points = a.pixels.iter().zip(&b.pixels).step_by(211);
            let threshold = points.len() / 32;
            points
                .filter(|(p, q)| (0..3).any(|k| p[k].abs_diff(q[k]) > 36))
                .take(threshold + 1)
                .count()
                > threshold
        };
        let mut moving = shifting(&before, &obs.image);
        let target = click.map_or(area, |p| area.contact_area(p));
        let mut pending =
            !moving && before.area == area && !before.changed_across(&obs.image, target);
        let first_pending = pending;
        let deadline = sent + Duration::from_millis(300);
        while (moving || pending) && Instant::now() < deadline {
            let wait = if pending {
                deadline.saturating_duration_since(Instant::now())
            } else {
                Duration::from_millis(36)
            };
            let lock = self.tape.lock().unwrap();
            let (tape, _) = self
                .ready
                .wait_timeout_while(lock, wait, |t| {
                    t.owner == owner && t.latest.as_ref().is_some_and(|v| v.at <= obs.at)
                })
                .unwrap();
            let Some(next) = tape
                .latest
                .clone()
                .filter(|v| tape.owner == owner && v.image.area == area && v.at > obs.at)
            else {
                break;
            };
            drop(tape);
            moving = shifting(&obs.image, &next.image);
            pending = pending && !moving && !before.changed_across(&next.image, target);
            obs = next;
        }
        let _ = crate::config::trace(
            "repaint",
            &serde_json::json!({"minimumUs":delay.as_micros(),"resultUs":(obs.at-sent).as_micros(),"waitUs":sent.elapsed().as_micros(),"click":click,"firstPending":first_pending,"pending":pending,"shifting":moving}),
        );
        Ok(obs)
    }
    pub fn latest_image(&self, owner: Owner, area: Area) -> Option<Arc<Scene>> {
        let tape = self.tape.lock().unwrap();
        let obs = tape.latest.as_ref()?;
        (tape.owner == Some(owner)
            && obs.image.area == area
            && obs.at.elapsed() < Duration::from_millis(100))
        .then(|| obs.image.clone())
    }

    fn measure(&self, obs: &Observation) {
        let mut samples = Vec::new();
        let mut timing = self.response.lock().unwrap();
        let ResponseTime {
            pending, observed, ..
        } = &mut *timing;
        pending.retain_mut(|probe|{
            if obs.at<probe.start{return true}
            let position=obs.features.by_id(probe.id).map(|f|f.point);
            let after=(obs.at-probe.start).as_micros() as u64;
            if crate::config::scoped(){samples.push(serde_json::json!({"id":probe.id,"afterInputUs":after,"position":position,"pressed":probe.pressed}));}
            if position.is_none()&&probe.previous>0&&after<=120000 && after-probe.previous<45000{
                if observed.len()>=7{observed.remove(0);}
                observed.push((probe.previous,after));
            }
            probe.previous=after;
            position.is_some()&&after<120000
        });
        drop(timing);
        if !samples.is_empty() {
            let _ = crate::config::trace("afterContact", &serde_json::json!(samples));
        }
    }

    pub fn grip(self: &Arc<Self>, point: Point, track: Option<&Track>) -> Option<Grip> {
        let (owner, obs) = {
            let tape = self.tape.lock().unwrap();
            (tape.owner, tape.latest.clone()?)
        };
        let area = obs.image.area;
        if !area.contains(point[0], point[1]) || obs.at.elapsed() > Duration::from_millis(120) {
            return None;
        }
        let feature = track
            .and_then(|t| obs.features.by_id(t.anchor.id))
            .or_else(|| {
                let mut matches = obs
                    .features
                    .0
                    .iter()
                    .filter(|f| distance(f.point, point) <= f64::from(f.radius));
                let first = matches.next()?;
                matches.next().is_none().then_some(first)
            })
            .copied();
        let size = feature.map_or(32, |f| f.radius * 2);
        Some(Grip {
            at: obs.at,
            last: obs.at,
            samples: 0,
            min_similar: 100,
            peak: None,
            motion: self.clone(),
            area,
            owner,
            point,
            feature,
            observed: None,
            previous: None,
            tip: point,
            confirmed: false,
            trail: Default::default(),
            lag: Duration::ZERO,
            waited: Duration::ZERO,
            waits: 0,
            patch: obs.image.crop(area.around(point, size, size)),
        })
    }

    pub fn contact(&self, point: Point) {
        if !crate::config::scoped() {
            return;
        }
        let latest = self.tape.lock().unwrap().latest.clone();
        if let Some(obs) = latest {
            let area = obs.image.area.around(point, 160, 96);
            let crop = obs.image.crop(area);
            let _ = crate::config::contact(
                crop,
                [point[0] - area.x, point[1] - area.y],
                obs.at.elapsed().as_micros(),
            );
        }
    }

    pub fn resolve(
        &self,
        track: Option<&mut Track>,
        view: &crate::Frame,
        point: Point,
        required: bool,
    ) -> Result<Point> {
        if let Some(track) = track {
            return track.advance(self);
        }
        ensure!(!required, "No unique target");
        ensure!(
            !view
                .features
                .0
                .iter()
                .any(|f| f.moving() && distance(point, f.point) <= f64::from(f.radius) * 1.6),
            "Moving target lost"
        );
        Ok(point)
    }
    pub fn bind(&self, view: &crate::Frame, point: Point, center: bool) -> Option<Track> {
        let tape = self.tape.lock().unwrap();
        let now = tape.latest.as_ref()?;
        if tape.owner != view.owner || now.image.area != view.area {
            return None;
        }
        let mut choices = view
            .features
            .0
            .iter()
            .filter(|f| distance(point, f.point) <= f64::from(f.radius) * 1.6);
        let anchor = choices.next().or_else(|| {
            let mut near = view.features.0.iter().filter(|f| {
                let Some(latest) = now.features.by_id(f.id) else {
                    return false;
                };
                let delta = distance(point, f.point);
                delta <= f64::from(f.radius) * 2.5
                    && distance(f.point, latest.point) > f64::from(f.radius)
                    && view
                        .image
                        .sample(point[0], point[1])
                        .zip(view.image.sample(f.point[0], f.point[1]))
                        .is_some_and(|(p, q)| {
                            (0..3).map(|k| p[k].abs_diff(q[k]) as u32).sum::<u32>() < 180
                        })
            });
            let f = near.next()?;
            near.next().is_none().then_some(f)
        })?;
        if choices.next().is_some() {
            return None;
        }
        let found = now.features.by_id(anchor.id)?;
        let moving = distance(anchor.point, found.point) >= f64::from(anchor.radius)
            || (found.travel - anchor.travel >= f64::from(anchor.radius) * 2.
                && found.velocity[0].hypot(found.velocity[1]) > 0.05);
        if !moving
            && (anchor.radius < 10
                || distance(point, anchor.point) > 0.75 * f64::from(anchor.radius)
                || now.at.elapsed() > Duration::from_millis(80))
        {
            return None;
        }
        Some(Track {
            anchor: *anchor,
            latest: *found,
            at: now.at,
            offset: if center && moving {
                [0, 0]
            } else {
                std::array::from_fn(|k| point[k] - anchor.point[k])
            },
            area: view.area,
            owner: view.owner,
            aimed: Instant::now(),
            lead: 0.,
            compensate: center && moving,
            presentation: 0,
        })
    }
}

pub struct Track {
    anchor: Feature,
    latest: Feature,
    area: Area,
    owner: Option<Owner>,
    offset: Point,
    at: Instant,
    aimed: Instant,
    lead: f64,
    compensate: bool,
    presentation: u64,
}

impl Track {
    pub fn relative_speed(&self) -> f64 {
        self.latest.velocity[0].hypot(self.latest.velocity[1]) / f64::from(self.latest.radius)
    }
    pub fn center_grip(&mut self) {
        self.offset = [0, 0];
    }
    fn advance(&mut self, motion: &Motion) -> Result<Point> {
        let tape = motion.tape.lock().unwrap();
        let now = tape.latest.as_ref().context("No motion sample")?;
        ensure!(
            tape.owner == self.owner && now.image.area == self.area,
            "Foreground changed"
        );
        self.latest = *now
            .features
            .by_id(self.anchor.id)
            .context("Track vanished or ambiguous")?;
        self.at = now.at;
        self.aimed = Instant::now();
        self.lead = (self.aimed - self.at).as_secs_f64() * 1000.
            + motion.lag_us.load(Relaxed) as f64 / 1000.;
        ensure!(self.lead < 100., "Stale track");
        if self.compensate {
            self.presentation = motion.response.lock().unwrap().lead();
            self.lead += self.presentation as f64 / 1000.;
        }
        let target = std::array::from_fn(|k| {
            self.latest.point[k]
                + self.offset[k]
                + (self.latest.velocity[k] * self.lead).round() as i32
        });
        ensure!(self.area.contains(target[0], target[1]), "Track left view");
        Ok(target)
    }
    pub fn report(
        &self,
        motion: &Motion,
        from: Point,
        to: Point,
        pressed: std::time::Instant,
    ) -> Result<()> {
        let down = crate::control::LAST_DOWN
            .lock()
            .unwrap()
            .filter(|(t, p)| *t >= pressed && *p == to);
        let lag = down.map(|(at, _)| at.duration_since(self.aimed.into_std()).as_micros() as u64);
        if self.compensate
            && let Some((at, _)) = down
        {
            let mut timing = motion.response.lock().unwrap();
            let at = Instant::from_std(at);
            timing.pending.push(Probe {
                id: self.anchor.id,
                start: at,
                pressed: to,
                previous: 0,
            });
        }
        if let Some(us) = lag {
            let before = motion.lag_us.load(Relaxed);
            motion.lag_us.store(
                if before == 0 {
                    us
                } else {
                    (before * 3 + us) / 4
                },
                Relaxed,
            );
        }
        crate::config::trace(
            "motion",
            &serde_json::json!({
            "id":self.anchor.id,"samples":self.latest.samples-self.anchor.samples,"from":from,"anchor":self.anchor.point,
            "center":self.latest.point,"to":to,"pxPerMs":self.latest.velocity,"leadMs":self.lead,"observedDelayUs":self.presentation,
            "ageMs":(self.aimed-self.at).as_millis(),"aimToInputUs":lag,"route":if crate::config::scoped(){"PostMessage"}else{"hook"},
            "captureToInputUs":down.map(|(at,_)|at.duration_since(self.at.into_std()).as_micros())}),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn tiles(xs: &[i32], border: bool) -> Features {
        let mut scene = Scene {
            area: Area {
                x: 0,
                y: 0,
                w: 160,
                h: 160,
            },
            pixels: vec![[20; 4]; 160 * 160],
        };
        for &x in xs {
            for j in -10..10 {
                for i in -10..10 {
                    let p = &mut scene.pixels[((80 + j) * 160 + x + i) as usize];
                    if (-5..5).contains(&i) && (-5..5).contains(&j) {
                        *p = [230; 4];
                    } else if border {
                        *p = [50, 190, 90, 255];
                    }
                }
            }
        }
        Features::detect(&scene)
    }

    #[test]
    fn scale_change_preserves_visible_identity() {
        let mut next = 0;
        let mut a = tiles(&[80], false);
        a.associate(&Features::default(), 0., &mut next);
        let mut b = tiles(&[84], true);
        assert_ne!(a.0[0].radius, b.0[0].radius);
        assert!(
            (0..3)
                .map(|i| (a.0[0].color[i] - b.0[0].color[i]).abs())
                .sum::<i32>()
                > 140
        );
        b.associate(&a, 16., &mut next);
        assert!(b.by_id(1).is_some());
    }

    #[test]
    fn bridge_only_short_unique_gaps() {
        let mut next = 0;
        let mut scene = Features::default();
        for x in [48, 52, 56] {
            let mut step = tiles(&[x], false);
            step.associate(&scene, 16., &mut next);
            scene = step;
        }
        assert_eq!(scene.by_id(1).unwrap().samples, 3);
        for _ in 0..2 {
            let mut blank = tiles(&[], false);
            blank.associate(&scene, 16., &mut next);
            assert!(blank.by_id(1).is_none());
            scene = blank;
        }
        let mut found = tiles(&[68], false);
        found.associate(&scene, 16., &mut next);
        let tracked = found.by_id(1).unwrap();
        assert_eq!(tracked.samples, 4);
        assert_eq!(tracked.velocity, [0.25, 0.]);
        let mut twins = tiles(&[60, 76], false);
        assert_eq!(twins.0.len(), 2);
        twins.associate(&scene, 16., &mut next);
        assert!(twins.by_id(1).is_none());
        let mut late = tiles(&[84], false);
        late.associate(&scene, 80., &mut next);
        assert!(late.by_id(1).is_none());
    }

    #[test]
    fn missing_twin_cannot_take_a_visible_track() {
        let mut next = 0;
        let mut scene = Features::default();
        for xs in [&[48, 108][..], &[52, 100], &[56, 92]] {
            let mut step = tiles(xs, false);
            step.associate(&scene, 16., &mut next);
            scene = step;
        }
        let active = scene.0.iter().find(|f| f.point[0] > 80).unwrap().id;
        for x in [84, 76, 68] {
            let mut step = tiles(&[x], false);
            step.associate(&scene, 16., &mut next);
            assert!(step.by_id(active).is_some());
            scene = step;
        }
    }

    #[test]
    fn distant_focus_change_does_not_finish_a_click() {
        let area = Area {
            x: -100,
            y: 20,
            w: 400,
            h: 240,
        };
        let click = [50, 140];
        let before = Arc::new(Scene {
            area,
            pixels: vec![[20; 4]; 400 * 240],
        });
        let mut focus = (*before).clone();
        for y in [14, 15, 42, 43] {
            focus.pixels[y * 400 + 12..y * 400 + 388].fill([230; 4]);
        }
        assert!(before.changed_in(&focus));
        assert!(!before.changed_across(&focus, area.contact_area(click)));
        let mut complete = focus.clone();
        for y in 181..195 {
            complete.pixels[y * 400 + 170..y * 400 + 208].fill([230; 4]);
        }
        assert!(before.changed_across(&complete, area.contact_area(click)));
        let motion = Motion::default();
        motion.active(true);
        motion.input_sent(Some(before), Some(click));
        let at = Instant::now();
        motion.publish_test(Observation {
            at,
            image: Arc::new(focus),
            features: Arc::default(),
        });
        let later = Arc::new(complete);
        let result = std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(24));
                motion.publish_test(Observation {
                    at: Instant::now(),
                    image: later.clone(),
                    features: Arc::default(),
                });
            });
            motion.feedback(area, None, at).unwrap()
        });
        assert!(Arc::ptr_eq(&result.image, &later));
        eprintln!(
            "distant_change_to_decision_us={}",
            (result.at - at).as_micros()
        );
    }
    #[test]
    fn accept_the_first_changed_frame_after_input() {
        let area = Area {
            x: 0,
            y: 0,
            w: 240,
            h: 120,
        };
        let before = Arc::new(Scene {
            area,
            pixels: vec![[20; 4]; 28800],
        });
        let mut after = (*before).clone();
        for y in 40..60 {
            after.pixels[240 * y + 84..240 * y + 112].fill([230; 4]);
        }
        let motion = Motion::default();
        motion.active(true);
        let at = Instant::now();
        motion.publish_test(Observation {
            at,
            image: before.clone(),
            features: Arc::default(),
        });
        let pre = motion.baseline();
        let delivered = Arc::new(after);
        motion.publish_test(Observation {
            at,
            image: delivered.clone(),
            features: Arc::default(),
        });
        motion.input_sent(pre, Some([96, 48]));
        let sent = {
            let timing = motion.response.lock().unwrap();
            let (sent, old, _) = timing.last_input.as_ref().unwrap();
            assert!(Arc::ptr_eq(old, &before));
            *sent
        };
        let changed_at = sent + Duration::from_millis(16);
        motion.publish_test(Observation {
            at: changed_at,
            image: delivered.clone(),
            features: Arc::default(),
        });
        let evidence = motion.feedback(area, None, at).unwrap();
        assert_eq!(evidence.at, changed_at);
        assert!(Arc::ptr_eq(&evidence.image, &delivered));
        assert!(motion.response.lock().unwrap().last_input.is_none());
        let no_contact = motion.feedback(area, None, at).unwrap();
        assert_eq!(no_contact.at, changed_at);
        eprintln!(
            "Simulated first changed post-contact frame selected at {} ms",
            (evidence.at - sent).as_millis()
        );
    }
    #[test]
    fn grip_waits_for_object_and_fresh_destination() {
        let motion = Arc::new(Motion::default());
        let area = Area {
            x: 0,
            y: 0,
            w: 260,
            h: 100,
        };
        let start = Instant::now() - Duration::from_millis(75);
        let publish = |ms, positions: &[(u64, i32)]| {
            let mut image = Scene {
                area,
                pixels: vec![[12; 4]; 26000],
            };
            let mut features = Vec::new();
            for &(id, x) in positions {
                for y in 40..60 {
                    for u in x - 10..x + 10 {
                        image.pixels[(y * 260 + u) as usize] = [200; 4];
                    }
                }
                features.push(Feature {
                    id,
                    point: [x, 50],
                    radius: 12,
                    contrast: 120,
                    color: [200; 3],
                    core: [200; 3],
                    velocity: [0.; 2],
                    samples: 1,
                    travel: 0.,
                });
            }
            motion.publish_test(Observation {
                at: start + Duration::from_millis(ms),
                image: Arc::new(image),
                features: Arc::new(Features(features, Vec::new())),
            });
        };
        publish(0, &[(1, 30)]);
        let mut g = motion.grip([30, 50], None).unwrap();
        publish(5, &[(1, 30)]);
        assert!(g.permits([34, 50], false, start));
        assert!(!g.permits([40, 50], false, start));
        publish(10, &[(1, 38)]);
        assert!(g.permits([40, 50], false, start));
        assert!(!g.permits([100, 50], false, start));
        publish(20, &[(2, 60), (3, 89)]);
        assert!(!g.permits([74, 50], false, start));
        publish(30, &[(2, 70)]);
        assert!(g.permits([74, 50], false, start));
        let arrived = start + Duration::from_millis(35);
        assert!(!g.permits([74, 50], true, arrived));
        publish(40, &[(2, 84)]);
        assert!(!g.permits([74, 50], true, arrived));
        publish(55, &[(2, 83)]);
        assert!(g.permits([74, 50], true, arrived));
        publish(65, &[(2, 31)]);
        assert!(!g.permits([74, 50], true, arrived));
    }
    #[test]
    fn thirty_six_waypoints_do_not_wait_for_thirty_six_repaints() {
        let m = Arc::new(Motion::default());
        let frame = crate::tests::scene();
        let start = Instant::now() - Duration::from_millis(37);
        let publish = |at, x| {
            let mut features = tiles(&[80], false);
            features.0[0].id = 1;
            features.0[0].point = [x, 80];
            m.publish_test(Observation {
                at,
                image: frame.image.clone(),
                features: Arc::new(features),
            });
        };
        let pickup = start - Duration::from_millis(20);
        publish(pickup, 20);
        let mut g = m.grip([20, 80], None).unwrap();
        g.record(pickup, [28, 80]);
        publish(start, 28);
        assert!(g.permits([28, 80], false, pickup));
        assert!(g.confirmed);
        for i in 1..=36 {
            let at = start + Duration::from_millis(i);
            let tip = [28 + 4 * i as i32, 80];
            g.record(at, tip);
            if i % 16 == 0 {
                publish(at, 28 + 4 * (i as i32 - 20).max(0));
            }
            assert!(g.permits(tip, false, at), "unexpected wait at waypoint {i}");
        }
        let end = start + Duration::from_millis(36);
        assert!(!g.permits([172, 80], true, end));
        publish(Instant::now(), 172);
        g.wait_for_sample(Duration::ZERO);
        assert!(g.permits([172, 80], true, end));
    }
    #[test]
    fn delayed_pixels_only_authorize_motion_along_the_recent_path() {
        let m = Arc::new(Motion::default());
        let area = Area {
            x: 0,
            y: 0,
            w: 260,
            h: 100,
        };
        let now = Instant::now();
        m.publish_test(Observation {
            at: now,
            image: Arc::new(Scene {
                area,
                pixels: vec![[20; 4]; 26000],
            }),
            features: Arc::default(),
        });
        let mut g = m.grip([30, 50], None).unwrap();
        g.lag = Duration::from_millis(120);
        g.record(now - Duration::from_millis(156), [55, 50]);
        g.record(now - Duration::from_millis(90), [100, 50]);
        g.record(now - Duration::from_millis(5), [179, 50]);
        g.record(now + Duration::from_millis(10), [220, 50]);
        assert!(!g.follows([100, 50]));
        g.confirmed = true;
        assert!(g.follows([100, 50]));
        assert!(!g.follows([100, 85]));
        assert!(!g.follows([55, 50]));
        assert!(!g.follows([220, 50]));
        g.observed = Some([100, 50]);
        assert!(g.permits([179, 50], false, now));
        assert!(!g.permits([179, 50], true, now - Duration::from_millis(1)));
        g.last = now - Duration::from_millis(60);
        assert!(!g.follows([100, 50]));
    }
    #[test]
    fn tracked_contact_never_falls_back_to_the_old_point() {
        let mut view = crate::tests::scene();
        let mut next = 0;
        let mut features = Features::default();
        for x in [40, 48, 56, 64, 72] {
            let mut current = tiles(&[x], false);
            current.associate(&features, 16., &mut next);
            features = current;
        }
        let point = features.0[0].point;
        view.features = Arc::new(features);
        let motion = &view.motion;
        let publish = |features, ms| {
            motion.publish_test(Observation {
                at: Instant::now() - Duration::from_millis(ms),
                image: view.image.clone(),
                features,
            })
        };
        let mut moved = tiles(&[84], false);
        moved.associate(&view.features, 24., &mut next);
        let moved = Arc::new(moved);
        publish(moved.clone(), 157);
        let mut bound = motion.bind(&view, point, true).unwrap();
        assert!(
            motion
                .resolve(Some(&mut bound), &view, point, false)
                .is_err()
        );
        publish(moved, 0);
        assert!(
            motion
                .resolve(Some(&mut bound), &view, point, false)
                .unwrap()[0]
                > point[0]
        );
        publish(Arc::default(), 0);
        assert!(
            motion
                .resolve(Some(&mut bound), &view, point, false)
                .is_err()
        );
        assert!(motion.resolve(None, &view, point, false).is_err());
        assert_eq!(
            motion.resolve(None, &view, [200, 100], false).unwrap(),
            [200, 100]
        );
        assert!(motion.resolve(None, &view, [200, 100], true).is_err());
    }
    #[test]
    fn unique_motion_and_ambiguous_twins() {
        let sample = |x| Feature {
            id: 0,
            point: [x, 50],
            radius: 12,
            contrast: 90,
            color: [70; 3],
            core: [70; 3],
            velocity: [0.; 2],
            samples: 1,
            travel: 0.,
        };
        let mut next = 0;
        let mut scene = Features(vec![sample(50)], Vec::new());
        scene.associate(&Features::default(), 0., &mut next);
        let mut moved = Features(vec![sample(60)], Vec::new());
        moved.associate(&scene, 20., &mut next);
        assert_eq!(moved.by_id(1).unwrap().velocity, [0.5, 0.]);
        let mut twins = Features(vec![sample(57), sample(83)], Vec::new());
        twins.associate(&moved, 20., &mut next);
        assert!(twins.by_id(1).is_none());
        let mut late = Features(vec![sample(60)], Vec::new());
        late.associate(&moved, 350., &mut next);
        assert!(late.by_id(1).is_none());
    }
}
