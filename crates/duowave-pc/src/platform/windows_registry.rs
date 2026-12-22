//! Single values of the Windows registry, read by the system's own call and not by the program `reg`: the permissions'
//! screen reads them every second, and four programs a second flashed four windows. Reading needs no rights. A value
//! that is missing, of another type or too long is None; off Windows everything is.

/// The two trees the gateway reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tree {
    /// HKEY_LOCAL_MACHINE: the whole computer's.
    Machine,
    /// HKEY_CURRENT_USER: this person's.
    Person,
}

/// A text value (REG_SZ).
#[cfg(windows)]
pub fn text(tree: Tree, key: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::RRF_RT_REG_SZ;
    let mut value = [0u16; 512];
    let bytes = read(tree, key, name, RRF_RT_REG_SZ, value.as_mut_ptr().cast(), std::mem::size_of_val(&value))?;
    let units = &value[..(bytes / 2).min(value.len())];
    let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
    Some(String::from_utf16_lossy(&units[..end]))
}

/// A number (REG_DWORD).
#[cfg(windows)]
pub fn number(tree: Tree, key: &str, name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::RRF_RT_REG_DWORD;
    let mut value = 0u32;
    read(tree, key, name, RRF_RT_REG_DWORD, (&raw mut value).cast(), std::mem::size_of::<u32>())?;
    Some(value)
}

/// The value put at `into`, `room` bytes long; how many bytes it took.
#[cfg(windows)]
fn read(
    tree: Tree,
    key: &str,
    name: &str,
    kind: windows_sys::Win32::System::Registry::REG_ROUTINE_FLAGS,
    into: *mut core::ffi::c_void,
    room: usize,
) -> Option<usize> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let wide = |text: &str| text.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (key, name) = (wide(key), wide(name));
    let tree = match tree {
        Tree::Machine => HKEY_LOCAL_MACHINE,
        Tree::Person => HKEY_CURRENT_USER,
    };
    let mut bytes = u32::try_from(room).ok()?;
    // SAFETY: both names end with a zero and outlive the call; `into` has `room` bytes, and the call writes no more.
    let status =
        unsafe { RegGetValueW(tree, key.as_ptr(), name.as_ptr(), kind, std::ptr::null_mut(), into, &mut bytes) };
    (status == 0).then_some(bytes as usize)
}

#[cfg(not(windows))]
pub fn text(_tree: Tree, _key: &str, _name: &str) -> Option<String> {
    None
}

#[cfg(not(windows))]
pub fn number(_tree: Tree, _key: &str, _name: &str) -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_value_is_none() {
        assert_eq!(text(Tree::Person, r"Software\DuoWave\no such key", "Value"), None);
        assert_eq!(number(Tree::Person, r"Software\DuoWave\no such key", "Value"), None);
    }

    /// Values every Windows has: a text, a number, and a text asked as a number.
    #[cfg(windows)]
    #[test]
    fn a_text_and_a_number_are_read() {
        let version = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        assert!(text(Tree::Machine, version, "CurrentBuild").is_some_and(|build| build.parse::<u32>().is_ok()));
        assert!(number(Tree::Machine, version, "CurrentMajorVersionNumber").is_some_and(|major| major >= 10));
        assert_eq!(number(Tree::Machine, version, "CurrentBuild"), None);
    }
}
