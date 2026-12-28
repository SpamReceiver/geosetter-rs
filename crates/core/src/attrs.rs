//! Carries file system attributes from the original to its replacement.
//!
//! | | Windows | macOS | Linux |
//! |---|---|---|---|
//! | created | yes | yes | not settable by any program |
//! | modified, accessed | yes | yes | yes |
//! | permissions | ACL, by `ReplaceFileW` | mode | mode, ACL |
//! | owner, group | `ReplaceFileW` | yes | yes |
//! | tags, streams | by `fs::copy` | extended attributes | extended attributes |
use crate::safe;
use anyhow::{bail, Context, Result};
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
    #[cfg(any(target_os = "macos", windows))]
    pub created: SystemTime,
}

impl Dates {
    pub fn of(meta: &Metadata) -> Result<Self> {
        Ok(Self {
            modified: meta.modified()?,
            accessed: meta.accessed()?,
            #[cfg(any(target_os = "macos", windows))]
            created: meta.created()?,
        })
    }

    /// Gives a file these dates. Some network drives refuse, round or overwrite them, which
    /// is no reason to lose a finished photo, so this only returns whether they arrived.
    pub fn give(&self, file: &Path) -> bool {
        for wait in [0, 0, 250, 500] {
            std::thread::sleep(Duration::from_millis(wait));
            if self.arrived(file) {
                return true;
            }
            let _ = self.set(file);
        }
        self.arrived(file)
    }

    pub fn set(&self, file: &Path) -> Result<()> {
        #[allow(unused_mut)]
        let mut times = FileTimes::new()
            .set_modified(self.modified)
            .set_accessed(self.accessed);
        #[cfg(target_os = "macos")]
        {
            use std::os::darwin::fs::FileTimesExt;
            times = times.set_created(self.created);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileTimesExt;
            times = times.set_created(self.created);
        }
        open(file)?.set_times(times).context("set file dates")
    }

    fn arrived(&self, file: &Path) -> bool {
        let Ok(now) = fs::metadata(file) else {
            return false;
        };
        let modified = now.modified().is_ok_and(|t| close(t, self.modified));
        #[cfg(any(target_os = "macos", windows))]
        let modified = modified && now.created().is_ok_and(|t| close(t, self.created));
        modified
    }
}

fn close(a: SystemTime, b: SystemTime) -> bool {
    a.duration_since(b).unwrap_or_else(|e| e.duration()) <= ROUNDING
}

/// Applies the attributes of `from` to `to`, except for its dates, and checks that they arrived.
pub fn carry_over(from: &Path, meta: &Metadata, to: &Path) -> Result<()> {
    #[cfg(unix)]
    unix::carry_over(from, meta, to)?;
    #[cfg(not(unix))]
    let _ = from;

    if fs::metadata(to)?.permissions() != meta.permissions() {
        bail!("cannot keep the file permissions");
    }
    Ok(())
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::{chown, MetadataExt};

    pub fn carry_over(from: &Path, meta: &Metadata, to: &Path) -> Result<()> {
        let now = fs::metadata(to)?;
        if (now.uid(), now.gid()) != (meta.uid(), meta.gid()) {
            chown(to, Some(meta.uid()), Some(meta.gid())).context("cannot keep the file owner")?;
        }
        // Err: the file system has no extended attributes, so there are none to keep.
        for name in xattr::list(from).into_iter().flatten() {
            let Some(value) = xattr::get(from, &name)? else {
                continue;
            };
            if xattr::get(to, &name)?.as_ref() == Some(&value) {
                continue;
            }
            let set = xattr::set(to, &name, &value);
            // Labels of the security system are assigned by the system itself.
            if !name.to_string_lossy().starts_with("security.") {
                set.with_context(|| format!("cannot keep attribute {}", name.to_string_lossy()))?;
            }
        }
        // Last, because changing the owner can clear permission bits.
        fs::set_permissions(to, meta.permissions())?;
        Ok(())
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
}
