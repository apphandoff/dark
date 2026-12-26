use crate::desktop::{Area, Pixel, Scene};
use anyhow::{Context, Result, ensure};
use std::{sync::mpsc, time::Duration};
use tokio::time::Instant;
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::*,
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::{HMODULE, POINT},
        Graphics::{
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, IDXGIDevice},
            Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
        },
        System::{
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            WinRT::{
                Direct3D11::*, Graphics::Capture::IGraphicsCaptureItemInterop,
                RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
            },
        },
    },
    core::{Interface, factory},
};

pub struct Apartment;
impl Apartment {
    pub fn enter() -> Result<Self> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

pub struct Stream {
    item: GraphicsCaptureItem,
    gpu: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    signal: mpsc::Receiver<()>,
    token: i64,
    context: ID3D11DeviceContext,
    staging: ID3D11Texture2D,
    area: Area,
    frequency: i64,
    _apartment: Apartment,
}

impl Drop for Stream {
    fn drop(&mut self) {
        crate::config::log("capture", "closing frame pool");
        let _ = self.pool.RemoveFrameArrived(self.token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
        unsafe {
            self.context.Flush();
        }
        crate::config::log("capture", "frame pool closed");
    }
}

impl Stream {
    pub fn open(area: Area) -> Result<Self> {
        unsafe {
            let apartment = Apartment::enter()?;
            let mut frequency = 0;
            QueryPerformanceFrequency(&mut frequency)?;
            let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let item: GraphicsCaptureItem = if let Some(owner) = crate::config::window() {
                crate::config::check_scope()?;
                interop.CreateForWindow(windows::Win32::Foundation::HWND(owner.hwnd as _))?
            } else {
                interop.CreateForMonitor(MonitorFromPoint(
                    POINT::default(),
                    MONITOR_DEFAULTTOPRIMARY,
                ))?
            };
            let size = item.Size()?;
            ensure!(
                size.Width == area.w && size.Height == area.h,
                "Capture size mismatch"
            );
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .or_else(|_| {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            })
            .context("D3D11 capture device")?;
            let device = device.context("D3D11 capture device")?;
            let gpu: IDirect3DDevice =
                CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            let mut staging = None;
            device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: area.w as u32,
                    Height: area.h as u32,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_STAGING,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut staging),
            )?;
            let (pool, session, signal, token) = Self::start(&gpu, &item)?;
            Ok(Self {
                item,
                gpu,
                area,
                pool,
                session,
                signal,
                token,
                frequency,
                context: context.context("D3D11 capture context")?,
                staging: staging.context("Readback texture")?,
                _apartment: apartment,
            })
        }
    }
    fn start(
        gpu: &IDirect3DDevice,
        item: &GraphicsCaptureItem,
    ) -> Result<(
        Direct3D11CaptureFramePool,
        GraphicsCaptureSession,
        mpsc::Receiver<()>,
        i64,
    )> {
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            gpu,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            item.Size()?,
        )?;
        let session = pool.CreateCaptureSession(item)?;
        session.SetIsCursorCaptureEnabled(false)?;
        let (tx, signal) = mpsc::sync_channel(1);
        let token = pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            let _ = tx.try_send(());
            Ok(())
        }))?;
        session.StartCapture()?;
        Ok((pool, session, signal, token))
    }
    pub fn refresh(&mut self) -> Result<()> {
        crate::config::check_scope()?;
        let fresh = Self::start(&self.gpu, &self.item)?;
        let _ = self.pool.RemoveFrameArrived(self.token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
        (self.pool, self.session, self.signal, self.token) = fresh;
        Ok(())
    }
    pub fn next(&self) -> Result<Option<(Instant, Scene)>> {
        if self.signal.recv_timeout(Duration::from_millis(32)).is_err() {
            return Ok(None);
        }
        let Ok(mut frame) = self.pool.TryGetNextFrame() else {
            return Ok(None);
        };
        if let Ok(newer) = self.pool.TryGetNextFrame() {
            frame.Close()?;
            frame = newer
        }
        let area = self.area;
        let size = frame.ContentSize()?;
        ensure!(
            size.Width == area.w && size.Height == area.h,
            "Display changed during capture"
        );
        unsafe {
            let mut qpc = 0;
            QueryPerformanceCounter(&mut qpc)?;
            let ticks = qpc as i128 * 10000000 / self.frequency as i128
                - frame.SystemRelativeTime()?.Duration as i128;
            if ticks > 1_000_000 {
                frame.Close()?;
                return Ok(None);
            }
            let at = Instant::now() - Duration::from_nanos(ticks.max(0) as u64 * 100);
            let texture: ID3D11Texture2D = frame
                .Surface()?
                .cast::<IDirect3DDxgiInterfaceAccess>()?
                .GetInterface()?;
            self.context.CopyResource(&self.staging, &texture);
            frame.Close()?;
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            let mut pixels = Vec::with_capacity((area.w * area.h) as usize);
            self.context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            for y in 0..area.h as usize {
                let row = map
                    .pData
                    .cast::<u8>()
                    .add(y * map.RowPitch as usize)
                    .cast::<Pixel>();
                pixels.extend_from_slice(std::slice::from_raw_parts(row, area.w as usize));
            }
            self.context.Unmap(&self.staging, 0);
            Ok(Some((at, Scene { area, pixels })))
        }
    }
}
