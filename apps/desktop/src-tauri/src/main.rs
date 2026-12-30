// No console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod names;
mod place;
mod thumb;

use geosetter_core::{
    exif,
    location::{Remove, NAMES},
    text::Texts,
    track::{self, Point},
};
use place::{Finder, Place};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    Mutex, OnceLock, PoisonError, RwLock,
};
use tauri::{
    ipc::{Channel, Response},
    AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_window_state::StateFlags;

const EXTENSIONS: [&str; 12] = [
    "jpg", "jpeg", "tif", "tiff", "dng", "cr2", "cr3", "nef", "arw", "orf", "rw2", "raf",
];

/// Where the packages put their ExifTool, seen from the folder of the app.
#[cfg(windows)]
const OWN_EXIFTOOL: [&str; 1] = ["exiftool/exiftool.exe"];
/// The first one is only in the AppImage and starts the second one with the Perl of the AppImage.
#[cfg(not(windows))]
const OWN_EXIFTOOL: [&str; 2] = [
    "../lib/geosetter-rs/perl/exiftool",
    "../lib/geosetter-rs/exiftool/exiftool",
];

/// The copy that came with the app, otherwise the one on the `PATH`.
fn exiftool() -> &'static str {
    static TOOL: OnceLock<String> = OnceLock::new();
    TOOL.get_or_init(|| {
        let app = std::env::current_exe().unwrap_or_default();
        OWN_EXIFTOOL
            .iter()
            .map(|tool| app.with_file_name(tool))
            .find(|tool| tool.is_file())
            .and_then(|tool| tool.to_str().map(str::to_owned))
            .unwrap_or_else(|| "exiftool".into())
    })
}

/// The photos of the open folder. The window can only touch these.
#[derive(Default)]
struct Opened(Mutex<HashSet<PathBuf>>);

/// The photos of the open folder that were not read because the user stopped.
#[derive(Default)]
struct Rest(Mutex<Vec<PathBuf>>);

/// Set while the user wants the reading to stop.
#[derive(Default)]
struct Stop(AtomicBool);

/// The photo in the photo window.
#[derive(Default)]
struct Viewed(Mutex<PathBuf>);

/// Label of the photo window; also in capabilities/photo.json.
const VIEWER: &str = "photo";

/// Reading a photo keeps Windows from replacing it, so saving waits until nothing is read.
/// Readers share the lock; it guards files, not data, so a panic elsewhere does not matter.
static FILES: RwLock<()> = RwLock::new(());

fn reading<T>(work: impl FnOnce() -> T) -> T {
    let _guard = FILES.read().unwrap_or_else(PoisonError::into_inner);
    work()
}

fn writing<T>(work: impl FnOnce() -> T) -> T {
    let _guard = FILES.write().unwrap_or_else(PoisonError::into_inner);
    work()
}

/// The points of each track file opened last, sorted by time.
#[derive(Default)]
struct Tracks(Mutex<Vec<Vec<Point>>>);

#[derive(Serialize)]
struct Photo {
    path: PathBuf,
    name: String,
    taken: Option<String>,
    offset: Option<String>,
    position: Option<(f64, f64)>,
    ele: Option<f64>,
    direction: Option<f64>,
    magnetic: bool,
    fixed_direction: Option<f64>,
    view: Option<(f64, f64)>,
    fov: Option<f64>,
    places: Vec<String>,
    /// City, state, country and country code, as far as the photo has them.
    names: BTreeMap<String, String>,
    removable: bool,
    fixed: bool,
    error: Option<String>,
}

#[derive(Serialize)]
struct Reading {
    photos: Vec<Photo>,
    /// How many photos are left to read.
    rest: usize,
    /// Files in the folder that a cut-off save may have left damaged.
    interrupted: Vec<String>,
}

/// What is `None` stays as it is in the photo.
#[derive(Deserialize)]
struct Change {
    path: PathBuf,
    /// Removes the old location or direction before anything new is written.
    remove: Option<Level>,
    position: Option<(f64, f64)>,
    ele: Option<f64>,
    direction: Option<Aim>,
    /// New texts and capture time; see `Texts`.
    #[serde(default)]
    texts: Texts,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Level {
    Direction,
    Gps,
    /// Also the names of places.
    All,
}

impl From<Level> for Remove {
    fn from(level: Level) -> Self {
        match level {
            Level::Direction => Self::Direction,
            Level::Gps => Self::Gps,
            Level::All => Self::GpsAndPlaces,
        }
    }
}

#[derive(Deserialize)]
struct Aim {
    degrees: f64,
    view: (f64, f64),
    metres: f64,
}

/// A photo to look up on the track.
#[derive(Deserialize)]
struct Shot {
    path: PathBuf,
    taken: Option<String>,
    /// The photo's own offset, or else the zone chosen by the user.
    zone: Option<String>,
}

#[derive(Serialize)]
struct Match {
    path: PathBuf,
    /// Corrected capture time in Unix seconds; `None` if it is unknown.
    time: Option<i64>,
    position: Option<(f64, f64)>,
    ele: Option<f64>,
    /// Index of the track it was found on; `None` also between two tracks.
    track: Option<usize>,
}

#[derive(Serialize)]
struct Pass {
    time: i64,
    metres: f64,
}

#[derive(Serialize)]
struct Saved {
    path: PathBuf,
    error: Option<String>,
    /// Saved, but the drive did not keep this.
    lost: Vec<String>,
    /// The photo as it is now, if a location or direction was removed or names of places were written.
    photo: Option<Photo>,
    /// Names of the files that still hold the location which was removed.
    left: Vec<String>,
}

/// Photos done so far and photos in total.
type Progress = (usize, usize);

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
    let name = file_name(&path);
    match exif::read_info(exiftool(), &path) {
        Ok(i) => Photo {
            path,
            name,
            taken: i.taken,
            offset: i.offset,
            position: i.position,
            ele: i.ele,
            direction: i.direction,
            magnetic: i.magnetic,
            fixed_direction: i.fixed_direction,
            view: i.view,
            fov: i.fov,
            places: i.places,
            names: i.names,
            removable: i.removable,
            fixed: i.fixed,
            error: None,
        },
        Err(e) => Photo {
            path,
            name,
            taken: None,
            offset: None,
            position: None,
            ele: None,
            direction: None,
            magnetic: false,
            fixed_direction: None,
            view: None,
            fov: None,
            places: Vec::new(),
            names: BTreeMap::new(),
            removable: false,
            fixed: false,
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

/// Handles the items in order and reports how many of them are done, starting with none.
/// Asks `stop` before each item; the results then cover only the items before it.
fn each<T, R>(
    items: Vec<T>,
    report: impl Fn(Progress),
    stop: impl Fn() -> bool,
    work: impl Fn(T) -> R,
) -> Vec<R> {
    let total = items.len();
    report((0, total));
    items
        .into_iter()
        .enumerate()
        .take_while(|_| !stop())
        .map(|(i, item)| {
            let result = work(item);
            report((i + 1, total));
            result
        })
        .collect()
}

/// A window that no longer listens must not stop the work.
fn to_window(progress: Channel<Progress>) -> impl Fn(Progress) {
    move |p| drop(progress.send(p))
}

/// Whether the folder can be read now. Unlike `open_folder`, it reads no photos.
#[tauri::command(async)]
fn folder_ready(folder: PathBuf) -> bool {
    std::fs::read_dir(folder).is_ok()
}

/// Reads photos until done or stopped. Also returns the paths that are left.
fn read_all(
    mut paths: Vec<PathBuf>,
    progress: Channel<Progress>,
    stop: &Stop,
) -> Result<(Vec<Photo>, Vec<PathBuf>), String> {
    let stopped = || stop.0.load(Relaxed);
    let photos = each(paths.clone(), to_window(progress), stopped, |p| {
        reading(|| read(p))
    });
    // A missing ExifTool fails for every file; say so once.
    if let Some(e) = photos.first().and_then(|p| p.error.as_ref()) {
        if e.starts_with("cannot start") {
            return Err(format!("{e}. Install ExifTool and try again."));
        }
    }
    let rest = paths.split_off(photos.len());
    Ok((photos, rest))
}

#[tauri::command(async)]
fn open_folder(
    folder: PathBuf,
    progress: Channel<Progress>,
    opened: State<Opened>,
    rest: State<Rest>,
    stop: State<Stop>,
) -> Result<Reading, String> {
    stop.0.store(false, Relaxed);
    let paths = list(&folder).map_err(|e| format!("cannot read the folder: {e}"))?;
    let (photos, left) = read_all(paths, progress, &stop)?;
    let count = left.len();
    *opened.0.lock().map_err(|e| e.to_string())? = photos.iter().map(|p| p.path.clone()).collect();
    *rest.0.lock().map_err(|e| e.to_string())? = left;
    Ok(Reading {
        photos,
        rest: count,
        interrupted: geosetter_core::interrupted(&folder).unwrap_or_default(),
    })
}

/// Reads on where the reading was stopped.
#[tauri::command(async)]
fn read_rest(
    progress: Channel<Progress>,
    opened: State<Opened>,
    rest: State<Rest>,
    stop: State<Stop>,
) -> Result<Reading, String> {
    stop.0.store(false, Relaxed);
    let mut rest = rest.0.lock().map_err(|e| e.to_string())?;
    let (photos, left) = read_all(rest.clone(), progress, &stop)?;
    let mut opened = opened.0.lock().map_err(|e| e.to_string())?;
    opened.extend(photos.iter().map(|p| p.path.clone()));
    *rest = left;
    Ok(Reading {
        photos,
        rest: rest.len(),
        interrupted: Vec::new(), // told when the folder was opened
    })
}

/// The photo being read is still finished.
#[tauri::command]
fn stop_reading(stop: State<Stop>) {
    stop.0.store(true, Relaxed);
}

#[tauri::command(async)]
fn thumbnail(path: PathBuf, opened: State<Opened>) -> Result<Option<String>, String> {
    known(&opened, &path)?;
    reading(|| thumb::jpeg(exiftool(), &path)).map_err(|e| format!("{e:#}"))
}

/// The bytes of a JPEG; none if the photo has no preview.
#[tauri::command(async)]
fn preview(path: PathBuf, opened: State<Opened>) -> Result<Response, String> {
    known(&opened, &path)?;
    let jpeg = reading(|| exif::preview(exiftool(), &path)).map_err(|e| format!("{e:#}"))?;
    Ok(Response::new(jpeg.unwrap_or_default()))
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Shows a photo in the photo window, which is opened if needed.
/// Async, because opening a window from a command that blocks the main thread hangs on Windows.
#[tauri::command(async)]
fn show_photo(
    path: PathBuf,
    app: AppHandle,
    opened: State<Opened>,
    viewed: State<Viewed>,
) -> Result<(), String> {
    known(&opened, &path)?;
    let title = file_name(&path);
    // Held until the window exists, so that two quick calls do not both open it.
    let mut viewed = viewed.0.lock().map_err(|e| e.to_string())?;
    *viewed = path;
    let show = |window: WebviewWindow| {
        window.set_title(&title)?;
        window.reload()?; // the page asks for the photo when it starts
        window.unminimize()?;
        window.set_focus()
    };
    match app.get_webview_window(VIEWER) {
        Some(window) => show(window),
        None => WebviewWindowBuilder::new(&app, VIEWER, WebviewUrl::App("photo.html".into()))
            .title(&title)
            .inner_size(1100.0, 760.0)
            .min_inner_size(360.0, 280.0)
            .build()
            .map(drop),
    }
    .map_err(|e| format!("cannot open the photo window: {e}"))
}

/// The name of the photo in the photo window.
#[tauri::command(async)]
fn viewed_name(viewed: State<Viewed>) -> Result<String, String> {
    Ok(file_name(&viewed.0.lock().map_err(|e| e.to_string())?))
}

/// The bytes of a JPEG in the best quality there is; none if nothing in the photo can be shown.
/// They stay in memory, so an open window does not keep the file in use.
#[tauri::command(async)]
fn viewed_photo(viewed: State<Viewed>) -> Result<Response, String> {
    let path = viewed.0.lock().map_err(|e| e.to_string())?.clone();
    let jpeg = reading(|| thumb::full(exiftool(), &path)).map_err(|e| format!("{e:#}"))?;
    Ok(Response::new(jpeg.unwrap_or_default()))
}

#[tauri::command(async)]
fn metadata(path: PathBuf, opened: State<Opened>) -> Result<BTreeMap<String, Vec<String>>, String> {
    known(&opened, &path)?;
    reading(|| exif::metadata(exiftool(), &path)).map_err(|e| format!("{e:#}"))
}

/// Returns what the drive did not keep.
fn write(change: &Change) -> Result<Vec<String>, String> {
    let valid = |(lat, lon)| (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
    let places = [change.position, change.direction.as_ref().map(|d| d.view)];
    if !places.into_iter().flatten().all(valid) {
        return Err("coordinate out of range".into());
    }
    let point = change.position.map(|(lat, lon)| Point {
        time: 0, // not written
        lat,
        lon,
        ele: change.ele,
    });
    let direction = change.direction.as_ref().map(|d| exif::Direction {
        degrees: d.degrees,
        view: d.view,
        metres: d.metres,
    });
    exif::write(
        exiftool(),
        &change.path,
        change.remove.map(Into::into),
        point.as_ref(),
        direction.as_ref(),
        None,
        &change.texts,
    )
    .map(|done| done.lost)
    .map_err(|e| format!("{e:#}"))
}

fn save_one(change: &Change) -> Result<Saved, String> {
    let mut saved = Saved {
        path: change.path.clone(),
        error: None,
        lost: write(change)?,
        photo: None,
        left: Vec::new(),
    };
    let named = NAMES
        .iter()
        .any(|(id, _)| change.texts.get(*id).is_some_and(|v| !v.is_empty()));
    let Some(level) = change.remove else {
        if NAMES.iter().any(|(id, _)| change.texts.contains_key(*id)) {
            saved.photo = Some(read(change.path.clone()));
        }
        return Ok(saved);
    };
    saved.photo = Some(read(change.path.clone()));
    if matches!(level, Level::Direction) {
        return Ok(saved);
    }
    // What was assigned after the removal is not what was removed.
    let own =
        |file: &Path| (change.position.is_some() || named) && exif::written_to(&change.path, file);
    saved.left = exif::location_left(exiftool(), &change.path, level.into())
        .map_err(|e| format!("{e:#}"))?
        .iter()
        .filter(|file| !own(file))
        .filter_map(|file| Some(file.file_name()?.to_string_lossy().into_owned()))
        .collect();
    Ok(saved)
}

#[tauri::command(async)]
fn save(changes: Vec<Change>, progress: Channel<Progress>, opened: State<Opened>) -> Vec<Saved> {
    let never = || false;
    each(changes, to_window(progress), never, |c| {
        let done = known(&opened, &c.path).and_then(|()| writing(|| save_one(&c)));
        done.unwrap_or_else(|e| Saved {
            path: c.path,
            error: Some(e),
            lost: Vec::new(),
            photo: None,
            left: Vec::new(),
        })
    })
}

/// Time, latitude, longitude and altitude of a track point.
type Row = (i64, f64, f64, Option<f64>);

/// How to read a CSV file. The time zone is for times that do not store one.
#[derive(Deserialize)]
struct Columns {
    time: String,
    lat: String,
    lon: String,
    ele: Option<String>,
    zone: Option<String>,
    delimiter: u8,
}

/// What the user needs to see to choose the columns.
#[derive(Serialize)]
struct Layout {
    names: Vec<String>,
    rows: Vec<Vec<String>>,
    time: Option<String>,
    lat: Option<String>,
    lon: Option<String>,
    ele: Option<String>,
    delimiter: u8,
}

/// The layout of a CSV file whose columns or time zone are unclear; `None` for all other track files.
#[tauri::command(async)]
fn unclear_csv(path: PathBuf) -> Result<Option<Layout>, String> {
    let layout = track::csv_layout(&path).map_err(|e| format!("{}: {e:#}", file_name(&path)))?;
    Ok(layout.filter(|l| !l.is_clear()).map(|l| Layout {
        names: l.names,
        rows: l.rows,
        time: l.time,
        lat: l.lat,
        lon: l.lon,
        ele: l.ele,
        delimiter: l.delimiter,
    }))
}

#[derive(Serialize)]
struct Loaded {
    tracks: Vec<Line>,
    /// Files of a folder that hold no usable track, each with the reason.
    skipped: Vec<String>,
    /// How many tracks of a folder were left out because no photo was taken around their time.
    far: usize,
}

#[derive(Serialize)]
struct Line {
    name: String,
    points: Vec<Row>,
}

#[tauri::command(async)]
fn track_files(folder: PathBuf) -> Result<Vec<PathBuf>, String> {
    track::files(&folder).map_err(|e| format!("cannot read the folder: {e}"))
}

/// Whether a folder holds tracks but no photos.
#[tauri::command(async)]
fn only_tracks(folder: PathBuf) -> bool {
    track::files(&folder).is_ok_and(|t| !t.is_empty()) && list(&folder).is_ok_and(|p| p.is_empty())
}

/// Whether a photo was taken at most a day before or after the track. The day leaves room for an
/// unknown time zone and for the correction of the camera clock.
fn is_near(points: &[Point], times: &[i64]) -> bool {
    const DAY: i64 = 24 * 60 * 60;
    let Some((first, last)) = points.first().zip(points.last()) else {
        return false;
    };
    let range = first.time - DAY..=last.time + DAY;
    times.iter().any(|t| range.contains(t))
}

/// `columns` belongs to the CSV files whose layout was unclear. `shots` is given for a whole folder:
/// it can hold other files and tracks of other days, which are then left out instead of failing.
/// Returns `None` if the user stopped.
#[tauri::command(async)]
fn load_track(
    paths: Vec<PathBuf>,
    columns: HashMap<PathBuf, Columns>,
    shots: Option<Vec<Shot>>,
    progress: Channel<Progress>,
    stop: State<Stop>,
    tracks: State<Tracks>,
) -> Result<Option<Loaded>, String> {
    stop.0.store(false, Relaxed);
    let total = paths.len();
    let read = |path: PathBuf| {
        let name = file_name(&path);
        let chosen = columns.get(&path).map(|c| track::CsvColumns {
            time: c.time.clone(),
            lat: c.lat.clone(),
            lon: c.lon.clone(),
            ele: c.ele.clone(),
            delimiter: c.delimiter,
            zone: c.zone.clone(),
        });
        let loaded = track::load(&path, chosen.as_ref()).map_err(|e| format!("{name}: {e:#}"))?;
        if loaded.is_empty() {
            return Err(format!("{name}: no points with a time"));
        }
        Ok((name, loaded))
    };
    let results = each(paths, to_window(progress), || stop.0.load(Relaxed), read);
    if results.len() < total {
        return Ok(None);
    }
    let times: Option<Vec<i64>> = shots.map(|shots| shots.iter().filter_map(taken_at).collect());
    let mut out = Loaded {
        tracks: Vec::new(),
        skipped: Vec::new(),
        far: 0,
    };
    let mut kept = Vec::new();
    for result in results {
        match (result, &times) {
            (Ok((_, points)), Some(times)) if !is_near(&points, times) => out.far += 1,
            (Ok((name, points)), _) => {
                let row = |p: &Point| (p.time, p.lat, p.lon, p.ele);
                out.tracks.push(Line {
                    name,
                    points: points.iter().map(row).collect(),
                });
                kept.push(points);
            }
            (Err(e), Some(_)) => out.skipped.push(e),
            (Err(e), None) => return Err(e),
        }
    }
    *tracks.0.lock().map_err(|e| e.to_string())? = kept;
    Ok(Some(out))
}

/// Unix seconds. Without a time zone, the time counts as UTC, which is up to 14 hours off.
fn taken_at(shot: &Shot) -> Option<i64> {
    let zone = shot.zone.as_deref().unwrap_or("Z");
    exif::instant(shot.taken.as_deref()?, zone).ok()
}

/// The tracks in use. The others stay in the list, but empty, so that the indexes do not change.
fn used<'a>(tracks: &'a [Vec<Point>], without: &[usize]) -> Vec<&'a [Point]> {
    let points = |(i, points): (usize, &'a Vec<Point>)| match without.contains(&i) {
        true => &[],
        false => points.as_slice(),
    };
    tracks.iter().enumerate().map(points).collect()
}

fn find(shot: Shot, tracks: &[&[Point]], correction: i64, max_gap: i64) -> Match {
    let time = shot
        .taken
        .zip(shot.zone)
        .and_then(|(taken, zone)| exif::instant(&taken, &zone).ok())
        .map(|t| t + correction);
    let at = time.and_then(|t| track::locate_any(tracks, t, max_gap));
    Match {
        path: shot.path,
        time,
        position: at.map(|(_, p)| (p.lat, p.lon)),
        ele: at.and_then(|(_, p)| p.ele),
        track: at.and_then(|(track, _)| track),
    }
}

/// `correction` is the number of seconds that the camera clock was slow, `without` holds the indexes
/// of the tracks to leave out.
#[tauri::command(async)]
fn match_track(
    shots: Vec<Shot>,
    correction: i64,
    max_gap: i64,
    without: Vec<usize>,
    tracks: State<Tracks>,
) -> Result<Vec<Match>, String> {
    let tracks = tracks.0.lock().map_err(|e| e.to_string())?;
    let tracks = used(&tracks, &without);
    Ok(shots
        .into_iter()
        .map(|s| find(s, &tracks, correction, max_gap))
        .collect())
}

/// Works out new capture times and UTC offsets; `None` where that is not possible. `slow` is the
/// number of seconds that the camera clock was behind. With `to`, the times are converted from
/// the zone of each shot to that one.
#[tauri::command(async)]
fn correct_times(
    shots: Vec<Shot>,
    slow: i64,
    to: Option<String>,
) -> Vec<Option<(String, Option<String>)>> {
    let correct = |shot: Shot| {
        let zones = match &to {
            Some(to) => Some((shot.zone.as_deref()?, to.as_str())),
            None => None,
        };
        exif::corrected(&shot.taken?, slow, zones).ok()
    };
    shots.into_iter().map(correct).collect()
}

/// When a track passed a place, preferring the pass closest to `near`.
#[tauri::command(async)]
fn track_time_at(
    at: (f64, f64),
    near: i64,
    max_gap: i64,
    without: Vec<usize>,
    tracks: State<Tracks>,
) -> Result<Option<Pass>, String> {
    let tracks = tracks.0.lock().map_err(|e| e.to_string())?;
    let tracks = used(&tracks, &without);
    Ok(track::time_at(&tracks, at, near, max_gap).map(|(time, metres)| Pass { time, metres }))
}

/// Looks up coordinates, a place or an address. Only the text is sent, and only for places and addresses.
#[tauri::command(async)]
fn find_place(
    text: String,
    service: String,
    language: String,
    finder: State<Finder>,
) -> Result<Vec<Place>, String> {
    finder
        .find(&text, &service, &language)
        .map_err(|e| format!("{e:#}"))
}

/// The names of the places around each position, the best guess first; none where no place is near.
/// Nothing is sent.
#[tauri::command(async)]
fn place_names(at: Vec<(f64, f64)>, language: String) -> Vec<Vec<names::Names>> {
    let places = names::Places::included();
    at.into_iter().map(|p| places.near(p, &language)).collect()
}

/// Version of ExifTool, for the About window.
#[tauri::command(async)]
fn exiftool_version() -> Result<String, String> {
    exif::version(exiftool()).map_err(|e| format!("{e:#}"))
}

/// The address of a page that the app may show in the browser; the About window links to them.
fn page_address(page: &str) -> Option<String> {
    let mut pages: HashMap<String, String> =
        serde_json::from_str(include_str!("../../src/pages.json")).ok()?;
    pages.remove(page)
}

/// Takes a name instead of an address, so that the window cannot open anything else.
#[tauri::command(async)]
fn open_page(page: String) -> Result<(), String> {
    let address = page_address(&page).ok_or("unknown page")?;
    show_page(&address).map_err(|e| format!("cannot open the browser: {e}"))
}

#[cfg(not(target_os = "linux"))]
fn show_page(address: &str) -> std::io::Result<()> {
    open::that_detached(address)
}

/// An AppImage points the variables of its process to its own files. The browser is another
/// program and could fail with those, so it gets the variables without them.
#[cfg(target_os = "linux")]
fn show_page(address: &str) -> std::io::Result<()> {
    let image = std::env::var("APPDIR").unwrap_or_default();
    let mut result = Err(std::io::ErrorKind::NotFound.into());
    for mut command in open::commands(address) {
        if !image.is_empty() {
            for (name, value) in std::env::vars_os() {
                match value.to_str().map(|v| outside(v, &image)) {
                    _ if name == "GTK_THEME" => command.env_remove(name),
                    Some(Some(rest)) => command.env(name, rest),
                    Some(None) => command.env_remove(name),
                    None => continue,
                };
            }
        }
        match command.spawn() {
            Ok(mut child) => {
                // It can run as long as the browser; without this it would stay as a zombie.
                std::thread::spawn(move || child.wait());
                return Ok(());
            }
            Err(e) => result = Err(e),
        }
    }
    result
}

/// The entries of a variable such as `PATH` that are not in the folder; `None` if all are.
#[cfg(target_os = "linux")]
fn outside(value: &str, folder: &str) -> Option<String> {
    if !value.contains(folder) {
        return Some(value.to_owned());
    }
    let rest: Vec<&str> = value
        .split(':')
        .filter(|entry| !entry.is_empty() && !Path::new(entry).starts_with(folder))
        .collect();
    (!rest.is_empty()).then(|| rest.join(":"))
}

/// The usual menu, but Quit closes the main window. The Quit of macOS ends the app at once,
/// so the app could not ask about unsaved changes.
#[cfg(target_os = "macos")]
fn with_quit_that_asks(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    use tauri::menu::{Menu, MenuItem};
    builder
        .menu(|app| {
            let menu = Menu::default(app)?;
            let items = menu.items()?;
            if let Some(first) = items.first().and_then(|item| item.as_submenu()) {
                // Quit is the last item of the app's own menu.
                if let Some(last) = first.items()?.len().checked_sub(1) {
                    first.remove_at(last)?;
                }
                let title = format!("Quit {}", app.package_info().name);
                first.append(&MenuItem::with_id(app, "quit", title, true, Some("Cmd+Q"))?)?;
            }
            Ok(menu)
        })
        .on_menu_event(|app, event| {
            if event.id() == "quit" {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.close();
                }
            }
        })
}

fn main() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = with_quit_that_asks(builder);
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .manage(Opened::default())
        .manage(Rest::default())
        .manage(Stop::default())
        .manage(Tracks::default())
        .manage(Finder::default())
        .manage(Viewed::default())
        .on_window_event(|window, event| {
            // Without the main window, the photo window would keep the app running.
            if window.label() == "main" && matches!(event, WindowEvent::Destroyed) {
                if let Some(viewer) = window.get_webview_window(VIEWER) {
                    let _ = viewer.close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            folder_ready,
            open_folder,
            read_rest,
            stop_reading,
            thumbnail,
            preview,
            show_photo,
            viewed_name,
            viewed_photo,
            metadata,
            save,
            unclear_csv,
            track_files,
            only_tracks,
            load_track,
            match_track,
            track_time_at,
            correct_times,
            find_place,
            place_names,
            exiftool_version,
            open_page
        ])
        .run(tauri::generate_context!())
        .expect("cannot start the window");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_its_own_pages() {
        assert_eq!(
            page_address("exiftool").as_deref(),
            Some("https://exiftool.org")
        );
        assert_eq!(page_address("https://example.org"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn keeps_the_app_image_out_of_other_programs() {
        let out = |value| outside(value, "/tmp/.mount_a");
        assert_eq!(
            out("/tmp/.mount_a/usr/bin/:/usr/bin:/bin").as_deref(),
            Some("/usr/bin:/bin")
        );
        assert_eq!(out("/tmp/.mount_a/usr/lib/:"), None);
        assert_eq!(out("de_DE.UTF-8").as_deref(), Some("de_DE.UTF-8"));
    }

    #[test]
    fn corrects_the_camera_clock() {
        let start = exif::instant("2026:05:01 10:00:00", "Z").unwrap();
        let points = [(0, 1.0), (100, 2.0)].map(|(s, lat)| Point {
            time: start + s,
            lat,
            lon: 0.0,
            ele: None,
        });
        let at = |taken: Option<&str>, zone: Option<&str>, correction| {
            let shot = Shot {
                path: "a.jpg".into(),
                taken: taken.map(Into::into),
                zone: zone.map(Into::into),
            };
            let m = find(shot, &[&points], correction, 300);
            (m.time.map(|t| t - start), m.position)
        };
        // The camera showed 12:00:40, but was ten seconds slow.
        let taken = Some("2026:05:01 12:00:40");
        assert_eq!(at(taken, Some("+02:00"), 10), (Some(50), Some((1.5, 0.0))));
        assert_eq!(at(taken, Some("+01:00"), 0), (Some(3640), None));
        // An unknown time zone is never taken for UTC.
        assert_eq!(at(taken, None, 0), (None, None));
        assert_eq!(at(None, Some("Z"), 0), (None, None));
    }

    #[test]
    fn leaves_out_tracks_of_other_days() {
        let hour = 3600;
        let track = [100 * hour, 110 * hour].map(|time| Point {
            time,
            lat: 0.0,
            lon: 0.0,
            ele: None,
        });
        assert!(is_near(&track, &[0, 105 * hour]));
        assert!(is_near(&track, &[76 * hour]) && is_near(&track, &[134 * hour]));
        assert!(!is_near(&track, &[75 * hour, 135 * hour]));
        assert!(!is_near(&track, &[]) && !is_near(&[], &[0]));
    }

    #[test]
    fn unused_tracks_keep_their_place() {
        let point = |lat| Point {
            time: 5,
            lat,
            lon: 0.0,
            ele: None,
        };
        let tracks = [vec![point(1.0)], vec![point(2.0)]];
        let at = |without: &[usize]| track::locate_any(&used(&tracks, without), 5, 60);
        assert_eq!(at(&[]), Some((Some(0), point(1.0))));
        assert_eq!(at(&[0]), Some((Some(1), point(2.0))));
        assert_eq!(at(&[0, 1]), None);
    }

    #[test]
    fn tells_track_folders_from_photo_folders() {
        let dir = std::env::temp_dir().join(format!("geosetter-tracks-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder.gpx")).unwrap();
        assert!(!only_tracks(dir.clone()));
        for name in ["b.GPX", "a.csv", ".hidden.gpx", "notes.txt"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        assert_eq!(
            track_files(dir.clone()).unwrap(),
            [dir.join("a.csv"), dir.join("b.GPX")]
        );
        assert!(only_tracks(dir.clone()));
        std::fs::write(dir.join("p.jpg"), "").unwrap();
        assert!(!only_tracks(dir.clone()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reports_every_item() {
        let seen = std::cell::RefCell::new(Vec::new());
        let out = each(
            vec![1, 2],
            |p| seen.borrow_mut().push(p),
            || false,
            |n| n * 10,
        );
        assert_eq!(out, [10, 20]);
        assert_eq!(seen.into_inner(), [(0, 2), (1, 2), (2, 2)]);
    }

    #[test]
    fn stops_between_items() {
        let done = std::cell::Cell::new(0);
        let work = |n| {
            done.set(done.get() + 1);
            n
        };
        assert_eq!(
            each(vec![1, 2, 3], |_| (), || done.get() == 2, work),
            [1, 2]
        );
        assert_eq!(done.get(), 2);
    }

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
