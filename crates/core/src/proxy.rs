//! Cấu hình proxy cho `HttpClient`.
//!
//! - `Off`: không dùng proxy nào, kể cả biến môi trường `HTTP_PROXY`.
//! - `Custom`: request đi qua `url`.
//! - `Auto`: proxy tự phát hiện từ biến môi trường (`HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`,
//!   `NO_PROXY`) và, khi bật feature `system-proxy`, từ cấu hình hệ thống
//!   (Windows: Internet Settings trong registry; macOS: System Configuration).
//!
//! Ở `Custom` và `Auto`, mỗi request tự quyết theo host ([`ProxySettings::goes_direct`]):
//! host nội bộ (khi bật `direct_internal`) hoặc khớp `bypass` thì đi thẳng, còn lại qua proxy.
//! Không thử lại theo đường kia khi lỗi (người dùng chốt 2026-12-15).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    Off,
    Custom,
    #[default]
    Auto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProxySettings {
    pub mode: ProxyMode,
    /// Địa chỉ proxy cho chế độ `Custom`, ví dụ `http://127.0.0.1:8080`
    /// hoặc `http://user:pass@proxy:3128`. Thiếu scheme thì hiểu là `http://`.
    pub url: String,
    /// Danh sách host không đi qua proxy (`Custom` và `Auto`), cách nhau bởi `,` `;` hoặc khoảng
    /// trắng: `localhost, 127.0.0.1, .noi-bo.vn, *.corp.vn, 10.0.0.0/8, <local>`.
    pub bypass: String,
    /// Tự đi thẳng tới host nội bộ (localhost, IP private/link-local, tên không có dấu chấm).
    pub direct_internal: bool,
}

impl Default for ProxySettings {
    fn default() -> Self {
        Self {
            mode: ProxyMode::default(),
            url: String::new(),
            bypass: String::new(),
            direct_internal: true,
        }
    }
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
            ..Default::default()
        }
    }

    /// Request tới `host` có đi thẳng (không qua proxy) không. Hàm thuần, không xét `mode`.
    pub fn goes_direct(&self, host: &str) -> bool {
        let host = clean_host(host);
        (self.direct_internal && is_internal_host(&host)) || bypass_matches(&host, &self.bypass)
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

/// Bỏ `[]` của IPv6, dấu chấm cuối tên miền, khoảng trắng; chữ thường.
fn clean_host(host: &str) -> String {
    let h = host.trim();
    let h = h
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .unwrap_or(h);
    h.trim_end_matches('.').to_ascii_lowercase()
}

/// IPv4-mapped IPv6 (`::ffff:a.b.c.d`) quy về IPv4 để so cùng quy tắc.
fn canonical_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    }
}

fn is_internal_ip(ip: IpAddr) -> bool {
    match canonical_ip(ip) {
        IpAddr::V4(v4) => {
            v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_unspecified()
        }
        IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || first & 0xfe00 == 0xfc00 // fc00::/7 (unique local)
                || first & 0xffc0 == 0xfe80 // fe80::/10 (link-local)
        }
    }
}

/// Host nội bộ: `localhost`, `*.localhost`, loopback, IP private/link-local/ULA, tên không có dấu
/// chấm (máy trong mạng nội bộ, ví dụ `http://jenkins/`).
pub fn is_internal_host(host: &str) -> bool {
    let h = clean_host(host);
    if let Ok(ip) = h.parse::<IpAddr>() {
        return is_internal_ip(ip);
    }
    h == "localhost" || h.ends_with(".localhost") || !h.contains('.')
}

/// `host` có khớp một mục trong danh sách bypass không (không phân biệt hoa thường).
pub fn bypass_matches(host: &str, list: &str) -> bool {
    let host = clean_host(host);
    let ip = host.parse::<IpAddr>().ok().map(canonical_ip);
    list.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|e| !e.is_empty())
        .any(|entry| entry_matches(&host, ip, &entry.to_ascii_lowercase()))
}

fn entry_matches(host: &str, ip: Option<IpAddr>, entry: &str) -> bool {
    if entry == "*" {
        return true;
    }
    if entry == "<local>" {
        return ip.is_none() && !host.contains('.');
    }
    if let Some((net, bits)) = entry.split_once('/') {
        return ip.is_some_and(|ip| in_cidr(ip, net, bits));
    }
    let entry = strip_port(entry);
    if let Ok(e) = clean_host(entry).parse::<IpAddr>() {
        return ip == Some(canonical_ip(e));
    }
    let entry = entry.trim_end_matches('.');
    if let Some(domain) = entry.strip_prefix("*.").or_else(|| entry.strip_prefix('.')) {
        return is_domain_or_sub(host, domain);
    }
    if entry.contains('*') {
        return glob(entry.as_bytes(), host.as_bytes());
    }
    is_domain_or_sub(host, entry)
}

/// `host:port` → `host`. IPv6 trần (nhiều dấu `:`) giữ nguyên; `[::1]:80` → `[::1]`.
fn strip_port(entry: &str) -> &str {
    if entry.starts_with('[')
        && let Some(end) = entry.find(']')
    {
        return &entry[..=end];
    }
    match entry.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') && p.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => entry,
    }
}

fn is_domain_or_sub(host: &str, domain: &str) -> bool {
    !domain.is_empty()
        && (host == domain
            || host
                .strip_suffix(domain)
                .is_some_and(|rest| rest.ends_with('.')))
}

fn in_cidr(ip: IpAddr, net: &str, bits: &str) -> bool {
    let Ok(bits) = bits.trim().parse::<u32>() else {
        return false;
    };
    let Ok(net) = clean_host(net).parse::<IpAddr>() else {
        return false;
    };
    let prefix_eq = |a: u128, b: u128, width: u32| {
        bits <= width && (bits == 0 || (a >> (width - bits)) == (b >> (width - bits)))
    };
    match (ip, canonical_ip(net)) {
        (IpAddr::V4(a), IpAddr::V4(n)) => prefix_eq(v4(a), v4(n), 32),
        (IpAddr::V6(a), IpAddr::V6(n)) => prefix_eq(u128::from(a), v6(n), 128),
        _ => false,
    }
}

fn v4(a: Ipv4Addr) -> u128 {
    u128::from(u32::from(a))
}

fn v6(a: Ipv6Addr) -> u128 {
    u128::from(a)
}

/// So khớp mẫu chỉ có ký tự đại diện `*` (khớp chuỗi bất kỳ, kể cả rỗng).
fn glob(pat: &[u8], s: &[u8]) -> bool {
    let (mut p, mut i) = (0, 0);
    let mut back: Option<(usize, usize)> = None;
    while i < s.len() {
        if p < pat.len() && pat[p] == b'*' {
            back = Some((p, i));
            p += 1;
        } else if p < pat.len() && pat[p] == s[i] {
            p += 1;
            i += 1;
        } else if let Some((bp, bi)) = back {
            p = bp + 1;
            i = bi + 1;
            back = Some((bp, bi + 1));
        } else {
            return false;
        }
    }
    pat[p..].iter().all(|&c| c == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_hosts() {
        for h in [
            "localhost",
            "LOCALHOST.",
            "api.localhost",
            "127.0.0.1",
            "127.8.9.10",
            "::1",
            "[::1]",
            "0.0.0.0",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.10",
            "169.254.1.1",
            "fd12:3456::1",
            "fe80::1",
            "::ffff:192.168.1.1",
            "jenkins",
            "intranet",
        ] {
            assert!(is_internal_host(h), "{h} phải là nội bộ");
        }
        for h in [
            "example.com",
            "api.github.com",
            "8.8.8.8",
            "172.32.0.1",
            "172.15.255.255",
            "11.0.0.1",
            "2001:4860::8888",
            "::ffff:8.8.8.8",
            "localhost.example.com",
        ] {
            assert!(!is_internal_host(h), "{h} không phải nội bộ");
        }
    }

    #[test]
    fn bypass_list_syntax() {
        let list = "*.corp.vn; .noi-bo.vn, example.org  10.0.0.0/8,fd00::/8 203.0.113.7 \
                    192.168.* svc:8080 [2001:db8::1]:443";
        for h in [
            "a.corp.vn",
            "x.y.corp.vn",
            "corp.vn",
            "noi-bo.vn",
            "a.noi-bo.vn",
            "example.org",
            "WWW.Example.ORG",
            "10.200.0.1",
            "fd00::5",
            "203.0.113.7",
            "::ffff:203.0.113.7",
            "192.168.5.5",
            "svc",
            "2001:db8::1",
        ] {
            assert!(bypass_matches(h, list), "{h} phải khớp");
        }
        for h in [
            "corp.vn.evil.com",
            "xcorp.vn",
            "badexample.org",
            "11.0.0.1",
            "fe00::5",
            "203.0.113.8",
            "192.169.0.1",
            "api.github.com",
        ] {
            assert!(!bypass_matches(h, list), "{h} không được khớp");
        }
        assert!(bypass_matches("anything.com", "*"));
        assert!(bypass_matches("jenkins", "<local>"));
        assert!(!bypass_matches("a.b", "<local>"));
        assert!(!bypass_matches("10.0.0.1", "<local>"));
        assert!(!bypass_matches("a.com", ""));
        assert!(!bypass_matches(
            "10.0.0.1",
            "10.0.0.0/abc, 10.0.0.0/40, ./8"
        ));
        assert!(bypass_matches("1.2.3.4", "0.0.0.0/0"));
    }

    #[test]
    fn direct_internal_flag_and_default() {
        let mut s = ProxySettings::custom("http://proxy:3128");
        assert!(s.direct_internal, "mặc định bật");
        assert!(s.goes_direct("127.0.0.1"));
        assert!(s.goes_direct("[::1]"));
        assert!(!s.goes_direct("api.example.com"));
        s.direct_internal = false;
        assert!(!s.goes_direct("127.0.0.1"));
        s.bypass = "127.0.0.1, *.example.com".into();
        assert!(s.goes_direct("127.0.0.1"));
        assert!(s.goes_direct("api.example.com"));
        assert!(!s.goes_direct("localhost"));
        // File cài đặt cũ (không có trường) vẫn bật.
        let old: ProxySettings = serde_json::from_str(r#"{"mode":"custom","url":"p:1"}"#).unwrap();
        assert!(old.direct_internal);
    }

    #[test]
    fn glob_matches_star_only() {
        assert!(glob(b"a*c", b"abbbc"));
        assert!(glob(b"*", b""));
        assert!(glob(b"a*b*c", b"axxbyyc"));
        assert!(!glob(b"a*c", b"abd"));
        assert!(!glob(b"abc", b"ab"));
    }
}
