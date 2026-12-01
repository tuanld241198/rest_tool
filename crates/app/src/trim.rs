//! Trả RAM vật lý cho hệ điều hành khi không cần.
//!
//! Đo trên Windows (driver OpenGL AMD): một cửa sổ eframe/glow rỗng đã giữ ~98 MB working set,
//! gần hết là bộ nhớ driver chỉ dùng lúc khởi tạo context. Sau `EmptyWorkingSet` app chỉ còn
//! ~6 MB lúc rảnh và ~30 MB khi đang dùng, vì những trang đó không bị chạm lại.
//! Private bytes (commit) không đổi: trang bị đẩy ra danh sách standby/pagefile, cần thì nạp lại.
//!
//! Khi nào trim:
//! - Một lần, [`STARTUP_DELAY`] sau khi mở app (driver đã khởi tạo xong).
//! - Mỗi lần cửa sổ chuyển từ đang dùng sang nền (mất focus hoặc thu nhỏ).

use std::time::{Duration, Instant};

/// Chờ bao lâu sau khi mở app thì trim lần đầu.
pub const STARTUP_DELAY: Duration = Duration::from_secs(1);

/// Quyết định lúc nào trim. Tách khỏi lời gọi hệ điều hành để test được.
pub struct Trimmer {
    start: Instant,
    startup_done: bool,
    background: bool,
}

impl Trimmer {
    pub fn new(start: Instant) -> Self {
        Self {
            start,
            startup_done: false,
            background: false,
        }
    }

    /// Gọi mỗi frame. `focused`/`minimized` lấy từ thông tin viewport (None = chưa biết).
    /// Trả về `(có nên trim bây giờ, còn bao lâu nữa cần frame kế tiếp để trim lần đầu)`.
    pub fn poll(
        &mut self,
        now: Instant,
        focused: Option<bool>,
        minimized: Option<bool>,
    ) -> (bool, Option<Duration>) {
        let mut trim = false;
        let mut wake = None;
        if !self.startup_done {
            let elapsed = now.saturating_duration_since(self.start);
            if elapsed >= STARTUP_DELAY {
                self.startup_done = true;
                trim = true;
            } else {
                wake = Some(STARTUP_DELAY - elapsed);
            }
        }
        let background = focused == Some(false) || minimized == Some(true);
        if background && !self.background {
            trim = true;
        }
        self.background = background;
        (trim, wake)
    }
}

/// Đẩy working set của tiến trình ra khỏi RAM vật lý. Trả về `true` nếu hệ điều hành nhận.
#[cfg(windows)]
pub fn trim_working_set() -> bool {
    use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: GetCurrentProcess trả về pseudo-handle luôn hợp lệ, không cần đóng.
    unsafe { K32EmptyWorkingSet(GetCurrentProcess()) != 0 }
}

/// Hệ điều hành khác: chưa làm (không có API tương đương đơn giản).
#[cfg(not(windows))]
pub fn trim_working_set() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_once_after_startup_delay() {
        let t0 = Instant::now();
        let mut t = Trimmer::new(t0);
        let (trim, wake) = t.poll(t0, Some(true), Some(false));
        assert!(!trim);
        assert_eq!(wake, Some(STARTUP_DELAY));
        let (trim, wake) = t.poll(t0 + STARTUP_DELAY, Some(true), Some(false));
        assert!(trim);
        assert_eq!(wake, None);
        let (trim, _) = t.poll(t0 + STARTUP_DELAY * 3, Some(true), Some(false));
        assert!(!trim, "chỉ trim khởi động một lần");
    }

    #[test]
    fn trims_on_each_switch_to_background() {
        let t0 = Instant::now();
        let mut t = Trimmer::new(t0);
        let later = t0 + STARTUP_DELAY * 2;
        t.poll(later, Some(true), Some(false)); // trim khởi động
        assert!(t.poll(later, Some(false), Some(false)).0, "mất focus");
        assert!(
            !t.poll(later, Some(false), Some(false)).0,
            "vẫn ở nền: không trim lại"
        );
        assert!(!t.poll(later, Some(true), Some(false)).0, "quay lại dùng");
        assert!(t.poll(later, Some(true), Some(true)).0, "thu nhỏ");
    }

    #[test]
    fn unknown_focus_is_not_background() {
        let t0 = Instant::now();
        let mut t = Trimmer::new(t0);
        let later = t0 + STARTUP_DELAY * 2;
        t.poll(later, None, None);
        assert!(!t.poll(later, None, None).0);
    }

    #[cfg(windows)]
    #[test]
    fn trim_working_set_succeeds_on_windows() {
        assert!(trim_working_set());
    }
}
