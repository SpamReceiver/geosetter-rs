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

fn open(path: &Path) -> Result<File> {
    safe::patiently("open to set file dates", || {
        File::options().write(true).open(path)
    })
}

/// Applies the attributes of `from` to `to` and checks that they arrived.
pub fn carry_over(from: &Path, meta: &Metadata, to: &Path) -> Result<()> {
    #[cfg(unix)]
    unix::carry_over(from, meta, to)?;
    #[cfg(not(unix))]
    let _ = from;

    #[allow(unused_mut)]
    let mut times = FileTimes::new()
        .set_modified(meta.modified()?)
        .set_accessed(meta.accessed()?);
    #[cfg(target_os = "macos")]
    {
        use std::os::darwin::fs::FileTimesExt;
        times = times.set_created(meta.created()?);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTimesExt;
        times = times.set_created(meta.created()?);
    }
    open(to)?.set_times(times).context("set file dates")?;

    let now = fs::metadata(to)?;
    if now.modified()? != meta.modified()? {
        bail!("cannot keep the modification date");
    }
    #[cfg(any(target_os = "macos", windows))]
    if now.created()? != meta.created()? {
        bail!("cannot keep the creation date");
    }
    if now.permissions() != meta.permissions() {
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
