//! Lõi của rest_tool: thực thi request, không phụ thuộc giao diện.
//!
//! Mọi tính năng (HTTP, WebSocket, Socket.IO) nằm ở đây để CLI và GUI
//! dùng chung, và để test tự động được mà không cần giao diện.

pub mod collection;
pub mod curl;
pub mod encoding;
pub mod env;
pub mod error;
pub mod exchange;
pub mod http;
pub mod jsonc;
pub mod model;
pub mod prepare;
pub mod proxy;
pub mod socketio;
pub mod ws;

pub use collection::{Collection, CollectionError, Folder, Item, ItemId, SavedRequest};
pub use curl::{CurlError, ParsedCurl, parse_curl, to_curl};
pub use env::{Environment, Variable};
pub use error::Error;
pub use http::HttpClient;
pub use model::{
    Auth, BodyKind, Disabled, DisabledRow, FormField, Header, RequestSpec, ResponseData, SOCKET_IO,
    SioArg, SioArgKind, SioListen, SocketIoSpec,
};
pub use proxy::{ProxyMode, ProxySettings};
pub use socketio::{SioCommand, SioEvent};

/// Version của bản build. `scripts/release.ps1` đặt biến `RT_VERSION` lúc build bản release
/// (version lấy theo nhánh `release_<version>`, không commit vào Cargo.toml); build thường thì
/// dùng version trong Cargo.toml.
pub const VERSION: &str = match option_env!("RT_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
