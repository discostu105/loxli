//! The blocks at the front door: the Code Touch and the intercoms. Each
//! stands for a device (`Ref=`), and its entry takes some of the device's
//! settings.

use super::Cx;
use super::{json_str, view};
use crate::xml::Element;

/// How many outputs of an intercom can have a name.
const OUTPUTS: usize = 3;

impl Cx<'_, '_> {
    /// The block's device. A block on a device the program does not have
    /// is one without a device.
    fn device(&self) -> Option<&Element> {
        let r = self.el.attr("Ref").filter(|r| !r.is_empty())?;
        self.objs.by_uuid.get(&r.to_ascii_lowercase()).copied()
    }

    /// `details` of a Code Touch on the Tree. Where its device hangs
    /// (`Installation=`) is `place`.
    pub(super) fn code_touch(&self) -> Option<String> {
        let Some(device) = self.device() else {
            return Some(String::new());
        };
        // The Air variant is not known.
        if device.attr("Type") != Some("TreeDevice") {
            return None;
        }
        let names = self.el.attr_decoded("OStr").unwrap_or_default();
        let outputs: Vec<String> = (1..)
            .zip(names.split(';').map(str::trim))
            .filter(|(_, name)| !name.is_empty())
            .map(|(i, name)| format!(r#""q{i}":{}"#, json_str(name)))
            .collect();
        let place = device.attr_decoded("Installation").unwrap_or_default();
        // Loxone Config rewrites one with spaces around it.
        if place.trim() != place {
            return None;
        }
        let place = match place.is_empty() {
            true => String::new(),
            false => format!(r#","place":{}"#, json_str(&place)),
        };
        Some(format!(
            r#","accessOutputs":{{{}}}{place},"keyPadAuthType":1"#,
            outputs.join(",")
        ))
    }

    /// `details` of an intercom of the second generation. The app reads the
    /// video over the device's serial number.
    pub(super) fn intercom(&self) -> Option<String> {
        let Some(device) = self.device() else {
            return Some(
                concat!(
                    r#","deviceType":0,"serialNr":"","deviceUuid":"","deviceName":"","#,
                    r#""optionsFramerate":[],"optionsResolution":[]"#
                )
                .to_string(),
            );
        };
        // Another device, or one of a partner Miniserver (`tn=`).
        if device.attr("Type") != Some("NetworkDevice")
            || device.attr("SubType") != Some("2")
            || device.attr("tn").is_some_and(|t| !t.is_empty())
        {
            return None;
        }
        let options = |ids: [u32; 4], unit: &str| {
            ids.map(|id| format!(r#"{{"id":{id},"name":"{id}{unit}"}}"#))
                .join(",")
        };
        Some(format!(
            concat!(
                r#","deviceType":1,"serialNr":{},"deviceUuid":{},"deviceName":{},"#,
                r#""optionsFramerate":[{}],"optionsResolution":[{}]"#
            ),
            json_str(&device.attr("MAC").unwrap_or("").to_ascii_uppercase()),
            json_str(device.attr("U")?),
            json_str(&device.attr_decoded("Title").unwrap_or_default()),
            options([5, 10, 15, 20], " fps"),
            options([240, 360, 480, 720], "p"),
        ))
    }

    /// `details` of a custom intercom, which the app reads from a URL.
    pub(super) fn custom_intercom(&self) -> Option<String> {
        let device = self.device();
        let kind = match device {
            None => "",
            // A Loxone Intercom is 1. By Loxone's document an Intercom XL
            // is 2: how the program tells the two apart is not known.
            Some(d) if d.attr("Type") != Some("IntercomDevice") || d.attr("Lx") == Some("true") => {
                return None;
            }
            Some(_) => r#","deviceType":0"#,
        };
        let outputs = (1..=OUTPUTS)
            .zip(["Ausgang 1", "Ausgang 2", "Ausgang 3"])
            .map(|(n, unnamed)| {
                let name = match self.output_name(n) {
                    Some(name) => name,
                    None => self.text(unnamed)?.to_string(),
                };
                Some(format!(r#"{{"id":{},"name":{}}}"#, n - 1, json_str(&name)))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(format!(
            concat!(
                r#"{},"lastBellEventImages":{},"videoInfo":{{}},"audioInfo":{{}},"#,
                r#""showBellImage":{},"outputs":[{}]"#
            ),
            kind,
            device
                .and_then(|d| d.attr("IntAlertImage"))
                .is_some_and(|i| !i.is_empty()),
            self.el.attr("sBI") == Some("true"),
            outputs.join(",")
        ))
    }

    fn output_name(&self, n: usize) -> Option<String> {
        self.el
            .attr_decoded(&format!("OutName{n}"))
            .filter(|name| !name.is_empty())
            .map(|name| name.into_owned())
    }

    /// The buttons of an intercom in the app: its outputs with a name.
    /// `icons` when an output can have one (`OutIcon<n>=`).
    pub(super) fn buttons(&self, icons: bool) -> Option<String> {
        let secured = view(self.el).secured;
        let mut out = Vec::new();
        for n in 1..=OUTPUTS {
            let Some(name) = self.output_name(n) else {
                continue;
            };
            let icon = match self.el.attr(&format!("OutIcon{n}")) {
                Some(i) if icons && !i.is_empty() => {
                    format!(r#","defaultIcon":{}"#, json_str(&crate::icons::file(i)?))
                }
                _ => String::new(),
            };
            let action = json_str(&format!("{}/{n}", self.el.attr("U")?));
            out.push(format!(
                concat!(
                    r#"{}:{{"name":{},"type":"Pushbutton","uuidAction":{},"defaultRating":0,"#,
                    r#""isFavorite":false,"isSecured":{},"restrictions":0,"#,
                    r#""states":{{"active":{}}}{}}}"#
                ),
                action,
                json_str(&name),
                action,
                secured,
                json_str(&self.state(&format!("Q{n}"))?),
                icon
            ));
        }
        Some(format!("{{{}}}", out.join(",")))
    }
}
