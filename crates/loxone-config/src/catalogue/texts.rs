//! The texts Loxone Config itself puts into an app entry, in the language it
//! runs in (`msInfo.languageCode`).
//!
//! The source names each text in German. The English ones are from saves of
//! the same project in both languages (docs/loxone-format.md,
//! *LoxAPP3.json*).

/// The language of a catalogue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Lang {
    German,
    English,
    /// One whose texts are not known.
    Other,
}

impl Lang {
    /// By the catalogue's `languageCode`, German without one.
    pub(super) fn of(code: Option<&str>) -> Self {
        match code {
            None | Some("DEU") => Lang::German,
            Some("ENU") => Lang::English,
            Some(_) => Lang::Other,
        }
    }

    /// The German text `de` in this language, `None` when it is not known.
    pub(super) fn text(self, de: &'static str) -> Option<&'static str> {
        match self {
            Lang::German => Some(de),
            Lang::English => ENGLISH.iter().find(|(d, _)| *d == de).map(|(_, e)| *e),
            Lang::Other => None,
        }
    }
}

const ENGLISH: &[(&str, &str)] = &[
    ("Aus", "Off"),
    ("Ein", "On"),
    ("Offen", "Open"),
    ("Geschlossen", "Closed"),
    ("Offline", "Offline"),
    ("Online", "Online"),
    ("Aktiv", "Enabled"),
    ("Inaktiv", "Disabled"),
    ("Betriebsstunden", "Operating Hours"),
    ("Zählerstand", "Meter Reading"),
    ("Speicherstand", "Storage Level"),
    ("Ertrag gesamt", "Yield total"),
    ("Leistung oder Durchfluss", "Power or flow"),
    ("Master-Schalter", "Overall Switch"),
    ("Master-Helligkeit", "Master Brightness"),
    ("Master-Farbe", "Master Color"),
    ("Ausgang 1", "Output 1"),
    ("Ausgang 2", "Output 2"),
    ("Ausgang 3", "Output 3"),
    ("Tiefer 4-fach Piep", "Four Low-Pitched Beeps"),
    ("Hoher 4-fach Piep", "Four High-Pitched Beeps"),
    ("Tiefer 2-fach Piep", "Double Low-Pitched Beep"),
    ("Hoher 2-fach Piep", "Double High-Pitched Beep"),
    ("Sirene", "Siren"),
    ("Komfort-Temperatur", "Comfort temperature"),
    ("Komfortbetrieb", "Comfort"),
    ("Eco-Temperatur", "Eco temperature"),
    ("Sparbetrieb", "Saving Mode"),
    ("Gebäudeschutz", "Building protection"),
    ("Wärmetauscher aktiviert", "Heat Exchanger Activated"),
    ("Wärmetauscher deaktiviert", "Heat exchanger deactivated"),
    ("Abluft", "Exhaust air"),
    ("Zuluft", "Supply air"),
    ("Ruhepause", "Resting"),
    ("Stoßlüften", "Airing Phase"),
    (
        "Schaltet den Lüfter aus, um die Geräuschbelastung zu minimieren",
        "Fan turns off and closes the opening to minimize noise",
    ),
    (
        "Lüftet den Wohnraum für die angegebene Zeitspanne durch",
        "Ventilate the living space for the specified period of time",
    ),
    (
        "Bläst die Innenluft nach Aussen",
        "Pulls the stale air out of the room",
    ),
    (
        "Bläst untemperierte Aussenluft in den Wohnraum ein",
        "Inputs un-tempered outside air into the room",
    ),
];
