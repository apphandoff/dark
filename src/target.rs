use crate::{
    access::Access,
    browser::Browser,
    config,
    desktop::{Area, Owner},
    overlay::Overlay,
    surface::{Action, Node, Registry, View},
    vision::Feed,
};
use anyhow::{Context, Result, bail, ensure};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::time::{Duration, Instant, timeout_at};

enum Route {
    Native(Access),
    Page(Browser),
}
pub struct Target {
    owner: Owner,
    route: Route,
    registry: Registry,
    pub area: Area,
    feed: Feed,
    pub ui: Overlay,
    sequence: u32,
}
impl Target {
    pub async fn open(owner: Owner, area: Area, url: Option<String>, ui: Overlay) -> Result<Self> {
        let route = match url {
            Some(url) => Route::Page(Browser::connect(&url, area).await?),
            None => Route::Native(Access::open(owner, area)?),
        };
        Ok(Self {
            owner,
            route,
            area,
            feed: Feed::start(owner, area),
            registry: Registry::default(),
            ui,
            sequence: 0,
        })
    }
    pub async fn read(&mut self) -> Result<View> {
        let at = Instant::now();
        for attempt in 0..3 {
            config::check_scope(self.owner, self.area)?;
            let (source, result) = match &mut self.route {
                Route::Native(h) => ("uia", h.snapshot()),
                Route::Page(h) => ("cdp", h.snapshot().await),
            };
            match result {
                Ok((nodes, canvas)) => {
                    let empty = nodes
                        .iter()
                        .all(|v| v.name.is_empty() && v.value.is_empty());
                    let view = self.registry.update(nodes, canvas || empty);
                    config::trace(
                        "read",
                        &serde_json::json!({"source":source,"us":at.elapsed().as_micros(),"count":view.nodes.len(),"canvas":view.canvas,"attempt":attempt}),
                    )?;
                    return Ok(view);
                }
                Err(e) if attempt == 2 => return Err(e),
                Err(_) => tokio::time::sleep(Duration::from_millis(15 << attempt)).await,
            }
        }
        unreachable!()
    }
    pub async fn image(&mut self) -> Result<Vec<u8>> {
        config::check_scope(self.owner, self.area)?;
        let now = Instant::now();
        let frame = self.feed.fresh(now, now + Duration::from_secs(2)).await?;
        let data = frame.jpeg()?;
        self.sequence += 1;
        config::artifact(&format!("window-{:03}.jpg", self.sequence), &data)?;
        Ok(data)
    }
    async fn send(&mut self, a: &Action, node: Option<&Node>, cancel: &AtomicBool) -> Result<()> {
        config::check_scope(self.owner, self.area)?;
        ensure!(!cancel.load(Ordering::Acquire), "interrupted");
        let p = node
            .and_then(|n| n.point)
            .or_else(|| a.x.zip(a.y).map(|(x, y)| [x, y]));
        let screen = |[x, y]: [i32; 2]| [x + self.area.x, y + self.area.y];
        if let Some(p) = p {
            self.ui.pointer(Some(screen(p)), a.op == "drag", true)
        }
        if a.op == "type" {
            self.ui.typing()
        }
        let result = match &mut self.route {
            Route::Native(h) => h.dispatch(a, node, cancel),
            Route::Page(h) => h.dispatch(a, node, cancel).await,
        };
        if a.op == "drag" {
            self.ui.pointer(a.to.or(p).map(screen), false, false)
        }
        result
    }
    pub async fn step(&mut self, before: &View, a: &Action, cancel: &AtomicBool) -> Result<View> {
        let node = before.target(a)?;
        let old = self.feed.latest();
        let visual = before.canvas || a.x.is_some();
        let start = Instant::now();
        self.ui.acting(true);
        let result = self.send(a, node, cancel).await;
        self.ui.acting(false);
        result?;
        let sent = Instant::now();
        let navigation = node.is_some_and(|n| n.role.eq_ignore_ascii_case("link"));
        let deadline = sent + Duration::from_secs(if navigation { 5 } else { 2 });
        let mut attempts = 0;
        loop {
            ensure!(!cancel.load(Ordering::Acquire), "interrupted");
            let next = timeout_at(deadline, self.read())
                .await
                .context("Readback deadline")??;
            let semantic = next.nodes != before.nodes;
            let mut pixels = false;
            if !semantic
                && visual
                && let Some(prev) = &old
            {
                let end = deadline.min(Instant::now() + Duration::from_millis(100));
                pixels = self.feed.changed(prev, start, end).await.is_ok();
            }
            attempts += 1;
            if semantic || pixels || Instant::now() >= deadline {
                config::trace(
                    "step",
                    &serde_json::json!({"op":a.op,"id":a.id,"dispatchUs":(sent-start).as_micros(),"deltaUs":sent.elapsed().as_micros(),"semantic":semantic,"pixels":pixels,"reads":attempts}),
                )?;
                ensure!(semantic || pixels, "no state delta");
                return Ok(next);
            }
            if !visual || old.is_none() {
                tokio::time::sleep_until(
                    deadline.min(Instant::now() + Duration::from_millis((attempts * 8).min(80))),
                )
                .await;
            }
            if Instant::now() >= deadline {
                bail!("no state delta")
            }
        }
    }
}
