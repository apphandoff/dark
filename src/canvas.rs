use crate::desktop::Area;
use crate::desktop::{Dib, Pixel};
use anyhow::{Context, Result, ensure};
use windows::{
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectWrite::*,
            Dxgi::{Common::*, IDXGIDevice},
        },
    },
    core::{Interface, w},
};
use windows_numerics::{Matrix3x2, Vector2};
pub type Rect = D2D_RECT_F;
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn rgba(hex: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 255) as f32 / 255.,
        g: ((hex >> 8) & 255) as f32 / 255.,
        b: (hex & 255) as f32 / 255.,
        a,
    }
}
fn props(bitmap_options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.,
        dpiY: 96.,
        bitmapOptions: bitmap_options,
        ..Default::default()
    }
}
fn device(driver: D3D_DRIVER_TYPE) -> Result<ID2D1Device> {
    unsafe {
        let mut gpu = None;
        D3D11CreateDevice(
            None,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut gpu),
            None,
            None,
        )?;
        let dx: IDXGIDevice = gpu.context("D3D11")?.cast()?;
        Ok(D2D1CreateDevice(&dx, None)?)
    }
}
fn cursor(factory: &ID2D1Factory) -> Result<ID2D1PathGeometry> {
    use svgtypes::{SimplePathSegment::*, SimplifyingPathParser};
    const SOURCE: &str = include_str!("../assets/cursor.svg");
    let data = SOURCE
        .split_once(" d=\"")
        .context("SVG path")?
        .1
        .split('"')
        .next()
        .unwrap();
    let p = |x: f64, y: f64| point(x as _, y as _);
    unsafe {
        let shape = factory.CreatePathGeometry()?;
        let sink = shape.Open()?;
        sink.SetFillMode(D2D1_FILL_MODE_ALTERNATE);
        let mut open = false;
        for segment in SimplifyingPathParser::from(data) {
            match segment? {
                MoveTo { x, y } => {
                    sink.BeginFigure(p(x, y), D2D1_FIGURE_BEGIN_FILLED);
                    open = true
                }
                LineTo { x, y } => sink.AddLine(p(x, y)),
                CurveTo {
                    x1,
                    y1,
                    x2,
                    y2,
                    x,
                    y,
                } => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: p(x1, y1),
                    point2: p(x2, y2),
                    point3: p(x, y),
                }),
                Quadratic { x1, y1, x, y } => {
                    sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                        point1: p(x1, y1),
                        point2: p(x, y),
                    })
                }
                ClosePath => {
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    open = false
                }
            }
        }

        if open {
            sink.EndFigure(D2D1_FIGURE_END_CLOSED)
        }
        sink.Close()?;
        Ok(shape)
    }
}
pub struct Text {
    layout: IDWriteTextLayout,
    pub width: f32,
    pub height: f32,
}
pub struct Canvas {
    dc: ID2D1DeviceContext,
    frame: ID2D1Bitmap1,
    staging: ID2D1Bitmap1,
    ink: ID2D1SolidColorBrush,
    arrow: ID2D1PathGeometry,
    emblem: ID2D1Bitmap1,
    write: IDWriteFactory,
    area: Area,
}
impl Canvas {
    pub fn new(area: Area) -> Result<Self> {
        let d2d = device(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| device(D3D_DRIVER_TYPE_WARP))?;
        unsafe {
            let dc = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetUnitMode(D2D1_UNIT_MODE_PIXELS);
            dc.SetDpi(96., 96.);
            let frame = dc.CreateBitmap(
                D2D_SIZE_U {
                    width: area.w as _,
                    height: area.h as _,
                },
                None,
                0,
                &props(D2D1_BITMAP_OPTIONS_TARGET),
            )?;
            let staging = dc.CreateBitmap(
                D2D_SIZE_U {
                    width: area.w as _,
                    height: area.h as _,
                },
                None,
                0,
                &props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW),
            )?;
            dc.SetTarget(&frame);
            dc.BeginDraw();
            dc.Clear(None);
            dc.EndDraw(None, None)?;
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let f = dc.GetFactory()?;
            let ink = dc.CreateSolidColorBrush(&rgba(0, 1.), None)?;
            let arrow = cursor(&f)?;
            let mut png =
                image::load_from_memory(include_bytes!("../assets/emblem.png"))?.into_rgba8();
            for pixel in png.pixels_mut() {
                pixel.0.swap(0, 2);
                let a = pixel[3] as u16;
                for v in &mut pixel.0[..3] {
                    *v = ((*v as u16 * a + 127) / 255) as u8;
                }
            }
            let emblem = dc.CreateBitmap(
                D2D_SIZE_U {
                    width: png.width(),
                    height: png.height(),
                },
                Some(png.as_ptr().cast()),
                png.width() * 4,
                &props(D2D1_BITMAP_OPTIONS_NONE),
            )?;
            let write = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Self {
                dc,
                frame,
                staging,
                ink,
                arrow,
                emblem,
                write,
                area,
            })
        }
    }
    pub fn paint(&self, dib: &mut Dib, width: i32, height: i32, draw: impl FnOnce()) -> Result<()> {
        unsafe {
            self.dc.BeginDraw();
            self.dc.Clear(None);
            draw();
            self.dc.EndDraw(None, None)?;
        }
        self.readback(
            dib,
            Area {
                x: 0,
                y: 0,
                w: width,
                h: height,
            },
        )
    }
    fn ink(&self, color: u32, opacity: f32) -> &ID2D1SolidColorBrush {
        unsafe { self.ink.SetColor(&rgba(color, opacity.clamp(0., 1.))) }
        &self.ink
    }
    pub fn layout(&self, s: &str, size: f32, wrap: f32, heavy: bool) -> Result<Text> {
        let units: Vec<_> = s.encode_utf16().collect();
        unsafe {
            let weight = if heavy {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            let fmt = self.write.CreateTextFormat(
                w!("Segoe UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("en-us"),
            )?;
            let layout =
                self.write
                    .CreateTextLayout(&units, &fmt, wrap.max(size * 2.), self.area.h as _)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok(Text {
                layout,
                width: m.widthIncludingTrailingWhitespace.ceil(),
                height: m.height.ceil(),
            })
        }
    }
    pub fn text(&self, t: &Text, x: f32, y: f32, color: u32, alpha: f32) {
        unsafe {
            self.dc.DrawTextLayout(
                point(x, y),
                &t.layout,
                self.ink(color, alpha),
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            )
        }
    }
    pub fn fill(&self, r: Rect, radius: f32, c: u32, a: f32) {
        let shape = D2D1_ROUNDED_RECT {
            rect: r,
            radiusX: radius,
            radiusY: radius,
        };
        unsafe { self.dc.FillRoundedRectangle(&shape, self.ink(c, a)) }
    }
    pub fn emblem(&self, r: Rect, alpha: f32) {
        unsafe {
            self.dc.DrawBitmap(
                &self.emblem,
                Some(&r),
                alpha,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            )
        }
    }
    pub fn cursor(&self, x: f32, y: f32, k: f32) {
        let size = 2.12 * k;
        unsafe {
            for (dy, width, color, opacity) in [
                (2., 2.6, 0x00112f, 0.16),
                (1., 1.8, 0x00112f, 0.26),
                (0., 1.36, 0xffffff, 0.98),
            ] {
                self.dc.SetTransform(&Matrix3x2 {
                    M11: size,
                    M22: size,
                    M31: x - 0.672 * size,
                    M32: y - 0.674 * size + dy * k,
                    ..Default::default()
                });
                self.dc
                    .DrawGeometry(&self.arrow, self.ink(color, opacity), width, None);
            }
            self.dc
                .FillGeometry(&self.arrow, self.ink(0x087eea, 1.), None);
            self.dc.SetTransform(&Matrix3x2::identity());
        }
    }
    fn readback(&self, dib: &mut Dib, a: Area) -> Result<()> {
        ensure!(
            a.x >= 0
                && a.y >= 0
                && a.w > 0
                && a.h > 0
                && a.x + a.w <= self.area.w
                && a.y + a.h <= self.area.h
        );
        unsafe {
            let staging = &self.staging;
            let region = D2D_RECT_U {
                left: a.x as _,
                right: (a.x + a.w) as _,
                top: a.y as _,
                bottom: (a.y + a.h) as _,
            };
            staging.CopyFromBitmap(None, &self.frame, Some(&region))?;
            let mapped = staging.Map(D2D1_MAP_OPTIONS_READ)?;
            let stride = dib.width as usize;
            let out = dib.pixels();
            for row in 0..a.h as usize {
                let start = mapped.bits.add(row * mapped.pitch as usize);
                out[row * stride..row * stride + a.w as usize]
                    .copy_from_slice(std::slice::from_raw_parts(start.cast::<Pixel>(), a.w as _));
            }
            staging.Unmap()?;
            Ok(())
        }
    }
}
