//! ExifTool access. Arguments go through stdin, never through a shell.
use crate::{safe, track::Point};
use anyhow::{bail, Context, Result};
use serde_json::{Map, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn run(tool: &str, args: &[String]) -> Result<(String, String)> {
    if args.iter().any(|a| a.contains(['\n', '\r'])) {
        bail!("line break in ExifTool argument");
    }
    let mut command = Command::new(tool);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: otherwise the desktop app flashes a console for every call.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .args(["-charset", "filename=utf8", "-@", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("cannot start {tool}"))?;
    child
        .stdin
        .take()
        .context("no stdin")?
        .write_all(args.join("\n").as_bytes())?;
    let out = child.wait_with_output()?;
    let messages = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    if !out.status.success() {
        bail!("ExifTool: {messages}");
    }
    Ok((String::from_utf8(out.stdout)?, messages))
}

/// Absolute paths cannot be mistaken for options or comments.
fn arg(path: &Path) -> Result<String> {
    Ok(std::path::absolute(path)?
        .to_str()
        .context("path is not UTF-8")?
        .to_owned())
}

fn read_json(tool: &str, path: &Path, tags: &[&str]) -> Result<Value> {
    let mut args = vec!["-j".to_owned(), "-n".to_owned()];
    args.extend(tags.iter().map(|t| t.to_string()));
    args.push(arg(path)?);
    let v: Value = serde_json::from_str(&run(tool, &args)?.0)?;
    Ok(v[0].clone())
}

/// Capture time in Unix seconds and whether `fallback` supplied the offset.
pub fn taken(tool: &str, photo: &Path, fallback: Option<&str>) -> Result<(i64, bool)> {
    let v = read_json(
        tool,
        photo,
        &["-EXIF:DateTimeOriginal", "-EXIF:OffsetTimeOriginal"],
    )?;
    let local = v["DateTimeOriginal"]
        .as_str()
        .context("no DateTimeOriginal")?;
    let stored = v["OffsetTimeOriginal"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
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
    let zone = match zone.trim() {
        "Z" => jiff::tz::TimeZone::UTC,
        z => jiff::fmt::temporal::DateTimeParser::new()
            .parse_time_zone(z)
            .with_context(|| format!("bad time zone {z:?}"))?,
    };
    Ok(zone.to_timestamp(local)?.as_second())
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

/// Every tag of every group, duplicates included, plus a hash of the image data.
fn snapshot(tool: &str, path: &Path) -> Result<Map<String, Value>> {
    match read_json(tool, path, &["-a", "-u", "-G1:4", "-all", "-ImageDataHash"])? {
        Value::Object(map) => Ok(map),
        _ => bail!("ExifTool returned no tags"),
    }
}

/// Tags that legitimately differ after a rewrite: file facts, derived values
/// and positions inside the file. The image data itself is covered by the hash.
fn may_change(key: &str, written: &[&str]) -> bool {
    let group = key.split(':').next().unwrap_or("");
    let tag = key.rsplit(':').next().unwrap_or("");
    matches!(group, "SourceFile" | "System" | "Composite" | "ExifTool")
        || matches!(
            tag,
            "XMPToolkit"
                | "ExifByteOrder"
                | "CurrentIPTCDigest"
                | "ThumbnailOffset"
                | "PreviewImageStart"
                | "JpgFromRawStart"
                | "OtherImageStart"
                | "MPImageStart"
                | "StripOffsets"
                | "TileOffsets"
        )
        || written.contains(&tag)
}

/// Fails if anything except the written tags was lost or altered.
fn check_kept(
    before: &Map<String, Value>,
    after: &Map<String, Value>,
    written: &[&str],
) -> Result<()> {
    let lost: Vec<_> = before
        .iter()
        .filter(|(k, v)| !may_change(k, written) && after.get(*k) != Some(*v))
        .map(|(k, _)| k.as_str())
        .collect();
    if !lost.is_empty() {
        bail!("write would alter other data: {}", lost.join(", "));
    }
    Ok(())
}

fn has_hash(tags: &Map<String, Value>) -> bool {
    tags.keys().any(|k| k.ends_with(":ImageDataHash"))
}

/// Writes on a checked copy that then replaces the file; see `safe`.
/// On any error or warning the original stays as it was.
pub fn write_position(
    tool: &str,
    photo: &Path,
    p: &Point,
    offset: Option<&str>,
) -> Result<PathBuf> {
    let (file, sidecar) = target(photo);
    let (south, west) = (p.lat < 0.0, p.lon < 0.0);
    // (group, tag, value as given to ExifTool with -n, i.e. without conversion)
    let mut want = vec![
        ("XMP", "GPSLatitude", p.lat.to_string()),
        ("XMP", "GPSLongitude", p.lon.to_string()),
    ];
    let ele = p
        .ele
        .map(|e| (e.abs().to_string(), u8::from(e < 0.0).to_string()));
    if let Some((e, r)) = &ele {
        want.push(("XMP", "GPSAltitude", e.clone()));
        want.push(("XMP", "GPSAltitudeRef", r.clone()));
    }
    if !sidecar {
        want.push(("EXIF", "GPSLatitude", p.lat.abs().to_string()));
        want.push((
            "EXIF",
            "GPSLatitudeRef",
            if south { "S" } else { "N" }.into(),
        ));
        want.push(("EXIF", "GPSLongitude", p.lon.abs().to_string()));
        want.push((
            "EXIF",
            "GPSLongitudeRef",
            if west { "W" } else { "E" }.into(),
        ));
        if let Some((e, r)) = &ele {
            want.push(("EXIF", "GPSAltitude", e.clone()));
            want.push(("EXIF", "GPSAltitudeRef", r.clone()));
        }
        if let Some(o) = offset {
            want.push(("EXIF", "OffsetTimeOriginal", o.to_owned()));
        }
    }
    let written: Vec<&str> = want.iter().map(|w| w.1).collect();
    let sets = || want.iter().map(|(g, t, v)| format!("-{g}:{t}={v}"));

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
        Ok(())
    };
    let write = |mut args: Vec<String>| -> Result<()> {
        args.insert(0, "-n".into());
        let (_, messages) = run(tool, &args)?;
        if !messages.is_empty() {
            bail!("ExifTool: {messages}");
        }
        Ok(())
    };

    if sidecar && !file.exists() {
        safe::create(&file, |new| {
            let mut args: Vec<String> = sets().collect();
            args.extend(["-o".to_owned(), arg(new)?, arg(photo)?]);
            write(args)?;
            verify(new)
        })?;
    } else {
        safe::replace(&file, |copy| {
            let before = snapshot(tool, copy)?;
            if !sidecar && !has_hash(&before) {
                bail!("ExifTool cannot hash the image data; version 12.58 or newer is needed");
            }
            let mut args: Vec<String> = sets().collect();
            args.extend(["-overwrite_original_in_place".to_owned(), arg(copy)?]);
            write(args)?;
            verify(copy)?;
            check_kept(&before, &snapshot(tool, copy)?, &written)
        })?;
    }
    Ok(file)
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
}

fn info(path: &Path, v: &Value) -> Info {
    let num = |k: &str| v[k].as_f64();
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
    }
}

/// Reads one photo. Positions of RAW and other files come from their sidecar if there is one.
pub fn read_info(tool: &str, photo: &Path) -> Result<Info> {
    // Composite GPS values carry the sign of the hemisphere reference.
    let gps = [
        "-Composite:GPSLatitude",
        "-Composite:GPSLongitude",
        "-Composite:GPSAltitude",
    ];
    let mut tags = vec!["-EXIF:DateTimeOriginal", "-EXIF:OffsetTimeOriginal"];
    tags.extend(gps);
    let mut out = info(photo, &read_json(tool, photo, &tags)?);
    let (file, sidecar) = target(photo);
    if sidecar && file.exists() {
        let side = info(photo, &read_json(tool, &file, &gps)?);
        if side.position.is_some() {
            (out.position, out.ele) = (side.position, side.ele);
        }
    }
    Ok(out)
}

/// The preview JPEG that the camera embedded, as base64, if there is one.
pub fn thumbnail(tool: &str, photo: &Path) -> Result<Option<String>> {
    let v = read_json(tool, photo, &["-b", "-ThumbnailImage"])?;
    Ok(v["ThumbnailImage"]
        .as_str()
        .and_then(|s| s.strip_prefix("base64:"))
        .map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
