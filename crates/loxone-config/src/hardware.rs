//! Hardware the source can own: Tree, Air and extension devices that
//! Loxone Config paired, and the inputs and outputs below them and below
//! the Miniserver itself. A
//! declaration takes over an existing element. It is matched by its
//! serial (a device) or its designation inside its device (an I/O), and
//! the source owns its title, room, category and settings
//! ([`crate::settings`]). Pairing happens on the Miniserver (`loxli hw pair`,
//! the app or Loxone Config).

/// The device types a declaration can take over, with the I/O types that
/// hang below each.
const DEVICES: &[(&str, &[&str])] = &[
    (
        "TreeDevice",
        &[
            "TreeSensor",
            "TreeAsensor",
            "TreeActor",
            "TreeAactor",
            // The API connector a Touch Pure Flex or a Code Touch carries.
            "ApiActor",
        ],
    ),
    (
        "LoxAIRDevice",
        &[
            "LoxAIRsensor",
            "LoxAIRAsensor",
            "LoxAIRactor",
            "LoxAIRAactor",
            "OvertempShutdown",
            "ApiActor",
        ],
    ),
    // The Relay and DI extensions on the Miniserver's link.
    ("LoxREL", &["Actor", "OvertempShutdown"]),
    ("LoxDigin", &["DigitalIn"]),
    // A network device such as an Intercom: its bell button, overtemperature
    // shutdown and API connector.
    (
        "NetworkDevice",
        &["DigitalIn", "OvertempShutdown", "ApiActor"],
    ),
    // The Tree and Air extensions: their devices are declared on their own.
    ("LoxTree", &[]),
    ("LoxAIR", &[]),
    // A Network Periphery plugin ([`crate::plugins`]): matched by `uuid:`
    // or created by `gid:`, its settings the package's parameters.
    ("Plugin", &[]),
];

/// The Miniserver and its onboard inputs and outputs. It stays an extern
/// (its settings are claims, [`crate::settings::SYSTEM_TYPES`]); its I/O
/// is declared below that extern, by `uuid:`, since every extension and
/// network device hangs below the Miniserver too and their designations
/// repeat its own.
pub const MINISERVER: (&str, &[&str]) = ("LoxLIVE", &["Actor", "DigitalIn", "OvertempShutdown"]);

/// Whether a declaration of this type takes over a hardware device.
pub fn is_device(block_type: &str) -> bool {
    DEVICES.iter().any(|(d, _)| *d == block_type)
}

/// The device types an I/O of this type hangs below; empty for any other
/// type.
pub fn parents(block_type: &str) -> Vec<&'static str> {
    DEVICES
        .iter()
        .chain(std::iter::once(&MINISERVER))
        .filter(|(_, ios)| ios.contains(&block_type))
        .map(|(d, _)| *d)
        .collect()
}

/// Whether a declaration of this type takes over a hardware I/O.
pub fn is_io(block_type: &str) -> bool {
    !parents(block_type).is_empty()
}

/// Whether a declaration of this type takes over hardware.
pub fn is_hardware(block_type: &str) -> bool {
    is_device(block_type) || is_io(block_type)
}

/// The I/O types below a device type.
pub fn ios(device_type: &str) -> &'static [&'static str] {
    DEVICES
        .iter()
        .find(|(d, _)| *d == device_type)
        .map_or(&[], |(_, ios)| ios)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_and_their_ios() {
        assert!(is_device("TreeDevice"));
        assert!(is_io("LoxAIRAsensor"));
        assert_eq!(parents("TreeAactor"), ["TreeDevice"]);
        assert_eq!(parents("Actor"), ["LoxREL", "LoxLIVE"]);
        assert!(is_io("DigitalIn") && !is_device("LoxLIVE"));
        assert!(parents("Formula").is_empty());
        assert!(!is_hardware("VirtualIn"));
    }
}
