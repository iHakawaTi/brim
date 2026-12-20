//! Decoding cover art: bytes from the media worker into a Direct2D bitmap,
//! plus the 8x8 miniature the album look takes its color and light from.

use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;

use crate::core::layout::Rect;
use crate::core::theme::Rgba;
use crate::win::gfx::Shared;

/// Covers are drawn at most ~300 DIPs; decoding at 320px keeps memory tiny
/// even when an app hands over a 3000px image.
const MAX_SIDE: u32 = 320;

pub fn decode(
    shared: &Shared,
    dc: &ID2D1DeviceContext,
    bytes: &[u8],
) -> Result<(ID2D1Bitmap, Option<[u8; 256]>)> {
    unsafe {
        let stream = shared.wic.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder = shared.wic.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h)?;
        let scale = (MAX_SIDE as f32 / w.max(h).max(1) as f32).min(1.0);
        let (sw, sh) = (
            ((w as f32 * scale) as u32).max(1),
            ((h as f32 * scale) as u32).max(1),
        );
        let scaler = shared.wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, sw, sh, WICBitmapInterpolationModeFant)?;
        let conv = shared.wic.CreateFormatConverter()?;
        conv.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeMedianCut,
        )?;
        let mini = miniature(shared, &conv).ok();
        let bmp = dc.CreateBitmapFromWicBitmap(&conv, None)?;
        Ok((bmp.into(), mini))
    }
}

/// The cover as 8x8 BGRA pixels.
fn miniature(shared: &Shared, src: &IWICFormatConverter) -> Result<[u8; 256]> {
    unsafe {
        let small = shared.wic.CreateBitmapScaler()?;
        small.Initialize(src, 8, 8, WICBitmapInterpolationModeFant)?;
        let mut px = [0u8; 256];
        small.CopyPixels(std::ptr::null(), 8 * 4, &mut px)?;
        Ok(px)
    }
}

/// Average of premultiplied BGRA pixels, skipping near-black and near-white
/// pixels (borders and letterboxing would wash the color out).
pub fn average_bgra(px: &[u8]) -> Rgba {
    let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
    for p in px.as_chunks::<4>().0 {
        let (pb, pg, pr) = (p[0] as u32, p[1] as u32, p[2] as u32);
        let sum = pr + pg + pb;
        if !(40..=720).contains(&sum) {
            continue;
        }
        r += pr;
        g += pg;
        b += pb;
        n += 1;
    }
    if n == 0 {
        return Rgba::rgb(40, 40, 48);
    }
    Rgba::rgb((r / n) as u8, (g / n) as u8, (b / n) as u8)
}

/// A brush that paints 8x8 colors smoothly across `body`.
pub fn light_brush(dc: &ID2D1DeviceContext, px: &[u8; 256], body: Rect) -> Result<ID2D1Brush> {
    unsafe {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let size = D2D_SIZE_U {
            width: 8,
            height: 8,
        };
        let bmp = dc.CreateBitmap(size, Some(px.as_ptr() as *const _), 32, &props)?;
        let brush = dc.CreateBitmapBrush(
            &bmp,
            Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_INTERPOLATION_MODE_CUBIC,
            }),
            None,
        )?;
        brush.SetTransform(&windows_numerics::Matrix3x2 {
            M11: body.w / 8.0,
            M12: 0.0,
            M21: 0.0,
            M22: body.h / 8.0,
            M31: body.x,
            M32: body.y,
        });
        Ok(brush.into())
    }
}
