use anyhow::{Context, Result, ensure};
use std::{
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
static TRACE: std::sync::OnceLock<(PathBuf, Owner, Area)> = std::sync::OnceLock::new();
static TRACE_START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
static EVENTS: std::sync::OnceLock<std::sync::Mutex<(BufWriter<fs::File>, usize)>> =
    std::sync::OnceLock::new();

pub fn bind(owner: Owner, dir: Option<PathBuf>) -> Result<Area> {
    let area = owner.bounds()?;
    ensure!(
        area.w >= 100 && area.h >= 100 && owner.pid != std::process::id(),
        "Invalid target"
    );
    if let Some(path) = dir {
        fs::create_dir_all(&path)?;
        let writer = BufWriter::new(fs::File::create_new(path.join("events.jsonl"))?);
        let _ = TRACE_START.set(std::time::Instant::now());
        let _ = EVENTS.set(std::sync::Mutex::new((writer, 0)));
        let _ = TRACE.set((path, owner, area));
    }
    check_scope(owner, area)?;
    Ok(area)
}

pub fn check_scope(owner: Owner, area: Area) -> Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
    ensure!(
        Owner::of(owner.hwnd) == Some(owner)
            && owner.bounds()? == area
            && unsafe { IsWindowVisible(owner.hwnd as _) != 0 && IsIconic(owner.hwnd as _) == 0 },
        "Target closed, minimized or moved"
    );
    Ok(())
}
pub fn tracing() -> bool {
    TRACE.get().is_some()
}
pub fn packet(session: u32, direction: &str, packet: &serde_json::Value) -> Result<()> {
    if let Some((dir, _, _)) = TRACE.get() {
        static WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = WRITER.lock().unwrap();
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("wire.jsonl"))?;
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        writeln!(f, "[{session},\"{direction}\",{packet},{ms}]")?;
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
    ensure!(out.1 + line.len() <= 16 * 1024 * 1024, "Trace full");
    out.0.write_all(line.as_bytes())?;
    out.1 += line.len();
    if matches!(event, "step" | "decision" | "verdict") {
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
    if tracing() {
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

pub async fn probe_barrier() -> Result<()> {
    if let Some((dir, _, _)) = TRACE.get()
        && std::env::var_os("DARK_IDLE_PROBE").is_some()
    {
        fs::write(dir.join("probe"), [])?;
        tokio::time::timeout(std::time::Duration::from_secs(12), async {
            while !dir.join("resume").is_file() {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .context("Idle observer unavailable")?;
    }
    Ok(())
}
