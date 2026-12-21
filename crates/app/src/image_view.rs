//! Giải mã ảnh response thành ảnh egui để hiển thị (task 030).
//!
//! RAM: chỉ giải mã khi tab Body hiện ảnh; giới hạn số điểm ảnh trước khi giải mã; ảnh lớn được thu
//! nhỏ (trung bình khối) để cạnh dài nhất ≤ `MAX_SIDE`, nên texture tối đa 16 MB. Bộ đệm giải mã là
//! tạm thời, bỏ ngay sau khi tạo `ColorImage`.

use std::io::Cursor;

use eframe::egui::{Color32, ColorImage};

/// Số điểm ảnh tối đa chịu giải mã (đủ cho ảnh 4K 3840×2160).
pub const MAX_PIXELS: u64 = 8_388_608;
/// Cạnh dài nhất của texture; ảnh lớn hơn được thu nhỏ theo hệ số nguyên.
pub const MAX_SIDE: u32 = 2048;

/// Ảnh đã giải mã: điểm ảnh để tải lên GPU và kích thước gốc (để hiện cho người dùng).
pub struct Decoded {
    pub image: ColorImage,
    pub width: u32,
    pub height: u32,
}

/// Giải mã PNG/JPEG/GIF (khung đầu)/WebP/BMP. Lỗi trả về câu ngắn.
pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    let reader = || {
        image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| e.to_string())
    };
    let (width, height) = reader()?
        .into_dimensions()
        .map_err(|e| format!("không đọc được ảnh: {e}"))?;
    if width as u64 * height as u64 > MAX_PIXELS {
        return Err(format!(
            "ảnh {width}×{height} quá lớn để hiển thị (tối đa {} MP)",
            MAX_PIXELS / 1_000_000
        ));
    }
    let mut r = reader()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 4 * 2);
    r.limits(limits);
    let rgba = r
        .decode()
        .map_err(|e| format!("không giải mã được ảnh: {e}"))?
        .into_rgba8();
    let image = shrink(rgba.as_raw(), width, height);
    Ok(Decoded {
        image,
        width,
        height,
    })
}

/// Chuyển RGBA thành `ColorImage`, thu nhỏ bằng trung bình khối f×f khi cạnh dài hơn `MAX_SIDE`.
fn shrink(rgba: &[u8], w: u32, h: u32) -> ColorImage {
    let f = w.max(h).div_ceil(MAX_SIDE).max(1) as usize;
    let (w, h) = (w as usize, h as usize);
    let (ow, oh) = (w.div_ceil(f), h.div_ceil(f));
    let mut pixels = Vec::with_capacity(ow * oh);
    for oy in 0..oh {
        for ox in 0..ow {
            let mut sum = [0u32; 4];
            let mut n = 0u32;
            for y in oy * f..((oy + 1) * f).min(h) {
                for x in ox * f..((ox + 1) * f).min(w) {
                    let i = (y * w + x) * 4;
                    for (s, &c) in sum.iter_mut().zip(&rgba[i..i + 4]) {
                        *s += c as u32;
                    }
                    n += 1;
                }
            }
            let [r, g, b, a] = sum.map(|s| (s / n) as u8);
            pixels.push(Color32::from_rgba_unmultiplied(r, g, b, a));
        }
    }
    ColorImage::new([ow, oh], pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ExtendedColorType;
    use image::ImageEncoder;

    #[test]
    fn decodes_png_pixels() {
        let d = decode(&testkit::png_2x1()).unwrap();
        assert_eq!((d.width, d.height), (2, 1));
        assert_eq!(d.image.size, [2, 1]);
        assert_eq!(d.image.pixels[0], Color32::RED);
        assert_eq!(d.image.pixels[1], Color32::BLUE);
    }

    #[test]
    fn decodes_jpeg() {
        let rgb = vec![200u8; 16 * 8 * 3];
        let mut buf = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut buf)
            .write_image(&rgb, 16, 8, ExtendedColorType::Rgb8)
            .unwrap();
        let d = decode(&buf).unwrap();
        assert_eq!(d.image.size, [16, 8]);
        let p = d.image.pixels[0];
        assert!((p.r() as i32 - 200).abs() <= 3 && p.a() == 255, "{p:?}");
    }

    #[test]
    fn large_image_is_shrunk_and_huge_one_refused() {
        let (w, h) = (MAX_SIDE * 2 + 1, 4);
        let rgba = vec![255u8; (w * h * 4) as usize];
        let mut buf = Vec::new();
        image::codecs::png::PngEncoder::new(&mut buf)
            .write_image(&rgba, w, h, ExtendedColorType::Rgba8)
            .unwrap();
        let d = decode(&buf).unwrap();
        assert_eq!(
            (d.width, d.height),
            (w, h),
            "kích thước gốc giữ để hiển thị"
        );
        assert_eq!(d.image.size, [w.div_ceil(3) as usize, 2]);
        assert!(d.image.size[0] as u32 <= MAX_SIDE);
        assert_eq!(d.image.pixels[0], Color32::WHITE);

        // Quá số điểm ảnh: từ chối trước khi giải mã (chỉ đọc phần đầu file).
        // Chỉ có header BMP 5000×5000 24 bit, không có dữ liệu điểm ảnh.
        let mut head = b"BM".to_vec();
        for v in [54u32, 0, 54, 40, 5000, 5000] {
            head.extend_from_slice(&v.to_le_bytes());
        }
        head.extend_from_slice(&1u16.to_le_bytes());
        head.extend_from_slice(&24u16.to_le_bytes());
        head.extend_from_slice(&[0; 24]);
        let e = decode(&head).err().unwrap();
        assert!(e.contains("quá lớn"), "{e}");
    }

    #[test]
    fn decodes_gif_and_webp() {
        let rgba = [255u8, 0, 0, 255, 0, 0, 255, 255];
        let mut gif = Vec::new();
        image::codecs::gif::GifEncoder::new(&mut gif)
            .encode(&rgba, 2, 1, ExtendedColorType::Rgba8)
            .unwrap();
        let mut webp = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut webp)
            .write_image(&rgba, 2, 1, ExtendedColorType::Rgba8)
            .unwrap();
        for (name, bytes) in [("gif", gif), ("webp", webp)] {
            assert!(rest_tool_core::model::has_image_signature(&bytes), "{name}");
            let d = decode(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(d.image.size, [2, 1], "{name}");
            assert_eq!(d.image.pixels[0], Color32::RED, "{name}");
            assert_eq!(d.image.pixels[1], Color32::BLUE, "{name}");
        }
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        assert!(decode(b"not an image").is_err());
        assert!(decode(&[]).is_err());
    }
}
