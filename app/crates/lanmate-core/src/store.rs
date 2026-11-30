//! 聊天消息本地持久化（SQLite）。
//!
//! 只存重建消息卡所需的最小字段：对端节点 id、方向（me/peer）、原始协议文本、时间戳。
//! 前端加载历史后用与实时消息一致的解析逻辑（AUTOPULL / FILE|IMG| 通知 / 纯文本）重建卡片。

use rusqlite::Connection;
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 单条聊天记录。
#[derive(Serialize, Clone, Debug)]
pub struct ChatRecord {
    pub peer: String,
    /// "me" = 本机发出，"peer" = 对端发来
    pub from: String,
    /// 原始文本/协议串（AUTOPULL|.. / FILE|.. / IMG|.. / 纯文本）
    pub text: String,
    pub ts: i64,
}

pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    /// 打开（不存在则创建）聊天历史库。
    pub fn open(path: &Path) -> Result<Self, rusqlite::Error> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS messages(
                 id    INTEGER PRIMARY KEY AUTOINCREMENT,
                 peer  TEXT    NOT NULL,
                 side  TEXT    NOT NULL,
                 text  TEXT    NOT NULL,
                 ts    INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS idx_msg_peer ON messages(peer, id);",
        )?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    /// 写入一条消息（失败静默——历史记录不阻塞收发主链路）。
    pub fn insert(&self, peer: &str, side: &str, text: &str) {
        let ok = Connection::execute(
            &mut self.conn.lock().unwrap(),
            "INSERT INTO messages(peer, side, text, ts) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![peer, side, text, now_ms()],
        )
        .is_ok();
        if !ok {
            eprintln!("[store] 消息落库失败（忽略）");
        }
    }

    /// 按 peer 加载最近 limit 条（时间正序返回）。
    pub fn load_peer(&self, peer: &str, limit: i64) -> Vec<ChatRecord> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT peer, side, text, ts FROM messages
             WHERE peer = ?1 ORDER BY id DESC LIMIT ?2",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let mut rows = match stmt.query(rusqlite::params![peer, limit]) {
            Ok(r) => r,
            Err(_) => return Vec::new(),
        };
        let mut out = Vec::new();
        while let Ok(Some(r)) = rows.next() {
            out.push(ChatRecord {
                peer: r.get(0).unwrap_or_default(),
                from: r.get(1).unwrap_or_default(),
                text: r.get(2).unwrap_or_default(),
                ts: r.get(3).unwrap_or(0),
            });
        }
        out.reverse();
        out
    }
}
