//! 工具函数：本机地址、广播地址。主机名/用户名见 [`crate::platform`]。

use std::net::{IpAddr, Ipv4Addr};

/// 本机所有非回环 IPv4 地址。
pub fn local_ipv4s() -> Vec<Ipv4Addr> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|ifa| match ifa.ip() {
            IpAddr::V4(v4) if !v4.is_loopback() => Some(v4),
            _ => None,
        })
        .collect()
}

/// 由 IPv4 与掩码推算子网广播地址；拿不到掩码时回退 255.255.255.255。
pub fn broadcast_addrs() -> Vec<IpAddr> {
    use if_addrs::IfAddr;
    let mut out: Vec<IpAddr> = Vec::new();
    for ifa in if_addrs::get_if_addrs().unwrap_or_default() {
        if let IpAddr::V4(v4) = ifa.ip() {
            if v4.is_loopback() {
                continue;
            }
            if let IfAddr::V4(v4a) = ifa.addr {
                // /32 网卡（点对点）掩码全 1，推不出广播地址，跳过
                if u32::from(v4a.netmask) == u32::MAX {
                    continue;
                }
                let b = u32::from(v4) | !u32::from(v4a.netmask);
                out.push(IpAddr::V4(Ipv4Addr::from(b)));
            }
        }
    }
    if !out.contains(&IpAddr::V4(Ipv4Addr::BROADCAST)) {
        out.push(IpAddr::V4(Ipv4Addr::BROADCAST));
    }
    out.sort();
    out.dedup();
    out
}

/// 本机默认出站地址（UDP connect 探测，不发包）。
pub fn primary_local_addr() -> Option<IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("223.5.5.5:80").ok()?; // 阿里 DNS，仅用于路由探测
    Some(s.local_addr().ok()?.ip())
}

/// 本机非回环 IPv4 网卡（接口名, 地址），供设置里选择对外使用的网卡。
pub fn net_interfaces() -> Vec<(String, Ipv4Addr)> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|ifa| match ifa.ip() {
            IpAddr::V4(v4) if !v4.is_loopback() => Some((ifa.name.clone(), v4)),
            _ => None,
        })
        .collect()
}

/// 对外广播与显示用的本机地址：设置里选了网卡且该地址仍在本机上就用它，否则用默认出站地址。
pub fn advertised_local_addr() -> Option<IpAddr> {
    if let Some(ip) = crate::config::bind_ip() {
        if local_ipv4s().contains(&ip) {
            return Some(IpAddr::V4(ip));
        }
    }
    primary_local_addr()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;

    #[test]
    fn local_addrs_nonempty_or_empty_ok() {
        // 任何环境都不应 panic；有网卡时应有地址
        let _ = local_ipv4s();
        let _ = broadcast_addrs();
    }

    #[test]
    fn broadcast_contains_255() {
        let b = broadcast_addrs();
        assert!(b.contains(&IpAddr::V4(Ipv4Addr::BROADCAST)));
    }

    #[test]
    fn socketaddr_display() {
        let a = SocketAddr::from(([192, 168, 1, 5], 43110));
        assert_eq!(a.to_string(), "192.168.1.5:43110");
    }
}
