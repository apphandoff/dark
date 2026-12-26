use crate::{
    canvas::{Canvas, Text, rect},
    desktop::{self, Area, Dib, check},
};
use anyhow::{Result, ensure};
use std::{
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    core::w,
};

#[derive(Default, Clone)]
struct View {
    status: &'static str,
    held: String,
    line: String,
    revision: u64,
    level: f32,
    acting: bool,
    feedback: Option<Instant>,
    point: Option<[i32; 2]>,
    typing: bool,
    down: bool,
    hit: Option<Instant>,
}
#[derive(Default)]
struct Shared {
    view: Mutex<View>,
    sprite: Mutex<(i32, Vec<desktop::Pixel>)>,
    done: AtomicBool,
    ready: AtomicBool,
    stop: tokio::sync::Notify,
    shown: tokio::sync::Notify,
}
struct Handle {
    state: Arc<Shared>,
    tx: mpsc::SyncSender<()>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Handle {
    fn drop(&mut self) {
        self.state.done.store(true, Relaxed);
        let _ = self.tx.try_send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
#[derive(Clone)]
pub struct Overlay(Arc<Handle>);
impl Overlay {
    pub fn start() -> Result<Self> {
        let (tx, rx) = mpsc::sync_channel(1);
        let state = Arc::new(Shared::default());
        state.view.lock().unwrap().status = "Connecting";
        let shared = state.clone();
        let thread = std::thread::Builder::new()
            .name("overlay".into())
            .spawn(move || {
                while !shared.done.load(Relaxed) {
                    match render(&shared, &rx) {
                        Ok(()) => break,
                        Err(e) => {
                            shared.ready.store(false, Relaxed);
                            crate::config::log("overlay", format!("{e:#}"));
                            std::thread::sleep(Duration::from_secs(1));
                        }
                    }
                }
            })?;
        Ok(Self(Arc::new(Handle {
            state,
            tx,
            thread: Some(thread),
        })))
    }
    fn update(&self, f: impl FnOnce(&mut View)) {
        f(&mut self.0.state.view.lock().unwrap());
        let _ = self.0.tx.try_send(());
    }
    pub async fn ready(&self) {
        while !self.0.state.ready.load(Relaxed) {
            self.0.state.shown.notified().await;
        }
    }
    pub async fn stopped(&self) {
        self.0.state.stop.notified().await;
    }
    pub fn status(&self, s: &'static str) {
        self.update(|v| v.status = s)
    }
    pub fn acting(&self, a: bool) {
        self.update(|v| v.acting = a)
    }
    pub fn feedback(&self) {
        self.update(|v| {
            v.feedback = Some(Instant::now());
        });
    }
    pub fn line(&self, text: &str) {
        self.update(|v| {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            v.feedback = None;
            v.line = text;
            v.revision += 1;
        })
    }
    pub fn held(&self, s: &str) {
        self.update(|v| v.held = s.into())
    }
    pub fn level(&self, value: f32) {
        let mut v = self.0.state.view.lock().unwrap();
        let value = if value < 0.022 {
            0.
        } else {
            (value.sqrt() * 16.).round() / 16.
        };
        if v.level != value {
            v.level = value;
            let _ = self.0.tx.try_send(());
        }
    }
    pub fn tip(&self) -> Option<[i32; 2]> {
        self.0.state.view.lock().unwrap().point
    }
    pub fn pointer(&self, point: Option<[i32; 2]>, down: bool, hit: bool) {
        self.update(|v| {
            v.typing = false;
            v.point = point;
            v.down = down;
            if hit {
                v.hit = Some(Instant::now())
            }
            if point.is_none() {
                v.hit = None;
            }
        });
    }
    pub fn typing(&self) {
        self.update(|v| v.typing = v.point.is_some() && !v.down);
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
        WM_NCHITTEST => HTCLIENT as _,
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}
struct Window(HWND);
impl Window {
    fn new(stop: bool) -> Result<Self> {
        unsafe {
            let class = WNDCLASSW {
                hInstance: windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null()),
                lpfnWndProc: Some(proc),
                lpszClassName: w!("dark.Overlay"),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(std::io::Error::last_os_error().into());
            }
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | if stop { 0 } else { WS_EX_TRANSPARENT }
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE,
                class.lpszClassName,
                w!("dark"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                class.hInstance,
                null(),
            );
            check((!hwnd.is_null()) as i32, "Overlay")?;
            let window = Self(hwnd);
            check(
                SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE),
                "Exclude overlay",
            )?;
            Ok(window)
        }
    }
    fn show(&self, x: i32, y: i32, w: i32, h: i32, dib: &Dib) -> Result<()> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as _,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as _,
        };
        unsafe {
            check(
                UpdateLayeredWindow(
                    self.0,
                    null_mut(),
                    &POINT { x, y },
                    &SIZE { cx: w, cy: h },
                    dib.dc,
                    &POINT::default(),
                    0,
                    &blend,
                    ULW_ALPHA,
                ),
                "Overlay bitmap",
            )?;
            if IsWindowVisible(self.0) == 0 {
                ShowWindow(self.0, SW_SHOWNOACTIVATE);
            }
        }
        Ok(())
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

fn block(c: &Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, k: f32, a: f32) {
    for i in 1..=10 {
        let pad = i as f32 * k;
        c.fill(
            rect(x - pad, y - pad + 3. * k, w + 2. * pad, h + 2. * pad),
            r + pad,
            0x151527,
            a * (0.036 - 0.003 * i as f32),
        );
    }
    c.fill(rect(x, y, w, h), r, 0xfffdf8, 0.94 * a);
    c.fill(
        rect(x + k, y + k, w - 2. * k, h - 2. * k),
        r - k,
        0xfff8ef,
        0.26 * a,
    );
}
struct Reply {
    words: Vec<(Text, f32, f32)>,
    width: f32,
    height: f32,
    start: Instant,
}
impl Reply {
    fn new(c: &Canvas, text: &str, k: f32, limit: f32) -> Result<Self> {
        let mut words = Vec::new();
        let (mut x, mut y, mut row, mut width) = (0f32, 0f32, 0f32, 0f32);
        for word in text.split_whitespace() {
            let t = c.layout(word, 14. * k, limit, false)?;
            if x > 0. && x + t.width > limit {
                x = 0.;
                y += row + 2. * k;
                row = 0.;
            }
            row = row.max(t.height);
            width = width.max(x + t.width);
            let next = x + t.width + 3.7 * k;
            words.push((t, x, y));
            x = next;
        }
        Ok(Self {
            words,
            width: width + 30. * k,
            height: y + row + 20. * k,
            start: Instant::now(),
        })
    }
    fn draw(&self, c: &Canvas, center: f32, bottom: f32, k: f32) -> bool {
        let time = self.start.elapsed().as_secs_f32();
        let fade = (1. - (time - 3.1 - self.words.len() as f32 * 0.24) / 0.24).clamp(0., 1.);
        if fade == 0. {
            return false;
        }
        let appear = 1. - (1. - time / 0.14).max(0.).powi(3);
        let width = self.width * (0.9 + 0.1 * appear) * (0.96 + 0.04 * fade);
        let y = bottom + (1. - fade) * 4. * k;
        block(
            c,
            center - width / 2.,
            y,
            width,
            self.height,
            14. * k,
            k,
            appear * fade,
        );
        for (i, (word, x, dy)) in self.words.iter().enumerate() {
            let t = ((time - i as f32 * 0.036) / 0.120).clamp(0., 1.);
            if t <= 0. {
                break;
            }
            c.text(
                word,
                center - self.width / 2. + 15. * k + x,
                y + 10. * k + dy + 4. * k * (1. - t).powi(2),
                0x222132,
                fade * (1. - (1. - t).powi(2)),
            );
        }
        true
    }
}

fn render(shared: &Shared, rx: &mpsc::Receiver<()>) -> Result<()> {
    let panel = Window::new(false)?;
    let stop = Window::new(true)?;
    let pointer = Window::new(false)?;
    let (work, scale) = desktop::monitor()?;
    let k = scale.clamp(0.75, 4.);
    let center = (work.left + work.right) / 2;
    let limit = ((work.right - work.left) as f32 - 80. * k)
        .min(406. * k)
        .max(80. * k);
    let sw = (limit + 72. * k).ceil() as i32;
    let sh = (470. * k).ceil() as i32;
    let c = Canvas::new(Area {
        x: 0,
        y: 0,
        w: sw,
        h: sh,
    })?;
    let mut surface = Dib::new(sw, sh)?;
    let mut sprite = Dib::new(192, 192)?;
    let n = (22. * k).round() as i32;
    let mut control = Dib::new(n, n)?;
    c.paint(&mut control, n, n, || {
        let d = n as f32;
        c.fill(rect(0., 0., d, d), d / 2., 0x252438, 1.);
        c.fill(
            rect(d * 0.30, d * 0.30, d * 0.4, d * 0.4),
            2. * k,
            0xfffdf9,
            1.,
        );
    })?;
    let start = Instant::now();
    let mut check_at = start;
    let mut last_draw = start;
    let mut last_pose = None;
    let mut label = None;
    let mut title = String::new();
    let mut width = 0f32;
    let mut reply = None::<Reply>;
    let mut revision = 0;
    let mut last_line = String::new();
    let mut last_button = None;
    let mut saved_feedback = false;
    let mut last_point = None;
    let mut last_sprite = None;
    let mut press = 0f32;
    let mut energy = 0f32;
    let mut pose = 0f32;
    let mut redraw = true;
    let mut previous = Instant::now();
    while !shared.done.load(Relaxed) {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT || (msg.hwnd == stop.0 && msg.message == WM_LBUTTONDOWN) {
                    shared.stop.notify_one();
                }
                DispatchMessageW(&msg);
            }
        }
        let now = Instant::now();
        if now >= check_at {
            let (area, dpi) = desktop::monitor()?;
            if scale != dpi
                || area.left != work.left
                || area.top != work.top
                || area.right != work.right
            {
                anyhow::bail!("Display changed")
            }
            check_at = now + Duration::from_secs(1);
        }
        let dt = (now - previous).as_secs_f32().min(0.04);
        previous = now;
        let v = shared.view.lock().unwrap().clone();
        let mut fast = false;
        if let Some([x, y]) = v.point {
            let p = POINT { x, y };
            let mut dpi = 96;
            unsafe {
                use windows_sys::Win32::UI::HiDpi::*;
                let mut other = 96;
                GetDpiForMonitor(
                    MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST),
                    MDT_EFFECTIVE_DPI,
                    &mut dpi,
                    &mut other,
                );
            }
            let d = (dpi as f32 / 96.).clamp(0.75, 4.);
            let tip = (5. * d).ceil() as i32;
            let size = tip * 9;
            let hit = v.hit.is_some_and(|t| t.elapsed().as_millis() < 65);
            let goal = if hit {
                1.
            } else if v.down {
                0.68
            } else {
                0.
            };
            press += (goal - press) * (dt * 34.).min(1.);
            fast = hit || (goal - press).abs() > 0.01;
            let key = (dpi, (press * 32.).round() as i32, v.typing);
            if last_sprite != Some(key) {
                c.paint(&mut sprite, size, size, || {
                    c.cursor(tip as f32, tip as f32, d * (1. - press * 0.135))
                })?;
                if v.typing {
                    for pixel in sprite.pixels() {
                        for channel in pixel {
                            *channel /= 4;
                        }
                    }
                }
                let pixels = sprite
                    .pixels()
                    .chunks_exact(192)
                    .take(size as usize)
                    .flat_map(|row| row[..size as usize].iter().copied())
                    .collect();
                *shared.sprite.lock().unwrap() = (tip, pixels);
                pointer.show(p.x - tip, p.y - tip, size, size, &sprite)?;
                last_sprite = Some(key);
            } else if last_point != Some((p.x, p.y)) {
                unsafe {
                    check(
                        SetWindowPos(
                            pointer.0,
                            HWND_TOPMOST,
                            p.x - tip,
                            p.y - tip,
                            0,
                            0,
                            SWP_NOACTIVATE | SWP_NOSIZE,
                        ),
                        "Pointer",
                    )?;
                }
            }
            last_point = Some((p.x, p.y));
        } else if last_sprite.take().is_some() {
            unsafe {
                ShowWindow(pointer.0, SW_HIDE);
            }
            press = 0.;
            last_point = None;
        }
        let connected = v.status == "Listening";
        let reporting = v
            .feedback
            .is_some_and(|at| at.elapsed() < Duration::from_millis(1450))
            && matches!(v.status, "Listening" | "Waiting");
        let next = if reporting {
            if v.held.is_empty() {
                "Feedback".into()
            } else {
                format!("Feedback · Holding {}", v.held)
            }
        } else if !v.held.is_empty() {
            format!("Holding {}", v.held)
        } else if v.acting {
            "Working".into()
        } else {
            v.status.into()
        };
        if next != title {
            label = Some(c.layout(&next, 15. * k, limit, true)?);
            title = next;
            redraw = true;
        }
        if revision != v.revision {
            revision = v.revision;
            let prior = reply.take();
            if !v.line.is_empty() {
                let mut next = Reply::new(&c, &v.line, k, limit)?;
                if let Some(old) = prior
                    && v.line.starts_with(&last_line)
                {
                    next.start = old.start;
                    if next.words.len() > old.words.len() {
                        let delay = Duration::from_secs_f32(old.words.len() as f32 * 0.036 + 0.12);
                        next.start = next.start.max(Instant::now() - delay);
                    }
                }
                reply = Some(next);
            }
            last_line = v.line;
            redraw = true;
        }
        let label = label.as_ref().unwrap();
        let target = (label.width + 58. * k).max(122. * k);
        if width == 0. {
            width = target;
        }
        let approach = |val: &mut f32, goal: f32| {
            *val += (goal - *val) * (1. - (-dt * 24.).exp());
            if (*val - goal).abs() < 0.008 {
                *val = goal;
            }
            *val != goal
        };
        let resizing = approach(&mut width, target);
        let moving = approach(&mut pose, if v.acting { 1. } else { 0. });
        let hearing = approach(&mut energy, if connected { v.level } else { 0. });
        let breath = if connected {
            (start.elapsed().as_secs_f32() * 1.42).sin()
        } else {
            0.
        };
        let size = (85. + breath * 0.85 + energy * 4.2 - pose * 4.) * k;
        let y = (8. + pose * 3. - energy * 3.5) * k;
        let now_pose = (
            (size * 4.).round() as i32,
            (y * 4.).round() as i32,
            connected,
        );
        let animate = reply.as_ref().is_some_and(|r| {
            let elapsed = r.start.elapsed().as_secs_f32();
            elapsed < 0.19 + r.words.len() as f32 * 0.036
                || elapsed > 3.1 + r.words.len() as f32 * 0.24
        });
        fast |= resizing || moving || hearing || animate;
        let capture_panel =
            reporting && !saved_feedback && crate::config::scoped() && !animate && !resizing;
        if redraw
            || capture_panel
            || ((last_pose != Some(now_pose) || resizing || width != target || animate)
                && last_draw.elapsed().as_millis() >= 14)
        {
            let pill_h = (label.height + 14. * k).max(38. * k);
            let top = 78. * k;
            let cy = top + pill_h / 2.;
            let bottom = top + pill_h + 10. * k;
            let w = (((width
                .max(target)
                .max(reply.as_ref().map_or(0., |r| r.width))
                + 24. * k)
                / 2.)
                .ceil() as i32
                * 2)
            .min(sw);
            let h = ((bottom + 16. * k + reply.as_ref().map_or(0., |r| r.height)).ceil() as i32)
                .min(sh);
            let mid = w as f32 / 2.;
            let mut live = false;
            c.paint(&mut surface, w, h, || {
                let left = mid - width / 2.;
                block(&c, left, top, width, pill_h, pill_h / 2., k, 1.);
                c.text(
                    label,
                    left + 15. * k,
                    cy - label.height / 2. - 0.5 * k,
                    0x242234,
                    (1. - (target - width).max(0.) / (16. * k)).clamp(0., 1.),
                );
                c.emblem(
                    rect(mid - size / 2., y, size, size),
                    if connected || v.acting { 1. } else { 0.73 },
                );
                if let Some(r) = &reply {
                    live = r.draw(&c, mid, bottom, k);
                }
            })?;
            panel.show(center - w / 2, work.top, w, h, &surface)?;
            if reporting && crate::config::scoped() && redraw {
                let _ = crate::config::trace(
                    "overlay",
                    &serde_json::json!({"status":"Feedback","position":[center-w/2,work.top],"size":[w,h]}),
                );
            }
            let button = (
                center + (width / 2. - 19. * k).round() as i32 - n / 2,
                work.top + cy.round() as i32 - n / 2,
            );
            if last_button != Some(button) {
                stop.show(button.0, button.1, n, n, &control)?;
                last_button = Some(button);
            }
            if capture_panel {
                saved_feedback = true;
                if let Err(e) = crate::config::feedback_panel(
                    &mut surface,
                    &mut control,
                    (button.0 - center + w / 2, button.1 - work.top),
                    w,
                    h,
                ) {
                    crate::config::log("overlay", e);
                }
            }
            if !shared.ready.swap(true, Relaxed) {
                shared.shown.notify_one();
            }
            last_pose = Some(now_pose);
            last_draw = Instant::now();
            redraw = !live && reply.is_some();
            if !live {
                reply = None;
            }
        }
        let delay = if fast {
            15
        } else if v.point.is_some() && v.acting {
            8
        } else {
            60
        };
        let _ = rx.recv_timeout(Duration::from_millis(delay));
    }
    Ok(())
}

pub struct Encoded {
    pub decision: Vec<u8>,
    pub video: Option<Vec<u8>>,
}

impl Overlay {
    pub fn holds(&self) -> String {
        self.0.state.view.lock().unwrap().held.clone()
    }
    pub fn capture(
        &self,
        clean: &desktop::Scene,
        region: Area,
        tip: Option<[i32; 2]>,
        video_budget: Option<usize>,
    ) -> Result<Encoded> {
        let a = clean.area;
        ensure!(
            self.0.state.ready.load(Relaxed) && desktop::interactive() && a.w > 0 && a.h > 0,
            "No visible desktop"
        );
        crate::config::check_scope()?;
        let mut native = Dib::new(a.w, a.h)?;
        native.pixels().copy_from_slice(&clean.pixels);
        if let Some([x, y]) = tip
            && self.tip().is_some()
        {
            let sprite = self.0.state.sprite.lock().unwrap();
            let side = sprite.0 * 9;
            let pixels = native.pixels();
            for (i, src) in sprite.1.iter().enumerate() {
                let u = x - sprite.0 + i as i32 % side;
                let v = y - sprite.0 + i as i32 / side;
                if a.contains(u, v) {
                    let dst = &mut pixels[((v - a.y) * a.w + u - a.x) as usize];
                    for c in 0..3 {
                        dst[c] = src[c]
                            .saturating_add((dst[c] as u16 * (255 - src[3] as u16) / 255) as u8);
                    }
                }
            }
        }
        Self::encode(&native, a, region, video_budget)
    }
    fn encode(native: &Dib, a: Area, region: Area, video_budget: Option<usize>) -> Result<Encoded> {
        let mut limit = region.w.max(region.h);
        if region == a {
            limit = limit.min(1280);
        }
        let mut decision = None;
        let mut quality = if region != a { 91 } else { 79 };
        loop {
            let scale = (limit as f64 / f64::from(region.w.max(region.h))).min(1.);
            let w = ((region.w as f64 * scale).round() as i32).max(1);
            let h = ((region.h as f64 * scale).round() as i32).max(1);
            let mut dib = Dib::new(w, h)?;
            unsafe {
                check(SetStretchBltMode(dib.dc, HALFTONE), "Screen scaling")?;
                SetBrushOrgEx(dib.dc, 0, 0, null_mut());
                check(
                    StretchBlt(
                        dib.dc,
                        0,
                        0,
                        w,
                        h,
                        native.dc,
                        region.x - a.x,
                        region.y - a.y,
                        region.w,
                        region.h,
                        SRCCOPY,
                    ),
                    "Scale desktop",
                )?;
                check(GdiFlush(), "Screen flush")?;
            }
            let mut rgb = Vec::with_capacity((w * h * 3) as usize);
            for &[b, g, r, _] in dib.pixels().iter() {
                rgb.extend_from_slice(&[r, g, b]);
            }
            let mut jpeg = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, quality).encode(
                &rgb,
                w as _,
                h as _,
                image::ExtendedColorType::Rgb8,
            )?;
            let Some(budget) = video_budget.filter(|b| jpeg.len() > *b && limit > 360) else {
                return Ok(match decision {
                    Some(full) => Encoded {
                        decision: full,
                        video: Some(jpeg),
                    },
                    None => Encoded {
                        decision: jpeg,
                        video: None,
                    },
                });
            };
            limit = ((limit as f64 * (budget as f64 / jpeg.len() as f64).sqrt()) as i32)
                .min(limit * 4 / 5)
                .max(360);
            decision.get_or_insert(jpeg);
            quality = if region != a { 76 } else { 61 };
        }
    }
}

#[test]
fn video_pressure_preserves_decision_pixels() -> Result<()> {
    let area = Area {
        x: 0,
        y: 0,
        w: 960,
        h: 540,
    };
    let mut native = Dib::new(area.w, area.h)?;
    for (i, px) in native.pixels().iter_mut().enumerate() {
        *px = [i as u8, (i / 19) as u8, (i / 71) as u8, 255];
    }
    let direct = Overlay::encode(&native, area, area, None)?;
    let periodic = Overlay::encode(&native, area, area, Some(32000))?;
    let video = periodic.video.unwrap();
    let image = image::load_from_memory(&direct.decision)?;
    assert_eq!((image.width(), image.height()), (960, 540));
    assert!(direct.video.is_none());
    assert!(video.len() < direct.decision.len());
    assert!(direct.decision == periodic.decision);
    eprintln!(
        "decision_bytes={} video_bytes={}",
        direct.decision.len(),
        video.len()
    );
    Ok(())
}
