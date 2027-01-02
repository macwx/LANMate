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

/// 收到的文件记录（收件箱）：文件完整落盘后登记一条，重启后仍能在传输管理里找到并打开。
#[derive(Serialize, Clone, Debug)]
pub struct ReceivedRecord {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub size: i64,
    /// 发送方昵称；浏览器上传没有发送方，记为空串
    pub peer: String,
    pub ts: i64,
    /// 文件共享 id（下载来源 fid；浏览器上传或旧记录没有时为空串），供聊天卡片把「下载」切换为「打开」
    pub fid: String,
}

/// 收件记录最多保留的条数：超出后自动淘汰最旧的（只删记录，不删文件）。
const RECEIVED_KEEP: i64 = 2000;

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
             CREATE INDEX IF NOT EXISTS idx_msg_peer ON messages(peer, id);
             CREATE TABLE IF NOT EXISTS received(
                 id    INTEGER PRIMARY KEY AUTOINCREMENT,
                 name  TEXT    NOT NULL,
                 path  TEXT    NOT NULL,
                 size  INTEGER NOT NULL,
                 peer  TEXT    NOT NULL,
                 ts    INTEGER NOT NULL);",
        )?;
        // 老库没有 fid 列时补齐（重复添加会报错，忽略即可）
        let _ = conn.execute_batch("ALTER TABLE received ADD COLUMN fid TEXT NOT NULL DEFAULT ''");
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

    /// 登记一条收到的文件（失败静默——收件箱不阻塞收发主链路）。
    pub fn record_received(&self, name: &str, path: &str, size: u64, peer: &str) {
        self.record_received_with_fid(name, path, size, peer, "");
    }

    /// 登记一条收到的文件并记录来源 fid（聊天文件卡片据此从「下载」变为「打开」）。
    pub fn record_received_with_fid(&self, name: &str, path: &str, size: u64, peer: &str, fid: &str) {
        self.record_with(name, path, size, peer, fid, RECEIVED_KEEP);
    }

    fn record_with(&self, name: &str, path: &str, size: u64, peer: &str, fid: &str, keep: i64) {
        let mut conn = self.conn.lock().unwrap();
        let ok = Connection::execute(
            &mut *conn,
            "INSERT INTO received(name, path, size, peer, ts, fid) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![name, path, size as i64, peer, now_ms(), fid],
        )
        .is_ok();
        if !ok {
            eprintln!("[store] 收件记录落库失败（忽略）");
            return;
        }
        let _ = Connection::execute(
            &mut *conn,
            "DELETE FROM received WHERE id NOT IN (
                 SELECT id FROM received ORDER BY id DESC LIMIT ?1)",
            rusqlite::params![keep],
        );
    }

    /// 最近收到的文件（新的在前）。
    pub fn list_received(&self, limit: i64) -> Vec<ReceivedRecord> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT id, name, path, size, peer, ts, fid FROM received ORDER BY id DESC LIMIT ?1",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let mut rows = match stmt.query(rusqlite::params![limit]) {
            Ok(r) => r,
            Err(_) => return Vec::new(),
        };
        let mut out = Vec::new();
        while let Ok(Some(r)) = rows.next() {
            out.push(ReceivedRecord {
                id: r.get(0).unwrap_or(0),
                name: r.get(1).unwrap_or_default(),
                path: r.get(2).unwrap_or_default(),
                size: r.get(3).unwrap_or(0),
                peer: r.get(4).unwrap_or_default(),
                ts: r.get(5).unwrap_or(0),
                fid: r.get(6).unwrap_or_default(),
            });
        }
        out
    }

    /// 删除一条收件记录（只删记录，不删文件）。
    pub fn forget_received(&self, id: i64) {
        let _ = Connection::execute(
            &mut self.conn.lock().unwrap(),
            "DELETE FROM received WHERE id = ?1",
            rusqlite::params![id],
        );
    }

    /// 清空收件记录（只删记录，不删文件）。
    pub fn clear_received(&self) {
        let _ = Connection::execute(&mut self.conn.lock().unwrap(), "DELETE FROM received", []);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "lanmate-store-{tag}-{}.db",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ))
    }

    fn remove_db(path: &std::path::Path) {
        for suffix in ["", "-wal", "-shm"] {
            let mut p = path.to_path_buf().into_os_string();
            p.push(suffix);
            let _ = std::fs::remove_file(p);
        }
    }

    #[test]
    fn received_files_are_listed_newest_first_and_can_be_removed() {
        let path = temp_db("received");
        remove_db(&path);
        let store = Store::open(&path).unwrap();
        store.record_received_with_fid("a.txt", "/tmp/a.txt", 10, "张三", "fid-a");
        store.record_received("b.txt", "/tmp/b.txt", 20, "");
        let list = store.list_received(50);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "b.txt", "新的记录排在前面");
        assert_eq!(list[0].fid, "", "无 fid 记录为空串");
        assert_eq!(list[1].peer, "张三");
        assert_eq!(list[1].fid, "fid-a", "fid 应随收件记录保存并读出");
        assert_eq!(list[1].size, 10);
        assert!(list[0].ts > 0);
        store.forget_received(list[0].id);
        let rest = store.list_received(50);
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].name, "a.txt");
        store.clear_received();
        assert!(store.list_received(50).is_empty());
        remove_db(&path);
    }

    #[test]
    fn received_table_keeps_only_the_newest_records() {
        let path = temp_db("cap");
        remove_db(&path);
        let store = Store::open(&path).unwrap();
        for i in 0..8 {
            store.record_with(&format!("{i}.bin"), "/tmp/x", 1, "peer", "", 5);
        }
        let list = store.list_received(10_000);
        assert_eq!(list.len(), 5, "超出上限的旧记录被淘汰");
        assert_eq!(list[0].name, "7.bin", "保留的是最新的那些");
        assert_eq!(list[4].name, "3.bin");
        remove_db(&path);
    }

    /// 用旧版表结构（没有 fid 列）预先建库：Store::open 自动迁移补列，旧记录保留且 fid 为空串。
    #[test]
    fn legacy_received_table_without_fid_is_migrated() {
        let path = temp_db("migrate-fid");
        remove_db(&path);
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE received(
                    id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, path TEXT NOT NULL,
                    size INTEGER NOT NULL, peer TEXT NOT NULL, ts INTEGER NOT NULL);
                 INSERT INTO received(name,path,size,peer,ts) VALUES('old.zip','/tmp/old.zip',5,'u',1);",
            )
            .unwrap();
        }
        let store = Store::open(&path).unwrap();
        let list = store.list_received(10);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "old.zip");
        assert_eq!(list[0].fid, "");
        store.record_received_with_fid("new.zip", "/tmp/new.zip", 6, "u2", "fid-9");
        assert_eq!(store.list_received(10)[0].fid, "fid-9");
        remove_db(&path);
    }

    #[test]
    fn chat_history_and_received_files_share_one_database() {
        let path = temp_db("mixed");
        remove_db(&path);
        let store = Store::open(&path).unwrap();
        store.insert("peer-1", "me", "hello");
        store.record_received("a.txt", "/tmp/a.txt", 1, "peer-1");
        store.clear_received();
        let chat = store.load_peer("peer-1", 10);
        assert_eq!(chat.len(), 1, "清空收件记录不影响聊天历史");
        assert_eq!(chat[0].text, "hello");
        assert_eq!(chat[0].from, "me");
        assert!(store.load_peer("nobody", 10).is_empty());
        remove_db(&path);
    }
}
