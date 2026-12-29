//! Replaces a file without risking its content.
//!
//! All work happens on a copy in the same folder. The copy only takes the
//! place of the original after it has been checked and flushed to disk.
//!
//! Linux and some network drives cannot give the copy the creation date of the original.
//! There the original file stays and receives the content of the copy (`overwrite`). It is the only place that opens
//! an original for writing, and complete files with both contents exist meanwhile.
use crate::attrs::{self, Dates};
#[cfg(windows)]
use crate::rights::Descriptor;
#[cfg(windows)]
use anyhow::anyhow;
use anyhow::{bail, Context, Result};
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, Write};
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

/// Makes sure that a finished file has reached the drive.
fn flush(path: &Path, content: &[u8]) -> Result<()> {
    let mut file = patiently("open for flushing", || {
        OpenOptions::new().read(true).write(true).open(path)
    })?;
    if on_webdav(&file) {
        // Whoever wrote the file could not see whether it was uploaded, so this does it again.
        return fill(&mut file, content);
    }
    sync(&file)
}

/// Some network drives cannot flush. The content is read back in any case, so only an error
/// about the content itself, such as a full disk, counts.
fn sync(file: &fs::File) -> Result<()> {
    match file.sync_all() {
        Err(e) if !unsupported(&e) => return Err(e).context("flush to the drive"),
        _ => {}
    }
    if on_webdav(file) {
        upload(file).context("upload to the WebDAV server")?;
    }
    Ok(())
}

/// Windows changes a local copy of a file on a WebDAV server. It uploads the copy when the file
/// is closed, and tells nobody if that fails.
#[cfg(windows)]
fn on_webdav(file: &fs::File) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileRemoteProtocolInfo, GetFileInformationByHandleEx, FILE_REMOTE_PROTOCOL_INFO,
    };
    const WNNC_NET_DAV: u32 = 0x002E_0000;
    let mut info = FILE_REMOTE_PROTOCOL_INFO::default();
    let size = size_of::<FILE_REMOTE_PROTOCOL_INFO>() as u32;
    // SAFETY: the handle is open, and `info` has the given size and outlives the call.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle().cast(),
            FileRemoteProtocolInfo,
            (&raw mut info).cast(),
            size,
        )
    };
    ok != 0 && info.Protocol == WNNC_NET_DAV
}

#[cfg(windows)]
fn upload(file: &fs::File) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::NetworkManagement::WebDav::DavFlushFile;
    // SAFETY: the handle is open.
    match unsafe { DavFlushFile(file.as_raw_handle().cast()) } {
        0 => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

#[cfg(not(windows))]
fn on_webdav(_: &fs::File) -> bool {
    false
}

#[cfg(not(windows))]
fn upload(_: &fs::File) -> io::Result<()> {
    Ok(())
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
            options.open(to)?.write_all(content)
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

/// Where the finished copy waits while the original is overwritten. If it is still there
/// afterwards, that save was cut off.
fn saved_path(path: &Path) -> Result<PathBuf> {
    let mut n = name(path)?;
    n.push(SAVED);
    Ok(path.with_file_name(n))
}

const SAVED: &str = "_saved";

/// Names of the files in a folder that a cut-off save may have left damaged.
pub fn interrupted(folder: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        let saved = entry?.file_name();
        if let Some(name) = saved.to_str().and_then(|n| n.strip_suffix(SAVED)) {
            if Path::new(name).extension().is_some() && folder.join(name).is_file() {
                names.push(name.to_owned());
            }
        }
    }
    names.sort();
    Ok(names)
}

/// Makes sure that a copy of the original lets nobody in who is kept out by the original.
/// Returns what else the drive did not keep.
#[cfg(unix)]
fn keep_rights(copy: &Path, path: &Path, old: &Original) -> Result<Vec<String>> {
    attrs::carry_over(path, &old.meta, copy)
}

#[cfg(windows)]
fn keep_rights(copy: &Path, path: &Path, _: &Original) -> Result<Vec<String>> {
    match Descriptor::of(path) {
        Err(e) if unsupported(&e) => {} // the drive has no access rights
        found => keep_private(copy, &found.context("cannot read who can open the file")?)?,
    }
    Ok(Vec::new())
}

/// Whether the content of a file can be changed without changing another file as well. Backup
/// programs give unchanged files a second name instead of copying them, and a cut-off save
/// can leave the `_original` like that.
///
/// Linux forgets the number of names on a network drive once it opens the file, so it is asked
/// for by path first, and `Original` holds what it was before anything was opened.
fn may_overwrite(path: &Path, old: &Original) -> bool {
    if old.names != Some(1) || names_of(path) != Some(1) {
        return false;
    }
    let file = OpenOptions::new().read(true).write(true).open(path);
    match file {
        Ok(file) => names(&file).is_ok_and(|n| n == 1),
        // A write-protected photo is replaced. Anything else is reported by `overwrite`.
        Err(e) => e.kind() != io::ErrorKind::PermissionDenied,
    }
}

/// How many names a file has, if the drive tells.
fn names_of(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    let names = fs::metadata(path).map(|m| std::os::unix::fs::MetadataExt::nlink(&m));
    #[cfg(windows)]
    let names = fs::File::open(path).and_then(|file| names(&file));
    names.ok()
}

#[cfg(unix)]
fn names(file: &fs::File) -> io::Result<u64> {
    Ok(std::os::unix::fs::MetadataExt::nlink(&file.metadata()?))
}

#[cfg(windows)]
fn names(file: &fs::File) -> io::Result<u64> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open and `info` outlives the call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle().cast(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info.nNumberOfLinks.into())
}

/// Changes the content of an open file and checks it.
fn fill(file: &mut fs::File, content: &[u8]) -> Result<()> {
    file.rewind()?;
    file.write_all(content)?;
    file.set_len(content.len() as u64)?;
    sync(file)?;
    if read_open(file)? != content {
        bail!("read-back differs");
    }
    Ok(())
}

fn read_open(file: &mut fs::File) -> io::Result<Vec<u8>> {
    let mut content = Vec::new();
    file.rewind()?;
    file.read_to_end(&mut content)?;
    Ok(content)
}

/// Writes the finished content into the original file, which so keeps all that belongs to it.
/// A cut-off save can leave the photo damaged, but never the only complete file: the finished
/// copy is next to it, and the first original too.
fn overwrite(new: Temp, path: &Path, old: &Original, content: &[u8]) -> Result<Vec<String>> {
    // Checked again under the open file below; a second name must never be written through.
    // Both copies come first, so that nothing is touched if one of them fails.
    keep_rights(&new.0, path, old)?;
    let backup = backup_path(path)?;
    let first = !backup.exists();
    let mut lost = Vec::new();
    if first {
        let tmp = temp(path, "backup")?;
        copy(path, &old.content, &tmp.0)?;
        lost = keep_rights(&tmp.0, path, old)?;
        flush(&tmp.0, &old.content)?;
        let _ = old.dates.set(&tmp.0);
        patiently("create backup", || fs::rename(&tmp.0, &backup))?;
    }
    let saved = Temp(saved_path(path)?);
    let ready = patiently("keep finished copy", || fs::rename(&new.0, &saved.0));
    flush_folder(path);

    let mut options = OpenOptions::new();
    options.read(true).write(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 1); // others may only read
    let open = || -> Result<fs::File> {
        ready?;
        let mut file = patiently("open original", || options.open(path))?;
        if old.names != Some(1) || names(&file)? != 1 {
            bail!("the file has got a second name; nothing written");
        }
        if read_open(&mut file)? != old.content {
            bail!("file was changed by another program; nothing written");
        }
        Ok(file)
    };
    let result = open().map(|mut file| {
        let e = fill(&mut file, content).err()?;
        Some((e, fill(&mut file, &old.content).is_ok()))
    });
    let error = match result {
        Ok(None) => return Ok(lost),
        Ok(Some((e, false))) => {
            let copy = saved.0.clone();
            std::mem::forget(saved); // the only file with the new content
            bail!(
                "{e:#}; the photo may be damaged, the finished file is {}",
                copy.display()
            );
        }
        Ok(Some((e, true))) => {
            let _ = old.dates.set(path);
            e
        }
        Err(e) => e,
    };
    // The photo is as before, so a backup made just now is only a stray copy.
    if first && fs::read(path).is_ok_and(|now| now == old.content) {
        let _ = fs::remove_file(backup);
    }
    Err(error).context("write into original")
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
        flush(&tmp.0, &old.content)?;
        let _ = old.dates.set(&tmp.0);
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
    names: Option<u64>,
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
    let saved = saved_path(path)?;
    if saved.exists() {
        bail!(
            "an earlier save was cut off. If the photo is damaged, replace it with {}; otherwise delete that file",
            saved.display()
        );
    }
    let meta = fs::metadata(path)?;
    if cfg!(windows) && meta.permissions().readonly() {
        bail!("the file is write-protected");
    }
    let names = names_of(path);
    let content = patiently("read original", || fs::read(path))?;
    let old = Original {
        content,
        names,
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
    flush(&tmp.0, &after)?;
    let _ = old.dates.set(&tmp.0); // checked once the file is in its place
    if patiently("read original again", || fs::read(path))? != old.content {
        bail!("file was changed by another program; nothing written");
    }
    let mut lost = if old.dates.need_original(&tmp.0) && may_overwrite(path, &old) {
        overwrite(tmp, path, &old, &after)?
    } else {
        install(tmp, path, &old)?
    };
    match patiently("read again", || fs::read(path)) {
        Ok(now) if now == after => {}
        Ok(_) => bail!(
            "read-back differs; restore from {}",
            backup_path(path)?.display()
        ),
        Err(e) => lost.push(format!("the saved file could not be checked ({e:#})")),
    }
    if let Some(dates) = old.dates.give(path) {
        lost.push(format!("the drive did not keep the {dates}"));
    }
    Ok(lost)
}

/// Creates a file that does not exist yet, complete or not at all.
pub fn create(path: &Path, make: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let tmp = temp(path, "new")?;
    make(&tmp.0)?;
    flush(&tmp.0, &fs::read(&tmp.0)?)?;
    if path.exists() {
        bail!("{} appeared meanwhile; nothing written", path.display());
    }
    patiently("create file", || fs::rename(&tmp.0, path))?;
    flush_folder(path);
    Ok(())
}

#[cfg(test)]
mod overwriting {
    use super::*;

    fn start(test: &str) -> (PathBuf, Original, Temp) {
        let dir = std::env::temp_dir().join(format!("geosetter-{test}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.jpg");
        fs::write(&f, "the old content").unwrap();
        let meta = fs::metadata(&f).unwrap();
        let old = Original {
            content: b"the old content".to_vec(),
            names: names_of(&f),
            dates: Dates::of(&meta).unwrap(),
            meta,
        };
        let new = temp(&f, "new").unwrap();
        fs::write(&new.0, "new").unwrap();
        (f, old, new)
    }

    fn files(photo: &Path) -> Vec<String> {
        let mut v: Vec<_> = fs::read_dir(photo.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn keeps_the_file_itself_and_a_backup() {
        let (f, old, new) = start("in-place");
        let created = old.meta.created().ok();
        std::thread::sleep(Duration::from_secs(3)); // more than what counts as rounding
        overwrite(new, &f, &old, b"new").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"new");
        assert_eq!(fs::read(backup_path(&f).unwrap()).unwrap(), old.content);
        assert_eq!(files(&f), ["a.jpg", "a.jpg_original"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(fs::metadata(&f).unwrap().ino(), old.meta.ino());
        }
        // Some drives show the older one of the creation and the modification date.
        old.dates.give(&f);
        assert_eq!(fs::metadata(&f).unwrap().created().ok(), created);
    }

    /// Linux cannot set a creation date, so only the original file has the old one.
    #[cfg(target_os = "linux")]
    #[test]
    fn keeps_the_creation_date_on_linux() {
        let (f, old, new) = start("linux");
        drop(new);
        let created = old.meta.created().ok();
        std::thread::sleep(Duration::from_secs(3));
        let edit = |text: &'static str| move |copy: &Path| Ok(fs::write(copy, text)?);
        assert_eq!(replace(&f, edit("second")).unwrap(), [""; 0]);
        assert_eq!(fs::metadata(&f).unwrap().created().ok(), created);
        assert_eq!(fs::read(backup_path(&f).unwrap()).unwrap(), old.content);
        assert_eq!(replace(&f, edit("third")).unwrap(), [""; 0]);
        assert_eq!(fs::read(backup_path(&f).unwrap()).unwrap(), old.content);
        assert_eq!(files(&f), ["a.jpg", "a.jpg_original"]);
    }

    #[test]
    fn never_writes_through_a_second_name() {
        let (f, mut old, new) = start("names");
        assert!(may_overwrite(&f, &old));
        let other = f.with_file_name("backup.jpg");
        if fs::hard_link(&f, &other).is_err() {
            return; // this drive has no second names
        }
        // Network drives remember the old number for a while.
        std::thread::sleep(Duration::from_secs(if cfg!(windows) { 12 } else { 3 }));
        old.names = names_of(&f);
        if cfg!(windows) && old.names == Some(1) {
            eprintln!("skipped: this drive does not tell how many names a file has");
            return;
        }
        assert_eq!(old.names, Some(2));
        assert!(!may_overwrite(&f, &old));
        overwrite(new, &f, &old, b"new").unwrap_err();
        assert_eq!(fs::read(&f).unwrap(), old.content);
        std::thread::sleep(Duration::from_secs(3)); // as a network drive remembers for a while
        replace(&f, |copy| Ok(fs::write(copy, "new")?)).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"new");
        assert_eq!(fs::read(&other).unwrap(), old.content);
    }

    #[test]
    fn stops_if_the_photo_was_changed() {
        let (f, old, new) = start("changed");
        fs::write(&f, "someone else").unwrap();
        // Also the backup cannot be made from it.
        overwrite(new, &f, &old, b"new").unwrap_err();
        assert_eq!(fs::read(&f).unwrap(), b"someone else");
        assert_eq!(files(&f), ["a.jpg"]);
    }

    #[test]
    fn a_cut_off_save_is_found_and_not_buried() {
        let (f, _, new) = start("cut-off");
        fs::rename(&new.0, saved_path(&f).unwrap()).unwrap();
        assert_eq!(interrupted(f.parent().unwrap()).unwrap(), ["a.jpg"]);
        let error = replace(&f, |_| unreachable!()).unwrap_err().to_string();
        assert!(error.contains("a.jpg_saved"), "{error}");
        assert_eq!(files(&f), ["a.jpg", "a.jpg_saved"]);
    }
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
            created: Some(never),
        };
        let kept = replace_dated(&f, dates, |copy| Ok(fs::write(copy, "new")?));
        assert_eq!(
            kept.unwrap(),
            ["the drive did not keep the creation and modification dates"]
        );
        assert_eq!(fs::read(&f).unwrap(), b"new");
        assert_eq!(files(&f), ["a.jpg", "a.jpg_original"]);
    }

    /// A creation date older than the modification date, which simple Samba servers cannot store
    /// for a new file, and the other way round.
    #[test]
    fn keeps_any_creation_date() {
        for (test, shift) in [("later", 3600), ("earlier", -3600i64)] {
            let f = photo(test);
            let now = std::time::SystemTime::now();
            let step = Duration::from_secs(shift.unsigned_abs());
            let modified = if shift > 0 { now + step } else { now - step };
            let mut dates = Dates::of(&fs::metadata(&f).unwrap()).unwrap();
            dates.modified = modified;
            dates.accessed = modified; // Samba may show the oldest date as the creation date
            dates.set(&f).unwrap();
            std::thread::sleep(Duration::from_secs(12)); // Windows remembers dates for 10 seconds
            let before = fs::metadata(&f).unwrap();
            let dates = Dates::of(&before).unwrap();
            // Without a stored creation date, servers show one that moves with every change.
            fs::write(&f, "old").unwrap();
            dates.set(&f).unwrap();
            std::thread::sleep(Duration::from_secs(12));
            let stored = fs::metadata(&f).unwrap().created().unwrap() == dates.created.unwrap();
            let probe = f.with_file_name("probe.jpg");
            fs::write(&probe, "new").unwrap();
            let _ = dates.set(&probe);
            let original = dates.need_original(&probe);
            eprintln!("{test}: date stored: {stored}, original needed: {original}");
            fs::remove_file(&probe).unwrap();
            let lost = replace(&f, |copy| Ok(fs::write(copy, "new")?)).unwrap();
            std::thread::sleep(Duration::from_secs(12));
            let after = fs::metadata(&f).unwrap();
            eprintln!("{test}: {before:?} {after:?}");
            assert_eq!(files(&f), ["a.jpg", "a.jpg_original"]);
            if !stored {
                assert_eq!(lost, ["the drive did not keep the creation date"]);
                continue;
            }
            assert_eq!(lost, [""; 0]);
            let created = [&before, &after].map(|m| m.created().unwrap());
            let gap = created[1].duration_since(created[0]);
            assert!(gap.unwrap_or_else(|e| e.duration()) <= Duration::from_secs(2));
        }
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

    /// Tells in the log of the WebDAV test whether these tests ran on such a drive.
    #[test]
    fn uploads_to_webdav() {
        let f = photo("webdav");
        let mut file = OpenOptions::new().read(true).write(true).open(&f).unwrap();
        let dav = on_webdav(&file);
        eprintln!("on WebDAV: {dav}");
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
            for kind in [0, 2] {
                let mut name = [0u16; 600];
                let n = unsafe {
                    GetFinalPathNameByHandleW(
                        file.as_raw_handle().cast(),
                        name.as_mut_ptr(),
                        600,
                        kind,
                    )
                };
                eprintln!(
                    "DIAG path {kind}: {}",
                    String::from_utf16_lossy(&name[..n.min(600) as usize])
                );
            }
            eprintln!("DIAG clean upload: {:?}", upload(&file));
            io::Write::write_all(&mut file, b"x").unwrap();
            eprintln!("DIAG upload: {:?}", upload(&file));
        }
        assert_eq!(dav, std::env::var_os("GEOSETTER_TEST_WEBDAV").is_some());
        fill(&mut file, b"new").unwrap();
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
