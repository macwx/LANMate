//! 最小广播自测：cargo run -p lanmate-core --example udp_loop
//! 发 3 个 LANMATE 广播包，然后监听 5 秒打印收到的任何包。
//! （同机 python udp_rx.py 可交叉验证）

use std::net::UdpSocket;
use std::time::Duration;

fn main() {
    let s = UdpSocket::bind("0.0.0.0:43110").expect("bind 43110 失败");
    s.set_broadcast(true).unwrap();
    s.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
    println!("[udp_loop] 已绑定 0.0.0.0:43110");

    // 发 3 个包
    for i in 0..3 {
        let msg = format!("LANMATE\n{{\"n\":{i}}}");
        let r = s.send_to(msg.as_bytes(), ("255.255.255.255", 43110));
        println!("[udp_loop] send_to 255.255.255.255 #{i}: {:?}（{} 字节）", r, msg.len());
        std::thread::sleep(Duration::from_millis(300));
    }

    // 收 5 秒
    let mut buf = [0u8; 2048];
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut n = 0;
    while std::time::Instant::now() < deadline {
        match s.recv_from(&mut buf) {
            Ok((len, addr)) => {
                n += 1;
                if n <= 3 {
                    println!("[udp_loop] 收到来自 {addr}: {}", String::from_utf8_lossy(&buf[..len.min(120)]));
                }
            }
            Err(_) => {}
        }
    }
    println!("[udp_loop] 5 秒共收到 {n} 包");
}
