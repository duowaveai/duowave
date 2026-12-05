//! The free space on a disk, asked before a model is fetched.

use std::path::Path;

/// Free bytes on the disk that holds a path, the nearest existing folder above it asked when it is not there yet;
/// 0 when the system does not say.
pub fn free_bytes(path: &Path) -> u64 {
    let mut place = path.to_path_buf();
    while !place.exists() {
        match place.parent() {
            Some(parent) if parent != place => place = parent.to_path_buf(),
            _ => break,
        }
    }
    native::free_bytes(&place)
}

#[cfg(unix)]
mod native {
    use std::ffi::CString;
    use std::path::Path;

    pub fn free_bytes(path: &Path) -> u64 {
        use std::os::unix::ffi::OsStrExt;
        let Ok(name) = CString::new(path.as_os_str().as_bytes()) else { return 0 };
        #[cfg(target_os = "macos")]
        {
            let mut stats: libc::statfs = unsafe { std::mem::zeroed() };
            // SAFETY: a valid C string and a statfs to fill.
            if unsafe { libc::statfs(name.as_ptr(), &mut stats) } != 0 {
                return 0;
            }
            stats.f_bavail.saturating_mul(stats.f_bsize as u64)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
            // SAFETY: a valid C string and a statvfs to fill.
            if unsafe { libc::statvfs(name.as_ptr(), &mut stats) } != 0 {
                return 0;
            }
            (stats.f_bavail as u64).saturating_mul(stats.f_frsize as u64)
        }
    }
}

#[cfg(windows)]
mod native {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    pub fn free_bytes(path: &Path) -> u64 {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut available: u64 = 0;
        // SAFETY: a NUL-terminated wide path and a u64 to fill; the totals are not asked.
        let ok =
            unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, std::ptr::null_mut(), std::ptr::null_mut()) };
        if ok == 0 {
            0
        } else {
            available
        }
    }
}

#[cfg(not(any(unix, windows)))]
mod native {
    pub fn free_bytes(_path: &std::path::Path) -> u64 {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_not_made_yet_is_asked_by_the_nearest_one_above_it() {
        let dir = tempfile::tempdir().unwrap();
        let here = free_bytes(dir.path());
        assert!(here > 0);
        assert!(free_bytes(&dir.path().join("not/made/yet")) > 0);
    }
}
