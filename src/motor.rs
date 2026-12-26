use crate::{
    config::log,
    control::Control,
    desktop::{self, Area, Owner},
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
        "view":{"type":"INTEGER"}
    }}})
}

pub fn expand_clicks(args: &mut Value) -> Option<usize> {
    let xy = args["xy"].as_array()?;
    if !(2..=24).contains(&xy.len())
        || xy.len() % 2 != 0
        || xy.iter().any(|v| v.as_u64().is_none_or(|n| n > 1000))
    {
        return None;
    }
    let mut actions = Vec::new();
    for pair in xy.chunks_exact(2) {
        let action = json!({"op":"click","x":pair[0],"y":pair[1]});
        if !actions.contains(&action) {
            actions.push(action);
        }
    }
    let count = actions.len();
    *args = json!({});
    args["actions"] = Value::Array(actions);
    Some(count)
}

pub fn tool() -> Value {
    json!({
        "name":"input", "behavior":"NON_BLOCKING",
        "description":"Execute the known sequence in one call. drag and stroke hold from x,y along the literal path and release at to. Untimed holds persist.",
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
            "replace":{"type":"STRING","description":"type with x,y and replace selects the full line at that point and checks its original text. Without x,y checks the existing selection."},
            "to":{"type":"ARRAY","description":"Final destination [x,y]","items":{"type":"INTEGER"}},
            "path":{"type":"ARRAY","description":"Waypoints and modifier changes","items":{"type":"OBJECT","properties":{"x":{"type":"INTEGER"},"y":{"type":"INTEGER"},"hold":{"type":"STRING"},"release":{"type":"STRING"}},"required":["x","y"]}},
            "button":{"type":"STRING","enum":["left","middle","right"],"description":"Default left. Bare release frees all."},
            "key":{"type":"STRING","description":"press, hold or release key or chord such as Shift+End"},
            "text":{"type":"STRING","description":"Only for type. Omit x,y for current focus. Providing x,y clicks first."},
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

fn segment(ctl: &Control, epoch: u64, from: [i32; 2], to: [i32; 2]) -> Result<()> {
    let n = ((from[0] - to[0]).abs().max((from[1] - to[1]).abs()) + 1) / 2;
    for i in 1..=n {
        let p = std::array::from_fn::<_, 2, _>(|k| from[k] + (to[k] - from[k]) * i / n);
        ctl.move_to(epoch, p[0], p[1])?;
    }
    Ok(())
}

fn move_to(ctl: &Control, epoch: u64, to: [i32; 2], speed: f64, clock: &mut Instant) -> Result<()> {
    let [x, y] = ctl.point()?;
    let (dx, dy) = (to[0] - x, to[1] - y);
    let distance = f64::from(dx).hypot(f64::from(dy));
    let duration = distance / speed;
    let mut last = [x, y];
    while last != to {
        let before = Instant::now();
        ctl.check(epoch)?;
        *clock += before.elapsed();
        let t = (clock.elapsed().as_secs_f64() / duration).min(1.);
        let point = [
            x + (f64::from(dx) * t).round() as i32,
            y + (f64::from(dy) * t).round() as i32,
        ];
        segment(ctl, epoch, last, point)?;
        last = point;
        if t < 1. {
            sleep(
                Duration::from_millis(4)
                    .min(Duration::from_secs_f64(duration).saturating_sub(clock.elapsed())),
            );
        }
    }
    if duration.is_finite() {
        *clock += Duration::from_secs_f64(duration);
    }
    ctl.check(epoch)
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
                    chord.len() == 2
                        && chord[0] == windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL
                        && chord[1] == b'A' as u16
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
            op == "type" || self.text.as_deref().unwrap_or_default().is_empty(),
            "Text needs a separate type action in an active editor"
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
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                    VK_CONTROL, VK_MENU, VK_SHIFT,
                };
                ensure!(
                    matches!(
                        crate::native::parse_keys(modifier)?.as_slice(),
                        [VK_SHIFT | VK_CONTROL | VK_MENU]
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
        if s["op"] == "move"
            && s["x"].is_null()
            && s["y"].is_null()
            && s["to"].as_array().is_some_and(|v| v.len() == 2)
        {
            let to = s["to"].take();
            s.as_object_mut().unwrap().remove("to");
            s["x"] = to[0].clone();
            s["y"] = to[1].clone();
        }
        if s["op"] == "stroke" {
            s["op"] = json!("drag");
        }
        if s["op"] == "press"
            && s["replace"].is_string()
            && s["text"].is_string()
            && s["key"].is_null()
        {
            s["op"] = json!("type");
        }
        if s["op"] == "press"
            && s["key"].is_null()
            && s["button"].is_null()
            && s["text"].is_string()
        {
            s["key"] = s["text"].take();
        }
        if s["key"] == "" && s["button"].is_string() {
            s.as_object_mut().unwrap().remove("key");
        }
        if s["key"].is_string() {
            match s["op"].as_str() {
                Some("down" | "keydown" | "key_down") => s["op"] = json!("hold"),
                Some("up" | "keyup" | "key_up") => s["op"] = json!("release"),
                _ => {}
            }
        }
        if s["op"] == "press" && s["key"].is_string() && s["button"] == "left" {
            s.as_object_mut().unwrap().remove("button");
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
        if s["op"] == "press" && s["button"].is_null() && s["x"].is_i64() && s["y"].is_i64() {
            s["button"] = json!("left");
        }
        if s["op"] == "press"
            && s["button"].is_null()
            && rest.first().is_some_and(|v| v["op"] == "move")
            && rest
                .iter()
                .any(|v| v["op"] == "release" && v["key"].is_null())
        {
            s["button"] = json!("left");
        }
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
                if s["x"].is_null()
                    && s["y"].is_null()
                    && s["dx"].is_null()
                    && s["dy"].is_null()
                    && let Some(first) = s["path"].as_array().and_then(|v| v.first()).cloned()
                    && first["x"].is_i64()
                    && first["y"].is_i64()
                {
                    s["x"] = first["x"].clone();
                    s["y"] = first["y"].clone();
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
                        if path
                            .last()
                            .is_none_or(|p| p["x"] != end["x"] || p["y"] != end["y"])
                        {
                            path.push(end);
                        }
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
    for i in (0..steps.len()).rev() {
        let s = &mut steps[i];
        if s["op"] == "type" && s["x"].is_i64() && s["y"].is_i64() {
            let click = json!({"op":"click","x":s["x"].take(),"y":s["y"].take()});
            if !s["replace"].is_string() {
                steps.insert(i, click);
                continue;
            }
            steps.splice(
                i..i,
                [
                    click,
                    json!({"op":"press","key":"End"}),
                    json!({"op":"press","key":"Shift+Home"}),
                ],
            );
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
    let mut entry = json!({"actions":[{"op":"type","text":"hi","x":12,"y":7}]});
    normalize(&mut entry);
    assert_eq!(entry["actions"][0], json!({"op":"click","x":12,"y":7}));
    assert_eq!(entry["actions"][1]["op"], "type");
    let mut line =
        json!({"actions":[{"op":"type","replace":"before","text":"after","x":321,"y":678}]});
    normalize(&mut line);
    assert_eq!(line["actions"][0]["x"], 321);
    assert_eq!(line["actions"][2]["key"], "Shift+Home");
    assert_eq!(line["actions"][3]["replace"], "before");
    let mut aliases =
        json!({"actions":[{"op":"down","key":"Shift_L"},{"op":"up","key":"Shift_L"}]});
    normalize(&mut aliases);
    assert_eq!(aliases["actions"][0]["op"], "hold");
    assert_eq!(aliases["actions"][1]["op"], "release");
    let mut keys = json!({"actions":[{"op":"press","text":"Shift_L+End"}]});
    normalize(&mut keys);
    assert_eq!(keys["actions"][0]["key"], "Shift_L+End");
    let mut full =
        json!({"actions":[{"op":"drag","path":[{"x":10,"y":90},{"x":20,"y":80}],"to":[20,80]}]});
    normalize(&mut full);
    assert_eq!(full["actions"][0]["x"], 10);
    assert_eq!(full["actions"][0]["path"].as_array().unwrap().len(), 2);
    let mut drawing = json!({"actions":[{"op":"stroke","x":12,"y":34,"to":[78,90]}]});
    normalize(&mut drawing);
    assert_eq!(
        drawing["actions"][0],
        json!({"op":"drag","x":12,"y":34,"path":[{"x":78,"y":90}]})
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
    assert_eq!(edit["actions"][0]["path"][0]["x"], 120);
}

fn same_selection(actual: &str, expected: &str) -> bool {
    if actual == expected {
        return true;
    }
    if actual.starts_with(' ')
        || expected.starts_with(' ')
        || actual.ends_with(' ')
        || expected.ends_with(' ')
    {
        return false;
    }
    actual
        .split(' ')
        .filter(|v| !v.is_empty())
        .eq(expected.split(' ').filter(|v| !v.is_empty()))
}

#[test]
fn selection_spacing_preserves_boundaries() {
    assert!(same_selection("one  two", "one two"));
    for other in [
        "one two ", "one", " one two", "one\ntwo", "one\ttwo", "One two", "onetwo",
    ] {
        assert!(!same_selection(other, "one two"));
    }
}

fn editor_class(field: windows_sys::Win32::Foundation::HWND) -> Option<bool> {
    let mut class = [0u16; 128];
    let n = unsafe { GetClassNameW(field, class.as_mut_ptr(), class.len() as i32) };
    let name = String::from_utf16_lossy(&class[..n as usize]).to_ascii_lowercase();
    name.split('.').find_map(|s| {
        if s.starts_with("richedit") {
            Some(true)
        } else if s == "edit" {
            Some(false)
        } else {
            None
        }
    })
}

fn selection(expected: Option<&str>, line: bool) -> Result<bool> {
    use windows_sys::Win32::UI::Controls::{EM_GETSEL, EM_LINEFROMCHAR};
    let root = crate::config::prepare_keyboard()?;
    let (fg, field) = desktop::focus();
    ensure!(
        fg as isize == root.hwnd && !field.is_null(),
        "Keyboard target changed"
    );
    if let Some(rich) = editor_class(field) {
        let send = |msg, w, l| -> Result<usize> {
            let mut value = 0;
            ensure!(
                unsafe { SendMessageTimeoutW(field, msg, w, l, SMTO_ABORTIFHUNG, 200, &mut value) }
                    != 0,
                "Field not responding"
            );
            Ok(value)
        };
        let began = Instant::now();
        let range = loop {
            let value = send(EM_GETSEL, 0, 0)? as u32;
            let empty = (value & 65535) == (value >> 16);
            if empty != (line || expected.is_some()) || began.elapsed() >= Duration::from_millis(60)
            {
                break value;
            }
            ensure!(desktop::focus().1 == field, "Selection focus changed");
            std::thread::yield_now();
        };
        ensure!(range != u32::MAX, "Selection too large");
        let (start, end) = ((range & 65535) as usize, (range >> 16) as usize);
        let single = send(EM_LINEFROMCHAR, start, 0)? == send(EM_LINEFROMCHAR, end, 0)?;
        crate::config::trace(
            "selection",
            &json!({"waitUs":began.elapsed().as_micros(),"units":end.saturating_sub(start),"singleLine":single,"lineCommand":line,"expected":expected.is_some()}),
        )?;
        if expected.is_none() && !line {
            ensure!(
                start == end,
                "Verify selected text with replace before changing it"
            );
            return Ok(false);
        }
        ensure!(
            start < end
                && end - start <= 4096
                && unsafe { GetWindowLongW(field, GWL_STYLE) } & ES_PASSWORD == 0,
            "Cannot verify selection"
        );
        let mut buf = vec![0u16; end * 2 + 1];
        let len = send(WM_GETTEXT, buf.len(), buf.as_mut_ptr() as isize)?;
        buf.truncate(len);
        if rich {
            let mut cr = false;
            buf.retain(|&unit| {
                let skip = cr && unit == 10;
                cr = unit == 13;
                !skip
            });
        }
        ensure!(
            buf.len() >= end && send(EM_GETSEL, 0, 0)? as u32 == range,
            "Selection changed"
        );
        let selected = String::from_utf16(&buf[start..end])?;
        let content = selected
            .strip_suffix('\r')
            .filter(|v| rich && !v.contains(['\n', '\r']) && !v.is_empty())
            .unwrap_or(&selected);
        if let Some(old) = expected {
            ensure!(
                same_selection(content, old),
                "Selected text differs. Check the highlighted range and include its labels"
            );
        } else {
            ensure!(
                line && !content.contains(['\n', '\r']),
                "Selection includes other lines"
            );
        }
        return Ok(content.len() != selected.len());
    }
    ensure!(desktop::focus() == (fg, field), "Keyboard focus changed");
    let line_selection = line;
    use windows::Win32::UI::Accessibility::{IUIAutomationTextPattern, UIA_TextPatternId};
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _com = Com;
        let uia: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        uia.SetConnectionTimeout(400)?;
        uia.SetTransactionTimeout(400)?;
        let focused = uia.GetFocusedElement()?;
        ensure!(desktop::focus() == (fg, field), "Keyboard focus changed");
        let Ok(pattern) =
            focused.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        else {
            ensure!(
                expected.is_none() && !line,
                "Cannot verify selection in this control"
            );
            return Ok(false);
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
                && ((!line_selection || !actual.is_empty())
                    && same_selection(&actual, expected.unwrap_or_default())
                    || (line_selection
                        && expected.is_none()
                        && !actual.is_empty()
                        && !actual.contains(['\r', '\n']))),
            "Selected text differs. Look again before replacing"
        );
        ensure!(
            focused.CurrentHasKeyboardFocus()?.as_bool(),
            "Typing focus lost"
        );
    }
    Ok(false)
}

pub fn run(
    ctl: &Control,
    epoch: u64,
    view: &crate::Frame,
    args: Value,
    touched: &AtomicU64,
    received: Instant,
    queued: Instant,
    call: &str,
) -> Result<Value> {
    let start = Instant::now();
    let turn: Turn =
        serde_json::from_value(args).map_err(|_| anyhow::anyhow!("Invalid input arguments"))?;
    let area = view.area;
    let mut owner = view.owner;
    crate::config::begin_batch(owner);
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
    let mut last = Value::Null;
    let mut completed = 0;
    let mut sent = false;
    let mut typed = Vec::new();
    let mut keyboard_pending = false;
    let mut previous_key = Vec::new();
    let mut line_selection = false;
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
        let begin = Instant::now();
        if keyboard_pending
            && matches!(
                op.as_str(),
                "click" | "double" | "drag" | "scroll" | "focus" | "hold"
            )
            && step.key.is_none()
            && !ctl.dragging(epoch)?
        {
            let at = tokio::time::Instant::now();
            let observed = view.motion.feedback(area, owner, at)?;
            crate::config::trace(
                "keyboardToPointer",
                &json!({"waitUs":at.elapsed().as_micros(),"frameAgeUs":observed.at.elapsed().as_micros()}),
            )?;
            ctl.check(epoch)?;
            keyboard_pending = false;
        }
        keyboard_pending |= op == "type" || op == "press";
        let selected_all = step.selects_all();
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            VK_BACK, VK_DELETE, VK_END, VK_HOME, VK_SHIFT,
        };
        let key = step
            .key
            .as_deref()
            .filter(|_| op == "press")
            .map(crate::native::parse_keys)
            .transpose()?
            .unwrap_or_default();
        let line = line_selection;
        line_selection = matches!(
            (previous_key.as_slice(), key.as_slice()),
            ([VK_HOME], [VK_SHIFT, VK_END]) | ([VK_END], [VK_SHIFT, VK_HOME])
        );
        if matches!(key.as_slice(), [VK_BACK | VK_DELETE]) {
            ensure!(
                !selection(None, line).context("Check selected range before deleting")?,
                "Selection includes a line ending. Type a replacement directly"
            );
        }
        previous_key = key;
        let points = step.path.len();
        let chars = step.text.as_deref().map_or(0, |v| v.chars().count());
        if op == "type" {
            typed.push(
                step.text
                    .as_deref()
                    .unwrap_or_default()
                    .chars()
                    .take(100)
                    .collect::<String>(),
            );
        }
        let origin = ctl.point().ok();
        let baseline = std::cell::OnceCell::new();
        crate::native::pointer_times();
        let result = execute(ctl, epoch, view, owner, &grid, step, i == 0, line, || {
            touched.fetch_or(1 << i, SeqCst);
            baseline.get_or_init(|| view.motion.baseline());
        });
        let times = crate::native::pointer_times();
        let ok = result.is_ok();
        let to = ctl.point().ok();
        if (ok && op != "wait") || baseline.get().is_some() {
            let click = to.filter(|_| matches!(op.as_str(), "click" | "double"));
            view.motion
                .input_sent(baseline.into_inner().flatten(), click, op == "type");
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
            &json!({"call":call,"index":index,"op":op,"from":origin,"to":to,"elapsedUs":elapsed,"ok":ok,"frame":view.number,"frameAgeMs":view.at.elapsed().as_millis(),
            "receivedToFirstInputUs":times.first_input.map(us),"receivedToLastInputUs":times.last_input.map(us),
            "receivedToQueueUs":us(queued),"receivedToWorkerUs":us(start),"receivedToStepUs":us(begin),"receivedToFirstPointerUs":first,"receivedToMoveUs":times.moved.map(us),"receivedToDownUs":times.pressed.map(us),"receivedToUpUs":times.released.map(us),"receivedToScrollUs":times.scrolled.map(us)}),
        )?;
        log(
            "step",
            format!(
                "i={index}/{n} op={op} from={origin:?} to={to:?} points={points} chars={chars} us={elapsed} ok={ok} rx_pointer_us={first:?} rx_down_us={:?}",
                times.pressed.map(us)
            ),
        );
        last = result
            .with_context(|| format!("Step {index} of {n} failed after {completed} completed"))?;
        if matches!(op.as_str(), "click" | "double")
            && let Some(previous) = owner
        {
            ctl.check(epoch)?;
            owner = Some(crate::config::finish_click(previous)?);
        }
        sent |= op != "wait";
        completed += 1;
        if selected_all && completed < n {
            last["stopped"] = json!(
                "Select All can cover a whole document. Check the highlighted extent before replacing anything. Remaining actions were skipped."
            );
            break;
        }
    }
    let elapsed = start.elapsed().as_micros();
    log(
        "turn",
        format!("end completed={completed}/{n} us={elapsed}"),
    );
    last["localComplete"] = json!(local && completed == n);
    if completed != n {
        ctl.issue(epoch, |input| input.release())?;
    }
    if !typed.is_empty() {
        last["textAttempted"] = json!(typed);
    }
    last["stepsRun"] = json!(completed);
    last["sentAnyInput"] = json!(sent);
    last["skipped"] = json!(n - completed);
    last["elapsedUs"] = json!(elapsed);
    Ok(last)
}

fn execute(
    ctl: &Control,
    epoch: u64,
    view: &crate::Frame,
    owner: Option<Owner>,
    grid: &Grid,
    s: Step,
    first: bool,
    line_selection: bool,
    contact: impl Fn(),
) -> Result<Value> {
    let op = s.op.as_str();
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
        let owner = crate::config::prepare_keyboard()?;
        let (window, focus) = desktop::focus();
        ensure!(
            window as isize == owner.hwnd && !focus.is_null(),
            "Keyboard target changed before typing"
        );
        if first && view.focus != 0 {
            ensure!(view.focus == focus as isize, "Focused field changed");
        }
        selection(s.replace.as_deref(), line_selection)?;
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
        let start = match (s.x, s.y, s.dx, s.dy) {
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
        let path = s
            .path
            .iter()
            .map(|p| grid.map(p.x, p.y))
            .collect::<Result<Vec<_>>>()?;
        let dragging = ctl.dragging(epoch)?;
        let intended = start;
        let aimed = s.x.is_some()
            && matches!(
                op,
                "click" | "double" | "hold" | "drag" | "focus" | "scroll" | "move"
            );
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
        if !direct && ctl.point()? != start {
            let speed = if let Some(ms) = timed {
                let from = ctl.point()?;
                f64::from(from[0] - start[0]).hypot(f64::from(from[1] - start[1])) * 1000.
                    / ms as f64
            } else {
                1450.
            };
            move_to(ctl, epoch, start, speed, &mut Instant::now())?;
        }
        if let Some(label) = s.target.as_deref() {
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
                let _com = Com;
                element(start, Some(label))?;
            }
        }
        owner.focused()?;
        ensure!(ctl.point()? == start, "Contact point changed");
        let mut hit_window = None;
        if !crate::config::scoped()
            && op != "move"
            && (if Some(owner) == view.owner {
                view.bounds
            } else {
                owner.bounds().ok()
            })
            .is_some_and(|r| r.contains(start[0], start[1]))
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
        let posted = ctl.point()?;
        let pressed = Instant::now();
        match op {
            "click" | "double" | "hold" if op != "hold" || s.ms.is_some() => {
                ctl.issue(epoch, |i| {
                    ensure!(ctl.point()? == start, "Pointer moved before press");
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
                if op == "double" {
                    ctl.check(epoch)?;
                    ctl.issue(epoch, |i| {
                        ensure!(ctl.point()? == start, "Pointer moved before second press");
                        contact();
                        i.button(button, "double")
                    })?;
                    ctl.issue(epoch, |i| i.button(button, "release"))?;
                }
            }
            "hold" | "drag" => {
                ctl.issue(epoch, |i| {
                    ensure!(ctl.point()? == start, "Pointer moved before hold");
                    contact();
                    i.button(button, "hold")
                })?;
            }
            "scroll" => ctl.issue(epoch, |i| {
                ensure!(ctl.point()? == start, "Pointer moved before scroll");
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
        if aimed {
            crate::config::trace(
                "directAim",
                &json!({"frame":view.number,"op":op,"point":start}),
            )?;
        }
        crate::config::trace(
            "aim",
            &json!({"op":op,"intended":intended,"matched":start,"posted":crate::config::scoped().then_some(posted),"sinceContactUs":pressed.elapsed().as_micros()}),
        )?;
        let speed = if matches!(op, "drag" | "move")
            && let Some(ms) = s.ms
        {
            let length: f64 = std::iter::once(&start)
                .chain(&path)
                .zip(&path)
                .map(|(a, b)| f64::from(a[0] - b[0]).hypot(f64::from(a[1] - b[1])))
                .sum();
            length * 1000. / ms as f64
        } else {
            1450.
        };
        let mut added = Vec::new();
        let mut clock = Instant::now();
        for (index, &end) in path.iter().enumerate() {
            ctl.check(epoch)?;
            owner.focused()?;
            move_to(ctl, epoch, end, speed, &mut clock)?;
            let p = &s.path[index];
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
        if op == "drag" {
            ctl.issue(epoch, |i| i.button(button, "release"))?;
        }
        for key in added.into_iter().rev() {
            ctl.issue(epoch, |i| i.keys(key, "release"))?;
        }
    }
    ctl.check(epoch)?;
    let Ok([x, y]) = ctl.point() else {
        return Ok(json!({"inputSent":op,"visualSuccess":null}));
    };
    let area = crate::config::area();
    let receipt = json!({"inputSent":op,"visualSuccess":null,"x":((x-area.x)*1000+(area.w-1)/2)/(area.w-1).max(1),"y":((y-area.y)*1000+(area.h-1)/2)/(area.h-1).max(1)});
    Ok(receipt)
}
