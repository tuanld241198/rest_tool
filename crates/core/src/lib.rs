//! Lõi của rest_tool: thực thi request, không phụ thuộc giao diện.
//!
//! Mọi tính năng (HTTP, WebSocket, Socket.IO) nằm ở đây để CLI và GUI
//! dùng chung, và để test tự động được mà không cần giao diện.

pub mod collection;
pub mod curl;
pub mod env;
pub mod error;
pub mod http;
pub mod model;
pub mod prepare;
pub mod proxy;

pub use collection::{Collection, CollectionError, Folder, Item, ItemId, SavedRequest};
pub use curl::{CurlError, ParsedCurl, parse_curl, to_curl};
pub use env::{Environment, Variable};
pub use error::Error;
pub use http::HttpClient;
pub use model::{Auth, BodyKind, FormField, Header, RequestSpec, ResponseData};
pub use proxy::{ProxyMode, ProxySettings};
