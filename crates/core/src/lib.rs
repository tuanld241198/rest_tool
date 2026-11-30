//! Lõi của rest_tool: thực thi request, không phụ thuộc giao diện.
//!
//! Mọi tính năng (HTTP, WebSocket, Socket.IO) nằm ở đây để CLI và GUI
//! dùng chung, và để test tự động được mà không cần giao diện.

pub mod error;
pub mod http;
pub mod model;

pub use error::Error;
pub use http::HttpClient;
pub use model::{Header, RequestSpec, ResponseData};
