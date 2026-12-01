//! Cấu hình proxy cho `HttpClient`.
//!
//! - `Off`: không dùng proxy nào, kể cả biến môi trường `HTTP_PROXY`.
//! - `Custom`: mọi request (http và https) đi qua `url`, trừ các host trong `bypass`.
//! - `Auto`: tự phát hiện từ biến môi trường (`HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`,
//!   `NO_PROXY`) và, khi bật feature `system-proxy`, từ cấu hình hệ thống
//!   (Windows: Internet Settings trong registry; macOS: System Configuration).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    Off,
    Custom,
    #[default]
    Auto,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProxySettings {
    pub mode: ProxyMode,
    /// Địa chỉ proxy cho chế độ `Custom`, ví dụ `http://127.0.0.1:8080`
    /// hoặc `http://user:pass@proxy:3128`. Thiếu scheme thì hiểu là `http://`.
    pub url: String,
    /// Danh sách host không đi qua proxy (chế độ `Custom`), cách nhau bởi dấu phẩy,
    /// cú pháp như `NO_PROXY`: `localhost, 127.0.0.1, .noi-bo.vn, 10.0.0.0/8`.
    pub bypass: String,
}

impl ProxySettings {
    pub fn off() -> Self {
        Self {
            mode: ProxyMode::Off,
            ..Default::default()
        }
    }

    pub fn custom(url: impl Into<String>) -> Self {
        Self {
            mode: ProxyMode::Custom,
            url: url.into(),
            bypass: String::new(),
        }
    }

    /// URL proxy đã chuẩn hoá (trim, thêm `http://` khi thiếu scheme).
    pub fn normalized_url(&self) -> String {
        let u = self.url.trim();
        if u.contains("://") {
            u.to_string()
        } else {
            format!("http://{u}")
        }
    }

    /// Kiểm tra cấu hình trước khi lưu. Chỉ chế độ `Custom` cần URL hợp lệ.
    pub fn validate(&self) -> Result<(), String> {
        if self.mode != ProxyMode::Custom {
            return Ok(());
        }
        if self.url.trim().is_empty() {
            return Err("Chưa nhập địa chỉ proxy".into());
        }
        let url = self.normalized_url();
        let scheme = url.split("://").next().unwrap_or_default();
        // SOCKS cần bật thêm feature/crate của reqwest: chưa hỗ trợ, báo ngay thay vì lỗi lúc gửi.
        if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
            return Err(format!(
                "Chưa hỗ trợ proxy \"{scheme}\", hãy dùng http:// hoặc https://"
            ));
        }
        reqwest::Proxy::all(&url).map_err(|e| format!("Địa chỉ proxy không hợp lệ: {e}"))?;
        Ok(())
    }
}
