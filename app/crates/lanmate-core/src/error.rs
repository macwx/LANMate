//! 统一错误类型。

use std::fmt;
use std::io;

#[derive(Debug)]
pub enum LanError {
    Io(io::Error),
    Json(serde_json::Error),
    /// 协议帧不合法（magic / 长度 / 格式错误）
    BadFrame(String),
    /// 对端无响应或连接失败
    PeerUnreachable(String),
    /// 其它业务错误
    Other(String),
}

impl fmt::Display for LanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LanError::Io(e) => write!(f, "IO 错误: {e}"),
            LanError::Json(e) => write!(f, "JSON 错误: {e}"),
            LanError::BadFrame(m) => write!(f, "协议帧错误: {m}"),
            LanError::PeerUnreachable(m) => write!(f, "对端不可达: {m}"),
            LanError::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for LanError {}

impl From<io::Error> for LanError {
    fn from(e: io::Error) -> Self {
        LanError::Io(e)
    }
}

impl From<serde_json::Error> for LanError {
    fn from(e: serde_json::Error) -> Self {
        LanError::Json(e)
    }
}

pub type Result<T> = std::result::Result<T, LanError>;
