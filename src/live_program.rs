//! The program the Miniserver runs: the newest program file of `/prog`.
//!
//! Mostly that is a program ZIP, as Loxone Config and `loxli config push`
//! leave it. A new firmware saves the program on its first start on its own,
//! as a bare LoxCC blob, and runs that file from then on. [`download`] puts
//! such a file into a program ZIP with the other files of the newest ZIP, so
//! every reader gets a ZIP either way.

use anyhow::{Context, Result};
use loxone_client::Connection;
use loxone_client::ftp::{self, BackupInfo};
use loxone_config::archive::{self, ZipTime};

/// The newest program file of a Miniserver, as a program ZIP.
pub(crate) struct LiveProgram {
    /// The file in `/prog`.
    pub info: BackupInfo,
    pub zip: Vec<u8>,
    /// The ZIP the other files come from, when the Miniserver saved the
    /// program on its own.
    pub rest_from: Option<String>,
}

impl LiveProgram {
    /// A line for the user when the Miniserver saved the program on its own.
    pub fn note(&self) -> Option<String> {
        let rest = self.rest_from.as_deref()?;
        Some(format!(
            "{} was saved by the Miniserver itself; its app catalogue and access table are \
             those of {rest}.",
            self.info.filename
        ))
    }
}

/// Download the program the Miniserver runs.
pub(crate) fn download(conn: &Connection) -> Result<LiveProgram> {
    let files = ftp::list_backups(conn)?;
    newest(&files, |name| Ok(ftp::download_backup(conn, name)?))
}

/// The newest of `files` (newest first), read with `fetch`.
pub(crate) fn newest(
    files: &[BackupInfo],
    mut fetch: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<LiveProgram> {
    let info = files
        .first()
        .context("No configs found on the Miniserver.")?
        .clone();
    let data = fetch(&info.filename)?;
    if !info.saved_by_miniserver() {
        return Ok(LiveProgram {
            info,
            zip: data,
            rest_from: None,
        });
    }
    let rest = files
        .iter()
        .find(|f| !f.saved_by_miniserver())
        .with_context(|| {
            format!(
                "{} was saved by the Miniserver itself, and /prog has no program ZIP for its \
                 other files. Load the program from the Miniserver in Loxone Config and save \
                 it into the Miniserver.",
                info.filename
            )
        })?;
    let zip = archive::program_zip(&fetch(&rest.filename)?, &data, saved_at(&info))
        .with_context(|| format!("Cannot read {}", info.filename))?;
    Ok(LiveProgram {
        info,
        zip,
        rest_from: Some(rest.filename.clone()),
    })
}

/// The program file of a Miniserver whose config has the SHA-256 `sha256`.
pub(crate) fn find_on(conn: &Connection, sha256: &str) -> Result<Option<(String, Vec<u8>)>> {
    let files = ftp::list_backups(conn)?;
    find(&files, sha256, |name| Ok(ftp::download_backup(conn, name)?))
}

/// The first of `files` (newest first) whose config has the SHA-256 `sha256`
/// (hex), with that config. A file the Miniserver saved itself is a bare
/// LoxCC, the others are program ZIPs. One that cannot be read is skipped.
pub(crate) fn find(
    files: &[BackupInfo],
    sha256: &str,
    mut fetch: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<Option<(String, Vec<u8>)>> {
    for file in files {
        let data = fetch(&file.filename)?;
        let xml = if file.saved_by_miniserver() {
            archive::decompress_loxcc(&data)
        } else {
            archive::extract_and_decompress(&data)
        };
        if let Ok(xml) = xml
            && loxone_config::lock::sha256_hex(&xml) == sha256
        {
            return Ok(Some((file.filename.clone(), xml)));
        }
    }
    Ok(None)
}

/// When the Miniserver saved `file`, from its name.
fn saved_at(file: &BackupInfo) -> ZipTime {
    let part = |from: usize, len: usize| file.timestamp.get(from..from + len)?.parse::<u16>().ok();
    (|| {
        Some(ZipTime {
            year: part(0, 4)?,
            month: part(4, 2)? as u8,
            day: part(6, 2)? as u8,
            hour: part(8, 2)? as u8,
            minute: part(10, 2)? as u8,
            second: part(12, 2)? as u8,
        })
    })()
    .unwrap_or_else(crate::util::zip_now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> BackupInfo {
        ftp::parse_backup_name(name, 0).unwrap()
    }

    fn zip(xml: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("sps0.LoxCC", opts).unwrap();
        w.write_all(&archive::compress_loxcc(xml).unwrap()).unwrap();
        w.start_file("LoxAPP3.json", opts).unwrap();
        w.write_all(b"{}").unwrap();
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn a_program_zip_is_taken_as_it_is() {
        let files = [
            file("sps_0283_20261215214646.zip"),
            file("sps_0267_20260704122008.LoxCC"),
        ];
        let live = newest(&files, |name| {
            assert_eq!(name, "sps_0283_20261215214646.zip");
            Ok(zip(b"<zip/>"))
        })
        .unwrap();
        assert_eq!(live.zip, zip(b"<zip/>"));
        assert!(live.rest_from.is_none() && live.note().is_none());
    }

    /// After a firmware update: the Miniserver's own save is the newest file.
    #[test]
    fn a_program_the_miniserver_saved_comes_in_the_newest_zip() {
        let files = [
            file("sps_0288_20261215223723.LoxCC"),
            file("sps_0283_20261215214646.zip"),
            file("sps_0274_20261104224235.zip"),
        ];
        let saved = archive::compress_loxcc(b"<saved by the Miniserver/>").unwrap();
        let live = newest(&files, |name| match name {
            "sps_0288_20261215223723.LoxCC" => Ok(saved.clone()),
            "sps_0283_20261215214646.zip" => Ok(zip(b"<before the update/>")),
            other => panic!("{other} is not needed"),
        })
        .unwrap();
        assert_eq!(live.info.filename, "sps_0288_20261215223723.LoxCC");
        assert_eq!(
            archive::extract_and_decompress(&live.zip).unwrap(),
            b"<saved by the Miniserver/>"
        );
        assert_eq!(
            archive::read_entry(&live.zip, "sps0.LoxCC").unwrap(),
            Some(saved)
        );
        assert_eq!(
            archive::read_entry(&live.zip, "LoxAPP3.json").unwrap(),
            Some(b"{}".to_vec())
        );
        assert_eq!(
            live.note().unwrap(),
            "sps_0288_20261215223723.LoxCC was saved by the Miniserver itself; its app \
             catalogue and access table are those of sps_0283_20261215214646.zip."
        );
    }

    #[test]
    fn without_a_zip_the_other_files_are_missing() {
        let files = [file("sps_0288_20261215223723.LoxCC")];
        let saved = archive::compress_loxcc(b"<saved/>").unwrap();
        let err = newest(&files, |_| Ok(saved.clone())).err().unwrap();
        assert!(format!("{err:#}").contains("no program ZIP"), "{err:#}");
        assert!(newest(&[], |_| unreachable!()).is_err());
    }

    /// A missing base: the program file it came from, by the hash of its config.
    #[test]
    fn a_program_is_found_by_the_hash_of_its_config() {
        let files = [
            file("sps_0288_20261215223723.LoxCC"),
            file("sps_0283_20261215214646.zip"),
            file("sps_0274_20261104224235.zip"),
        ];
        let mut fetched = Vec::new();
        let mut fetch = |name: &str| {
            fetched.push(name.to_string());
            Ok(match name {
                "sps_0288_20261215223723.LoxCC" => archive::compress_loxcc(b"<saved/>").unwrap(),
                "sps_0283_20261215214646.zip" => zip(b"<pushed/>"),
                _ => b"not a program".to_vec(),
            })
        };
        let sha = |xml: &[u8]| loxone_config::lock::sha256_hex(xml);
        let found = find(&files, &sha(b"<pushed/>"), &mut fetch).unwrap();
        assert_eq!(
            found,
            Some(("sps_0283_20261215214646.zip".into(), b"<pushed/>".to_vec()))
        );
        let found = find(&files, &sha(b"<saved/>"), &mut fetch).unwrap();
        assert_eq!(found.unwrap().1, b"<saved/>");
        assert_eq!(find(&files, &sha(b"<other/>"), &mut fetch).unwrap(), None);
        // stops at the match; the unreadable file is skipped
        assert_eq!(fetched.len(), 2 + 1 + 3);
    }

    #[test]
    fn the_save_time_is_the_one_in_the_name() {
        let t = saved_at(&file("sps_0288_20261215223723.LoxCC"));
        assert_eq!(
            (t.year, t.month, t.day, t.hour, t.minute, t.second),
            (2026, 12, 15, 22, 37, 23)
        );
    }
}
