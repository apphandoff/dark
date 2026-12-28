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
use tokio::time::{Duration, Instant};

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
fn expected_edit(view: &View, a: &Action) -> Option<(String, usize)> {
    let (id, old) = editor(view)?;
    if a.id.is_some_and(|v| v != id) {
        return None;
    }
    let mut value: Vec<_> = old.value.encode_utf16().collect();
    let [mut start, mut end] = view
        .selection
        .or_else(|| value.is_empty().then_some([0, 0]))?;
    if end > value.len() || start > end {
        return None;
    }
    let text = match (
        a.op.as_str(),
        a.key.as_deref().unwrap_or("").to_ascii_lowercase().as_str(),
    ) {
        ("type", _) => a.text.as_ref()?.replace('\n', "\r\n"),
        ("press", "enter" | "return") => "\r\n".into(),
        ("press", "space") => " ".into(),
        ("press", "backspace" | "back_space" | "back") => {
            if start == end {
                start = start.checked_sub(1)?;
                if start > 0
                    && (value[start - 1..end] == [13, 10]
                        || (0xdc00..=0xdfff).contains(&value[start]))
                {
                    start -= 1;
                }
            }
            String::new()
        }
        ("press", "delete" | "del") => {
            if start == end {
                if end == value.len() {
                    return None;
                }
                end += 1;
                if value.get(start..end + 1) == Some(&[13, 10])
                    || (0xd800..=0xdbff).contains(&value[start])
                {
                    end += 1;
                }
            }
            String::new()
        }
        _ => return None,
    };
    if end > value.len() {
        return None;
    }
    value.splice(start..end, text.encode_utf16());
    Some((
        String::from_utf16(&value).ok()?,
        start + text.encode_utf16().count(),
    ))
}

pub(crate) fn saved(before: &View, next: &View) -> bool {
    let cleared = before.modified == Some(true) && next.modified == Some(false);
    let unmarked =
        before.title.strip_prefix('*') == Some(next.title.as_str()) && !next.title.is_empty();
    (cleared || unmarked)
        && (unmarked || before.title == next.title)
        && next.modified != Some(true)
        && !next.title.starts_with('*')
        && editor(before)
            .is_some_and(|(id, old)| next.nodes.get(&id).is_some_and(|n| n.value == old.value))
}

fn semantic_delta(before: &View, next: &View, action: &Action) -> bool {
    if matches!(action.op.as_str(), "type" | "press") {
        let Some((id, old)) = editor(before) else {
            return false;
        };
        if action.id.is_some_and(|target| target != id) {
            return false;
        }
        let Some((new_id, new)) = editor(next) else {
            return false;
        };
        if id != new_id || old.key != new.key {
            return false;
        }
        if let Some((expected, caret)) = expected_edit(before, action) {
            return old.value != new.value
                && new.value == expected
                && (next.selection == Some([caret, caret])
                    || before.selection.is_none() && next.selection.is_none());
        }
        let chord = action
            .key
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase()
            .replace("control", "ctrl");
        return match chord.as_str() {
            "ctrl+s" => saved(before, next),
            "ctrl+a" => {
                old.value == new.value
                    && !old.value.is_empty()
                    && before.selection != next.selection
                    && next.selection == Some([0, new.value.encode_utf16().count()])
            }
            _ => false,
        };
    }
    let Some(id) = action.id else { return false };
    let Some(node) = before.nodes.get(&id) else {
        return false;
    };
    if action.op != "click" {
        return false;
    }
    if node.role == "menu item" {
        return next.nodes.iter().any(|(key, n)| {
            n.role == "menu" && n.name == node.name && !before.nodes.contains_key(key)
        }) || (!next.nodes.contains_key(&id) && saved(before, next));
    }
    next.nodes.get(&id).is_some_and(|n| {
        matches!(
            (node.value.as_str(), n.value.as_str()),
            ("checked", "unchecked") | ("unchecked", "checked") | ("", "selected")
        )
    })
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
                    let mut view = self.registry.update(nodes, canvas || empty);
                    if let Route::Native(h) = &self.route {
                        h.read_focus(&mut view)?;
                    }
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
    pub async fn observe(&mut self, visual: bool) -> Result<Observation> {
        let started = Instant::now();
        let view = self.read().await?;
        let frame = if visual || view.canvas {
            Some(self.frame().await?)
        } else {
            None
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
        if current != seen.view {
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
        image: Option<&Sample>,
    ) -> Result<View> {
        let keyboard = matches!(a.op.as_str(), "type" | "press");
        let mut mode = if a.op != "type" && self.app.as_ref().is_some_and(|app| app.learned(&a.op))
        {
            2
        } else {
            0
        };
        loop {
            ensure!(!cancel.load(Ordering::Acquire), "Interrupted");
            let current = self.read().await?;
            if mode != 0 && semantic_delta(before, &current, a) {
                config::trace(
                    "lateEffect",
                    &serde_json::json!({"action":a,"after":current.text()}),
                )?;
                return Ok(current);
            }
            let node = if keyboard {
                let focused = |v: &View| {
                    v.nodes.iter().find_map(|(id, n)| {
                        n.flags
                            .split_whitespace()
                            .any(|f| f == "focused=true")
                            .then_some(*id)
                    })
                };
                let id = focused(&current).context("Reacquire focus before keyboard input")?;
                ensure!(
                    current
                        .nodes
                        .values()
                        .filter(|n| n.flags.split_whitespace().any(|f| f == "focused=true"))
                        .count()
                        == 1,
                    "Ambiguous focus. Inspect current controls."
                );
                ensure!(
                    focused(before) == Some(id)
                        && a.id.is_none_or(|target| target == id)
                        && before.nodes.get(&id) == current.nodes.get(&id)
                        && before.selection == current.selection
                        && before.title == current.title
                        && before.modified == current.modified,
                    "Keyboard target or selection changed. Inspect fresh view."
                );
                if a.op == "type" {
                    ensure!(
                        expected_edit(&current, a).is_some(),
                        "Reacquire a readable editor and selection before typing"
                    );
                }
                current.nodes.get(&id)
            } else if let Some(id) = a.id {
                let node = current.target(a)?.context("No target")?;
                ensure!(
                    before.nodes.get(&id) == Some(node),
                    "Control changed before dispatch"
                );
                Some(node)
            } else {
                let prior = image.context("No current pixels")?;
                ensure!(
                    !prior.changed(&self.frame().await?),
                    "Pixels changed. Reobserve."
                );
                None
            };
            if config::tracing() {
                config::trace(
                    "dispatch",
                    &serde_json::json!({"action":a,"mode":mode,"before":current.text(),"expectedEdit":expected_edit(&current,a)}),
                )?;
            }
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
            let edit = keyboard && expected_edit(&current, a).is_some();
            let deadline = sent + Duration::from_millis(if edit { 350 } else { 650 });
            let mut attempts = 0;
            loop {
                ensure!(!cancel.load(Ordering::Acquire), "Interrupted");
                let next = self.read().await?;
                attempts += 1;
                let semantic = semantic_delta(&current, &next, a);
                let unchanged = current == next;
                let different_edit = edit
                    && editor(&current).map(|(id, n)| (id, &n.value))
                        != editor(&next).map(|(id, n)| (id, &n.value));
                let pixels = if !keyboard && let Some(prior) = image {
                    self.feed
                        .latest()
                        .is_some_and(|frame| frame.at >= sent && prior.changed(&frame))
                } else {
                    false
                };
                if semantic
                    || pixels
                    || different_edit
                    || Instant::now() >= deadline
                    || (!keyboard && !unchanged)
                {
                    if config::tracing() {
                        config::trace(
                            "step",
                            &serde_json::json!({"op":a.op,"action":a,"tier":tier,"unchanged":unchanged,"id":a.id,"dispatchUs":(sent-start).as_micros(),"deltaUs":sent.elapsed().as_micros(),"semantic":semantic,"pixels":pixels,"reads":attempts,"after":next.text()}),
                        )?;
                    }
                    if let Some(app) = &self.app {
                        app.observe(
                            &a.op,
                            tier == 2,
                            semantic || tier != 2 && (!unchanged || pixels),
                        );
                    }
                    if semantic {
                        return Ok(next);
                    }
                    if unchanged
                        && !pixels
                        && tier == 1
                        && matches!(self.route, Route::Native(_))
                        && a.op == "type"
                        && current.selection.is_some()
                        && current.modified.is_some()
                    {
                        if mode == 0 {
                            mode = 1;
                        } else if mode == 1
                            && self.app.as_ref().is_some_and(|app| app.learned(&a.op))
                            && node.is_some_and(|n| n.value.is_empty())
                        {
                            mode = 2;
                        } else {
                            bail!("Typing had no effect. Reacquire editor from fresh view.")
                        }
                        config::trace(
                            "reacquire",
                            &serde_json::json!({"action":a,"mode":mode,"reason":"unchanged editor and selection"}),
                        )?;
                        break;
                    }
                    if different_edit {
                        bail!(
                            "Editor differs from expected edit. Inspect current text, correct only the difference."
                        )
                    }
                    bail!("Effect unconfirmed. Inspect current state before continuing.")
                }
                if let Some(prior) = image.filter(|_| !keyboard) {
                    let _ = self.feed.changed(prior, sent, deadline).await;
                } else {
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
    let before = registry.update(vec![node("")], false);
    let a = Action {
        op: "type".into(),
        id: Some(1),
        text: Some("summer".into()),
        ..Default::default()
    };
    let mut blurred = before.clone();
    blurred.nodes.get_mut(&1).unwrap().flags.clear();
    assert!(!semantic_delta(
        &blurred,
        &registry.update(vec![node("summer")], false),
        &a
    ));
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
fn unrelated_uia_changes_do_not_confirm_typed_text() {
    let mut registry = Registry::default();
    let node = |value: &str, flags: &str| Node {
        key: "editor".into(),
        role: "document".into(),
        name: "Text Editor".into(),
        value: value.into(),
        flags: flags.into(),
        point: Some([10, 10]),
    };
    let before = registry.update(vec![node("", "focused=true")], false);
    let action = Action {
        op: "type".into(),
        id: Some(1),
        text: Some("launch".into()),
        ..Default::default()
    };
    let unrelated = registry.update(vec![node("", "focused=true changed")], false);
    assert!(!semantic_delta(&before, &unrelated, &action));
    let typed = registry.update(vec![node("launch", "focused=true")], false);
    assert!(semantic_delta(&before, &typed, &action));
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

#[test]
fn edit_receipts_preserve_selection_position_and_neighbors() {
    let mut registry = Registry::default();
    let mut view = |value: &str, range| {
        let mut v = registry.update(
            vec![Node {
                key: "a".into(),
                role: "document".into(),
                name: "".into(),
                value: value.into(),
                flags: "focused=true".into(),
                point: None,
            }],
            false,
        );
        v.selection = Some(range);
        v
    };
    let literal = |s: &str| Action {
        op: "type".into(),
        text: Some(s.into()),
        ..Default::default()
    };
    let enter = Action {
        op: "press".into(),
        key: Some("Return".into()),
        ..Default::default()
    };
    let start = view("", [0, 0]);
    let first = view("launch review", [13, 13]);
    assert!(!semantic_delta(
        &start,
        &view("launch review", [0, 0]),
        &literal("launch review")
    ));
    assert!(semantic_delta(&start, &first, &literal("launch review")));
    assert!(!semantic_delta(
        &first,
        &view("\r\nlaunch review", [2, 2]),
        &enter
    ));
    let second = view("launch review\r\n", [15, 15]);
    assert!(semantic_delta(&first, &second, &enter));
    let rest = literal("friday at noon\nsouth hall");
    assert!(!semantic_delta(
        &second,
        &view("\r\nfriday at noon\r\nsouth halllaunch review", [26, 26]),
        &rest
    ));
    assert!(semantic_delta(
        &second,
        &view("launch review\r\nfriday at noon\r\nsouth hall", [41, 41]),
        &rest
    ));
    let selected = view("😀 north hall", [3, 8]);
    assert!(semantic_delta(
        &selected,
        &view("😀 south hall", [8, 8]),
        &literal("south")
    ));
    assert!(!semantic_delta(
        &selected,
        &view("😀 south hall!", [8, 8]),
        &literal("south")
    ));
    let save = Action {
        op: "press".into(),
        key: Some("Ctrl+S".into()),
        ..Default::default()
    };
    let mut dirty = first.clone();
    dirty.modified = Some(true);
    dirty.title = "*draft".into();
    let mut clean = dirty.clone();
    clean.selection = Some([0, 0]);
    assert!(!semantic_delta(&dirty, &clean, &save));
    clean.modified = Some(false);
    clean.title = "draft".into();
    assert!(semantic_delta(&dirty, &clean, &save));
    clean.nodes.get_mut(&1).unwrap().value.push('s');
    assert!(!semantic_delta(&dirty, &clean, &save));
}
