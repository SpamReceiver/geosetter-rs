//! Replaces a file without ever opening it for writing.
//!
//! All work happens on a copy in the same folder. The copy only takes the
//! place of the original after it has been checked and flushed to disk.
use crate::attrs::{self, Dates};
#[cfg(windows)]
use crate::rights::Descriptor;
#[cfg(windows)]
use anyhow::anyhow;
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

/// Some network drives cannot flush. The content is read back in any case, so only an error
/// about the content itself, such as a full disk, counts.
fn flush(path: &Path) -> Result<()> {
    let file = patiently("open for flushing", || {
        OpenOptions::new().write(true).open(path)
    })?;
    match file.sync_all() {
        Err(e) if !unsupported(&e) => Err(e).context("flush to the drive"),
        _ => Ok(()),
    }
}

fn unsupported(e: &io::Error) -> bool {
    use io::ErrorKind::{InvalidInput, Unsupported};
    // ENOTTY; on Windows ERROR_INVALID_FUNCTION and ERROR_NOT_SUPPORTED
    let codes: &[i32] = if cfg!(windows) { &[1, 50] } else { &[25] };
    matches!(e.kind(), InvalidInput | Unsupported)
        || e.raw_os_error().is_some_and(|n| codes.contains(&n))
}

/// Makes a rename durable where the system can do that. Without it the rename is still done.
fn flush_folder(path: &Path) {
    #[cfg(unix)]
    if let Some(dir) = std::path::absolute(path)
        .ok()
        .as_deref()
        .and_then(Path::parent)
    {
        let _ = fs::File::open(dir).and_then(|dir| dir.sync_all());
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Copies a file with everything that belongs to it, or, if the drive refuses that, its content.
fn copy(from: &Path, content: &[u8], to: &Path) -> Result<()> {
    if patiently("copy", || fs::copy(from, to)).is_err() {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        patiently("create working copy", || {
            io::Write::write_all(&mut options.open(to)?, content)
        })?;
    }
    if patiently("check working copy", || fs::read(to))? != content {
        bail!("working copy differs from the original");
    }
    Ok(())
}

pub fn backup_path(path: &Path) -> Result<PathBuf> {
    let mut n = name(path)?;
    n.push("_original");
    Ok(path.with_file_name(n))
}

/// Puts the finished copy in the place of the original. The first original is kept for good.
/// Returns what the drive did not keep.
#[cfg(unix)]
fn install(new: Temp, path: &Path, old: &Original) -> Result<Vec<String>> {
    let mut lost = attrs::carry_over(path, &old.meta, &new.0)?;
    let backup = backup_path(path)?;
    let first = !backup.exists();
    // A second name for the original file itself: nothing is copied, and every
    // attribute including the creation date stays with it.
    if first && fs::hard_link(path, &backup).is_err() {
        let tmp = temp(path, "backup")?;
        copy(path, &old.content, &tmp.0)?;
        lost.extend(attrs::carry_over(path, &old.meta, &tmp.0)?);
        flush(&tmp.0)?;
        old.dates.give(&tmp.0);
        fs::rename(&tmp.0, &backup).context("create backup")?;
    }
    flush_folder(path);
    if let Err(e) = fs::rename(&new.0, path) {
        // Nothing was written, so a backup made just now is only a stray copy.
        if first && fs::read(path).is_ok_and(|now| now == old.content) {
            let _ = fs::remove_file(backup);
        }
        return Err(e).context("replace original");
    }
    flush_folder(path);
    lost.dedup();
    Ok(lost)
}

#[cfg(windows)]
pub(crate) fn wide(path: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let path = std::path::absolute(path)?;
    Ok(path.as_os_str().encode_wide().chain([0]).collect())
}

/// Unlike a rename, this keeps the access rights of the replaced file, or fails.
/// The original itself becomes the backup.
#[cfg(windows)]
fn swap(new: &Path, path: &Path, backup: Option<&Path>) -> io::Result<()> {
    use std::ptr;
    use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;
    let (path, new) = (wide(path)?, wide(new)?);
    let backup = backup.map(wide).transpose()?;
    // SAFETY: all strings are NUL-terminated and outlive the call; the other pointers may be null.
    let ok = unsafe {
        ReplaceFileW(
            path.as_ptr(),
            new.as_ptr(),
            backup.as_ref().map_or(ptr::null(), |b| b.as_ptr()),
            0,
            ptr::null(),
            ptr::null(),
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Whether `file` lets nobody in who is kept out by `old`, the descriptor of another file.
#[cfg(windows)]
fn as_private(file: &Path, old: &Descriptor) -> Result<bool> {
    let now = Descriptor::of(file).and_then(|d| d.rights());
    let old = old.rights();
    Ok(!now
        .context("cannot read the access rights")?
        .wider_than(&old.context("cannot read the access rights")?))
}

/// Gives the finished copy the access rights of the original, unless it is as private anyway.
/// `ReplaceFileW` does that too, but on some network drives it succeeds without having done it.
#[cfg(windows)]
fn keep_private(new: &Path, rights: &Descriptor) -> Result<()> {
    if as_private(new, rights)? {
        return Ok(());
    }
    rights
        .give(new)
        .context("cannot keep who can open the file")?;
    if !as_private(new, rights)? {
        bail!("cannot keep who can open the file: the drive ignores access rights");
    }
    Ok(())
}

/// For drives where `ReplaceFileW` fails.
#[cfg(windows)]
fn swap_by_renaming(new: &Path, path: &Path, backup: Option<&Path>) -> Result<()> {
    let Some(backup) = backup else {
        return patiently("rename working copy", || fs::rename(new, path));
    };
    patiently("rename original", || fs::rename(path, backup))?;
    let done = patiently("rename working copy", || fs::rename(new, path));
    if done.is_err() {
        patiently("restore original", || fs::rename(backup, path))
            .with_context(|| format!("the original is now {}", backup.display()))?;
    }
    done
}

/// Puts the finished copy in the place of the original. The first original is kept for good.
/// Returns what the drive did not keep.
#[cfg(windows)]
fn install(new: Temp, path: &Path, old: &Original) -> Result<Vec<String>> {
    let kept = backup_path(path)?;
    let backup = (!kept.exists()).then_some(kept.as_path());
    let rights = match Descriptor::of(path) {
        // The drive has no access rights.
        Err(e) if unsupported(&e) => Ok(None),
        found => found.map(Some),
    };
    if let Ok(Some(rights)) = &rights {
        keep_private(&new.0, rights)?;
    }
    if let Err(e) = patiently("replace original", || swap(&new.0, path, backup)) {
        let gone = matches!(path.try_exists(), Ok(false));
        if gone {
            // `ReplaceFileW` can fail halfway. The finished copy is complete, so it goes on.
            if patiently("replace original", || fs::rename(&new.0, path)).is_err() {
                let copy = new.0.clone();
                std::mem::forget(new); // possibly the only file left
                bail!("{e:#}; the finished file is {}", copy.display());
            }
        } else if e.downcast_ref::<io::Error>().is_some_and(in_use) {
            return Err(e);
        } else {
            rights
                .as_ref()
                .map_err(|e| anyhow!("cannot read who can open the file: {e}"))
                .and_then(|_| swap_by_renaming(&new.0, path, backup))
                .with_context(|| format!("{e:#}"))?;
        }
    }
    let mut lost = Vec::new();
    if let Ok(Some(rights)) = rights {
        if as_private(path, &rights).is_ok_and(|private| !private) {
            lost.push("other people may now be able to open the file".into());
        }
    }
    lost.extend(attrs::restore_marks(&old.meta, path));
    Ok(lost)
}

/// The file as it was before.
struct Original {
    content: Vec<u8>,
    #[cfg_attr(not(any(unix, windows)), allow(dead_code))]
    meta: fs::Metadata,
    dates: Dates,
}

/// `edit` changes the copy and must return an error unless the copy is good.
/// Returns what the drive did not keep, although the file was saved.
pub fn replace(path: &Path, edit: impl FnOnce(&Path) -> Result<()>) -> Result<Vec<String>> {
    let dates = Dates::of(&fs::metadata(path)?)?;
    replace_dated(path, dates, edit)
}

fn replace_dated(
    path: &Path,
    dates: Dates,
    edit: impl FnOnce(&Path) -> Result<()>,
) -> Result<Vec<String>> {
    if fs::symlink_metadata(path)?.is_symlink() {
        bail!("{} is a link; use the real file", path.display());
    }
    let meta = fs::metadata(path)?;
    if cfg!(windows) && meta.permissions().readonly() {
        bail!("the file is write-protected");
    }
    let content = patiently("read original", || fs::read(path))?;
    let old = Original {
        content,
        meta,
        dates,
    };
    let tmp = temp(path, "new")?;
    copy(path, &old.content, &tmp.0)?;
    // ExifTool does not wait by itself.
    patiently("open working copy", || {
        OpenOptions::new().write(true).open(&tmp.0)
    })?;
    edit(&tmp.0)?;
    let after = patiently("read working copy", || fs::read(&tmp.0))?;
    flush(&tmp.0)?;
    let _ = old.dates.set(&tmp.0); // checked once the file is in its place
    if patiently("read original again", || fs::read(path))? != old.content {
        bail!("file was changed by another program; nothing written");
    }
    let mut lost = install(tmp, path, &old)?;
    match patiently("read again", || fs::read(path)) {
        Ok(now) if now == after => {}
        Ok(_) => bail!(
            "read-back differs; restore from {}",
            backup_path(path)?.display()
        ),
        Err(e) => lost.push(format!("the saved file could not be checked ({e:#})")),
    }
    if !old.dates.give(path) {
        lost.push("the drive did not keep the file date".into());
    }
    Ok(lost)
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
    flush_folder(path);
    Ok(())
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
        let kept = replace_dated(&f, dates, |copy| Ok(fs::write(copy, "new")?));
        assert_eq!(kept.unwrap(), ["the drive did not keep the file date"]);
        assert_eq!(fs::read(&f).unwrap(), b"new");
        assert_eq!(files(&f), ["a.jpg", "a.jpg_original"]);
    }

    fn run(program: &str, args: &[&str]) -> bool {
        let out = std::process::Command::new(program).args(args).output();
        out.is_ok_and(|out| out.status.success())
    }

    /// Servers and backup programs clear the mark "archive", and writing sets it again.
    #[test]
    fn ignores_the_archive_mark_but_keeps_hidden() {
        use std::os::windows::fs::MetadataExt;
        let f = photo("marks");
        assert!(run("attrib", &["-a", "+h", f.to_str().unwrap()]));
        // Some file servers cannot hide files.
        let hidden = || fs::metadata(&f).unwrap().file_attributes() & 2;
        let before = hidden();
        assert_eq!(save(&f, |_| ()), Ok(()));
        assert_eq!(fs::read(&f).unwrap(), b"new");
        assert_eq!(hidden(), before);
    }

    #[test]
    fn leaves_a_write_protected_photo_alone() {
        let f = photo("protected");
        let name = f.to_str().unwrap();
        if !run("attrib", &["+r", name]) || !fs::metadata(&f).unwrap().permissions().readonly() {
            return; // some file servers have no such mark
        }
        let error = save(&f, |_| ()).unwrap_err();
        assert!(run("attrib", &["-r", name]));
        assert!(error.contains("write-protected"), "{error}");
        assert_eq!(fs::read(&f).unwrap(), b"old");
        assert_eq!(files(&f), ["a.jpg"]);
    }

    /// A share like those of many network drives: files can be changed, but not who may open them.
    #[test]
    fn saves_where_access_rights_cannot_be_changed() {
        let f = photo("share");
        let secret = f.with_file_name("b.jpg");
        fs::write(&secret, "old").unwrap();
        let user = std::env::var("USERNAME").unwrap();
        let name = format!("geosetter-{}", std::process::id());
        let folder = f.parent().unwrap().to_str().unwrap().to_owned();
        let path = format!("{name}={folder}");
        if !run("net", &["share", &path, &format!("/grant:{user},CHANGE")]) {
            eprintln!("skipped: cannot share {folder}");
            return;
        }
        let shared = PathBuf::from(format!(r"\\localhost\{name}"));
        let normal = save(&shared.join("a.jpg"), |_| ());
        // Only this user, while new files in the folder are open to everyone.
        let everyone = "*S-1-1-0:(OI)(CI)R";
        let only = format!("{user}:F");
        let closed = ["/inheritance:r", "/grant:r", &only];
        assert!(run(
            "icacls",
            &[&[secret.to_str().unwrap()][..], &closed].concat()
        ));
        assert!(run("icacls", &[&folder, "/grant", everyone]));
        let before = Descriptor::of(&secret).unwrap();
        let private = save(&shared.join("b.jpg"), |_| ());
        assert!(run("net", &["share", &name, "/delete", "/y"]));
        assert_eq!(normal, Ok(()));
        assert_eq!(fs::read(&f).unwrap(), b"new");
        // Windows decides whether the owner may still set the rights. Either way it stays private.
        eprintln!("private photo: {private:?}");
        assert!(as_private(&secret, &before).unwrap());
        if let Err(error) = private {
            assert!(error.contains("who can open the file"), "{error}");
            assert_eq!(fs::read(&secret).unwrap(), b"old");
            assert_eq!(files(&f), ["a.jpg", "a.jpg_original", "b.jpg"]);
        } else {
            assert_eq!(fs::read(&secret).unwrap(), b"new");
            assert!(as_private(&backup_path(&secret).unwrap(), &before).unwrap());
        }
    }

    #[test]
    fn keeps_a_private_photo_and_its_backup_private() {
        let f = photo("private");
        let folder = f.parent().unwrap().to_str().unwrap().to_owned();
        let only = format!("{}:F", std::env::var("USERNAME").unwrap());
        let closed = [f.to_str().unwrap(), "/inheritance:r", "/grant:r", &only];
        if !run("icacls", &closed) || !run("icacls", &[&folder, "/grant", "*S-1-1-0:(OI)(CI)R"]) {
            return; // no access rights here
        }
        let before = Descriptor::of(&f).unwrap();
        assert_eq!(save(&f, |_| ()), Ok(()));
        for file in [&f, &backup_path(&f).unwrap()] {
            assert!(as_private(file, &before).unwrap());
        }
    }

    /// Through the file sharing of Windows, which administrators can reach on their own computer.
    #[test]
    fn keeps_dates_on_a_network_drive() {
        let f = photo("network");
        let local = f.to_str().unwrap().to_owned();
        if local.starts_with(r"\\") {
            return; // all tests run on a network drive
        }
        let shared = PathBuf::from(format!(r"\\localhost\{}$\{}", &local[..1], &local[3..]));
        if !shared.exists() {
            eprintln!("skipped: this account cannot reach {}", shared.display());
            return;
        }
        let before = fs::metadata(&shared).unwrap();
        std::thread::sleep(Duration::from_secs(3)); // more than what counts as rounding
        let lost = replace(&shared, |copy| Ok(fs::write(copy, "new")?)).unwrap();
        assert_eq!(lost, [""; 0]);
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
