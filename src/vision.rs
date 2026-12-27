use crate::{
    capture::Stream,
    config,
    desktop::{Area, Owner, Scene},
};
use anyhow::{Context, Result, bail};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::watch,
    time::{Instant, timeout_at},
};
#[derive(Clone)]
pub struct Sample {
    pub at: Instant,
    pub image: Arc<Scene>,
}
pub struct Patch(Vec<[u8; 3]>);
impl Patch {
    pub fn changed(&self, next: &Self) -> bool {
        let mut columns = 0u64;
        let mut count = 0;
        for (i, (a, b)) in self.0.iter().zip(&next.0).enumerate() {
            if (0..3).any(|j| a[j].abs_diff(b[j]) > 24) {
                columns |= 1 << (i % 64);
                count += 1;
                if count >= 96 && columns.count_ones() >= 7 {
                    return true;
                }
            }
        }
        false
    }
}
impl Sample {
    pub fn patch(&self, [x, y]: [i32; 2]) -> Patch {
        let a = self.image.area;
        let mut pixels = Vec::with_capacity(4096);
        for row in y - 32..y + 32 {
            for col in x - 32..x + 32 {
                let i = row.clamp(0, a.h - 1) * a.w + col.clamp(0, a.w - 1);
                let [b, g, r, _] = self.image.pixels[i as usize];
                pixels.push([b, g, r]);
            }
        }
        Patch(pixels)
    }
    pub fn jpeg(&self) -> Result<Vec<u8>> {
        let mut rgb = Vec::with_capacity(self.image.pixels.len() * 3);
        for [b, g, r, _] in &self.image.pixels {
            rgb.extend_from_slice(&[*r, *g, *b])
        }
        let a = self.image.area;
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 89).encode(
            &rgb,
            a.w as _,
            a.h as _,
            image::ExtendedColorType::Rgb8,
        )?;
        Ok(jpeg)
    }
    pub fn changed(&self, next: &Self) -> bool {
        let w = self.image.area.w as usize;
        let mut left = w;
        let mut right = 0;
        let mut n = 0;
        for (i, (a, b)) in self
            .image
            .pixels
            .iter()
            .zip(&next.image.pixels)
            .enumerate()
            .step_by(3)
        {
            if a != b && (0..3).any(|j| a[j].abs_diff(b[j]) > 24) {
                left = left.min(i % w);
                right = right.max(i % w);
                n += 1;
                if n >= 32 && right - left >= 6 {
                    return true;
                }
            }
        }
        false
    }
}
pub struct Feed {
    rx: watch::Receiver<Option<Sample>>,
    refresh: Arc<AtomicBool>,
}
impl Feed {
    pub fn start(owner: Owner, area: Area) -> Self {
        let (tx, rx) = watch::channel(None);
        let refresh = Arc::new(AtomicBool::new(false));
        let force = refresh.clone();
        std::thread::spawn(move || {
            let pump = || -> Result<()> {
                let mut stream = Stream::open(owner, area)?;
                while !tx.is_closed() {
                    config::check_scope(owner, area)?;
                    if let Some((at, image)) = stream.next()? {
                        force.store(false, Ordering::Release);
                        tx.send_replace(Some(Sample {
                            at,
                            image: Arc::new(image),
                        }));
                    } else if force.swap(false, Ordering::AcqRel) {
                        stream.refresh()?
                    }
                }
                Ok(())
            };
            if let Err(e) = pump() {
                config::log("window capture", e)
            }
        });
        Self { rx, refresh }
    }
    pub fn subscribe(&self) -> watch::Receiver<Option<Sample>> {
        self.rx.clone()
    }
    pub fn latest(&self) -> Option<Sample> {
        self.rx.borrow().clone()
    }
    pub async fn fresh(&mut self, after: Instant, until: Instant) -> Result<Sample> {
        self.refresh.store(true, Ordering::Release);
        loop {
            if let Some(frame) = self
                .rx
                .borrow_and_update()
                .clone()
                .filter(|v| v.at >= after)
            {
                self.refresh.store(false, Ordering::Release);
                return Ok(frame);
            }
            timeout_at(until, self.rx.changed())
                .await
                .context("Window capture deadline")??;
        }
    }
    pub async fn changed(
        &mut self,
        old: &Sample,
        after: Instant,
        until: Instant,
    ) -> Result<Sample> {
        let mut next = after;
        while Instant::now() < until {
            let frame = self.fresh(next, until).await?;
            if old.changed(&frame) {
                return Ok(frame);
            }
            next = frame.at + Duration::from_nanos(1);
            if timeout_at(until, self.rx.changed()).await.is_err() {
                break;
            }
        }
        bail!("No visible state change")
    }
}
#[test]
fn blinking_caret_does_not_justify_repeating_input() {
    let scene = |width: i32| {
        let image = Scene {
            area: Area {
                x: 0,
                y: 0,
                w: 120,
                h: 100,
            },
            pixels: (0..12000)
                .map(|i| [if i % 120 < width { 255 } else { 0 }; 4])
                .collect(),
        };
        Sample {
            at: Instant::now(),
            image: Arc::new(image),
        }
    };
    assert!(!scene(0).changed(&scene(2)));
    assert!(scene(0).changed(&scene(13)));
}

#[test]
fn unrelated_pixels_do_not_reauthorize_a_failed_click() {
    let draw = |target: bool, noise: bool| {
        let image = Scene {
            area: Area {
                x: 0,
                y: 0,
                w: 240,
                h: 120,
            },
            pixels: (0..240 * 120)
                .map(|i| {
                    let (x, y) = (i % 240, i / 240);
                    let foreground = target && (56..80).contains(&x) && (56..80).contains(&y)
                        || noise && (x >= 192 || (64..66).contains(&x));
                    [if foreground { 255 } else { 0 }; 4]
                })
                .collect(),
        };
        Sample {
            at: Instant::now(),
            image: Arc::new(image),
        }
    };
    let at = draw(false, false).patch([68, 68]);
    assert!(!at.changed(&draw(false, true).patch([68, 68])));
    assert!(at.changed(&draw(true, true).patch([68, 68])));
}
#[tokio::test]
async fn waits_skip_old_samples_and_wake_on_the_first_new_frame() {
    let (tx, rx) = watch::channel(None);
    let mut feed = Feed {
        rx,
        refresh: Arc::new(AtomicBool::new(false)),
    };
    let now = Instant::now();
    let sample = |at| Sample {
        at,
        image: Arc::new(Scene {
            area: Area {
                x: 0,
                y: 0,
                w: 10,
                h: 10,
            },
            pixels: vec![[0; 4]; 100],
        }),
    };
    tx.send_replace(Some(sample(now - Duration::from_secs(1))));
    let push = async {
        tokio::task::yield_now().await;
        tx.send_replace(Some(sample(now)));
    };
    let (updated, _) = tokio::join!(feed.fresh(now, now + Duration::from_secs(1)), push);
    assert_eq!(updated.unwrap().at, now);
    assert!(!feed.refresh.load(Ordering::Acquire));
}
