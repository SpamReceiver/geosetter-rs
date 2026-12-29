//! These tests need ExifTool 12.58 or newer on the PATH.
use geosetter_core::{
    exif::{self, location_left, thumbnail, write_position, Direction},
    location::Remove,
    text::Texts,
    track::Point,
};
use std::fs::{self, FileTimes};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const P: Point = Point {
    time: 0,
    lat: -33.55,
    lon: -70.123456,
    ele: Some(-3.5),
};

fn photo(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("geosetter-ü {test} {}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("photo 1.jpg");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/photo.jpg"),
        &file,
    )
    .unwrap();
    file
}

fn files(photo: &Path) -> Vec<String> {
    let mut v: Vec<_> = fs::read_dir(photo.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    v.sort();
    v
}

fn write(photo: &Path) {
    let done = write_position("exiftool", photo, &P, Some("+02:00")).unwrap();
    assert_eq!(done.lost, [""; 0]);
}

#[test]
fn keeps_first_original_and_leaves_no_working_files() {
    let f = photo("backup");
    let original = fs::read(&f).unwrap();
    write(&f);
    write(&f);
    assert_ne!(fs::read(&f).unwrap(), original);
    assert_eq!(
        fs::read(f.with_file_name("photo 1.jpg_original")).unwrap(),
        original
    );
    assert_eq!(files(&f), ["photo 1.jpg", "photo 1.jpg_original"]);
}

#[test]
fn keeps_dates() {
    let f = photo("dates");
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000);
    fs::File::options()
        .write(true)
        .open(&f)
        .unwrap()
        .set_times(FileTimes::new().set_modified(old).set_accessed(old))
        .unwrap();
    let before = fs::metadata(&f).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    write(&f);
    for file in [f.clone(), f.with_file_name("photo 1.jpg_original")] {
        let now = fs::metadata(file).unwrap();
        assert_eq!(now.modified().unwrap(), old);
        #[cfg(any(windows, target_os = "macos"))]
        assert_eq!(now.created().unwrap(), before.created().unwrap());
    }
    let _ = before;
}

#[test]
fn damaged_photo_is_not_touched() {
    let f = photo("damaged");
    let bytes = fs::read(&f).unwrap();
    let cut = &bytes[..bytes.len() / 20];
    fs::write(&f, cut).unwrap();
    assert!(write_position("exiftool", &f, &P, None).is_err());
    assert_eq!(fs::read(&f).unwrap(), cut);
    assert_eq!(files(&f), ["photo 1.jpg"]);
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// An ExifTool that runs `after` once it has written `$copy`.
    fn faulty(photo: &Path, after: &str) -> String {
        let script = photo.with_file_name("tool.sh");
        // Each command goes to an ExifTool of its own, whose answer is held back until `after` is done.
        let text = r#"#!/bin/sh
all=
while IFS= read -r line; do
  all="$all$line
"
  case "$line" in
    -echo4) copy=$last ;;
    -execute*)
      out=$(printf '%s-stay_open\nFalse\n' "$all" | exiftool "$@")
      case "$all" in *overwrite_original*) AFTER ;; esac
      printf '%s\n' "$out"
      all= ;;
  esac
  last=$line
done
"#;
        fs::write(&script, text.replace("AFTER", after)).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        script.to_str().unwrap().to_owned()
    }

    fn rejects(test: &str, after: &str, reason: &str) {
        let f = photo(test);
        let original = fs::read(&f).unwrap();
        let error = write_position(&faulty(&f, after), &f, &P, None)
            .unwrap_err()
            .to_string();
        assert!(error.contains(reason), "{error}");
        assert_eq!(fs::read(&f).unwrap(), original);
        assert_eq!(files(&f), ["photo 1.jpg", "tool.sh"]);
    }

    #[test]
    fn rejects_lost_metadata() {
        rejects(
            "lost",
            "exiftool -q -overwrite_original -IPTC:City= \"$copy\"",
            "IPTC:City",
        );
    }

    #[test]
    fn rejects_changed_pixels() {
        rejects("pixels", "n=$(($(wc -c < \"$copy\") - 500)); printf 'XXXX' | dd of=\"$copy\" bs=1 seek=$n conv=notrunc 2>/dev/null", "ImageDataHash");
    }

    #[test]
    fn rejects_full_disk_or_crash_of_exiftool() {
        rejects("crash", ": > \"$copy\"; exit 1", "ExifTool");
    }

    #[test]
    fn respects_changes_by_other_programs() {
        let f = photo("other");
        let tool = faulty(&f, "printf x >> \"$(dirname \"$copy\")/photo 1.jpg\"");
        let mut expected = fs::read(&f).unwrap();
        expected.push(b'x');
        let error = write_position(&tool, &f, &P, None).unwrap_err().to_string();
        assert!(error.contains("another program"), "{error}");
        assert_eq!(fs::read(&f).unwrap(), expected);
    }

    #[test]
    fn keeps_permissions_and_extended_attributes() {
        let f = photo("attrs");
        fs::set_permissions(&f, fs::Permissions::from_mode(0o640)).unwrap();
        // Network drives may give all files the same rights.
        let before = fs::metadata(&f).unwrap().permissions();
        let tagged = xattr::set(&f, "user.xdg.tags", b"Urlaub").is_ok();
        write(&f);
        assert_eq!(fs::metadata(&f).unwrap().permissions(), before);
        if tagged {
            assert_eq!(xattr::get(&f, "user.xdg.tags").unwrap().unwrap(), b"Urlaub");
        }
    }
}

#[test]
fn reads_back_the_written_position() {
    let f = photo("info");
    write(&f);
    let info = exif::read_info("exiftool", &f).unwrap();
    assert_eq!(info.offset.as_deref(), Some("+02:00"));
    let (lat, lon) = info.position.unwrap();
    assert!((lat - P.lat).abs() < 1e-6 && (lon - P.lon).abs() < 1e-6);
    assert!((info.ele.unwrap() - P.ele.unwrap()).abs() < 0.01);
}

#[test]
fn writes_the_direction_and_nothing_else() {
    let f = photo("direction");
    write(&f);
    let before = exif::read_info("exiftool", &f).unwrap();
    assert_eq!((before.direction, before.view), (None, None));
    let d = Direction {
        degrees: 359.996, // rounds up to a full turn
        view: (-33.5, -70.123456),
        metres: 5560.4,
    };
    exif::write("exiftool", &f, None, None, Some(&d), None, &Texts::new()).unwrap();
    let after = exif::read_info("exiftool", &f).unwrap();
    assert_eq!(after.direction, Some(0.0));
    assert!(!after.magnetic);
    let (lat, lon) = after.view.unwrap();
    assert!((lat - d.view.0).abs() < 1e-6 && (lon - d.view.1).abs() < 1e-6);
    assert_eq!((after.position, after.ele), (before.position, before.ele));
}

#[test]
fn reads_position_and_direction_from_the_sidecar() {
    let jpg = photo("sidecar");
    // The content is not looked at: only the name decides where the data goes.
    let raw = jpg.with_extension("nef");
    fs::rename(&jpg, &raw).unwrap();
    let original = fs::read(&raw).unwrap();
    let d = Direction {
        degrees: 123.45,
        view: (-33.6, -70.0),
        metres: 12_345.0,
    };
    let done = exif::write(
        "exiftool",
        &raw,
        None,
        Some(&P),
        Some(&d),
        None,
        &Texts::new(),
    )
    .unwrap();
    assert_eq!(done.file, raw.with_extension("xmp"));
    assert_eq!(fs::read(&raw).unwrap(), original);
    let info = exif::read_info("exiftool", &raw).unwrap();
    assert_eq!(info.position, Some((P.lat, P.lon)));
    assert!((info.ele.unwrap() - P.ele.unwrap()).abs() < 0.01);
    assert_eq!((info.direction, info.view), (Some(123.45), Some(d.view)));
}

#[test]
fn thumbnail_comes_with_the_shape_of_the_photo() {
    let found = thumbnail("exiftool", &photo("thumbnail")).unwrap();
    assert!(found.jpeg.unwrap().starts_with("/9j/"));
    assert_eq!(found.size, Some((160.0, 120.0)));
}

fn exiftool(args: &[&str], file: &Path) {
    let status = std::process::Command::new("exiftool")
        .args(["-q", "-n", "-overwrite_original"])
        .args(args)
        .arg(file)
        .status();
    assert!(status.unwrap().success());
}

/// Every kind of location that ExifTool can write.
const EVERYWHERE: [&str; 14] = [
    "-GPSLatitude=50",
    "-GPSLatitudeRef=N",
    "-GPSLongitude=7",
    "-GPSLongitudeRef=E",
    "-GPSAreaInformation=Bonn",
    "-XMP:GPSLatitude=50",
    "-XMP-drone-dji:GpsLatitude=50",
    "-XMP-drone-dji:AbsoluteAltitude=+5",
    "-XMP-iptcExt:LocationCreated={City=Bonn,GPSLatitude=50}",
    "-XMP-iptcCore:Location=Markt",
    "-XMP-iptcCore:CountryCode=DE",
    "-XMP-photoshop:State=NRW",
    "-IPTC:Country-PrimaryLocationName=Deutschland",
    "-IPTC:ContentLocationName=Markt",
];

fn remove(photo: &Path, level: Remove) {
    exif::write(
        "exiftool",
        photo,
        Some(level),
        None,
        None,
        None,
        &Texts::new(),
    )
    .unwrap();
}

#[test]
fn removes_every_location_and_nothing_else() {
    let f = photo("remove");
    exiftool(&EVERYWHERE, &f);
    let before = exif::read_info("exiftool", &f).unwrap();
    assert!(before.removable && !before.fixed);
    assert!(before.places.contains(&"Köln".to_owned()) && before.places.contains(&"Markt".into()));
    remove(&f, Remove::GpsAndPlaces);
    let after = exif::read_info("exiftool", &f).unwrap();
    assert_eq!((after.position, after.removable), (None, false));
    assert_eq!(after.places, [""; 0]);
    let tags = exif::metadata("exiftool", &f).unwrap();
    assert_eq!(tags["Keywords"], ["Straße", "Meer"]);
    assert_eq!(tags["Model"], ["Camera"]);
    // The original still has it, and that must be known.
    let original = f.with_file_name("photo 1.jpg_original");
    let left = || location_left("exiftool", &f, Remove::GpsAndPlaces).unwrap();
    assert_eq!(left(), std::slice::from_ref(&original));
    fs::remove_file(original).unwrap();
    assert_eq!(left(), [""; 0].map(PathBuf::from));
    // Nothing is left to remove, so nothing is written.
    remove(&f, Remove::GpsAndPlaces);
    assert_eq!(files(&f), ["photo 1.jpg"]);
}

/// ExifTool then drops the blocks that held the location, with their standard entries.
#[test]
fn removes_a_location_that_is_all_there_is() {
    let f = photo("remove all");
    exiftool(&["-all="], &f);
    exiftool(
        &["-GPSLatitude=50", "-GPSLatitudeRef=N", "-IPTC:City=Bonn"],
        &f,
    );
    assert!(exif::metadata("exiftool", &f)
        .unwrap()
        .contains_key("YCbCrPositioning"));
    remove(&f, Remove::GpsAndPlaces);
    assert!(!exif::read_info("exiftool", &f).unwrap().removable);
}

#[test]
fn keeps_place_names_if_asked() {
    let f = photo("remove gps");
    exiftool(&EVERYWHERE, &f);
    remove(&f, Remove::Gps);
    let after = exif::read_info("exiftool", &f).unwrap();
    assert_eq!(after.position, None);
    assert!(after.places.contains(&"Köln".to_owned()));
    assert!(after.places.contains(&"Bonn".to_owned()));
}

#[test]
fn a_new_position_can_replace_the_whole_location() {
    let f = photo("remove and write");
    exiftool(&EVERYWHERE, &f);
    let p = Point { ele: None, ..P };
    let all = Some(Remove::GpsAndPlaces);
    exif::write("exiftool", &f, all, Some(&p), None, None, &Texts::new()).unwrap();
    let after = exif::read_info("exiftool", &f).unwrap();
    let (lat, lon) = after.position.unwrap();
    assert!((lat - P.lat).abs() < 1e-6 && (lon - P.lon).abs() < 1e-6);
    assert_eq!((after.ele, after.places.len()), (None, 0));
}

#[test]
fn raw_files_keep_their_own_location() {
    let jpg = photo("remove raw");
    exiftool(&["-GPSLatitude=50", "-GPSLatitudeRef=N"], &jpg);
    let raw = jpg.with_extension("nef");
    fs::rename(&jpg, &raw).unwrap();
    let original = fs::read(&raw).unwrap();
    // Without a sidecar there is nothing to change, and none is created.
    remove(&raw, Remove::GpsAndPlaces);
    assert_eq!(files(&raw), ["photo 1.nef"]);
    exif::write("exiftool", &raw, None, Some(&P), None, None, &Texts::new()).unwrap();
    let info = exif::read_info("exiftool", &raw).unwrap();
    assert!(info.removable && info.fixed);
    remove(&raw, Remove::GpsAndPlaces);
    let info = exif::read_info("exiftool", &raw).unwrap();
    assert!(!info.removable && info.fixed);
    assert_eq!(fs::read(&raw).unwrap(), original);
    let left = location_left("exiftool", &raw, Remove::GpsAndPlaces).unwrap();
    assert_eq!(
        left,
        [raw.clone(), raw.with_file_name("photo 1.xmp_original")]
    );
    // A new sidecar starts with what the RAW file holds, except for the removed location.
    let sidecar = raw.with_extension("xmp");
    fs::remove_file(&sidecar).unwrap();
    let all = Some(Remove::GpsAndPlaces);
    exif::write("exiftool", &raw, all, Some(&P), None, None, &Texts::new()).unwrap();
    let info = exif::read_info("exiftool", &sidecar).unwrap();
    assert_eq!(info.position, Some((P.lat, P.lon)));
    assert_eq!(info.places, [""; 0]);
}

#[test]
fn finds_a_location_in_other_sidecars() {
    let f = photo("other sidecars");
    remove(&f, Remove::GpsAndPlaces);
    fs::remove_file(f.with_file_name("photo 1.jpg_original")).unwrap();
    for name in ["photo 1.xmp", "photo 1.jpg.xmp"] {
        exiftool(&["-XMP:City=Bonn"], &f.with_file_name(name));
    }
    let left = location_left("exiftool", &f, Remove::GpsAndPlaces).unwrap();
    let left: Vec<_> = left.iter().map(|p| p.file_name().unwrap()).collect();
    assert_eq!(left, ["photo 1.xmp", "photo 1.jpg.xmp"]);
    assert_eq!(location_left("exiftool", &f, Remove::Gps).unwrap().len(), 0);
}

fn texts(fields: &[(&str, &[&str])]) -> Texts {
    let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
    fields
        .iter()
        .map(|(id, v)| (id.to_string(), list(v)))
        .collect()
}

fn edit(photo: &Path, fields: &[(&str, &[&str])]) {
    exif::write("exiftool", photo, None, None, None, None, &texts(fields)).unwrap();
}

#[test]
fn edits_every_copy_of_a_text() {
    let f = photo("texts");
    exiftool(&["-XPTitle=old", "-XPKeywords=old"], &f);
    edit(
        &f,
        &[
            ("title", &["Emoji 🙂"]),
            ("description", &["A \"$x\" & <b> \\n @y\nzweite Zeile"]),
            ("keywords", &["Köln, Dom", "2026", "1.10"]),
            ("artist", &["A", "B"]),
        ],
    );
    let tags = exif::metadata("exiftool", &f).unwrap();
    assert_eq!(tags["Title"], ["Emoji 🙂"]);
    assert!(!tags.contains_key("XPTitle"));
    for tag in ["Description", "ImageDescription"] {
        assert_eq!(tags[tag], ["A \"$x\" & <b> \\n @y\nzweite Zeile"]);
    }
    for tag in ["Subject", "Keywords"] {
        assert_eq!(tags[tag], ["Köln, Dom", "2026", "1.10"]);
    }
    assert_eq!(tags["XPKeywords"], ["Köln, Dom;2026;1.10"]);
    assert_eq!(tags["Creator"], ["A", "B"]);
    assert_eq!(tags["Artist"], ["A; B"]);
    assert!(!tags.contains_key("By-line"));
    assert_eq!(tags["City"], ["Köln"]);
}

#[test]
fn removes_a_text_and_nothing_else() {
    let f = photo("no text");
    exiftool(&["-XMP-dc:Title=x", "-XMP-dc:Title-de=y"], &f);
    edit(
        &f,
        &[("title", &[]), ("description", &[]), ("keywords", &[])],
    );
    let tags = exif::metadata("exiftool", &f).unwrap();
    for tag in [
        "Title",
        "Title-de",
        "ImageDescription",
        "Subject",
        "Keywords",
    ] {
        assert!(!tags.contains_key(tag), "{tag}");
    }
    assert_eq!(
        (&tags["City"][0], &tags["Make"][0]),
        (&"Köln".into(), &"Test".into())
    );
}

#[test]
fn corrects_the_capture_time() {
    let f = photo("time");
    exiftool(&["-ExifIFD:CreateDate=2026:05:01 12:00:05"], &f);
    edit(&f, &[("taken", &["2026:05:01 11:00:05"])]);
    let tags = exif::metadata("exiftool", &f).unwrap();
    assert_eq!(tags["DateTimeOriginal"], ["2026:05:01 11:00:05"]);
    assert_eq!(tags["CreateDate"], ["2026:05:01 11:00:05"]);
    edit(
        &f,
        &[("taken", &["2026:05:01 18:00:05"]), ("offset", &["+09:00"])],
    );
    let info = exif::read_info("exiftool", &f).unwrap();
    assert_eq!(info.taken.as_deref(), Some("2026:05:01 18:00:05"));
    assert_eq!(info.offset.as_deref(), Some("+09:00"));
}

#[test]
fn edits_raw_files_in_the_sidecar() {
    let jpg = photo("raw texts");
    let raw = jpg.with_extension("nef");
    exiftool(
        &[
            "-OffsetTimeOriginal=+02:00",
            "-ExifIFD:CreateDate=2026:05:01 12:00:05",
        ],
        &jpg,
    );
    fs::rename(&jpg, &raw).unwrap();
    let original = fs::read(&raw).unwrap();
    // There is nothing to remove, so no sidecar is needed.
    edit(&raw, &[("title", &[])]);
    assert_eq!(files(&raw), ["photo 1.nef"]);
    edit(
        &raw,
        &[("title", &["T"]), ("taken", &["2026:05:01 11:00:05"])],
    );
    let tags = exif::metadata("exiftool", &raw).unwrap();
    assert_eq!(tags["CreateDate"], ["2026:05:01 11:00:05"]);
    let info = exif::read_info("exiftool", &raw).unwrap();
    assert_eq!(info.taken.as_deref(), Some("2026:05:01 11:00:05"));
    assert_eq!(info.offset.as_deref(), Some("+02:00"));
    let utc = exif::instant("2026:05:01 09:00:05", "Z").unwrap();
    assert_eq!(exif::taken("exiftool", &raw, None).unwrap(), (utc, false));
    edit(&raw, &[("offset", &["-03:30"])]);
    let info = exif::read_info("exiftool", &raw).unwrap();
    assert_eq!(info.taken.as_deref(), Some("2026:05:01 11:00:05"));
    assert_eq!(info.offset.as_deref(), Some("-03:30"));
    edit(&raw, &[("title", &[])]);
    let tags = exif::metadata("exiftool", &raw).unwrap();
    assert!(!tags.contains_key("Title"));
    // The photo itself holds a description, which would show up again.
    let gone = texts(&[("description", &[])]);
    let error = exif::write("exiftool", &raw, None, None, None, None, &gone).unwrap_err();
    assert!(error.to_string().contains("not removed"), "{error}");
    assert_eq!(fs::read(&raw).unwrap(), original);
}

const COMPASS: [&str; 3] = [
    "-GPSImgDirection=200",
    "-GPSImgDirectionRef=M",
    "-GPSDestBearing=200",
];

#[test]
fn removes_the_direction_and_nothing_else() {
    let f = photo("remove direction");
    exiftool(&EVERYWHERE, &f);
    let d = Direction {
        degrees: 45.0,
        view: (-33.5, -70.0),
        metres: 100.0,
    };
    let none = Texts::new();
    exif::write("exiftool", &f, None, Some(&P), Some(&d), None, &none).unwrap();
    let before = exif::read_info("exiftool", &f).unwrap();
    remove(&f, Remove::Direction);
    let after = exif::read_info("exiftool", &f).unwrap();
    assert_eq!((after.direction, after.view), (None, None));
    assert_eq!((after.position, after.ele), (before.position, before.ele));
    assert_eq!(after.places, before.places);
    let tags = exif::metadata("exiftool", &f).unwrap();
    let left = |t: &&String| t.starts_with("GPSImgDirection") || t.starts_with("GPSDest");
    assert_eq!(tags.keys().find(left), None);
    // Nothing is left to remove, so nothing is written.
    let saved = fs::read(&f).unwrap();
    remove(&f, Remove::Direction);
    assert_eq!(fs::read(&f).unwrap(), saved);
}

#[test]
fn removes_a_direction_that_is_all_there_is() {
    let f = photo("only direction");
    exiftool(&["-all="], &f);
    exiftool(&COMPASS, &f);
    remove(&f, Remove::Direction);
    assert!(!exif::read_info("exiftool", &f).unwrap().removable);
}

#[test]
fn raw_files_keep_their_own_direction() {
    let jpg = photo("raw direction");
    exiftool(&COMPASS, &jpg);
    let raw = jpg.with_extension("nef");
    fs::rename(&jpg, &raw).unwrap();
    let d = Direction {
        degrees: 45.0,
        view: (-33.5, -70.0),
        metres: 100.0,
    };
    let none = Texts::new();
    exif::write("exiftool", &raw, None, Some(&P), Some(&d), None, &none).unwrap();
    let info = exif::read_info("exiftool", &raw).unwrap();
    assert_eq!(
        (info.direction, info.fixed_direction),
        (Some(45.0), Some(200.0))
    );
    remove(&raw, Remove::Direction);
    let info = exif::read_info("exiftool", &raw).unwrap();
    assert_eq!((info.direction, info.magnetic), (Some(200.0), true));
    assert_eq!((info.position, info.view), (Some((P.lat, P.lon)), None));
}

#[test]
fn writes_place_names() {
    let f = photo("place names");
    let names: [(&str, &[&str]); 4] = [
        ("city", &["Łódź"]),
        ("state", &["Łódź Voivodeship"]),
        ("country", &["Poland"]),
        ("countryCode", &["POL"]),
    ];
    let named = |f: &Path| {
        let names = exif::read_info("exiftool", f).unwrap().names;
        names.into_values().collect::<Vec<_>>().join(", ")
    };
    let expected = "Łódź, Poland, POL, Łódź Voivodeship";
    edit(&f, &names);
    assert_eq!(named(&f), expected);
    let tags = exif::metadata("exiftool", &f).unwrap();
    // The photo had only the city in IPTC.
    assert_eq!(tags["City"], ["Łódź"]);
    assert!(!tags.contains_key("Country-PrimaryLocationName"));

    // The old names go, the new ones stay.
    let all = Some(Remove::GpsAndPlaces);
    let new = texts(&[("city", &["Bonn"]), ("country", &["Germany"])]);
    exif::write("exiftool", &f, all, Some(&P), None, None, &new).unwrap();
    assert_eq!(named(&f), "Bonn, Germany");

    let raw = f.with_extension("nef");
    fs::rename(&f, &raw).unwrap();
    edit(&raw, &names);
    assert_eq!(named(&raw), expected);
}

#[test]
fn removes_the_last_iptc_text_of_a_photo() {
    let f = photo("last place");
    // The mark for UTF-8 stays, while the version number goes with the last text.
    exiftool(&["-IPTC:Keywords="], &f);
    assert_eq!(
        exif::metadata("exiftool", &f).unwrap()["ApplicationRecordVersion"],
        ["4"]
    );
    remove(&f, Remove::GpsAndPlaces);
    let tags = exif::metadata("exiftool", &f).unwrap();
    assert!(!tags.contains_key("City"));
    assert_eq!(tags["CodedCharacterSet"], ["UTF8"]);
}
