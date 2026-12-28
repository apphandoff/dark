use crate::{
    desktop::{Area, Owner},
    surface::{Action, Node, View},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    System::{
        Com::*,
        Variant::{VARIANT, VT_BOOL, VT_BSTR, VT_I4, VariantToInt32Array},
    },
    UI::Accessibility::*,
};
use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Gdi::ScreenToClient,
    UI::{
        Controls::{EM_GETMODIFY, EM_GETSEL, EM_SETSEL},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};

pub(crate) struct Drag {
    start: [i32; 2],
    end: [i32; 2],
    duration: Duration,
    due: Option<Duration>,
}

impl Drag {
    const FRAME: Duration = Duration::from_millis(16);
    pub fn new(start: [i32; 2], end: [i32; 2], ms: u64) -> Self {
        let duration = if ms == 0 {
            Self::FRAME * 3
        } else {
            Duration::from_millis(ms).max(Self::FRAME * 2)
        };
        Self {
            start,
            end,
            duration,
            due: Some(Self::FRAME),
        }
    }
    pub fn due(&self) -> Option<Duration> {
        self.due
    }
    pub fn sample(&mut self, elapsed: Duration) -> [i32; 2] {
        let first = self.due == Some(Self::FRAME);
        if !first && elapsed + Self::FRAME / 2 >= self.duration {
            self.due = None;
            return self.end;
        }
        self.due = Some(elapsed + Self::FRAME);
        let t = elapsed.as_secs_f64() / self.duration.as_secs_f64();
        let t = if first { t.min(0.5) } else { t };
        std::array::from_fn(|i| {
            (self.start[i] as f64 + (self.end[i] - self.start[i]) as f64 * t).round() as i32
        })
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub struct Access {
    owner: Owner,
    area: Area,
    uia: IUIAutomation2,
    cache: IUIAutomationCacheRequest,
    condition: IUIAutomationCondition,
    elements: HashMap<String, IUIAutomationElement>,
    _apartment: Apartment,
}

fn live(cancelled: &AtomicBool) -> Result<()> {
    ensure!(!cancelled.load(Ordering::Acquire), "Cancelled");
    Ok(())
}

fn identity(v: VARIANT) -> Result<String> {
    let mut buf = [0i32; 128];
    let mut n = 0;
    unsafe {
        VariantToInt32Array(&v, &mut buf, &mut n)?;
    }
    ensure!(
        (1..=buf.len()).contains(&(n as usize)),
        "Invalid UIA runtime ID"
    );
    Ok(format!("{:?}", &buf[..n as usize]))
}

fn state(el: &IUIAutomationElement, ty: UIA_CONTROLTYPE_ID) -> String {
    let cached = |property| unsafe { el.GetCachedPropertyValueEx(property, true).ok() };
    if let Some(v) = cached(UIA_ToggleToggleStatePropertyId)
        .filter(|v| v.vt() == VT_I4)
        .and_then(|v| i32::try_from(&v).ok())
    {
        return match v {
            0 => "unchecked",
            1 => "checked",
            _ => "mixed",
        }
        .into();
    }
    if let Some(v) = cached(UIA_ValueValuePropertyId).filter(|v| v.vt() == VT_BSTR) {
        let val = unsafe { v.Anonymous.Anonymous.Anonymous.bstrVal.to_string() };
        if !val.is_empty() {
            return val.chars().take(4096).collect();
        }
    }
    if cached(UIA_SelectionItemIsSelectedPropertyId)
        .filter(|v| v.vt() == VT_BOOL)
        .is_some_and(|v| bool::try_from(&v) == Ok(true))
    {
        return "selected".into();
    }
    if ty == UIA_DocumentControlTypeId
        && let Ok(text) = unsafe {
            el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .and_then(|p| p.DocumentRange())
                .and_then(|r| r.GetText(4096))
        }
    {
        return text.to_string();
    }
    String::new()
}

fn retry_read<T>(mut read: impl FnMut() -> Result<T>) -> Result<T> {
    for delay in [4, 16, 0] {
        match read() {
            Err(e)
                if delay != 0
                    && e.downcast_ref::<windows::core::Error>().is_some_and(|e| {
                        matches!(
                            e.code().0 as u32,
                            0x80010001
                                | 0x8001010a
                                | 0x80010108
                                | UIA_E_ELEMENTNOTAVAILABLE
                                | UIA_E_TIMEOUT
                        )
                    }) =>
            {
                thread::sleep(Duration::from_millis(delay));
            }
            other => return other,
        }
    }
    unreachable!()
}

fn message(target: Owner, msg: u32, wp: usize, lp: isize) -> Result<usize> {
    let mut result = 0;
    ensure!(
        Owner::of(target.hwnd) == Some(target)
            && unsafe {
                SendMessageTimeoutW(
                    target.hwnd as _,
                    msg,
                    wp,
                    lp,
                    SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                    250,
                    &mut result,
                )
            } != 0,
        "Window message outcome unknown"
    );
    Ok(result)
}

fn standard_edit(target: Owner) -> bool {
    let mut buf = [0; 64];
    let len = unsafe { GetClassNameW(target.hwnd as _, buf.as_mut_ptr(), buf.len() as _) };
    String::from_utf16_lossy(&buf[..len as usize]).eq_ignore_ascii_case("edit")
}

fn accelerator(owner: Owner, keys: &[u16]) -> Result<u32> {
    let mut found = None;
    unsafe {
        let bar = GetMenu(owner.hwnd as _);
        ensure!(!bar.is_null(), "No native menu. Use a visible control.");
        for index in 0..GetMenuItemCount(bar) {
            let menu = GetSubMenu(bar, index);
            if menu.is_null() {
                continue;
            }
            for pos in 0..GetMenuItemCount(menu) {
                let mut buf = [0; 256];
                let len = GetMenuStringW(
                    menu,
                    pos as _,
                    buf.as_mut_ptr(),
                    buf.len() as _,
                    MF_BYPOSITION,
                );
                let label = String::from_utf16_lossy(&buf[..len as usize]);
                let Some((_, shortcut)) = label.rsplit_once('\t') else {
                    continue;
                };
                if shortcut
                    .split('+')
                    .map(virtual_key)
                    .collect::<Result<Vec<_>>>()
                    .ok()
                    .as_deref()
                    != Some(keys)
                {
                    continue;
                }
                let id = GetMenuItemID(menu, pos);
                ensure!(
                    id <= 65535
                        && GetMenuState(menu, pos as _, MF_BYPOSITION) & (MF_DISABLED | MF_GRAYED)
                            == 0
                        && found.is_none(),
                    "Ambiguous or disabled accelerator"
                );
                found = Some(id);
            }
        }
    }
    found.context("No matching accelerator. Use the visible menu.")
}

impl Access {
    pub fn open(owner: Owner, area: Area) -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let apartment = Apartment;
            let uia: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            uia.SetConnectionTimeout(300)?;
            uia.SetTransactionTimeout(350)?;
            let cache = uia.CreateCacheRequest()?;
            for id in [
                UIA_RuntimeIdPropertyId,
                UIA_ControlTypePropertyId,
                UIA_LocalizedControlTypePropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_NamePropertyId,
                UIA_AutomationIdPropertyId,
                UIA_IsOffscreenPropertyId,
                UIA_IsEnabledPropertyId,
                UIA_HasKeyboardFocusPropertyId,
                UIA_IsPasswordPropertyId,
                UIA_ValueValuePropertyId,
                UIA_ToggleToggleStatePropertyId,
                UIA_SelectionItemIsSelectedPropertyId,
                UIA_NativeWindowHandlePropertyId,
            ] {
                cache.AddProperty(id)?;
            }
            let condition = uia.ControlViewCondition()?;
            Ok(Self {
                owner,
                area,
                uia,
                cache,
                condition,
                elements: HashMap::new(),
                _apartment: apartment,
            })
        }
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            Owner::of(self.owner.hwnd) == Some(self.owner),
            "Target window closed"
        );
        Ok(())
    }

    pub fn snapshot(&mut self) -> Result<(Vec<Node>, bool)> {
        self.elements.clear();
        retry_read(|| self.read())
    }

    fn read(&mut self) -> Result<(Vec<Node>, bool)> {
        self.validate()?;
        let mut elements = HashMap::new();
        let mut nodes = Vec::new();
        let a = self.area;
        let mut visual = false;
        let mut document = false;
        let focus = self.focused_child();
        let mut content = false;
        unsafe {
            let root = self.uia.ElementFromHandle(HWND(self.owner.hwnd as _))?;
            let list =
                root.FindAllBuildCache(TreeScope_Descendants, &self.condition, &self.cache)?;
            for i in 0..list.Length()? {
                let el = list.GetElement(i)?;
                if el.CachedIsOffscreen()?.as_bool() || el.CachedIsPassword()?.as_bool() {
                    continue;
                }
                let rect = el.CachedBoundingRectangle()?;
                let w = rect.right - rect.left;
                let h = rect.bottom - rect.top;
                let point = [rect.left + w / 2 - a.x, rect.top + h / 2 - a.y];
                if w <= 0
                    || h <= 0
                    || !(0..a.w).contains(&point[0])
                    || !(0..a.h).contains(&point[1])
                {
                    continue;
                }
                let ty = el.CachedControlType()?;
                let mut name = el.CachedName()?.to_string();
                if [
                    UIA_PaneControlTypeId,
                    UIA_GroupControlTypeId,
                    UIA_ToolBarControlTypeId,
                    UIA_TitleBarControlTypeId,
                    UIA_ScrollBarControlTypeId,
                    UIA_SeparatorControlTypeId,
                ]
                .contains(&ty)
                {
                    continue;
                }
                if ty == UIA_DocumentControlTypeId
                    && i64::from(w) * i64::from(h) * 2 >= i64::from(a.w) * i64::from(a.h)
                {
                    document = true;
                }
                if document
                    && [
                        UIA_HyperlinkControlTypeId,
                        UIA_TextControlTypeId,
                        UIA_ListItemControlTypeId,
                        UIA_EditControlTypeId,
                    ]
                    .contains(&ty)
                {
                    content = true;
                }
                let value = state(&el, ty);
                let role = el.CachedLocalizedControlType()?.to_string();
                if [
                    UIA_CustomControlTypeId,
                    UIA_ImageControlTypeId,
                    UIA_DocumentControlTypeId,
                ]
                .contains(&ty)
                    && i64::from(w) * i64::from(h) * 2 >= i64::from(a.w) * i64::from(a.h)
                    && value.is_empty()
                    && name.is_empty()
                {
                    visual = true;
                }
                if name.is_empty() {
                    name = el.CachedAutomationId()?.to_string();
                }
                if !value.is_empty() && name == value {
                    name.clear();
                }
                if ty == UIA_TextControlTypeId && name.is_empty() && value.is_empty() {
                    continue;
                }
                let key = identity(el.GetCachedPropertyValue(UIA_RuntimeIdPropertyId)?)?;
                let enabled = el.CachedIsEnabled()?.as_bool();
                let focused = el.CachedHasKeyboardFocus()?.as_bool()
                    || focus.is_some_and(|child| {
                        el.CachedNativeWindowHandle()
                            .is_ok_and(|hwnd| hwnd.0 as isize == child.hwnd)
                            && [UIA_DocumentControlTypeId, UIA_EditControlTypeId].contains(&ty)
                    });
                ensure!(
                    elements.insert(key.clone(), el).is_none(),
                    "Duplicate UIA identity"
                );
                nodes.push(Node {
                    key,
                    role: if enabled {
                        role
                    } else {
                        format!("disabled {role}")
                    },
                    name: name.chars().take(240).collect(),
                    value,
                    flags: if focused {
                        "focused=true".into()
                    } else {
                        String::new()
                    },
                    point: Some(point),
                });
            }
        }
        self.validate()?;
        visual |= elements.is_empty()
            || document
                && !content
                && nodes
                    .iter()
                    .all(|n| n.value.is_empty() || n.role != "document");
        self.elements = elements;
        Ok((nodes, visual))
    }

    fn screen(&self, [x, y]: [i32; 2]) -> Result<POINT> {
        let a = self.area;
        ensure!(
            (0..a.w).contains(&x) && (0..a.h).contains(&y),
            "Outside target window"
        );
        Ok(POINT {
            x: a.x + x,
            y: a.y + y,
        })
    }

    fn child(&self, pt: POINT) -> Result<Owner> {
        let mut h = self.owner.hwnd as _;
        unsafe {
            for _ in 0..32 {
                let mut p = pt;
                ensure!(ScreenToClient(h, &mut p) != 0, "No client point");
                let child = ChildWindowFromPointEx(
                    h,
                    p,
                    CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT,
                );
                ensure!(!child.is_null(), "Outside target client");
                if h == child {
                    return Owner::of(h as isize).context("Target closed");
                }
                h = child;
            }
        }
        bail!("Window nesting limit")
    }

    fn focused_child(&self) -> Option<Owner> {
        unsafe {
            let hwnd = self.owner.hwnd as _;
            let thread = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
            let mut info = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as _,
                ..Default::default()
            };
            if thread != 0
                && GetGUIThreadInfo(thread, &mut info) != 0
                && info.hwndActive == hwnd
                && info.hwndMenuOwner.is_null()
                && IsChild(hwnd, info.hwndFocus) != 0
            {
                Owner::of(info.hwndFocus as isize)
            } else {
                None
            }
        }
    }

    pub fn read_focus(&self, view: &mut View) -> Result<()> {
        let mut title = [0; 512];
        let n =
            unsafe { GetWindowTextW(self.owner.hwnd as _, title.as_mut_ptr(), title.len() as _) };
        view.title = String::from_utf16_lossy(&title[..n as usize]);
        let Some(focus) = self.focused_child() else {
            return Ok(());
        };
        let Some(node) = view.nodes.values().find(|n| {
            n.flags == "focused=true"
                && matches!(
                    n.role.as_str(),
                    "document" | "edit" | "textbox" | "searchbox"
                )
        }) else {
            return Ok(());
        };
        let el = self
            .elements
            .get(&node.key)
            .context("Expired focused editor")?;
        if standard_edit(focus)
            && unsafe { el.CachedNativeWindowHandle()?.0 as isize } == focus.hwnd
        {
            let range = message(focus, EM_GETSEL, 0, 0)?;
            ensure!(range < u32::MAX as usize, "Selection out of range");
            view.selection = Some([range & 65535, range >> 16]);
            view.modified = Some(message(focus, EM_GETMODIFY, 0, 0)? != 0);
            if crate::config::tracing() {
                crate::config::trace(
                    "editor",
                    &serde_json::json!({"hwnd":focus.hwnd,"runtimeId":node.key,"selection":view.selection,"modified":view.modified,"foreground":Owner::foreground()==Some(self.owner)}),
                )?;
            }
        } else {
            view.selection = unsafe {
                (|| -> windows::core::Result<_> {
                    let pattern =
                        el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)?;
                    let ranges = pattern.GetSelection()?;
                    if ranges.Length()? != 1 {
                        return Ok(None);
                    }
                    let selected = ranges.GetElement(0)?;
                    let prefix = pattern.DocumentRange()?;
                    prefix.MoveEndpointByRange(
                        TextPatternRangeEndpoint_End,
                        &selected,
                        TextPatternRangeEndpoint_Start,
                    )?;
                    let start = prefix.GetText(4097)?.len();
                    Ok(Some([start, start + selected.GetText(4097)?.len()]))
                })()
                .ok()
                .flatten()
            };
        }
        Ok(())
    }

    pub fn dispatch(
        &mut self,
        a: &Action,
        node: Option<&Node>,
        cancelled: &AtomicBool,
        messages: bool,
    ) -> Result<u8> {
        let events = std::cell::Cell::new(0);
        self.send(a, node, cancelled, &events, messages)
            .map(|_| u8::from(events.get() > 0))
            .with_context(|| format!("events_applied={}", events.get()))
    }

    fn send(
        &mut self,
        a: &Action,
        node: Option<&Node>,
        cancelled: &AtomicBool,
        events: &std::cell::Cell<usize>,
        messages: bool,
    ) -> Result<()> {
        live(cancelled)?;
        self.validate()?;
        ensure!(a.id.is_none() || node.is_some(), "Expired UIA handle");
        let mut point = node
            .and_then(|n| n.point)
            .or_else(|| a.x.zip(a.y).map(|(x, y)| [x, y]));
        let mut native = None;
        if let Some(node) = node {
            let el = self.elements.get(&node.key).context("Expired UIA handle")?;
            unsafe {
                ensure!(
                    el.CurrentIsEnabled()?.as_bool()
                        && !el.CurrentIsOffscreen()?.as_bool()
                        && !el.CurrentIsPassword()?.as_bool(),
                    "Control no longer available"
                );
                let rect = el.CurrentBoundingRectangle()?;
                point = Some([
                    (rect.left + rect.right) / 2 - self.area.x,
                    (rect.top + rect.bottom) / 2 - self.area.y,
                ]);
                self.screen(point.unwrap())?;
                let handle = el.CachedNativeWindowHandle()?.0 as isize;
                if handle != 0 {
                    native = Some(Owner::of(handle).context("Native control is gone")?);
                }
                if matches!(a.op.as_str(), "type" | "press") {
                    ensure!(
                        el.CurrentHasKeyboardFocus()?.as_bool()
                            || native.is_some_and(|owner| self.focused_child() == Some(owner)
                                && el
                                    .CurrentNativeWindowHandle()
                                    .is_ok_and(|hwnd| hwnd.0 as isize == owner.hwnd)),
                        "Key target lost focus"
                    );
                }
                if !messages && a.op == "click" {
                    if let Ok(p) =
                        el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                    {
                        live(cancelled)?;
                        return Ok(p.Toggle()?);
                    }
                    if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                        UIA_SelectionItemPatternId,
                    ) {
                        live(cancelled)?;
                        return Ok(p.Select()?);
                    }
                    if let Ok(p) =
                        el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    {
                        live(cancelled)?;
                        return Ok(p.Invoke()?);
                    }
                }
            }
        }
        let screen = point.map(|p| self.screen(p)).transpose()?;
        let keyboard = matches!(a.op.as_str(), "type" | "press");
        let target = if keyboard {
            let focused = self.focused_child().context("No focused child window")?;
            ensure!(
                native.is_none_or(|h| h == focused || h == self.owner),
                "Focused window changed"
            );
            focused
        } else if let Some(h) = native {
            h
        } else if let Some(pt) = screen {
            self.child(pt)?
        } else {
            bail!("Missing current target")
        };
        let h = target.hwnd as _;
        let deliver = |msg, wp, lp, synchronous| -> Result<()> {
            self.validate()?;
            ensure!(
                Owner::of(target.hwnd) == Some(target)
                    && (target == self.owner || unsafe { IsChild(self.owner.hwnd as _, h) } != 0),
                "Window target detached"
            );
            if keyboard && msg != WM_KEYUP {
                ensure!(
                    self.focused_child() == Some(target),
                    "Focus changed during keyboard input"
                );
            }
            if synchronous {
                message(target, msg, wp, lp)?;
            } else {
                ensure!(
                    unsafe { PostMessageW(h, msg, wp, lp) } != 0,
                    "Window input failed: {}",
                    std::io::Error::last_os_error()
                );
            }
            events.set(events.get() + 1);
            Ok(())
        };
        let post = |msg, wp, lp| deliver(msg, wp, lp, false);
        let send_key = |msg, wp, lp| deliver(msg, wp, lp, true);
        live(cancelled)?;
        match a.op.as_str() {
            "type" => {
                let text = a.text.as_deref().context("Missing text")?;
                for c in text
                    .replace("\r\n", "\n")
                    .replace('\n', "\r")
                    .encode_utf16()
                {
                    live(cancelled)?;
                    deliver(WM_CHAR, c as usize, 1, !messages)?;
                }
            }
            "press" => {
                let keys = a
                    .key
                    .as_deref()
                    .context("Missing key")?
                    .split('+')
                    .map(virtual_key)
                    .collect::<Result<Vec<_>>>()?;
                match keys.as_slice() {
                    [VK_CONTROL, VK_A] if standard_edit(target) => send_key(EM_SETSEL, 0, -1)?,
                    [key @ (VK_RETURN | VK_BACK | VK_SPACE)] if standard_edit(target) => {
                        send_key(WM_CHAR, *key as usize, 1)?
                    }
                    [key] => {
                        let data = 1
                            | ((unsafe { MapVirtualKeyW(*key as _, MAPVK_VK_TO_VSC) } as isize)
                                << 16);
                        post(WM_KEYDOWN, *key as usize, data)?;
                        post(WM_KEYUP, *key as usize, data | 0xc0000000)?;
                    }
                    _ => {
                        let id = accelerator(self.owner, &keys)?;
                        live(cancelled)?;
                        ensure!(
                            self.focused_child() == Some(target),
                            "Focus changed before accelerator"
                        );
                        message(self.owner, WM_COMMAND, (1 << 16) | id as usize, 0)?;
                        events.set(events.get() + 1);
                    }
                }
            }
            "scroll" => {
                let pt = screen.context("Missing scroll point")?;
                let delta = a.steps.context("Missing wheel steps")?.clamp(-100, 100) * 120;
                post(WM_MOUSEWHEEL, (delta as u16 as usize) << 16, packed(pt))?;
            }
            "click" | "double" | "drag" => {
                let mut p = screen.context("Missing pointer point")?;
                let end = if a.op == "drag" {
                    Some(self.screen(a.to.context("Missing endpoint")?)?)
                } else {
                    None
                };
                let mouse = |msg, buttons, mut pt| -> Result<()> {
                    ensure!(
                        unsafe { ScreenToClient(h, &mut pt) } != 0,
                        "Lost pointer window"
                    );
                    post(msg, buttons, packed(pt))
                };
                mouse(WM_MOUSEMOVE, 0, p)?;
                live(cancelled)?;
                mouse(WM_LBUTTONDOWN, 1, p)?;
                let result = (|| -> Result<()> {
                    if let Some(to) = end {
                        let mut drag = Drag::new([p.x, p.y], [to.x, to.y], a.ms.unwrap_or(0));
                        let start = Instant::now();
                        while let Some(due) = drag.due() {
                            while start.elapsed() < due {
                                live(cancelled)?;
                                thread::park_timeout(
                                    due.saturating_sub(start.elapsed())
                                        .min(Duration::from_millis(4)),
                                );
                            }
                            live(cancelled)?;
                            let [x, y] = drag.sample(start.elapsed());
                            let next = POINT { x, y };
                            mouse(WM_MOUSEMOVE, 1, next)?;
                            p = next;
                        }
                    }
                    Ok(())
                })();
                mouse(WM_LBUTTONUP, 0, p).context("Mouse release failed")?;
                result?;
                if a.op == "double" {
                    live(cancelled)?;
                    mouse(WM_LBUTTONDBLCLK, 1, p)?;
                    mouse(WM_LBUTTONUP, 0, p)?;
                }
            }
            _ => bail!("Unsupported native action"),
        }
        Ok(())
    }
}

fn packed(pt: POINT) -> isize {
    (pt.x as u16 as isize) | ((pt.y as u16 as isize) << 16)
}

pub(crate) fn virtual_key(s: &str) -> Result<u16> {
    let s = s.trim().replace(' ', "").to_ascii_uppercase();
    let v = match s.as_str() {
        "CTRL" | "CONTROL" | "CONTROL_L" | "CONTROL_R" | "CTRL_L" | "CTRL_R" => VK_CONTROL,
        "SHIFT" | "SHIFT_L" | "SHIFT_R" => VK_SHIFT,
        "ALT" | "ALT_L" | "ALT_R" => VK_MENU,
        "WINDOWS" | "WIN" | "SUPER" | "META" | "SUPER_L" | "META_L" | "WIN_L" => VK_LWIN,
        "SUPER_R" | "META_R" | "WIN_R" => VK_RWIN,
        "ENTER" | "RETURN" => VK_RETURN,
        "TAB" => VK_TAB,
        "BACK" | "BACKSPACE" | "BACK_SPACE" => VK_BACK,
        "DELETE" | "DEL" => VK_DELETE,
        "ESC" | "ESCAPE" => VK_ESCAPE,
        "HOME" => VK_HOME,
        "END" => VK_END,
        "LEFT" => VK_LEFT,
        "RIGHT" => VK_RIGHT,
        "UP" => VK_UP,
        "DOWN" => VK_DOWN,
        "PGDN" | "PAGEDOWN" | "PAGE_DOWN" => VK_NEXT,
        "PGUP" | "PAGEUP" | "PAGE_UP" => VK_PRIOR,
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_is_the_entire_runtime_id() {
        let key = |v: &[i32]| {
            identity(unsafe {
                windows::Win32::System::Variant::InitVariantFromInt32Array(v).unwrap()
            })
            .unwrap()
        };
        assert_ne!(key(&[12, 3]), key(&[1, 23]));
        assert_eq!(key(&[42, -9, 3]), key(&[42, -9, 3]));
        assert_ne!(key(&[42, -9, 3]), key(&[42, -9, 4]));
    }
    #[test]
    fn transient_read_retries_are_bounded() {
        let mut attempts = 0;
        let failure = retry_read::<()>(|| {
            attempts += 1;
            Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                UIA_E_ELEMENTNOTAVAILABLE as i32,
            ))
            .into())
        });
        assert!(failure.is_err());
        assert_eq!(attempts, 3);
        let mut other = 0;
        assert!(
            retry_read::<()>(|| {
                other += 1;
                bail!("gone")
            })
            .is_err()
        );
        assert_eq!(other, 1);
    }
    #[test]
    fn drag_skips_stale_samples_and_preserves_the_endpoint() {
        let mut drag = Drag::new([0, 0], [96, 192], 96);
        assert_eq!(drag.due(), Some(Duration::from_millis(16)));
        assert_eq!(drag.sample(Duration::from_millis(16)), [16, 32]);
        assert_eq!(drag.due(), Some(Duration::from_millis(32)));
        assert_eq!(drag.sample(Duration::from_millis(65)), [65, 130]);
        assert_eq!(drag.due(), Some(Duration::from_millis(81)));
        assert_eq!(drag.sample(Duration::from_millis(156)), [96, 192]);
        assert_eq!(drag.due(), None);
    }
    #[test]
    fn windows_key_aliases() {
        for (alias, key) in [
            ("Control_L", VK_CONTROL),
            ("Control_R", VK_CONTROL),
            ("Super_R", VK_RWIN),
            ("Shift_L", VK_SHIFT),
            ("Alt_R", VK_MENU),
            ("BackSpace", VK_BACK),
        ] {
            assert_eq!(virtual_key(alias).unwrap(), key);
        }
    }
}
