use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("phương thức HTTP không hợp lệ: {0}")]
    InvalidMethod(String),

    #[error("header không hợp lệ: {0}")]
    InvalidHeader(String),

    #[error("request quá thời gian chờ ({0} ms)")]
    Timeout(u64),

    #[error("không kết nối được: {0}")]
    Connect(String),

    #[error("không đọc được file multipart {path}: {reason}")]
    File { path: String, reason: String },

    #[error("cấu hình proxy không hợp lệ: {0}")]
    Proxy(String),

    #[error("lỗi WebSocket: {0}")]
    WebSocket(String),

    #[error("lỗi Socket.IO: {0}")]
    SocketIo(String),

    #[error("lỗi HTTP: {0}")]
    Http(#[from] reqwest::Error),
}
