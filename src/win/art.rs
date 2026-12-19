//! Decoding cover art: bytes from the media worker into a Direct2D bitmap,
//! plus the cover's average color for the album look.

use windows::core::Result;
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1DeviceContext};
use windows::Win32::Graphics::Imaging::*;

use crate::core::theme::Rgba;
use crate::win::gfx::Shared;

/// Covers are drawn at most ~200 DIPs; decoding at 256px keeps memory tiny
/// even when an app hands over a 3000px image.
const MAX_SIDE: u32 = 256;

pub fn decode(
    shared: &Shared,
    dc: &ID2D1DeviceContext,
    bytes: &[u8],
) -> Result<(ID2D1Bitmap, Option<Rgba>)> {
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
        let avg = average(shared, &conv).ok();
        let bmp = dc.CreateBitmapFromWicBitmap(&conv, None)?;
        Ok((bmp.into(), avg))
    }
}

fn average(shared: &Shared, src: &IWICFormatConverter) -> Result<Rgba> {
    unsafe {
        let small = shared.wic.CreateBitmapScaler()?;
        small.Initialize(src, 8, 8, WICBitmapInterpolationModeFant)?;
        let mut px = [0u8; 8 * 8 * 4];
        small.CopyPixels(std::ptr::null(), 8 * 4, &mut px)?;
        Ok(average_bgra(&px))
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
