use crate::{control::MARK, desktop, hid::Device};
use anyhow::{Context, Result, bail, ensure};
use std::{cell::Cell, time::Instant};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};

#[derive(Default, Clone, Copy)]
pub struct PointerTimes {
    pub first_input: Option<Instant>,
    pub last_input: Option<Instant>,
    pub moved: Option<Instant>,
    pub pressed: Option<Instant>,
    pub released: Option<Instant>,
    pub scrolled: Option<Instant>,
}
thread_local! {
    static TIMES: Cell<PointerTimes> = Cell::default();
}
pub fn pointer_times() -> PointerTimes {
    TIMES.take()
}
fn sent(msg: u32) {
    let mut t = TIMES.get();
    let now = Instant::now();
    t.first_input.get_or_insert(now);
    t.last_input = Some(now);
    match msg {
        WM_MOUSEMOVE => {
            t.moved.get_or_insert(now);
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            t.pressed.get_or_insert(now);
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            t.released.get_or_insert(now);
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            t.scrolled.get_or_insert(now);
        }
        _ => {}
    }
    TIMES.set(t);
}
fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MARK,
            },
        },
    }
}
fn virtual_key(s: &str) -> Result<u16> {
    let s = s.trim().replace(' ', "").to_ascii_uppercase();
    let v = match s.as_str() {
        "CTRL" | "CONTROL" | "CTRL_L" | "CTRL_R" | "CONTROL_L" | "CONTROL_R" => if s.ends_with("_R") { VK_RCONTROL } else { VK_LCONTROL },
        "SHIFT" | "SHIFT_L" | "SHIFT_R" => if s.ends_with("_R") { VK_RSHIFT } else { VK_LSHIFT },
        "ALT" | "ALT_L" | "ALT_R" => if s.ends_with("_R") { VK_RMENU } else { VK_LMENU },
        "WINDOWS" | "WIN" | "SUPER_L" | "SUPER_R" | "META_L" | "META_R" => if s.ends_with("_R") { VK_RWIN } else { VK_LWIN },
        "ENTER" | "RETURN" => VK_RETURN,
        "TAB" => VK_TAB,
        "BACK" | "BACKSPACE" => VK_BACK,
        "DELETE" | "DEL" => VK_DELETE,
        "ESC" | "ESCAPE" => VK_ESCAPE,
        "HOME" => VK_HOME,
        "END" => VK_END,
        "LEFT" => VK_LEFT,
        "RIGHT" => VK_RIGHT,
        "UP" => VK_UP,
        "DOWN" => VK_DOWN,
        "PGDN" | "PAGEDOWN" => VK_NEXT,
        "PGUP" | "PAGEUP" => VK_PRIOR,
        "SPACE" => VK_SPACE,
        "INSERT" => VK_INSERT,
        "PLUS" | "ADD" => VK_ADD,
        "MULTIPLY" | "TIMES" | "*" => VK_MULTIPLY,
        "DIVIDE" | "/" => VK_DIVIDE,
        "SUBTRACT" => VK_SUBTRACT,
        "EQUALS" | "=" => VK_OEM_PLUS,
        "DECIMAL" => VK_DECIMAL,
        "." => VK_OEM_PERIOD,
        "," => VK_OEM_COMMA,
        "CAPSLOCK" => VK_CAPITAL,
        "PRINTSCREEN" => VK_SNAPSHOT,
        "SCROLLLOCK" => VK_SCROLL,
        "PAUSE" => VK_PAUSE,
        "NUMLOCK" => VK_NUMLOCK,
        ";" => VK_OEM_1,
        "[" => VK_OEM_4,
        "]" => VK_OEM_6,
        "'" => VK_OEM_7,
        "\\" => VK_OEM_5,
        "MENU" => VK_APPS,
        "MINUS" | "-" => VK_OEM_MINUS,
        _ if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => s.as_bytes()[0] as u16,
        _ if s.starts_with('F') && (1..=24).contains(&s[1..].parse::<u16>().unwrap_or(0)) => {
            VK_F1 + s[1..].parse::<u16>()? - 1
        }
        _ => bail!("Unknown key"),
    };
    Ok(v)
}
pub fn parse_keys(names: &str) -> Result<Vec<u16>> {
    let codes = names
        .split('+')
        .map(virtual_key)
        .collect::<Result<Vec<_>>>()?;
    ensure!(codes.len() <= 8, "Too many keys");
    Ok(codes)
}
fn vk_input(code: u16, up: bool) -> INPUT {
    let ext = matches!(
        code,
        VK_LEFT
            | VK_RIGHT
            | VK_UP
            | VK_DOWN
            | VK_HOME
            | VK_END
            | VK_NEXT
            | VK_PRIOR
            | VK_INSERT
            | VK_DELETE
            | VK_LWIN
    );
    key(
        code,
        0,
        (if up { KEYEVENTF_KEYUP } else { 0 }) | (if ext { KEYEVENTF_EXTENDEDKEY } else { 0 }),
    )
}
fn pointer(flags: u32, x: i32, y: i32, data: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: x,
                dy: y,
                dwFlags: flags,
                mouseData: data,
                time: 0,
                dwExtraInfo: MARK,
            },
        },
    }
}

fn send(input: INPUT) -> Result<()> {
    let n = unsafe { SendInput(1, &input, size_of::<INPUT>() as _) };
    ensure!(n == 1, "Windows rejected input");
    Ok(())
}

pub struct Input {
    pub hid: Option<Device>,
    pub keys: Vec<u16>,
    pub buttons: u8,
    pub parked: Option<[i32; 2]>,
    hid_mouse: bool,
    point: Option<[i32; 2]>,
    target: Option<isize>,
}

impl Input {
    pub fn open() -> Self {
        let hid = Device::open().unwrap_or_else(|e| {
            crate::config::log("HID", format!("{e:#}, using Windows input"));
            None
        });
        let hid_mouse = hid.is_some() && unsafe { GetSystemMetrics(SM_CMONITORS) == 1 };
        let route = |used| if used { "VMulti" } else { "SendInput" };
        crate::config::log(
            "input",
            format!(
                "mouse={} keys={} Unicode=SendInput",
                if crate::prompt::enabled() {
                    "window-messages"
                } else {
                    route(hid_mouse)
                },
                route(hid.as_ref().is_some_and(|d| d.has_keyboard))
            ),
        );
        Self {
            hid,
            keys: Vec::new(),
            buttons: 0,
            parked: None,
            hid_mouse,
            point: None,
            target: None,
        }
    }
    fn window_mouse(&mut self, point: [i32; 2], msg: u32, buttons: u8, wheel: i8) -> Result<()> {
        use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::ScreenToClient};
        let [x, y] = point;
        let release = matches!(msg, WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP);
        let mut p = POINT { x, y };
        unsafe {
            let under = if release { std::ptr::null_mut() } else {
                if crate::config::scoped() {
                    crate::config::check_scope()?;
                    ensure!(crate::config::area().contains(x, y), "Point outside trial window");
                }
                WindowFromPoint(p)
            };
            let hit = self.target.map_or(under, |target| {
                let target = target as _;
                if desktop::Owner::of(target as isize).is_some() { target } else { std::ptr::null_mut() }
            });
            ensure!(!hit.is_null(), "No target window under point");
            let root = desktop::Owner::of(GetAncestor(hit, GA_ROOT) as isize).context("Missing input window")?;
            if let Some(scoped) = crate::config::window() { ensure!(root == scoped, "Point covered by a foreign window"); }
            if wheel == 0 { desktop::check(ScreenToClient(hit, &mut p), "Mouse coordinates")?; }
            let flags = (buttons as usize & 3)
                | ((buttons as usize & 4) << 2)
                | (usize::from(self.keys.iter().any(|k| matches!(*k, VK_SHIFT | VK_LSHIFT | VK_RSHIFT))) << 2)
                | (usize::from(self.keys.iter().any(|k| matches!(*k, VK_CONTROL | VK_LCONTROL | VK_RCONTROL))) << 3);
            let wp = flags | (((wheel as i16 * 120) as u16 as usize) << 16);
            let lp = (p.x as u16 as isize) | ((p.y as u16 as isize) << 16);
            desktop::check(PostMessageW(hit, msg, wp, lp), "Window mouse input")?;
            crate::config::set_keyboard_target(hit as isize)?;
            sent(msg);
            crate::config::posted(msg, point, buttons);
            if buttons & !self.buttons != 0 { *crate::control::LAST_DOWN.lock().unwrap() = Some((std::time::Instant::now(), point)); }
            self.point = Some(point);
            self.target = (buttons != 0).then_some(hit as isize);
            self.buttons = buttons;
            Ok(())
        }
    }
    pub fn move_to(&mut self, x: i32, y: i32) -> Result<()> {
        if let Ok(()) = self.window_mouse([x, y], WM_MOUSEMOVE, self.buttons, 0) { return Ok(()); }
        let area = desktop::virtual_screen();
        let (u, v) = area.absolute(x, y)?;
        if self.hid_mouse
            && let Some(device) = &mut self.hid
        {
            device.mouse(self.buttons, u as _, v as _, 0)?;
        } else {
            send(pointer(
                MOUSEEVENTF_ABSOLUTE
                    | MOUSEEVENTF_VIRTUALDESK
                    | MOUSEEVENTF_MOVE
                    | MOUSEEVENTF_MOVE_NOCOALESCE,
                u,
                v,
                0,
            ))?;
        }
        sent(WM_MOUSEMOVE);
        Ok(())
    }
    pub fn button(&mut self, name: &str, mode: &str) -> Result<()> {
        let (bit, down, up) = match name {
            "left" => (1, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            "right" => (2, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            "middle" => (4, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            _ => bail!("Unknown mouse button"),
        };
        let held = self.buttons & bit != 0;
        ensure!(mode != "down" || !held, "Button already held");
        let press = mode == "hold" || mode == "down";
        if held == press {
            return Ok(());
        }
        let point = self.point.ok_or_else(|| anyhow::anyhow!("No aimed position"))?;
        let msg = match (bit, press) {
            (1, true) => WM_LBUTTONDOWN,
            (1, false) => WM_LBUTTONUP,
            (2, true) => WM_RBUTTONDOWN,
            (2, false) => WM_RBUTTONUP,
            (_, true) => WM_MBUTTONDOWN,
            (_, false) => WM_MBUTTONUP,
        };
        if let Ok(()) = self.window_mouse(point, msg, self.buttons ^ bit, 0) { return Ok(()); }
        if crate::config::scoped() { bail!("Window input unavailable") }
        if press {
            let vk = match bit {
                1 => VK_LBUTTON,
                2 => VK_RBUTTON,
                _ => VK_MBUTTON,
            };
            ensure!(
                unsafe { GetAsyncKeyState(vk as i32) } >= 0,
                "Button already down"
            );
        }
        let next = self.buttons ^ bit;
        if self.hid_mouse
            && let Some(device) = &mut self.hid
        {
            device.at_cursor(next, 0)?;
        } else {
            send(pointer(if press { down } else { up }, 0, 0, 0))?;
        }
        sent(if press { WM_LBUTTONDOWN } else { WM_LBUTTONUP });
        self.buttons = next;
        Ok(())
    }
    pub fn scroll(&mut self, steps: i8, horizontal: bool) -> Result<()> {
        let point = self.point.ok_or_else(|| anyhow::anyhow!("No scroll position"))?;
        if let Ok(()) = self.window_mouse(point, if horizontal { WM_MOUSEHWHEEL } else { WM_MOUSEWHEEL }, self.buttons, steps) { return Ok(()); }
        if crate::config::scoped() { bail!("Window input unavailable") }
        if !horizontal
            && self.hid_mouse
            && let Some(device) = &mut self.hid
        {
            device.at_cursor(self.buttons, steps)?;
        } else {
            send(pointer(
                if horizontal {
                    MOUSEEVENTF_HWHEEL
                } else {
                    MOUSEEVENTF_WHEEL
                },
                0,
                0,
                (i32::from(steps) * 120) as _,
            ))?;
        }
        sent(WM_MOUSEWHEEL);
        Ok(())
    }
    fn change(&mut self, code: u16, down: bool) -> Result<()> {
        if self.keys.contains(&code) == down {
            return Ok(());
        }
        let mut next = self.keys.clone();
        if down {
            crate::config::prepare_keyboard()?;
            crate::config::check_keyboard()?;
            if crate::config::scoped() {
                ensure!(
                    !matches!(code, VK_LWIN | VK_RWIN | VK_MENU | VK_SNAPSHOT | VK_APPS)
                        && !(self.keys.contains(&VK_CONTROL)
                            && matches!(code, VK_ESCAPE | VK_INSERT | 0x43 | 0x56 | 0x58)),
                    "Shortcut outside trial scope"
                );
            }
            ensure!(
                unsafe { GetAsyncKeyState(code as i32) } >= 0,
                "Key already down"
            );
            next.push(code);
        } else {
            next.retain(|&k| k != code);
        }
        if let Some(device) = &mut self.hid
            && device.has_keyboard
        {
            device.keyboard(&next)?;
        } else {
            send(vk_input(code, !down))?;
        }
        sent(if down { WM_KEYDOWN } else { WM_KEYUP });
        self.keys = next;
        Ok(())
    }
    fn chord(&mut self, codes: &[u16], mode: &str) -> Result<()> {
        let original = self.keys.clone();
        if mode != "release" {
            for &code in codes {
                self.change(code, true)?;
            }
        }
        if mode != "hold" {
            for &code in codes.iter().rev() {
                if mode == "release" || !original.contains(&code) {
                    self.change(code, false)?;
                }
            }
        }
        Ok(())
    }
    pub fn keys(&mut self, names: &str, mode: &str) -> Result<()> {
        self.chord(&parse_keys(names)?, mode)
    }
    pub fn type_char(&mut self, c: char, layout: HKL) -> Result<()> {
        crate::config::prepare_keyboard()?;
        crate::config::check_keyboard()?;
        if matches!(c, '\r' | '\n' | '\t') {
            return self.chord(&[if c == '\t' { VK_TAB } else { VK_RETURN }], "press");
        }
        if c.is_ascii() && self.keys.is_empty() {
            let code = unsafe { VkKeyScanExW(c as u16, layout) };
            if (0..512).contains(&code) {
                let vk = code as u16 & 255;
                let caps =
                    c.is_ascii_alphabetic() && unsafe { GetKeyState(VK_CAPITAL as _) } & 1 != 0;
                if (code & 256 != 0) ^ caps {
                    return self.chord(&[VK_SHIFT, vk], "press");
                }
                return self.chord(&[vk], "press");
            }
        }
        for &unit in c.encode_utf16(&mut [0; 2]).iter() {
            let pair = [
                key(0, unit, KEYEVENTF_UNICODE),
                key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
            ];
            let count = unsafe { SendInput(2, pair.as_ptr(), size_of::<INPUT>() as _) };
            if count == 1 {
                sent(WM_KEYDOWN);
                send(pair[1])?;
            }
            ensure!(count > 0, "Typing blocked by Windows");
            sent(WM_KEYUP);
        }
        Ok(())
    }
    pub fn release(&mut self) -> Result<()> {
        let mut result = Ok(());
        for name in ["left", "right", "middle"] {
            result = result.and(self.button(name, "release"));
        }
        for code in self.keys.clone().into_iter().rev() {
            result = result.and(self.change(code, false));
        }
        result
    }
    pub fn held(&self) -> String {
        let mut names = Vec::new();
        for (bit, name) in [(1, "Left"), (2, "Right"), (4, "Middle")] {
            if self.buttons & bit != 0 {
                names.push(name.to_owned());
            }
        }
        for &code in &self.keys {
            let mut name = [0u16; 64];
            let n = unsafe {
                GetKeyNameTextW(
                    (MapVirtualKeyW(code as _, MAPVK_VK_TO_VSC) << 16) as _,
                    name.as_mut_ptr(),
                    64,
                )
            };
            names.push(if n > 0 {
                String::from_utf16_lossy(&name[..n as usize])
            } else {
                format!("Key {code}")
            });
        }
        names.join(" + ")
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        let _ = self.release();
    }
}
