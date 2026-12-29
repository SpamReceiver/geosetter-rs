//! Importers for GPX, KML, GeoJSON and CSV, all producing one point list.
use anyhow::{bail, Context, Result};
use jiff::Timestamp;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub time: i64, // Unix seconds, UTC
    pub lat: f64,
    pub lon: f64,
    pub ele: Option<f64>,
}

/// The file name extensions of the formats that `load` reads.
pub const EXTENSIONS: [&str; 5] = ["gpx", "kml", "json", "geojson", "csv"];

pub struct CsvColumns {
    pub time: String,
    pub lat: String,
    pub lon: String,
    pub ele: Option<String>,
    pub delimiter: u8,
    /// For times that lack `Z` and an offset: an offset or a name such as `Europe/Berlin`.
    /// Without it, such times are rejected.
    pub zone: Option<String>,
}

/// What a CSV file looks like, for choosing its columns.
#[derive(Debug, Default)]
pub struct CsvLayout {
    pub names: Vec<String>,
    /// The first lines below the header.
    pub rows: Vec<Vec<String>>,
    /// Columns recognised by their name.
    pub time: Option<String>,
    pub lat: Option<String>,
    pub lon: Option<String>,
    pub ele: Option<String>,
    pub delimiter: u8,
}

fn point(time: &str, lat: f64, lon: f64, ele: Option<f64>) -> Result<Point> {
    at(instant(time, None)?, lat, lon, ele)
}

fn at(time: i64, lat: f64, lon: f64, ele: Option<f64>) -> Result<Point> {
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        bail!("coordinate out of range: {lat}, {lon}");
    }
    Ok(Point {
        time,
        lat,
        lon,
        ele,
    })
}

/// Unix seconds. A time without `Z` and offset needs a `zone`.
fn instant(time: &str, zone: Option<&str>) -> Result<i64> {
    let text = time.trim();
    if let Ok(stamp) = text.parse::<Timestamp>() {
        return Ok(stamp.as_second());
    }
    let local = local(text).with_context(|| format!("bad time {time:?}"))?;
    let zone = zone.with_context(|| format!("time {time:?} has no time zone"))?;
    Ok(crate::exif::zone(zone)?.to_timestamp(local)?.as_second())
}

/// Year first, or with dots day first. The two orders with slashes cannot be told apart.
fn local(text: &str) -> Option<jiff::civil::DateTime> {
    const FORMATS: [&str; 4] = [
        "%Y/%m/%d %H:%M:%S%.f",
        "%Y/%m/%d %H:%M",
        "%d.%m.%Y %H:%M:%S%.f",
        "%d.%m.%Y %H:%M",
    ];
    // Only a date would silently mean midnight.
    if !text.contains(':') {
        return None;
    }
    text.parse().ok().or_else(|| {
        FORMATS
            .iter()
            .find_map(|f| jiff::civil::DateTime::strptime(f, text).ok())
    })
}

impl CsvLayout {
    /// Recognises the delimiter and common English and German column names.
    pub fn read(text: &str) -> Result<Self> {
        const ROWS: usize = 3;
        let header = text.lines().next().unwrap_or("");
        let delimiter = b",;\t"
            .iter()
            .copied()
            .max_by_key(|d| header.bytes().filter(|b| b == d).count())
            .unwrap_or(b',');
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .has_headers(false)
            .flexible(true)
            .from_reader(text.as_bytes());
        let mut lines = reader
            .records()
            .take(ROWS + 1)
            .map(|line| Ok(line?.iter().map(|v| v.trim().to_owned()).collect()));
        let names: Vec<String> = lines.next().transpose()?.unwrap_or_default();
        let rows = lines.collect::<Result<_>>()?;
        let find = |known: &[&str]| {
            names
                .iter()
                .find(|n| known.contains(&n.to_lowercase().as_str()))
                .cloned()
        };
        Ok(Self {
            time: find(&["time", "timestamp", "datetime", "utc", "zeit"]),
            lat: find(&["lat", "latitude", "breite", "breitengrad"]),
            lon: find(&[
                "lon",
                "lng",
                "long",
                "longitude",
                "laenge",
                "länge",
                "längengrad",
            ]),
            ele: find(&["ele", "elevation", "alt", "altitude", "hoehe", "höhe"]),
            names,
            rows,
            delimiter,
        })
    }

    /// The columns, if all that are needed were recognised.
    pub fn columns(&self) -> Result<CsvColumns> {
        let need = |what: &str, found: &Option<String>| {
            found.clone().with_context(|| {
                format!(
                    "no {what} column found; the file has: {}",
                    self.names.join(", ")
                )
            })
        };
        Ok(CsvColumns {
            time: need("time", &self.time)?,
            lat: need("latitude", &self.lat)?,
            lon: need("longitude", &self.lon)?,
            ele: self.ele.clone(),
            delimiter: self.delimiter,
            zone: None,
        })
    }

    /// Whether the file can be loaded without asking for its columns or its time zone.
    pub fn is_clear(&self) -> bool {
        let Ok(columns) = self.columns() else {
            return false;
        };
        let time = self.names.iter().position(|n| *n == columns.time);
        let first = self.rows.first().zip(time).and_then(|(row, i)| row.get(i));
        // An empty file is for `load` to report.
        first.is_none_or(|t| instant(t, None).is_ok())
    }
}

/// Reads the header and the first lines of a CSV file; `None` for other formats.
pub fn csv_layout(path: &Path) -> Result<Option<CsvLayout>> {
    if extension(path) != "csv" {
        return Ok(None);
    }
    CsvLayout::read(&read_text(path)?).map(Some)
}

fn extension(path: &Path) -> String {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    ext.to_ascii_lowercase()
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        // Spreadsheets often save CSV files in the Windows character set of Western Europe.
        Err(e) if extension(path) == "csv" => e.as_bytes().iter().map(|&b| b as char).collect(),
        Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
    };
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}

/// The track files directly in a folder, sorted by name.
pub fn files(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let hidden = entry.file_name().to_string_lossy().starts_with('.');
        let path = entry.path();
        if !hidden && EXTENSIONS.contains(&extension(&path).as_str()) && path.is_file() {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

/// Without `csv`, the columns of a CSV file are detected from its header.
pub fn load(path: &Path, csv: Option<&CsvColumns>) -> Result<Vec<Point>> {
    let text = read_text(path)?;
    let text = text.as_str();
    let ext = extension(path);
    let mut points = match ext.as_str() {
        "gpx" => gpx(text)?,
        "kml" => kml(text)?,
        "json" | "geojson" => geojson(text)?,
        "csv" => match csv {
            Some(cols) => from_csv(text, cols)?,
            None => from_csv(text, &CsvLayout::read(text)?.columns()?)?,
        },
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
        let time = instant(&row[t], cols.zone.as_deref())?;
        let ele = el
            .and_then(|i| row.get(i))
            .filter(|s| !s.trim().is_empty())
            .map(number)
            .transpose()?;
        out.push(at(time, number(&row[la])?, number(&row[lo])?, ele)?);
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

/// Bridges the time from the end of a track to the start of the next one, for loggers that start a
/// new file now and then. Other tracks may cover that time as well.
fn joints(tracks: &[&[Point]]) -> Vec<[Point; 2]> {
    // Starts come first where both are at the same time, as there is nothing to bridge.
    let mut edges: Vec<(bool, Point)> = tracks
        .iter()
        .filter_map(|t| Some([(false, *t.first()?), (true, *t.last()?)]))
        .flatten()
        .collect();
    edges.sort_by_key(|(is_end, p)| (p.time, *is_end));
    edges
        .windows(2)
        .filter(|w| w[0].0 && !w[1].0)
        .map(|w| [w[0].1, w[1].1])
        .collect()
}

/// Like `locate`, for several tracks that may overlap. Of those that cover the time, the one whose
/// points lie closest around it counts, and so does a bridge between two tracks. Also returns the
/// index of the track; `None` for a bridge.
pub fn locate_any(tracks: &[&[Point]], time: i64, max_gap: i64) -> Option<(Option<usize>, Point)> {
    // Seconds between the points around `time`.
    let spacing = |points: &[Point]| {
        let next = points.partition_point(|p| p.time < time);
        match points[next].time {
            t if t == time => 0,
            t => t - points[next - 1].time,
        }
    };
    let bridges = joints(tracks);
    let own = tracks.iter().enumerate().map(|(i, t)| (Some(i), *t));
    own.chain(bridges.iter().map(|b| (None, b.as_slice())))
        .filter_map(|(i, points)| {
            let at = locate(points, time, max_gap)?;
            Some((spacing(points), (i, at)))
        })
        .min_by_key(|(spacing, _)| *spacing) // the first of equals
        .map(|(_, found)| found)
}

/// When the tracks passed a place, and how many metres away.
///
/// If it came by more than once, the pass closest in time to `near` counts.
/// Gaps longer than `max_gap` are not bridged, as in `locate`.
pub fn time_at(
    tracks: &[&[Point]],
    (lat, lon): (f64, f64),
    near: i64,
    max_gap: i64,
) -> Option<(i64, f64)> {
    const METRES_PER_DEGREE: f64 = 111_195.0;
    /// Passes this much farther away than the closest one still count.
    const SAME_PLACE: f64 = 25.0;
    // Flat map around the place; exact enough where the distance is small.
    let flat = |p: &Point| {
        let east = (p.lon - lon + 540.0).rem_euclid(360.0) - 180.0;
        (
            east * lat.to_radians().cos() * METRES_PER_DEGREE,
            (p.lat - lat) * METRES_PER_DEGREE,
        )
    };
    let singles = tracks.iter().copied().flatten().map(|p| {
        let (x, y) = flat(p);
        (p.time, x.hypot(y))
    });
    let between = joints(tracks);
    let legs = tracks
        .iter()
        .copied()
        .chain(between.iter().map(|j| j.as_slice()))
        .flat_map(|points| points.windows(2))
        .filter(|w| w[1].time - w[0].time <= max_gap)
        .map(|w| {
            let ((ax, ay), (bx, by)) = (flat(&w[0]), flat(&w[1]));
            let (dx, dy) = (bx - ax, by - ay);
            let length = dx * dx + dy * dy;
            let f = if length > 0.0 {
                (-(ax * dx + ay * dy) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let time = w[0].time + ((w[1].time - w[0].time) as f64 * f).round() as i64;
            (time, (ax + dx * f).hypot(ay + dy * f))
        });
    let passes: Vec<_> = singles.chain(legs).collect();
    let closest = passes.iter().map(|p| p.1).min_by(f64::total_cmp)?;
    passes
        .into_iter()
        .filter(|p| p.1 <= closest + SAME_PLACE)
        .min_by_key(|p| (p.0 - near).abs())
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
    fn finds_the_pass_closest_in_time() {
        // Out and back along the same road.
        let t = [p(0, 50.0, 10.0), p(100, 50.0, 10.1), p(200, 50.0, 10.0)];
        let place = (50.0, 10.05);
        let (time, metres) = time_at(&[&t], place, 0, 300).unwrap();
        assert!((time - 50).abs() <= 1 && metres < 1.0, "{time} {metres}");
        let (time, _) = time_at(&[&t], place, 1000, 300).unwrap();
        assert!((time - 150).abs() <= 1, "{time}");
        // Not bridged: only the recorded points count.
        let (_, metres) = time_at(&[&t], place, 0, 10).unwrap();
        assert!(metres > 3000.0);
        assert!(time_at(&[], place, 0, 300).is_none());
    }

    #[test]
    fn keeps_overlapping_tracks_apart() {
        // Two people at the same time, far from each other; the second recorded more often.
        let a = [p(0, 10.0, 0.0), p(100, 10.0, 0.0), p(200, 10.0, 0.0)];
        let b = [p(90, 50.0, 0.0), p(110, 50.0, 0.0), p(130, 50.0, 0.0)];
        let at = |tracks: &[&[Point]], time| {
            locate_any(tracks, time, 100).map(|(i, point)| (i, point.lat))
        };
        assert_eq!(at(&[&a, &b], 50), Some((Some(0), 10.0)));
        assert_eq!(at(&[&a, &b], 120), Some((Some(1), 50.0)));
        assert_eq!(at(&[&a, &b], 100), Some((Some(0), 10.0))); // exactly on a point
        assert_eq!(at(&[&a, &b], 201), None);
        assert_eq!(at(&[], 0), None);
        // Nobody was half-way between them.
        let (_, metres) = time_at(&[&a, &b], (30.0, 0.0), 0, 100).unwrap();
        assert!(metres > 2_000_000.0, "{metres}");
    }

    #[test]
    fn joins_tracks_that_follow_each_other() {
        let a = [p(0, 10.0, 0.0), p(10, 11.0, 0.0)];
        let b = [p(20, 13.0, 0.0), p(30, 14.0, 0.0)];
        // The order of the files does not matter.
        let (track, point) = locate_any(&[&b, &a], 15, 10).unwrap();
        assert_eq!((track, point.lat), (None, 12.0));
        assert!(locate_any(&[&b, &a], 15, 9).is_none());
        let (time, metres) = time_at(&[&b, &a], (12.0, 0.0), 0, 10).unwrap();
        assert!(time == 15 && metres < 1.0, "{time} {metres}");
        // A longer track with points farther apart does not get in between, one with closer points does.
        let at = |other: &[Point]| locate_any(&[&a, &b, other], 15, 60).unwrap();
        assert_eq!(at(&[p(0, 50.0, 0.0), p(40, 50.0, 0.0)]), (None, point));
        let close = [p(0, 50.0, 0.0), p(14, 50.0, 0.0), p(16, 50.0, 0.0)];
        assert_eq!(at(&close).0, Some(2));
    }

    #[test]
    fn detects_csv_columns() {
        let text = "Zeit;Breite;Länge;Höhe\n2026-05-01T10:00:00Z;1,5;2,5;300\n";
        let points = from_csv(text, &CsvLayout::read(text).unwrap().columns().unwrap()).unwrap();
        assert_eq!(
            (points[0].lat, points[0].lon, points[0].ele),
            (1.5, 2.5, Some(300.0))
        );
        assert!(CsvLayout::read("a,b,c\n").unwrap().columns().is_err());
    }

    #[test]
    fn asks_about_unclear_csv_files() {
        let clear = |text| CsvLayout::read(text).unwrap().is_clear();
        assert!(clear("time,lat,lon\n2026-05-01T10:00:00Z,1,2\n"));
        assert!(clear("time,lat,lon\n"));
        assert!(!clear("time,lat,lon\n2026-05-01 10:00:00,1,2\n"));
        assert!(!clear("when,lat,lon\n2026-05-01T10:00:00Z,1,2\n"));
        let layout = CsvLayout::read("Wann;Nord;Länge\n1;2;3\n4;5\n").unwrap();
        assert_eq!(layout.names, ["Wann", "Nord", "Länge"]);
        assert_eq!(layout.rows[1], ["4", "5"]);
        assert_eq!((layout.lat, layout.lon), (None, Some("Länge".into())));
    }

    #[test]
    fn csv_times_need_a_zone() {
        let read = |time: &str, zone: Option<&str>| {
            let cols = CsvColumns {
                time: "Wann".into(),
                lat: "N".into(),
                lon: "E".into(),
                ele: None,
                delimiter: b';',
                zone: zone.map(Into::into),
            };
            from_csv(&format!("Wann;N;E\n{time};1,5;2\n"), &cols).map(|p| p[0].time)
        };
        let expected = read("2026-05-01T10:00:00Z", None).unwrap();
        for time in [
            "2026-05-01 12:00:00",
            "2026-05-01T12:00:00.5",
            "2026/05/01 12:00:00",
            "01.05.2026 12:00:00",
            "01.05.2026 12:00",
        ] {
            assert_eq!(
                read(time, Some("Europe/Berlin")).unwrap(),
                expected,
                "{time}"
            );
            assert!(read(time, None).is_err(), "{time}");
        }
        // An offset in the file wins.
        let own = read("2026-05-01T10:00:00Z", Some("+05:00"));
        assert_eq!(own.unwrap(), expected);
        // Neither a date alone nor an unclear order of day and month is guessed.
        assert!(read("2026-05-01", Some("Z")).is_err());
        assert!(read("05/01/2026 12:00:00", Some("Z")).is_err());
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
            zone: None,
        };
        let csv_points = from_csv("t;y;x\n2026-05-01T10:00:00Z;1,0;2,0\n", &cols).unwrap();
        assert_eq!(gpx_points, kml_points);
        assert_eq!(gpx_points, json_points);
        assert_eq!(gpx_points, csv_points);
    }
}
