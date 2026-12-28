//! Importers for GPX, KML, GeoJSON and CSV, all producing one point list.
use anyhow::{bail, Context, Result};
use jiff::Timestamp;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub time: i64, // Unix seconds, UTC
    pub lat: f64,
    pub lon: f64,
    pub ele: Option<f64>,
}

pub struct CsvColumns {
    pub time: String,
    pub lat: String,
    pub lon: String,
    pub ele: Option<String>,
    pub delimiter: u8,
}

/// Times must carry `Z` or an offset; local times are rejected.
fn point(time: &str, lat: f64, lon: f64, ele: Option<f64>) -> Result<Point> {
    let time: Timestamp = time
        .trim()
        .parse()
        .with_context(|| format!("bad time {time:?}"))?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        bail!("coordinate out of range: {lat}, {lon}");
    }
    Ok(Point {
        time: time.as_second(),
        lat,
        lon,
        ele,
    })
}

pub fn load(path: &Path, csv: &CsvColumns) -> Result<Vec<Point>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let text = text.trim_start_matches('\u{feff}');
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut points = match ext.as_str() {
        "gpx" => gpx(text)?,
        "kml" => kml(text)?,
        "json" | "geojson" => geojson(text)?,
        "csv" => from_csv(text, csv)?,
        _ => bail!("unsupported track format: {ext:?}"),
    };
    points.sort_by_key(|p| p.time);
    Ok(points)
}

fn gpx(text: &str) -> Result<Vec<Point>> {
    let doc = roxmltree::Document::parse(text)?;
    let mut out = Vec::new();
    for n in doc
        .descendants()
        .filter(|n| matches!(n.tag_name().name(), "trkpt" | "wpt"))
    {
        let child = |name| {
            n.children()
                .find(|c| c.tag_name().name() == name)
                .and_then(|c| c.text())
        };
        let Some(time) = child("time") else { continue };
        let lat = n.attribute("lat").context("missing lat")?.parse()?;
        let lon = n.attribute("lon").context("missing lon")?.parse()?;
        out.push(point(
            time,
            lat,
            lon,
            child("ele").map(|e| e.trim().parse()).transpose()?,
        )?);
    }
    Ok(out)
}

/// Reads timed `gx:Track` elements (paired `when` and `gx:coord` lists).
fn kml(text: &str) -> Result<Vec<Point>> {
    let doc = roxmltree::Document::parse(text)?;
    let mut out = Vec::new();
    for track in doc.descendants().filter(|n| n.tag_name().name() == "Track") {
        let texts = |name: &'static str| {
            track
                .children()
                .filter(move |c| c.tag_name().name() == name)
                .map(|c| c.text().unwrap_or(""))
        };
        if texts("when").count() != texts("coord").count() {
            bail!("KML track has unequal numbers of times and coordinates");
        }
        for (when, coord) in texts("when").zip(texts("coord")) {
            let v: Vec<f64> = coord
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<_, _>>()?;
            if v.len() < 2 {
                bail!("bad KML coordinate {coord:?}");
            }
            out.push(point(when, v[1], v[0], v.get(2).copied())?);
        }
    }
    Ok(out)
}

/// Point features with `properties.time`, or LineStrings with `properties.coordTimes`.
fn geojson(text: &str) -> Result<Vec<Point>> {
    use serde_json::Value;
    let root: Value = serde_json::from_str(text)?;
    let features = match root["features"].as_array() {
        Some(list) => list.iter().collect(),
        None => vec![&root],
    };
    let mut out = Vec::new();
    for f in features {
        let (geometry, props) = (&f["geometry"], &f["properties"]);
        let mut add = |c: &Value, time: &str| -> Result<()> {
            let lon = c[0].as_f64().context("bad longitude")?;
            let lat = c[1].as_f64().context("bad latitude")?;
            out.push(point(time, lat, lon, c[2].as_f64())?);
            Ok(())
        };
        match geometry["type"].as_str() {
            Some("Point") => {
                if let Some(t) = props["time"].as_str() {
                    add(&geometry["coordinates"], t)?;
                }
            }
            Some("LineString") => {
                let coords = geometry["coordinates"]
                    .as_array()
                    .context("no coordinates")?;
                if let Some(times) = props["coordTimes"].as_array() {
                    if times.len() != coords.len() {
                        bail!("coordTimes length differs from coordinates");
                    }
                    for (c, t) in coords.iter().zip(times) {
                        add(c, t.as_str().context("time is not text")?)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

fn from_csv(text: &str, cols: &CsvColumns) -> Result<Vec<Point>> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(cols.delimiter)
        .from_reader(text.as_bytes());
    let headers = reader.headers()?.clone();
    let index = |name: &str| {
        headers
            .iter()
            .position(|h| h.trim() == name)
            .with_context(|| format!("column {name:?} not found in {headers:?}"))
    };
    let (t, la, lo) = (index(&cols.time)?, index(&cols.lat)?, index(&cols.lon)?);
    let el = cols.ele.as_deref().map(index).transpose()?;
    // Accept a decimal comma, common in semicolon-separated files.
    let number = |s: &str| {
        s.trim()
            .replace(',', ".")
            .parse::<f64>()
            .with_context(|| format!("bad number {s:?}"))
    };
    let mut out = Vec::new();
    for row in reader.records() {
        let row = row?;
        let ele = el
            .and_then(|i| row.get(i))
            .filter(|s| !s.trim().is_empty())
            .map(number)
            .transpose()?;
        out.push(point(&row[t], number(&row[la])?, number(&row[lo])?, ele)?);
    }
    Ok(out)
}

/// Linear interpolation; `None` outside the track or across gaps longer than `max_gap`.
pub fn locate(points: &[Point], time: i64, max_gap: i64) -> Option<Point> {
    let i = points.partition_point(|p| p.time < time);
    let next = points.get(i)?;
    if next.time == time {
        return Some(*next);
    }
    let prev = points.get(i.checked_sub(1)?)?;
    if next.time - prev.time > max_gap {
        return None;
    }
    let f = (time - prev.time) as f64 / (next.time - prev.time) as f64;
    let mix = |a: f64, b: f64| a + (b - a) * f;
    // Take the short way across the date line.
    let delta = (next.lon - prev.lon + 540.0).rem_euclid(360.0) - 180.0;
    let lon = (prev.lon + delta * f + 540.0).rem_euclid(360.0) - 180.0;
    Some(Point {
        time,
        lat: mix(prev.lat, next.lat),
        lon,
        ele: prev.ele.zip(next.ele).map(|(a, b)| mix(a, b)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(time: i64, lat: f64, lon: f64) -> Point {
        Point {
            time,
            lat,
            lon,
            ele: None,
        }
    }

    #[test]
    fn interpolates_and_respects_gaps() {
        let t = [p(0, 10.0, 179.0), p(10, 20.0, -179.0)];
        let mid = locate(&t, 5, 60).unwrap();
        assert_eq!((mid.lat, mid.lon.abs()), (15.0, 180.0));
        assert!(locate(&t, 5, 5).is_none());
        assert!(locate(&t, 11, 60).is_none());
    }

    #[test]
    fn formats_agree() {
        let gpx_points = gpx(r#"<gpx><trk><trkseg><trkpt lat="1" lon="2"><time>2026-05-01T10:00:00Z</time></trkpt></trkseg></trk></gpx>"#).unwrap();
        let kml_points = kml(r#"<kml xmlns:gx="http://www.google.com/kml/ext/2.2"><gx:Track><when>2026-05-01T10:00:00Z</when><gx:coord>2 1</gx:coord></gx:Track></kml>"#).unwrap();
        let json_points = geojson(r#"{"type":"Feature","properties":{"time":"2026-05-01T12:00:00+02:00"},"geometry":{"type":"Point","coordinates":[2,1]}}"#).unwrap();
        let cols = CsvColumns {
            time: "t".into(),
            lat: "y".into(),
            lon: "x".into(),
            ele: None,
            delimiter: b';',
        };
        let csv_points = from_csv("t;y;x\n2026-05-01T10:00:00Z;1,0;2,0\n", &cols).unwrap();
        assert_eq!(gpx_points, kml_points);
        assert_eq!(gpx_points, json_points);
        assert_eq!(gpx_points, csv_points);
    }
}
