//! Reads and writes metadata with ExifTool; see `tool` for how it is run.
use crate::{
    location::{self, Remove},
    safe,
    text::{self, Set, Stored, Texts},
    tool,
    track::Point,
};
use anyhow::{bail, Context, Result};
use serde_json::{value::RawValue, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn run(tool: &str, args: &[String]) -> Result<(String, String)> {
    let (out, messages) = tool::run(tool, args)?;
    Ok((String::from_utf8(out)?, messages))
}

/// Absolute paths cannot be mistaken for options or comments.
fn arg(path: &Path) -> Result<String> {
    Ok(std::path::absolute(path)?
        .to_str()
        .context("path is not UTF-8")?
        .to_owned())
}

fn read_json(tool: &str, path: &Path, tags: &[impl AsRef<str>]) -> Result<Value> {
    let mut args = vec!["-j".to_owned(), "-n".to_owned()];
    args.extend(tags.iter().map(|t| t.as_ref().to_owned()));
    args.push(arg(path)?);
    let v: Value = serde_json::from_str(&run(tool, &args)?.0)?;
    Ok(v[0].clone())
}

/// The version of ExifTool.
pub fn version(tool: &str) -> Result<String> {
    Ok(run(tool, &["-ver".to_owned()])?.0.trim().to_owned())
}

/// Capture time in Unix seconds and whether `fallback` supplied the offset.
pub fn taken(tool: &str, photo: &Path, fallback: Option<&str>) -> Result<(i64, bool)> {
    let info = read_info(tool, photo)?;
    let local = info.taken.context("no DateTimeOriginal")?;
    let stored = info.offset.as_deref();
    let offset = stored
        .or(fallback)
        .context("no time zone in photo; pass --offset")?;
    let (date, time) = local.split_once(' ').context("bad DateTimeOriginal")?;
    let stamp: jiff::Timestamp = format!("{}T{time}{offset}", date.replace(':', "-")).parse()?;
    Ok((stamp.as_second(), stored.is_none()))
}

/// Unix seconds of a capture time as stored in a photo (`YYYY:MM:DD HH:MM:SS`).
/// `zone` is an offset such as `+02:00` or a name such as `Europe/Berlin`,
/// whose summer time then applies by date.
pub fn instant(taken: &str, zone: &str) -> Result<i64> {
    let local = jiff::civil::DateTime::strptime("%Y:%m:%d %H:%M:%S", taken.trim())
        .with_context(|| format!("bad capture time {taken:?}"))?;
    Ok(self::zone(zone)?.to_timestamp(local)?.as_second())
}

/// A corrected capture time and, if the zone is known, its UTC offset. `slow` is the number of seconds
/// that the camera clock was behind. `zones` are the one the camera was set to and the one to store.
pub fn corrected(
    taken: &str,
    slow: i64,
    zones: Option<(&str, &str)>,
) -> Result<(String, Option<String>)> {
    const FORMAT: &str = "%Y:%m:%d %H:%M:%S";
    let local = jiff::civil::DateTime::strptime(FORMAT, taken.trim())
        .with_context(|| format!("bad capture time {taken:?}"))?;
    let shift = jiff::SignedDuration::from_secs(slow);
    let Some((from, to)) = zones else {
        return Ok((local.checked_add(shift)?.strftime(FORMAT).to_string(), None));
    };
    let time = self::zone(from)?.to_timestamp(local)?.checked_add(shift)?;
    let time = time.to_zoned_datetime(self::zone(to)?);
    Ok((
        time.strftime(FORMAT).to_string(),
        Some(time.strftime("%:z").to_string()),
    ))
}

/// `Z`, an offset or the name of a time zone.
pub(crate) fn zone(name: &str) -> Result<jiff::tz::TimeZone> {
    match name.trim() {
        "Z" => Ok(jiff::tz::TimeZone::UTC),
        z => jiff::fmt::temporal::DateTimeParser::new()
            .parse_time_zone(z)
            .with_context(|| format!("bad time zone {z:?}")),
    }
}

/// JPEG and TIFF receive the data themselves; everything else goes to an XMP sidecar.
fn target(photo: &Path) -> (PathBuf, bool) {
    let ext = photo
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "jpg" | "jpeg" | "tif" | "tiff") {
        (photo.to_path_buf(), false)
    } else {
        (photo.with_extension("xmp"), true)
    }
}

/// Whether `file` is the one that receives the data of `photo`.
pub fn written_to(photo: &Path, file: &Path) -> bool {
    target(photo).0 == file
}

/// The tags that hold editable texts, with their values as text.
fn stored(tool: &str, file: &Path, keys: &[&str]) -> Result<Stored> {
    let mut args = vec!["-j".to_owned(), "-n".into(), "-G1".into()];
    args.extend(keys.iter().map(|k| format!("-{k}")));
    args.push(arg(file)?);
    parse_tags(&run(tool, &args)?.0)
}

/// The tags to write for new texts.
fn plan_texts(tool: &str, photo: &Path, texts: &Texts) -> Result<Vec<Set>> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let (file, sidecar) = target(photo);
    if sidecar {
        let own = stored(tool, photo, &text::keys())?;
        for (id, _) in texts.iter().filter(|(_, v)| v.is_empty()) {
            if text::sources(id).iter().any(|k| own.contains_key(*k)) {
                bail!("the {id} is stored in the photo itself, and such files are never written; it can be replaced, but not removed");
            }
        }
    }
    let taken = match texts.contains_key("taken") || texts.contains_key("offset") {
        true => read_info(tool, photo)?.taken,
        false => None,
    };
    // A new sidecar takes over the XMP data of the photo, and ExifTool adds the storing time.
    let source = if file.exists() { &file } else { photo };
    let mut have = stored(tool, source, &text::keys())?;
    if let Some(time) = have.get("ExifIFD:CreateDate").filter(|_| sidecar).cloned() {
        have.entry("XMP-xmp:CreateDate".into()).or_insert(time);
    }
    text::plan(texts, sidecar, &have, taken.as_deref())
}

/// Every tag of every group, duplicates included, plus a hash of the image data.
fn snapshot(tool: &str, path: &Path) -> Result<Map<String, Value>> {
    match read_json(tool, path, &["-a", "-u", "-G1:4", "-all", "-ImageDataHash"])? {
        Value::Object(map) => Ok(map),
        _ => bail!("ExifTool returned no tags"),
    }
}

/// Tags that legitimately differ after a rewrite: file facts, derived values
/// and positions inside the file. The image data itself is covered by the hash.
fn may_change(key: &str, written: &[&str], removed: Option<Remove>) -> bool {
    let (group, tag) = group_and_tag(key);
    matches!(group, "SourceFile" | "System" | "Composite" | "ExifTool")
        || matches!(
            tag,
            "XMPToolkit"
                | "ExifByteOrder"
                | "CurrentIPTCDigest"
                // Of the IPTC format. Goes with the last text, even if a mark such as the character set stays.
                | "ApplicationRecordVersion"
                | "ThumbnailOffset"
                | "PreviewImageStart"
                | "JpgFromRawStart"
                | "OtherImageStart"
                | "MPImageStart"
                | "StripOffsets"
                | "TileOffsets"
        )
        || written.contains(&tag)
        || removed.is_some_and(|level| editable(group) && location::covers(level, key))
}

/// Groups whose tags ExifTool can remove one by one. Maker notes are not among them.
fn editable(group: &str) -> bool {
    matches!(group, "GPS" | "IPTC") || group.starts_with("XMP")
}

fn group_and_tag(key: &str) -> (&str, &str) {
    let group = key.split(':').next().unwrap_or("");
    (group, key.rsplit(':').next().unwrap_or(""))
}

/// Tags that a block of metadata must have. ExifTool drops the block, if after a removal only
/// these are left and hold their standard values.
fn is_filler(key: &str, after: &Map<String, Value>) -> bool {
    let (group, tag) = group_and_tag(key);
    let filler: &[&str] = match group {
        "IFD0" => &[
            "XResolution",
            "YResolution",
            "ResolutionUnit",
            "YCbCrPositioning",
        ],
        "GPS" => &["GPSVersionID"],
        _ => &[],
    };
    filler.contains(&tag) && !after.keys().any(|k| group_and_tag(k).0 == group)
}

/// `Copy1` and so on count tags of the same name in all groups, so they shift when one goes.
fn is_renumbered(key: &str, value: &Value, after: &Map<String, Value>) -> bool {
    after
        .iter()
        .any(|(k, v)| v == value && group_and_tag(k) == group_and_tag(key))
}

/// Fails if anything except the written tags was lost or altered.
fn check_kept(
    before: &Map<String, Value>,
    after: &Map<String, Value>,
    written: &[&str],
    removed: Option<Remove>,
    texts: &[Set],
) -> Result<()> {
    let fewer = removed.is_some() || texts.iter().any(|s| s.values.is_empty());
    let lost: Vec<_> = before
        .iter()
        .filter(|(k, v)| !may_change(k, written, removed) && after.get(*k) != Some(*v))
        .filter(|(k, _)| !texts.iter().any(|s| s.covers(k)))
        .filter(|(k, v)| !fewer || !is_filler(k, after) && !is_renumbered(k, v, after))
        .map(|(k, _)| k.as_str())
        .collect();
    if !lost.is_empty() {
        bail!("write would alter other data: {}", lost.join(", "));
    }
    Ok(())
}

/// Fails if the location is still there, except for what was written anew.
fn check_removed(after: &Map<String, Value>, written: &[&str], level: Remove) -> Result<()> {
    let left: Vec<_> = location::found(level, after)
        .into_iter()
        .filter(|k| {
            let (group, tag) = group_and_tag(k);
            editable(group) && !written.contains(&tag)
        })
        .collect();
    if !left.is_empty() {
        bail!("cannot remove {}", left.join(", "));
    }
    Ok(())
}

fn has_hash(tags: &Map<String, Value>) -> bool {
    tags.keys().any(|k| k.ends_with(":ImageDataHash"))
}

/// Where the camera pointed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Direction {
    /// Clockwise from true north.
    pub degrees: f64,
    /// Latitude and longitude of what was photographed.
    pub view: (f64, f64),
    /// Distance to it.
    pub metres: f64,
}

/// (group, tag, value as given to ExifTool with -n, i.e. without conversion)
type Want = Vec<(&'static str, &'static str, String)>;

fn want_position(p: &Point, sidecar: bool, want: &mut Want) {
    want.push(("XMP", "GPSLatitude", p.lat.to_string()));
    want.push(("XMP", "GPSLongitude", p.lon.to_string()));
    if !sidecar {
        let (ns, ew) = hemispheres(p.lat, p.lon);
        want.push(("EXIF", "GPSLatitude", p.lat.abs().to_string()));
        want.push(("EXIF", "GPSLatitudeRef", ns));
        want.push(("EXIF", "GPSLongitude", p.lon.abs().to_string()));
        want.push(("EXIF", "GPSLongitudeRef", ew));
    }
    if let Some(e) = p.ele {
        for group in groups(sidecar) {
            want.push((group, "GPSAltitude", e.abs().to_string()));
            want.push((group, "GPSAltitudeRef", u8::from(e < 0.0).to_string()));
        }
    }
}

/// Bearing and distance are written too, so that older ones cannot contradict the new view point.
fn want_direction(d: &Direction, sidecar: bool, want: &mut Want) {
    let (lat, lon) = d.view;
    want.push(("XMP", "GPSDestLatitude", lat.to_string()));
    want.push(("XMP", "GPSDestLongitude", lon.to_string()));
    if !sidecar {
        let (ns, ew) = hemispheres(lat, lon);
        want.push(("EXIF", "GPSDestLatitude", lat.abs().to_string()));
        want.push(("EXIF", "GPSDestLatitudeRef", ns));
        want.push(("EXIF", "GPSDestLongitude", lon.abs().to_string()));
        want.push(("EXIF", "GPSDestLongitudeRef", ew));
    }
    let degrees = ((d.degrees * 100.0).round() / 100.0).rem_euclid(360.0);
    let km = d.metres.round() / 1000.0;
    for group in groups(sidecar) {
        for (tag, value) in [
            ("GPSImgDirection", degrees.to_string()),
            ("GPSImgDirectionRef", "T".into()),
            ("GPSDestBearing", degrees.to_string()),
            ("GPSDestBearingRef", "T".into()),
            ("GPSDestDistance", km.to_string()),
            ("GPSDestDistanceRef", "K".into()),
        ] {
            want.push((group, tag, value));
        }
    }
}

fn groups(sidecar: bool) -> &'static [&'static str] {
    if sidecar {
        &["XMP"]
    } else {
        &["XMP", "EXIF"]
    }
}

fn hemispheres(lat: f64, lon: f64) -> (String, String) {
    (
        if lat < 0.0 { "S" } else { "N" }.into(),
        if lon < 0.0 { "W" } else { "E" }.into(),
    )
}

/// Where the data went.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub file: PathBuf,
    /// What the drive did not keep of the file itself, such as its date. The photo and its
    /// metadata are complete.
    pub lost: Vec<String>,
}

/// Writes the position and, if the photo does not store one, the UTC offset.
pub fn write_position(
    tool: &str,
    photo: &Path,
    p: &Point,
    offset: Option<&str>,
) -> Result<Written> {
    write(tool, photo, None, Some(p), None, offset, &Texts::new())
}

/// Writes on a checked copy that then replaces the file; see `safe`.
/// On any error or warning the original stays as it was.
/// Whatever is `None` or not among `texts` is left as it is in the photo. What `remove` names is removed first.
pub fn write(
    tool: &str,
    photo: &Path,
    remove: Option<Remove>,
    position: Option<&Point>,
    direction: Option<&Direction>,
    offset: Option<&str>,
    texts: &Texts,
) -> Result<Written> {
    let (file, sidecar) = target(photo);
    let written_to = |file, lost| Ok(Written { file, lost });
    let texts = plan_texts(tool, photo, texts)?;
    let mut want = Want::new();
    if let Some(p) = position {
        want_position(p, sidecar, &mut want);
    }
    if let Some(d) = direction {
        want_direction(d, sidecar, &mut want);
    }
    if let Some(o) = offset.filter(|_| !sidecar) {
        want.push(("EXIF", "OffsetTimeOriginal", o.to_owned()));
    }
    if want.is_empty() && texts.is_empty() {
        let Some(level) = remove else {
            bail!("nothing to write");
        };
        if !file.exists() || !holds_location(tool, &file, level)? {
            return written_to(file, Vec::new());
        }
    }
    // Without a sidecar there is nothing to remove from it.
    if want.is_empty() && !file.exists() && texts.iter().all(|s| s.values.is_empty()) {
        return written_to(file, Vec::new());
    }
    let removal = remove.map_or_else(Vec::new, |level| location::removal(level, sidecar));
    let written: Vec<&str> = want.iter().map(|w| w.1).collect();
    // Names of places can be written anew after the old ones were removed.
    let mut renewed = written.clone();
    renewed.extend(texts.iter().filter(|s| !s.values.is_empty()).map(Set::tag));
    let sets = || {
        want.iter()
            .map(|(g, t, v)| format!("-{g}:{t}={v}"))
            .chain(texts.iter().flat_map(Set::args))
    };

    let verify = |copy: &Path| -> Result<()> {
        for (group, tag, value) in &want {
            let got = read_json(tool, copy, &[&format!("-{group}:{tag}")])?[*tag].clone();
            let same = match (value.parse::<f64>(), got.as_f64()) {
                // 1e-6 degrees is about 0.1 m; altitude is stored to the centimetre or better.
                (Ok(a), Some(b)) => {
                    (a - b).abs()
                        < if tag.starts_with("GPSAltitude") {
                            0.01
                        } else {
                            1e-6
                        }
                }
                _ => got.as_str() == Some(value),
            };
            if !same {
                bail!("{group}:{tag} reads back as {got}, expected {value}");
            }
        }
        if !texts.is_empty() {
            let keys: Vec<_> = texts.iter().map(|s| s.key).collect();
            let got = stored(tool, copy, &keys)?;
            for Set { key, values } in &texts {
                let now = got.get(*key).map_or(&[][..], Vec::as_slice);
                if now != values {
                    bail!("{key} reads back as {now:?}, expected {values:?}");
                }
            }
        }
        Ok(())
    };
    let write = |mut args: Vec<String>| -> Result<()> {
        args.splice(0..0, ["-n".to_owned(), "-E".into()]);
        let (_, messages) = run(tool, &args)?;
        if !messages.is_empty() {
            bail!("ExifTool: {messages}");
        }
        Ok(())
    };

    let lost = if sidecar && !file.exists() {
        safe::create(&file, |new| {
            let mut args: Vec<String> = sets().collect();
            args.extend(["-o".to_owned(), arg(new)?, arg(photo)?]);
            write(args)?;
            // ExifTool also copies what the photo holds, which wins over the new values.
            let mut args = removal;
            args.extend(sets());
            args.extend(["-overwrite_original_in_place".to_owned(), arg(new)?]);
            write(args)?;
            if let Some(level) = remove {
                check_removed(&snapshot(tool, new)?, &renewed, level)?;
            }
            verify(new)
        })?;
        Vec::new()
    } else {
        safe::replace(&file, |copy| {
            let before = snapshot(tool, copy)?;
            if !sidecar && !has_hash(&before) {
                bail!("ExifTool cannot hash the image data; version 12.58 or newer is needed");
            }
            let mut args = removal;
            args.extend(sets());
            args.extend(["-overwrite_original_in_place".to_owned(), arg(copy)?]);
            write(args)?;
            verify(copy)?;
            let after = snapshot(tool, copy)?;
            if let Some(level) = remove {
                check_removed(&after, &renewed, level)?;
            }
            check_kept(&before, &after, &written, remove, &texts)
        })?
    };
    written_to(file, lost)
}

/// Whether a file tells where a photo was taken, also in pictures embedded in it.
fn holds_location(tool: &str, file: &Path, level: Remove) -> Result<bool> {
    let mut tags = vec!["-a".to_owned(), "-G1:3:4".into(), "-ee".into()];
    tags.extend(location::tags());
    let v = read_json(tool, file, &tags)?;
    Ok(v.as_object()
        .is_some_and(|tags| !location::found(level, tags).is_empty()))
}

/// The files of a photo that still tell where it was taken: the photo itself, its sidecars and
/// the originals kept of them. One that cannot be read is included, as nobody knows.
pub fn location_left(tool: &str, photo: &Path, level: Remove) -> Result<Vec<PathBuf>> {
    let mut appended = photo.as_os_str().to_owned();
    appended.push(".xmp");
    let mut files = Vec::new();
    for file in [
        photo.to_owned(),
        photo.with_extension("xmp"),
        appended.into(),
    ] {
        let original = safe::backup_path(&file)?;
        files.extend([file, original]);
    }
    files.retain(|f| f.exists() && holds_location(tool, f, level).unwrap_or(true));
    Ok(files)
}

/// What a browser needs to know about one photo.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub path: PathBuf,
    /// `DateTimeOriginal` as stored: local time, `YYYY:MM:DD HH:MM:SS`.
    pub taken: Option<String>,
    /// `OffsetTimeOriginal`, such as `+02:00`; many cameras do not store it.
    pub offset: Option<String>,
    /// Latitude and longitude in signed degrees.
    pub position: Option<(f64, f64)>,
    /// Metres above sea level.
    pub ele: Option<f64>,
    /// Where the camera pointed, in degrees clockwise from north.
    pub direction: Option<f64>,
    /// `direction` counts from magnetic instead of true north.
    pub magnetic: bool,
    /// The direction that a RAW file holds itself. It stays, because such files are never written.
    pub fixed_direction: Option<f64>,
    /// Latitude and longitude of what was photographed.
    pub view: Option<(f64, f64)>,
    /// Horizontal field of view in degrees, if the focal length and sensor size are known.
    pub fov: Option<f64>,
    /// Names of places, such as city and country.
    pub places: Vec<String>,
    /// Those that can be edited, by their field in `text`.
    pub names: BTreeMap<String, String>,
    /// There is a location that `write` can remove.
    pub removable: bool,
    /// A RAW file holds a location itself. It stays, because such files are never written.
    pub fixed: bool,
}

fn info(path: &Path, v: &Value) -> Info {
    let num = |k: &str| v[k].as_f64();
    let none = Map::new();
    let tags = v.as_object().unwrap_or(&none);
    Info {
        path: path.to_path_buf(),
        taken: v["DateTimeOriginal"].as_str().map(str::to_owned),
        offset: v["OffsetTimeOriginal"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        position: num("GPSLatitude").zip(num("GPSLongitude")),
        ele: num("GPSAltitude"),
        direction: num("GPSImgDirection").map(|d| d.rem_euclid(360.0)),
        magnetic: v["GPSImgDirectionRef"].as_str() == Some("M"),
        fixed_direction: None,
        view: num("GPSDestLatitude").zip(num("GPSDestLongitude")),
        // A focus distance may follow the angle.
        fov: num("FOV").or_else(|| v["FOV"].as_str()?.split(' ').next()?.parse().ok()),
        places: location::places(tags),
        names: location::names(tags),
        removable: !location::found(Remove::GpsAndPlaces, tags).is_empty(),
        fixed: false,
    }
}

/// Reads one photo. Position, direction and capture time of RAW and other files come from their sidecar if there is one.
pub fn read_info(tool: &str, photo: &Path) -> Result<Info> {
    // Without a group ExifTool prefers its composite values, which carry the sign of the
    // hemisphere reference. Sidecars have no composites for these; their own values are signed.
    let mut gps = location::tags();
    gps.extend(
        [
            "-GPSLatitude",
            "-GPSLongitude",
            "-Composite:GPSAltitude",
            "-GPSImgDirection",
            "-GPSImgDirectionRef",
            "-GPSDestLatitude",
            "-GPSDestLongitude",
        ]
        .map(str::to_owned),
    );
    let mut tags = [
        "-EXIF:DateTimeOriginal",
        "-EXIF:OffsetTimeOriginal",
        "-Composite:FOV",
    ]
    .map(str::to_owned)
    .to_vec();
    tags.extend_from_slice(&gps);
    let mut out = info(photo, &read_json(tool, photo, &tags)?);
    let (file, sidecar) = target(photo);
    if sidecar {
        (out.fixed, out.removable) = (out.removable, false);
        out.fixed_direction = out.direction;
    }
    if sidecar && file.exists() {
        gps.push("-XMP-exif:DateTimeOriginal".into());
        let side = info(photo, &read_json(tool, &file, &gps)?);
        if let Some((time, rest)) = side.taken.as_deref().and_then(text::split_time) {
            out.taken = Some(time.to_owned());
            // An offset may follow the fraction of a second.
            if let Some(at) = rest.find(['+', '-', 'Z']) {
                out.offset = Some(rest[at..].to_owned());
            }
        }
        if side.position.is_some() {
            (out.position, out.ele) = (side.position, side.ele);
        }
        if side.direction.is_some() {
            (out.direction, out.magnetic, out.view) = (side.direction, side.magnetic, side.view);
        }
        out.removable = side.removable;
        out.places.retain(|p| !side.places.contains(p));
        out.places.splice(0..0, side.places);
        out.names.extend(side.names);
    }
    Ok(out)
}

/// What is needed to show a small version of a photo.
#[derive(Debug, Clone, PartialEq)]
pub struct Thumbnail {
    /// The small JPEG that many cameras embed, as base64.
    pub jpeg: Option<String>,
    /// Width and height of the photo itself, before any rotation.
    pub size: Option<(f64, f64)>,
    /// EXIF orientation, 1 to 8.
    pub orientation: Option<u8>,
}

pub fn thumbnail(tool: &str, photo: &Path) -> Result<Thumbnail> {
    let tags = [
        "-b",
        "-ThumbnailImage",
        "-Composite:ImageSize",
        "-IFD0:Orientation",
    ];
    let v = read_json(tool, photo, &tags)?;
    let size = v["ImageSize"].as_str().and_then(|s| {
        let (w, h) = s.split_once([' ', 'x'])?;
        let (w, h): (f64, f64) = (w.parse().ok()?, h.parse().ok()?);
        (w > 0.0 && h > 0.0).then_some((w, h))
    });
    Ok(Thumbnail {
        jpeg: binary(&v["ThumbnailImage"]),
        size,
        orientation: v["Orientation"].as_u64().and_then(|o| o.try_into().ok()),
    })
}

/// Another JPEG embedded in a photo, such as `PreviewImage`.
pub fn embedded(tool: &str, photo: &Path, tag: &str) -> Result<Option<Vec<u8>>> {
    let (jpeg, _) = tool::run(tool, &["-b".to_owned(), format!("-{tag}"), arg(photo)?])?;
    Ok(jpeg.starts_with(&[0xFF, 0xD8]).then_some(jpeg))
}

fn binary(v: &Value) -> Option<String> {
    v.as_str()?.strip_prefix("base64:").map(str::to_owned)
}

/// Every tag of a photo by name, formatted for reading, lists with one text per entry. Where a name occurs more than once,
/// ExifTool picks the value. XMP of a sidecar replaces the photo's own.
pub fn metadata(tool: &str, photo: &Path) -> Result<BTreeMap<String, Vec<String>>> {
    let read = |file: &Path, tags: &str| -> Result<BTreeMap<String, Vec<String>>> {
        let args = ["-j".to_owned(), tags.to_owned(), arg(file)?];
        parse_tags(&run(tool, &args)?.0)
    };
    let mut out = read(photo, "-all")?;
    let (file, sidecar) = target(photo);
    if sidecar && file.exists() {
        out.extend(read(&file, "-XMP:all")?);
    }
    Ok(out)
}

fn parse_tags(json: &str) -> Result<BTreeMap<String, Vec<String>>> {
    // Raw values, because a number such as 1.10 has to stay as ExifTool wrote it.
    let files: Vec<BTreeMap<String, &RawValue>> = serde_json::from_str(json)?;
    let tags = files.into_iter().next().context("no tags")?;
    Ok(tags
        .into_iter()
        .filter(|(name, _)| name != "SourceFile")
        .map(|(name, value)| (name, texts(value)))
        .filter(|(_, v)| {
            v.iter().any(|v| !v.trim().is_empty())
                && !v.iter().any(|v| v.starts_with("(Binary data "))
        })
        .collect())
}

fn texts(value: &RawValue) -> Vec<String> {
    let raw = value.get();
    if let Ok(s) = serde_json::from_str::<String>(raw) {
        vec![s]
    } else if let Ok(list) = serde_json::from_str::<Vec<&RawValue>>(raw) {
        list.into_iter().flat_map(texts).collect()
    } else {
        vec![raw.to_owned()]
    }
}

/// A JPEG of the photo that is large enough to look at: the file itself or, for other
/// formats, the largest JPEG that the camera embedded.
pub fn preview(tool: &str, photo: &Path) -> Result<Option<Vec<u8>>> {
    let ext = photo.extension().and_then(|e| e.to_str()).unwrap_or("");
    if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
        return Ok(Some(std::fs::read(photo)?));
    }
    let tags: Vec<String> = EMBEDDED.iter().map(|t| format!("-{t}")).collect();
    let mut wanted: Vec<&str> = tags.iter().map(String::as_str).collect();
    wanted.push("-Orientation");
    let v = read_json(tool, photo, &wanted)?;
    for tag in by_size(&v) {
        if let Some(jpeg) = embedded(tool, photo, tag)? {
            return Ok(Some(orient(jpeg, v["Orientation"].as_u64())));
        }
    }
    Ok(None)
}

/// Where cameras put JPEGs. Which one is the largest differs between them.
const EMBEDDED: [&str; 5] = [
    "JpgFromRaw",
    "JpgFromRaw2",
    "PreviewImage",
    "OtherImage",
    "ThumbnailImage",
];

/// The embedded images that the photo has, the largest first. Without `-b`, ExifTool tells
/// only their size: `(Binary data 901 bytes, use -b option to extract)`.
fn by_size(v: &Value) -> Vec<&'static str> {
    let size = |tag: &str| -> Option<u64> {
        let text = v[tag].as_str()?.strip_prefix("(Binary data ")?;
        text.split(' ').next()?.parse().ok()
    };
    let mut found: Vec<_> = EMBEDDED
        .iter()
        .filter_map(|&t| Some((size(t)?, t)))
        .collect();
    found.sort_by_key(|&(size, _)| std::cmp::Reverse(size));
    found.into_iter().map(|(_, tag)| tag).collect()
}

/// Embedded previews often leave the orientation to the file around them. This adds it to a
/// JPEG that has no Exif data of its own, so that every viewer turns it the right way up.
fn orient(jpeg: Vec<u8>, orientation: Option<u64>) -> Vec<u8> {
    let turn = match orientation {
        Some(o @ 2..=8) => o as u8,
        _ => return jpeg,
    };
    if has_exif(&jpeg) {
        return jpeg;
    }
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1, 0, 34];
    out.extend(b"Exif\0\0MM\0*\0\0\0\x08"); // big-endian TIFF, directory at byte 8
    out.extend([0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, turn, 0, 0]); // Orientation, one SHORT
    out.extend([0, 0, 0, 0]); // no further directory
    out.extend(&jpeg[2..]);
    out
}

fn has_exif(jpeg: &[u8]) -> bool {
    let mut at = 2;
    // Walk the segments up to the start of the image data.
    while let Some(&[0xFF, kind, high, low]) = jpeg.get(at..at + 4) {
        if kind == 0xDA {
            break;
        }
        if kind == 0xE1 && jpeg[at + 4..].starts_with(b"Exif\0") {
            return true;
        }
        at += 2 + usize::from(u16::from_be_bytes([high, low]));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_the_largest_embedded_image() {
        let data = |n| format!("(Binary data {n} bytes, use -b option to extract)");
        let v = serde_json::json!({
            "JpgFromRaw": data(400_000), "JpgFromRaw2": data(9_000_000), "ThumbnailImage": data(901),
        });
        assert_eq!(by_size(&v), ["JpgFromRaw2", "JpgFromRaw", "ThumbnailImage"]);
    }

    #[test]
    fn capture_times_follow_the_zone() {
        let at = |taken, zone| instant(taken, zone).unwrap();
        let summer = "2026:07:01 12:00:00";
        assert_eq!(at(summer, "+02:00"), at("2026:07:01 10:00:00", "Z"));
        assert_eq!(at(summer, "Europe/Berlin"), at(summer, "+02:00"));
        let winter = "2026:01:01 12:00:00";
        assert_eq!(at(winter, "Europe/Berlin"), at(winter, "+01:00"));
        assert_eq!(at(winter, "-03:30") - at(winter, "UTC"), 12_600);
        assert!(instant("0000:00:00 00:00:00", "UTC").is_err());
        assert!(instant(summer, "Nowhere/Land").is_err());
    }

    #[test]
    fn corrects_times() {
        let taken = "2026:07:31 23:30:00";
        let berlin = "Europe/Berlin";
        let to = |slow, zones| {
            let (time, offset) = corrected(taken, slow, zones).unwrap();
            format!("{time}{}", offset.unwrap_or_default())
        };
        assert_eq!(to(3600, None), "2026:08:01 00:30:00");
        assert_eq!(to(-86_400, None), "2026:07:30 23:30:00");
        assert_eq!(
            to(0, Some((berlin, "Asia/Tokyo"))),
            "2026:08:01 06:30:00+09:00"
        );
        assert_eq!(to(0, Some((berlin, berlin))), "2026:07:31 23:30:00+02:00");
        assert_eq!(to(0, Some(("Z", "-03:30"))), "2026:07:31 20:00:00-03:30");
        assert!(corrected("0000:00:00 00:00:00", 0, None).is_err());
    }

    #[test]
    fn keeps_metadata_values_as_written() {
        let json = r#"[{"SourceFile": "a.jpg", "Software": 1.10, "Keywords": ["Meer", 2026],
            "Title": "\"A\"", "Artist": " ", "ThumbnailImage": "(Binary data 9 bytes, use -b option to extract)"}]"#;
        let tags = parse_tags(json).unwrap();
        let tags: Vec<_> = tags
            .iter()
            .map(|(k, v)| (k.as_str(), v.join("|")))
            .collect();
        assert_eq!(
            tags,
            [
                ("Keywords", "Meer|2026".to_owned()),
                ("Software", "1.10".into()),
                ("Title", "\"A\"".into())
            ]
        );
    }

    #[test]
    fn adds_a_missing_orientation() {
        let plain = vec![0xFF, 0xD8, 0xFF, 0xDB, 0, 3, 0, 0xFF, 0xDA, 0, 2];
        assert_eq!(orient(plain.clone(), Some(1)), plain);
        assert_eq!(orient(plain.clone(), None), plain);
        let turned = orient(plain.clone(), Some(6));
        assert!(has_exif(&turned));
        assert_eq!(turned[38..], plain[2..]);
        // One that is there already wins.
        assert_eq!(orient(turned.clone(), Some(8)), turned);
        assert!(!has_exif(&[0xFF, 0xD8, 0xFF]));
    }
}
