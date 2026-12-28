//! These tests need ExifTool 12.58 or newer on the PATH.
use geosetter_core::exif::{metadata, preview};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/photo.jpg")
}

fn exiftool(args: &[&str], file: &Path) {
    let status = Command::new("exiftool").args(args).arg(file).status();
    assert!(status.unwrap().success());
}

#[test]
fn sidecar_metadata_wins() {
    let dir = std::env::temp_dir().join(format!("geosetter-read-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    // Not a real RAW file, but ExifTool goes by the content.
    let raw = dir.join("a.nef");
    fs::copy(sample(), &raw).unwrap();
    let before = metadata("exiftool", &raw).unwrap();
    assert_eq!(before["Model"], ["Camera"]);
    assert_eq!(before["City"], ["Köln"]);
    assert_eq!(before["Rating"], ["4"]);
    exiftool(&["-q", "-XMP:Rating=2"], &dir.join("a.xmp"));
    let after = metadata("exiftool", &raw).unwrap();
    assert_eq!(after["Rating"], ["2"]);
    assert_eq!(after["Model"], ["Camera"]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn preview_is_the_photo_or_an_embedded_jpeg() {
    let dir = std::env::temp_dir().join(format!("geosetter-preview-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let photo = fs::read(sample()).unwrap();
    assert_eq!(preview("exiftool", &sample()).unwrap(), Some(photo));
    let (jpeg, raw) = (dir.join("a.jpg"), dir.join("a.nef"));
    fs::copy(sample(), &jpeg).unwrap();
    // ExifTool refuses to edit a RAW file that is none, so the JPEG is changed and copied.
    let embedded = |change: &[&str]| {
        exiftool(change, &jpeg);
        fs::copy(&jpeg, &raw).unwrap();
        preview("exiftool", &raw).unwrap().map(|p| p.len())
    };
    // The only embedded picture is the thumbnail of 901 bytes.
    assert_eq!(embedded(&["-q", "-n", "-Orientation=1"]), Some(901));
    assert_eq!(embedded(&["-q", "-n", "-Orientation=6"]), Some(901 + 36));
    assert_eq!(embedded(&["-q", "-ThumbnailImage="]), None);
    fs::remove_dir_all(dir).unwrap();
}
