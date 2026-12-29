//! Carries file system attributes from the original to its replacement.
//!
//! | | Windows | macOS | Linux |
//! |---|---|---|---|
//! | created | yes, or by `safe::overwrite` | same | by `safe::overwrite` |
//! | modified, accessed | yes | yes | yes |
//! | permissions | ACL, by `ReplaceFileW` | mode | mode, ACL |
//! | owner, group | `ReplaceFileW` | yes | yes |
//! | tags, streams | by `fs::copy` | extended attributes | extended attributes |
//!
//! Network drives refuse some of this. A finished photo is saved anyway and what was lost is
//! reported, unless more people than before could then open it.
use crate::safe;
#[cfg(unix)]
use anyhow::bail;
use anyhow::{Context, Result};
use std::fs::{self, File, FileTimes, Metadata};
use std::path::Path;
use std::time::{Duration, SystemTime};

/// The coarsest file system in use (FAT) rounds to this, and file servers round too.
const ROUNDING: Duration = Duration::from_secs(2);

/// Opens a file only for its dates, so that this does not count as a change of its content.
fn open(path: &Path) -> Result<File> {
    let mut options = File::options();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.access_mode(0x0100); // FILE_WRITE_ATTRIBUTES
    }
    #[cfg(not(windows))]
    options.write(true);
    safe::patiently("open to set file dates", || options.open(path))
}

/// The dates that the file system keeps for a file, as opposed to those in its metadata.
pub struct Dates {
    pub modified: SystemTime,
    pub accessed: SystemTime,
    /// Not every file system has it.
    pub created: Option<SystemTime>,
}

impl Dates {
    pub fn of(meta: &Metadata) -> Result<Self> {
        Ok(Self {
            modified: meta.modified()?,
            accessed: meta.accessed()?,
            created: meta.created().ok(),
        })
    }

    /// Gives a file these dates. Some network drives refuse, round or overwrite them, which
    /// is no reason to lose a finished photo, so this only returns which ones did not arrive.
    pub fn give(&self, file: &Path) -> Option<&'static str> {
        for wait in [0, 0, 250, 500] {
            std::thread::sleep(Duration::from_millis(wait));
            self.missing(file)?;
            let _ = self.set(file);
        }
        self.missing(file)
    }

    /// Whether only the original file itself can keep the creation date, because a new file
    /// shows when it was made, whatever it is told. That is so everywhere on Linux and on some
    /// network drives. `file` is new and was given these dates.
    pub fn need_original(&self, file: &Path) -> bool {
        let created = || fs::metadata(file).and_then(|m| m.created()).ok();
        let fits = |t| !lost(t, self.created);
        let first = created();
        if fits(first) {
            return false;
        }
        // Only a network drive can need the time.
        let wait = if cfg!(target_os = "linux") { 10 } else { 250 };
        std::thread::sleep(Duration::from_millis(wait));
        // A server that stores no creation date shows another one, which moves with every
        // change. The original would not keep it either. Setting the same date again would
        // not count as a change.
        let other = Self {
            modified: self.modified + Duration::from_secs(60),
            ..*self
        };
        let _ = other.set(file);
        let _ = self.set(file);
        let second = created();
        !fits(second) && first == second
    }

    pub fn set(&self, file: &Path) -> Result<()> {
        #[allow(unused_mut)]
        let mut times = FileTimes::new()
            .set_modified(self.modified)
            .set_accessed(self.accessed);
        #[cfg(any(target_os = "macos", windows))]
        if let Some(created) = self.created {
            #[cfg(target_os = "macos")]
            use std::os::darwin::fs::FileTimesExt;
            #[cfg(windows)]
            use std::os::windows::fs::FileTimesExt;
            times = times.set_created(created);
        }
        open(file)?.set_times(times).context("set file dates")
    }

    fn missing(&self, file: &Path) -> Option<&'static str> {
        let now = fs::metadata(file).ok();
        let modified = now.as_ref().and_then(|m| m.modified().ok());
        let created = now.and_then(|m| m.created().ok());
        match (
            lost(created, self.created),
            lost(modified, Some(self.modified)),
        ) {
            (true, true) => Some("creation and modification dates"),
            (true, false) => Some("creation date"),
            (false, true) => Some("modification date"),
            (false, false) => None,
        }
    }
}

fn lost(now: Option<SystemTime>, before: Option<SystemTime>) -> bool {
    before.is_some_and(|before| !now.is_some_and(|now| close(now, before)))
}

fn close(a: SystemTime, b: SystemTime) -> bool {
    a.duration_since(b).unwrap_or_else(|e| e.duration()) <= ROUNDING
}

/// Puts back the marks "hidden" and "system". "Archive" is left alone: Windows sets it on every
/// changed file, so that backup programs find it. Returns what was lost.
#[cfg(windows)]
pub fn restore_marks(meta: &Metadata, file: &Path) -> Option<String> {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::SetFileAttributesW;
    const MARKS: u32 = 0x2 | 0x4;
    let set = || -> std::io::Result<()> {
        let now = fs::metadata(file)?.file_attributes();
        let want = now & !MARKS | meta.file_attributes() & MARKS;
        if now == want {
            return Ok(());
        }
        let name = safe::wide(file)?;
        // SAFETY: the name is NUL-terminated and outlives the call.
        if unsafe { SetFileAttributesW(name.as_ptr(), want) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        if fs::metadata(file)?.file_attributes() & MARKS != want & MARKS {
            return Err(std::io::Error::other("ignored by the drive"));
        }
        Ok(())
    };
    let e = set().err()?;
    Some(format!("the file may no longer be hidden ({e})"))
}

/// Applies owner, access rights and extended attributes of `from` to `to`. Fails if others
/// could then open the file who could not before; returns what else was lost.
#[cfg(unix)]
pub fn carry_over(from: &Path, meta: &Metadata, to: &Path) -> Result<Vec<String>> {
    use std::os::unix::fs::{chown, MetadataExt, PermissionsExt};
    let mut lost = Vec::new();

    let now = fs::metadata(to)?;
    if (now.uid(), now.gid()) != (meta.uid(), meta.gid()) {
        if let Err(e) = chown(to, Some(meta.uid()), Some(meta.gid())) {
            // Usually only administrators can give files away, but the group may still work.
            let _ = chown(to, None, Some(meta.gid()));
            lost.push(format!("the file has a new owner ({e})"));
        }
    }

    // Err: the file system has no extended attributes, so there are none to keep.
    for name in xattr::list(from).into_iter().flatten() {
        let label = name.to_string_lossy();
        let copy = || -> std::io::Result<()> {
            let Some(value) = xattr::get(from, &name)? else {
                return Ok(());
            };
            if xattr::get(to, &name).ok().flatten().as_ref() == Some(&value) {
                return Ok(());
            }
            xattr::set(to, &name, &value)
        };
        match copy() {
            // Labels of the security system are assigned by the system itself.
            Err(_) if label.starts_with("security.") => {}
            // Access lists.
            Err(e) if label.starts_with("system.") => {
                return Err(e).context("cannot keep who can open the file");
            }
            Err(e) => lost.push(format!("the attribute {label} is lost ({e})")),
            Ok(()) => {}
        }
    }

    // Last, because changing the owner can clear permission bits.
    let now = fs::metadata(to)?;
    let want = allowed(meta.mode(), now.gid() == meta.gid());
    let set = fs::set_permissions(to, fs::Permissions::from_mode(want));
    let got = fs::metadata(to)?.mode();
    if got & !want & 0o7077 != 0 {
        // Without an error, the drive only pretended.
        set.context("cannot keep who can open the file")?;
        bail!("cannot keep who can open the file: the drive ignores access rights");
    }
    if (got ^ meta.mode()) & 0o7777 != 0 {
        lost.push("fewer people may be able to open the file".into());
    }
    Ok(lost)
}

/// The rights of a file whose group could not be kept: the new group gets what everyone has.
#[cfg(unix)]
fn allowed(mode: u32, same_group: bool) -> u32 {
    let mode = mode & 0o7777;
    if same_group {
        mode
    } else {
        mode & !0o2070 | (mode & 0o7) << 3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_rounded_dates_only() {
        let t = SystemTime::now();
        assert!(close(t, t + Duration::from_millis(1999)));
        assert!(close(t + Duration::from_nanos(100), t));
        assert!(!close(t, t + Duration::from_secs(3)));
        assert!(!close(t + Duration::from_secs(3), t));
    }

    #[cfg(unix)]
    #[test]
    fn a_new_group_gets_no_more_than_everyone() {
        assert_eq!(allowed(0o100_640, true), 0o640);
        assert_eq!(allowed(0o100_640, false), 0o600);
        assert_eq!(allowed(0o100_664, false), 0o644);
    }
}
