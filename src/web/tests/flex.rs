//! A Touch Pure Flex for the tests, made up after the format docs
//! (loxone-format.md, *Touch Pure Flex tiles*): two arrows and six tiles in
//! the living room. The tile of the light is programmed, the others are
//! empty, and the panel reaches the lighting controller.

/// The panel.
pub const FLEX: &str = "4f1e0000-0000-0010-ffffed57184a04d2";
/// Its API connector.
pub const API: &str = "4f1e0000-0000-0020-ffffed57184a04d2";
const API_IN: &str = "4f1e0000-0000-0021-00ffed57184a04d2";
/// A second panel, which reaches nothing.
pub const OTHER: &str = "4f1e0001-0000-0010-ffffed57184a04d2";
/// The API connector of the lighting controller.
const LIGHT_API: &str = "<Co K=\"OutputAPI\" U=\"21892800-0000-0064-4aff51e51941a252\"/>";

/// The key of a tile: its touch area.
pub fn key(tile: u32) -> String {
    format!("4f1e0000-0000-01{tile:02x}-ffffed57184a04d2")
}

fn input(n: u32, uuid: &str, title: &str, kind: u32) -> String {
    // its output, named after it
    let q = uuid.replace("-ffff", "-00ff").replace("-0000-0", "-0000-a");
    format!(
        r#"						<C Type="TreeSensor" IName="I{n}" V="178" U="{uuid}" Title="{title}" Cl="0,0,0" Nio="2" WF="20480" ValOT="1" MinTime="10" EnoceanSubType="{kind}" Idx="{n}">
							<Co K="Q" U="{q}"/>
							<IoData Cr="15ea0aa4-0245-3a4e-ffffed57184a04d2" Pr="15ea0aa5-0125-3bbf-ffffed57184a04d2" St="2"/>
							<Display Unit="&lt;v&gt;" StateOnly="true"/>
						</C>
"#
    )
}

/// The program file with the panel in it.
pub fn add(xml: String) -> String {
    assert!(xml.contains(LIGHT_API), "the light's API connector");
    let linked = format!(
        "<Co K=\"OutputAPI\" U=\"21892800-0000-0064-4aff51e51941a252\">\r\n\t\t\t\t\t\t<In Input=\"{API_IN}\"/>\r\n\t\t\t\t\t</Co>"
    );
    device(xml, "Touch Pure Flex", "4f1e0000").replace(LIGHT_API, &linked)
}

/// The program file with the second panel in it.
pub fn add_other(xml: String) -> String {
    device(xml, "Touch Pure Flex 2", "4f1e0001")
}

/// A panel: `id` is the first part of all its UUIDs.
fn device(xml: String, title: &str, id: &str) -> String {
    let own = |uuid: &str| uuid.replace("4f1e0000", id);
    let face: String = include_bytes!("flex.png")
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    let mut device = format!(
        r#"					<C Type="TreeDevice" V="178" U="{}" Title="{title}" WF="16384" Serial="00000000" Installation="" SubType="32799" TreeType="32799" PG="" cfgId="7" img="{face}">
						<IoData Pr="15ea0aa5-0125-3bbf-ffffed57184a04d2"/>
"#,
        own(FLEX)
    );
    let arrow = |n: u32| own(&format!("4f1e0000-0000-003{n}-ffffed57184a04d2"));
    device += &input(0, &arrow(0), "Arrow up", 16);
    device += &input(1, &arrow(1), "Arrow down", 17);
    for tile in 2..8 {
        let title = format!("Touch Area {}", tile - 1);
        device += &input(tile + 1, &own(&key(tile)), &title, 84 + tile);
    }
    device += &format!(
        r#"						<C Type="ApiActor" V="178" U="{}" Title="API Connector">
							<Co K="I" U="{}"/>
						</C>
						<btns>
"#,
        own(API),
        own(API_IN)
    );
    for tile in 2..8 {
        let (x, y) = (6 + 31 * ((tile - 2) % 3), 7 + 21 * ((tile - 2) / 3));
        let (ci, f1) = match tile {
            2 => (
                String::new(),
                r#"<f1 api="SET(Lico;M+;pulse)&amp;WAIT(500)&amp;MENU(Lico;Mood)"/>"#,
            ),
            _ => (format!("ci=\"{}\" ", tile - 2), "<f1></f1>"),
        };
        device += &format!(
            r#"							<btn {ci}i="{tile}" x="{x}" y="{y}" h="13" w="15">
								{f1}
								<f2 bT="1"/>
								<f3 bT="2"/>
							</btn>
"#
        );
    }
    device += "\t\t\t\t\t\t</btns>\n\t\t\t\t\t</C>\n";
    let at = xml
        .find("\t\t\t\t\t<C Type=\"TreeDevice\" TId=\"RgbwDimmerTree\"")
        .expect("the dimmer on the Tree");
    format!(
        "{}{}{}",
        &xml[..at],
        device.replace('\n', "\r\n"),
        &xml[at..]
    )
}
