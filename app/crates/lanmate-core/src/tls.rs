//! 加密传输（可选功能，默认关闭）。
//!
//! 开启后本机生成一张自签名证书，证书的 SHA-256 指纹随身份一起公布（UDP 广播、`/info`、`/announce`）。
//! 对端连接本机时只认这个指纹，不依赖任何证书机构；指纹不符则握手失败，连接不会建立。
//!
//! 为了保持互通，开启后本机仍同时接受明文连接：旧版本LanMate、用浏览器访问文件站的手机
//! 都走明文。两台都支持加密的新版本之间，文件传输和消息一律走加密通道。

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::{Arc, Mutex};

use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use sha2::{Digest, Sha256};

use crate::error::{LanError, Result};

const CERT_FILE: &str = "tls_cert.der";
const KEY_FILE: &str = "tls_key.der";
/// TLS 握手记录类型（ClientHello 的第一个字节），用来区分入站连接是 TLS 还是明文。
const TLS_HANDSHAKE_BYTE: u8 = 0x16;

/// 文件站与消息服务共用的双向流：明文 TCP，或套了 TLS 的 TCP。
pub trait Io: Read + Write + Send {}
impl<T: Read + Write + Send> Io for T {}
pub type BoxIo = Box<dyn Io>;

/// 本机的 TLS 状态。开启后文件站与消息服务接受 TLS 连接；可以在运行时开关。
#[derive(Default)]
pub struct TlsState {
    server: Mutex<Option<Arc<rustls::ServerConfig>>>,
    fingerprint: Mutex<Option<String>>,
}

impl TlsState {
    pub fn new() -> Self {
        Self::default()
    }

    /// 读取（首次则生成）`dir` 下的自签名证书并开启 TLS。重复调用无副作用。
    pub fn enable(&self, dir: &Path) -> std::result::Result<(), String> {
        let (cert, key) = load_or_create(dir)?;
        let config = server_config(cert.clone(), key)?;
        *self.server.lock().unwrap() = Some(Arc::new(config));
        *self.fingerprint.lock().unwrap() = Some(fingerprint_hex(&cert));
        Ok(())
    }

    pub fn disable(&self) {
        *self.server.lock().unwrap() = None;
        *self.fingerprint.lock().unwrap() = None;
    }

    pub fn enabled(&self) -> bool {
        self.server.lock().unwrap().is_some()
    }

    /// 本机证书指纹（SHA-256，64 位十六进制）；未开启时为 None。
    pub fn fingerprint(&self) -> Option<String> {
        self.fingerprint.lock().unwrap().clone()
    }

    pub fn server_config(&self) -> Option<Arc<rustls::ServerConfig>> {
        self.server.lock().unwrap().clone()
    }
}

fn fingerprint_hex(cert: &CertificateDer<'_>) -> String {
    format!("{:x}", Sha256::digest(cert.as_ref()))
}

/// 读取已有证书；不存在或已损坏时重新生成（指纹会变，对端下次连接时按新指纹校验）。
fn load_or_create(dir: &Path) -> std::result::Result<(CertificateDer<'static>, PrivatePkcs8KeyDer<'static>), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("创建配置目录失败: {e}"))?;
    let cert_path = dir.join(CERT_FILE);
    let key_path = dir.join(KEY_FILE);
    if let (Ok(cert), Ok(key)) = (std::fs::read(&cert_path), std::fs::read(&key_path)) {
        let cert = CertificateDer::from(cert);
        let key = PrivatePkcs8KeyDer::from(key);
        if server_config(cert.clone(), key.clone_key()).is_ok() {
            return Ok((cert, key));
        }
    }
    let generated = rcgen::generate_simple_self_signed(vec!["lanmate".into()])
        .map_err(|e| format!("生成证书失败: {e}"))?;
    let cert = generated.cert.der().to_vec();
    let key = generated.key_pair.serialize_der();
    std::fs::write(&cert_path, &cert).map_err(|e| format!("保存证书失败: {e}"))?;
    std::fs::write(&key_path, &key).map_err(|e| format!("保存私钥失败: {e}"))?;
    Ok((CertificateDer::from(cert), PrivatePkcs8KeyDer::from(key)))
}

// ring 足够局域网内的加密传输，且在各个平台都不需要额外的编译依赖
#[allow(deprecated)]
fn ring_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn server_config(
    cert: CertificateDer<'static>,
    key: PrivatePkcs8KeyDer<'static>,
) -> std::result::Result<rustls::ServerConfig, String> {
    rustls::ServerConfig::builder_with_provider(ring_provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(vec![cert], key.into())
        .map_err(|e| e.to_string())
}

/// 入站连接是否以 TLS 握手开头（只看第一个字节，不消耗数据）。
pub fn starts_with_tls_hello(stream: &TcpStream) -> bool {
    let mut first = [0u8; 1];
    matches!(stream.peek(&mut first), Ok(1) if first[0] == TLS_HANDSHAKE_BYTE)
}

/// 服务端：把一条已接入的 TCP 连接按 TLS 处理。
pub fn accept_server(stream: TcpStream, config: Arc<rustls::ServerConfig>) -> Result<BoxIo> {
    let conn = rustls::ServerConnection::new(config).map_err(|e| LanError::Other(format!("TLS 初始化失败: {e}")))?;
    Ok(Box::new(rustls::StreamOwned::new(conn, stream)))
}

/// 客户端：连接对端并校验其证书指纹。
/// `fingerprint` 是对端随身份公布的 SHA-256 指纹；不一致时握手失败。
pub fn connect_client(stream: TcpStream, fingerprint: &str) -> Result<BoxIo> {
    let verifier = Arc::new(FingerprintVerifier {
        expected: fingerprint.trim().to_ascii_lowercase(),
        provider: ring_provider(),
    });
    let config = rustls::ClientConfig::builder_with_provider(ring_provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| LanError::Other(format!("TLS 配置失败: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    // 证书里没有主机名，身份由指纹校验，这里的服务名只是握手占位
    let name = ServerName::try_from("lanmate".to_string())
        .map_err(|e| LanError::Other(format!("TLS 服务名无效: {e}")))?;
    let conn = rustls::ClientConnection::new(Arc::new(config), name)
        .map_err(|e| LanError::Other(format!("TLS 初始化失败: {e}")))?;
    Ok(Box::new(rustls::StreamOwned::new(conn, stream)))
}

/// 按指纹校验服务端证书：指纹一致才通过，不看证书链、有效期和主机名。
#[derive(Debug)]
struct FingerprintVerifier {
    expected: String,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl rustls::client::danger::ServerCertVerifier for FingerprintVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        if fingerprint_hex(end_entity) == self.expected {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::ApplicationVerificationFailure,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;

    fn echo_server(state: Arc<TlsState>) -> SocketAddr {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let Ok((stream, _)) = listener.accept() else { return };
            let Ok(mut s) = accept_server(stream, state.server_config().unwrap()) else { return };
            let mut buf = [0u8; 5];
            // 对端指纹不符或用明文连接时握手会失败，属正常情况
            if s.read_exact(&mut buf).is_ok() {
                let _ = s.write_all(&buf);
            }
        });
        addr
    }

    #[test]
    fn enable_is_stable_and_fingerprint_is_sha256_hex() {
        let dir = std::env::temp_dir().join(format!("lanmate-tls-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let state = TlsState::new();
        assert!(!state.enabled());

        state.enable(&dir).unwrap();
        let fp1 = state.fingerprint().unwrap();
        assert_eq!(fp1.len(), 64, "SHA-256 指纹是 64 位十六进制");
        assert!(fp1.chars().all(|c| c.is_ascii_hexdigit()));

        // 再次开启读取同一张证书，指纹不变
        let state2 = TlsState::new();
        state2.enable(&dir).unwrap();
        assert_eq!(state2.fingerprint().unwrap(), fp1);

        // 证书文件损坏时重新生成（指纹改变），不报错
        std::fs::write(dir.join(CERT_FILE), b"broken").unwrap();
        let state3 = TlsState::new();
        state3.enable(&dir).unwrap();
        assert_ne!(state3.fingerprint().unwrap(), fp1);

        state3.disable();
        assert!(!state3.enabled());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn client_connects_only_with_matching_fingerprint() {
        let dir = std::env::temp_dir().join(format!("lanmate-tls-test2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let state = Arc::new(TlsState::new());
        state.enable(&dir).unwrap();
        let fp = state.fingerprint().unwrap();

        // 指纹正确：收发正常
        let addr = echo_server(state.clone());
        let mut client = connect_client(TcpStream::connect(addr).unwrap(), &fp).unwrap();
        client.write_all(b"hello").unwrap();
        let mut echo = [0u8; 5];
        client.read_exact(&mut echo).unwrap();
        assert_eq!(&echo, b"hello");

        // 指纹不符：握手失败（TLS 握手在首次读写时进行），连接不可用
        let wrong = "0".repeat(64);
        let addr = echo_server(state.clone());
        let mut client = connect_client(TcpStream::connect(addr).unwrap(), &wrong).unwrap();
        let _ = client.write_all(b"hello");
        assert!(client.read_exact(&mut echo).is_err(), "指纹不符时不应建立可用连接");

        // 明文连接打到 TLS 服务端：服务端握手失败，但不会影响其它连接
        let addr = echo_server(state.clone());
        TcpStream::connect(addr).unwrap().write_all(b"plain").unwrap();

        let _ = std::fs::remove_dir_all(&dir);
    }
}
