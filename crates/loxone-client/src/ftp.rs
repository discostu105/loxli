//! FTP access to the Miniserver: the program files of `/prog`, the custom
//! changes, and with [`FileSession`] the whole file system, read-only.
//!
//! FTP sends the password and the files in plain text.

use crate::error::{Context, Error, Result, bail};
use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;
use suppaftp::{FtpError, FtpStream, Status};

use crate::connection::Connection;

const RETRY_DELAYS_MS: [u64; 3] = [200, 400, 800];

/// Where and how patiently to connect.
struct Server {
    host: String,
    port: u16,
    /// Limit for opening the control and the data connection.
    connect_timeout: Duration,
    /// Limit for one read or write: a Miniserver that stops answering in the
    /// middle of a transfer ends the command instead of blocking it forever.
    io_timeout: Duration,
}

impl Server {
    fn of(conn: &Connection) -> Self {
        Server {
            host: ftp_host(conn),
            port: 21,
            connect_timeout: Duration::from_secs(10),
            io_timeout: Duration::from_secs(30),
        }
    }

    /// Connect and log in.
    fn open(&self, conn: &Connection) -> Result<FtpStream> {
        // A line break would start a second FTP command.
        if conn.user.contains(['\r', '\n']) || conn.pass.contains(['\r', '\n']) {
            bail!("The user name and password must not contain line breaks");
        }
        let unreachable = || {
            format!(
                "Could not connect to {}:{}. Check that FTP is enabled on the Miniserver.",
                self.host, self.port
            )
        };
        let addrs = (self.host.as_str(), self.port)
            .to_socket_addrs()
            .with_context(unreachable)?;
        // The timeouts are set before the first read, so a server that
        // accepts and then says nothing cannot block the welcome either.
        let mut last = None;
        let mut ftp = None;
        for addr in addrs {
            let connected = TcpStream::connect_timeout(&addr, self.connect_timeout)
                .and_then(|stream| set_timeouts(&stream, self.io_timeout).map(|()| stream))
                .map_err(FtpError::ConnectionError)
                .and_then(FtpStream::connect_with_stream);
            match connected {
                Ok(stream) => {
                    ftp = Some(stream);
                    break;
                }
                Err(e) => last = Some(e),
            }
        }
        let ftp = match (ftp, last) {
            (Some(ftp), _) => ftp,
            (None, Some(e)) => return Err(e).with_context(unreachable),
            (None, None) => bail!("{}", unreachable()),
        };
        let (connect_timeout, io_timeout) = (self.connect_timeout, self.io_timeout);
        let mut ftp = ftp.passive_stream_builder(move |addr| {
            let data = TcpStream::connect_timeout(&addr, connect_timeout)
                .map_err(FtpError::ConnectionError)?;
            set_timeouts(&data, io_timeout).map_err(FtpError::ConnectionError)?;
            Ok(data)
        });
        ftp.login(conn.user.as_str(), conn.pass.as_str())
            .context("FTP login failed. Check your admin credentials.")?;
        Ok(ftp)
    }
}

fn set_timeouts(stream: &TcpStream, timeout: Duration) -> std::io::Result<()> {
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))
}

/// The FTP answer under any context, if `e` is one.
fn ftp_status(e: &Error) -> Option<Status> {
    match e {
        Error::Ftp(FtpError::UnexpectedResponse(r)) => Some(r.status),
        Error::Context { source, .. } => ftp_status(source),
        _ => None,
    }
}

/// Retry an FTP operation up to 3 times with exponential backoff. A rejected
/// login is not retried: the same credentials fail again, and repeated
/// failures can lock the user out.
fn ftp_with_retry<T, F>(f: F) -> Result<T>
where
    F: Fn() -> Result<T>,
{
    let mut last_err = None;
    for (attempt, delay) in std::iter::once(&0u64)
        .chain(RETRY_DELAYS_MS.iter())
        .enumerate()
    {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(*delay));
        }
        match f() {
            Ok(val) => return Ok(val),
            Err(e) if ftp_status(&e) == Some(Status::NotLoggedIn) => return Err(e),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.expect("retry loop must execute at least once"))
}

/// A file name the Miniserver gave or the user typed, as one path segment.
fn check_file_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
        || name == "."
        || name == ".."
    {
        bail!("'{}' is not a file name", name.escape_debug());
    }
    Ok(())
}

/// A program file of `/prog`, by its name `sps_<version>_<timestamp>`:
///
/// - `.zip`: a program ZIP, as Loxone Config and an upload leave it.
/// - `.LoxCC`: the program the Miniserver saved on its own, a bare LoxCC blob
///   with no ZIP around it. A new firmware saves the program this way on its
///   first start, and runs that file from then on.
#[derive(Debug, Clone)]
pub struct BackupInfo {
    pub filename: String,
    pub version: u32,
    pub timestamp: String, // "20260308182256"
    pub size: u64,
}

impl BackupInfo {
    /// Whether the Miniserver saved this file on its own: a bare LoxCC blob,
    /// not a program ZIP.
    pub fn saved_by_miniserver(&self) -> bool {
        self.filename.ends_with(SAVED_SUFFIX)
    }

    /// Format the timestamp as "YYYY-MM-DD HH:MM:SS"
    pub fn formatted_date(&self) -> String {
        if self.timestamp.len() >= 14 {
            format!(
                "{}-{}-{} {}:{}:{}",
                &self.timestamp[0..4],
                &self.timestamp[4..6],
                &self.timestamp[6..8],
                &self.timestamp[8..10],
                &self.timestamp[10..12],
                &self.timestamp[12..14],
            )
        } else {
            self.timestamp.clone()
        }
    }
}

/// The suffix of a program file the Miniserver saved on its own.
const SAVED_SUFFIX: &str = ".LoxCC";

/// Parse a program file name like "sps_194_20260308182256.zip" or
/// "sps_288_20261215223723.LoxCC".
pub fn parse_backup_name(name: &str, size: u64) -> Option<BackupInfo> {
    let stem = name
        .strip_suffix(".zip")
        .or_else(|| name.strip_suffix(SAVED_SUFFIX))?;
    let parts: Vec<&str> = stem.splitn(3, '_').collect();
    if parts.len() != 3 || parts[0] != "sps" {
        return None;
    }
    let version = parts[1].parse::<u32>().ok()?;
    let timestamp = parts[2].to_string();
    if timestamp.len() < 14 || !timestamp.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(BackupInfo {
        filename: name.to_string(),
        version,
        timestamp,
        size,
    })
}

/// Connect to the Miniserver FTP and list the program files in /prog/,
/// newest first: the program ZIPs and the files the Miniserver saved on its
/// own (see [`BackupInfo`]). The first is the program the Miniserver runs.
pub fn list_backups(conn: &Connection) -> Result<Vec<BackupInfo>> {
    list_backups_on(&Server::of(conn), conn)
}

fn list_backups_on(server: &Server, conn: &Connection) -> Result<Vec<BackupInfo>> {
    let listing = ftp_with_retry(|| {
        let mut ftp = server.open(conn)?;
        // A directory that does not exist (550) holds no backups; any other
        // failure must not read as "no backups".
        let listing = match ftp.list(Some("/prog")) {
            Ok(listing) => listing,
            Err(FtpError::UnexpectedResponse(r)) if r.status == Status::FileUnavailable => {
                Vec::new()
            }
            Err(e) => return Err(e).context("Failed to list /prog"),
        };
        ftp.quit().ok();
        Ok(listing)
    })?;

    let mut backups = Vec::new();
    for line in &listing {
        // FTP LIST output: parse last token as filename, size from fields
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 4 {
            continue;
        }
        let name = fields.last().unwrap();
        // Size is typically field index 4 in Unix-style listing
        let size = fields
            .get(4)
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        if let Some(info) = parse_backup_name(name, size) {
            backups.push(info);
        }
    }
    // Sort by timestamp descending (newest first)
    backups.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    Ok(backups)
}

/// Download a program file of /prog: a ZIP, or a bare LoxCC blob when the
/// Miniserver saved it on its own.
pub fn download_backup(conn: &Connection, filename: &str) -> Result<Vec<u8>> {
    download_backup_on(&Server::of(conn), conn, filename)
}

fn download_backup_on(server: &Server, conn: &Connection, filename: &str) -> Result<Vec<u8>> {
    check_file_name(filename)?;
    let path = format!("/prog/{}", filename);
    ftp_with_retry(|| {
        let mut ftp = server.open(conn)?;
        ftp.transfer_type(suppaftp::types::FileType::Binary)
            .context("Failed to set binary transfer mode")?;
        let cursor = ftp
            .retr_as_buffer(&path)
            .with_context(|| format!("Failed to download {}", path))?;
        ftp.quit().ok();
        Ok(cursor.into_inner())
    })
}

/// The file name the Miniserver loads as its new config on start (it logs
/// `Loading sps_new.zip`). Loxone Connection uploads under this name too; a
/// backup re-uploaded under its own name is not loaded.
pub const CONFIG_UPLOAD_NAME: &str = "sps_new.zip";

/// Upload a config ZIP as `/prog/sps_new.zip`, the config the Miniserver
/// starts from after its next reboot.
pub fn upload_config(conn: &Connection, data: &[u8]) -> Result<()> {
    upload_config_on(&Server::of(conn), conn, data)
}

fn upload_config_on(server: &Server, conn: &Connection, data: &[u8]) -> Result<()> {
    let path = format!("/prog/{}", CONFIG_UPLOAD_NAME);
    ftp_with_retry(|| {
        let mut ftp = server.open(conn)?;
        ftp.transfer_type(suppaftp::types::FileType::Binary)
            .context("Failed to set binary transfer mode")?;
        let mut reader = std::io::Cursor::new(data);
        ftp.put_file(&path, &mut reader)
            .with_context(|| format!("Failed to upload {}", path))?;
        ftp.quit().ok();
        Ok(())
    })
}

/// Where the Miniserver keeps its custom changes, one `<UUID>.LoxCC` per
/// object (see `custom_changes`).
pub const CUSTOM_CHANGES_DIR: &str = "/sys/custom";

/// Download every `*.LoxCC` in /sys/custom: file name and bytes. A directory
/// that does not exist (FTP 550) holds none.
pub fn download_custom_changes(conn: &Connection) -> Result<Vec<(String, Vec<u8>)>> {
    download_custom_changes_on(&Server::of(conn), conn)
}

fn download_custom_changes_on(
    server: &Server,
    conn: &Connection,
) -> Result<Vec<(String, Vec<u8>)>> {
    ftp_with_retry(|| {
        let mut ftp = server.open(conn)?;
        let names = match ftp.nlst(Some(CUSTOM_CHANGES_DIR)) {
            Ok(names) => names,
            Err(FtpError::UnexpectedResponse(r)) if r.status == Status::FileUnavailable => {
                Vec::new()
            }
            Err(e) => {
                return Err(e).with_context(|| format!("Failed to list {}", CUSTOM_CHANGES_DIR));
            }
        };
        ftp.transfer_type(suppaftp::types::FileType::Binary)
            .context("Failed to set binary transfer mode")?;
        let mut files = Vec::new();
        for name in names {
            let name = name.rsplit('/').next().unwrap_or(&name).to_string();
            if !name.to_ascii_lowercase().ends_with(".loxcc") || check_file_name(&name).is_err() {
                continue;
            }
            let path = format!("{}/{}", CUSTOM_CHANGES_DIR, name);
            let data = ftp
                .retr_as_buffer(&path)
                .with_context(|| format!("Failed to download {}", path))?
                .into_inner();
            files.push((name, data));
        }
        ftp.quit().ok();
        Ok(files)
    })
}

/// What a directory entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Directory,
    /// A link, a device or another special file.
    Other,
}

/// One entry of a directory on the Miniserver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteEntry {
    /// The name as [`FileSession`] takes it back. For people, and as a local
    /// file name, use [`readable_name`].
    pub name: String,
    pub kind: EntryKind,
    pub size: u64,
}

/// What came of asking for a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirRead {
    /// Everything in the directory, without `.` and `..`.
    Entries(Vec<RemoteEntry>),
    /// The Miniserver refused the listing or gave up on it, with its answer.
    /// The session goes on.
    Refused(String),
}

/// What came of asking for a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileRead {
    /// The Miniserver sent the file and confirmed the transfer.
    Content(Vec<u8>),
    /// The Miniserver refused the file or gave up on it, with its answer.
    /// The session goes on.
    Refused(String),
}

/// One FTP session that lists directories and reads files, one after the
/// other. It never writes.
///
/// An error from [`list`](Self::list) or [`read`](Self::read) is one of the
/// connection, or a listing that cannot be read.
pub struct FileSession {
    ftp: FtpStream,
}

impl FileSession {
    pub fn open(conn: &Connection) -> Result<Self> {
        Self::open_on(&Server::of(conn), conn)
    }

    fn open_on(server: &Server, conn: &Connection) -> Result<Self> {
        ftp_with_retry(|| {
            let mut ftp = server.open(conn)?;
            ftp.set_encoding(RawNames);
            ftp.transfer_type(suppaftp::types::FileType::Binary)
                .context("Failed to set binary transfer mode")?;
            Ok(FileSession { ftp })
        })
    }

    /// List `dir`. A line that cannot be read is an error, so that no file
    /// goes missing unnoticed.
    pub fn list(&mut self, dir: &str) -> Result<DirRead> {
        let failed = || format!("Failed to list {}", readable_name(dir));
        let lines = match self.ftp.list(Some(dir)) {
            Ok(lines) => lines,
            Err(e) => return refusal(e).map(DirRead::Refused).with_context(failed),
        };
        let mut entries = Vec::new();
        for line in &lines {
            entries.extend(parse_list_line(line).with_context(failed)?);
        }
        Ok(DirRead::Entries(entries))
    }

    /// Read the file at `path`. `on_bytes` gets the size of each piece as it
    /// arrives.
    pub fn read(&mut self, path: &str, on_bytes: &mut dyn FnMut(usize)) -> Result<FileRead> {
        let read = self.ftp.retr(path, |stream| {
            let mut content = Vec::new();
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                match stream.read(&mut buf) {
                    Ok(0) => return Ok(content),
                    Ok(n) => {
                        content.extend_from_slice(&buf[..n]);
                        on_bytes(n);
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(e) => return Err(FtpError::ConnectionError(e)),
                }
            }
        });
        match read {
            Ok(content) => Ok(FileRead::Content(content)),
            Err(e) => refusal(e)
                .map(FileRead::Refused)
                .with_context(|| format!("Failed to download {}", readable_name(path))),
        }
    }

    /// Log out.
    pub fn close(mut self) {
        self.ftp.quit().ok();
    }
}

/// The answer of a Miniserver that said no to one request, in one line, e.g.
/// `550 No such file`. Anything that ends the session is an error.
fn refusal(e: FtpError) -> Result<String, FtpError> {
    match e {
        FtpError::UnexpectedResponse(r)
            if !matches!(r.status, Status::NotAvailable | Status::NotLoggedIn) =>
        {
            Ok(String::from_utf8_lossy(&r.body)
                .split(char::is_control)
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" "))
        }
        // How a read that ran into the socket's timeout ends, on Unix and on
        // Windows. The system's own words for it do not say what happened.
        FtpError::ConnectionError(e)
            if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
        {
            let silent = std::io::Error::new(ErrorKind::TimedOut, "no more data from the server");
            Err(FtpError::ConnectionError(silent))
        }
        e => Err(e),
    }
}

/// A line of an FTP listing, `-rw-r--r-- 1 0 0 1111 Jan 01 00:00 name`.
/// `None` for lines that name no entry: `total 12`, `.` and `..`. An error
/// quotes the line. A Gen 2 with firmware 17.3 sends only lines like this one.
fn parse_list_line(line: &str) -> Result<Option<RemoteEntry>> {
    let cannot_read = || format!("Cannot read the line '{}'", line.escape_debug());
    let mut rest = line.trim_start();
    if rest.is_empty() || rest.starts_with("total ") {
        return Ok(None);
    }
    // The name is all that follows the eighth field, spaces included.
    let mut fields = [""; 8];
    for field in &mut fields {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        *field = &rest[..end];
        rest = rest[end..].trim_start();
    }
    let [mode, _, _, _, size, month, ..] = fields;
    let (Ok(size), false, true) = (
        size.parse::<u64>(),
        rest.is_empty(),
        month.starts_with(|c: char| c.is_ascii_alphabetic()),
    ) else {
        bail!("{}", cannot_read());
    };
    let kind = match mode.chars().next() {
        Some('-') => EntryKind::File,
        Some('d') => EntryKind::Directory,
        _ => EntryKind::Other,
    };
    // a link: `name -> target`
    if mode.starts_with('l') {
        rest = rest.split(" -> ").next().unwrap_or(rest);
    }
    if rest == "." || rest == ".." {
        return Ok(None);
    }
    if check_file_name(rest).is_err() {
        bail!("{}", cannot_read());
    }
    Ok(Some(RemoteEntry {
        name: rest.to_string(),
        kind,
        size,
    }))
}

/// File names as the Miniserver sends them. Mostly that is UTF-8. A byte that
/// is not becomes a private-use character, and that character the same byte
/// again, so a file is asked for under exactly the name it was listed with.
#[derive(Debug)]
struct RawNames;

/// Byte `b` (0x80 to 0xff) that is not UTF-8 is the character `RAW_BYTES + b`.
const RAW_BYTES: u32 = 0xf700;

fn raw_byte(c: char) -> Option<u8> {
    let b = u8::try_from(u32::from(c).checked_sub(RAW_BYTES)?).ok()?;
    (b >= 0x80).then_some(b)
}

impl suppaftp::Encoding for RawNames {
    fn decode(&self, bytes: &[u8]) -> String {
        let mut text = String::with_capacity(bytes.len());
        for chunk in bytes.utf8_chunks() {
            text.push_str(chunk.valid());
            text.extend(
                chunk
                    .invalid()
                    .iter()
                    .filter_map(|b| char::from_u32(RAW_BYTES + u32::from(*b))),
            );
        }
        text
    }

    fn encode(&self, text: &str) -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(text.len());
        for c in text.chars() {
            match raw_byte(c) {
                Some(b) => bytes.push(b),
                None => bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
            }
        }
        Ok(bytes)
    }
}

/// A name or path of a [`FileSession`] for people and local files: bytes that
/// are not UTF-8 are read as Latin-1. Those that are control characters there
/// are written as `%96`, so the name is safe to print.
pub fn readable_name(name: &str) -> String {
    let mut readable = String::with_capacity(name.len());
    for c in name.chars() {
        match raw_byte(c) {
            Some(b) if char::from(b).is_control() => readable.push_str(&format!("%{b:02X}")),
            Some(b) => readable.push(char::from(b)),
            None => readable.push(c),
        }
    }
    readable
}

/// Extract the FTP hostname from config (strip scheme, port, path).
fn ftp_host(conn: &Connection) -> String {
    let rest = conn
        .host
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let authority = rest.split('/').next().unwrap_or(rest);
    // An IPv6 literal: `[fe80::1]:8443`
    if let Some(inner) = authority.strip_prefix('[')
        && let Some((address, _)) = inner.split_once(']')
    {
        return address.to_string();
    }
    authority.split(':').next().unwrap_or(authority).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_backup_name_valid() {
        let info = parse_backup_name("sps_194_20260308182256.zip", 252416).unwrap();
        assert_eq!(info.version, 194);
        assert_eq!(info.timestamp, "20260308182256");
        assert_eq!(info.size, 252416);
        assert_eq!(info.formatted_date(), "2026-03-08 18:22:56");
    }

    #[test]
    fn test_parse_backup_name_invalid() {
        assert!(parse_backup_name("random.zip", 0).is_none());
        assert!(parse_backup_name("sps_abc_20260308.zip", 0).is_none());
        assert!(parse_backup_name("sps_194_short.zip", 0).is_none());
        assert!(parse_backup_name("sps_194_20260308182256.tar", 0).is_none());
        // other files of /prog
        assert!(parse_backup_name("Emergency.LoxCC", 0).is_none());
        assert!(parse_backup_name("sps_new.zip", 0).is_none());
    }

    #[test]
    fn a_program_the_miniserver_saved_is_a_program_file_too() {
        let info = parse_backup_name("sps_0288_20261215223723.LoxCC", 204686).unwrap();
        assert_eq!(info.version, 288);
        assert_eq!(info.formatted_date(), "2026-12-15 22:37:23");
        assert!(info.saved_by_miniserver());
        let zip = parse_backup_name("sps_0283_20261215214646.zip", 301445).unwrap();
        assert!(!zip.saved_by_miniserver());
    }

    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Clone, Copy)]
    enum Fake {
        /// Lists three program files and serves `sps_2_20260102000000.zip`.
        Serves,
        RejectsLogin,
        /// Logs in, then answers LIST with an error.
        CannotList,
        /// Accepts the connection and never says a word.
        Silent,
        /// Lists and serves these files.
        Files(&'static Files),
    }

    /// What each listing gets, and each request for a file, one after the
    /// other. Paths are bytes, as FTP sends them.
    struct Files {
        listings: Vec<(&'static [u8], Answer)>,
        answers: std::sync::Mutex<Vec<(&'static [u8], Answer)>>,
    }

    #[derive(Clone)]
    enum Answer {
        Sends(Vec<u8>),
        /// Sends this much, then answers with an error.
        GivesUpAfter(Vec<u8>),
        /// Sends this much, then drops the data and the control connection.
        HangsUpAfter(Vec<u8>),
        /// Sends this much, then nothing for longer than a client waits.
        StallsAfter(Vec<u8>),
    }

    fn files(
        listings: Vec<(&'static [u8], Answer)>,
        answers: Vec<(&'static [u8], Answer)>,
    ) -> Fake {
        Fake::Files(Box::leak(Box::new(Files {
            listings,
            answers: std::sync::Mutex::new(answers),
        })))
    }

    impl Files {
        /// Serves LIST and RETR; `None` hangs up.
        fn serve(
            &self,
            verb: &str,
            path: &[u8],
            control: &mut TcpStream,
            data: TcpListener,
        ) -> std::io::Result<Option<()>> {
            let answer = if verb == "LIST" {
                let listing = self.listings.iter().find(|(dir, _)| *dir == path);
                listing.map(|(_, answer)| answer.clone())
            } else {
                let mut answers = self.answers.lock().unwrap();
                let next = answers.iter().position(|(file, _)| *file == path);
                next.map(|i| answers.remove(i).1)
            };
            let Some(answer) = answer else {
                control.write_all(b"550 No such file or directory\r\n")?;
                return Ok(Some(()));
            };
            control.write_all(b"150 here it comes\r\n")?;
            let (mut stream, _) = data.accept()?;
            let (Answer::Sends(bytes)
            | Answer::GivesUpAfter(bytes)
            | Answer::HangsUpAfter(bytes)
            | Answer::StallsAfter(bytes)) = &answer;
            stream.write_all(bytes)?;
            if matches!(answer, Answer::StallsAfter(_)) {
                std::thread::sleep(Duration::from_secs(2));
            }
            drop(stream);
            match answer {
                Answer::Sends(_) => control.write_all(b"226 done\r\n")?,
                Answer::GivesUpAfter(_) => control.write_all(b"451 read error\r\n")?,
                Answer::HangsUpAfter(_) | Answer::StallsAfter(_) => return Ok(None),
            }
            Ok(Some(()))
        }
    }

    const LISTING: &str = "-rw-r--r-- 1 0 0 1111 Jan 01 00:00 sps_1_20260101000000.zip\r\n\
                           -rw-r--r-- 1 0 0 2222 Jan 02 00:00 sps_2_20260102000000.zip\r\n\
                           -rw-r--r-- 1 0 0 1500 Jan 01 12:00 sps_1_20260101120000.LoxCC\r\n\
                           -rw-r--r-- 1 0 0 800 Jan 01 00:00 Emergency.LoxCC\r\n\
                           -rw-r--r-- 1 0 0 9 Jan 02 00:00 notes.txt\r\n";

    /// What a client uploaded with STOR, as (path, bytes).
    static UPLOADS: std::sync::Mutex<Vec<(String, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

    /// A small FTP server on localhost; returns its port and a login counter.
    fn fake_ftp(fake: Fake) -> (Server, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let logins = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&logins);
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for control in listener.incoming().flatten() {
                if matches!(fake, Fake::Silent) {
                    held.push(control);
                    continue;
                }
                let _ = serve_session(control, fake, &counter);
            }
        });
        let server = Server {
            host: "127.0.0.1".into(),
            port,
            connect_timeout: Duration::from_secs(5),
            io_timeout: Duration::from_millis(300),
        };
        (server, logins)
    }

    fn serve_session(
        mut control: TcpStream,
        fake: Fake,
        logins: &AtomicUsize,
    ) -> std::io::Result<()> {
        let mut lines = BufReader::new(control.try_clone()?).split(b'\n');
        control.write_all(b"220 ready\r\n")?;
        let mut data: Option<TcpListener> = None;
        while let Some(Ok(line)) = lines.next() {
            let line = line.strip_suffix(b"\r").unwrap_or(&line);
            let raw_arg = line.splitn(2, |b| *b == b' ').nth(1).unwrap_or_default();
            let line = String::from_utf8_lossy(line);
            let (verb, arg) = line.split_once(' ').unwrap_or((&line, ""));
            match verb {
                "LIST" | "RETR" if matches!(fake, Fake::Files(_)) => {
                    let Fake::Files(files) = fake else {
                        unreachable!()
                    };
                    let data = data.take().expect("PASV first");
                    if files.serve(verb, raw_arg, &mut control, data)?.is_none() {
                        break;
                    }
                }
                "USER" => control.write_all(b"331 password please\r\n")?,
                "PASS" => {
                    logins.fetch_add(1, Ordering::SeqCst);
                    if matches!(fake, Fake::RejectsLogin) {
                        control.write_all(b"530 Login incorrect\r\n")?;
                    } else {
                        control.write_all(b"230 logged in\r\n")?;
                    }
                }
                "TYPE" => control.write_all(b"200 ok\r\n")?,
                "PASV" => {
                    let listener = TcpListener::bind("127.0.0.1:0")?;
                    let p = listener.local_addr()?.port();
                    data = Some(listener);
                    let reply = format!(
                        "227 Entering Passive Mode (127,0,0,1,{},{})\r\n",
                        p >> 8,
                        p & 255
                    );
                    control.write_all(reply.as_bytes())?;
                }
                "LIST" | "NLST" | "RETR" => {
                    let missing = verb == "NLST" && arg != CUSTOM_CHANGES_DIR;
                    if matches!(fake, Fake::CannotList) {
                        control.write_all(b"451 local error\r\n")?;
                        continue;
                    }
                    if missing {
                        control.write_all(b"550 no such directory\r\n")?;
                        continue;
                    }
                    control.write_all(b"150 here it comes\r\n")?;
                    let (mut stream, _) = data.take().expect("PASV first").accept()?;
                    let body: Vec<u8> = match verb {
                        "LIST" => LISTING.into(),
                        "NLST" => b"/sys/custom/1a2b.LoxCC\r\n/sys/custom/notes.txt\r\n".to_vec(),
                        _ => format!("bytes of {arg}").into_bytes(),
                    };
                    stream.write_all(&body)?;
                    drop(stream);
                    control.write_all(b"226 done\r\n")?;
                }
                "STOR" => {
                    control.write_all(b"150 send it\r\n")?;
                    let (mut stream, _) = data.take().expect("PASV first").accept()?;
                    let mut bytes = Vec::new();
                    std::io::Read::read_to_end(&mut stream, &mut bytes)?;
                    UPLOADS.lock().unwrap().push((arg.to_string(), bytes));
                    control.write_all(b"226 stored\r\n")?;
                }
                "QUIT" => {
                    control.write_all(b"221 bye\r\n")?;
                    break;
                }
                _ => control.write_all(b"502 not implemented\r\n")?,
            }
        }
        Ok(())
    }

    fn user() -> Connection {
        Connection::new("http://127.0.0.1", "admin", "secret")
    }

    #[test]
    fn lists_the_backups_newest_first_and_downloads_one() {
        let (server, logins) = fake_ftp(Fake::Serves);
        let backups = list_backups_on(&server, &user()).unwrap();
        let names: Vec<_> = backups.iter().map(|b| b.filename.as_str()).collect();
        assert_eq!(
            names,
            [
                "sps_2_20260102000000.zip",
                "sps_1_20260101120000.LoxCC",
                "sps_1_20260101000000.zip"
            ]
        );
        assert!(backups[1].saved_by_miniserver());
        assert_eq!(backups[0].size, 2222);
        let zip = download_backup_on(&server, &user(), names[0]).unwrap();
        assert_eq!(zip, b"bytes of /prog/sps_2_20260102000000.zip");
        assert_eq!(logins.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn uploads_the_config_under_the_name_the_miniserver_loads() {
        let (server, _) = fake_ftp(Fake::Serves);
        let zip = vec![0x50, 0x4b, 0x03, 0x04, 0xff, 0x00, 0x0d, 0x0a];
        upload_config_on(&server, &user(), &zip).unwrap();
        let uploads = UPLOADS.lock().unwrap();
        assert_eq!(*uploads, [("/prog/sps_new.zip".to_string(), zip)]);
    }

    #[test]
    fn downloads_the_custom_changes_and_skips_other_files() {
        let (server, _) = fake_ftp(Fake::Serves);
        let files = download_custom_changes_on(&server, &user()).unwrap();
        assert_eq!(
            files,
            [(
                "1a2b.LoxCC".to_string(),
                b"bytes of /sys/custom/1a2b.LoxCC".to_vec()
            )]
        );
    }

    #[test]
    fn a_rejected_login_is_not_tried_again() {
        let (server, logins) = fake_ftp(Fake::RejectsLogin);
        let err = list_backups_on(&server, &user()).unwrap_err();
        assert_eq!(ftp_status(&err), Some(Status::NotLoggedIn));
        assert!(err.to_string().contains("FTP login failed"), "{err}");
        assert_eq!(logins.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_failed_listing_is_an_error_not_an_empty_list() {
        let (server, logins) = fake_ftp(Fake::CannotList);
        let err = list_backups_on(&server, &user()).unwrap_err();
        assert!(err.to_string().contains("Failed to list /prog"), "{err}");
        // Other failures are still retried.
        assert_eq!(logins.load(Ordering::SeqCst), 1 + RETRY_DELAYS_MS.len());
    }

    #[test]
    fn a_server_that_never_answers_does_not_block() {
        let (server, _) = fake_ftp(Fake::Silent);
        let started = std::time::Instant::now();
        assert!(server.open(&user()).is_err());
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
    }

    fn entry(name: &str, kind: EntryKind, size: u64) -> RemoteEntry {
        RemoteEntry {
            name: name.into(),
            kind,
            size,
        }
    }

    fn session(fake: Fake) -> FileSession {
        FileSession::open_on(&fake_ftp(fake).0, &user()).unwrap()
    }

    fn read(session: &mut FileSession, path: &str) -> Result<FileRead> {
        session.read(path, &mut |_| {})
    }

    #[test]
    fn a_session_lists_directories_and_reads_files_on_one_login() {
        let root = "total 3\r\n\
                    drwxr-xr-x 2 0 0 0 Jan 01 00:00 .\r\n\
                    drwxr-xr-x 2 0 0 0 Jan 01 00:00 ..\r\n\
                    drwxr-xr-x 2 0 0 0 Jan 01 2025 my files\r\n\
                    lrwxrwxrwx 1 0 0 9 Jan 01 00:00 current -> /prog/one\r\n";
        let inner = "-rw-r--r-- 1 0 0 5 Jan 01 00:00 Küche  Süd.txt\r\n";
        let (server, logins) = fake_ftp(files(
            vec![
                (b"/", Answer::Sends(root.into())),
                (b"/my files", Answer::Sends(inner.into())),
            ],
            vec![(
                "/my files/Küche  Süd.txt".as_bytes(),
                Answer::Sends(b"hello".to_vec()),
            )],
        ));
        let mut ftp = FileSession::open_on(&server, &user()).unwrap();
        assert_eq!(
            ftp.list("/").unwrap(),
            DirRead::Entries(vec![
                entry("my files", EntryKind::Directory, 0),
                entry("current", EntryKind::Other, 9),
            ])
        );
        assert_eq!(
            ftp.list("/my files").unwrap(),
            DirRead::Entries(vec![entry("Küche  Süd.txt", EntryKind::File, 5)])
        );
        let mut seen = 0;
        let content = ftp
            .read("/my files/Küche  Süd.txt", &mut |n| seen += n)
            .unwrap();
        assert_eq!(content, FileRead::Content(b"hello".to_vec()));
        assert_eq!(seen, 5);
        ftp.close();
        assert_eq!(logins.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_name_that_is_not_utf8_is_asked_for_byte_by_byte() {
        let mut ftp = session(files(
            vec![(
                b"/",
                Answer::Sends(b"-rw-r--r-- 1 0 0 2 Jan 01 00:00 K\xfcche.txt\r\n".to_vec()),
            )],
            vec![(b"/K\xfcche.txt", Answer::Sends(b"ok".to_vec()))],
        ));
        let DirRead::Entries(entries) = ftp.list("/").unwrap() else {
            panic!("refused");
        };
        assert_eq!(readable_name(&entries[0].name), "Küche.txt");
        let dash = suppaftp::Encoding::decode(&RawNames, b"/a\x96b");
        assert_eq!(readable_name(&dash), "/a%96b", "no control character");
        assert_eq!(
            read(&mut ftp, &format!("/{}", entries[0].name)).unwrap(),
            FileRead::Content(b"ok".to_vec())
        );
    }

    #[test]
    fn the_session_goes_on_after_a_refused_file() {
        let mut ftp = session(files(
            vec![],
            vec![
                (b"/broken", Answer::GivesUpAfter(b"half".to_vec())),
                (b"/good", Answer::Sends(b"all".to_vec())),
            ],
        ));
        assert_eq!(
            read(&mut ftp, "/gone").unwrap(),
            FileRead::Refused("550 No such file or directory".into())
        );
        assert_eq!(
            read(&mut ftp, "/broken").unwrap(),
            FileRead::Refused("451 read error".into())
        );
        assert_eq!(
            ftp.list("/gone").unwrap(),
            DirRead::Refused("550 No such file or directory".into())
        );
        assert_eq!(
            read(&mut ftp, "/good").unwrap(),
            FileRead::Content(b"all".to_vec())
        );
    }

    #[test]
    fn a_connection_dropped_in_the_middle_of_a_file_is_an_error() {
        let mut ftp = session(files(
            vec![],
            vec![(b"/log", Answer::HangsUpAfter(b"half".to_vec()))],
        ));
        let err = read(&mut ftp, "/log").unwrap_err();
        assert_eq!(err.to_string(), "Failed to download /log");
        assert!(read(&mut ftp, "/log").is_err(), "the session is over");
    }

    #[test]
    fn a_server_that_stops_sending_is_an_error_that_says_so() {
        let mut ftp = session(files(
            vec![],
            vec![(b"/log", Answer::StallsAfter(b"half".to_vec()))],
        ));
        let err = read(&mut ftp, "/log").unwrap_err();
        let cause = std::error::Error::source(&err).unwrap().to_string();
        assert!(cause.contains("no more data"), "{cause}");
    }

    #[test]
    fn a_listing_that_breaks_off_is_not_taken_for_the_whole_directory() {
        let half = b"-rw-r--r-- 1 0 0 12 Jan 01 00:00 a.txt\r\n".to_vec();
        let mut ftp = session(files(
            vec![
                (b"/a", Answer::GivesUpAfter(half.clone())),
                (b"/b", Answer::HangsUpAfter(half)),
            ],
            vec![],
        ));
        assert_eq!(
            ftp.list("/a").unwrap(),
            DirRead::Refused("451 read error".into())
        );
        let err = ftp.list("/b").unwrap_err();
        assert_eq!(err.to_string(), "Failed to list /b");
    }

    #[test]
    fn a_listing_line_that_cannot_be_read_is_an_error() {
        for line in [
            "2026-01-01 00:00 12 notes.txt",
            // the listing over HTTP looks like this
            "- 302401 Dec 19 23:35 sps_new.zip",
            "- 302401 Dec 19 23:35 a name with many spaces.zip",
            "-rw-r--r-- 1 0 0 many Jan 01 00:00 notes.txt",
            "-rw-r--r-- 1 0 0 12 Jan 01 00:00",
            "-rw-r--r-- 1 0 0 12 Jan 01 00:00 ../notes.txt",
            "-rw-r--r-- 1 0 0 12 Jan 01 00:00 a\\b",
        ] {
            let mut ftp = session(files(
                vec![(b"/", Answer::Sends(format!("{line}\r\n").into()))],
                vec![],
            ));
            let err = ftp.list("/").unwrap_err();
            assert_eq!(err.to_string(), "Failed to list /", "{line}");
            let cause = std::error::Error::source(&err).unwrap().to_string();
            let shown = line.escape_debug().to_string();
            assert!(cause.contains(&shown), "{cause}");
        }
    }

    #[test]
    fn names_and_credentials_cannot_carry_a_second_command() {
        let (server, logins) = fake_ftp(Fake::Serves);
        for name in [
            "x.zip\r\nDELE /prog/sps_1.zip",
            "../sys/x",
            "a/b.zip",
            "",
            "..",
        ] {
            assert!(
                download_backup_on(&server, &user(), name).is_err(),
                "{name:?}"
            );
        }
        let sneaky = Connection::new("http://127.0.0.1", "admin\r\nDELE x", "secret");
        assert!(server.open(&sneaky).is_err());
        assert_eq!(logins.load(Ordering::SeqCst), 0, "nothing was sent");
    }

    #[test]
    fn test_ftp_host_reads_ipv6_and_paths() {
        let host = |h: &str| {
            ftp_host(&Connection {
                host: h.into(),
                ..Default::default()
            })
        };
        assert_eq!(host("https://[fe80::1]:8443"), "fe80::1");
        assert_eq!(host("http://[::1]"), "::1");
        assert_eq!(host("https://miniserver.local/"), "miniserver.local");
        assert_eq!(host("miniserver.local:80/path"), "miniserver.local");
    }

    #[test]
    fn test_ftp_host_strips_scheme() {
        let conn = Connection {
            host: "https://192.168.1.77".into(),
            ..Default::default()
        };
        assert_eq!(ftp_host(&conn), "192.168.1.77");
    }

    #[test]
    fn test_ftp_host_strips_port() {
        let conn = Connection {
            host: "https://192.168.1.77:8443".into(),
            ..Default::default()
        };
        assert_eq!(ftp_host(&conn), "192.168.1.77");
    }

    #[test]
    fn test_formatted_date() {
        let info = BackupInfo {
            filename: "sps_1_20260101120000.zip".into(),
            version: 1,
            timestamp: "20260101120000".into(),
            size: 0,
        };
        assert_eq!(info.formatted_date(), "2026-01-01 12:00:00");
    }
}
