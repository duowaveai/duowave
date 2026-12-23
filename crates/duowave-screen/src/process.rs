//! Which program a Linux process is of: by the unit the desktop started it in, and by its file.

use super::Program;
use crate::entries::{by_id, of_file};
use crate::names::Entry;

/// A unit of systemd that says which program it is.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Unit {
    id: String,
    /// Flatpak's and Snap's unit holds that program alone. A desktop's may hold what the program started: a browser
    /// opened from a mail.
    alone: bool,
}

/// What /proc says of a process.
#[derive(Debug, Clone, Default)]
pub(crate) struct Seen {
    cgroup: String,
    /// The names of its file and of its first words, best first: a program in Python is its script.
    files: Vec<String>,
}

impl Seen {
    #[cfg(target_os = "linux")]
    pub(crate) fn read(process: u32) -> Seen {
        let place = std::path::Path::new("/proc").join(process.to_string());
        let base = |path: &str| path.rsplit('/').next().unwrap_or(path).trim_end_matches(" (deleted)").to_string();
        let mut files: Vec<String> = Vec::new();
        files.extend(std::fs::read_link(place.join("exe")).ok().and_then(|exe| Some(base(exe.to_str()?))));
        let line = std::fs::read(place.join("cmdline")).unwrap_or_default();
        files.extend(line.split(|byte| *byte == 0).take(2).map(|word| base(&String::from_utf8_lossy(word))));
        files.retain(|file| !file.is_empty() && !file.starts_with('-'));
        files.dedup();
        Seen { cgroup: std::fs::read_to_string(place.join("cgroup")).unwrap_or_default(), files }
    }

    /// The program of the process; one no .desktop file tells of goes by its file's name.
    pub(crate) fn program(&self, entries: &[Entry]) -> Option<Program> {
        let unit = unit_of(&self.cgroup);
        if let Some(unit) = unit.as_ref().filter(|unit| unit.alone) {
            let name = by_id(entries, &unit.id).map_or(&unit.id, |entry| &entry.id).clone();
            return Some(named(entries, name));
        }
        let file = self.files.iter().find(|file| entries.iter().any(|entry| entry.file == **file));
        let by_unit = by_id(entries, unit.as_ref().map_or("", |unit| &unit.id));
        let by_unit = by_unit.filter(|entry| file.is_some_and(|file| entry.file == *file));
        // Its file is no entry's own (`chrome`, which `google-chrome-stable` starts): the unit's program, when their names
        // are akin.
        let of_unit =
            || by_id(entries, &unit.as_ref()?.id).filter(|entry| self.files.iter().any(|file| akin(entry, file)));
        if let Some(entry) = by_unit.or_else(|| of_file(entries, file?)).or_else(of_unit) {
            return Some(Program { id: entry.id.clone(), name: entry.name().into() });
        }
        self.files.first().map(|file| Program { id: file.clone(), name: file.clone() })
    }

    /// Whether both processes are of one Flatpak or Snap program: its helpers speak for it.
    pub(crate) fn same_box(&self, other: &Seen) -> bool {
        let alone = |seen: &Seen| unit_of(&seen.cgroup).filter(|unit| unit.alone);
        alone(self).is_some_and(|unit| alone(other) == Some(unit))
    }
}

/// Whether a process of this file is likely the entry's: `chrome` is google-chrome's, `gnome-music` is not a mail's.
fn akin(entry: &Entry, file: &str) -> bool {
    let within = |one: &str, other: &str| one.len() > 3 && other.contains(one);
    [&entry.id, &entry.file].iter().any(|known| within(file, known) || within(known, file))
}

fn named(entries: &[Entry], id: String) -> Program {
    let name = by_id(entries, &id).map_or_else(|| id.clone(), |entry| entry.name().into());
    Program { id, name }
}

/// The unit a process is in, by its /proc/…/cgroup: systemd's names of a desktop's programs,
/// `app-gnome-org.gnome.Evince-1234.scope`, `app-org.kde.dolphin@1f2e.service`, `app-flatpak-org.telegram.desktop-99.scope`,
/// `snap.firefox.firefox-<uuid>.scope`, `dbus-:1.2-org.gnome.Nautilus@0.service`. Only the innermost unit counts: a
/// terminal's tabs are units inside the terminal's.
fn unit_of(cgroup: &str) -> Option<Unit> {
    let path =
        cgroup.lines().find_map(|line| line.strip_prefix("0::").or_else(|| line.split(":name=systemd:").nth(1)))?;
    let unit = path.rsplit('/').find(|part| part.ends_with(".scope") || part.ends_with(".service"))?;
    let (name, scope) = match unit.strip_suffix(".scope") {
        Some(name) => (name, true),
        None => (unit.strip_suffix(".service")?, false),
    };
    if let Some(snap) = name.strip_prefix("snap.") {
        // The last 36 characters are the uuid, «-» or «.» before it.
        let (snap, program) = snap.get(..snap.len().checked_sub(37)?)?.split_once('.')?;
        return Some(Unit { id: format!("{snap}_{program}"), alone: true });
    }
    // The random end: after «-» in a scope, after «@» in a service.
    let whole = if scope { name.rsplit_once('-')?.0 } else { name.split_once('@').map_or(name, |(whole, _)| whole) };
    let whole = whole.strip_prefix("app-").or_else(|| whole.strip_prefix("dbus-"))?;
    // «-» inside an id is written \x2d, so the id is what stands after the last one.
    let (launcher, id) = whole.rsplit_once('-').unwrap_or(("", whole));
    let id = id.replace("\\x2d", "-");
    (!id.is_empty()).then(|| Unit { id, alone: launcher == "flatpak" })
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/";

    fn unit(end: &str) -> Option<(String, bool)> {
        unit_of(&format!("{USER}{end}\n")).map(|unit| (unit.id, unit.alone))
    }

    #[test]
    fn a_unit_names_its_program() {
        for (end, id, alone) in [
            ("app-gnome-org.gnome.Evince-1234.scope", "org.gnome.Evince", false),
            ("app-gnome-firefox\\x2desr-88.scope", "firefox-esr", false),
            ("app-org.kde.dolphin@1f2e3d.service", "org.kde.dolphin", false),
            ("app-flatpak-org.telegram.desktop-99.scope", "org.telegram.desktop", true),
            ("snap.firefox.firefox-0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f.scope", "firefox_firefox", true),
            (
                "snap.telegram-desktop.telegram-desktop-0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f.scope",
                "telegram-desktop_telegram-desktop",
                true,
            ),
            ("dbus-:1.2-org.gnome.Nautilus@0.service", "org.gnome.Nautilus", false),
        ] {
            assert_eq!(unit(end), Some((id.to_string(), alone)), "{end}");
        }
    }

    #[test]
    fn a_terminals_tab_and_the_session_itself_name_nothing() {
        for end in [
            "app-org.gnome.Terminal.slice/vte-spawn-0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f.scope",
            "app-org.kde.konsole-3f2a.scope/tab(12).scope",
            "",
        ] {
            assert_eq!(unit(end), None, "{end}");
        }
        assert_eq!(unit_of("0::/init.scope\n"), None);
        assert_eq!(unit_of(""), None);
    }

    fn seen(end: &str, files: &[&str]) -> Seen {
        Seen { cgroup: format!("{USER}{end}\n"), files: files.iter().map(|file| (*file).into()).collect() }
    }

    fn shelf() -> Vec<Entry> {
        let entry = |id: &str, name: &str, file: &str| Entry {
            id: id.into(),
            names: vec![name.into()],
            file: file.into(),
            ..Entry::default()
        };
        vec![
            entry("firefox_firefox", "Firefox", "firefox"),
            entry("google-chrome", "Google Chrome", "google-chrome-stable"),
            entry("org.gnome.Geary", "Geary", "geary"),
            entry("org.gnome.Music", "Music", "gnome-music"),
            entry("org.telegram.desktop", "Telegram", "telegram-desktop"),
        ]
    }

    #[test]
    fn a_process_is_the_program_of_its_file_whoever_started_it() {
        let of = |seen: Seen| seen.program(&shelf()).map(|program| (program.id, program.name));
        let mail = of(seen("app-gnome-org.gnome.Geary-1.scope", &["geary"]));
        assert_eq!(mail, Some(("org.gnome.Geary".into(), "Geary".into())));
        let from_mail = of(seen("app-gnome-org.gnome.Geary-1.scope", &["gnome-music"]));
        assert_eq!(from_mail, Some(("org.gnome.Music".into(), "Music".into())), "opened from the mail");
        let script = of(seen("", &["python3.12", "python3", "gnome-music"]));
        assert_eq!(script, Some(("org.gnome.Music".into(), "Music".into())));
        let helper = of(seen("app-flatpak-org.telegram.desktop-99.scope", &["xdg-dbus-proxy"]));
        assert_eq!(helper, Some(("org.telegram.desktop".into(), "Telegram".into())));
        let chrome = of(seen("app-gnome-google\\x2dchrome-7.scope", &["chrome", "chrome"]));
        assert_eq!(chrome, Some(("google-chrome".into(), "Google Chrome".into())), "its file is no entry's");
        let from_mail = of(seen("app-gnome-org.gnome.Geary-1.scope", &["chrome"]));
        assert_eq!(from_mail, Some(("chrome".into(), "chrome".into())), "not the mail that opened it");
        let unlisted = of(seen("", &["my-tool"]));
        assert_eq!(unlisted, Some(("my-tool".into(), "my-tool".into())));
        assert_eq!(of(Seen::default()), None);
    }

    #[test]
    fn a_boxs_helper_speaks_for_it_and_no_other() {
        let telegram = seen("app-flatpak-org.telegram.desktop-99.scope", &["telegram-desktop"]);
        let helper = seen("app-flatpak-org.telegram.desktop-99.scope", &["xdg-dbus-proxy"]);
        let mail = seen("app-gnome-org.gnome.Geary-1.scope", &["geary"]);
        assert!(telegram.same_box(&helper));
        assert!(!telegram.same_box(&mail) && !mail.same_box(&mail.clone()), "a desktop's unit may hold others");
    }
}
