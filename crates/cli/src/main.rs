use anyhow::{bail, Result};
use clap::Parser;
use geosetter_core::{exif, track};
use std::path::PathBuf;

/// Geotag photos from a track. Without --write nothing is changed.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Track file: .gpx, .kml, .json, .geojson or .csv
    #[arg(long)]
    track: PathBuf,
    /// Camera UTC offset such as +01:00, used if the photo has none
    #[arg(long, allow_hyphen_values = true)]
    offset: Option<String>,
    /// Longest track gap to interpolate across, in seconds
    #[arg(long, default_value_t = 300)]
    max_gap: i64,
    #[arg(long, default_value = "time")]
    time_col: String,
    #[arg(long, default_value = "lat")]
    lat_col: String,
    #[arg(long, default_value = "lon")]
    lon_col: String,
    #[arg(long)]
    ele_col: Option<String>,
    #[arg(long, default_value_t = ',')]
    delimiter: char,
    #[arg(long, default_value = "exiftool")]
    exiftool: String,
    #[arg(long)]
    write: bool,
    #[arg(required = true)]
    photos: Vec<PathBuf>,
}

fn main() -> Result<()> {
    let a = Args::parse();
    if !a.delimiter.is_ascii() {
        bail!("delimiter must be ASCII");
    }
    let cols = track::CsvColumns {
        time: a.time_col,
        lat: a.lat_col,
        lon: a.lon_col,
        ele: a.ele_col,
        delimiter: a.delimiter as u8,
        zone: None,
    };
    let points = track::load(&a.track, Some(&cols))?;
    if points.is_empty() {
        bail!("no timed points in track");
    }
    let mut failed = 0;
    for photo in &a.photos {
        let result = (|| -> Result<String> {
            let (time, used_offset) = exif::taken(&a.exiftool, photo, a.offset.as_deref())?;
            let Some(p) = track::locate(&points, time, a.max_gap) else {
                return Ok("skipped: no track position at capture time".into());
            };
            let mut line = format!("{:.6}, {:.6}", p.lat, p.lon);
            if a.write {
                let offset = a.offset.as_deref().filter(|_| used_offset);
                let done = exif::write_position(&a.exiftool, photo, &p, offset)?;
                line += &format!(" -> {}", done.file.display());
                if !done.lost.is_empty() {
                    line += &format!(" (note: {})", done.lost.join("; "));
                }
            }
            Ok(line)
        })();
        match result {
            Ok(line) => println!("{}: {line}", photo.display()),
            Err(e) => {
                failed += 1;
                eprintln!("{}: {e:#}", photo.display());
            }
        }
    }
    if failed > 0 {
        bail!("{failed} photo(s) failed");
    }
    Ok(())
}
