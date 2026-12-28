use crate::{
    access::{Drag, virtual_key},
    config,
    desktop::{Area, Owner},
    surface::{Action, Node},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashMap,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, POINT},
    System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Hash, PartialEq, Eq)]
pub(super) struct App {
    exe: Vec<u16>,
    class: Vec<u16>,
}

#[derive(Default)]
struct Record {
    misses: u8,
    failed: Option<Instant>,
    learned: Option<Instant>,
}
impl Record {
    fn result(&mut self, foreground: bool, changed: bool, now: Instant) {
        if foreground || changed {
            self.misses = 0;
            self.failed = None;
            self.learned = (foreground && changed).then_some(now);
        } else {
            if self
                .failed
                .is_none_or(|t| now.duration_since(t) > Duration::from_secs(20))
            {
                self.misses = 0;
            }
            self.misses = self.misses.saturating_add(1);
            self.failed = Some(now);
        }
    }
    fn ready(&self, now: Instant) -> bool {
        self.misses >= 2
            && self
                .failed
                .is_some_and(|t| now.duration_since(t) <= Duration::from_secs(20))
            || self
                .learned
                .is_some_and(|at| now.duration_since(at) < Duration::from_secs(300))
    }
}

static HISTORY: LazyLock<Mutex<HashMap<(App, String), Record>>> = LazyLock::new(Mutex::default);

impl App {
    pub(super) fn identify(owner: Owner) -> Option<Self> {
        unsafe {
            let mut class = vec![0; 256];
            let n = GetClassNameW(owner.hwnd as _, class.as_mut_ptr(), class.len() as _);
            if n <= 0 {
                return None;
            }
            class.truncate(n as usize);
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, owner.pid);
            if process.is_null() {
                return None;
            }
            let mut exe = vec![0; 32768];
            let mut size = exe.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, exe.as_mut_ptr(), &mut size);
            CloseHandle(process);
            if ok == 0 || size == 0 {
                return None;
            }
            exe.truncate(size as usize);
            Some(Self { exe, class })
        }
    }
    pub(super) fn learned(&self, op: &str) -> bool {
        HISTORY
            .lock()
            .unwrap()
            .get(&(self.clone(), op.into()))
            .is_some_and(|v| v.ready(Instant::now()))
    }
    pub(super) fn observe(&self, op: &str, foreground: bool, changed: bool) {
        HISTORY
            .lock()
            .unwrap()
            .entry((self.clone(), op.into()))
            .or_default()
            .result(foreground, changed, Instant::now());
    }
}

fn cursor() -> Result<[i32; 2]> {
    let mut p = POINT::default();
    ensure!(unsafe { GetCursorPos(&mut p) } != 0, "Cursor unavailable");
    Ok([p.x, p.y])
}

fn mouse(flags: u32, data: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                mouseData: data,
                ..Default::default()
            },
        },
    }
}
fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

struct Scope<'a> {
    target: Owner,
    area: Area,
    cancel: &'a AtomicBool,
    original: Owner,
    cursor: [i32; 2],
    last: Option<[i32; 2]>,
    held: Vec<INPUT>,
    count: usize,
}
impl Scope<'_> {
    fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Acquire), "Interrupted");
        config::check_scope(self.target, self.area)?;
        ensure!(
            Owner::foreground() == Some(self.target),
            "Foreground changed"
        );
        if let Some(p) = self.last {
            ensure!(cursor()? == p, "User moved cursor");
        }
        Ok(())
    }
    fn position(&mut self, [x, y]: [i32; 2]) -> Result<()> {
        self.check()?;
        let p = POINT {
            x: self.area.x + x,
            y: self.area.y + y,
        };
        unsafe {
            ensure!(
                GetAncestor(WindowFromPoint(p), GA_ROOT) as isize == self.target.hwnd,
                "Contact occluded"
            );
            ensure!(SetCursorPos(p.x, p.y) != 0, "Cursor placement failed");
        }
        self.last = Some([p.x, p.y]);
        self.check()
    }
    fn send(&mut self, input: &INPUT) -> Result<()> {
        ensure!(
            unsafe { SendInput(1, input, size_of::<INPUT>() as _) } == 1,
            "Input blocked"
        );
        self.count += 1;
        Ok(())
    }
    fn down(&mut self, input: INPUT, up: INPUT) -> Result<()> {
        self.check()?;
        self.send(&input)?;
        self.held.push(up);
        Ok(())
    }
    fn release(&mut self) -> Result<()> {
        let mut pending = vec![];
        while let Some(up) = self.held.pop() {
            if self.send(&up).is_err() {
                pending.push(up);
            }
        }
        self.held = pending;
        ensure!(self.held.is_empty(), "Input release failed");
        Ok(())
    }
    fn restore(&mut self) -> Result<()> {
        let released = self.release();
        let restored = match self.last.take() {
            Some(p) if cursor().ok() == Some(p) => unsafe {
                SetCursorPos(self.cursor[0], self.cursor[1]) != 0
            },
            _ => true,
        };
        if self.original != self.target && Owner::foreground() == Some(self.target) {
            ensure!(
                Owner::of(self.original.hwnd) == Some(self.original)
                    && unsafe { SetForegroundWindow(self.original.hwnd as _) } != 0,
                "Could not restore foreground"
            );
        }
        ensure!(restored, "Could not restore cursor");
        released
    }
    fn act(&mut self, a: &Action, node: Option<&Node>) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Acquire), "Interrupted");
        config::check_scope(self.target, self.area)?;
        ensure!(
            Owner::foreground() == Some(self.original),
            "User switched windows"
        );
        ensure!(
            [
                VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN
            ]
            .iter()
            .all(|v| unsafe { GetAsyncKeyState(*v as i32) >= 0 }),
            "User input active"
        );
        if self.original != self.target {
            ensure!(
                unsafe { SetForegroundWindow(self.target.hwnd as _) } != 0,
                "Cannot activate target"
            );
        }
        self.check()?;
        match a.op.as_str() {
            "type" => {
                ensure!(
                    node.is_none_or(|n| n.flags.contains("focused=true") && n.value.is_empty()),
                    "Cannot replace an unfocused or populated control"
                );
                for c in a.text.as_ref().context("Missing text")?.encode_utf16() {
                    self.down(
                        key(0, c, KEYEVENTF_UNICODE),
                        key(0, c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                    )?;
                    self.release()?;
                }
            }
            "press" => {
                ensure!(
                    node.is_none_or(|n| n.flags.contains("focused=true")),
                    "Key target lost focus"
                );
                let chord = a
                    .key
                    .as_ref()
                    .context("Missing key")?
                    .split('+')
                    .map(virtual_key)
                    .collect::<Result<Vec<_>>>()?;
                ensure!(
                    !chord
                        .iter()
                        .any(|k| matches!(*k, VK_LWIN | VK_RWIN | VK_SNAPSHOT))
                        && !(chord.contains(&VK_MENU)
                            && chord
                                .iter()
                                .any(|k| matches!(*k, VK_TAB | VK_ESCAPE | VK_F4)))
                        && !(chord.contains(&VK_CONTROL) && chord.contains(&VK_ESCAPE)),
                    "System-wide chord"
                );
                for vk in chord {
                    self.down(key(vk, 0, 0), key(vk, 0, KEYEVENTF_KEYUP))?;
                }
                self.release()?;
            }
            "click" | "double" | "drag" | "scroll" => {
                let start = node
                    .and_then(|n| n.point)
                    .or_else(|| a.x.zip(a.y).map(|(x, y)| [x, y]))
                    .context("Missing point")?;
                self.position(start)?;
                if a.op == "scroll" {
                    let delta = a.steps.context("Missing steps")?.clamp(-100, 100) * 120;
                    return self.send(&mouse(MOUSEEVENTF_WHEEL, delta as u32));
                }
                for _ in 0..if a.op == "double" { 2 } else { 1 } {
                    self.down(mouse(MOUSEEVENTF_LEFTDOWN, 0), mouse(MOUSEEVENTF_LEFTUP, 0))?;
                    if a.op == "drag" {
                        let mut drag =
                            Drag::new(start, a.to.context("Missing endpoint")?, a.ms.unwrap_or(0));
                        let begin = Instant::now();
                        while let Some(due) = drag.due() {
                            while begin.elapsed() < due {
                                self.check()?;
                                std::thread::park_timeout(
                                    due.saturating_sub(begin.elapsed())
                                        .min(Duration::from_millis(4)),
                                );
                            }
                            self.position(drag.sample(begin.elapsed()))?;
                        }
                    }
                    self.release()?;
                }
            }
            _ => bail!("Unsupported input"),
        }
        Ok(())
    }
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

pub(super) fn dispatch(
    owner: Owner,
    area: Area,
    a: &Action,
    node: Option<&Node>,
    cancel: &AtomicBool,
) -> Result<()> {
    let mut scope = Scope {
        target: owner,
        area,
        cancel,
        original: Owner::foreground().context("No foreground")?,
        cursor: cursor()?,
        last: None,
        held: vec![],
        count: 0,
    };
    let result = scope.act(a, node);
    let restored = scope.restore();
    config::trace(
        "foregroundRelease",
        &serde_json::json!({"events":scope.count,"restored":restored.is_ok(),"held":scope.held.len()}),
    )?;
    restored
        .and(result)
        .with_context(|| format!("events_applied={}", scope.count))
}

#[test]
fn second_miss_unlocks_only_until_failure_or_expiry() {
    let now = Instant::now();
    let mut r = Record::default();
    r.result(false, false, now);
    assert!(!r.ready(now));
    r.result(false, true, now);
    assert!(!r.ready(now));
    for _ in 0..2 {
        r.result(false, false, now);
    }
    assert!(r.ready(now));
    r.result(true, true, now);
    assert!(r.ready(now));
    assert!(!r.ready(now + Duration::from_secs(301)));
    r.result(true, false, now);
    assert!(!r.ready(now));
}
