//! What the systems say about the focused element, read as a [`Field`], and the other small readings that need no
//! system to test: the clipboard formats Windows can give back, a terminal by its window class, a Wayland session, key
//! codes on X11, the text in pieces for typing. Each is compiled for its own system (and for the tests everywhere).

#[cfg(any(test, target_os = "macos", target_os = "windows"))]
use crate::field::Field;

/// The subrole (or, in some programs, the role) of a password field on a Mac.
#[cfg(any(test, target_os = "macos"))]
const MAC_SECURE: &str = "AXSecureTextField";

/// Mac roles of fields that take text.
#[cfg(any(test, target_os = "macos"))]
const MAC_TEXT: [&str; 4] = ["AXTextField", "AXTextArea", "AXComboBox", "AXSearchField"];

/// Mac roles that take no text: a page, a list, a button. Other roles (a group, a window, a scroll area, a custom view)
/// say nothing about where the keys go, so they read as unreadable: some Electron apps, terminals and canvas editors
/// show only those.
#[cfg(any(test, target_os = "macos"))]
const MAC_NOT_TEXT: [&str; 36] = [
    "AXWebArea",
    "AXList",
    "AXTable",
    "AXOutline",
    "AXBrowser",
    "AXGrid",
    "AXRow",
    "AXColumn",
    "AXCell",
    "AXButton",
    "AXCheckBox",
    "AXRadioButton",
    "AXRadioGroup",
    "AXPopUpButton",
    "AXMenuButton",
    "AXMenu",
    "AXMenuItem",
    "AXMenuBar",
    "AXMenuBarItem",
    "AXSlider",
    "AXIncrementor",
    "AXScrollBar",
    "AXImage",
    "AXLink",
    "AXTabGroup",
    "AXToolbar",
    "AXDisclosureTriangle",
    "AXColorWell",
    "AXProgressIndicator",
    "AXBusyIndicator",
    "AXLevelIndicator",
    "AXValueIndicator",
    "AXRelevanceIndicator",
    "AXSplitter",
    "AXDockItem",
    "AXStaticText",
];

/// Whether a Mac role is that of a field that takes text.
#[cfg(any(test, target_os = "macos"))]
pub(super) fn mac_text_role(role: &str) -> bool {
    MAC_TEXT.contains(&role)
}

/// A Mac's focused element read as a field. `settable`: its value or selection can be set (checked only when the role
/// is not a text role). `secure_input`: some program has Secure Input on, which a password field does while it has the
/// focus; when the element itself cannot be seen, it may be that field.
#[cfg(any(test, target_os = "macos"))]
pub(super) fn mac_field(role: Option<&str>, subrole: Option<&str>, settable: bool, secure_input: bool) -> Field {
    if role == Some(MAC_SECURE) || subrole == Some(MAC_SECURE) {
        return Field::Password;
    }
    if role.is_some_and(mac_text_role) || settable {
        return Field::Editable;
    }
    match role {
        // The focus is positively on something without text, so it is not the password field that holds Secure Input.
        Some(role) if MAC_NOT_TEXT.contains(&role) => Field::NotEditable,
        _ if secure_input => Field::Password,
        _ => Field::Unreadable,
    }
}

/// UI Automation control types (UIA_*ControlTypeId).
#[cfg(any(test, target_os = "windows"))]
mod uia {
    pub const EDIT: i32 = 50004;
    pub const DOCUMENT: i32 = 50030;
    /// Controls that take no text. Not here: text (Windows Terminal and the console show as text), custom, group,
    /// pane, window, combo box, spinner: they say nothing about where the keys go.
    pub const NOT_TEXT: [i32; 31] = [
        50000, // button
        50001, // calendar
        50002, // check box
        50005, // hyperlink
        50006, // image
        50007, // list item
        50008, // list
        50009, // menu
        50010, // menu bar
        50011, // menu item
        50012, // progress bar
        50013, // radio button
        50014, // scroll bar
        50015, // slider
        50017, // status bar
        50018, // tab
        50019, // tab item
        50021, // tool bar
        50022, // tool tip
        50023, // tree
        50024, // tree item
        50027, // thumb
        50028, // data grid
        50029, // data item
        50031, // split button
        50034, // header
        50035, // header item
        50036, // table
        50037, // title bar
        50038, // separator
        50040, // app bar
    ];
}

/// A Windows focused element read as a field: its control type, IsPassword, whether its Value pattern is read-only
/// (None: no Value pattern) and whether the text of its Text pattern is (None: no Text pattern, or mixed).
#[cfg(any(test, target_os = "windows"))]
pub(super) fn windows_field(
    control: i32,
    password: bool,
    value_read_only: Option<bool>,
    text_read_only: Option<bool>,
) -> Field {
    if password {
        return Field::Password;
    }
    match value_read_only {
        Some(false) => return Field::Editable,
        Some(true) => return Field::NotEditable,
        None => {}
    }
    match control {
        uia::EDIT if text_read_only == Some(true) => Field::NotEditable,
        uia::EDIT => Field::Editable,
        uia::DOCUMENT => match text_read_only {
            Some(true) => Field::NotEditable,
            Some(false) => Field::Editable,
            None => Field::Unreadable,
        },
        control if uia::NOT_TEXT.contains(&control) => Field::NotEditable,
        _ => Field::Unreadable,
    }
}

/// Whether a Windows clipboard format holds plain global memory, which can be copied byte by byte and put back.
/// Not: a bitmap (a GDI object, copied as one), a metafile picture (the bytes point to a metafile that goes with the
/// clipboard's content), a palette, an enhanced metafile, the display formats the owner draws, private handles and GDI
/// objects (Handy skips the same, and a few more here).
#[cfg(any(test, target_os = "windows"))]
pub(super) fn windows_format_copyable(format: u32) -> bool {
    !matches!(
        format,
        2 // CF_BITMAP
            | 3 // CF_METAFILEPICT
            | 9 // CF_PALETTE
            | 14 // CF_ENHMETAFILE
            | 0x80..=0x8e // CF_OWNERDISPLAY, CF_DSPTEXT, CF_DSPBITMAP, CF_DSPMETAFILEPICT, CF_DSPENHMETAFILE
            | 0x200..=0x3ff // CF_PRIVATEFIRST..CF_PRIVATELAST, CF_GDIOBJFIRST..CF_GDIOBJLAST
    )
}

/// Terminals by their X11 window class (lowercase; a reverse-domain class is matched by its last part): they paste
/// with Ctrl+Shift+V, as Ctrl+V means something to the program running inside. The list grows from hand checks.
#[cfg(any(test, target_os = "linux"))]
const TERMINALS: [&str; 48] = [
    "alacritty",
    "aterm",
    "blackbox",
    "console",
    "contour",
    "cool-retro-term",
    "cosmic-term",
    "deepin-terminal",
    "eterm",
    "foot",
    "footclient",
    "ghostty",
    "gnome-terminal",
    "gnome-terminal-server",
    "guake",
    "hyper",
    "kgx",
    "kitty",
    "kmscon",
    "konsole",
    "kterm",
    "lxterminal",
    "mate-terminal",
    "mlterm",
    "ptyxis",
    "qterminal",
    "rio",
    "roxterm",
    "rxvt",
    "sakura",
    "st",
    "st-256color",
    "tabby",
    "terminal",
    "terminator",
    "termite",
    "terminology",
    "tilda",
    "tilix",
    "urxvt",
    "uxterm",
    "warp",
    "wezterm",
    "wezterm-gui",
    "x-terminal-emulator",
    "xfce4-terminal",
    "xterm",
    "yakuake",
];

/// Whether a window's WM_CLASS (instance and class, each ending in a zero byte) names a terminal.
#[cfg(any(test, target_os = "linux"))]
pub(super) fn terminal(wm_class: &[u8]) -> bool {
    wm_class.split(|byte| *byte == 0).filter(|name| !name.is_empty()).any(|name| {
        let name = String::from_utf8_lossy(name).to_lowercase();
        let last = name.rsplit('.').next().unwrap_or_default();
        TERMINALS.contains(&name.as_str()) || TERMINALS.contains(&last)
    })
}

/// Whether the session is Wayland, where no program may press keys for another: XDG_SESSION_TYPE says so, or a
/// Wayland display is there and the X server (XWayland, if any) shows no window with the focus.
#[cfg(any(test, target_os = "linux"))]
pub(super) fn wayland(session_type: Option<&str>, wayland_display: bool, x_focus: impl FnOnce() -> bool) -> bool {
    if session_type.is_some_and(|kind| kind.eq_ignore_ascii_case("wayland")) {
        return true;
    }
    wayland_display && !x_focus()
}

/// The X11 keysym that types a character: Latin-1 as itself, a new line as Return, the rest as Unicode keysyms.
#[cfg(any(test, target_os = "linux"))]
pub(super) fn keysym(character: char) -> u32 {
    match character {
        '\n' | '\r' => 0xff0d,
        '\t' => 0xff09,
        ' '..='~' | '\u{a0}'..='\u{ff}' => u32::from(character),
        _ => 0x0100_0000 + u32::from(character),
    }
}

/// The first key code that has `keysym` anywhere on it, in an X11 keyboard mapping (`per` keysyms for each key code
/// from `first`).
#[cfg(any(test, target_os = "linux"))]
pub(super) fn keycode(first: u8, per: u8, keysyms: &[u32], keysym: u32) -> Option<u8> {
    let per = usize::from(per.max(1));
    let index = keysyms.chunks(per).position(|key| key.contains(&keysym))?;
    u8::try_from(usize::from(first) + index).ok()
}

/// A key code with nothing on it, to put each typed character on in turn (the last one: the first ones are often
/// reserved).
#[cfg(any(test, target_os = "linux"))]
pub(super) fn spare_keycode(first: u8, per: u8, keysyms: &[u32]) -> Option<u8> {
    let per = usize::from(per.max(1));
    let index = keysyms.chunks(per).rposition(|key| key.iter().all(|keysym| *keysym == 0))?;
    u8::try_from(usize::from(first) + index).ok()
}

/// The text as UTF-16 in pieces of at most `max` units, never splitting a character in two (a Mac's keyboard event
/// carries up to 20 units; Windows takes the pieces in batches).
#[cfg(any(test, target_os = "macos", target_os = "windows"))]
pub(super) fn utf16_pieces(text: &str, max: usize) -> Vec<Vec<u16>> {
    let mut pieces = Vec::new();
    let mut piece = Vec::new();
    for character in text.chars() {
        let mut buffer = [0u16; 2];
        let units = character.encode_utf16(&mut buffer);
        if !piece.is_empty() && piece.len() + units.len() > max {
            pieces.push(std::mem::take(&mut piece));
        }
        piece.extend_from_slice(units);
    }
    if !piece.is_empty() {
        pieces.push(piece);
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_element_reads_as_the_field_it_is() {
        assert_eq!(mac_field(Some("AXTextField"), Some("AXSecureTextField"), true, false), Field::Password);
        assert_eq!(mac_field(Some("AXSecureTextField"), None, false, false), Field::Password);
        assert_eq!(mac_field(Some("AXTextArea"), None, false, false), Field::Editable);
        assert_eq!(mac_field(Some("AXTextArea"), None, false, true), Field::Editable, "Terminal's secure entry");
        assert_eq!(mac_field(Some("AXGroup"), None, true, false), Field::Editable, "a settable value: contenteditable");
        assert_eq!(mac_field(Some("AXWebArea"), None, false, false), Field::NotEditable);
        assert_eq!(mac_field(Some("AXList"), None, false, true), Field::NotEditable, "a list holds no password");
        assert_eq!(mac_field(Some("AXGroup"), None, false, false), Field::Unreadable, "an Electron app");
        assert_eq!(mac_field(Some("AXWindow"), None, false, false), Field::Unreadable);
        assert_eq!(mac_field(None, None, false, false), Field::Unreadable);
        assert_eq!(mac_field(None, None, false, true), Field::Password, "unseen, while a password field has the keys");
        assert_eq!(mac_field(Some("AXGroup"), None, false, true), Field::Password);
        assert!(mac_text_role("AXComboBox") && !mac_text_role("AXButton"));
    }

    #[test]
    fn a_windows_element_reads_as_the_field_it_is() {
        assert_eq!(windows_field(uia::EDIT, true, Some(false), None), Field::Password);
        assert_eq!(windows_field(uia::EDIT, false, Some(false), None), Field::Editable);
        assert_eq!(windows_field(uia::EDIT, false, Some(true), None), Field::NotEditable, "a read-only box");
        assert_eq!(windows_field(uia::EDIT, false, None, None), Field::Editable);
        assert_eq!(windows_field(uia::DOCUMENT, false, None, Some(false)), Field::Editable, "Word's page");
        assert_eq!(windows_field(uia::DOCUMENT, false, None, Some(true)), Field::NotEditable, "a web page");
        assert_eq!(windows_field(uia::DOCUMENT, false, None, None), Field::Unreadable);
        assert_eq!(windows_field(50020, false, None, None), Field::Unreadable, "Windows Terminal shows as text");
        assert_eq!(windows_field(50033, false, None, None), Field::Unreadable, "a pane");
        assert_eq!(windows_field(50000, false, None, None), Field::NotEditable, "a button");
        assert_eq!(windows_field(50008, false, None, None), Field::NotEditable, "a list");
        assert_eq!(windows_field(50003, false, Some(false), None), Field::Editable, "an editable combo box");
    }

    #[test]
    fn windows_clipboard_formats_held_in_plain_memory_are_copied() {
        assert!(windows_format_copyable(13), "CF_UNICODETEXT");
        assert!(windows_format_copyable(1), "CF_TEXT");
        assert!(windows_format_copyable(8), "CF_DIB");
        assert!(windows_format_copyable(15), "CF_HDROP");
        assert!(windows_format_copyable(0xc0a1), "a registered format such as HTML Format");
        assert!(!windows_format_copyable(2), "CF_BITMAP is copied as a bitmap");
        assert!(!windows_format_copyable(3), "CF_METAFILEPICT");
        assert!(!windows_format_copyable(14), "CF_ENHMETAFILE");
        assert!(!windows_format_copyable(0x81), "CF_DSPTEXT");
        assert!(!windows_format_copyable(0x200), "a private handle");
        assert!(!windows_format_copyable(0x3ff), "a GDI object");
    }

    #[test]
    fn terminals_are_known_by_their_window_class() {
        assert!(terminal(b"gnome-terminal-server\0Gnome-terminal\0"));
        assert!(terminal(b"konsole\0konsole\0"));
        assert!(terminal(b"Alacritty\0Alacritty\0"));
        assert!(terminal(b"kitty\0kitty\0"));
        assert!(terminal(b"xterm\0XTerm\0"));
        assert!(terminal(b"ghostty\0com.mitchellh.ghostty\0"));
        assert!(terminal(b"org.wezfurlong.wezterm\0org.wezfurlong.wezterm\0"));
        assert!(!terminal(b"Navigator\0firefox\0"));
        assert!(!terminal(b"code\0Code\0"));
        assert!(!terminal(b"gedit\0Gedit\0"));
        assert!(!terminal(b""));
    }

    #[test]
    fn wayland_is_told_by_the_session_or_by_no_x_focus() {
        assert!(wayland(Some("wayland"), true, || true));
        assert!(wayland(Some("Wayland"), false, || true));
        assert!(!wayland(Some("x11"), false, || false));
        assert!(!wayland(Some("x11"), true, || true), "a Wayland display under X11, X has the focus");
        assert!(wayland(None, true, || false), "a Wayland display and no X focus");
        assert!(!wayland(None, false, || panic!("X is not asked without a Wayland display")));
    }

    #[test]
    fn characters_have_their_x11_keysyms_and_key_codes() {
        assert_eq!(keysym('v'), 0x76);
        assert_eq!(keysym('é'), 0xe9);
        assert_eq!(keysym('м'), 0x0100_043c);
        assert_eq!(keysym('\n'), 0xff0d);
        assert_eq!(keysym('😀'), 0x0101_f600);
        // Key codes 8, 9, 10 with two keysyms each: v/V, nothing, Control_L.
        let keysyms = [0x76, 0x56, 0, 0, 0xffe3, 0];
        assert_eq!(keycode(8, 2, &keysyms, 0x56), Some(8));
        assert_eq!(keycode(8, 2, &keysyms, 0xffe3), Some(10));
        assert_eq!(keycode(8, 2, &keysyms, 0x77), None);
        assert_eq!(spare_keycode(8, 2, &keysyms), Some(9));
        assert_eq!(spare_keycode(8, 2, &[0x76, 0x56]), None);
    }

    #[test]
    fn text_is_cut_for_typing_without_splitting_a_character() {
        assert_eq!(utf16_pieces("", 20), Vec::<Vec<u16>>::new());
        assert_eq!(utf16_pieces("abc", 2), vec![vec![97, 98], vec![99]]);
        let pieces = utf16_pieces("a😀b", 2);
        assert_eq!(pieces, vec![vec![97], vec![0xd83d, 0xde00], vec![98]], "the surrogate pair stays whole");
        let text = "Привет, мир! ".repeat(5);
        let joined: Vec<u16> = utf16_pieces(&text, 20).concat();
        assert_eq!(String::from_utf16(&joined).unwrap(), text);
        assert!(utf16_pieces(&text, 20).iter().all(|piece| piece.len() <= 20));
    }
}
