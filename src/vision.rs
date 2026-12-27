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
impl Sample {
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
