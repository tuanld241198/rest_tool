//! Chạy server Socket.IO cục bộ để thử GUI bằng tay: in địa chỉ rồi chạy đến khi bị dừng.
//! `cargo run -p testkit --example sio-server`

use std::io::Write;

fn main() {
    let server = testkit::socketio_server(25_000);
    println!("{}", server.url());
    std::io::stdout().flush().unwrap();
    loop {
        std::thread::park();
    }
}
