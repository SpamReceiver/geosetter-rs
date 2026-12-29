//! Which tags tell where a photo was taken.
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// How much of the location to remove.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Remove {
    /// Only where the camera pointed: direction, view point, and bearing and distance to it.
    Direction,
    /// Position, altitude, direction and everything else about GPS.
    Gps,
    /// Also the names of places, such as city and country.
    GpsAndPlaces,
}

/// Names of places, the most precise first. Some cameras store them in their maker notes.
const PLACES: [&str; 20] = [
    "LocationName",
    "LocalLocationName",
    "Landmark",
    "Location",
    "ShotLocation",
    "Sub-location",
    "ContentLocationName",
    "City",
    "City2",
    "Province-State",
    "State",
    "Country",
    "Country-PrimaryLocationName",
    "CountryCode",
    "Country-PrimaryLocationCode",
    "ContentLocationCode",
    "LocationCreated",
    "LocationShown",
    "DCTermsLocation",
    "DCLocationID",
];

/// The names of places that can be edited, by their field in `text`, with the tags to read them from.
pub const NAMES: [(&str, &[&str]); 4] = [
    ("city", &["City"]),
    ("state", &["State", "Province-State"]),
    ("country", &["Country", "Country-PrimaryLocationName"]),
    (
        "countryCode",
        &["CountryCode", "Country-PrimaryLocationCode"],
    ),
];

/// Structures, which ExifTool reads as one tag per field, such as `LocationShownCity`.
const STRUCTURES: [&str; 2] = ["LocationCreated", "LocationShown"];

/// How the names of the tags about the direction start.
const DIRECTION: [&str; 2] = ["GPSImgDirection", "GPSDest"];

/// What to ask ExifTool for to find any of the tags.
pub fn tags() -> Vec<String> {
    let mut out = vec![
        "-*GPS*".to_owned(),
        "-AbsoluteAltitude".into(),
        "-RelativeAltitude".into(),
    ];
    out.extend(PLACES.map(|t| format!("-{t}")));
    out.extend(STRUCTURES.map(|t| format!("-{t}*")));
    out
}

/// What removes the tags that ExifTool can remove.
pub fn removal(level: Remove, sidecar: bool) -> Vec<String> {
    if level == Remove::Direction {
        let groups = if sidecar {
            &["XMP"][..]
        } else {
            &["XMP", "GPS"]
        };
        let args = |g| DIRECTION.map(|t| format!("-{g}:{t}*="));
        return groups.iter().flat_map(args).collect();
    }
    let mut out = vec![
        "-XMP:*GPS*=".to_owned(),
        // Written by drones.
        "-XMP:AbsoluteAltitude=".into(),
        "-XMP:RelativeAltitude=".into(),
    ];
    if !sidecar {
        out.push("-GPS:all=".into());
    }
    if level == Remove::GpsAndPlaces {
        for tag in PLACES {
            let iptc = tag.contains('-') || matches!(tag, "City") || tag.starts_with("Content");
            if iptc && !sidecar {
                out.push(format!("-IPTC:{tag}="));
            }
            let xmp = matches!(
                tag,
                "Location"
                    | "ShotLocation"
                    | "City"
                    | "State"
                    | "Country"
                    | "CountryCode"
                    | "LocationCreated"
                    | "LocationShown"
                    | "DCTermsLocation"
            );
            if xmp {
                out.push(format!("-XMP:{tag}="));
            }
        }
    }
    out
}

/// The name of a tag without its groups.
fn name(key: &str) -> &str {
    key.rsplit(':').next().unwrap_or(key)
}

fn is_gps(tag: &str) -> bool {
    tag.to_ascii_lowercase().contains("gps")
        || matches!(tag, "AbsoluteAltitude" | "RelativeAltitude")
}

fn is_place(tag: &str) -> bool {
    PLACES.contains(&tag) || STRUCTURES.iter().any(|s| tag.starts_with(s))
}

/// Whether `removal` may touch this tag.
pub fn covers(level: Remove, key: &str) -> bool {
    let tag = name(key);
    if level == Remove::Direction {
        return DIRECTION.iter().any(|d| tag.starts_with(d));
    }
    is_gps(tag) || level == Remove::GpsAndPlaces && is_place(tag)
}

/// Whether this tag gives the place away. Cameras without a GPS receiver write some that do not.
fn tells(level: Remove, key: &str, value: &Value) -> bool {
    let tag = name(key);
    let harmless = is_gps(tag)
        && [
            "Ref",
            "VersionID",
            "Status",
            "MapDatum",
            "MeasureMode",
            "Differential",
            "DateStamp",
            "TimeStamp",
            "DateTime",
        ]
        .iter()
        .any(|end| tag.ends_with(end));
    covers(level, key) && !harmless && !blank(value)
}

fn blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => {
            !s.chars().any(char::is_alphanumeric) || s.trim().eq_ignore_ascii_case("n/a")
        }
        _ => false,
    }
}

/// The tags that give the place away.
pub fn found(level: Remove, tags: &Map<String, Value>) -> Vec<&str> {
    tags.iter()
        .filter(|(k, v)| tells(level, k, v))
        .map(|(k, _)| k.as_str())
        .collect()
}

/// The names of places, each once and the most precise first.
pub fn places(tags: &Map<String, Value>) -> Vec<String> {
    let fields = tags
        .iter()
        .filter(|(k, _)| is_place(k) && !is_gps(k) && !PLACES.contains(&k.as_str()));
    let mut out = Vec::new();
    for value in PLACES
        .iter()
        .filter_map(|t| tags.get(*t))
        .chain(fields.map(|(_, v)| v))
    {
        let values = match value {
            Value::Array(list) => list.as_slice(),
            one => std::slice::from_ref(one),
        };
        for v in values.iter().filter(|v| !blank(v)) {
            let text = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            if !out.contains(&text) {
                out.push(text);
            }
        }
    }
    out
}

/// The names of places that a photo has, by their field in `text`.
pub fn names(tags: &Map<String, Value>) -> BTreeMap<String, String> {
    let read = |keys: &[&str]| {
        let mut found = keys.iter().filter_map(|k| tags.get(*k));
        let value = found.find(|v| !blank(v))?;
        Some(
            value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned),
        )
    };
    NAMES
        .iter()
        .filter_map(|(id, keys)| Some(((*id).to_owned(), read(keys)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tells_places_from_other_tags() {
        let tags = json!({
            "GPS:GPSVersionID": "2 3 0 0", "GPS:GPSAltitudeRef": 0, "GPS:GPSDateStamp": "2026:01:01",
            "Panasonic:City": "---", "Panasonic:State": "n/a", "XMP-iptcCore:CreatorCity": "Bonn",
            "GPS:GPSAltitude": 5, "XMP-drone-dji:GpsLatitude": 50, "XMP-iptcExt:LocationShownCity": "Bonn",
        });
        let tags = tags.as_object().unwrap();
        let gps = ["GPS:GPSAltitude", "XMP-drone-dji:GpsLatitude"];
        assert_eq!(found(Remove::Gps, tags), gps);
        let all = [gps[0], gps[1], "XMP-iptcExt:LocationShownCity"];
        assert_eq!(found(Remove::GpsAndPlaces, tags), all);
        assert_eq!(found(Remove::Direction, tags), [""; 0]);
    }

    #[test]
    fn reads_names_by_field() {
        let tags =
            json!({ "City": "---", "State": "", "Province-State": "NRW", "CountryCode": "DEU" });
        let names = names(tags.as_object().unwrap());
        let names: Vec<_> = names
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(names, [("countryCode", "DEU"), ("state", "NRW")]);
    }

    #[test]
    fn lists_each_place_once() {
        let tags = json!({ "Country": "Germany", "City": "Bonn", "Location": "Markt",
            "LocationShownCity": ["Bonn", "Köln"], "LocationShownGPSLatitude": 50 });
        assert_eq!(
            places(tags.as_object().unwrap()),
            ["Markt", "Bonn", "Germany", "Köln"]
        );
    }
}
