//! 调试文件站响应（cargo run --example debug_station）

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use lanmate_core::files::{self, FileOffer};

fn main() {
    let tmp = std::env::temp_dir().join("lanmate-debug");
    std::fs::create_dir_all(&tmp).unwrap();
    let path = tmp.join("hello.txt");
    std::fs::write(&path, b"hello lanmate").unwrap();

    let table = files::new_table();
    table.write().unwrap().insert(
        "f-1".into(),
        FileOffer {
            id: "f-1".into(),
            name: "hello.txt".into(),
            size: 12,
            path,
            sha256: None,
        },
    );
    let mut station = files::start_station(43999, table, None).unwrap();
    std::thread::sleep(Duration::from_millis(200));

    let addr: SocketAddr = "127.0.0.1:43999".parse().unwrap();
    match files::fetch_list(addr, None) {
        Ok(list) => println!("FETCH_LIST OK: {list:?}"),
        Err(e) => println!("FETCH_LIST ERR: {e:?}"),
    }

    let mut s = TcpStream::connect(addr).unwrap();
    s.write_all(b"GET /list HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
    let mut raw = Vec::new();
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = s.read_to_end(&mut raw);
    println!("RAW RESPONSE ({} bytes): {:?}", raw.len(), String::from_utf8_lossy(&raw));

    station.stop();
}
