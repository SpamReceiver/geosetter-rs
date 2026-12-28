//! Replaces a file without ever opening it for writing.
//!
//! All work happens on a copy in the same folder. The copy only takes the
//! place of the original after it has been checked and flushed to disk.
use crate::attrs;
use anyhow::{bail, Context, Result};
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};

/// Removes the working copy on every early return.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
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
    OpenOptions::new()
        .write(true)
        .open(path)?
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
fn back_up(path: &Path, meta: &fs::Metadata, content: &[u8]) -> Result<()> {
    let backup = backup_path(path)?;
    if backup.exists() {
        return Ok(());
    }
    // A second name for the original file itself: nothing is copied, and every
    // attribute including the creation date stays with it.
    #[cfg(unix)]
    if fs::hard_link(path, &backup).is_ok() {
        return flush_folder(&backup);
    }
    let tmp = temp(path, "backup")?;
    fs::copy(path, &tmp.0).context("create backup")?;
    attrs::carry_over(path, meta, &tmp.0)?;
    flush(&tmp.0)?;
    if fs::read(&tmp.0)? != content {
        bail!("backup differs from the original");
    }
    fs::rename(&tmp.0, &backup).context("create backup")?;
    flush_folder(&backup)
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
    let Err(e) = swap(&tmp.0, path) else {
        return Ok(());
    };
    if !path.exists() && fs::rename(&tmp.0, path).is_err() {
        let kept = tmp.0.clone();
        std::mem::forget(tmp);
        bail!(
            "replace original: {e}; the finished file is {}",
            kept.display()
        );
    }
    Err(e).context("replace original")
}

/// `edit` changes the copy and must return an error unless the copy is good.
pub fn replace(path: &Path, edit: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    if fs::symlink_metadata(path)?.is_symlink() {
        bail!("{} is a link; use the real file", path.display());
    }
    let meta = fs::metadata(path)?;
    let before = fs::read(path)?;
    let tmp = temp(path, "new")?;
    fs::copy(path, &tmp.0).context("create working copy")?;
    if fs::read(&tmp.0)? != before {
        bail!("working copy differs from the original");
    }
    edit(&tmp.0)?;
    let after = fs::read(&tmp.0)?;
    attrs::carry_over(path, &meta, &tmp.0)?;
    flush(&tmp.0)?;
    if fs::read(path)? != before {
        bail!("file was changed by another program; nothing written");
    }
    back_up(path, &meta, &before)?;
    install(tmp, path)?;
    flush_folder(path)?;
    if fs::read(path)? != after {
        bail!(
            "read-back differs; restore from {}",
            backup_path(path)?.display()
        );
    }
    Ok(())
}

/// Creates a file that does not exist yet, complete or not at all.
pub fn create(path: &Path, make: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let tmp = temp(path, "new")?;
    make(&tmp.0)?;
    flush(&tmp.0)?;
    if path.exists() {
        bail!("{} appeared meanwhile; nothing written", path.display());
    }
    fs::rename(&tmp.0, path)?;
    flush_folder(path)
}
