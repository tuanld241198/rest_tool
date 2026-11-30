//! Font: font mặc định của egui thiếu chữ tiếng Việt có dấu (khối Latin Extended Additional,
//! ví dụ "ệ", "ớ", "Ạ"). Thay vì nhúng thêm font vào binary, app đọc một font có sẵn của hệ
//! điều hành lúc khởi động và đặt làm font chính; font mặc định của egui vẫn là font dự phòng.

use std::path::PathBuf;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

/// Chuỗi dùng để kiểm tra font có đủ chữ tiếng Việt không.
#[cfg(test)]
pub const VIETNAMESE_SAMPLE: &str =
    "ăâđêôơư ẠẢẤẦẨẪẬẮẰẲẴẶ ếềểễệ ớờởỡợ ứừửữự ỳỵỷỹ Đổi tên Thư mục mới";

/// Các font hệ thống theo thứ tự ưu tiên (nhỏ trước).
pub fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if cfg!(windows) {
        let dir = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join("Fonts");
        for name in ["verdana.ttf", "segoeui.ttf", "tahoma.ttf", "arial.ttf"] {
            out.push(dir.join(name));
        }
    } else if cfg!(target_os = "macos") {
        for p in [
            "/System/Library/Fonts/Supplemental/Verdana.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/Library/Fonts/Arial.ttf",
        ] {
            out.push(PathBuf::from(p));
        }
    } else {
        for p in [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        ] {
            out.push(PathBuf::from(p));
        }
    }
    out
}

/// Định nghĩa font dùng `bytes` làm font chính cho chữ thường và dự phòng cho chữ monospace.
pub fn definitions_with(bytes: Vec<u8>) -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    defs.font_data
        .insert("system".into(), FontData::from_owned(bytes).into());
    if let Some(list) = defs.families.get_mut(&FontFamily::Proportional) {
        list.insert(0, "system".into());
    }
    if let Some(list) = defs.families.get_mut(&FontFamily::Monospace) {
        // Sau Hack để code vẫn là font đơn cách, chữ có dấu thì lấy từ font hệ thống.
        list.insert(1, "system".into());
    }
    defs
}

/// Nạp font hệ thống đầu tiên đọc được. Trả về đường dẫn font đã dùng.
pub fn install(ctx: &egui::Context) -> Option<PathBuf> {
    for path in candidates() {
        if let Ok(bytes) = std::fs::read(&path) {
            ctx.set_fonts(definitions_with(bytes));
            return Some(path);
        }
    }
    None
}
