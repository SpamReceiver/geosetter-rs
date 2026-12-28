//! Replaces a file without ever opening it for writing.
//!
//! All work happens on a copy in the same folder. The copy only takes the
//! place of the original after it has been checked and flushed to disk.
use crate::attrs::{self, Dates};
use anyhow::{bail, Context, Result};
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long to wait for another program to close a file.
const PATIENCE: Duration = Duration::from_secs(10);

/// Windows refuses access while another program has the file open in a conflicting way.
/// Virus scanners, search indexes and file servers do that briefly to new files.
fn in_use(e: &io::Error) -> bool {
    // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION, ERROR_UNABLE_TO_REMOVE_REPLACED
    cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33 | 1175))
}

/// Repeats `action` while the file is in use. `step` names it in the error message.
pub(crate) fn patiently<T>(step: &str, mut action: impl FnMut() -> io::Result<T>) -> Result<T> {
    let start = Instant::now();
    loop {
        match action() {
            Err(e) if in_use(&e) && start.elapsed() < PATIENCE => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) if in_use(&e) => {
                return Err(e).with_context(|| format!("{step}: another program has the file open"))
            }
            result => return result.with_context(|| step.to_owned()),
        }
    }
}

/// Removes the working copy on every early return.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = patiently("remove working file", || fs::remove_file(&self.0));
    }
}

fn name(path: &Path) -> Result<OsString> {
    Ok(path
        .file_name()
        .context("path has no file name")?
        .to_owned())
}

/// Same folder (so the final rename cannot become a copy) and same extension.
fn temp(path: &Path, role: &str) -> Result<Temp> {
    let mut n = OsString::from(format!(".geosetter-rs-{}-{role}-", std::process::id()));
    n.push(name(path)?);
    let temp = path.with_file_name(n);
    if temp.exists() {
        bail!("leftover working file: {}", temp.display());
    }
    Ok(Temp(temp))
}

fn flush(path: &Path) -> Result<()> {
    patiently("open for flushing", || {
        OpenOptions::new().write(true).open(path)
    })?
    .sync_all()
    .with_context(|| format!("flush {}", path.display()))
}

/// Makes a rename durable. Windows offers no equivalent for folders.
fn flush_folder(path: &Path) -> Result<()> {
    #[cfg(unix)]
    if let Some(dir) = std::path::absolute(path)?.parent() {
        fs::File::open(dir)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

pub fn backup_path(path: &Path) -> Result<PathBuf> {
    let mut n = name(path)?;
    n.push("_original");
    Ok(path.with_file_name(n))
}

/// Keeps the first original for good; later writes never replace it.
/// Returns whether this call created the backup.
fn back_up(path: &Path, meta: &fs::Metadata, dates: &Dates, content: &[u8]) -> Result<bool> {
    let backup = backup_path(path)?;
    if backup.exists() {
        return Ok(false);
    }
    // A second name for the original file itself: nothing is copied, and every
    // attribute including the creation date stays with it.
    #[cfg(unix)]
    if fs::hard_link(path, &backup).is_ok() {
        flush_folder(&backup)?;
        return Ok(true);
    }
    let tmp = temp(path, "backup")?;
    patiently("create backup", || fs::copy(path, &tmp.0))?;
    attrs::carry_over(path, meta, &tmp.0)?;
    flush(&tmp.0)?;
    dates.give(&tmp.0);
    if patiently("check backup", || fs::read(&tmp.0))? != content {
        bail!("backup differs from the original");
    }
    patiently("create backup", || fs::rename(&tmp.0, &backup))?;
    flush_folder(&backup)?;
    Ok(true)
}

#[cfg(not(windows))]
fn swap(new: &Path, path: &Path) -> std::io::Result<()> {
    fs::rename(new, path)
}

/// Unlike a rename, this keeps the access rights of the replaced file.
#[cfg(windows)]
fn swap(new: &Path, path: &Path) -> std::io::Result<()> {
    use std::{os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;
    let wide = |p: &Path| -> std::io::Result<Vec<u16>> {
        Ok(std::path::absolute(p)?
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect())
    };
    let (path, new) = (wide(path)?, wide(new)?);
    // SAFETY: both strings are NUL-terminated and outlive the call; the other pointers may be null.
    let ok = unsafe {
        ReplaceFileW(
            path.as_ptr(),
            new.as_ptr(),
            ptr::null(),
            0,
            ptr::null(),
            ptr::null(),
        )
    };
    if ok == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Puts the finished copy in place. `ReplaceFileW` can fail after removing the
/// old name; the new file is then the only one there and must not be cleaned up.
fn install(tmp: Temp, path: &Path) -> Result<()> {
    let Err(e) = patiently("replace original", || swap(&tmp.0, path)) else {
        return Ok(());
    };
    if !path.exists() && patiently("replace original", || fs::rename(&tmp.0, path)).is_err() {
        let kept = tmp.0.clone();
        std::mem::forget(tmp);
        bail!("{e:#}; the finished file is {}", kept.display());
    }
    Err(e)
}

/// `edit` changes the copy and must return an error unless the copy is good.
/// Returns whether the file has kept its dates.
pub fn replace(path: &Path, edit: impl FnOnce(&Path) -> Result<()>) -> Result<bool> {
    let dates = Dates::of(&fs::metadata(path)?)?;
    replace_dated(path, &dates, edit)
}

fn replace_dated(
    path: &Path,
    dates: &Dates,
    edit: impl FnOnce(&Path) -> Result<()>,
) -> Result<bool> {
    if fs::symlink_metadata(path)?.is_symlink() {
        bail!("{} is a link; use the real file", path.display());
    }
    let meta = fs::metadata(path)?;
    let before = patiently("read original", || fs::read(path))?;
    let tmp = temp(path, "new")?;
    patiently("create working copy", || fs::copy(path, &tmp.0))?;
    if patiently("check working copy", || fs::read(&tmp.0))? != before {
        bail!("working copy differs from the original");
    }
    // ExifTool does not wait by itself.
    patiently("open working copy", || {
        OpenOptions::new().write(true).open(&tmp.0)
    })?;
    edit(&tmp.0)?;
    let after = patiently("read working copy", || fs::read(&tmp.0))?;
    attrs::carry_over(path, &meta, &tmp.0)?;
    flush(&tmp.0)?;
    let _ = dates.set(&tmp.0); // checked once the file is in its place
    if patiently("read original again", || fs::read(path))? != before {
        bail!("file was changed by another program; nothing written");
    }
    let new_backup = back_up(path, &meta, dates, &before)?;
    if let Err(e) = install(tmp, path) {
        // Nothing was written, so a backup made just now is only a stray copy.
        if new_backup && fs::read(path).is_ok_and(|now| now == before) {
            let _ = fs::remove_file(backup_path(path)?);
        }
        return Err(e);
    }
    flush_folder(path)?;
    if patiently("saved, but not checked", || fs::read(path))? != after {
        bail!(
            "read-back differs; restore from {}",
            backup_path(path)?.display()
        );
    }
    Ok(dates.give(path))
}

/// Creates a file that does not exist yet, complete or not at all.
pub fn create(path: &Path, make: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let tmp = temp(path, "new")?;
    make(&tmp.0)?;
    flush(&tmp.0)?;
    if path.exists() {
        bail!("{} appeared meanwhile; nothing written", path.display());
    }
    patiently("create file", || fs::rename(&tmp.0, path))?;
    flush_folder(path)
}

/// Other programs, and ExifTool itself, open files in ways that stop everyone else on Windows.
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::Duration;

    const SHARE_READ: u32 = 1;
    const SHARE_WRITE: u32 = 2;

    fn photo(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("geosetter-{test}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.jpg");
        fs::write(&file, "old").unwrap();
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

    fn hold(file: &Path, share: u32) -> fs::File {
        let mut options = OpenOptions::new();
        options.read(true).share_mode(share).open(file).unwrap()
    }

    fn release_soon(held: fs::File) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(700));
            drop(held);
        });
    }

    fn save(photo: &Path, then: impl FnOnce(&Path)) -> std::result::Result<(), String> {
        replace(photo, |copy| {
            fs::write(copy, "new")?;
            then(copy);
            Ok(())
        })
        .map(drop)
        .map_err(|e| format!("{e:#}"))
    }

    /// Windows cannot store the first date it knows, much as some network drives refuse others.
    #[test]
    fn saves_even_if_the_dates_are_lost() {
        let f = photo("dates");
        let never = std::time::UNIX_EPOCH - Duration::from_secs(11_644_473_600);
        let dates = Dates {
            modified: never,
            accessed: never,
            created: never,
        };
        let kept = replace_dated(&f, &dates, |copy| Ok(fs::write(copy, "new")?));
        assert!(!kept.unwrap());
        assert_eq!(fs::read(&f).unwrap(), b"new");
        assert_eq!(files(&f), ["a.jpg", "a.jpg_original"]);
    }

    /// Through the file sharing of Windows, which administrators can reach on their own computer.
    #[test]
    fn keeps_dates_on_a_network_drive() {
        let f = photo("network");
        let local = f.to_str().unwrap().to_owned();
        let shared = PathBuf::from(format!(r"\\localhost\{}$\{}", &local[..1], &local[3..]));
        if !shared.exists() {
            eprintln!("skipped: this account cannot reach {}", shared.display());
            return;
        }
        let before = fs::metadata(&shared).unwrap();
        std::thread::sleep(Duration::from_secs(3)); // more than what counts as rounding
        assert!(replace(&shared, |copy| Ok(fs::write(copy, "new")?)).unwrap());
        for file in [shared.clone(), backup_path(&shared).unwrap()] {
            let now = fs::metadata(file).unwrap();
            assert_eq!(now.modified().unwrap(), before.modified().unwrap());
            assert_eq!(now.created().unwrap(), before.created().unwrap());
        }
        assert_eq!(files(&f), ["a.jpg", "a.jpg_original"]);
    }

    /// Like a virus scanner that looks at every new file.
    #[test]
    fn waits_for_a_scan_of_the_working_copy() {
        let f = photo("scan");
        assert_eq!(
            save(&f, |copy| release_soon(hold(copy, SHARE_READ))),
            Ok(())
        );
        assert_eq!(fs::read(&f).unwrap(), b"new");
        assert_eq!(files(&f), ["a.jpg", "a.jpg_original"]);
    }

    /// ExifTool reads with these rights, for example for the metadata area.
    #[test]
    fn waits_for_a_reader_of_the_photo() {
        let f = photo("reader");
        release_soon(hold(&f, SHARE_READ | SHARE_WRITE));
        assert_eq!(save(&f, |_| ()), Ok(()));
        assert_eq!(fs::read(&f).unwrap(), b"new");
        assert_eq!(files(&f), ["a.jpg", "a.jpg_original"]);
    }

    #[test]
    fn photo_that_stays_open_is_left_as_it_was() {
        let f = photo("open");
        let held = hold(&f, SHARE_READ | SHARE_WRITE);
        let error = save(&f, |_| ()).unwrap_err();
        drop(held);
        assert_eq!(fs::read(&f).unwrap(), b"old");
        assert_eq!(files(&f), ["a.jpg"], "{error}");
        assert!(error.contains("another program"), "{error}");
    }
}
