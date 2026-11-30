//! Nơi lưu cấu hình nhỏ của app: thư mục cấu hình và collection mở gần nhất.

use std::fs;
use std::path::PathBuf;

pub fn config_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("rest-tool"))
}

fn last_file() -> Option<PathBuf> {
    config_dir().map(|d| d.join("last_collection.txt"))
}

/// Collection mở gần nhất, nếu không có thì `<thư mục cấu hình>/collection.json`.
pub fn default_collection_path() -> PathBuf {
    if let Some(saved) = last_file()
        .and_then(|f| fs::read_to_string(f).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        return PathBuf::from(saved);
    }
    config_dir()
        .map(|d| d.join("collection.json"))
        .unwrap_or_else(|| PathBuf::from("collection.json"))
}

/// Chế độ tối đã lưu (mặc định: sáng).
pub fn load_dark_mode() -> bool {
    config_dir()
        .and_then(|d| fs::read_to_string(d.join("theme.txt")).ok())
        .is_some_and(|s| s.trim() == "dark")
}

pub fn save_dark_mode(dark: bool) {
    if let Some(dir) = config_dir() {
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join("theme.txt"), if dark { "dark" } else { "light" });
    }
}

/// Ghi nhớ collection đang mở cho lần chạy sau. Lỗi ghi thì bỏ qua (không quan trọng).
pub fn remember(path: &std::path::Path) {
    if let (Some(dir), Some(file)) = (config_dir(), last_file()) {
        let _ = fs::create_dir_all(dir);
        let _ = fs::write(file, path.to_string_lossy().as_bytes());
    }
}
