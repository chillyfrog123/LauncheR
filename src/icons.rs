use gpui::RenderImage;
use std::{ptr::null_mut, sync::Arc};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    System::Com::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};
const SIZE: i32 = 32;

pub fn brand_icon() -> Arc<RenderImage> {
    png(include_bytes!("../icons/LauncheR.png"))
}
pub fn command() -> Arc<RenderImage> {
    png(include_bytes!("../icons/command-1.png"))
}
pub fn plugin() -> Arc<RenderImage> {
    png(include_bytes!("../icons/plugin.png"))
}
fn png(bytes: &[u8]) -> Arc<RenderImage> {
    let mut image = image::load_from_memory(bytes).unwrap().to_rgba8();
    for p in image.pixels_mut() {
        p.0.swap(0, 2)
    }
    Arc::new(RenderImage::new([image::Frame::new(image)]))
}

pub fn load(target: &str) -> Option<Arc<RenderImage>> {
    let path: Vec<_> = target.encode_utf16().chain([0]).collect();
    unsafe {
        // Executables can expose their icon directly even when Shell PIDLs
        // or the shell icon cache are unavailable.
        if target.to_ascii_lowercase().ends_with(".exe") {
            let mut icon = null_mut();
            ExtractIconExW(path.as_ptr(), 0, &mut icon, null_mut(), 1);
            if !icon.is_null() {
                let pixels = draw(icon);
                DestroyIcon(icon);
                if let Some(frame) = pixels {
                    return Some(Arc::new(RenderImage::new([image::Frame::new(frame)])));
                }
            }
        }
        let initialized = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let mut info = SHFILEINFOW::default();
        let pidl = ILCreateFromPathW(path.as_ptr());
        if !pidl.is_null() {
            SHGetFileInfoW(
                pidl.cast(),
                0,
                &mut info,
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_PIDL | SHGFI_LARGEICON,
            );
            ILFree(pidl);
        }
        let pixels = if !info.hIcon.is_null() {
            let pixels = draw(info.hIcon);
            DestroyIcon(info.hIcon);
            pixels
        } else {
            None
        };
        if initialized {
            CoUninitialize()
        }
        pixels.map(|p| Arc::new(RenderImage::new([image::Frame::new(p)])))
    }
}

// Render onto black and white in the same top-down DIB. The difference
// recovers alpha for both classic masked and modern translucent icons.
fn draw(icon: HICON) -> Option<image::RgbaImage> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -2 * SIZE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let dc = unsafe { CreateCompatibleDC(null_mut()) };
    if dc.is_null() {
        return None;
    }
    let mut bits = null_mut();
    let bmp = unsafe { CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    let mut out = None;
    if !bmp.is_null() {
        let previous = unsafe { SelectObject(dc, bmp) };
        if !previous.is_null() && !bits.is_null() {
            const BYTES: usize = (SIZE * SIZE * 4) as usize;
            let bits = bits.cast::<u8>();
            // SAFETY: the two square 32-bit images are contiguous in this
            // DIB. Read only after GDI has flushed its pending draw calls.
            unsafe {
                bits.write_bytes(0, BYTES);
                bits.add(BYTES).write_bytes(255, BYTES);
                let black = DrawIconEx(dc, 0, 0, icon, SIZE, SIZE, 0, null_mut(), DI_NORMAL);
                let white = DrawIconEx(dc, 0, SIZE, icon, SIZE, SIZE, 0, null_mut(), DI_NORMAL);
                if GdiFlush() != 0 && black != 0 && white != 0 {
                    out = pixels(std::slice::from_raw_parts(bits, BYTES * 2));
                }
                SelectObject(dc, previous);
            }
        }
        unsafe { DeleteObject(bmp) };
    }
    unsafe { DeleteDC(dc) };
    out
}

fn pixels(data: &[u8]) -> Option<image::RgbaImage> {
    let (black, white) = data.split_at(data.len() / 2);
    let mut bgra = black.to_vec();
    let mut visible = false;
    for (p, w) in bgra.chunks_exact_mut(4).zip(white.chunks_exact(4)) {
        let alpha = 255 - w[1].saturating_sub(p[1]);
        p[3] = alpha;
        visible |= alpha != 0;
        // GPUI RenderImage expects straight BGRA, not GDI's premultiplied BGR.
        if (1..255).contains(&alpha) {
            for c in &mut p[..3] {
                *c = ((u16::from(*c) * 255) / u16::from(alpha)).min(255) as u8;
            }
        }
    }
    if !visible {
        return None;
    }
    image::RgbaImage::from_raw(SIZE as u32, SIZE as u32, bgra)
}
