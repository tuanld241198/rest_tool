//! Chạy mock server độc lập (dùng cho scripts/bench-mem.ps1).
//! In địa chỉ ra stdout ở dòng đầu tiên rồi chạy cho đến khi bị dừng.

use std::io::Write;

fn main() {
    let server = testkit::http_server();
    println!("{}", server.addr);
    std::io::stdout().flush().unwrap();
    loop {
        std::thread::park();
    }
}
