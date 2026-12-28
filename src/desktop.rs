use anyhow::{Result, ensure};
use std::{io, mem::size_of, ptr::null_mut, slice};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

pub fn init() -> Result<()> {
    unsafe {
        let pm = DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2;
        SetProcessDpiAwarenessContext(pm);
        ensure!(
            AreDpiAwarenessContextsEqual(GetThreadDpiAwarenessContext(), pm) != 0,
            "PMv2 required"
        );
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
pub fn monitor() -> Result<(RECT, f32)> {
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    unsafe {
        let display = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        check(GetMonitorInfoW(display, &mut mi), "Monitor")?;
        let (mut x, mut y) = (0, 0);
        ensure!(
            GetDpiForMonitor(display, MDT_EFFECTIVE_DPI, &mut x, &mut y) >= 0 && x > 0,
            "Monitor DPI unavailable"
        );

        Ok((mi.rcWork, x as f32 / 96.))
    }
}
pub type Pixel = [u8; 4];
pub fn check(ok: i32, op: &str) -> Result<()> {
    if ok == 0 {
        Err(anyhow::anyhow!(
            "{op} failed: {}",
            io::Error::last_os_error()
        ))
    } else {
        Ok(())
    }
}
pub struct Dib {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    ptr: *mut Pixel,
    pub width: i32,
    pub height: i32,
}
impl Dib {
    pub fn new(width: i32, height: i32) -> Result<Self> {
        ensure!(
            width > 0 && height > 0 && i64::from(width) * i64::from(height) <= 80_000_000,
            "Unsupported display size"
        );
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut dib = Self {
                dc: CreateCompatibleDC(null_mut()),
                bmp: null_mut(),
                old: null_mut(),
                ptr: null_mut(),
                width,
                height,
            };
            check((!dib.dc.is_null()) as i32, "CreateCompatibleDC")?;
            let mut pixels = null_mut();
            dib.bmp = CreateDIBSection(dib.dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            check(
                (!dib.bmp.is_null() && !pixels.is_null()) as i32,
                "CreateDIBSection",
            )?;
            dib.ptr = pixels.cast();
            dib.old = SelectObject(dib.dc, dib.bmp);
            check((!dib.old.is_null()) as i32, "SelectObject")?;
            Ok(dib)
        }
    }
    pub fn pixels(&mut self) -> &mut [Pixel] {
        unsafe { slice::from_raw_parts_mut(self.ptr, (self.width * self.height) as usize) }
    }
}
impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            if !self.old.is_null() {
                SelectObject(self.dc, self.old);
            }
            if !self.bmp.is_null() {
                DeleteObject(self.bmp);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
        }
    }
}

#[link(name = "dwmapi", kind = "raw-dylib")]
unsafe extern "system" {
    fn DwmGetWindowAttribute(hwnd: HWND, attribute: u32, out: *mut RECT, size: u32) -> i32;
}
fn visible_bounds(window: RECT, frame: Option<RECT>) -> Area {
    let r = frame
        .filter(|r| r.left < r.right && r.top < r.bottom)
        .unwrap_or(window);
    Area {
        x: r.left,
        y: r.top,
        w: r.right - r.left,
        h: r.bottom - r.top,
    }
}
#[test]
fn invisible_resize_edges_are_excluded_from_input_and_capture() {
    let outer = RECT {
        left: 0,
        top: 0,
        right: 960,
        bottom: 940,
    };
    let frame = RECT {
        left: 9,
        top: 0,
        right: 951,
        bottom: 931,
    };
    assert_eq!(
        visible_bounds(outer, Some(frame)),
        Area {
            x: 9,
            y: 0,
            w: 942,
            h: 931
        }
    );
    assert_eq!(visible_bounds(outer, None).w, 960);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner {
    pub hwnd: isize,
    pub pid: u32,
    thread: u32,
}
impl Owner {
    pub fn of(hwnd: isize) -> Option<Self> {
        let mut pid = 0;
        let thread = unsafe { GetWindowThreadProcessId(hwnd as HWND, &mut pid) };
        (thread != 0).then_some(Self { hwnd, pid, thread })
    }
    pub fn foreground() -> Option<Self> {
        Self::of(unsafe { GetForegroundWindow() } as isize)
    }
    pub fn current() -> Option<Self> {
        Self::foreground()
    }
    pub fn bounds(self) -> Result<Area> {
        let mut r = RECT::default();
        check(
            unsafe { GetWindowRect(self.hwnd as HWND, &mut r) },
            "Window bounds",
        )?;
        let mut frame = RECT::default();
        let ok = unsafe {
            DwmGetWindowAttribute(self.hwnd as HWND, 9, &mut frame, size_of::<RECT>() as u32)
        };
        Ok(visible_bounds(r, (ok >= 0).then_some(frame)))
    }
}

pub struct Scene {
    pub area: Area,
    pub pixels: Vec<Pixel>,
}

pub async fn escape() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
    let mut previous = false;
    let mut last = None::<std::time::Instant>;
    loop {
        let down = unsafe { GetAsyncKeyState(VK_ESCAPE as i32) } < 0;
        if down
            && !previous
            && last
                .replace(std::time::Instant::now())
                .is_some_and(|t| t.elapsed().as_millis() < 400)
        {
            return;
        }
        previous = down;
        tokio::time::sleep(std::time::Duration::from_millis(16)).await;
    }
}
pub fn instance() -> Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::{Win32::System::Threading::CreateMutexW, core::w};
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, w!(r"Local\dark.desktop.v1"));
        check((!h.is_null()) as i32, "Instance mutex")?;
        let guard = OwnedHandle::from_raw_handle(h);
        ensure!(
            GetLastError() != ERROR_ALREADY_EXISTS,
            "Dark is already running"
        );
        Ok(guard)
    }
}
