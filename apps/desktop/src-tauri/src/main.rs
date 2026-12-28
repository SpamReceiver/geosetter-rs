// No console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use geosetter_core::{exif, track::Point};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{ipc::Response, State};

const EXIFTOOL: &str = "exiftool";
const EXTENSIONS: [&str; 12] = [
    "jpg", "jpeg", "tif", "tiff", "dng", "cr2", "cr3", "nef", "arw", "orf", "rw2", "raf",
];

/// The photos of the open folder. The window can only touch these.
#[derive(Default)]
struct Opened(Mutex<HashSet<PathBuf>>);

#[derive(Serialize)]
struct Photo {
    path: PathBuf,
    name: String,
    taken: Option<String>,
    position: Option<(f64, f64)>,
    ele: Option<f64>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct Change {
    path: PathBuf,
    lat: f64,
    lon: f64,
    ele: Option<f64>,
}

#[derive(Serialize)]
struct Saved {
    path: PathBuf,
    error: Option<String>,
}

fn is_photo(path: &Path) -> bool {
    let hidden = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.'));
    let known = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)));
    !hidden && known && path.is_file()
}

fn list(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if is_photo(&path) {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

fn read(path: PathBuf) -> Photo {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    match exif::read_info(EXIFTOOL, &path) {
        Ok(i) => Photo {
            path,
            name,
            taken: i.taken,
            position: i.position,
            ele: i.ele,
            error: None,
        },
        Err(e) => Photo {
            path,
            name,
            taken: None,
            position: None,
            ele: None,
            error: Some(format!("{e:#}")),
        },
    }
}

fn known(opened: &State<Opened>, path: &Path) -> Result<(), String> {
    if opened.0.lock().map_err(|e| e.to_string())?.contains(path) {
        Ok(())
    } else {
        Err("not a photo of the open folder".into())
    }
}

#[tauri::command(async)]
fn open_folder(folder: PathBuf, opened: State<Opened>) -> Result<Vec<Photo>, String> {
    let paths = list(&folder).map_err(|e| format!("cannot read the folder: {e}"))?;
    let photos: Vec<Photo> = paths.into_iter().map(read).collect();
    // A missing ExifTool fails for every file; say so once.
    if let Some(e) = photos.first().and_then(|p| p.error.as_ref()) {
        if e.starts_with("cannot start") {
            return Err(format!("{e}. Install ExifTool and try again."));
        }
    }
    *opened.0.lock().map_err(|e| e.to_string())? = photos.iter().map(|p| p.path.clone()).collect();
    Ok(photos)
}

#[tauri::command(async)]
fn thumbnail(path: PathBuf, opened: State<Opened>) -> Result<Option<String>, String> {
    known(&opened, &path)?;
    exif::thumbnail(EXIFTOOL, &path).map_err(|e| format!("{e:#}"))
}

/// The bytes of a JPEG; none if the photo has no preview.
#[tauri::command(async)]
fn preview(path: PathBuf, opened: State<Opened>) -> Result<Response, String> {
    known(&opened, &path)?;
    let jpeg = exif::preview(EXIFTOOL, &path).map_err(|e| format!("{e:#}"))?;
    Ok(Response::new(jpeg.unwrap_or_default()))
}

#[tauri::command(async)]
fn metadata(path: PathBuf, opened: State<Opened>) -> Result<BTreeMap<String, String>, String> {
    known(&opened, &path)?;
    exif::metadata(EXIFTOOL, &path).map_err(|e| format!("{e:#}"))
}

fn write(change: &Change) -> Result<(), String> {
    if !(-90.0..=90.0).contains(&change.lat) || !(-180.0..=180.0).contains(&change.lon) {
        return Err("coordinate out of range".into());
    }
    let point = Point {
        time: 0, // not written
        lat: change.lat,
        lon: change.lon,
        ele: change.ele,
    };
    exif::write_position(EXIFTOOL, &change.path, &point, None).map_err(|e| format!("{e:#}"))?;
    Ok(())
}

#[tauri::command(async)]
fn save(changes: Vec<Change>, opened: State<Opened>) -> Vec<Saved> {
    changes
        .into_iter()
        .map(|c| Saved {
            error: known(&opened, &c.path).and_then(|()| write(&c)).err(),
            path: c.path,
        })
        .collect()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Opened::default())
        .invoke_handler(tauri::generate_handler![
            open_folder,
            thumbnail,
            preview,
            metadata,
            save
        ])
        .run(tauri::generate_context!())
        .expect("cannot start the window");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_photos() {
        let dir = std::env::temp_dir().join(format!("geosetter-list-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder.jpg")).unwrap();
        for name in ["b.NEF", "a.jpg", "a.jpg_original", ".hidden.jpg", "a.xmp"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        assert_eq!(list(&dir).unwrap(), [dir.join("a.jpg"), dir.join("b.NEF")]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
