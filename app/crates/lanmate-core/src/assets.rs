//! 本机资产信息采集（资产概览页数据源）。
//!
//! 查询模式：对端经 TCP 发 `AssetQuery`，本机在**同一条连接**上回 `AssetReport`，
//! 不落盘、不缓存、随查随采。采集走 [sysinfo](https://crates.io/crates/sysinfo)，
//! 网络 IP 复用 if-addrs（与 discovery 同源，避免双依赖）。

use serde::{Deserialize, Serialize};

/// 单块磁盘的容量概要。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiskInfo {
    pub name: String,
    pub mount: String,
    /// 总容量（GB，保留 1 位小数）
    pub total_gb: f64,
    /// 可用容量（GB，保留 1 位小数）
    pub free_gb: f64,
}

/// 一次资产查询的完整回传。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AssetReport {
    pub query_id: String,
    pub hostname: String,
    /// 操作系统名称 + 版本（如 "Windows 11 Home 26200"）
    pub os: String,
    /// CPU 架构（x86_64 / aarch64 …）
    pub arch: String,
    /// CPU 型号（取第一颗逻辑核的品牌串）
    pub cpu: String,
    /// 逻辑核数
    pub cpu_cores: u32,
    pub mem_total_mb: u64,
    pub mem_avail_mb: u64,
    pub disks: Vec<DiskInfo>,
    /// 网络接口："名称 IPv4" 列表
    pub nets: Vec<String>,
    /// 本次开机时长（秒）
    pub uptime_secs: u64,
    /// 回传方运行的 LANMate 版本
    pub lanmate_version: String,
}

fn gb(bytes: u64) -> f64 {
    (bytes as f64 / 1024.0 / 1024.0 / 1024.0 * 10.0).round() / 10.0
}

/// 采集本机资产。`query_id` 原样带回，供发起方校验对应关系。
pub fn collect(query_id: String) -> AssetReport {
    let mut sys = sysinfo::System::new_all();
    sys.refresh_all();

    let os = format!(
        "{} {}",
        sysinfo::System::name().unwrap_or_else(|| "未知系统".into()),
        sysinfo::System::os_version().unwrap_or_default()
    );
    let cpu = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "未知 CPU".into());
    let cores = sys.cpus().len() as u32;

    let mut disks = Vec::new();
    for d in sysinfo::Disks::new_with_refreshed_list().list() {
        let total = d.total_space();
        if total == 0 {
            continue; // 虚拟挂载点无意义，跳过
        }
        disks.push(DiskInfo {
            name: d.name().to_string_lossy().into_owned(),
            mount: d.mount_point().to_string_lossy().into_owned(),
            total_gb: gb(total),
            free_gb: gb(d.available_space()),
        });
    }

    let mut nets = Vec::new();
    if let Ok(addrs) = if_addrs::get_if_addrs() {
        for ifa in addrs {
            if let if_addrs::IfAddr::V4(v4) = ifa.addr {
                nets.push(format!("{} {}", ifa.name, v4.ip));
            }
        }
    }

    AssetReport {
        query_id,
        hostname: sysinfo::System::host_name().unwrap_or_else(crate::hostname),
        os,
        arch: std::env::consts::ARCH.to_string(),
        cpu,
        cpu_cores: cores,
        mem_total_mb: sys.total_memory() / 1024 / 1024,
        mem_avail_mb: sys.available_memory() / 1024 / 1024,
        disks,
        nets,
        uptime_secs: sysinfo::System::uptime(),
        lanmate_version: env!("CARGO_PKG_VERSION").into(),
    }
}
