use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::Notify;

#[derive(Default)]
pub struct Permit {
    pub cancelled: AtomicBool,
    wake: Notify,
}
impl Permit {
    pub fn active(&self) -> bool {
        !self.cancelled.load(Ordering::Acquire)
    }
    pub async fn retired(&self) {
        if self.active() {
            self.wake.notified().await;
        }
    }
    fn retire(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.wake.notify_one();
    }
}

#[derive(Clone)]
pub struct Authority(Arc<Mutex<Option<Arc<Permit>>>>);

impl Authority {
    pub fn begin(&self) -> Option<Arc<Permit>> {
        let mut slot = self.0.lock().unwrap();
        let previous = slot.as_ref()?;
        previous.retire();
        let next = Arc::new(Permit::default());
        *slot = Some(next.clone());
        Some(next)
    }
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Some(Arc::new(Permit::default())))))
    }
    pub fn stop(&self) {
        if let Some(prior) = self.0.lock().unwrap().take() {
            prior.retire()
        }
    }
}

#[tokio::test]
async fn newer_speech_retires_queued_work_and_stop_is_terminal() {
    let session = Authority::new();
    let a = session.begin().unwrap();
    let b = session.begin().unwrap();
    assert!(!a.active() && b.active());
    let c = session.begin().unwrap();
    assert!(!b.active() && c.active());
    session.stop();
    c.retired().await;
    assert!(session.begin().is_none() && !c.active());
}
