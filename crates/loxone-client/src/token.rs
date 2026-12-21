//! Loxone token authentication via WS + RSA/AES command encryption

use crate::error::{Result, bail};
use futures_util::{SinkExt, StreamExt};
use hmac::{Hmac, KeyInit, Mac};
use rand::Rng as _;
use rsa::{Pkcs1v15Encrypt, RsaPublicKey, pkcs8::DecodePublicKey};
use sha1::Sha1 as Sha1Digest;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

use crate::client::LOXONE_EPOCH_SECS;
use crate::connection::Connection;
use crate::ws::LoxWsClient;

const TOKEN_EXPIRY_MARGIN_SECS: u64 = 300;
const WS_TIMEOUT_SECS: u64 = 5;
/// A Miniserver with many tokens takes its time to find one: 13 s on firmware
/// 17.3 with 3.8 MB of them. It seemed to restart now and then when loxli hung up
/// meanwhile.
const LOGIN_TIMEOUT_SECS: u64 = 60;
const HTTP_TIMEOUT_SECS: u64 = 10;
/// gettoken permission: 4 = long-lived "app" token (2 = short-lived web token).
const TOKEN_PERMISSION_APP: u8 = 4;
const TOKEN_CLIENT_INFO: &str = "lox-cli";

type HmacSha1 = Hmac<Sha1Digest>;
type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TokenStore {
    pub token: String,
    pub key: String,
    pub valid_until: u64,
}

/// Tokens that could not be stored, by host and user. Without them, a
/// long-running process with a read-only config directory would request a
/// token for every session, and the Miniserver keeps each for weeks.
static UNSTORED: Mutex<BTreeMap<(String, String), TokenStore>> = Mutex::new(BTreeMap::new());

fn unstored() -> std::sync::MutexGuard<'static, BTreeMap<(String, String), TokenStore>> {
    UNSTORED.lock().unwrap_or_else(|e| e.into_inner())
}

fn account(conn: &Connection) -> (String, String) {
    (conn.host.clone(), conn.user.clone())
}

/// The token for the next session: this process's own, else the stored one.
fn known_token(conn: &Connection) -> Option<TokenStore> {
    unstored()
        .get(&account(conn))
        .cloned()
        .or_else(|| TokenStore::load_for(conn))
        .filter(TokenStore::is_valid)
}

/// Keep a token for the next session: stored, else in memory.
fn keep_token(conn: &Connection, ts: &TokenStore) {
    let stored = conn.token_path.is_some() && ts.save_for(conn).is_ok();
    let mut unstored = unstored();
    if stored {
        unstored.remove(&account(conn));
    } else {
        unstored.insert(account(conn), ts.clone());
    }
}

impl TokenStore {
    /// The stored token of `conn` (`conn.token_path`), if any.
    pub fn load_for(conn: &Connection) -> Option<Self> {
        Self::load(conn.token_path.as_deref()?)
    }
    /// Store the token as `conn.token_path`; without one, nothing is stored.
    pub fn save_for(&self, conn: &Connection) -> Result<()> {
        match &conn.token_path {
            Some(path) => self.save(path),
            None => Ok(()),
        }
    }
    pub fn load(path: &std::path::Path) -> Option<Self> {
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }
    /// Write the token to `path` (mode 0600 on Unix), creating its directory.
    pub fn save(&self, path: &std::path::Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            crate::private_file::create_dir_all(parent)?;
        }
        // The token grants Miniserver access for weeks: keep it owner-only.
        let json = serde_json::to_string_pretty(self)?;
        Ok(crate::private_file::write(path, json.as_bytes())?)
    }
    pub fn is_valid(&self) -> bool {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        self.valid_until > now + TOKEN_EXPIRY_MARGIN_SECS
    }
}

/// A token hashed with HMAC-SHA256 and a key of `getkey`. The key a token
/// came with is not such a key: the Miniserver refuses a hash made with it.
/// [`check_token`], [`refresh_token`] and [`kill_token`] send the token
/// itself, encrypted.
pub fn hash_token(token: &str, key: &str) -> String {
    let key_bytes = hex::decode(key).unwrap_or_default();
    if key_bytes.is_empty() {
        // Fallback: use token directly if key is not hex
        return token.to_string();
    }
    let mut mac = HmacSha256::new_from_slice(&key_bytes).unwrap();
    mac.update(token.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

/// The Miniserver WebSocket stream type used by the auth handshake.
pub type WsStream =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Hash algorithm the Miniserver uses for a user, as reported by `getkey2`.
/// SHA-256 since firmware 10.4; older firmware (and a missing field) is SHA-1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashAlg {
    Sha1,
    Sha256,
}

impl HashAlg {
    fn from_loxone(s: Option<&str>) -> Self {
        match s {
            Some(a) if a.eq_ignore_ascii_case("SHA256") => Self::Sha256,
            _ => Self::Sha1,
        }
    }

    fn digest_upper_hex(self, data: &[u8]) -> String {
        match self {
            Self::Sha1 => hex::encode_upper(Sha1Digest::digest(data)),
            Self::Sha256 => hex::encode_upper(Sha256::digest(data)),
        }
    }

    fn hmac_hex(self, key: &[u8], data: &[u8]) -> String {
        // HMAC accepts keys of any length, so new_from_slice cannot fail.
        match self {
            Self::Sha1 => {
                let mut mac = HmacSha1::new_from_slice(key).expect("HMAC key");
                mac.update(data);
                hex::encode(mac.finalize().into_bytes())
            }
            Self::Sha256 => {
                let mut mac = HmacSha256::new_from_slice(key).expect("HMAC key");
                mac.update(data);
                hex::encode(mac.finalize().into_bytes())
            }
        }
    }
}

/// One-time key material returned by `jdev/sys/getkey2/{user}`.
struct UserSalt {
    key: Vec<u8>,
    salt: String,
    alg: HashAlg,
}

impl UserSalt {
    fn parse(v: &serde_json::Value) -> Result<Self> {
        let key_hex = v.get("key").and_then(|k| k.as_str()).unwrap_or("");
        Ok(Self {
            key: hex::decode(key_hex).map_err(|e| crate::error::err!("getkey2 key: {}", e))?,
            salt: v
                .get("salt")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string(),
            alg: HashAlg::from_loxone(v.get("hashAlg").and_then(|a| a.as_str())),
        })
    }

    /// `UPPER(alg(password + ":" + salt))`, the form in which the Miniserver
    /// keeps a password. The salt is used as the raw hex string (not hex-decoded).
    fn password_hash(&self, password: &str) -> String {
        self.alg
            .digest_upper_hex(format!("{}:{}", password, self.salt).as_bytes())
    }
}

/// Credential hash for `gettoken`:
/// `HMAC-alg(key, user + ":" + UPPER(alg(password + ":" + salt)))`, hex.
fn credential_hash(user: &str, pass: &str, s: &UserSalt) -> String {
    let pw_hash = s.password_hash(pass);
    s.alg
        .hmac_hex(&s.key, format!("{}:{}", user, pw_hash).as_bytes())
}

/// Hash of a new password for `updateuserpwdh`, from the answer to
/// `jdev/sys/getkey2/{user}`, or of a new visualization password for
/// `updateuservisupwdh`, from `jdev/sys/getvisusalt/{user}` (reference
/// `usermanagement-1700`, *hashing*).
///
/// Whoever has the hash can log in with it: keep it out of logs, like the
/// password. An answer without a salt or with an algorithm this crate does
/// not know is an error, because the Miniserver would store a password that
/// nobody can log in with.
pub fn password_hash(password: &str, answer: &serde_json::Value) -> Result<String> {
    if let Some(alg) = answer.get("hashAlg").and_then(|a| a.as_str())
        && !["SHA1", "SHA256"]
            .iter()
            .any(|a| a.eq_ignore_ascii_case(alg))
    {
        bail!("the Miniserver hashes passwords with {alg}, which is not supported");
    }
    let s = UserSalt::parse(answer)?;
    if s.salt.is_empty() {
        bail!("the Miniserver answered without a salt for the password");
    }
    Ok(s.password_hash(password))
}

/// Hash for a secured command (`jdev/sps/ios/{hash}/{uuid}/{cmd}`) from the
/// answer to `jdev/sys/getvisusalt/{user}` and the user's visualization
/// password: `HMAC-alg(key, UPPER(alg(visuPw + ":" + salt)))`, hex. The key
/// is single-use, so every secured command needs a fresh `getvisusalt`.
pub fn visu_hash(visu_password: &str, getvisusalt: &serde_json::Value) -> Result<String> {
    let s = UserSalt::parse(getvisusalt)?;
    if s.key.is_empty() {
        crate::error::bail!("getvisusalt answered without a key");
    }
    let pw_hash = s.password_hash(visu_password);
    Ok(s.alg.hmac_hex(&s.key, pw_hash.as_bytes()))
}

/// Fetch the Miniserver's RSA public key over HTTP (not available on the WS).
async fn fetch_public_key(conn: &Connection) -> Result<RsaPublicKey> {
    let conn2 = conn.clone();
    let pem: String = tokio::task::spawn_blocking(move || -> Result<String> {
        let client = reqwest::blocking::Client::builder()
            .user_agent(crate::client::USER_AGENT)
            .timeout(Duration::from_secs(HTTP_TIMEOUT_SECS))
            .danger_accept_invalid_certs(!conn2.verify_ssl)
            .build()?;
        let resp: serde_json::Value = client
            .get(conn2.url("/jdev/sys/getPublicKey"))
            .basic_auth(&conn2.user, Some(&conn2.pass))
            .send()?
            .error_for_status()?
            .json()?;
        Ok(resp
            .pointer("/LL/value")
            .and_then(|v| v.as_str())
            .ok_or_else(|| crate::error::err!("no public key"))?
            .to_string())
    })
    .await
    .map_err(|e| crate::error::err!("public key task: {}", e))??;
    parse_public_key(&pem)
}

/// Loxone returns SubjectPublicKeyInfo mis-labeled as "CERTIFICATE" without
/// line breaks: strip headers, rewrap base64 at 64 chars, relabel as PUBLIC KEY.
fn parse_public_key(pem_in: &str) -> Result<RsaPublicKey> {
    let b64: String = pem_in
        .replace("-----BEGIN CERTIFICATE-----", "")
        .replace("-----END CERTIFICATE-----", "")
        .replace("-----BEGIN PUBLIC KEY-----", "")
        .replace("-----END PUBLIC KEY-----", "")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let mut pem = String::from("-----BEGIN PUBLIC KEY-----\n");
    for chunk in b64.as_bytes().chunks(64) {
        pem.push_str(std::str::from_utf8(chunk).unwrap_or(""));
        pem.push('\n');
    }
    pem.push_str("-----END PUBLIC KEY-----");
    RsaPublicKey::from_public_key_pem(&pem).map_err(|e| crate::error::err!("RSA parse: {}", e))
}

/// The AES-256 key of a WebSocket session, for encrypted commands.
struct SessionKey {
    key: [u8; 32],
    iv: [u8; 16],
    /// The salt of the last encrypted command, which the next one names.
    salt: std::sync::Mutex<Option<String>>,
}

impl SessionKey {
    /// `cmd` as an encrypted command. The answer comes in plain text. The
    /// first command of a session brings a salt, every later one the last
    /// salt and a new one; the Miniserver answers 401 to a second `salt/`.
    fn command(&self, cmd: &str) -> String {
        let mut salt = [0u8; 8];
        rand::rng().fill_bytes(&mut salt);
        let salt = hex::encode(salt);
        let text = match self.salt.lock().unwrap().replace(salt.clone()) {
            None => format!("salt/{salt}/{cmd}"),
            Some(last) => format!("nextSalt/{last}/{salt}/{cmd}"),
        };
        let cipher = self.encrypt(&text);
        let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, cipher);
        let b64 = b64
            .replace('+', "%2B")
            .replace('/', "%2F")
            .replace('=', "%3D");
        format!("jdev/sys/enc/{b64}")
    }

    /// AES-256-CBC. The text ends with at least one zero byte.
    fn encrypt(&self, text: &str) -> Vec<u8> {
        use aes::cipher::{Array, BlockCipherEncrypt, KeyInit};
        let cipher = aes::Aes256::new(&Array::from(self.key));
        let mut data = text.as_bytes().to_vec();
        data.resize((data.len() / 16 + 1) * 16, 0);
        let mut last = self.iv;
        for block in data.as_chunks_mut::<16>().0 {
            for (b, l) in block.iter_mut().zip(last) {
                *b ^= l;
            }
            cipher.encrypt_block(block.into());
            last = *block;
        }
        data
    }
}

/// Send a random AES-256 session key (RSA-PKCS1v15 encrypted) via `keyexchange`.
async fn key_exchange(ws: &mut WsStream, pub_key: &RsaPublicKey) -> Result<SessionKey> {
    let mut aes_key = [0u8; 32];
    let mut aes_iv = [0u8; 16];
    rand::rng().fill_bytes(&mut aes_key);
    rand::rng().fill_bytes(&mut aes_iv);
    // Loxone expects key:iv as HEX strings (not base64)
    let key_info = format!("{}:{}", hex::encode(aes_key), hex::encode(aes_iv));
    let enc = pub_key
        .encrypt(
            &mut rsa::rand_core::OsRng,
            Pkcs1v15Encrypt,
            key_info.as_bytes(),
        )
        .map_err(|e| crate::error::err!("RSA encrypt: {}", e))?;
    let encrypted_b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &enc);
    ws.send(Message::text(format!(
        "jdev/sys/keyexchange/{}",
        encrypted_b64
    )))
    .await?;
    ws_read_value(ws, "keyexchange").await?;
    Ok(SessionKey {
        key: aes_key,
        iv: aes_iv,
        salt: Default::default(),
    })
}

async fn get_user_salt(ws: &mut WsStream, user: &str) -> Result<UserSalt> {
    ws.send(Message::text(format!("jdev/sys/getkey2/{}", user)))
        .await?;
    UserSalt::parse(&ws_read_value(ws, "getkey2").await?)
}

/// Convert a Miniserver `validUntil` (seconds since 2009-01-01) to unix seconds.
fn loxone_to_unix(valid_until: u64) -> u64 {
    if valid_until > 1_500_000_000 {
        valid_until
    } else {
        LOXONE_EPOCH_SECS.saturating_add(valid_until)
    }
}

/// Who asks for a token. The Miniserver lists tokens by client, so the same
/// token file is always the same client; without one, each process is its own.
fn client_uuid(conn: &Connection) -> String {
    let mut bytes = [0; 16];
    let Some(path) = &conn.token_path else {
        rand::rng().fill_bytes(&mut bytes);
        return loxone_uuid(&bytes);
    };
    let host = std::fs::read_to_string("/etc/hostname").unwrap_or_default();
    let id = format!("{host}\n{}\n{}\n{}", path.display(), conn.host, conn.user);
    bytes.copy_from_slice(&Sha256::digest(id.as_bytes())[..16]);
    loxone_uuid(&bytes)
}

/// Loxone writes a UUID without its last dash.
fn loxone_uuid(bytes: &[u8; 16]) -> String {
    let h = hex::encode(bytes);
    format!("{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..])
}

/// Request a new long-lived (permission 4, "app") token with the password.
/// On success the WS session is authenticated as well.
///
/// A JSON Web Token, as firmware 10.2 and later has it.
async fn request_token(
    ws: &mut WsStream,
    session: &SessionKey,
    conn: &Connection,
) -> Result<TokenStore> {
    match ask_for_token(ws, session, conn, "getjwt").await? {
        WsReply::Ok(val) => token_of(&val),
        WsReply::Rejected { code, msg } if code == "401" => bail!("{msg}"),
        WsReply::Rejected { .. } => match ask_for_token(ws, session, conn, "gettoken").await? {
            WsReply::Ok(val) => token_of(&val),
            WsReply::Rejected { msg, .. } => bail!("{msg}"),
        },
    }
}

async fn ask_for_token(
    ws: &mut WsStream,
    session: &SessionKey,
    conn: &Connection,
    command: &str,
) -> Result<WsReply> {
    let salt = get_user_salt(ws, &conn.user).await?;
    let sig = credential_hash(&conn.user, &conn.pass, &salt);
    let client_uuid = client_uuid(conn);
    let cmd = format!(
        "jdev/sys/{command}/{sig}/{}/{TOKEN_PERMISSION_APP}/{client_uuid}/{TOKEN_CLIENT_INFO}",
        conn.user
    );
    ws.send(Message::text(session.command(&cmd))).await?;
    ws_reply_within(ws, command, LOGIN_TIMEOUT_SECS).await
}

fn token_of(val: &serde_json::Value) -> Result<TokenStore> {
    let token = val
        .get("token")
        .and_then(|t| t.as_str())
        .ok_or_else(|| crate::error::err!("the Miniserver sent no token"))?;
    Ok(TokenStore {
        token: token.to_string(),
        key: val
            .get("key")
            .and_then(|k| k.as_str())
            .unwrap_or("")
            .to_string(),
        valid_until: loxone_to_unix(val.get("validUntil").and_then(|v| v.as_u64()).unwrap_or(0)),
    })
}

/// Authenticate the WS session with an existing token (`authwithtoken`).
/// Returns the token with its refreshed expiry, or `None` if the Miniserver
/// rejected it (revoked, expired, other user).
async fn auth_with_token(
    ws: &mut WsStream,
    session: &SessionKey,
    conn: &Connection,
    ts: &TokenStore,
) -> Result<Option<TokenStore>> {
    // The token itself, encrypted (since firmware 11.2)
    let cmd = format!("authwithtoken/{}/{}", ts.token, conn.user);
    ws.send(Message::text(session.command(&cmd))).await?;
    match ws_reply_within(ws, "authwithtoken", LOGIN_TIMEOUT_SECS).await? {
        WsReply::Ok(val) => {
            let mut ts = ts.clone();
            if let Some(until) = val.get("validUntil").and_then(|v| v.as_u64()) {
                ts.valid_until = loxone_to_unix(until);
            }
            Ok(Some(ts))
        }
        WsReply::Rejected { .. } => Ok(None),
    }
}

/// Set while the stored token is one the Miniserver rejected, so reconnect
/// loops (TUI, `otel serve`) don't repeat a failing login. Cleared when a new
/// token is stored.
static TOKEN_REUSE_REJECTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Whether a stored token was rejected earlier in this process (see
/// [`authenticate_ws`]); later sessions then skip straight to `gettoken`.
pub fn token_reuse_rejected() -> bool {
    TOKEN_REUSE_REJECTED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Authenticate a freshly opened WS session.
///
/// Reuses the stored token via `authwithtoken` when it is still valid, and
/// only requests a new token (and stores it) otherwise — so repeated stream
/// sessions don't pile up long-lived tokens on the Miniserver.
pub async fn authenticate_ws(ws: &mut WsStream, conn: &Connection) -> Result<()> {
    let pub_key = fetch_public_key(conn).await?;
    let session = key_exchange(ws, &pub_key).await?;

    use std::sync::atomic::Ordering;
    if !TOKEN_REUSE_REJECTED.load(Ordering::Relaxed)
        && let Some(ts) = known_token(conn)
    {
        match auth_with_token(ws, &session, conn, &ts).await {
            Ok(Some(refreshed)) => {
                keep_token(conn, &refreshed);
                return Ok(());
            }
            Ok(None) => {
                TOKEN_REUSE_REJECTED.store(true, Ordering::Relaxed);
                if crate::client::verbose() >= 1 {
                    eprintln!("Miniserver rejected the stored token, requesting a new one");
                }
            }
            // The socket is likely unusable; the caller reconnects and, with
            // the flag set, goes straight to gettoken.
            Err(e) => {
                TOKEN_REUSE_REJECTED.store(true, Ordering::Relaxed);
                return Err(e);
            }
        }
    }

    let ts = request_token(ws, &session, conn).await?;
    // With the new token stored, the next session can reuse a token again.
    keep_token(conn, &ts);
    TOKEN_REUSE_REJECTED.store(false, Ordering::Relaxed);
    Ok(())
}

pub async fn acquire_token(conn: &Connection) -> Result<TokenStore> {
    // getkey2 and gettoken on the same connection: the key is the session's
    let (mut ws, session) = open_session(conn).await?;
    let ts = request_token(&mut ws, &session, conn).await?;
    ts.save_for(conn)?;
    Ok(ts)
}

/// A new WebSocket connection and its key for encrypted commands. Nobody is
/// logged in on it yet.
async fn open_session(conn: &Connection) -> Result<(WsStream, SessionKey)> {
    // 1. Fetch RSA public key via HTTP
    let pub_key = fetch_public_key(conn).await?;

    // 2. WS connect (retry up to 3 times)
    let ws_client = LoxWsClient::new(conn.clone());
    let mut ws = None;
    for attempt in 0..3 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(200 * (1 << attempt))).await;
        }
        match ws_client.connect_raw().await {
            Ok((stream, _)) => {
                ws = Some(stream);
                break;
            }
            Err(e) if attempt == 2 => return Err(e),
            Err(_) => continue,
        }
    }
    let mut ws = ws.ok_or_else(|| crate::error::err!("WS connect failed after retries"))?;

    // 3. Key exchange
    let session = key_exchange(&mut ws, &pub_key).await?;
    Ok((ws, session))
}

/// What the Miniserver says about a token (`checktoken`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenCheck {
    /// It accepts the token: until when (unix seconds), if the answer says.
    Valid(Option<u64>),
    /// It refuses the token, with this response code.
    Refused(String),
}

/// A token command (`checktoken`, `refreshjwt`, `killtoken`) on a new
/// WebSocket connection, logged in with the token: the Miniserver answers 400
/// to any other command before a login. The command carries the token itself,
/// encrypted, as firmware 11.2 and later takes it (reference
/// `communicating-1700`, *Tokens*). A token the login refuses is a rejected
/// reply; `None` when the Miniserver closes the connection on the command.
async fn token_command(
    conn: &Connection,
    ts: &TokenStore,
    command: &str,
) -> Result<Option<WsReply>> {
    let (mut ws, session) = open_session(conn).await?;
    let login = format!("authwithtoken/{}/{}", ts.token, conn.user);
    ws.send(Message::text(session.command(&login))).await?;
    let mut reply = Some(ws_reply_within(&mut ws, "authwithtoken", LOGIN_TIMEOUT_SECS).await?);
    if matches!(reply, Some(WsReply::Ok(_))) {
        let cmd = format!("jdev/sys/{command}/{}/{}", ts.token, conn.user);
        ws.send(Message::text(session.command(&cmd))).await?;
        reply = ws_reply_or_close(&mut ws, command, LOGIN_TIMEOUT_SECS).await?;
    }
    ws.close(None).await.ok();
    Ok(reply)
}

/// The answer to a token command that the Miniserver has to answer.
async fn token_answer(conn: &Connection, ts: &TokenStore, command: &str) -> Result<WsReply> {
    match token_command(conn, ts, command).await? {
        Some(reply) => Ok(reply),
        None => bail!("The Miniserver closed the connection during {}", command),
    }
}

/// Ask the Miniserver whether it still accepts `ts`. The token stays as it is.
pub async fn check_token(conn: &Connection, ts: &TokenStore) -> Result<TokenCheck> {
    Ok(match token_answer(conn, ts, "checktoken").await? {
        WsReply::Ok(val) => TokenCheck::Valid(
            val.get("validUntil")
                .and_then(|v| v.as_u64())
                .map(loxone_to_unix),
        ),
        WsReply::Rejected { code, .. } => TokenCheck::Refused(code),
    })
}

/// Extend the life of `ts` (`refreshjwt`). The Miniserver answers with a new
/// token, which replaces `ts` in the token file.
pub async fn refresh_token(conn: &Connection, ts: &TokenStore) -> Result<TokenStore> {
    let val = match token_answer(conn, ts, "refreshjwt").await? {
        WsReply::Ok(val) => val,
        WsReply::Rejected { msg, .. } => return Err(crate::Error::Protocol(msg)),
    };
    let new = refreshed(ts, &val);
    keep_token(conn, &new);
    Ok(new)
}

/// `ts` with what the answer to a refresh changes: the token, its key and
/// its end.
fn refreshed(ts: &TokenStore, val: &serde_json::Value) -> TokenStore {
    let text = |name: &str| val.get(name).and_then(|v| v.as_str()).map(str::to_string);
    TokenStore {
        token: text("token").unwrap_or_else(|| ts.token.clone()),
        key: text("key").unwrap_or_else(|| ts.key.clone()),
        valid_until: val
            .get("validUntil")
            .and_then(|v| v.as_u64())
            .map_or(ts.valid_until, loxone_to_unix),
    }
}

/// Revoke `ts` on the Miniserver (`killtoken`). The token file stays.
///
/// Firmware 17.3 does not answer: it closes the connection, which the token
/// logged in. A closed connection alone proves nothing, so the token then
/// counts as revoked only once a new login with it is refused.
pub async fn kill_token(conn: &Connection, ts: &TokenStore) -> Result<()> {
    match token_command(conn, ts, "killtoken").await? {
        Some(WsReply::Ok(_)) => {}
        Some(WsReply::Rejected { msg, .. }) => return Err(crate::Error::Protocol(msg)),
        None => match check_token(conn, ts).await? {
            TokenCheck::Refused(code) if code == "401" => {}
            TokenCheck::Refused(code) => bail!(
                "The Miniserver closed the connection during killtoken, and the check of the \
                 token answered {code}"
            ),
            TokenCheck::Valid(_) => bail!(
                "The Miniserver closed the connection during killtoken and still accepts the token"
            ),
        },
    }
    unstored().remove(&account(conn));
    Ok(())
}

enum WsReply {
    Ok(serde_json::Value),
    /// Another response code than 200, and the answer as an error text.
    Rejected {
        code: String,
        msg: String,
    },
}

/// Read WS messages until a command response (`LL.Code`) arrives. Binary
/// frames and code-less text are skipped.
async fn ws_reply(ws: &mut WsStream, label: &str) -> Result<WsReply> {
    ws_reply_within(ws, label, WS_TIMEOUT_SECS).await
}

async fn ws_reply_within(ws: &mut WsStream, label: &str, secs: u64) -> Result<WsReply> {
    match ws_reply_or_close(ws, label, secs).await? {
        Some(reply) => Ok(reply),
        None => bail!("The Miniserver closed the connection during {}", label),
    }
}

/// [`ws_reply_within`]; `None` when the Miniserver closes the connection
/// instead of answering.
async fn ws_reply_or_close(ws: &mut WsStream, label: &str, secs: u64) -> Result<Option<WsReply>> {
    for _ in 0..10 {
        match tokio::time::timeout(Duration::from_secs(secs), ws.next()).await {
            Ok(Some(Ok(Message::Text(t)))) => {
                let v: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
                let code = v
                    .pointer("/LL/Code")
                    .or_else(|| v.pointer("/LL/code"))
                    .and_then(|c| {
                        c.as_str()
                            .map(|s| s.to_string())
                            .or_else(|| c.as_i64().map(|n| n.to_string()))
                    })
                    .unwrap_or_else(|| "0".to_string());
                if code == "200" {
                    let val = v
                        .pointer("/LL/value")
                        .cloned()
                        .unwrap_or(serde_json::Value::Null);
                    // Some firmware returns object values as a JSON string
                    if let Some(s) = val.as_str()
                        && let Ok(obj @ serde_json::Value::Object(_)) = serde_json::from_str(s)
                    {
                        return Ok(Some(WsReply::Ok(obj)));
                    }
                    return Ok(Some(WsReply::Ok(val)));
                }
                if code != "0" {
                    let msg = format!("{} failed ({}): {}", label, code, t);
                    return Ok(Some(WsReply::Rejected { code, msg }));
                }
            }
            Ok(Some(Ok(Message::Close(_)))) | Ok(None) => return Ok(None),
            // Binary headers, pings and pongs are not the answer
            Ok(Some(Ok(_))) => continue,
            Ok(Some(Err(e))) => bail!("WS error during {}: {}", label, e),
            Err(_) => bail!("WS timeout during {}", label),
        }
    }
    bail!("{}: no response after 10 messages", label)
}

/// Like [`ws_reply`], but a non-200 response is an error.
async fn ws_read_value(ws: &mut WsStream, label: &str) -> Result<serde_json::Value> {
    match ws_reply(ws, label).await? {
        WsReply::Ok(v) => Ok(v),
        WsReply::Rejected { msg, .. } => Err(crate::Error::Protocol(msg)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_that_cannot_be_stored_is_reused() {
        let dir = tempfile::tempdir().unwrap();
        // a file where the directory should be
        let file = dir.path().join("config");
        std::fs::write(&file, "").unwrap();
        let mut conn = Connection::new("http://read-only", "u", "p");
        conn.token_path = Some(file.join("token.json"));
        keep_token(&conn, &make_store(u64::MAX / 2));
        assert_eq!(known_token(&conn).unwrap().token, "test_token");
        let other = Connection::new("http://read-only", "other", "p");
        assert!(known_token(&other).is_none());

        // once it can be stored, the file counts
        conn.token_path = Some(dir.path().join("token.json"));
        keep_token(&conn, &make_store(u64::MAX / 2));
        assert!(unstored().get(&account(&conn)).is_none());
        assert!(known_token(&conn).is_some());

        conn.token_path = None;
        keep_token(&conn, &make_store(0));
        assert!(known_token(&conn).is_none(), "expired");
    }

    #[test]
    fn commands_are_encrypted_as_the_miniserver_reads_them() {
        use aes::cipher::{Array, BlockCipherDecrypt, KeyInit};
        let s = SessionKey {
            key: [7; 32],
            iv: [9; 16],
            salt: Default::default(),
        };
        let decrypt = |cipher: &[u8]| {
            assert_eq!(cipher.len() % 16, 0);
            let aes = aes::Aes256::new(&Array::from(s.key));
            let mut last = s.iv.to_vec();
            let mut plain = Vec::new();
            for block in cipher.chunks(16) {
                let mut b = Array::try_from(block).unwrap();
                aes.decrypt_block(&mut b);
                plain.extend(b.iter().zip(&last).map(|(b, l)| b ^ l));
                last = block.to_vec();
            }
            let plain = String::from_utf8(plain).unwrap();
            assert!(plain.ends_with('\0'));
            plain.trim_end_matches('\0').to_string()
        };
        // also a text that fills its last block
        for text in ["jdev/sys/getjwt/x", "0123456789abcdef", ""] {
            assert_eq!(decrypt(&s.encrypt(text)), text);
        }
        // what a command carries: the first a salt, a later one the last salt too
        let sent = |cmd: String| {
            let b64 = cmd
                .strip_prefix("jdev/sys/enc/")
                .unwrap()
                .replace("%2B", "+")
                .replace("%2F", "/")
                .replace("%3D", "=");
            let cipher =
                base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64).unwrap();
            decrypt(&cipher)
        };
        let s = SessionKey {
            salt: Default::default(),
            ..s
        };
        let first = sent(s.command("authwithtoken/t/u"));
        let salt = first
            .strip_prefix("salt/")
            .and_then(|f| f.strip_suffix("/authwithtoken/t/u"))
            .expect(&first);
        assert_eq!(salt.len(), 16);
        let second = sent(s.command("jdev/sys/checktoken/t/u"));
        let rest = second
            .strip_prefix(&format!("nextSalt/{salt}/"))
            .expect(&second);
        let (next, cmd) = rest.split_once('/').unwrap();
        assert_ne!(next, salt);
        assert_eq!(cmd, "jdev/sys/checktoken/t/u");
        let third = sent(s.command("x"));
        assert!(third.starts_with(&format!("nextSalt/{next}/")), "{third}");
        let cmd = s.command("x");
        let sent = cmd.strip_prefix("jdev/sys/enc/").unwrap();
        assert!(!sent.contains(['/', '+', '=']), "{sent}");
        assert_ne!(cmd, s.command("x"), "salted");
    }

    /// AES-256-CBC, NIST SP 800-38A F.2.5, first block
    #[test]
    fn encryption_is_aes_256_cbc() {
        let key = "603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4";
        let mut s = SessionKey {
            key: [0; 32],
            iv: std::array::from_fn(|i| i as u8),
            salt: Default::default(),
        };
        hex::decode_to_slice(key, &mut s.key).unwrap();
        // the standard's plain text is not text, so feed it through the IV
        let plain = hex::decode("6bc1bee22e409f96e93d7e117393172a").unwrap();
        for (iv, p) in s.iv.iter_mut().zip(plain) {
            *iv ^= p ^ b'a';
        }
        assert_eq!(
            hex::encode(&s.encrypt("aaaaaaaaaaaaaaaa")[..16]),
            "f58c4c04d6e5f1ba779eabfb5f7bfbd6"
        );
    }

    #[test]
    fn a_token_file_is_always_the_same_client() {
        let mut conn = Connection::new("http://ms", "u", "p");
        assert_ne!(client_uuid(&conn), client_uuid(&conn));
        conn.token_path = Some("/home/u/.lox/token.json".into());
        assert_eq!(client_uuid(&conn), client_uuid(&conn));
        let other = Connection::new("http://ms", "other", "p");
        assert_ne!(client_uuid(&conn), client_uuid(&other));
    }

    #[test]
    fn a_refresh_brings_a_new_token_and_end() {
        let old = make_store(1);
        // an answer without a key keeps the stored one
        let val =
            serde_json::json!({"token": "new", "validUntil": 600_000_000, "unsecurePass": false});
        let new = refreshed(&old, &val);
        assert_eq!(new.token, "new");
        assert_eq!(new.key, old.key);
        assert_eq!(new.valid_until, LOXONE_EPOCH_SECS + 600_000_000);
        // an answer with the end alone keeps the token
        let new = refreshed(&old, &serde_json::json!({"validUntil": 600_000_000}));
        assert_eq!(new.token, old.token);
    }

    fn make_store(valid_until: u64) -> TokenStore {
        TokenStore {
            token: "test_token".into(),
            key: "test_key".into(),
            valid_until,
        }
    }

    #[test]
    fn test_token_store_valid() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        // Valid until 1 hour from now (well past the 300s margin)
        let ts = make_store(now + 3600);
        assert!(ts.is_valid());
    }

    #[test]
    fn test_token_store_expired() {
        let ts = make_store(0);
        assert!(!ts.is_valid());
    }

    #[test]
    fn test_hash_token() {
        // Known HMAC-SHA256 test
        let key_hex = hex::encode(b"test-key-1234567890abcdef");
        let hash = hash_token("my-token", &key_hex);
        // Just verify it produces a 64-char hex string (256 bits)
        assert_eq!(hash.len(), 64);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_hash_token_empty_key_fallback() {
        // Non-hex key should fall back to returning the token
        let hash = hash_token("my-token", "not-hex!");
        assert_eq!(hash, "my-token");
    }

    #[test]
    fn test_token_store_expiring_soon() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        // Expires in 100s — within the 300s margin
        let ts = make_store(now + 100);
        assert!(!ts.is_valid());
    }

    fn salt(alg: HashAlg) -> UserSalt {
        UserSalt {
            key: hex::decode("41434538393542463839453337453135").unwrap(),
            salt: "31323334".into(),
            alg,
        }
    }

    // Expected values computed independently with Python's hmac/hashlib.
    #[test]
    fn test_credential_hash_sha256() {
        assert_eq!(
            credential_hash("admin", "secret", &salt(HashAlg::Sha256)),
            "ca4a7059de6e82fab652bda644ba05a4fef7014faead6387707b5c57e6bf9a81"
        );
    }

    #[test]
    fn test_credential_hash_sha1_uses_hmac_sha1() {
        assert_eq!(
            credential_hash("admin", "secret", &salt(HashAlg::Sha1)),
            "bc7e6d3a8d20d7b7ff377f5669d491537f690613"
        );
    }

    // Synthetic password, key and salt; expected values computed independently
    // with Python: hmac.new(bytes.fromhex(key),
    //   hashlib.new(alg, f"{pw}:{salt}".encode()).hexdigest().upper().encode(), alg)
    #[test]
    fn test_visu_hash_sha256() {
        let salt = serde_json::json!({
            "key": "0123456789abcdef0123456789abcdef",
            "salt": "73616c7479",
            "hashAlg": "SHA256",
        });
        assert_eq!(
            visu_hash("correct horse", &salt).unwrap(),
            "14bcf905db0aba629be845ec52001f25b98c2f1a689cca7248f35bbc0d22a6e4"
        );
    }

    #[test]
    fn test_visu_hash_sha1_when_the_alg_is_missing() {
        let salt = serde_json::json!({
            "key": "0123456789abcdef0123456789abcdef",
            "salt": "73616c7479",
        });
        assert_eq!(
            visu_hash("correct horse", &salt).unwrap(),
            "0cb2e603662c7396945b45b13da96feec20fc3cc"
        );
    }

    #[test]
    fn test_visu_hash_needs_a_key() {
        assert!(visu_hash("pw", &serde_json::json!({"salt": "00"})).is_err());
        assert!(visu_hash("pw", &serde_json::json!({"key": "zz", "salt": "00"})).is_err());
    }

    // Expected values computed independently with coreutils:
    // printf 'correct horse:73616c7479' | sha256sum (sha1sum), upper case.
    #[test]
    fn a_new_password_is_hashed_with_the_users_salt() {
        let answer = |alg: Option<&str>| {
            let mut v = serde_json::json!({"key": "0123456789abcdef", "salt": "73616c7479"});
            if let Some(alg) = alg {
                v["hashAlg"] = alg.into();
            }
            v
        };
        let sha256 = "6D98AA401FF6A816BA397496E172F873B97A788B08967D43F45058B2B7E01866";
        let sha1 = "A8C8786491492D127B2063AFDFECD270A6852A98";
        let hash = |alg| password_hash("correct horse", &answer(alg));
        assert_eq!(hash(Some("SHA256")).unwrap(), sha256);
        assert_eq!(hash(Some("SHA1")).unwrap(), sha1);
        assert_eq!(hash(None).unwrap(), sha1);
    }

    #[test]
    fn a_password_is_not_hashed_on_a_guess() {
        let no_salt = serde_json::json!({"key": "00", "salt": "", "hashAlg": "SHA256"});
        let e = password_hash("correct horse", &no_salt).unwrap_err();
        assert!(e.to_string().contains("without a salt"), "{e}");
        let unknown = serde_json::json!({"key": "00", "salt": "ab", "hashAlg": "SHA512"});
        let e = password_hash("correct horse", &unknown).unwrap_err();
        assert!(e.to_string().contains("SHA512"), "{e}");
        assert!(!e.to_string().contains("correct horse"));
    }

    #[test]
    fn test_user_salt_parse() {
        let v = serde_json::json!({"key": "4142", "salt": "abcd", "hashAlg": "SHA256"});
        let s = UserSalt::parse(&v).unwrap();
        assert_eq!(s.key, b"AB");
        assert_eq!(s.salt, "abcd");
        assert_eq!(s.alg, HashAlg::Sha256);
        // Old firmware omits hashAlg: SHA-1
        let old = UserSalt::parse(&serde_json::json!({"key": "4142", "salt": "abcd"})).unwrap();
        assert_eq!(old.alg, HashAlg::Sha1);
        assert!(UserSalt::parse(&serde_json::json!({"key": "zz"})).is_err());
    }

    #[test]
    fn test_loxone_to_unix() {
        assert_eq!(loxone_to_unix(100), LOXONE_EPOCH_SECS + 100);
        assert_eq!(loxone_to_unix(1_700_000_000), 1_700_000_000);
    }

    #[cfg(unix)]
    #[test]
    fn test_token_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token.json");
        std::fs::write(&path, "{}").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        make_store(1).save(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let back: TokenStore =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(back.token, "test_token");
    }
}
