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

pub fn interactive() -> bool {
    use windows_sys::Win32::System::StationsAndDesktops::*;
    static VISIBLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VISIBLE.get_or_init(|| unsafe {
        let mut flags = USEROBJECTFLAGS::default();
        GetUserObjectInformationW(
            GetProcessWindowStation(),
            UOI_FLAGS,
            std::ptr::from_mut(&mut flags).cast(),
            size_of::<USEROBJECTFLAGS>() as _,
            null_mut(),
        ) != 0
            && flags.dwFlags & WSF_VISIBLE as u32 != 0
    })
}

pub fn cursor() -> Result<POINT> {
    let mut pt = POINT::default();
    check(unsafe { GetPhysicalCursorPos(&mut pt) }, "Cursor")?;
    Ok(pt)
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
pub fn virtual_screen() -> Area {
    unsafe {
        Area {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            w: GetSystemMetrics(SM_CXVIRTUALSCREEN),
            h: GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    }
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
        if crate::config::trial_clicks() {
            crate::config::window()
        } else {
            Self::foreground()
        }
    }
    pub fn check(self, actual: Option<Self>) -> Result<()> {
        ensure!(Some(self) == actual, "Task window lost focus");
        Ok(())
    }
    pub fn bounds(self) -> Result<Area> {
        let mut r = RECT::default();
        check(
            unsafe { GetWindowRect(self.hwnd as HWND, &mut r) },
            "Window bounds",
        )?;
        Ok(Area {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
        })
    }
    pub fn focused(self) -> Result<()> {
        self.check(Self::current())
    }
}

pub fn focus() -> (HWND, HWND) {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetGUIThreadInfo(0, &mut info);
        (GetForegroundWindow(), info.hwndFocus)
    }
}

impl Area {
    pub fn point(self, x: i32, y: i32) -> [i32; 2] {
        [
            self.x + (x * (self.w - 1) + 500) / 1000,
            self.y + (y * (self.h - 1) + 500) / 1000,
        ]
    }
    pub fn around(self, [x, y]: [i32; 2], w: i32, h: i32) -> Self {
        let (w, h) = (w.min(self.w), h.min(self.h));
        Self {
            x: (x - w / 2).clamp(self.x, self.x + self.w - w),
            y: (y - h / 2).clamp(self.y, self.y + self.h - h),
            w,
            h,
        }
    }
    pub fn contact_area(self, point: [i32; 2]) -> Self {
        self.around(point, 145, 65)
    }
    pub fn capture(self) -> Result<Dib> {
        ensure!(
            !crate::config::scoped(),
            "Desktop capture disabled in scoped trials"
        );
        let dib = Dib::new(self.w, self.h)?;
        unsafe {
            let dc = GetDC(null_mut());
            check((!dc.is_null()) as i32, "Desktop DC")?;
            let result = check(
                BitBlt(
                    dib.dc,
                    0,
                    0,
                    self.w,
                    self.h,
                    dc,
                    self.x,
                    self.y,
                    SRCCOPY | CAPTUREBLT,
                ),
                "Desktop capture",
            );
            ReleaseDC(null_mut(), dc);
            result?;
            check(GdiFlush(), "Screen flush")?;
        }
        Ok(dib)
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn absolute(self, x: i32, y: i32) -> Result<(i32, i32)> {
        ensure!(self.contains(x, y), "Outside the virtual desktop");
        let center =
            |s: i32, n: i32| ((i64::from(s) * 65536 + 32768) / i64::from(n)).min(65535) as i32;
        Ok((center(x - self.x, self.w), center(y - self.y, self.h)))
    }
}
#[derive(Clone)]
pub struct Scene {
    pub area: Area,
    pub pixels: Vec<Pixel>,
}

impl Scene {
    pub fn crop(&self, area: Area) -> Self {
        let mut pixels = Vec::with_capacity((area.w * area.h) as usize);
        for y in area.y..area.y + area.h {
            if self.area.contains(area.x, y) && self.area.contains(area.x + area.w - 1, y) {
                let start = ((y - self.area.y) * self.area.w + area.x - self.area.x) as usize;
                pixels.extend_from_slice(&self.pixels[start..start + area.w as usize]);
            } else {
                pixels.extend(
                    (area.x..area.x + area.w).map(|x| self.sample(x, y).unwrap_or_default()),
                );
            }
        }
        Self { area, pixels }
    }

    pub fn changed_in(&self, now: &Self) -> bool {
        self.changed_across(now, self.area)
    }

    pub fn changed_across(&self, now: &Self, target: Area) -> bool {
        let a = self.area;
        let mut changed = 0;
        let mut edges = 0;
        let mut left = a.x + a.w;
        let mut right = a.x;
        let mut top = a.y + a.h;
        let mut bottom = a.y;
        for y in a.y..a.y + a.h - 2 {
            for x in a.x..a.x + a.w - 2 {
                let Some(q) = now.sample(x, y) else { continue };
                let p = self.sample(x, y).unwrap();
                if (0..3).all(|i| p[i].abs_diff(q[i]) < 45) {
                    continue;
                }
                changed += 1;
                let contrast = |scene: &Self, p: Pixel| {
                    scene
                        .sample(x + 2, y + 2)
                        .is_some_and(|r| (0..3).any(|i| r[i].abs_diff(p[i]) > 64))
                };
                if contrast(self, p) != contrast(now, q) {
                    edges += 1;
                    left = left.min(x);
                    right = right.max(x);
                    top = top.min(y);
                    bottom = y;
                }
                if changed >= 48
                    && edges >= 16
                    && left < target.x + target.w
                    && right >= target.x
                    && top < target.y + target.h
                    && bottom >= target.y
                {
                    return true;
                }
            }
        }
        false
    }

    pub fn read(area: Area) -> Result<Self> {
        Ok(Self {
            area,
            pixels: area.capture()?.pixels().to_vec(),
        })
    }

    pub(crate) fn sample(&self, x: i32, y: i32) -> Option<Pixel> {
        let a = self.area;
        a.contains(x, y)
            .then(|| self.pixels[((y - a.y) * a.w + x - a.x) as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_adopt_a_different_foreground() {
        let initial = Owner {
            hwnd: 1,
            pid: 100,
            thread: 10,
        };
        let other = Owner {
            hwnd: 2,
            pid: 200,
            thread: 20,
        };
        for (frame, permitted) in [(initial, true), (other, false), (other, false)] {
            assert_eq!(initial.check(Some(frame)).is_ok(), permitted);
        }
        assert!(initial.check(None).is_err());
        assert!(
            initial
                .check(Some(Owner {
                    pid: initial.pid + 1,
                    ..initial
                }))
                .is_err()
        );
    }
    #[test]
    fn negative_origin() {
        let a = Area {
            x: -2560,
            y: -540,
            w: 4480,
            h: 1980,
        };
        for (x, y) in [(-2560, -540), (-1, 0), (0, 0), (1919, 1439)] {
            let (u, v) = a.absolute(x, y).unwrap();
            assert_eq!((a.x + ((u * a.w) >> 16), a.y + ((v * a.h) >> 16)), (x, y));
        }
        assert!(a.absolute(1920, 0).is_err());
    }
}
