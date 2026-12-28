//! Who may open a file on Windows, read from its security descriptor.
use std::collections::BTreeMap;

const EVERYONE: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0];
/// The system itself and administrators, who can open every file anyway.
const PRIVILEGED: [&[u8]; 2] = [
    &[1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0],
    &[1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 32, 2, 0, 0],
];
/// Read, write and append data, change rights, take ownership, and the generic forms of these.
const SERIOUS: u32 = 0x0000_0007 | 0x000C_0000 | 0xF000_0000;

/// Account identifiers with what they may do.
type Masks = BTreeMap<Vec<u8>, u32>;

#[derive(Debug, Default)]
pub struct Rights {
    owner: Vec<u8>,
    allow: Masks,
    deny: Masks,
    /// Conditional and other rare entries, compared as they are.
    rare: Vec<Vec<u8>>,
}

fn number(bytes: &[u8], at: usize) -> Option<usize> {
    let four = bytes.get(at..at + 4)?.try_into().ok()?;
    usize::try_from(u32::from_le_bytes(four)).ok()
}

fn short(bytes: &[u8], at: usize) -> Option<usize> {
    let two = bytes.get(at..at + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(two).into())
}

fn sid(bytes: &[u8]) -> Option<Vec<u8>> {
    let length = 8 + 4 * usize::from(*bytes.get(1)?);
    Some(bytes.get(..length)?.to_vec())
}

impl Rights {
    /// Reads a self-relative security descriptor; `None` if it is malformed.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let mut out = Self::default();
        let owner = number(bytes, 4)?;
        if owner != 0 {
            out.owner = sid(bytes.get(owner..)?)?;
        }
        let list = number(bytes, 16)?;
        if short(bytes, 2)? & 4 == 0 || list == 0 {
            // Without a list everyone may do everything.
            out.allow.insert(EVERYONE.into(), u32::MAX);
            return Some(out);
        }
        let mut at = list + 8;
        for _ in 0..short(bytes, list + 4)? {
            let entry = bytes.get(at..at + short(bytes, at + 2)?)?;
            at += entry.len();
            let (kind, flags) = (*entry.first()?, *entry.get(1)?);
            if flags & 8 != 0 {
                continue; // only for what is created inside a folder
            }
            let masks = match kind {
                0 => &mut out.allow,
                1 => &mut out.deny,
                _ => {
                    let mut entry = entry.to_vec();
                    entry[1] &= !0x10; // whether it was inherited
                    out.rare.push(entry);
                    continue;
                }
            };
            let mask = u32::try_from(number(entry, 4)?).ok()?;
            *masks.entry(sid(entry.get(8..)?)?).or_default() |= mask;
        }
        out.rare.sort();
        Some(out)
    }

    /// Whether anyone gains access compared with `old`. The owner of a new file is whoever
    /// writes it, and that is someone who could read the old one.
    pub fn wider_than(&self, old: &Self) -> bool {
        let mask = |masks: &Masks, sid: &[u8]| masks.get(sid).copied().unwrap_or(0);
        let gained = self.allow.iter().any(|(sid, new)| {
            let known = *sid == self.owner || PRIVILEGED.contains(&sid.as_slice());
            let before = mask(&old.allow, sid) | mask(&old.allow, EVERYONE);
            !known && new & !before & SERIOUS != 0
        });
        let freed = old
            .deny
            .iter()
            .any(|(sid, was)| was & !mask(&self.deny, sid) & SERIOUS != 0);
        gained || freed || self.rare != old.rare
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::io;
    use std::path::Path;
    use std::ptr;
    use windows_sys::Win32::Security::{
        GetFileSecurityW, SetFileSecurityW, DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
    };

    /// The raw security descriptor of a file.
    pub struct Descriptor(Vec<u32>);

    impl Descriptor {
        pub fn of(file: &Path) -> io::Result<Self> {
            let name = crate::safe::wide(file)?;
            let what = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
            let mut size = 0;
            // SAFETY: a null buffer of length zero only asks for the size.
            unsafe { GetFileSecurityW(name.as_ptr(), what, ptr::null_mut(), 0, &mut size) };
            if size == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut buffer = vec![0u32; size.div_ceil(4) as usize];
            // SAFETY: the buffer is aligned and has at least `size` bytes.
            let ok = unsafe {
                let to = buffer.as_mut_ptr().cast();
                GetFileSecurityW(name.as_ptr(), what, to, size, &mut size)
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(buffer))
        }

        pub fn rights(&self) -> io::Result<Rights> {
            let bytes: Vec<u8> = self.0.iter().flat_map(|n| n.to_le_bytes()).collect();
            Rights::parse(&bytes).ok_or_else(|| io::ErrorKind::InvalidData.into())
        }

        /// Gives a file the same access list.
        pub fn give(&self, file: &Path) -> io::Result<()> {
            let name = crate::safe::wide(file)?;
            // SAFETY: Windows filled the buffer; it is only read here.
            let ok = unsafe {
                let from = self.0.as_ptr().cast_mut().cast();
                SetFileSecurityW(name.as_ptr(), DACL_SECURITY_INFORMATION, from)
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }
}
#[cfg(windows)]
pub use windows::Descriptor;

#[cfg(test)]
mod tests {
    use super::*;

    const ANNA: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 22, 1, 0, 0, 0];
    const BEN: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 22, 2, 0, 0, 0];
    const READ: u32 = 1;
    const ALL: u32 = 0x001F_01FF;

    fn rights(owner: &[u8], entries: &[(u8, u8, u32, &[u8])]) -> Rights {
        let mut list = Vec::new();
        for (kind, flags, mask, sid) in entries {
            list.extend([*kind, *flags, 8 + sid.len() as u8, 0]);
            list.extend(mask.to_le_bytes());
            list.extend(*sid);
        }
        let mut out = vec![1, 0, 4, 0x80, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        out.extend((20 + owner.len() as u32).to_le_bytes());
        out.extend(owner);
        out.extend([2, 0, 8 + list.len() as u8, 0, entries.len() as u8, 0, 0, 0]);
        out.extend(list);
        Rights::parse(&out).unwrap()
    }

    #[test]
    fn notices_who_gains_access() {
        let private = rights(ANNA, &[(0, 0, ALL, ANNA)]);
        let shared = rights(ANNA, &[(0, 0, ALL, ANNA), (0, 0x10, READ, BEN)]);
        let public = rights(ANNA, &[(0, 0, READ, EVERYONE), (0, 0, ALL, ANNA)]);
        assert!(!private.wider_than(&private));
        assert!(shared.wider_than(&private));
        assert!(public.wider_than(&shared));
        assert!(!private.wider_than(&shared));
        assert!(!shared.wider_than(&public));
        // Whoever writes the file becomes its owner.
        assert!(!rights(BEN, &[(0, 0, ALL, BEN)]).wider_than(&private));
        // An entry only for the contents of folders, and administrators.
        let more = [
            (0, 0, ALL, ANNA),
            (0, 8, ALL, BEN),
            (0, 0, ALL, PRIVILEGED[1]),
        ];
        assert!(!rights(ANNA, &more).wider_than(&private));
        // Ben was kept out although everyone was let in.
        let without_ben = rights(ANNA, &[(1, 0, READ, BEN), (0, 0, READ, EVERYONE)]);
        assert!(rights(ANNA, &[(0, 0, READ, EVERYONE)]).wider_than(&without_ben));
    }

    #[test]
    fn no_list_lets_everyone_in() {
        let open = Rights::parse(&[0; 20]).unwrap();
        assert!(open.wider_than(&rights(ANNA, &[(0, 0, READ, EVERYONE)])));
        assert!(Rights::parse(&[1, 0, 4, 0x80]).is_none());
    }
}
