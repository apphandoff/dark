use crate::{
    config::log,
    control::Control,
    desktop::{self, Area, Owner},
    motion::Track,
};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    sync::atomic::{AtomicU64, Ordering::SeqCst},
    thread::sleep,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::POINT,
    System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    },
    UI::Accessibility::{CUIAutomation8, IUIAutomation2, IUIAutomationElement},
};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::GetKeyboardLayout, WindowsAndMessaging::*};

pub fn clicks() -> Value {
    json!({"name":"clicks","behavior":"NON_BLOCKING","description":"Multiple independent left clicks only, any order. For a sequence use input.",
    "parameters":{"type":"OBJECT","required":["xy","view"],"properties":{
        "xy":{"type":"ARRAY","description":"[x1,y1,x2,y2,...] up to 12 full image points","items":{"type":"INTEGER"}},
        "moving":{"type":"BOOLEAN","description":"Track motion, skip lost targets."},
        "view":{"type":"INTEGER"}
    }}})
}

pub fn expand_clicks(args: &mut Value, view: &crate::Frame) -> Option<Vec<Option<Track>>> {
    let xy = args["xy"].as_array()?;
    if !(2..=24).contains(&xy.len())
        || xy.len() % 2 != 0
        || xy.iter().any(|v| v.as_u64().is_none_or(|n| n > 1000))
    {
        return None;
    }
    let mut targets = Vec::new();
    let explicit = args["moving"] == true;
    for pair in xy.chunks_exact(2) {
        let mut action = json!({"op":"click","x":pair[0],"y":pair[1]});
        if explicit {
            action["track"] = json!(true);
        }
        if targets.iter().any(|(_, a, _)| *a == action) {
            continue;
        }
        let point = view.area.point(
            pair[0].as_i64().unwrap() as i32,
            pair[1].as_i64().unwrap() as i32,
        );
        let track = view.motion.bind(view, point, true);
        let speed = track.as_ref().map_or(f64::INFINITY, Track::relative_speed);
        targets.push((speed, action, track));
    }
    if explicit
        || targets
            .iter()
            .filter(|(s, ..)| s.is_finite() && *s > 0.)
            .count()
            >= 2
    {
        targets.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let (actions, tracks): (Vec<_>, _) = targets.into_iter().map(|(_, a, t)| (a, t)).unzip();
    *args = json!({});
    args["actions"] = Value::Array(actions);
    Some(tracks)
}

pub fn tool() -> Value {
    json!({
        "name":"input", "behavior":"NON_BLOCKING",
        "description":"Execute the known sequence in one call. stroke draws or selects literally, drag tracks an object. Both start at x,y and release at to. Untimed holds persist.",
        "parameters":{"type":"OBJECT","required":["actions","view"],"properties":{
            "view":{"type":"INTEGER"},
            "gesture":{"type":"BOOLEAN","description":"Single physical request only."},
            "space":{"type":"STRING","enum":["screen","detail","pixels"]},
            "actions":{"type":"ARRAY","description":"1..32 ordered actions","items":{"type":"OBJECT","required":["op"],"properties":{

            "op":{"type":"STRING","enum":["move","click","double","hold","release","drag","stroke","scroll","press","type","focus","wait"]},
            "x":{"type":"INTEGER"},
            "y":{"type":"INTEGER"},
            "dx":{"type":"INTEGER","description":"Relative pixels"},
            "dy":{"type":"INTEGER","description":"Relative pixels"},
            "target":{"type":"STRING","description":"For pointer actions only, optional exact accessible name at x,y. Omit for icons, edges and drawing."},
            "ms":{"type":"INTEGER","description":"Omit for ordinary input. Only for intentional timed mouse gestures or waits."},
            "replace":{"type":"STRING","description":"type only, exact selected text being replaced"},
            "to":{"type":"ARRAY","description":"Final destination [x,y]","items":{"type":"INTEGER"}},
            "track":{"type":"BOOLEAN","description":"Verify object motion"},
            "guide":{"type":"BOOLEAN","description":"Follow visible path"},
            "path":{"type":"ARRAY","description":"Waypoints and modifier changes","items":{"type":"OBJECT","properties":{"x":{"type":"INTEGER"},"y":{"type":"INTEGER"},"hold":{"type":"STRING"},"release":{"type":"STRING"}},"required":["x","y"]}},
            "button":{"type":"STRING","enum":["left","middle","right"],"description":"Default left. Bare release frees all."},
            "key":{"type":"STRING","description":"Key or chord"},
            "text":{"type":"STRING"},
            "steps":{"type":"INTEGER","description":"Wheel, positive up/right"},
            "horizontal":{"type":"BOOLEAN"}
        }}}}}
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Point {
    x: i32,
    y: i32,
    hold: Option<String>,
    release: Option<String>,
}
struct Grid {
    area: Area,
    pixels: bool,
}
impl Grid {
    fn map(&self, x: i32, y: i32) -> Result<[i32; 2]> {
        let a = self.area;
        if self.pixels {
            ensure!(
                (0..a.w).contains(&x) && (0..a.h).contains(&y),
                "Outside desktop pixels"
            );
            return Ok([a.x + x, a.y + y]);
        }
        ensure!(
            (0..=1000).contains(&x) && (0..=1000).contains(&y),
            "Outside the screen"
        );
        Ok(a.point(x, y))
    }
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Step {
    op: String,
    x: Option<i32>,
    y: Option<i32>,
    dx: Option<i32>,
    dy: Option<i32>,
    target: Option<String>,
    path: Vec<Point>,
    button: Option<String>,
    key: Option<String>,
    text: Option<String>,
    replace: Option<String>,
    track: Option<bool>,
    guide: bool,
    steps: Option<i8>,
    horizontal: bool,
    ms: Option<u64>,
}

struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

fn element([x, y]: [i32; 2], label: Option<&str>) -> Result<IUIAutomationElement> {
    unsafe {
        let uia: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        uia.SetConnectionTimeout(900)?;
        uia.SetTransactionTimeout(900)?;
        let mut el = uia.ElementFromPoint(POINT { x, y })?;
        if let Some(name) = label {
            let walker = uia.ControlViewWalker()?;
            for _ in 0..5 {
                if el
                    .CurrentName()?
                    .to_string()
                    .trim()
                    .eq_ignore_ascii_case(name.trim())
                {
                    return Ok(el);
                }
                el = walker
                    .GetParentElement(&el)
                    .context("Target not found here")?;
            }
            bail!("Target not found here");
        }
        Ok(el)
    }
}

fn position(ctl: &Control) -> Result<[i32; 2]> {
    if crate::config::scoped() {
        return ctl.point();
    }
    let p = desktop::cursor()?;
    Ok([p.x, p.y])
}

fn segment(ctl: &Control, epoch: u64, from: [i32; 2], to: [i32; 2]) -> Result<()> {
    let n = ((from[0] - to[0]).abs().max((from[1] - to[1]).abs()) + 1) / 2;
    for i in 1..=n {
        let p = std::array::from_fn::<_, 2, _>(|k| from[k] + (to[k] - from[k]) * i / n);
        ctl.move_to(epoch, p[0], p[1])?;
    }
    Ok(())
}

fn move_to(
    ctl: &Control,
    epoch: u64,
    to: [i32; 2],
    speed: f64,
    mut grip: Option<&mut crate::motion::Grip>,
) -> Result<()> {
    let [x, y] = position(ctl)?;
    let (dx, dy) = (to[0] - x, to[1] - y);
    let distance = f64::from(dx).hypot(f64::from(dy));
    let duration = distance / speed;
    let mut clock = Instant::now();
    let mut last = [x, y];
    while last != to {
        let before = Instant::now();
        ctl.check(epoch)?;
        clock += before.elapsed();
        let t = (clock.elapsed().as_secs_f64() / duration).min(1.);
        let point = [
            x + (f64::from(dx) * t).round() as i32,
            y + (f64::from(dy) * t).round() as i32,
        ];
        segment(ctl, epoch, last, point)?;
        last = point;
        if let Some(held) = grip.as_deref_mut() {
            held.sample();
        }
        if t < 1. {
            sleep(Duration::from_millis(4));
        }
    }
    await_position(ctl, epoch, to)
}

fn await_position(ctl: &Control, epoch: u64, to: [i32; 2]) -> Result<()> {
    let start = Instant::now();
    while position(ctl)? != to {
        ctl.check(epoch)?;
        let elapsed = start.elapsed();
        ensure!(
            elapsed < Duration::from_millis(60),
            "Cursor did not reach target"
        );
        if elapsed < Duration::from_millis(1) {
            std::thread::yield_now();
        } else {
            sleep(Duration::from_millis(1));
        }
    }
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Turn {
    actions: Vec<Step>,
    #[serde(default)]
    space: String,
    #[serde(default)]
    gesture: Option<bool>,
}

impl Step {
    fn selects_all(&self) -> bool {
        self.op == "press"
            && self
                .key
                .as_deref()
                .and_then(|v| crate::native::parse_keys(v).ok())
                .is_some_and(|chord| {
                    chord
                        == [
                            windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL,
                            b'A' as u16,
                        ]
                })
    }
    fn validate(&self, grid: &Grid) -> Result<()> {
        let op = self.op.as_str();
        ensure!(
            matches!(
                op,
                "move"
                    | "click"
                    | "double"
                    | "hold"
                    | "release"
                    | "drag"
                    | "scroll"
                    | "press"
                    | "type"
                    | "focus"
                    | "wait"
            ),
            "Unknown operation"
        );
        ensure!(
            self.path.len() <= 512 && (self.path.is_empty() || matches!(op, "move" | "drag")),
            "Invalid path"
        );
        ensure!(op != "drag" || !self.path.is_empty(), "Missing drag path");
        ensure!(
            op != "type" || self.text.as_deref().is_some_and(|t| !t.is_empty()),
            "Missing text"
        );
        ensure!(
            op != "scroll" || self.steps.is_some_and(|n| n != 0),
            "Missing scroll amount"
        );
        ensure!(op != "press" || self.key.is_some(), "Missing key");
        ensure!(
            self.track != Some(true) || matches!(op, "drag" | "click"),
            "Tracking needs drag or click"
        );
        ensure!(
            self.replace.is_none() || op == "type",
            "Selection needs type"
        );
        if op == "wait" {
            ensure!(
                self.target.is_none() && (1..=10000).contains(&self.ms.unwrap_or(0)),
                "Expected a bounded pause"
            );
        } else {
            ensure!(
                self.ms.is_none()
                    || op == "release"
                    || (matches!(op, "move" | "hold" | "click" | "drag")
                        && self.key.is_none()
                        && (1..=10000).contains(&self.ms.unwrap_or_default())),
                "Use 1..10000 ms for movement or mouse contact. Omit ms for keys"
            );
        }
        if let Some(keys) = &self.key {
            ensure!(
                matches!(op, "press" | "hold" | "release") && self.button.is_none(),
                "Conflicting controls"
            );
            crate::native::parse_keys(keys)?;
        }
        if let Some(name) = self.button.as_deref() {
            ensure!(
                matches!(name, "left" | "right" | "middle"),
                "Unknown mouse button"
            );
        }
        match (self.x, self.y, self.dx, self.dy) {
            (Some(x), Some(y), None, None) => {
                grid.map(x, y)?;
            }
            (None, None, _, _) => {}
            _ => bail!("Use x,y or relative motion"),
        }
        for p in &self.path {
            grid.map(p.x, p.y)?;
            for modifier in p.hold.iter().chain(&p.release) {
                ensure!(
                    matches!(
                        modifier.to_ascii_lowercase().as_str(),
                        "shift" | "ctrl" | "alt"
                    ),
                    "Invalid waypoint modifier"
                );
            }
        }
        Ok(())
    }
}

pub fn normalize(args: &mut Value) {
    let Some(steps) = args.get_mut("actions").and_then(Value::as_array_mut) else {
        return;
    };
    let mut down = None;
    for i in 0..steps.len() {
        let (head, rest) = steps.split_at_mut(i + 1);
        let s = &mut head[i];
        if s["op"] == "stroke" {
            s["op"] = json!("drag");
            s["track"] = json!(false);
            s["guide"] = json!(false);
        }
        if s["key"] == "" && s["button"].is_string() {
            s.as_object_mut().unwrap().remove("key");
        }
        if !s.is_object() || !s["key"].is_null() {
            continue;
        }
        let b = match s["button"].as_str() {
            None | Some("left") => 1,
            Some("middle") => 2,
            Some("right") => 4,
            _ => continue,
        };
        if s["op"] == "press" && s["button"].is_string() {
            s["op"] =
                json!(if rest
                    .iter()
                    .any(|v| matches!(v["op"].as_str(), Some("release" | "up"))
                        && v["key"].is_null()
                        && (v["button"].is_null() || v["button"] == s["button"]))
                {
                    "down"
                } else {
                    "click"
                });
        }
        match s["op"].as_str() {
            Some("down" | "hold") => {
                s["op"] = json!("hold");
                if s["ms"].is_null() {
                    down = Some(b);
                }
            }
            Some("release" | "up") => {
                s["op"] = json!("release");
                if s["button"].is_null() || down == Some(b) {
                    down = None;
                }
            }
            Some("drag")
                if down == Some(b)
                    && s["x"].is_i64()
                    && s["y"].is_i64()
                    && s["to"].is_null()
                    && s["path"].as_array().is_none_or(Vec::is_empty) =>
            {
                s["op"] = json!("move");
            }
            Some("drag") => {
                if rest.first().is_some_and(|v| v["op"] == "type")
                    && s["track"].is_null()
                    && s["guide"] != true
                {
                    s["track"] = json!(false);
                }
                let stationary = s["path"].as_array().is_none_or(|pts| {
                    pts.is_empty()
                        || (pts.len() == 1
                            && pts[0]["x"] == s["x"]
                            && pts[0]["y"] == s["y"]
                            && pts[0]["hold"].is_null()
                            && pts[0]["release"].is_null())
                });
                if let Some(to) = s["to"]
                    .as_array()
                    .filter(|a| a.len() == 2 && a.iter().all(Value::is_i64))
                {
                    let end = json!({"x":to[0],"y":to[1]});
                    if stationary {
                        s["path"] = json!([end]);
                    } else if let Some(path) = s["path"].as_array_mut() {
                        path.push(end);
                    }
                    s.as_object_mut().unwrap().remove("to");
                } else if stationary
                    && let Some(v) = rest.first()
                    && v["op"] == "release"
                    && v["key"].is_null()
                    && (v["button"].is_null()
                        || v["button"].as_str() == Some(s["button"].as_str().unwrap_or("left")))
                    && v["x"].is_i64()
                    && v["y"].is_i64()
                {
                    s["path"] = json!([{"x":v["x"],"y":v["y"]}]);
                }
            }
            _ => {}
        }
    }
}

pub fn release_only(args: &Value) -> bool {
    args["actions"]
        .as_array()
        .is_some_and(|steps| !steps.is_empty() && steps.iter().all(|s| s["op"] == "release"))
}

#[cfg(test)]
#[test]
fn gesture_endpoints_and_timing() {
    let mut drawing = json!({"actions":[{"op":"stroke","x":12,"y":34,"to":[78,90]}]});
    normalize(&mut drawing);
    assert_eq!(
        drawing["actions"][0],
        json!({"op":"drag","x":12,"y":34,"path":[{"x":78,"y":90}],"track":false,"guide":false})
    );
    for (key, all) in [
        ("Ctrl+A", true),
        ("ctrl+a", true),
        ("Shift+Home", false),
        ("Ctrl+Z", false),
    ] {
        let s: Step = serde_json::from_value(json!({"op":"press","key":key})).unwrap();
        assert_eq!(s.selects_all(), all);
    }
    for steps in [
        json!([{"op":"drag","x":50,"y":100,"to":[600,700]}]),
        json!([{"op":"drag","x":50,"y":100,"path":[{"x":50,"y":100}]},{"op":"release","x":600,"y":700}]),
    ] {
        let mut args = json!({"actions":steps});
        normalize(&mut args);
        assert_eq!(args["actions"][0]["path"], json!([{"x":600,"y":700}]));
        assert!(serde_json::from_value::<Turn>(args).is_ok());
    }
    let mut args = json!({"actions":[{"op":"hold","button":"left","ms":2000},{"op":"release","button":"left"}]});
    normalize(&mut args);
    assert_eq!(args["actions"][0]["ms"], 2000);
    let mut release = json!({"actions":[{"op":"release","x":10,"y":10}]});
    normalize(&mut release);
    assert!(release_only(&release));
    let mut edit = json!({"actions":[{"op":"drag","x":25,"y":90,"to":[120,90]},{"op":"type","text":"Monday"}]});
    normalize(&mut edit);
    assert_eq!(edit["actions"][0]["track"], false);
}

fn edit_selection(expected: Option<&str>) -> Result<()> {
    use windows_sys::Win32::UI::Controls::EM_GETSEL;
    let (_, field) = desktop::focus();
    let mut class = [0u16; 128];
    unsafe {
        let n = GetClassNameW(field, class.as_mut_ptr(), class.len() as i32);
        let name = String::from_utf16_lossy(&class[..n as usize]);
        if !name.split('.').any(|s| s.eq_ignore_ascii_case("edit")) {
            ensure!(
                expected.is_none(),
                "Cannot verify selection in this control"
            );
            return Ok(());
        }
        let send = |msg, w, l| -> Result<usize> {
            let mut v = 0;
            ensure!(
                SendMessageTimeoutW(field, msg, w, l, SMTO_ABORTIFHUNG, 200, &mut v) != 0,
                "Field not responding"
            );
            Ok(v)
        };
        let selection = send(EM_GETSEL, 0, 0)? as u32;
        ensure!(selection != u32::MAX, "Selection too large");
        let (start, end) = ((selection & 65535) as usize, (selection >> 16) as usize);
        if start == end {
            ensure!(expected.is_none(), "Expected selected text");
            return Ok(());
        }
        let text = expected.context("Unexpected selection")?;
        ensure!(
            GetWindowLongW(field, GWL_STYLE) & ES_PASSWORD == 0,
            "Cannot read protected selection"
        );
        let mut buf = vec![0u16; end + 1];
        let n = send(WM_GETTEXT, buf.len(), buf.as_mut_ptr() as isize)?;
        ensure!(
            n >= end
                && start < end
                && buf[start..end].iter().copied().eq(text.encode_utf16())
                && send(EM_GETSEL, 0, 0)? as u32 == selection,
            "Selection differs from expected text"
        );
    }
    Ok(())
}

fn selection(expected: Option<&str>) -> Result<()> {
    use windows::Win32::UI::Accessibility::{IUIAutomationTextPattern, UIA_TextPatternId};
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _com = Com;
        let uia: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        uia.SetConnectionTimeout(400)?;
        uia.SetTransactionTimeout(400)?;
        let focused = uia.GetFocusedElement()?;
        let Ok(pattern) =
            focused.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        else {
            return edit_selection(expected);
        };
        let ranges = pattern.GetSelection()?;
        let n = ranges.Length()?;
        ensure!(n <= 1, "Multiple ranges selected");
        let actual = if n == 0 {
            String::new()
        } else {
            ranges.GetElement(0)?.GetText(4097)?.to_string()
        };
        ensure!(
            expected.is_none_or(|v| !v.is_empty() && v.len() <= 4096)
                && actual == expected.unwrap_or_default(),
            "Selected text differs. Look again before replacing"
        );
        ensure!(
            focused.CurrentHasKeyboardFocus()?.as_bool(),
            "Typing focus lost"
        );
    }
    Ok(())
}

pub fn run(
    ctl: &Control,
    epoch: u64,
    view: &crate::Frame,
    args: Value,
    touched: &AtomicU64,
    grip: &mut Option<crate::motion::Grip>,
    received: Instant,
    queued: Instant,
    call: &str,
    mut clicks: Option<Vec<Option<Track>>>,
) -> Result<Value> {
    let start = Instant::now();
    let turn: Turn =
        serde_json::from_value(args).map_err(|_| anyhow::anyhow!("Invalid input arguments"))?;
    let area = view.area;
    let owner = view.owner;
    let pure_release = turn.actions.iter().all(|s| s.op == "release");
    let grid = match if pure_release {
        "screen"
    } else {
        turn.space.as_str()
    } {
        "" | "screen" => Grid {
            area,
            pixels: false,
        },
        "pixels" => Grid { area, pixels: true },
        "detail" if view.region != area => Grid {
            area: view.region,
            pixels: false,
        },
        _ => bail!("No matching coordinate view"),
    };
    let n = turn.actions.len();
    let local = turn.gesture.unwrap_or(pure_release)
        && (turn.actions.iter().all(|s| {
            matches!(
                s.op.as_str(),
                "press" | "move" | "hold" | "release" | "click" | "double" | "scroll"
            )
        }));
    ensure!((1..=32).contains(&n), "Send 1 to 32 actions");
    for (i, s) in turn.actions.iter().enumerate() {
        ensure!(
            !crate::prompt::enabled() || (s.op != "focus" && s.target.is_none()),
            "Only pointer and keyboard input allowed"
        );
        s.validate(&grid)
            .with_context(|| format!("Invalid action {}", i + 1))?;
    }
    let return_pointer = turn
        .actions
        .iter()
        .rev()
        .find(|s| {
            matches!(
                s.op.as_str(),
                "move" | "click" | "double" | "scroll" | "drag" | "hold" | "release"
            ) && s.key.is_none()
        })
        .is_some_and(|s| {
            matches!(s.op.as_str(), "click" | "double" | "drag" | "release")
                || (s.op == "hold" && s.ms.is_some())
        });
    let mut last = Value::Null;
    let mut completed = 0;
    let mut sent = false;
    let mut lost = Vec::new();
    for (i, step) in turn.actions.into_iter().enumerate() {
        ctl.check(epoch)?;
        if i > 0 && owner != Owner::current() && step.op != "release" {
            last["stopped"] =
                json!("Foreground changed. Remaining actions skipped. Reassess the new window.");
            break;
        }
        ensure!(
            step.op == "release" || area == crate::config::area(),
            "Desktop geometry changed"
        );
        let index = i + 1;
        let op = step.op.clone();
        let selected_all = step.selects_all();
        let points = step.path.len();
        let chars = step.text.as_deref().map_or(0, |v| v.chars().count());
        let begin = Instant::now();
        let origin = ctl.point().ok();
        let baseline = std::cell::OnceCell::new();
        crate::native::pointer_times();
        let bound = clicks.as_mut().and_then(|v| v[i].take());
        let result = execute(ctl, epoch, view, &grid, step, i == 0, grip, bound, || {
            touched.fetch_or(1 << i, SeqCst);
            baseline.get_or_init(|| view.motion.baseline());
        });
        let times = crate::native::pointer_times();
        let lost_target = result.as_ref().is_ok_and(|v| v.get("lost").is_some());
        let ok = result.is_ok() && !lost_target;
        let to = ctl.point().ok();
        if (ok && op != "wait") || baseline.get().is_some() {
            let click = to.filter(|_| matches!(op.as_str(), "click" | "double"));
            view.motion
                .input_sent(baseline.into_inner().flatten(), click);
        }
        let elapsed = begin.elapsed().as_micros();
        let us = |t: Instant| t.duration_since(received).as_micros();
        let first = [times.moved, times.pressed, times.released, times.scrolled]
            .into_iter()
            .flatten()
            .min()
            .map(us);
        crate::config::trace(
            "step",
            &json!({"call":call,"index":index,"op":op,"from":origin,"to":to,"elapsedUs":elapsed,"ok":ok,"lostTarget":lost_target,"frame":view.number,"frameAgeMs":view.at.elapsed().as_millis(),
            "receivedToFirstInputUs":times.first_input.map(us),"receivedToLastInputUs":times.last_input.map(us),
            "receivedToQueueUs":us(queued),"receivedToWorkerUs":us(start),"receivedToStepUs":us(begin),"receivedToFirstPointerUs":first,"receivedToMoveUs":times.moved.map(us),"receivedToDownUs":times.pressed.map(us),"receivedToUpUs":times.released.map(us),"receivedToScrollUs":times.scrolled.map(us)}),
        )?;
        log(
            "step",
            format!(
                "i={index}/{n} op={op} from={origin:?} to={to:?} points={points} chars={chars} us={elapsed} ok={ok} lost={lost_target} rx_pointer_us={first:?} rx_down_us={:?}",
                times.pressed.map(us)
            ),
        );
        last = result
            .with_context(|| format!("Step {index} of {n} failed after {completed} completed"))?;
        if let Some(p) = last.get("lost") {
            lost.push(p.clone());
            completed += 1;
            if clicks.is_none() {
                break;
            }
            continue;
        }
        sent |= op != "wait";
        completed += 1;
        if selected_all && completed < n {
            last["stopped"] = json!(
                "Select All can cover a whole document. Check the highlighted extent before replacing anything. Remaining actions were skipped."
            );
            break;
        }
        if last["heldForReview"] == true {
            break;
        }
    }
    if return_pointer && !pure_release && owner == Owner::current() {
        ctl.park(epoch)?;
    }
    let elapsed = start.elapsed().as_micros();
    log(
        "turn",
        format!("end completed={completed}/{n} us={elapsed}"),
    );
    last["localComplete"] =
        json!(local && lost.is_empty() && completed == n && last["heldForReview"] != true);
    if completed != n && last["heldForReview"] != true {
        ctl.issue(epoch, |input| input.release())?;
    }
    last["stepsRun"] = json!(completed - lost.len() - usize::from(last["heldForReview"] == true));
    if !lost.is_empty() {
        last["lost"] = json!(lost);
        last["reason"] = json!(
            "Could not verify those targets. No contact sent for them. Recheck the new view."
        );
    }
    last["sentAnyInput"] = json!(sent);
    last["skipped"] = json!(n - completed);
    last["elapsedUs"] = json!(elapsed);
    Ok(last)
}

fn drag_leg(
    ctl: &Control,
    epoch: u64,
    owner: Owner,
    grip: &mut Option<crate::motion::Grip>,
    end: [i32; 2],
    speed: f64,
    final_leg: bool,
    due: &mut Instant,
) -> Result<bool> {
    let from = position(ctl)?;
    let distance = f64::from(end[0] - from[0]).hypot(f64::from(end[1] - from[1]));
    let Some(g) = grip.as_mut() else {
        return Ok(false);
    };
    let n = (distance / g.pilot()).ceil().max(1.) as i32;
    let interval = Duration::from_secs_f64(distance / (speed * n as f64));
    let mut prev = from;
    for i in 1..=n {
        let tip = std::array::from_fn(|k| {
            from[k] + (f64::from(end[k] - from[k]) * i as f64 / n as f64).round() as i32
        });
        *due += interval;
        while Instant::now() < *due {
            ctl.check(epoch)?;
            sleep(
                due.saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(4)),
            );
        }
        *due = (*due).max(Instant::now() - interval);
        owner.focused()?;
        segment(ctl, epoch, prev, tip)?;
        prev = tip;
        await_position(ctl, epoch, tip)?;
        let settle = final_leg && i == n;
        let after = tokio::time::Instant::now();
        g.record(after, tip);
        let mut waiting = false;
        while !g.permits(tip, settle, after) {
            if !waiting {
                g.waits += 1;
                waiting = true;
            }
            ctl.check(epoch)?;
            owner.focused()?;
            let left = Duration::from_millis(350).saturating_sub(after.elapsed());
            if left.is_zero() {
                g.waited += after.elapsed();
                crate::config::trace("gripPaused", &g.evidence(tip))?;
                return Ok(false);
            }
            g.wait_for_sample(left.min(Duration::from_millis(16)));
        }
        if waiting {
            let waited = after.elapsed();
            g.waited += waited;
            *due += waited;
        }
        if settle {
            crate::config::trace("gripAtRelease", &g.evidence(tip))?;
        }
    }
    Ok(true)
}

fn execute(
    ctl: &Control,
    epoch: u64,
    view: &crate::Frame,
    grid: &Grid,
    s: Step,
    first: bool,
    grip: &mut Option<crate::motion::Grip>,
    bound: Option<Track>,
    contact: impl Fn(),
) -> Result<Value> {
    let owner = view.owner;
    let op = s.op.as_str();
    let mut guided = false;
    ctl.check(epoch)?;
    if op == "release" {
        ctl.issue(epoch, |i| match (s.key.as_deref(), s.button.as_deref()) {
            (Some(key), None) => i.keys(key, op),
            (None, Some(button)) => i.button(button, op),
            (None, None) => i.release(),
            _ => bail!("Specify key or button"),
        })?;
        return Ok(json!({"inputSent":"release","visualSuccess":null}));
    }
    let owner = owner.context("No foreground app")?;
    owner.focused()?;

    if op == "wait" {
        let end = Instant::now() + Duration::from_millis(s.ms.unwrap_or_default());
        while Instant::now() < end {
            ctl.check(epoch)?;
            owner.focused()?;
            sleep(Duration::from_millis(12).min(end.saturating_duration_since(Instant::now())));
        }
        return Ok(json!({"waitedMs":s.ms}));
    }
    if op == "press" || (op == "hold" && s.key.is_some()) {
        let key = s.key.as_deref().context("Missing key")?;
        ctl.issue(epoch, |i| {
            crate::config::check_keyboard()?;
            contact();
            i.keys(key, op)
        })?;
    } else if op == "type" {
        let text = s.text.context("Missing text")?;
        let (window, focus) = desktop::focus();
        ensure!(
            window as isize == owner.hwnd && !focus.is_null(),
            "No typing focus"
        );
        if first {
            ensure!(view.focus == focus as isize, "Focused field changed");
        }
        if !crate::prompt::enabled() {
            selection(s.replace.as_deref())?;
        }
        ctl.typing(epoch)?;
        let layout =
            unsafe { GetKeyboardLayout(GetWindowThreadProcessId(window, std::ptr::null_mut())) };
        for c in text.replace("\r\n", "\n").chars() {
            owner.focused()?;
            let (fg, now) = desktop::focus();
            ensure!(fg == window, "Typing window changed");
            ensure!(now == focus, "Typing control changed");
            ctl.issue(epoch, |i| {
                contact();
                i.type_char(c, layout)
            })?;
        }
    } else {
        let area = crate::config::area();
        let mut start = match (s.x, s.y, s.dx, s.dy) {
            (Some(x), Some(y), None, None) => grid.map(x, y)?,
            (None, None, dx, dy) => {
                let [x, y] = ctl.point()?;
                [
                    x.saturating_add(dx.unwrap_or(0)),
                    y.saturating_add(dy.unwrap_or(0)),
                ]
            }
            _ => bail!("Use x,y or relative motion"),
        };
        ensure!(area.contains(start[0], start[1]), "Outside desktop");
        let mut path = s
            .path
            .iter()
            .map(|p| grid.map(p.x, p.y))
            .collect::<Result<Vec<_>>>()?;
        let dragging = ctl.dragging(epoch)?;
        let mut band = None;
        let resume = dragging && op == "move" && s.guide;
        if resume && path.is_empty() {
            path.push(start);
            start = position(ctl)?;
        }
        let guide_frame = if s.guide
            && ((op == "drag" && !dragging) || resume)
            && s.path
                .iter()
                .all(|p| p.hold.is_none() && p.release.is_none())
            && !path.is_empty()
        {
            view.motion.latest_image(owner, area).or_else(|| {
                view.motion
                    .snapshot(
                        area,
                        Some(owner),
                        tokio::time::Instant::now() - Duration::from_millis(60),
                    )
                    .ok()
                    .map(|o| o.image)
            })
        } else {
            None
        };
        let intended = start;
        let aimed = s.x.is_some()
            && matches!(
                op,
                "click" | "double" | "hold" | "drag" | "focus" | "scroll" | "move"
            );
        let mut tracking = None;
        ensure!(
            op != "click" || s.track != Some(true) || (aimed && !dragging),
            "Tracked click requires a target and free pointer"
        );
        if aimed
            && !dragging
            && s.track != Some(false)
            && matches!(op, "click" | "double" | "hold" | "drag")
        {
            tracking = bound.or_else(|| {
                view.motion
                    .bind(view, intended, matches!(op, "click" | "double"))
            });
            if guide_frame.is_some()
                && let Some(track) = &mut tracking
            {
                track.center_grip();
            }
            match view.motion.resolve(
                tracking.as_mut(),
                view,
                intended,
                op == "click" && s.track == Some(true),
            ) {
                Ok(target) => start = target,
                Err(reason) => {
                    let _ = crate::config::trace(
                        "lostTrack",
                        &json!({"frame":view.number,"intended":intended,"reason":reason.to_string()}),
                    );
                    return Ok(json!({"lost":[s.x,s.y]}));
                }
            }
        }
        if op == "focus" {
            unsafe {
                use windows_sys::Win32::{
                    Graphics::Gdi::ScreenToClient, UI::Input::KeyboardAndMouse::IsWindowEnabled,
                };
                let mut p = windows_sys::Win32::Foundation::POINT {
                    x: start[0],
                    y: start[1],
                };
                let window = owner.hwnd as _;
                ensure!(ScreenToClient(window, &mut p) != 0, "No client point");
                let child = ChildWindowFromPointEx(window, p, CWP_SKIPINVISIBLE);
                ensure!(
                    !child.is_null() && IsWindowEnabled(child) != 0,
                    "Field disabled or covered"
                );
                CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
                let _com = Com;
                let el = element(start, s.target.as_deref())?;
                ensure!(
                    el.CurrentIsEnabled()?.as_bool() && el.CurrentIsKeyboardFocusable()?.as_bool(),
                    "Control cannot take focus"
                );
                owner.focused()?;
                ctl.check(epoch)?;
                el.SetFocus()?;
                let deadline = Instant::now() + Duration::from_millis(150);
                while Owner::current().is_none() && Instant::now() < deadline {
                    ctl.check(epoch)?;
                    sleep(Duration::from_millis(8));
                }
                owner.focused()?;
                ensure!(el.CurrentHasKeyboardFocus()?.as_bool(), "Focus was denied");
                return Ok(json!({"inputSent":"focus","focused":true}));
            }
        }
        let button = s.button.as_deref().unwrap_or("left");

        owner.focused()?;
        let timed = s.ms.filter(|_| op == "move" && path.is_empty());
        let direct = !dragging && timed.is_none();
        ctl.aim(epoch, direct.then_some(start))?;
        if direct {
            await_position(ctl, epoch, start)?;
        } else if position(ctl)? != start {
            let speed = if let Some(ms) = timed {
                let from = position(ctl)?;
                f64::from(from[0] - start[0]).hypot(f64::from(from[1] - start[1])) * 1000.
                    / ms as f64
            } else {
                1450.
            };
            move_to(ctl, epoch, start, speed, grip.as_mut().filter(|_| dragging))?;
        }
        if let Some(label) = s.target.as_deref() {
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
                let _com = Com;
                element(start, Some(label))?;
            }
        }
        owner.focused()?;
        ensure!(position(ctl)? == start, "Contact point changed");
        let mut hit_window = None;
        if !crate::config::scoped()
            && op != "move"
            && view.bounds.is_some_and(|r| r.contains(start[0], start[1]))
        {
            let hit = unsafe {
                WindowFromPoint(windows_sys::Win32::Foundation::POINT {
                    x: start[0],
                    y: start[1],
                })
            };
            let root = unsafe { GetAncestor(hit, GA_ROOT) };
            let same_root = root as isize == owner.hwnd;
            hit_window = Some(hit);
            ensure!(
                same_root,
                "Another window covers the target. Leave unrelated windows alone."
            );
        }
        let actual = position(ctl)?;
        let pressed = Instant::now();
        match op {
            "click" | "double" | "hold" if op != "hold" || s.ms.is_some() => {
                ctl.issue(epoch, |i| {
                    ensure!(position(ctl)? == start, "Pointer moved before press");
                    contact();
                    i.button(button, "down")
                })?;
                if let Some(ms) = s.ms {
                    let until = Instant::now() + Duration::from_millis(ms);
                    while Instant::now() < until {
                        if ctl.epoch() != epoch || owner.focused().is_err() {
                            break;
                        }
                        sleep(
                            Duration::from_millis(3)
                                .min(until.saturating_duration_since(Instant::now())),
                        );
                    }
                }
                ctl.issue(epoch, |i| i.button(button, "release"))?;
                view.motion.contact(start);
                if op == "double" {
                    sleep(Duration::from_millis(45));
                    ctl.issue(epoch, |i| {
                        ensure!(position(ctl)? == start, "Pointer moved before second press");
                        contact();
                        i.button(button, "down")
                    })?;
                    ctl.issue(epoch, |i| i.button(button, "release"))?;
                }
            }
            "hold" | "drag" => {
                let before = view.motion.grip(start, tracking.as_ref());
                ctl.issue(epoch, |i| {
                    ensure!(position(ctl)? == start, "Pointer moved before hold");
                    contact();
                    i.button(button, "hold")
                })?;
                *grip = before;
                view.motion.contact(start);
            }
            "scroll" => ctl.issue(epoch, |i| {
                ensure!(position(ctl)? == start, "Pointer moved before scroll");
                contact();
                i.scroll(s.steps.context("Missing wheel steps")?, s.horizontal)
            })?,
            _ => {}
        }
        if let Some(hit) = hit_window {
            crate::config::trace(
                "window",
                &json!({"sameRoot":true,"sameProcess":Owner::of(hit as isize).is_some_and(|o|o.pid==owner.pid),"point":start}),
            )?;
        }
        if aimed && tracking.is_none() {
            crate::config::trace(
                "directAim",
                &json!({"frame":view.number,"op":op,"point":start}),
            )?;
        }
        if let Some(track) = &tracking {
            track.report(&view.motion, intended, start, pressed)?;
        }
        crate::config::trace(
            "aim",
            &json!({"op":op,"intended":intended,"matched":start,"posted":crate::config::scoped().then_some(actual),"actual":(!crate::config::scoped()).then_some(actual),"sinceContactUs":pressed.elapsed().as_micros()}),
        )?;
        if let Some(now) = guide_frame
            && let Some((&goal, hints)) = path.split_last()
        {
            let began = Instant::now();
            if let Some(route) = crate::guide::trace(&now, start, goal, hints) {
                path = route;
                band = crate::guide::Band::read(&now, &path);
                guided = true;
            }
            ctl.check(epoch)?;
            crate::config::trace(
                "guide",
                &json!({"frame":view.number,"elapsedUs":began.elapsed().as_micros(),"followed":guided,"path":path}),
            )?;
        }
        let speed = if matches!(op, "drag" | "move")
            && let Some(ms) = s.ms
        {
            let length: f64 = std::iter::once(&start)
                .chain(&path)
                .zip(&path)
                .map(|(a, b)| f64::from(a[0] - b[0]).hypot(f64::from(a[1] - b[1])))
                .sum();
            (length * 1000. / ms as f64).clamp(1., 12000.)
        } else {
            1450.
        };
        let check_grip =
            resume || (op == "drag" && (s.guide || s.track.unwrap_or(tracking.is_some())));
        let mut paused = false;
        let mut added = Vec::new();
        let last = path.len().saturating_sub(1);
        let mut ahead = path.clone();
        let mut due = Instant::now();
        for index in 0..path.len() {
            ctl.check(epoch)?;
            owner.focused()?;
            if let Some(guide) = &band
                && index + 4 < last
                && let Some(now) = view.motion.latest_image(owner, area)
            {
                let check = index + 4;
                let center = guide.center(&now, &path, check);
                if center != path[check] {
                    ahead[check] = center;
                    let _ = crate::config::trace(
                        "guideUpdate",
                        &json!({"index":check,"before":path[check],"now":center}),
                    );
                }
            }
            let end = ahead[index];
            if check_grip {
                if !drag_leg(ctl, epoch, owner, grip, end, speed, index == last, &mut due)? {
                    paused = true;
                    break;
                }
            } else {
                move_to(
                    ctl,
                    epoch,
                    end,
                    speed,
                    grip.as_mut().filter(|_| dragging || op == "drag"),
                )?;
            }
            if s.path.is_empty() || guided && index != last {
                continue;
            }
            let p = &s.path[if guided { 0 } else { index }];
            if let Some(key) = &p.release {
                ctl.issue(epoch, |i| i.keys(key, "release"))?;
            }
            if let Some(key) = &p.hold {
                ctl.issue(epoch, |i| {
                    if !i.keys.contains(&crate::native::parse_keys(key)?[0]) {
                        added.push(key.as_str());
                    }
                    i.keys(key, "hold")
                })?;
            }
        }
        if op == "drag" && !paused {
            ctl.issue(epoch, |i| i.button(button, "release"))?;
        }
        for key in added.into_iter().rev() {
            ctl.issue(epoch, |i| i.keys(key, "release"))?;
        }
        if paused {
            return Ok(
                json!({"inputSent":"partial drag","heldForReview":true,"button":button,"followedGuide":guided,"reason":"Inspect the held object. Move to continue, release to drop, or start a fresh drag to regrip. For a curved guide use guide=true.","visualSuccess":null}),
            );
        }
    }
    ctl.check(epoch)?;
    let Ok([x, y]) = ctl.point() else {
        return Ok(json!({"inputSent":op,"visualSuccess":null}));
    };
    let area = crate::config::area();
    let mut receipt = json!({"inputSent":op,"visualSuccess":null,"x":((x-area.x)*1000+(area.w-1)/2)/(area.w-1).max(1),"y":((y-area.y)*1000+(area.h-1)/2)/(area.h-1).max(1)});
    if s.guide {
        receipt["followedGuide"] = json!(guided);
    }
    Ok(receipt)
}
