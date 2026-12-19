//! Native Win32 clipboard reader, writer (text + CF_DIB + PNG + CF_HDROP),
//! and low-overhead sequence-number monitor thread.

use crate::database::{Database, ImageMeta};
use crate::image_helper::{encode_png, is_image_file, save_image_from_file, save_rgba_image};
use crate::paste_helper::PasteHelper;
use crate::state::{emit, AppEvent};
use crate::totp;
use crossbeam_channel::Sender;
use image::{DynamicImage, RgbaImage};
use std::path::Path;
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Graphics::Gdi::{
    BITMAPINFOHEADER, BI_RGB,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::UI::Shell::{DragQueryFileW, HDROP};

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn png_clipboard_format() -> u32 {
    let name = to_wide_null("PNG");
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

fn open_clipboard_retry() -> bool {
    for _ in 0..8 {
        if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
            return true;
        }
        thread::sleep(Duration::from_millis(12));
    }
    false
}

/// Write UTF-16 text to the Windows clipboard.
pub fn set_clipboard_text(text: &str, paste_helper: &PasteHelper) -> bool {
    paste_helper.record_internal_text(text);
    if !open_clipboard_retry() {
        return false;
    }
    unsafe {
        EmptyClipboard();
        let wide = to_wide_null(text);
        let byte_len = wide.len() * std::mem::size_of::<u16>();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if hmem.is_null() {
            CloseClipboard();
            return false;
        }
        let dst = GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            CloseClipboard();
            return false;
        }
        ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        GlobalUnlock(hmem);
        SetClipboardData(CF_UNICODETEXT, hmem);
        CloseClipboard();
    }
    true
}

/// Write a `DynamicImage` (both `CF_DIB` and raw `"PNG"`) to the Windows clipboard.
pub fn set_clipboard_image(
    img: &DynamicImage,
    image_hash: Option<&str>,
    image_path: Option<&str>,
    paste_helper: &PasteHelper,
) -> bool {
    paste_helper.record_internal_image(image_hash, image_path);

    let rgba = img.to_rgba8();
    let w = rgba.width();
    let h = rgba.height();
    if w == 0 || h == 0 {
        return false;
    }

    // Build bottom-up 32-bit BGRA CF_DIB payload
    let row_bytes = (w as usize) * 4;
    let pixel_bytes = row_bytes * (h as usize);
    let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let mut dib = Vec::with_capacity(header_size + pixel_bytes);

    let bmi = BITMAPINFOHEADER {
        biSize: header_size as u32,
        biWidth: w as i32,
        biHeight: h as i32, // positive = bottom-up
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: pixel_bytes as u32,
        biXPelsPerMeter: 3780,
        biYPelsPerMeter: 3780,
        biClrUsed: 0,
        biClrImportant: 0,
    };
    let bmi_bytes = unsafe {
        std::slice::from_raw_parts(&bmi as *const _ as *const u8, header_size)
    };
    dib.extend_from_slice(bmi_bytes);

    for y in (0..h).rev() {
        for x in 0..w {
            let p = rgba.get_pixel(x, y);
            dib.push(p[2]); // B
            dib.push(p[1]); // G
            dib.push(p[0]); // R
            dib.push(p[3]); // A
        }
    }

    let png_bytes = if let Some(p) = image_path {
        if p.to_ascii_lowercase().ends_with(".png") {
            std::fs::read(p).ok().or_else(|| encode_png(img))
        } else {
            encode_png(img)
        }
    } else {
        encode_png(img)
    };

    if !open_clipboard_retry() {
        return false;
    }

    unsafe {
        EmptyClipboard();
        // 1. CF_DIB
        if let Some(hmem) = alloc_global_copy(&dib) {
            SetClipboardData(CF_DIB, hmem);
        }
        // 2. PNG custom format for Discord / browsers / Slack / WhatsApp
        if let Some(ref png) = png_bytes {
            let fmt = png_clipboard_format();
            if fmt != 0 {
                if let Some(hmem) = alloc_global_copy(png) {
                    SetClipboardData(fmt, hmem);
                }
            }
        }
        CloseClipboard();
    }
    true
}

pub fn copy_history_image(meta: &ImageMeta, paste_helper: &PasteHelper) -> bool {
    let candidates = [meta.image_path.as_str(), meta.source_path.as_str()];
    for path in candidates {
        if !path.is_empty() && Path::new(path).is_file() {
            if let Ok(img) = image::open(path) {
                return set_clipboard_image(&img, Some(&meta.hash), Some(path), paste_helper);
            }
        }
    }
    false
}

unsafe fn alloc_global_copy(bytes: &[u8]) -> Option<*mut core::ffi::c_void> {
    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
    if hmem.is_null() {
        return None;
    }
    let dst = GlobalLock(hmem) as *mut u8;
    if dst.is_null() {
        return None;
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
    GlobalUnlock(hmem);
    Some(hmem)
}

fn read_clipboard_text() -> Option<String> {
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT);
        if h.is_null() {
            return None;
        }
        let ptr = GlobalLock(h) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        let s = String::from_utf16_lossy(slice);
        GlobalUnlock(h);
        Some(s)
    }
}

fn read_clipboard_files() -> Vec<String> {
    let mut files = Vec::new();
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP) == 0 {
            return files;
        }
        let h = GetClipboardData(CF_HDROP) as HDROP;
        if h.is_null() {
            return files;
        }
        let count = DragQueryFileW(h, u32::MAX, ptr::null_mut(), 0);
        for i in 0..count {
            let len = DragQueryFileW(h, i, ptr::null_mut(), 0);
            if len > 0 {
                let mut buf = vec![0u16; (len + 1) as usize];
                DragQueryFileW(h, i, buf.as_mut_ptr(), len + 1);
                if let Some(end) = buf.iter().position(|&c| c == 0) {
                    buf.truncate(end);
                }
                files.push(String::from_utf16_lossy(&buf));
            }
        }
    }
    files
}

fn read_clipboard_image() -> Option<RgbaImage> {
    unsafe {
        // Prefer PNG format if available for lossless alpha
        let png_fmt = png_clipboard_format();
        if png_fmt != 0 && IsClipboardFormatAvailable(png_fmt) != 0 {
            let h = GetClipboardData(png_fmt);
            if !h.is_null() {
                let size = GlobalSize(h);
                let ptr = GlobalLock(h) as *const u8;
                if !ptr.is_null() && size > 0 {
                    let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
                    GlobalUnlock(h);
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        return Some(img.to_rgba8());
                    }
                }
            }
        }

        // Fallback to CF_DIB
        if IsClipboardFormatAvailable(CF_DIB) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_DIB);
        if h.is_null() {
            return None;
        }
        let size = GlobalSize(h);
        if size < std::mem::size_of::<BITMAPINFOHEADER>() {
            return None;
        }
        let ptr = GlobalLock(h) as *const u8;
        if ptr.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(ptr, size);
        let img = decode_dib_to_rgba(bytes);
        GlobalUnlock(h);
        img
    }
}

fn decode_dib_to_rgba(bytes: &[u8]) -> Option<RgbaImage> {
    let hdr_size = std::mem::size_of::<BITMAPINFOHEADER>();
    if bytes.len() < hdr_size {
        return None;
    }
    let bmi = unsafe { ptr::read_unaligned(bytes.as_ptr() as *const BITMAPINFOHEADER) };
    let w = bmi.biWidth.unsigned_abs();
    let h = bmi.biHeight.unsigned_abs();
    let top_down = bmi.biHeight < 0;
    let bpp = bmi.biBitCount;
    if w == 0 || h == 0 || (bpp != 24 && bpp != 32) {
        return None;
    }

    let offset = bmi.biSize as usize + (bmi.biClrUsed as usize) * 4;
    if bytes.len() <= offset {
        return None;
    }
    let pixels = &bytes[offset..];
    let stride = if bpp == 32 {
        (w as usize) * 4
    } else {
        ((w as usize) * 3 + 3) & !3
    };

    if pixels.len() < stride * (h as usize) {
        return None;
    }

    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        let src_y = if top_down { y } else { h - 1 - y };
        let row = &pixels[(src_y as usize) * stride..];
        for x in 0..w {
            if bpp == 32 {
                let i = (x as usize) * 4;
                let a = if row[i + 3] == 0 { 255 } else { row[i + 3] };
                out.put_pixel(x, y, image::Rgba([row[i + 2], row[i + 1], row[i], a]));
            } else {
                let i = (x as usize) * 3;
                out.put_pixel(x, y, image::Rgba([row[i + 2], row[i + 1], row[i], 255]));
            }
        }
    }
    Some(out)
}

/// Start background thread watching `GetClipboardSequenceNumber()` (near-zero CPU).
pub fn start_clipboard_monitor(
    db: Database,
    paste_helper: PasteHelper,
    tx: Sender<AppEvent>,
) {
    thread::spawn(move || {
        let mut last_seq = unsafe { GetClipboardSequenceNumber() };
        let mut last_text = String::new();
        let mut last_text_time = Instant::now() - Duration::from_secs(10);
        let mut last_img_hash = String::new();
        let mut last_img_time = Instant::now() - Duration::from_secs(10);
        let mut last_img_path = String::new();

        loop {
            thread::sleep(Duration::from_millis(90));
            let seq = unsafe { GetClipboardSequenceNumber() };
            if seq == last_seq {
                continue;
            }
            last_seq = seq;

            let recent_internal = paste_helper.is_recent_internal_paste(Duration::from_secs(1));
            if !open_clipboard_retry() {
                continue;
            }

            let files = read_clipboard_files();
            let image_opt = if files.is_empty() {
                read_clipboard_image()
            } else {
                None
            };
            let text_opt = if files.is_empty() && image_opt.is_none() {
                read_clipboard_text()
            } else {
                None
            };
            unsafe {
                CloseClipboard();
            }

            // 1. Image files from Explorer
            if let Some(img_file) = files.into_iter().find(|f| is_image_file(Path::new(f))) {
                if recent_internal
                    && paste_helper.last_copied_image_path().as_deref() == Some(img_file.as_str())
                {
                    continue;
                }
                if img_file == last_img_path && last_img_time.elapsed() < Duration::from_millis(400)
                {
                    continue;
                }
                last_img_path = img_file.clone();
                last_img_time = Instant::now();
                if let Some(meta) = save_image_from_file(Path::new(&img_file)) {
                    last_img_hash = meta.hash.clone();
                    db.add_image_item(&meta);
                    emit(&tx, AppEvent::ClipboardUpdated);
                }
                continue;
            }

            // 2. Direct clipboard image
            if let Some(rgba) = image_opt {
                if let Some(meta) = save_rgba_image(rgba, None) {
                    if recent_internal
                        && paste_helper.last_copied_image_hash().as_deref()
                            == Some(meta.hash.as_str())
                    {
                        continue;
                    }
                    if meta.hash == last_img_hash
                        && last_img_time.elapsed() < Duration::from_millis(400)
                    {
                        continue;
                    }
                    last_img_hash = meta.hash.clone();
                    last_img_time = Instant::now();
                    db.add_image_item(&meta);
                    emit(&tx, AppEvent::ClipboardUpdated);
                }
                continue;
            }

            // 3. Text
            if let Some(text) = text_opt {
                if text.trim().is_empty() {
                    continue;
                }
                if recent_internal
                    && paste_helper.last_copied_text().as_deref() == Some(text.as_str())
                {
                    continue;
                }
                if text == last_text && last_text_time.elapsed() < Duration::from_millis(400) {
                    continue;
                }
                last_text = text.clone();
                last_text_time = Instant::now();
                db.add_clipboard_item(&text);

                if let Some(detected) = totp::detect_totp_key(&text) {
                    db.set_active_totp(&detected.secret, &detected.issuer, &detected.account_name);
                    if let Ok(code) =
                        totp::generate_code(&detected.secret, detected.digits, detected.period)
                    {
                        emit(
                            &tx,
                            AppEvent::Toast(format!(
                                "2FA Key Auto-Detected! Code: {} ({}s)",
                                code.formatted_code, code.time_remaining
                            )),
                        );
                    }
                }
                emit(&tx, AppEvent::ClipboardUpdated);
            }
        }
    });
}
