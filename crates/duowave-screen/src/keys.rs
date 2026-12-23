//! Keys as the rules and the instant commands write them: `ctrl+shift+tab`.

/// A key as Windows and X11 know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Key {
    /// Windows' virtual key: the same on every layout.
    pub virtual_key: u16,
    /// X11's keysym.
    pub keysym: u32,
}

/// A key and what is held with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chord {
    pub modifiers: Vec<Key>,
    pub key: Key,
}

const MODIFIERS: [(&str, u16, u32); 4] =
    [("cmd", 0x5B, 0xffeb), ("ctrl", 0x11, 0xffe3), ("alt", 0x12, 0xffe9), ("shift", 0x10, 0xffe1)];

const NAMED: [(&str, u16, u32); 16] = [
    ("return", 0x0D, 0xff0d),
    ("escape", 0x1B, 0xff1b),
    ("tab", 0x09, 0xff09),
    ("space", 0x20, 0x20),
    ("backspace", 0x08, 0xff08),
    ("delete", 0x2E, 0xffff),
    ("left", 0x25, 0xff51),
    ("up", 0x26, 0xff52),
    ("right", 0x27, 0xff53),
    ("down", 0x28, 0xff54),
    ("home", 0x24, 0xff50),
    ("end", 0x23, 0xff57),
    ("pageup", 0x21, 0xff55),
    ("pagedown", 0x22, 0xff56),
    ("=", 0xBB, 0x3d),
    ("-", 0xBD, 0x2d),
];

fn listed(keys: &[(&str, u16, u32)], name: &str) -> Option<Key> {
    keys.iter()
        .find(|(known, ..)| *known == name)
        .map(|(_, virtual_key, keysym)| Key { virtual_key: *virtual_key, keysym: *keysym })
}

/// A letter or a digit: the virtual key is its capital, the keysym the small one.
fn character(name: &str) -> Option<Key> {
    let mut characters = name.chars();
    let one = characters.next().filter(|one| one.is_ascii_alphanumeric() && characters.next().is_none())?;
    Some(Key {
        virtual_key: u16::try_from(u32::from(one.to_ascii_uppercase())).ok()?,
        keysym: u32::from(one.to_ascii_lowercase()),
    })
}

/// The keys written with «+» between them, the modifiers first.
pub(crate) fn chord(keys: &str) -> Option<Chord> {
    let mut names: Vec<&str> = keys.split('+').collect();
    let last = names.pop()?;
    let key = listed(&NAMED, last).or_else(|| character(last))?;
    let modifiers = names.into_iter().map(|name| listed(&MODIFIERS, name)).collect::<Option<Vec<Key>>>()?;
    Some(Chord { modifiers, key })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_read_as_the_instant_commands_write_them() {
        let read = chord("ctrl+shift+tab").unwrap();
        assert_eq!(read.key, Key { virtual_key: 0x09, keysym: 0xff09 });
        assert_eq!(read.modifiers.iter().map(|key| key.virtual_key).collect::<Vec<_>>(), [0x11, 0x10]);
        assert_eq!(chord("ctrl+t").unwrap().key, Key { virtual_key: u16::from(b'T'), keysym: u32::from(b't') });
        for keys in ["alt+left", "alt+right", "ctrl+r", "ctrl+f", "ctrl+=", "ctrl+-", "ctrl+z", "return", "space"] {
            assert!(chord(keys).is_some(), "{keys}");
        }
    }

    #[test]
    fn what_is_no_key_presses_nothing() {
        for keys in ["", "ctrl", "ctrl+", "hyper+t", "t+ctrl", "ctrl+ж", "ctrl+tt"] {
            assert_eq!(chord(keys), None, "{keys}");
        }
    }
}
