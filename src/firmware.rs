//! The Miniserver's firmware, for every front-end: whether Loxone offers a
//! newer one, and following an update until the program runs again.

use anyhow::{Context, Result};
use loxone_client::LoxClient;
use loxone_client::ftp::BackupInfo;
use loxone_client::system::PlcState;
use loxone_config::Project;
use std::time::Duration;

use crate::config::Config;
use crate::util::xml_attr;

// ── Asking for an update ──────────────────────────────────────────────────────

/// Loxone's update server. It gets the serial number and the version.
pub const UPDATE_SERVER: &str = "https://update.loxone.com/updatecheck.xml";

/// The serial for the update server: `loxli setup`, else the project's
/// lox.toml, else the Miniserver's MAC (its serial).
pub fn serial(cfg: &Config, project: Option<&Project>, lox: &LoxClient) -> Option<String> {
    if !cfg.serial.is_empty() {
        return Some(cfg.serial.clone());
    }
    if let Some(s) = project.and_then(|p| p.serial.clone()) {
        return Some(s);
    }
    mac_serial(&lox.value("/dev/cfg/mac").ok()?)
}

/// The serial in a MAC address: `50:4F:94:11:22:33` → `504F94112233`.
pub fn mac_serial(mac: &str) -> Option<String> {
    let serial: String = mac.chars().filter(char::is_ascii_hexdigit).collect();
    (serial.len() == 12).then(|| serial.to_ascii_uppercase())
}

/// The answer of Loxone's update server for one Miniserver.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateCheck {
    /// The release version on offer.
    pub available: Option<String>,
    pub update_available: bool,
    /// The Loxone Config installer for that version.
    pub config_download: Option<String>,
    /// Remote Connect stops working below this version after `deadline`.
    pub remote_connect: Option<(String, String)>,
}

impl UpdateCheck {
    /// Ask `server` what it offers a Miniserver with this serial and firmware.
    pub fn ask(server: &str, serial: &str, current: &str) -> Result<Self> {
        let url = format!("{server}?serial={serial}&version={current}");
        let body = reqwest::blocking::get(&url)
            .and_then(|r| r.error_for_status()?.text())
            // the URL has the serial number
            .map_err(reqwest::Error::without_url)
            .context("Loxone's update server does not answer")?;
        Ok(Self::parse(&body, current))
    }

    pub fn parse(body: &str, current: &str) -> Self {
        let available = element_attr(body, "Release", "Version");
        let config_download = element_attr(body, "Release", "Path").map(str::to_string);
        let remote_connect = element_attr(body, "RemoteConnect", "MinVersion")
            .zip(element_attr(body, "RemoteConnect", "Deadline"))
            .map(|(v, d)| (v.to_string(), d.to_string()));
        UpdateCheck {
            update_available: available.is_some_and(|v| version_key(v) > version_key(current)),
            available: available.map(str::to_string),
            config_download,
            remote_connect,
        }
    }

    /// The version Remote Connect needs, and until when, if `current` is too
    /// old for it and the day has not passed.
    pub fn remote_connect_needs(&self, current: &str, today: &str) -> Option<(&str, &str)> {
        let (min, deadline) = self.remote_connect.as_ref()?;
        (version_key(current) < version_key(min) && today <= deadline.as_str())
            .then_some((min.as_str(), deadline.as_str()))
    }
}

/// `attr` of the first `<element …>` in `xml`.
fn element_attr<'a>(xml: &'a str, element: &str, attr: &str) -> Option<&'a str> {
    let open = format!("<{element} ");
    let start = xml.find(&open)? + 1;
    let end = xml[start..].find('>')? + start;
    xml_attr(&xml[start..end], attr)
}

/// Compares dotted versions numerically (`17.3.11.12` > `17.2.8.28`).
pub fn version_key(v: &str) -> Vec<u32> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// Whether two versions share major and minor, as Loxone Config and firmware
/// must.
pub fn fits(a: &str, b: &str) -> bool {
    let start = |v: &str| version_key(v).into_iter().take(2).collect::<Vec<_>>();
    start(a) == start(b)
}

// ── Following an update ───────────────────────────────────────────────────────

/// How far an update is.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// The old firmware still answers: it downloads the new one
    Downloading { firmware: String },
    /// It has done so for [`STUCK_AFTER`], so it may have ignored the request
    Stuck { firmware: String },
    /// It installs the firmware and reboots
    Offline,
    /// The new firmware answers
    Starting { firmware: String, program: PlcState },
}

/// How long the old firmware may keep answering before the wait says the
/// request was probably ignored. A request on the house Miniserver
/// (17.2.8.28 → 17.3.11.12) did nothing for 21 minutes; the next one
/// downloaded, installed and rebooted in 4.
pub const STUCK_AFTER: Duration = Duration::from_secs(10 * 60);

/// A look at the Miniserver during an update.
pub struct Look {
    /// Since the update was asked for
    pub elapsed: Duration,
    /// The firmware and the program state; `None` while it is offline
    pub state: Option<(String, PlcState)>,
}

/// Wait until the Miniserver reports a firmware other than `before` and its
/// program runs: that firmware.
///
/// The Miniserver first downloads the firmware (several minutes, still
/// answering on the old version), then reboots. `look` waits a little before
/// it looks. When it returns `None`, nobody waits any longer, and so does
/// this. `on_step` gets each new step once.
pub fn watch(
    before: &str,
    mut on_step: impl FnMut(&Step),
    mut look: impl FnMut() -> Option<Look>,
) -> Option<String> {
    let mut last = None;
    loop {
        let Look { elapsed, state } = look()?;
        let step = match state {
            None => Step::Offline,
            Some((firmware, _)) if firmware == before && elapsed > STUCK_AFTER => {
                Step::Stuck { firmware }
            }
            Some((firmware, _)) if firmware == before => Step::Downloading { firmware },
            Some((firmware, program)) => Step::Starting { firmware, program },
        };
        if last.as_ref() != Some(&step) {
            on_step(&step);
        }
        if let Step::Starting { firmware, program } = &step
            && program.is_running()
        {
            return Some(firmware.clone());
        }
        last = Some(step);
    }
}

/// The newest program file of /prog, if it can be listed.
pub fn newest_program(cfg: &Config) -> Option<BackupInfo> {
    loxone_client::ftp::list_backups(&cfg.connection())
        .ok()?
        .into_iter()
        .next()
}

/// The program file the Miniserver saved on its own during an update: the
/// newest one `after`, when it is not the newest from `before`. A new
/// firmware saves the program on its first start and runs that file.
pub fn saved_again(before: Option<&BackupInfo>, after: Option<BackupInfo>) -> Option<BackupInfo> {
    after.filter(|a| a.saved_by_miniserver() && before.is_some_and(|b| b.filename != a.filename))
}

/// The Loxone Config version that saved a program file, e.g. `17.2.8.28`.
pub fn config_version(file: &std::path::Path) -> Option<String> {
    let mut head = vec![0u8; 4096];
    let n = std::io::Read::read(&mut std::fs::File::open(file).ok()?, &mut head).ok()?;
    let head = String::from_utf8_lossy(&head[..n]);
    let raw = xml_attr(&head, "ConfigVersion")?;
    // 17020828 → 17.2.8.28
    (raw.len() == 8 && raw.bytes().all(|b| b.is_ascii_digit())).then(|| {
        (0..4)
            .map(|i| {
                raw[i * 2..i * 2 + 2]
                    .parse::<u32>()
                    .unwrap_or(0)
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join(".")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_serial_strips_the_separators() {
        assert_eq!(
            mac_serial("50:4f:94:aa:bb:cc").as_deref(),
            Some("504F94AABBCC")
        );
        assert_eq!(mac_serial("50:4F:94"), None);
    }
}
