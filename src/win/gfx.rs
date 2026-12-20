//! GPU resources: one Direct3D/Direct2D device shared by everything, and one
//! DirectComposition surface for the island window.
//!
//! The whole device is dropped a few seconds after the panel closes (unless
//! the pill is showing), which hands its memory back to Windows.

use windows::core::{Interface, Result};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

pub struct Device {
    pub d3d: ID3D11Device,
    pub dxgi: IDXGIDevice,
    pub factory: ID2D1Factory1,
    pub d2d: ID2D1Device,
    pub dcomp: IDCompositionDevice,
}

impl Device {
    pub fn new() -> Result<Device> {
        unsafe {
            let mut d3d = None;
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
            let levels = [
                D3D_FEATURE_LEVEL_11_1,
                D3D_FEATURE_LEVEL_11_0,
                D3D_FEATURE_LEVEL_10_1,
                D3D_FEATURE_LEVEL_10_0,
            ];
            let hw = D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                flags,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            );
            if hw.is_err() {
                // No usable GPU (remote desktop, broken driver): software is fine for a small panel.
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    flags,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut d3d),
                    None,
                    None,
                )?;
            }
            let d3d: ID3D11Device =
                d3d.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
            let dxgi: IDXGIDevice = d3d.cast()?;
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&dxgi)?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            Ok(Device {
                d3d,
                dxgi,
                factory,
                d2d,
                dcomp,
            })
        }
    }

    /// Ask the driver to drop cached memory before the device goes away.
    pub fn trim(&self) {
        unsafe {
            if let Ok(ctx) = self.d3d.GetImmediateContext() {
                ctx.ClearState();
                ctx.Flush();
            }
            if let Ok(d3) = self.dxgi.cast::<IDXGIDevice3>() {
                d3.Trim();
            }
        }
    }
}

/// Process-wide factories that cost nothing to keep (no GPU memory).
pub struct Shared {
    pub dwrite: IDWriteFactory,
    pub wic: IWICImagingFactory,
    /// Windows 11's Segoe UI Variable, which has a cut for each range of sizes.
    variable_font: bool,
    pub icon_font: &'static str,
    /// Equal-width digits.
    pub figures: IDWriteTypography,
}

impl Shared {
    pub fn new() -> Result<Shared> {
        unsafe {
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let has = |name: &str| -> bool {
                let mut coll = None;
                if dwrite.GetSystemFontCollection(&mut coll, false).is_err() {
                    return false;
                }
                let Some(coll) = coll else { return false };
                let mut idx = 0u32;
                let mut exists = windows::core::BOOL(0);
                let h = windows::core::HSTRING::from(name);
                coll.FindFamilyName(&h, &mut idx, &mut exists).is_ok() && exists.as_bool()
            };
            // Windows 11 ships the variable Segoe UI and Fluent icons; Windows 10 has the older pair.
            let variable_font = has("Segoe UI Variable Text");
            let icon_font = if has("Segoe Fluent Icons") {
                "Segoe Fluent Icons"
            } else {
                "Segoe MDL2 Assets"
            };
            let figures = dwrite.CreateTypography()?;
            figures.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
            Ok(Shared {
                dwrite,
                wic,
                variable_font,
                icon_font,
                figures,
            })
        }
    }

    /// The right cut of the interface font for a size: drawn finer and tighter
    /// when large, wider and sturdier when small.
    pub fn text_font(&self, size: f32) -> &'static str {
        match size {
            _ if !self.variable_font => "Segoe UI",
            s if s >= 18.0 => "Segoe UI Variable Display",
            s if s <= 11.0 => "Segoe UI Variable Small",
            _ => "Segoe UI Variable Text",
        }
    }
}

/// The swap chain and composition tree behind one window.
pub struct Surface {
    pub swap: IDXGISwapChain1,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    pub dc: ID2D1DeviceContext,
    pub px_w: u32,
    pub px_h: u32,
    pub dpi: f32,
}

impl Surface {
    pub fn new(dev: &Device, hwnd: HWND, px_w: u32, px_h: u32, dpi: f32) -> Result<Surface> {
        unsafe {
            let factory: IDXGIFactory2 = {
                let adapter = dev.dxgi.GetAdapter()?;
                adapter.GetParent()?
            };
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: px_w.max(1),
                Height: px_h.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swap = factory.CreateSwapChainForComposition(&dev.d3d, &desc, None)?;
            let target = dev.dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = dev.dcomp.CreateVisual()?;
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            dev.dcomp.Commit()?;
            let dc = dev
                .d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let s = Surface {
                swap,
                _target: target,
                _visual: visual,
                dc,
                px_w: px_w.max(1),
                px_h: px_h.max(1),
                dpi,
            };
            s.bind()?;
            Ok(s)
        }
    }

    fn bind(&self) -> Result<()> {
        unsafe {
            let buffer: IDXGISurface = self.swap.GetBuffer(0)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: self.dpi,
                dpiY: self.dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bmp = self.dc.CreateBitmapFromDxgiSurface(&buffer, Some(&props))?;
            self.dc.SetTarget(&bmp);
            self.dc.SetDpi(self.dpi, self.dpi);
            self.dc
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(())
        }
    }

    /// Resize in place (the pill and the open panel share one surface).
    pub fn resize(&mut self, px_w: u32, px_h: u32, dpi: f32) -> Result<()> {
        let (px_w, px_h) = (px_w.max(1), px_h.max(1));
        if px_w == self.px_w && px_h == self.px_h && dpi == self.dpi {
            return Ok(());
        }
        unsafe {
            self.dc.SetTarget(None);
            self.swap
                .ResizeBuffers(0, px_w, px_h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
        }
        self.px_w = px_w;
        self.px_h = px_h;
        self.dpi = dpi;
        self.bind()
    }

    /// Size in DIPs.
    pub fn dip_size(&self) -> (f32, f32) {
        let s = self.dpi / 96.0;
        (self.px_w as f32 / s, self.px_h as f32 / s)
    }

    /// Show the frame. Returns false if the device was lost and must be rebuilt.
    pub fn present(&self) -> bool {
        unsafe {
            let hr = self.swap.Present(1, DXGI_PRESENT(0));
            !(hr == DXGI_ERROR_DEVICE_REMOVED || hr == DXGI_ERROR_DEVICE_RESET)
        }
    }
}
