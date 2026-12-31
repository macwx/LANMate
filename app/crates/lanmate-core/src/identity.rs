//! 节点身份认证：每个节点一把 Ed25519 密钥，对外公布公钥，报文带签名。
//!
//! 没有它的时候，消息与广播里的节点 ID、昵称都由发送方自报，局域网内任何机器都能冒充别人
//! （例如冒充「信任的设备」让对方免确认接收文件）。开启后：
//!
//! - 本机身份（[`PeerInfo`]）多一个 `auth` 字段 = 公钥（64 位十六进制）；私钥保存在配置目录
//!   `node_key.bin`，首次运行时生成，跨重启不变。
//! - 广播、`/announce`、`/info` 的身份报文带 `auth_ts` + `auth_sig`；聊天与公告带 `auth` + `sig`。
//!   签名覆盖整份身份 / 整条消息与时间戳，改一个字节就验不过。
//! - 接收方只认验签通过的身份：验不过的报文直接丢弃；没带签名的旧版本对端按「未验证」处理
//!   （设置 `auth_strict` 打开后直接不收）。
//! - 一个节点只要出现过带签名的身份，之后同一节点 ID 再发不带签名的报文就会被拒绝，
//!   防止攻击者把签名字段剥掉、伪装成旧版本对端来降级。
//!
//! 信任列表按公钥记录（`trusted_keys`），不再按可以伪造的节点 ID。

use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde_json::Value;

use crate::peer::PeerInfo;
use crate::transport::ChatMsg;

const KEY_FILE: &str = "node_key.bin";
/// 身份报文（广播 / 登记）的时间戳容差：每 2 秒广播一次，留足时钟偏差的余量
const ANNOUNCE_SKEW_MS: u64 = 120_000;
/// 聊天 / 公告的时间戳容差：各台机器的时钟可能差好几分钟
const CHAT_SKEW_MS: u64 = 600_000;

/// 本机节点密钥。
pub struct NodeKey {
    signing: SigningKey,
}

impl NodeKey {
    /// 从 32 字节种子恢复。
    pub fn from_bytes(seed: [u8; 32]) -> Self {
        Self {
            signing: SigningKey::from_bytes(&seed),
        }
    }

    /// 读取（不存在则生成）`dir` 下的节点密钥。文件损坏时重新生成，公钥随之改变。
    ///
    /// 生成用「只允许创建新文件」的方式：应用和命令行工具同时首次启动时，只有一方生成密钥，
    /// 另一方读到的是同一把，不会互相覆盖。
    pub fn load_or_create(dir: &Path) -> io::Result<Self> {
        let path = dir.join(KEY_FILE);
        let read = || -> io::Result<Option<Self>> {
            match std::fs::read(&path) {
                Ok(bytes) if bytes.len() == 32 => {
                    let mut seed = [0u8; 32];
                    seed.copy_from_slice(&bytes);
                    Ok(Some(Self::from_bytes(seed)))
                }
                _ => Ok(None),
            }
        };
        if let Some(key) = read()? {
            return Ok(key);
        }
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).map_err(|e| io::Error::other(e.to_string()))?;
        std::fs::create_dir_all(dir)?;
        use std::io::Write;
        let created = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut f| f.write_all(&seed));
        match created {
            Ok(()) => Ok(Self::from_bytes(seed)),
            // 别的进程抢先创建了：用它生成的那把
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                // 对方可能刚创建还没写完，稍等再读
                for _ in 0..20 {
                    if let Some(key) = read()? {
                        return Ok(key);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                // 等不到说明文件是坏的：覆盖重写
                std::fs::write(&path, seed)?;
                Ok(Self::from_bytes(seed))
            }
            Err(e) => Err(e),
        }
    }

    /// 本进程的节点密钥：只加载一次（配置目录里的那把）；读不了就用一把临时的（本次运行内签名仍可用）。
    pub fn current() -> &'static Self {
        static KEY: OnceLock<NodeKey> = OnceLock::new();
        KEY.get_or_init(|| {
            Self::load_or_create(&crate::app_config_dir()).unwrap_or_else(|_| {
                let mut seed = [0u8; 32];
                let _ = getrandom::fill(&mut seed);
                Self::from_bytes(seed)
            })
        })
    }

    /// 公钥（64 位十六进制），随身份公布。
    pub fn public_hex(&self) -> String {
        to_hex(&self.signing.verifying_key().to_bytes())
    }

    /// 本机身份里的 `auth` 是否就是这把密钥的公钥（是的话发送时自动签名）。
    pub fn owns(&self, peer: &PeerInfo) -> bool {
        peer.auth.as_deref() == Some(self.public_hex().as_str())
    }

    fn sign_hex(&self, msg: &[u8]) -> String {
        to_hex(&self.signing.sign(msg).to_bytes())
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// 时间戳是否在容差内（时钟可能快也可能慢）。
fn ts_fresh(ts: u64, skew_ms: u64) -> bool {
    let now = now_ms();
    ts.abs_diff(now) <= skew_ms
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn from_hex(s: &str, want: usize) -> Option<Vec<u8>> {
    if s.len() != want * 2 || !s.is_ascii() {
        return None;
    }
    (0..want)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

/// 验签：`public_hex` 是公钥，`sig_hex` 是对 `msg` 的签名。任何一项格式不对都返回 false。
pub fn verify(public_hex: &str, msg: &[u8], sig_hex: &str) -> bool {
    let (Some(key), Some(sig)) = (
        from_hex(public_hex.trim(), 32),
        from_hex(sig_hex.trim(), 64),
    ) else {
        return false;
    };
    let Ok(key) = VerifyingKey::from_bytes(key.as_slice().try_into().unwrap()) else {
        return false;
    };
    key.verify_strict(
        msg,
        &Signature::from_bytes(sig.as_slice().try_into().unwrap()),
    )
    .is_ok()
}

// ---------- 身份报文（广播 / /announce / /info） ----------

/// 被签名的身份内容：地址不参与（地址以报文来源为准，各网卡的值不同），其余字段原样。
fn signed_peer_bytes(peer: &PeerInfo, ts: u64) -> Vec<u8> {
    let mut canon = peer.clone();
    canon.addr = std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED);
    let mut out = b"LMPEER\n".to_vec();
    out.extend_from_slice(ts.to_string().as_bytes());
    out.push(b'\n');
    out.extend_from_slice(serde_json::to_string(&canon).unwrap_or_default().as_bytes());
    out
}

/// 把身份编码为可对外公布的 JSON：身份字段 + `auth_ts` + `auth_sig`。
/// 旧版本对端解析时忽略多出来的字段，照常互通。身份没有公钥（或不是本机的公钥）时不带签名。
pub fn encode_peer_envelope(peer: &PeerInfo) -> Value {
    let mut v = serde_json::to_value(peer).unwrap_or(Value::Null);
    let key = NodeKey::current();
    if let Some(obj) = v.as_object_mut().filter(|_| key.owns(peer)) {
        let ts = now_ms();
        let sig = key.sign_hex(&signed_peer_bytes(peer, ts));
        obj.insert("auth_ts".into(), Value::from(ts));
        obj.insert("auth_sig".into(), Value::from(sig));
    }
    v
}

/// 一份身份报文的校验结果。
#[derive(Debug, PartialEq, Eq)]
pub enum Verified<T> {
    /// 签名有效且时间戳新鲜，身份确实是该公钥的所有者
    Verified(T),
    /// 没有公钥也没有签名：旧版本对端，身份未经验证
    Legacy(T),
    /// 有公钥但签名缺失 / 无效 / 过期，或者格式不对：应当丢弃
    Invalid,
}

/// 校验一份身份报文（[`encode_peer_envelope`] 的输出）。
pub fn decode_peer_envelope(v: &Value) -> Verified<PeerInfo> {
    let Ok(peer) = serde_json::from_value::<PeerInfo>(v.clone()) else {
        return Verified::Invalid;
    };
    match (
        &peer.auth,
        v.get("auth_ts").and_then(Value::as_u64),
        v.get("auth_sig").and_then(Value::as_str),
    ) {
        (None, _, _) => Verified::Legacy(peer),
        (Some(key), Some(ts), Some(sig)) if ts_fresh(ts, ANNOUNCE_SKEW_MS) => {
            if verify(key, &signed_peer_bytes(&peer, ts), sig) {
                Verified::Verified(peer)
            } else {
                Verified::Invalid
            }
        }
        _ => Verified::Invalid,
    }
}

// ---------- 聊天 / 公告 ----------

/// 被签名的消息内容：消息 ID、发送方、时间戳、正文全部覆盖。
fn signed_chat_bytes(
    auth: &str,
    msg_id: &str,
    from: &str,
    from_name: &str,
    ts: u64,
    text: &str,
) -> Vec<u8> {
    let mut out = b"LMCHAT\n".to_vec();
    out.extend_from_slice(auth.as_bytes());
    for part in [msg_id, from, from_name, &ts.to_string(), text] {
        out.push(b'\n');
        out.extend_from_slice(part.as_bytes());
    }
    out
}

fn sign_chat(
    auth: &str,
    msg_id: &str,
    from: &str,
    from_name: &str,
    ts: u64,
    text: &str,
) -> Option<String> {
    let key = NodeKey::current();
    (key.public_hex() == auth)
        .then(|| key.sign_hex(&signed_chat_bytes(auth, msg_id, from, from_name, ts, text)))
}

/// 给要发出的消息签名（本机身份带公钥时）。发出去的 `auth` / `sig` 就是这里的返回值。
pub fn sign_chat_msg(msg: &ChatMsg) -> (Option<String>, Option<String>) {
    match msg.auth.as_deref() {
        // 不是本机公钥（例如转发别人的消息）：不代签
        Some(auth) if auth == NodeKey::current().public_hex() => {
            let sig = sign_chat(
                auth,
                &msg.msg_id,
                &msg.from,
                &msg.from_name,
                msg.ts,
                &msg.text,
            );
            (sig.as_ref().map(|_| auth.to_string()), sig)
        }
        Some(_) | None => (None, None),
    }
}

/// 给要发出的公告签名；字段含义同 [`sign_chat_msg`]（公告没有消息 ID，用时间戳 + 正文 + 发布者）。
pub fn sign_notice(from: &str, from_name: &str, ts: u64, text: &str, auth: &str) -> Option<String> {
    let key = NodeKey::current();
    (key.public_hex() == auth)
        .then(|| key.sign_hex(&signed_chat_bytes(auth, "", from, from_name, ts, text)))
}

fn chat_sig_valid(
    auth: &str,
    sig: &str,
    msg_id: &str,
    from: &str,
    from_name: &str,
    ts: u64,
    text: &str,
) -> bool {
    ts_fresh(ts, CHAT_SKEW_MS)
        && verify(
            auth,
            &signed_chat_bytes(auth, msg_id, from, from_name, ts, text),
            sig,
        )
}

/// 入站聊天消息的校验结果。
#[derive(Debug, PartialEq, Eq)]
pub enum ChatVerdict {
    /// 签名有效：`auth` 是发送方公钥
    Verified,
    /// 旧版本对端：没有公钥也没有签名
    Legacy,
    /// 应当丢弃：有公钥但签名无效 / 过期，或本条消息之前收到过（重放）
    Invalid,
}

/// 最近处理过的消息 ID：同一条带签名的消息在时间戳容差内重放只算第一次。
/// 控制消息（锁屏请求、部署通知等）走聊天通道，不防重放就会被原样重发。
#[derive(Default)]
pub struct ReplayCache {
    seen: Mutex<HashMap<String, Instant>>,
}

impl ReplayCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// 没见过就记下并返回 true；见过返回 false。顺带清掉过期的条目。
    fn insert(&self, msg_id: &str) -> bool {
        let mut seen = self.seen.lock().unwrap();
        if seen.len() > 4096 {
            seen.retain(|_, at| at.elapsed().as_millis() as u64 <= CHAT_SKEW_MS);
        }
        seen.insert(msg_id.to_string(), Instant::now()).is_none()
    }
}

/// 校验一条入站聊天 / 公告。
// 字段逐个传入而不是传结构体：公告和聊天共用这套校验，两者没有共同的消息类型
#[allow(clippy::too_many_arguments)]
pub fn check_chat(
    msg_id: &str,
    from: &str,
    from_name: &str,
    ts: u64,
    text: &str,
    auth: Option<&str>,
    sig: Option<&str>,
    replay: Option<&ReplayCache>,
) -> ChatVerdict {
    match (auth, sig) {
        (None, _) => ChatVerdict::Legacy,
        (Some(auth), Some(sig)) if chat_sig_valid(auth, sig, msg_id, from, from_name, ts, text) => {
            // 公告没有消息 ID，靠时间戳 + 正文去重；重放缓存只对带 ID 的消息生效
            let first_seen = match (replay, msg_id.is_empty()) {
                (Some(cache), false) => cache.insert(msg_id),
                _ => true,
            };
            if first_seen {
                ChatVerdict::Verified
            } else {
                ChatVerdict::Invalid
            }
        }
        _ => ChatVerdict::Invalid,
    }
}

/// 严格模式（config.json 的 `auth_strict`）：只与身份经过验证的对端通信，旧版本对端不可见。
pub fn strict_mode() -> bool {
    crate::config::bool_setting("auth_strict")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};
    use std::path::PathBuf;

    fn peer(id: &str, auth: Option<String>) -> PeerInfo {
        PeerInfo {
            id: id.into(),
            device: "PC01".into(),
            user: "张三".into(),
            os: "windows".into(),
            arch: None,
            tls: None,
            version: "0.17.0".into(),
            addr: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10)),
            tcp_port: 43111,
            http_port: 43112,
            status: None,
            signature: None,
            auth,
        }
    }

    fn temp_key(tag: &str) -> (NodeKey, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("lanmate-identity-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let key = NodeKey::load_or_create(&dir).unwrap();
        (key, dir)
    }

    #[test]
    fn concurrent_first_run_yields_one_key() {
        // 应用与命令行同时首次启动：各调用方拿到同一把密钥
        let dir =
            std::env::temp_dir().join(format!("lanmate-identity-race-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let keys: Vec<String> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..8)
                .map(|_| s.spawn(|| NodeKey::load_or_create(&dir).unwrap().public_hex()))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(
            keys.windows(2).all(|w| w[0] == w[1]),
            "各调用方应拿到同一把密钥：{keys:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn key_is_stable_and_regenerates_when_corrupt() {
        let (key, dir) = temp_key("stable");
        let pk = key.public_hex();
        assert_eq!(pk.len(), 64);
        assert!(pk.chars().all(|c| c.is_ascii_hexdigit()));
        // 再读一次是同一把
        assert_eq!(NodeKey::load_or_create(&dir).unwrap().public_hex(), pk);
        // 文件损坏：重新生成，公钥改变
        std::fs::write(dir.join(KEY_FILE), b"broken").unwrap();
        assert_ne!(NodeKey::load_or_create(&dir).unwrap().public_hex(), pk);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sign_and_verify() {
        let key = NodeKey::from_bytes([7u8; 32]);
        let msg = "hello LanMate".as_bytes();
        let sig = key.sign_hex(msg);
        assert!(verify(&key.public_hex(), msg, &sig));
        assert!(
            !verify(&key.public_hex(), b"tampered", &sig),
            "内容被改则验不过"
        );
        assert!(
            !verify(&NodeKey::from_bytes([8u8; 32]).public_hex(), msg, &sig),
            "换一把钥匙验不过"
        );
        // 格式不对一律 false，不 panic
        assert!(!verify("zz", msg, &sig));
        assert!(!verify(&key.public_hex(), msg, ""));
        assert!(!verify(&key.public_hex(), msg, "00"));
    }

    #[test]
    fn envelope_roundtrip_and_tamper() {
        let key = NodeKey::from_bytes([7u8; 32]);
        let p = peer("a", Some(key.public_hex()));
        let bytes = signed_peer_bytes(&p, 123);
        let sig = key.sign_hex(&bytes);
        let mut v = serde_json::to_value(&p).unwrap();
        v["auth_ts"] = Value::from(123u64);
        v["auth_sig"] = Value::from(sig.clone());
        // 时间戳太旧：无效
        assert_eq!(decode_peer_envelope(&v), Verified::Invalid);

        // 用当前时间重新签
        let ts = now_ms();
        let sig = key.sign_hex(&signed_peer_bytes(&p, ts));
        v["auth_ts"] = Value::from(ts);
        v["auth_sig"] = Value::from(sig);
        assert!(matches!(decode_peer_envelope(&v), Verified::Verified(ref q) if q.id == "a"));

        // 改昵称：验不过
        v["user"] = Value::from("李四");
        assert_eq!(decode_peer_envelope(&v), Verified::Invalid);

        // 把公钥和签名都剥掉：按旧版本对端处理（是否接纳由调用方按严格模式和「见过的公钥」决定）
        let mut stripped = v.clone();
        stripped.as_object_mut().unwrap().remove("auth");
        stripped.as_object_mut().unwrap().remove("auth_ts");
        stripped.as_object_mut().unwrap().remove("auth_sig");
        assert!(matches!(
            decode_peer_envelope(&stripped),
            Verified::Legacy(_)
        ));
    }

    #[test]
    fn chat_signature_covers_every_field_and_rejects_replay() {
        // 签名用的是本进程的节点密钥，所以这里也取同一把
        let auth = NodeKey::current().public_hex();
        let ts = now_ms();
        let text = "CTL|SHUTDOWN";
        let (a, sig) = {
            let msg = ChatMsg {
                msg_id: "m1".into(),
                from: "node-a".into(),
                from_name: "张三".into(),
                text: text.into(),
                ts,
                auth: Some(auth.clone()),
                sig: None,
            };
            sign_chat_msg(&msg)
        };
        assert_eq!(a.as_deref(), Some(auth.as_str()));
        let sig = sig.unwrap();

        let replay = ReplayCache::new();
        assert_eq!(
            check_chat(
                "m1",
                "node-a",
                "张三",
                ts,
                text,
                Some(&auth),
                Some(&sig),
                Some(&replay)
            ),
            ChatVerdict::Verified
        );
        // 同一条消息再来一次：重放，丢弃
        assert_eq!(
            check_chat(
                "m1",
                "node-a",
                "张三",
                ts,
                text,
                Some(&auth),
                Some(&sig),
                Some(&replay)
            ),
            ChatVerdict::Invalid
        );

        let fresh = ReplayCache::new();
        // 发送方被改：验不过
        assert_eq!(
            check_chat(
                "m1",
                "node-b",
                "张三",
                ts,
                text,
                Some(&auth),
                Some(&sig),
                Some(&fresh)
            ),
            ChatVerdict::Invalid
        );
        // 正文被改：验不过
        assert_eq!(
            check_chat(
                "m1",
                "node-a",
                "张三",
                ts,
                "CTL|LOCK",
                Some(&auth),
                Some(&sig),
                Some(&fresh)
            ),
            ChatVerdict::Invalid
        );
        // 昵称被改：验不过
        assert_eq!(
            check_chat(
                "m1",
                "node-a",
                "李四",
                ts,
                text,
                Some(&auth),
                Some(&sig),
                Some(&fresh)
            ),
            ChatVerdict::Invalid
        );
        // 时间戳过期：验不过
        assert_eq!(
            check_chat(
                "m1",
                "node-a",
                "张三",
                ts - CHAT_SKEW_MS - 1,
                text,
                Some(&auth),
                Some(&sig),
                Some(&fresh)
            ),
            ChatVerdict::Invalid
        );
        // 有公钥没签名：丢弃；都没有：旧版本
        assert_eq!(
            check_chat("m1", "node-a", "张三", ts, text, Some(&auth), None, None),
            ChatVerdict::Invalid
        );
        assert_eq!(
            check_chat("m1", "node-a", "张三", ts, text, None, None, None),
            ChatVerdict::Legacy
        );
        // 没有公钥却带签名：按旧版本处理不了签名，丢弃
        assert_eq!(
            check_chat("m1", "node-a", "张三", ts, text, None, Some(&sig), None),
            ChatVerdict::Legacy
        );
    }

    #[test]
    fn owns_matches_own_public_key() {
        let key = NodeKey::from_bytes([7u8; 32]);
        assert!(key.owns(&peer("a", Some(key.public_hex()))));
        assert!(!key.owns(&peer("a", None)));
        assert!(!key.owns(&peer("a", Some("00".repeat(32)))));
    }

    #[test]
    fn notice_signature_roundtrip() {
        let auth = NodeKey::current().public_hex();
        let ts = now_ms();
        let sig = sign_notice("node-a", "张三", ts, "今晚停电", &auth).unwrap();
        assert!(chat_sig_valid(
            &auth,
            &sig,
            "",
            "node-a",
            "张三",
            ts,
            "今晚停电"
        ));
        assert!(!chat_sig_valid(
            &auth,
            &sig,
            "",
            "node-a",
            "张三",
            ts,
            "今晚不停电"
        ));
        // 不是本机公钥：不签
        assert!(sign_notice("node-a", "张三", ts, "x", "00".repeat(32).as_str()).is_none());
        // 消息带的是别人的公钥：不代签
        let foreign = ChatMsg {
            msg_id: "m2".into(),
            from: "node-a".into(),
            from_name: "张三".into(),
            text: "转发".into(),
            ts,
            auth: Some("00".repeat(32)),
            sig: None,
        };
        assert_eq!(sign_chat_msg(&foreign), (None, None));
    }

    #[test]
    fn encode_peer_envelope_signs_only_own_identity() {
        // 身份带的是本进程节点密钥的公钥：带签名，且校验通过
        let mine = peer("a", Some(NodeKey::current().public_hex()));
        let v = encode_peer_envelope(&mine);
        assert!(v.get("auth_sig").is_some());
        assert!(matches!(decode_peer_envelope(&v), Verified::Verified(_)));
        // 别人的公钥（例如转发对端身份时）：不代签
        let other = peer("a", Some(NodeKey::from_bytes([7u8; 32]).public_hex()));
        assert!(encode_peer_envelope(&other).get("auth_sig").is_none());
        // 没有公钥的身份不带签名
        assert!(encode_peer_envelope(&peer("b", None))
            .get("auth_sig")
            .is_none());
    }

    #[test]
    fn hex_helpers_reject_bad_input() {
        assert_eq!(from_hex("00ff", 2).unwrap(), vec![0, 255]);
        assert!(from_hex("0", 1).is_none());
        assert!(from_hex("zz", 1).is_none());
        assert!(from_hex("éé", 1).is_none());
        assert_eq!(to_hex(&[0, 255, 16]), "00ff10");
    }
}
