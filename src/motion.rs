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

#[derive(Clone)]
pub struct Observation {
    pub at: Instant,
    pub image: Arc<Scene>,
}

#[derive(Default)]
struct Tape {
    owner: Option<Owner>,
    latest: Option<Observation>,
}

#[derive(Default)]
struct ResponseTime {
    last_input: Option<(Instant, Arc<Scene>, Option<Point>, bool)>,
}
#[derive(Default)]
pub struct Motion {
    active: AtomicBool,
    demand: AtomicU64,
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
        let mut refreshed = Instant::now();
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
                    if frame.is_none()
                        && stream.demand.load(Relaxed) > 0
                        && refreshed.elapsed() >= Duration::from_millis(160)
                    {
                        dx.refresh().context("Restart inactive capture pool")?;
                        refreshed = Instant::now();
                        let _ = crate::config::trace(
                            "refresh",
                            &serde_json::json!({"windowOnly":crate::config::scoped()}),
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
                        let observation = Observation {
                            at: stamp,
                            image: Arc::new(scene),
                        };
                        let mut tape = stream.tape.lock().unwrap();
                        if !stream.active.load(Relaxed) {
                            continue;
                        }
                        if tape.owner != owner {
                            *stream.response.lock().unwrap() = ResponseTime::default();
                        }
                        tape.owner = owner;
                        let old = tape.latest.replace(observation);
                        drop(tape);
                        stream.ready.notify_all();
                        drop(old);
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
    pub fn input_sent(&self, before: Option<Arc<Scene>>, click: Option<Point>, typing: bool) {
        if let Some(image) = before.or_else(|| self.baseline()) {
            self.response.lock().unwrap().last_input = Some((Instant::now(), image, click, typing));
        }
    }
    pub fn feedback(
        &self,
        area: Area,
        owner: Option<Owner>,
        after: Instant,
    ) -> Result<Observation> {
        let last = self.response.lock().unwrap().last_input.take();
        let Some((sent, before, click, typing)) = last else {
            return self.snapshot(area, owner, after);
        };
        let mut obs = self.snapshot(area, owner, sent.max(after))?;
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
        let mut moving = typing || shifting(&before, &obs.image);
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
            moving = if typing {
                obs.image.changed_in(&next.image)
            } else {
                shifting(&obs.image, &next.image)
            };
            pending = pending && !moving && !before.changed_across(&next.image, target);
            obs = next;
        }
        let _ = crate::config::trace(
            "repaint",
            &serde_json::json!({"resultUs":(obs.at-sent).as_micros(),"waitUs":sent.elapsed().as_micros(),"click":click,"firstPending":first_pending,"pending":pending,"shifting":moving}),
        );
        Ok(obs)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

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
        motion.input_sent(Some(before), Some(click), false);
        let at = Instant::now();
        motion.publish_test(Observation {
            at,
            image: Arc::new(focus),
        });
        let later = Arc::new(complete);
        let result = std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(24));
                motion.publish_test(Observation {
                    at: Instant::now(),
                    image: later.clone(),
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
    fn a_repaint_before_batch_completion_cannot_authorize_the_next_call() {
        let area = Area {
            x: 0,
            y: 0,
            w: 240,
            h: 120,
        };
        let scene = |shade| {
            Arc::new(Scene {
                area,
                pixels: vec![[shade; 4]; 28800],
            })
        };
        let motion = Motion::default();
        motion.active(true);
        motion.input_sent(Some(scene(4)), None, false);
        let interim = Instant::now();
        motion.publish_test(Observation {
            at: interim,
            image: scene(128),
        });
        let after = interim + Duration::from_millis(1);
        let final_image = scene(240);
        let seen = std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(10));
                motion.publish_test(Observation {
                    at: Instant::now(),
                    image: final_image.clone(),
                });
            });
            motion.feedback(area, None, after).unwrap()
        });
        assert!(Arc::ptr_eq(&seen.image, &final_image));
        assert!(seen.at >= after);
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
        });
        let pre = motion.baseline();
        let delivered = Arc::new(after);
        motion.publish_test(Observation {
            at,
            image: delivered.clone(),
        });
        motion.input_sent(pre, Some([96, 48]), false);
        let sent = {
            let timing = motion.response.lock().unwrap();
            let (sent, old, _, _) = timing.last_input.as_ref().unwrap();
            assert!(Arc::ptr_eq(old, &before));
            *sent
        };
        let changed_at = sent + Duration::from_millis(16);
        motion.publish_test(Observation {
            at: changed_at,
            image: delivered.clone(),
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
}
