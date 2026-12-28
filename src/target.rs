#[path = "escape.rs"]
mod escape;
use crate::{
    access::Access,
    browser::Browser,
    config,
    desktop::{Area, Owner},
    overlay::Overlay,
    surface::{Action, Node, Registry, View},
    vision::{Feed, Sample},
};
use anyhow::{Context, Result, bail, ensure};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::time::{Duration, Instant, timeout_at};

fn editor(view: &View) -> Option<(u64, &Node)> {
    view.nodes
        .iter()
        .find(|(_, n)| {
            n.flags.split_whitespace().any(|f| f == "focused=true")
                && matches!(
                    n.role.as_str(),
                    "textbox" | "searchbox" | "combobox" | "spinbutton" | "edit" | "document"
                )
        })
        .map(|(id, n)| (*id, n))
}
fn semantic_delta(before: &View, next: &View, action: &Action) -> bool {
    if action.op == "type" && action.id.is_none() {
        return editor(before).is_some_and(|(id, old)| {
            next.nodes.get(&id).is_some_and(|new| {
                old.value != new.value
                    && action.text.as_ref().is_some_and(|t| new.value.contains(t))
            })
        });
    }
    if before.nodes == next.nodes && before.canvas == next.canvas {
        return false;
    }
    if action.op == "type"
        && let (Some(id), Some(text)) = (action.id, action.text.as_deref())
    {
        let Some(updated) = next.nodes.get(&id) else {
            return false;
        };
        return updated.value == text && before.nodes.get(&id).is_some_and(|n| n.value != text);
    }
    true
}

enum Route {
    Native(Access),
    Page(Browser),
}
pub struct Observation {
    started: Instant,
    pub view: View,
    pub frame: Option<Sample>,
    visual: bool,
}
impl Observation {
    pub fn fresh_for(&self, ready: Instant) -> bool {
        self.started >= ready && self.frame.as_ref().is_none_or(|f| f.at >= ready)
    }
    pub fn dimensions(&self) -> Option<[i32; 2]> {
        if !self.visual {
            return None;
        }
        self.frame
            .as_ref()
            .map(|s| [s.image.area.w, s.image.area.h])
    }
}
pub struct Target {
    owner: Owner,
    route: Route,
    app: Option<escape::App>,
    registry: Registry,
    pub area: Area,
    feed: Feed,
    pub ui: Overlay,
}
impl Target {
    pub async fn open(owner: Owner, area: Area, url: Option<String>, ui: Overlay) -> Result<Self> {
        let route = match url {
            Some(url) => Route::Page(Browser::connect(&url, area).await?),
            None => Route::Native(Access::open(owner, area)?),
        };
        Ok(Self {
            owner,
            app: escape::App::identify(owner),
            route,
            area,
            feed: Feed::start(owner, area),
            registry: Registry::default(),
            ui,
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
    pub fn video(&self) -> tokio::sync::watch::Receiver<Option<Sample>> {
        self.feed.subscribe()
    }
    pub async fn observe(&mut self, visual: bool, prime: bool) -> Result<Observation> {
        let started = Instant::now();
        let view = self.read().await?;
        let frame = if prime || visual || view.canvas {
            Some(self.frame().await?)
        } else {
            self.feed.latest().filter(|f| f.at >= started)
        };
        Ok(Observation {
            visual: visual || view.canvas,
            started,
            view,
            frame,
        })
    }
    async fn frame(&mut self) -> Result<Sample> {
        config::check_scope(self.owner, self.area)?;
        let now = Instant::now();
        self.feed.fresh(now, now + Duration::from_secs(2)).await
    }
    pub async fn matches(&mut self, seen: &Observation) -> Result<bool> {
        let current = self.read().await?;
        if current.canvas != seen.view.canvas || current.nodes != seen.view.nodes {
            return Ok(false);
        }
        if seen.visual
            && let Some(ref prior) = seen.frame
        {
            return Ok(!prior.changed(&self.frame().await?));
        }
        Ok(true)
    }
    async fn send(
        &mut self,
        a: &Action,
        node: Option<&Node>,
        cancel: &AtomicBool,
        mode: u8,
    ) -> Result<u8> {
        config::check_scope(self.owner, self.area)?;
        ensure!(!cancel.load(Ordering::Acquire), "interrupted");
        let p = node
            .and_then(|n| n.point)
            .or_else(|| a.x.zip(a.y).map(|(x, y)| [x, y]));
        let screen = |[x, y]: [i32; 2]| [x + self.area.x, y + self.area.y];
        if let Some(p) = p {
            self.ui
                .pointer(self.owner.hwnd, Some(screen(p)), a.op == "drag", true)
        }
        if a.op == "type" {
            self.ui.typing()
        }
        let result = if mode == 2 {
            escape::dispatch(self.owner, self.area, a, node, cancel).map(|_| 2)
        } else {
            match &mut self.route {
                Route::Native(h) => h.dispatch(a, node, cancel, mode == 1),
                Route::Page(h) => h.dispatch(a, node, cancel).await.map(|_| 0),
            }
        };
        if result.is_err() {
            self.ui.pointer(self.owner.hwnd, None, false, false)
        } else if a.op == "drag" {
            self.ui
                .pointer(self.owner.hwnd, a.to.or(p).map(screen), false, false)
        }
        result
    }
    pub async fn step(
        &mut self,
        before: &View,
        a: &Action,
        cancel: &AtomicBool,
        image: bool,
    ) -> Result<View> {
        let refreshed;
        let before = if !image && a.op == "type" && a.id.is_none() && editor(before).is_none() {
            let until = Instant::now() + Duration::from_secs(2);
            refreshed = timeout_at(until, async {
                loop {
                    ensure!(!cancel.load(Ordering::Acquire), "Interrupted");
                    let current = self.read().await?;
                    if editor(&current).is_some() {
                        return Ok::<_, anyhow::Error>(current);
                    }
                    self.feed.fresh(Instant::now(), until).await?;
                }
            })
            .await
            .context("No focused editor. Open an editor before typing.")??;
            &refreshed
        } else {
            before
        };
        let node = before.target(a)?;
        let mut mode = if self.app.as_ref().is_some_and(|app| app.learned(&a.op)) {
            2
        } else {
            0
        };
        loop {
            let old = self.feed.latest();
            let visual = image
                || a.op != "type"
                    && (before.canvas || a.x.is_some() || a.op == "press" || a.op == "scroll");
            let start = Instant::now();
            self.ui.acting(true);
            let result = self.send(a, node, cancel, mode).await;
            self.ui.acting(false);
            let tier = match result {
                Ok(tier) => tier,
                Err(e) => {
                    if mode == 2
                        && let Some(app) = &self.app
                    {
                        app.observe(&a.op, true, false);
                    }
                    config::trace(
                        "dispatchError",
                        &serde_json::json!({"op":a.op,"mode":mode,"error":format!("{e:#}")}),
                    )?;
                    return Err(e);
                }
            };
            let sent = Instant::now();
            let navigation = node.is_some_and(|n| n.role.eq_ignore_ascii_case("link"));
            let deadline = sent + Duration::from_secs(if navigation { 5 } else { 2 });
            let mut attempts = 0;
            loop {
                ensure!(!cancel.load(Ordering::Acquire), "interrupted");
                let next = timeout_at(
                    deadline.max(Instant::now() + Duration::from_millis(350)),
                    self.read(),
                )
                .await
                .context("Readback deadline")??;
                let semantic = semantic_delta(before, &next, a);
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
                    let changed = semantic || pixels;
                    let unchanged = !changed
                        && before.nodes == next.nodes
                        && old
                            .as_ref()
                            .zip(self.feed.latest())
                            .is_some_and(|(prev, last)| last.at >= sent && !prev.changed(&last));
                    if let Some(app) = &self.app {
                        app.observe(
                            &a.op,
                            tier == 2,
                            if tier == 2 { changed } else { !unchanged },
                        );
                    }
                    config::trace(
                        "step",
                        &serde_json::json!({"op":a.op,"tier":tier,"unchanged":unchanged,"id":a.id,"dispatchUs":(sent-start).as_micros(),"deltaUs":sent.elapsed().as_micros(),"semantic":semantic,"pixels":pixels,"reads":attempts}),
                    )?;
                    if changed {
                        return Ok(next);
                    }
                    let safe = unchanged
                        && match a.op.as_str() {
                            "type" => editor(before).is_some_and(|(id, n)| {
                                a.id.is_none_or(|target| target == id) && n.value.is_empty()
                            }),
                            "click" => node.is_some_and(|n| {
                                matches!(n.value.as_str(), "checked" | "unchecked")
                                    || matches!(
                                        n.role.as_str(),
                                        "edit" | "textbox" | "searchbox" | "tab item"
                                    )
                            }),
                            "scroll" => true,
                            "press" => a.key.as_deref().is_some_and(|key| {
                                key.chars().count() == 1 && editor(before).is_none()
                            }),
                            "drag" | "double" => image,
                            _ => false,
                        };
                    if safe
                        && mode == 0
                        && matches!(self.route, Route::Native(_))
                        && !self.app.as_ref().is_some_and(|app| app.learned(&a.op))
                    {
                        mode = 1;
                        break;
                    }
                    if safe && tier == 1 && self.app.as_ref().is_some_and(|app| app.learned(&a.op))
                    {
                        mode = 2;
                        break;
                    }
                    bail!("no state delta");
                }
                if !visual || old.is_none() {
                    if let Err(e) = self.feed.fresh(Instant::now(), deadline).await
                        && Instant::now() < deadline
                    {
                        return Err(e);
                    }
                }
            }
        }
    }
}

#[test]
fn focus_without_text_cannot_commit_an_entry() {
    let mut registry = Registry::default();
    let node = |v: &str| Node {
        key: "a".into(),
        role: "textbox".into(),
        name: "draft".into(),
        value: v.into(),
        flags: "focused=true".into(),
        point: Some([10, 10]),
    };
    let mut before = registry.update(vec![node("")], false);
    before.nodes.get_mut(&1).unwrap().flags.clear();
    let a = Action {
        op: "type".into(),
        id: Some(1),
        text: Some("summer".into()),
        ..Default::default()
    };
    for v in ["", "sum", "other"] {
        assert!(!semantic_delta(
            &before,
            &registry.update(vec![node(v)], false),
            &a
        ));
    }
    assert!(semantic_delta(
        &before,
        &registry.update(vec![node("summer")], false),
        &a
    ));
}

#[test]
fn observations_before_a_connection_or_quota_wait_are_retired() {
    let ready = Instant::now();
    let mut seen = Observation {
        started: ready - Duration::from_secs(61),
        view: View::default(),
        frame: None,
        visual: false,
    };
    assert!(!seen.fresh_for(ready));
    seen.started = ready;
    assert!(seen.fresh_for(ready));
}

#[test]
fn tool_state_is_not_evidence_of_typed_text() {
    let mut r = Registry::default();
    let node = |role: &str, flags: &str, v: &str| Node {
        key: "1".into(),
        role: role.into(),
        name: "".into(),
        flags: flags.into(),
        value: v.into(),
        point: Some([10, 10]),
    };
    let before = r.update(vec![node("button", "pressed=false", "")], true);
    let after = r.update(vec![node("button", "pressed=true", "")], true);
    let edit = Action {
        op: "type".into(),
        text: Some("queue".into()),
        ..Default::default()
    };
    assert!(!semantic_delta(&before, &after, &edit));
    let field = r.update(vec![node("textbox", "focused=true", "")], true);
    let typed = r.update(vec![node("textbox", "focused=true", "queue")], true);
    assert!(semantic_delta(&field, &typed, &edit));
}
