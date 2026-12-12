//! When the sun rises and sets at the house, for the picture of a day.

use loxone_config::LoxoneDoc;

/// Sunrise and sunset of the day `now` is in at this place, as Unix seconds.
/// `None` where the sun stays up or down all day.
///
/// The sunrise equation, good to about two minutes. The day is the one of the
/// place's mean solar time, so no time zone is needed.
pub fn rise_and_set(lat: f64, lon: f64, now: i64) -> Option<(i64, i64)> {
    const UNIX: f64 = 2_440_587.5; // 1970-01-01 00:00 as a Julian date
    const J2000: f64 = 2_451_545.0;
    let day = ((now as f64 + lon * 240.0) / 86_400.0).floor();
    // mean solar noon of that day, in days since J2000
    let noon = day + 0.5 - lon / 360.0 + UNIX - J2000;
    let m = (357.5291 + 0.985_600_28 * noon)
        .rem_euclid(360.0)
        .to_radians();
    let center = 1.9148 * m.sin() + 0.02 * (2.0 * m).sin() + 0.0003 * (3.0 * m).sin();
    let lambda = (m.to_degrees() + center + 180.0 + 102.9372)
        .rem_euclid(360.0)
        .to_radians();
    let transit = J2000 + noon + 0.0053 * m.sin() - 0.0069 * (2.0 * lambda).sin();
    let decl = (lambda.sin() * 23.4397_f64.to_radians().sin()).asin();
    // the sun's upper edge at the horizon, with the bending of the air
    let h = (-0.833_f64).to_radians();
    let lat = lat.to_radians();
    let cos = (h.sin() - lat.sin() * decl.sin()) / (lat.cos() * decl.cos());
    if !(-1.0..=1.0).contains(&cos) {
        return None;
    }
    let half = cos.acos().to_degrees() / 360.0;
    let unix = |j: f64| ((j - UNIX) * 86_400.0).round() as i64;
    Some((unix(transit - half), unix(transit + half)))
}

/// Where the house is, as its program file says: latitude and longitude.
/// `None` when nobody filled it in.
pub fn place(doc: &LoxoneDoc) -> Option<(f64, f64)> {
    let el = doc.document()?;
    let num = |name: &str| el.attr(name)?.trim().parse::<f64>().ok();
    let (lat, lon) = (num("Latitude")?, num("Longitude")?);
    // 0, 0 is what an empty project has
    let filled = lat != 0.0 || lon != 0.0;
    (filled && lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some((lat, lon))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unix(date: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(date)
            .unwrap()
            .timestamp()
    }

    /// Times published by sunrise-sunset.org for these places and days.
    #[test]
    fn matches_published_times() {
        let greenwich = (51.4779, -0.0015);
        let sydney = (-33.8568, 151.2153);
        for ((lat, lon), at, rise, set) in [
            (
                greenwich,
                "2026-06-21T12:00:00Z",
                "2026-06-21T03:42:44Z",
                "2026-06-21T20:20:56Z",
            ),
            (
                greenwich,
                "2026-12-21T23:30:00Z",
                "2026-12-21T08:02:58Z",
                "2026-12-21T15:53:09Z",
            ),
            // its day begins the evening before, in UTC
            (
                sydney,
                "2026-03-19T14:00:00Z",
                "2026-03-19T19:58:03Z",
                "2026-03-20T08:07:22Z",
            ),
        ] {
            let (r, s) = rise_and_set(lat, lon, unix(at)).unwrap();
            assert!((r - unix(rise)).abs() <= 60, "sunrise {r} for {rise}");
            assert!((s - unix(set)).abs() <= 60, "sunset {s} for {set}");
        }
    }

    #[test]
    fn no_times_where_the_sun_stays() {
        // Tromsø: midnight sun in June, polar night in December
        assert_eq!(
            rise_and_set(69.6492, 18.9553, unix("2026-06-21T12:00:00Z")),
            None
        );
        assert_eq!(
            rise_and_set(69.6492, 18.9553, unix("2026-12-21T12:00:00Z")),
            None
        );
    }

    #[test]
    fn an_empty_place_is_unknown() {
        let doc = |attrs: &str| {
            let xml = format!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<ControlList Version=\"1\">\r\n<C Type=\"Document\" V=\"1\" U=\"00000001-0000-0000-ffff000000000001\" Title=\"T\" {attrs}></C>\r\n</ControlList>\r\n"
            );
            LoxoneDoc::parse(xml.as_bytes()).unwrap()
        };
        assert_eq!(place(&doc("Latitude=\"0\" Longitude=\"0\"")), None);
        assert_eq!(place(&doc("")), None);
        assert_eq!(place(&doc("Latitude=\"\" Longitude=\"\"")), None);
        assert_eq!(
            place(&doc("Latitude=\"48.3\" Longitude=\"14.29\"")),
            Some((48.3, 14.29))
        );
    }
}
