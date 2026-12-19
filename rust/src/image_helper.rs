//! Image loading, caching, thumbnailing, and metadata extraction.

use crate::database::{get_media_dir, ImageMeta};
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, RgbaImage};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Cursor;
use std::path::Path;

pub const SUPPORTED_IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "bmp", "gif", "webp", "tiff", "tif", "ico", "jfif",
];

pub fn is_image_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| SUPPORTED_IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn format_file_size(size_bytes: u64) -> String {
    if size_bytes < 1024 {
        format!("{size_bytes} B")
    } else if size_bytes < 1024 * 1024 {
        format!("{:.1} KB", size_bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", size_bytes as f64 / (1024.0 * 1024.0))
    }
}

pub fn encode_png(img: &DynamicImage) -> Option<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png).ok()?;
    Some(buf.into_inner())
}

pub fn hash_bytes_short(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(16);
    for b in &digest[..8] {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

pub fn save_rgba_image(rgba: RgbaImage, source_path: Option<&Path>) -> Option<ImageMeta> {
    let w = rgba.width();
    let h = rgba.height();
    if w == 0 || h == 0 {
        return None;
    }
    let dyn_img = DynamicImage::ImageRgba8(rgba);
    save_dynamic_image(&dyn_img, source_path)
}

pub fn save_dynamic_image(img: &DynamicImage, source_path: Option<&Path>) -> Option<ImageMeta> {
    let w = img.width();
    let h = img.height();
    if w == 0 || h == 0 {
        return None;
    }

    let media_dir = get_media_dir();
    let _ = fs::create_dir_all(&media_dir);

    let png_bytes = encode_png(img)?;
    let img_hash = hash_bytes_short(&png_bytes);
    let image_path = media_dir.join(format!("{img_hash}.png"));
    let thumb_path = media_dir.join(format!("{img_hash}_thumb.png"));

    if !image_path.is_file() {
        fs::write(&image_path, &png_bytes).ok()?;
    }

    let final_thumb_path = if !thumb_path.is_file() {
        let thumb = img.resize(260, 130, FilterType::Lanczos3);
        if thumb.save_with_format(&thumb_path, ImageFormat::Png).is_ok() {
            thumb_path
        } else {
            image_path.clone()
        }
    } else {
        thumb_path
    };

    let fmt = source_path
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_uppercase())
        .unwrap_or_else(|| "PNG".to_string());

    let size_bytes = source_path
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .unwrap_or(png_bytes.len() as u64);

    Some(ImageMeta {
        hash: img_hash,
        image_path: image_path.to_string_lossy().into_owned(),
        thumb_path: final_thumb_path.to_string_lossy().into_owned(),
        width: w,
        height: h,
        size_bytes,
        format: fmt,
        source_path: source_path
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
    })
}

pub fn save_image_from_file(path: &Path) -> Option<ImageMeta> {
    if !is_image_file(path) {
        return None;
    }
    let img = image::open(path).ok()?;
    save_dynamic_image(&img, Some(path))
}

/// Convert a `DynamicImage` to an `egui::ColorImage`.
pub fn dynamic_to_color_image(img: &DynamicImage) -> egui::ColorImage {
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
}
