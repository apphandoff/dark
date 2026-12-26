use anyhow::{Context, Result, ensure};
use std::{
    cell::Cell,
    fs,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

pub fn root() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    for dir in exe
        .ancestors()
        .skip(1)
        .chain(std::iter::once(&*std::env::current_dir()?))
    {
        if dir.join(".env").is_file() {
            return Ok(dir.to_path_buf());
        }
        if dir.join("Cargo.toml").is_file() {
            break;
        }
    }
    anyhow::bail!("Place .env beside dark.exe")
}

#[derive(Clone)]
pub struct Key(String);
impl Key {
    pub fn value(&self) -> &str {
        &self.0
    }
}
pub(crate) fn parse(source: &str) -> Result<Vec<Key>> {
    let mut out = Vec::<Key>::new();
    for line in source.trim_start_matches('\u{FEFF}').lines() {
        let line = line
            .trim()
            .strip_prefix("export ")
            .unwrap_or(line.trim())
            .trim_start();
        let Some((name, raw)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim().to_ascii_uppercase();
        if !name.starts_with("GEMINI_API_") && !name.starts_with("GEMINI_LIVE_") {
            continue;
        }
        let value = raw
            .split('#')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches(['"', '\''])
            .trim();
        if value.is_empty() || out.iter().any(|k| k.value() == value) {
            continue;
        }
        ensure!(
            value.bytes().all(|b| b.is_ascii_graphic()),
            "Invalid Gemini key characters"
        );
        out.push(Key(value.to_owned()));
    }
    ensure!(!out.is_empty(), "No GEMINI_API_* keys in .env");
    let _ = SECRETS.set(out.clone());
    Ok(out)
}
pub fn keys(dir: &Path) -> Result<Vec<Key>> {
    parse(&fs::read_to_string(dir.join(".env")).context("Cannot read .env")?)
}

static SECRETS: std::sync::OnceLock<Vec<Key>> = std::sync::OnceLock::new();

use crate::desktop::{Area, Owner};
use windows_sys::Win32::{
    Foundation::HWND,
    System::Threading::{AttachThreadInput, GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::SetFocus,
        WindowsAndMessaging::{
            GA_ROOT, GetAncestor, GetWindowThreadProcessId, IsChild, SetForegroundWindow,
        },
    },
};
static TRACE: std::sync::OnceLock<(PathBuf, Owner, Area)> = std::sync::OnceLock::new();
static TRACE_START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
static EVENTS: std::sync::OnceLock<std::sync::Mutex<(BufWriter<fs::File>, usize)>> =
    std::sync::OnceLock::new();

pub fn start_trace() -> Result<()> {
    TRACE_START.get_or_init(std::time::Instant::now);
    let dir = std::env::var_os("DARK_TRACE").context("Scoped trial directory missing")?;
    let pid: u32 = std::env::var("DARK_TRACE_PID")?.parse()?;
    let dir = PathBuf::from(dir);
    fs::create_dir(&dir)?;
    let hwnd: isize = std::env::var("DARK_TRACE_HWND")?.parse()?;
    let owner = Owner::of(hwnd).context("Trial window unavailable")?;
    ensure!(
        owner.pid == pid && pid != std::process::id(),
        "Trial window and process do not match"
    );
    let area = owner.bounds()?;
    ensure!(area.w >= 128 && area.h >= 128, "Invalid trial window");
    EVENTS
        .set(std::sync::Mutex::new((
            BufWriter::with_capacity(512 * 1024, fs::File::create_new(dir.join("events.jsonl"))?),
            0,
        )))
        .map_err(|_| anyhow::anyhow!("Trial already started"))?;
    TRACE
        .set((dir, owner, area))
        .map_err(|_| anyhow::anyhow!("Trial already started"))?;
    check_scope()
}

static STOPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn stop_trace_input() {
    STOPPED.store(true, std::sync::atomic::Ordering::SeqCst);
}
pub fn check_scope() -> Result<()> {
    if let Some((_, owner, area)) = TRACE.get() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
        ensure!(
            !STOPPED.load(std::sync::atomic::Ordering::SeqCst)
                && Owner::of(owner.hwnd) == Some(*owner)
                && Some(*owner) == Owner::current()
                && owner.bounds()? == *area
                && unsafe {
                    IsWindowVisible(owner.hwnd as _) != 0 && IsIconic(owner.hwnd as _) == 0
                },
            "Left the capture window"
        );
    }
    Ok(())
}

pub fn check_keyboard() -> Result<()> {
    let _ = prepare_keyboard()?;
    Ok(())
}

pub fn area() -> Area {
    TRACE
        .get()
        .map_or_else(crate::desktop::virtual_screen, |(_, _, a)| *a)
}

thread_local! {
    static KEYBOARD_TARGET:Cell<Option<(Owner,Option<Owner>)>>=const { Cell::new(None) };
}
pub fn begin_batch(owner: Option<Owner>) {
    KEYBOARD_TARGET.set(owner.map(|root| (root, None)));
}
pub fn set_keyboard_target(root: Owner, target: Owner) {
    KEYBOARD_TARGET.set(Some((root, Some(target))));
}

pub fn finish_click(previous: Owner) -> Result<Owner> {
    let Some((root, Some(_))) = KEYBOARD_TARGET.get() else {
        return Ok(previous);
    };
    if root == previous {
        return Ok(previous);
    }
    ensure!(
        !scoped() && Owner::current().is_some_and(|w| w == previous || w == root),
        "Foreground changed during click"
    );
    focus_keyboard(true)
}

pub fn window() -> Option<Owner> {
    TRACE.get().map(|(_, owner, _)| *owner)
}

pub fn prepare_keyboard() -> Result<Owner> {
    focus_keyboard(false)
}

fn focus_keyboard(activate: bool) -> Result<Owner> {
    check_scope()?;
    let (root, child) = KEYBOARD_TARGET.get().context("No keyboard target")?;
    ensure!(
        Owner::of(root.hwnd) == Some(root) && window().is_none_or(|w| w == root),
        "Keyboard target closed"
    );
    ensure!(
        activate || Owner::current() == Some(root),
        "Keyboard target is no longer foreground"
    );
    let target = child.unwrap_or(root);
    let h = target.hwnd as HWND;
    ensure!(
        Owner::of(target.hwnd) == Some(target)
            && unsafe { GetAncestor(h, GA_ROOT) } as isize == root.hwnd,
        "Keyboard target changed"
    );
    let ready = || {
        let (fg, focus) = crate::desktop::focus();
        fg as isize == root.hwnd
            && !focus.is_null()
            && unsafe { GetAncestor(focus, GA_ROOT) } as isize == root.hwnd
            && (target == root || h == focus || unsafe { IsChild(h, focus) } != 0)
    };
    if ready() {
        return Ok(root);
    }
    unsafe {
        let thread = GetCurrentThreadId();
        let gui = GetWindowThreadProcessId(h, std::ptr::null_mut());
        let foreground = GetWindowThreadProcessId(
            windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow(),
            std::ptr::null_mut(),
        );
        let joined = activate
            && foreground != 0
            && foreground != gui
            && foreground != thread
            && AttachThreadInput(thread, foreground, 1) != 0;
        let attached = thread != gui && AttachThreadInput(thread, gui, 1) != 0;
        if activate && Owner::foreground() != Some(root) {
            SetForegroundWindow(root.hwnd as HWND);
        }
        if Owner::foreground() == Some(root) && !ready() {
            SetFocus(h);
        }
        if attached {
            AttachThreadInput(thread, gui, 0);
        }
        if joined {
            AttachThreadInput(thread, foreground, 0);
        }
        trace(
            "keyboardFocus",
            &serde_json::json!({"attached":attached,"joined":joined,"foreground":Owner::foreground()==Some(root),"focused":ready()}),
        )?;
    }
    ensure!(ready(), "Keyboard focus denied");
    Ok(root)
}

pub fn still(name: &str, scene: &crate::desktop::Scene) -> Result<()> {
    if let Some((dir, _, a)) = TRACE.get() {
        ensure!(*a == scene.area, "Unexpected image size");
        let mut rgb = Vec::with_capacity(scene.pixels.len() * 3);
        for &[b, g, r, _] in &scene.pixels {
            rgb.extend_from_slice(&[r, g, b])
        }
        let path = dir.parent().context("Trial directory")?.join(name);
        if !path.exists() {
            image::save_buffer(&path, &rgb, a.w as u32, a.h as u32, image::ColorType::Rgb8)?;
        }
    }
    Ok(())
}

pub fn scoped() -> bool {
    TRACE.get().is_some()
}
static POSTED: std::sync::Mutex<Vec<(u128, i32, i32, u8, u32)>> = std::sync::Mutex::new(Vec::new());

pub fn posted(msg: u32, [x, y]: [i32; 2], buttons: u8) {
    let mut points = POSTED.lock().unwrap();
    if points.len() < 100000 {
        let us = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros();
        points.push((us, x, y, buttons, msg));
    }
}

pub fn save_pointer() -> Result<()> {
    use std::io::Write;
    let Some((dir, _, _)) = TRACE.get() else {
        return Ok(());
    };
    trace(
        "pointerRoutes",
        &serde_json::json!({"sharedEvents":crate::native::shared_events(),"postedEvents":POSTED.lock().unwrap().len()}),
    )?;
    let mut csv = std::io::BufWriter::new(std::fs::File::create(dir.join("posted.csv"))?);
    writeln!(csv, "unix_us,x,y,buttons,message")?;
    for (us, x, y, b, m) in std::mem::take(&mut *POSTED.lock().unwrap()) {
        writeln!(csv, "{us},{x},{y},{b},{m}")?;
    }
    csv.flush()?;
    Ok(())
}
pub fn trial_clicks() -> bool {
    static FIVE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    scoped()
        && *FIVE
            .get_or_init(|| std::env::var_os("DARK_TRIAL_STOP").is_some_and(|v| v == "five-clicks"))
}

pub fn frame(number: u64, jpeg: &[u8]) -> Result<()> {
    if let Some((dir, _, _)) = TRACE.get() {
        fs::write(dir.join(format!("{number:02}.jpg")), jpeg)?;
    }
    Ok(())
}

pub fn video_frame(number: u64, jpeg: &[u8]) -> Result<()> {
    if let Some((dir, _, _)) = TRACE.get() {
        fs::write(dir.join(format!("{number:02}.video.jpg")), jpeg)?;
    }
    Ok(())
}

pub fn feedback_panel(
    panel: &mut crate::desktop::Dib,
    stop: &mut crate::desktop::Dib,
    offset: (i32, i32),
    w: i32,
    h: i32,
) -> Result<()> {
    let Some((dir, _, _)) = TRACE.get() else {
        return Ok(());
    };
    let path = dir.join("feedback.png");
    let stride = panel.width;
    let pixels = panel.pixels();
    let n = stop.width;
    let button = stop.pixels();
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut p = pixels[(y * stride + x) as usize];
            let (u, v) = (x - offset.0, y - offset.1);
            if (0..n).contains(&u) && (0..n).contains(&v) {
                let q = button[(v * n + u) as usize];
                for i in 0..4 {
                    p[i] = q[i].saturating_add((p[i] as u16 * (255 - q[3] as u16) / 255) as u8);
                }
            }
            let c = |i: usize| (255 * p[i] as u16 / p[3].max(1) as u16).min(255) as u8;
            rgba.extend_from_slice(&[c(2), c(1), c(0), p[3]]);
        }
    }
    image::save_buffer(path, &rgba, w as u32, h as u32, image::ColorType::Rgba8)?;
    Ok(())
}

pub fn trace(event: &str, data: &serde_json::Value) -> Result<()> {
    trace_at(event, data, std::time::Instant::now())
}

pub fn trace_at(event: &str, data: &serde_json::Value, instant: std::time::Instant) -> Result<()> {
    let Some(events) = EVENTS.get() else {
        return Ok(());
    };
    let elapsed = instant
        .saturating_duration_since(*TRACE_START.get().context("Missing trace origin")?)
        .as_micros();
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis();
    let mut line = serde_json::json!({"ms":at,"us":elapsed,"event":event,"data":data}).to_string();
    for key in SECRETS.get().into_iter().flatten() {
        line = line.replace(key.value(), "[redacted]");
    }
    line.push('\n');
    let mut out = events.lock().unwrap();
    ensure!(out.1 + line.len() <= 512 * 1024, "Trace full");
    out.0.write_all(line.as_bytes())?;
    out.1 += line.len();
    if event == "hand" {
        out.0.flush()?;
    }
    Ok(())
}

pub fn finish_trace() -> Result<()> {
    if let Some(events) = EVENTS.get() {
        events.lock().unwrap().0.flush()?;
    }
    Ok(())
}

pub fn log(subsystem: &str, detail: impl std::fmt::Display) {
    use std::{sync::Mutex, time::SystemTime};
    static LOG: Mutex<Option<(BufWriter<fs::File>, usize)>> = Mutex::new(None);
    let mut message = detail.to_string();
    for key in SECRETS.get().into_iter().flatten() {
        message = message.replace(key.value(), "[redacted]");
    }
    let clean = message
        .split_whitespace()
        .map(|part| {
            if part.len() > 40 || part.contains("AIza") || part.contains("key=") {
                "[redacted]"
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let time = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let line = format!(
        "{time} {subsystem} {}\n",
        clean.chars().take(640).collect::<String>()
    );
    if scoped() {
        let _ = trace("runtime", &serde_json::json!(line.trim()));
    }
    let Ok(mut sink) = LOG.lock() else { return };
    if sink.is_none() {
        let Some(home) = std::env::var_os("LOCALAPPDATA") else {
            return;
        };
        let dir = PathBuf::from(home).join("dark");
        let _ = fs::create_dir_all(&dir);
        let Ok(file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .write(true)
            .open(dir.join("dark.log"))
        else {
            return;
        };
        let Ok(meta) = file.metadata() else { return };
        *sink = Some((
            BufWriter::with_capacity(32 * 1024, file),
            meta.len() as usize,
        ));
    }
    let (file, len) = sink.as_mut().unwrap();
    if *len + line.len() > 128 * 1024 {
        if file.flush().is_err() || file.get_ref().set_len(0).is_err() {
            *sink = None;
            return;
        }
        *len = 0;
    }
    let defer = subsystem == "step" || (subsystem == "tool" && clean.starts_with("received "));
    if file.write_all(line.as_bytes()).is_ok() && (defer || file.flush().is_ok()) {
        *len += line.len()
    } else {
        *sink = None;
    }
}
