//! These tests need ExifTool 12.58 or newer on the PATH.
use geosetter_core::{
    exif::{self, thumbnail, write_position, Direction},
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
    write_position("exiftool", photo, &P, Some("+02:00")).unwrap();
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
        fs::write(&script, format!(
            "#!/bin/sh\nin=$(cat; echo .)\nin=${{in%.}}\nprintf '%s' \"$in\" | exiftool \"$@\" || exit 1\n\
             case \"$in\" in *overwrite_original*) copy=$(printf '%s' \"$in\" | tail -n1)\n{after}\n;; esac\n")).unwrap();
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
        let tagged = xattr::set(&f, "user.xdg.tags", b"Urlaub").is_ok();
        write(&f);
        assert_eq!(
            fs::metadata(&f).unwrap().permissions().mode() & 0o777,
            0o640
        );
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
    exif::write("exiftool", &f, None, Some(&d), None).unwrap();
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
    let file = exif::write("exiftool", &raw, Some(&P), Some(&d), None).unwrap();
    assert_eq!(file, raw.with_extension("xmp"));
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
