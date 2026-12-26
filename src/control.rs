use crate::{desktop::check, hid, native::Input, overlay::Overlay};
use anyhow::{Result, ensure};
use std::{
    cell::OnceCell,
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::SeqCst},
        mpsc,
    },
    thread,
};
use tokio::sync::Notify;
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
        UI::{
            Input::{KeyboardAndMouse::VK_ESCAPE, *},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

pub const MARK: usize = 0x4441524b;
pub static LAST_DOWN: Mutex<Option<(std::time::Instant, [i32; 2])>> = Mutex::new(None);
pub struct State {
    epoch: AtomicU64,
    paused: AtomicU64,
    last_takeover: Mutex<Option<tokio::time::Instant>>,
    overlay: Overlay,
    parent: Option<u32>,
    input: Mutex<(u64, Input)>,
    stop_on_takeover: bool,
    pub quit: Notify,
}
pub type Control = Arc<State>;

impl State {
    pub fn new(input: Input, stop_on_takeover: bool, overlay: Overlay) -> Control {
        Arc::new(State {
            stop_on_takeover,
            overlay,
            parent: input.hid.as_ref().map(|d| d.parent),
            epoch: AtomicU64::new(0),
            paused: AtomicU64::new(u64::MAX),
            last_takeover: Mutex::new(None),
            input: Mutex::new((0, input)),
            quit: Notify::new(),
        })
    }
    pub fn epoch(&self) -> u64 {
        self.epoch.load(SeqCst)
    }
    pub fn check(&self, epoch: u64) -> Result<()> {
        while self.paused.load(SeqCst) == epoch && epoch == self.epoch() {
            thread::sleep(std::time::Duration::from_millis(3));
        }
        ensure!(epoch == self.epoch(), "Control returned to you");
        Ok(())
    }
    pub fn pause(&self, epoch: u64) {
        self.paused.store(epoch, SeqCst);
    }
    pub fn resume(&self, epoch: u64) {
        let _ = self
            .paused
            .compare_exchange(epoch, u64::MAX, SeqCst, SeqCst);
    }
    pub fn issue(&self, epoch: u64, f: impl FnOnce(&mut Input) -> Result<()>) -> Result<()> {
        self.check(epoch)?;
        let mut lock = self.input.lock().unwrap();
        if self.epoch() != epoch {
            drop(lock);
            self.release_old();
            anyhow::bail!("Control returned to you");
        }
        let (owner, input) = &mut *lock;
        if *owner != epoch {
            self.reset(input)?;
            *owner = epoch;
        }
        let before = (input.buttons, input.keys.clone());
        let result = f(input);
        if before.0 != input.buttons || before.1 != input.keys {
            self.overlay.held(&input.held());
            if before.0 != input.buttons {
                self.overlay.pointer(
                    self.overlay.tip(),
                    input.buttons != 0,
                    input.buttons & !before.0 != 0,
                );
            }
        }
        drop(lock);
        if self.epoch() != epoch {
            self.release_old();
            anyhow::bail!("Control returned to you");
        }
        result
    }
    pub fn typing(&self, epoch: u64) -> Result<()> {
        self.check(epoch)?;
        self.overlay.typing();
        Ok(())
    }
    pub fn point(&self) -> Result<[i32; 2]> {
        if let Some(p) = self.overlay.tip() {
            return Ok(p);
        }
        ensure!(!crate::config::scoped(), "Aim in the window first");
        let p = crate::desktop::cursor()?;
        ensure!(
            crate::config::area().contains(p.x, p.y),
            "No pointer in trial window. Specify a position"
        );
        Ok([p.x, p.y])
    }
    pub fn park(&self, epoch: u64) -> Result<()> {
        if crate::config::scoped() {
            return self.check(epoch);
        }
        self.issue(epoch, |input| {
            if input.buttons != 0 || !input.keys.is_empty() {
                return Ok(());
            }
            let Some(home) = input.parked.take() else {
                return Ok(());
            };
            let actual = crate::desktop::cursor()?;
            let point = [actual.x, actual.y];
            if self.overlay.tip() != Some(point)
                || point == home
                || !crate::config::area().contains(home[0], home[1])
            {
                return Ok(());
            }
            crate::config::check_scope()?;
            input.move_to(home[0], home[1])?;
            let restored = crate::desktop::cursor()?;
            crate::config::trace(
                "returnPointer",
                &serde_json::json!({"svg":point,"saved":home,"actual":[restored.x,restored.y]}),
            )
        })
    }
    pub fn dragging(&self, epoch: u64) -> Result<bool> {
        let lock = self.input.lock().unwrap();
        ensure!(epoch == self.epoch(), "Control returned to you");
        Ok(lock.0 == epoch && lock.1.buttons != 0)
    }
    pub fn aim(&self, epoch: u64, target: Option<[i32; 2]>) -> Result<()> {
        self.issue(epoch, |input| {
            let down = input.buttons != 0;
            ensure!(!down || target.is_none(), "Held contact needs a path");
            crate::config::check_scope()?;
            let scoped = crate::config::scoped();
            let here = if scoped {
                self.overlay.tip()
            } else {
                let p = crate::desktop::cursor()?;
                let actual = [p.x, p.y];
                input.parked.get_or_insert(actual);
                Some(actual)
            };
            let point = target
                .or_else(|| self.overlay.tip())
                .or(here)
                .unwrap_or_else(|| crate::config::area().point(500, 500));
            if Some(point) != here {
                ensure!(!down, "Held contact moved");
                input.move_to(point[0], point[1])?;
            }
            self.overlay.pointer(Some(point), down, false);
            Ok(())
        })
    }
    pub fn move_to(&self, epoch: u64, x: i32, y: i32) -> Result<()> {
        self.issue(epoch, |input| {
            input.move_to(x, y)?;
            self.overlay
                .pointer(Some([x, y]), input.buttons != 0, false);
            Ok(())
        })
    }
    fn reset(&self, input: &mut Input) -> Result<()> {
        input.parked = None;
        self.overlay.pointer(None, false, false);
        self.overlay.acting(false);
        let result = input.release();
        self.overlay.held(&input.held());
        if let Err(e) = &result {
            crate::config::log("release", format!("{e:#}"));
            self.overlay
                .line("Windows blocked a release. Check held controls.");
        }
        result
    }
    pub fn cancel_if(&self, epoch: u64) -> bool {
        if self
            .epoch
            .compare_exchange(epoch, epoch + 1, SeqCst, SeqCst)
            .is_err()
        {
            return false;
        }
        self.release_old();
        true
    }
    fn release_old(&self) {
        if let Ok(mut lock) = self.input.try_lock() {
            let now = self.epoch();
            if lock.0 != now && self.reset(&mut lock.1).is_ok() {
                lock.0 = now;
            }
        }
    }
    pub fn cancel(&self) {
        self.cancel_if(self.epoch());
    }
    pub fn taken_since(&self, at: tokio::time::Instant) -> bool {
        self.last_takeover.lock().unwrap().is_some_and(|t| t >= at)
    }
    fn takeover(&self) {
        self.epoch.fetch_add(1, SeqCst);
        *self.last_takeover.lock().unwrap() = Some(tokio::time::Instant::now());
        self.release_old();
        if self.stop_on_takeover {
            self.quit.notify_one();
        }
    }
}
#[derive(Default)]
struct Clicks {
    last: Option<u32>,
    count: u8,
}
impl Clicks {
    fn down(&mut self, time: u32) -> bool {
        if self
            .last
            .replace(time)
            .is_none_or(|last| time.wrapping_sub(last) > 550)
        {
            self.count = 0;
        }
        self.count += 1;
        if self.count == 5 {
            self.count = 0;
            true
        } else {
            false
        }
    }
}
thread_local! {
    static HOOK: OnceCell<Control> = const {OnceCell::new()};
    static CLICKS:std::cell::RefCell<Clicks>=std::cell::RefCell::default();
}
fn trial_stop(time: u32, click: bool) -> bool {
    !crate::config::trial_clicks() || (click && CLICKS.with(|state| state.borrow_mut().down(time)))
}

fn interrupt() {
    HOOK.with(|hook| {
        if let Some(ctl) = hook.get() {
            ctl.takeover();
        }
    });
}
unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let event = &*(l as *const MSLLHOOKSTRUCT);
            if event.dwExtraInfo == MARK
                && matches!(w as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN)
            {
                *LAST_DOWN.lock().unwrap() =
                    Some((std::time::Instant::now(), [event.pt.x, event.pt.y]));
            }
            if event.flags & LLMHF_INJECTED == 0
                && event.dwExtraInfo != MARK
                && trial_stop(
                    event.time,
                    matches!(
                        w as u32,
                        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
                    ),
                )
            {
                interrupt();
            }
        }
        CallNextHookEx(null_mut(), code, w, l)
    }
}
unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let event = &*(l as *const KBDLLHOOKSTRUCT);
            if event.flags & (LLKHF_INJECTED | LLKHF_UP) == 0
                && event.dwExtraInfo != MARK
                && !crate::config::trial_clicks()
            {
                interrupt();
            }
        }
        CallNextHookEx(null_mut(), code, w, l)
    }
}

#[derive(Default)]
struct Escape {
    down: bool,
    last: Option<u32>,
}
impl Escape {
    fn raw(&mut self, msg: &MSG, ctl: &Control, virtual_hid: bool) {
        unsafe {
            let mut raw = RAWINPUT::default();
            let mut size = size_of::<RAWINPUT>() as u32;
            if GetRawInputData(
                msg.lParam as _,
                RID_INPUT,
                (&raw mut raw).cast(),
                &mut size,
                size_of::<RAWINPUTHEADER>() as _,
            ) == u32::MAX
            {
                if virtual_hid {
                    ctl.takeover();
                }
                return;
            }
            let device = raw.header.hDevice;
            if device.is_null() {
                return;
            }
            if !virtual_hid && raw.header.dwType == RIM_TYPEMOUSE {
                return;
            }
            if virtual_hid {
                let mut path = [0u16; 512];
                let mut len = path.len() as u32;
                let n = GetRawInputDeviceInfoW(
                    device,
                    RIDI_DEVICENAME,
                    path.as_mut_ptr().cast(),
                    &mut len,
                );
                if n != u32::MAX
                    && hid::source(
                        String::from_utf16_lossy(&path[..n as usize]).trim_end_matches('\0'),
                    ) == ctl.parent
                {
                    return;
                }
            }
            let mut click = false;
            match raw.header.dwType {
                RIM_TYPEMOUSE => {
                    let m = raw.data.mouse;
                    click = m.Anonymous.Anonymous.usButtonFlags & 0x155 != 0;
                    if m.ulExtraInformation == MARK as u32
                        || (m.lLastX == 0
                            && m.lLastY == 0
                            && m.usFlags & MOUSE_MOVE_ABSOLUTE == 0
                            && m.Anonymous.Anonymous.usButtonFlags == 0)
                    {
                        return;
                    }
                }
                RIM_TYPEKEYBOARD => {
                    let k = raw.data.keyboard;
                    if k.ExtraInformation == MARK as u32 {
                        return;
                    }
                    let up = k.Flags & 1 != 0;
                    if k.VKey == VK_ESCAPE
                        && !std::mem::replace(&mut self.down, !up)
                        && !up
                        && self
                            .last
                            .replace(msg.time)
                            .is_some_and(|t| msg.time.wrapping_sub(t) <= 400)
                    {
                        ctl.quit.notify_one();
                    }
                    if up {
                        return;
                    }
                }
                _ => return,
            }
            if virtual_hid && trial_stop(msg.time, click) {
                ctl.takeover();
            }
        }
    }
}
pub struct Monitor(u32, Option<thread::JoinHandle<()>>);
#[test]
fn trial_five_clicks() {
    let mut burst = Clicks::default();
    for t in [10, 110, 210, 310, 1000, 1100, 1200, 1300] {
        assert!(!burst.down(t))
    }
    assert!(burst.down(1400));
    assert!(!burst.down(1500));
}
impl Monitor {
    pub fn start(ctl: Control) -> Result<Self> {
        let virtual_hid = ctl.parent.is_some();
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || unsafe {
            let window = CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null(),
            );
            let devices = [2, 6].map(|usage| RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: usage,
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: window,
            });
            let setup = (|| -> Result<()> {
                check((!window.is_null()) as _, "Raw Input window")?;
                check(
                    RegisterRawInputDevices(devices.as_ptr(), 2, size_of::<RAWINPUTDEVICE>() as _),
                    "Raw Input",
                )?;
                if !virtual_hid {
                    HOOK.with(|c| {
                        let _ = c.set(ctl.clone());
                    });
                    let h = GetModuleHandleW(null());
                    check(
                        (!SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), h, 0).is_null()) as _,
                        "Mouse hook",
                    )?;
                    check(
                        (!SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), h, 0).is_null()) as _,
                        "Keyboard hook",
                    )?;
                }
                Ok(())
            })();
            if let Err(e) = setup {
                let _ = tx.send(Err(e));
                return;
            }
            if tx.send(Ok(GetCurrentThreadId())).is_err() {
                return;
            }
            let mut msg = MSG::default();
            let mut escape = Escape::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.message == WM_INPUT {
                    escape.raw(&msg, &ctl, virtual_hid);
                }
                DispatchMessageW(&msg);
            }
            ctl.cancel();
            DestroyWindow(window);
        });
        Ok(Self(rx.recv()??, Some(handle)))
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.0, WM_QUIT, 0, 0);
        }
        if let Some(h) = self.1.take() {
            let _ = h.join();
        }
    }
}
