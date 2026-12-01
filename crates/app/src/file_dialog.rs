//! Hộp thoại chọn file của hệ điều hành, không thêm thư viện GUI nặng.
//!
//! - Windows: `GetOpenFileNameW` (comdlg32) qua `windows-sys`, đã có sẵn trong cây phụ thuộc.
//! - Linux: chạy `zenity` hoặc `kdialog` nếu máy có.
//! - macOS: `osascript` (choose file).
//!
//! Hộp thoại chạy trên một luồng riêng để vòng lặp giao diện egui không bị chặn; kết quả trả về
//! qua channel và `wake` được gọi để vẽ lại.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// Mọi file (phần file của multipart).
    Any,
    /// File collection `.json`.
    Json,
}

/// Mở hộp thoại chọn file. `None` trong kết quả = người dùng huỷ hoặc không mở được hộp thoại.
pub fn pick_file(filter: Filter, wake: impl Fn() + Send + 'static) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    let spawned = std::thread::Builder::new()
        .name("file-dialog".into())
        .spawn(move || {
            let _ = tx.send(imp::open(filter));
            wake();
        });
    if spawned.is_err() {
        // Không tạo được luồng: receiver sẽ báo đã ngắt, coi như huỷ.
    }
    rx
}

/// Hộp thoại chọn file có dùng được trên máy này không.
pub fn available() -> bool {
    imp::available()
}

#[cfg(windows)]
mod imp {
    use std::path::PathBuf;

    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
        OPENFILENAMEW,
    };

    use super::Filter;

    pub fn available() -> bool {
        true
    }

    pub fn open(filter: Filter) -> Option<PathBuf> {
        // Bộ lọc: các cặp "nhãn\0mẫu\0", kết thúc bằng thêm một \0.
        let filter: Vec<u16> = match filter {
            Filter::Any => "Tất cả file (*.*)\0*.*\0\0",
            Filter::Json => "Collection JSON (*.json)\0*.json\0Tất cả file (*.*)\0*.*\0\0",
        }
        .encode_utf16()
        .collect();
        let title: Vec<u16> = "Chọn file\0".encode_utf16().collect();
        // Đủ cho đường dẫn dài của Windows (\\?\...).
        let mut buf = vec![0u16; 32 * 1024];

        // SAFETY: OPENFILENAMEW là struct C thuần, toàn số và con trỏ: giá trị 0 hợp lệ.
        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        // NOCHANGEDIR: không đổi thư mục làm việc của app.
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        // SAFETY: mọi con trỏ trong `ofn` trỏ tới bộ nhớ sống đến hết lời gọi; nMaxFile đúng kích thước buf.
        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        if ok == 0 {
            return None; // Huỷ, hoặc lỗi.
        }
        let len = buf.iter().position(|&c| c == 0)?;
        (len > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::path::PathBuf;
    use std::process::Command;

    use super::Filter;

    fn which(cmd: &str) -> bool {
        std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
            .unwrap_or(false)
    }

    pub fn available() -> bool {
        which("zenity") || which("kdialog")
    }

    pub fn open(filter: Filter) -> Option<PathBuf> {
        let out = if which("zenity") {
            let mut c = Command::new("zenity");
            c.args(["--file-selection", "--title=Chọn file"]);
            if filter == Filter::Json {
                c.arg("--file-filter=*.json");
            }
            c.output().ok()?
        } else if which("kdialog") {
            let pattern = if filter == Filter::Json {
                "*.json"
            } else {
                "*"
            };
            Command::new("kdialog")
                .args(["--getopenfilename", ".", pattern])
                .output()
                .ok()?
        } else {
            return None;
        };
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then(|| PathBuf::from(path))
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::path::PathBuf;
    use std::process::Command;

    use super::Filter;

    pub fn available() -> bool {
        true
    }

    pub fn open(_filter: Filter) -> Option<PathBuf> {
        let out = Command::new("osascript")
            .args(["-e", "POSIX path of (choose file)"])
            .output()
            .ok()?;
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !path.is_empty()).then(|| PathBuf::from(path))
    }
}

#[cfg(not(any(windows, unix)))]
mod imp {
    use std::path::PathBuf;

    use super::Filter;

    pub fn available() -> bool {
        false
    }

    pub fn open(_filter: Filter) -> Option<PathBuf> {
        None
    }
}

/// Test điều khiển hộp thoại THẬT của Windows: tìm cửa sổ hộp thoại của tiến trình này, gõ đường
/// dẫn vào ô tên file rồi bấm OK / Huỷ, kiểm tra kết quả trả về.
#[cfg(all(test, windows))]
mod tests {
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowThreadProcessId, IDCANCEL, IDOK, IsWindowVisible,
        PostMessageW, SetDlgItemTextW, WM_COMMAND,
    };

    use super::*;

    /// Id ô "Tên file" (combobox có ô sửa) trong hộp thoại mở file kiểu Explorer.
    const FILE_NAME_EDIT: i32 = 0x47c;

    unsafe extern "system" fn find_dialog(hwnd: HWND, out: LPARAM) -> i32 {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        let mut class = [0u16; 32];
        let n = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
        let is_dialog = String::from_utf16_lossy(&class[..n.max(0) as usize]) == "#32770";
        if pid == unsafe { GetCurrentProcessId() }
            && is_dialog
            && unsafe { IsWindowVisible(hwnd) } != 0
        {
            unsafe { *(out as *mut HWND) = hwnd };
            return 0; // dừng duyệt
        }
        1
    }

    fn wait_for_dialog() -> HWND {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let mut found: HWND = std::ptr::null_mut();
            unsafe { EnumWindows(Some(find_dialog), &mut found as *mut HWND as LPARAM) };
            if !found.is_null() {
                return found;
            }
            assert!(Instant::now() < deadline, "không thấy hộp thoại chọn file");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Một test duy nhất (OK rồi Huỷ) để hai hộp thoại không mở cùng lúc.
    #[test]
    fn native_dialog_returns_chosen_unicode_path_and_none_on_cancel() {
        let dir = std::env::temp_dir().join(format!("rest_tool-fd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("ảnh đại diện.png");
        std::fs::write(&file, b"x").unwrap();

        let rx = pick_file(Filter::Any, || {});
        let dlg = wait_for_dialog();
        let path: Vec<u16> = file
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            SetDlgItemTextW(dlg, FILE_NAME_EDIT, path.as_ptr());
            PostMessageW(dlg, WM_COMMAND, IDOK as usize, 0);
        }
        let got = rx
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .expect("có đường dẫn");
        // %TEMP% có thể là đường dẫn 8.3 (HOMINH~1), hộp thoại trả đường dẫn đầy đủ: so bản chuẩn hoá.
        assert_eq!(
            std::fs::canonicalize(&got).unwrap(),
            std::fs::canonicalize(&file).unwrap()
        );
        assert!(
            got.to_string_lossy().ends_with("ảnh đại diện.png"),
            "{got:?}"
        );

        let rx = pick_file(Filter::Json, || {});
        let dlg = wait_for_dialog();
        unsafe { PostMessageW(dlg, WM_COMMAND, IDCANCEL as usize, 0) };
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), None);

        std::fs::remove_dir_all(dir).unwrap();
    }
}
