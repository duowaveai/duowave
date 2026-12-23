//! The programs of a Linux desktop by their .desktop files (the Desktop Entry Specification): the distribution's, the
//! person's own, Flatpak's and Snap's.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::names::Entry;

/// How deep a folder of .desktop files is read (`kde4/…`).
const DEPTH: usize = 3;
/// A larger file is no .desktop file.
const MAX_BYTES: u64 = 1024 * 1024;

/// Where the .desktop files lie; of two with one name the first folder's counts. Inside an AppImage the variables name
/// the image's own folder too: what is in `$APPDIR` is DuoWave's.
pub(crate) fn folders(variable: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let image = variable("APPDIR").map(PathBuf::from).filter(|image| !image.as_os_str().is_empty());
    let set = |name: &str| variable(name).filter(|value| !value.is_empty());
    let own = set("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| set("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    let shared = set("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut data: Vec<PathBuf> = own.iter().cloned().collect();
    data.extend(std::env::split_paths(&shared));
    data.extend(own.map(|own| own.join("flatpak/exports/share")));
    data.extend(["/var/lib/flatpak/exports/share", "/var/lib/snapd/desktop", "/usr/share"].map(PathBuf::from));
    let mut folders: Vec<PathBuf> = Vec::new();
    for folder in data {
        let folder = folder.join("applications");
        let in_image = image.as_ref().is_some_and(|image| folder.starts_with(image));
        if folder.is_absolute() && !in_image && !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
}

/// The languages names are wanted in, the first best: `ru_RU`, `ru`.
pub(crate) fn languages(variable: impl Fn(&str) -> Option<OsString>) -> Vec<String> {
    let set = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| variable(name)?.into_string().ok().filter(|value| !value.is_empty()));
    let Some(set) = set else { return Vec::new() };
    let whole = set.split(['.', '@']).next().unwrap_or_default().to_string();
    let language = whole.split('_').next().unwrap_or_default().to_string();
    let mut languages = vec![whole, language];
    languages.dedup();
    languages.retain(|language| !language.is_empty() && language != "C" && language != "POSIX");
    languages
}

/// Every program of these folders.
pub(crate) fn read(folders: &[PathBuf], languages: &[String]) -> Vec<Entry> {
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for folder in folders {
        let mut files = Vec::new();
        collect(folder, DEPTH, &mut files);
        files.sort();
        for file in files {
            let Some(id) = id_of(folder, &file) else { continue };
            // A file of the same name in an earlier folder replaces this one, a removed program's (`Hidden`) too.
            if !seen.insert(id.clone()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            entries.extend(parse(&id, &text, languages));
        }
    }
    entries
}

fn collect(folder: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        // Through links: a distribution links its files, and Flatpak all of them.
        let Ok(found) = std::fs::metadata(&path) else { continue };
        if found.is_dir() {
            if depth > 1 {
                collect(&path, depth - 1, files);
            }
        } else if path.extension().is_some_and(|kind| kind == "desktop") && found.len() <= MAX_BYTES {
            files.push(path);
        }
    }
}

/// The id of a file: its path in the folder, «-» for «/», without the ending.
fn id_of(folder: &Path, file: &Path) -> Option<String> {
    let path = file.strip_prefix(folder).ok()?.to_str()?;
    Some(path.strip_suffix(".desktop")?.replace('/', "-"))
}

/// A program of a .desktop file; None — it is a link, a folder, or marked as removed.
fn parse(id: &str, text: &str, languages: &[String]) -> Option<Entry> {
    let mut own = false;
    let mut entry = Entry { id: id.into(), ..Entry::default() };
    let (mut plain, mut translated) = (None, Vec::new());
    let (mut kind, mut program, mut tried) = (None, None, None);
    for line in text.lines().map(str::trim) {
        if let Some(group) = line.strip_prefix('[') {
            if own {
                break;
            }
            own = group == "Desktop Entry]";
            continue;
        }
        if !own || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let (key, value) = (key.trim_end(), unescaped(value.trim_start()));
        match key {
            "Type" => kind = Some(value),
            "Name" => plain = Some(value),
            "Exec" => program = Some(value),
            "TryExec" => tried = Some(value),
            "StartupWMClass" => entry.class = Some(value).filter(|class| !class.is_empty()),
            "Hidden" if value == "true" => return None,
            "NoDisplay" | "Terminal" if value == "true" => entry.hidden = true,
            _ => {
                let language = key.strip_prefix("Name[").and_then(|rest| rest.strip_suffix(']'));
                translated.extend(language.map(|language| (language.to_string(), value)));
            }
        }
    }
    if kind.as_deref() != Some("Application") {
        return None;
    }
    // The name in the system's language is what people see here.
    translated
        .sort_by_key(|(language, _)| languages.iter().position(|wanted| wanted == language).unwrap_or(usize::MAX));
    let here = translated.iter().take_while(|(language, _)| languages.contains(language)).count();
    let mut names: Vec<String> = translated.into_iter().map(|(_, name)| name).collect();
    names.splice(here..here, plain);
    names.retain(|name| !name.is_empty());
    let mut told = HashSet::new();
    names.retain(|name| told.insert(name.clone()));
    entry.names = names;
    entry.start = program.unwrap_or_default();
    entry.file = file_of(&words(&entry.start)).or(tried.as_deref().map(base)).unwrap_or_default();
    Some(entry)
}

/// `\s`, `\n`, `\t`, `\r`, `\\` of the file's strings.
fn unescaped(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            text.push(character);
            continue;
        }
        match characters.next() {
            Some('s') => text.push(' '),
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('r') => text.push('\r'),
            Some('\\') | None => text.push('\\'),
            Some(other) => text.extend(['\\', other]),
        }
    }
    text
}

/// The words of an `Exec` line: quotes opened, and without the field codes (`%u`, `%F`), which stand for files nobody
/// gives here.
pub(crate) fn words(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    let mut characters = exec.chars();
    while let Some(character) = characters.next() {
        match character {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            '\\' if quoted => word.get_or_insert_default().extend(characters.next()),
            // A code alone is no word.
            '%' => {
                if characters.next() == Some('%') {
                    word.get_or_insert_default().push('%');
                }
            }
            space if space.is_whitespace() && !quoted => words.extend(word.take()),
            other => word.get_or_insert_default().push(other),
        }
    }
    words.extend(word);
    words
}

/// The file of the program an `Exec` line starts: past `env NAME=value`, and inside Flatpak the program it runs there.
fn file_of(words: &[String]) -> Option<String> {
    let mut words = words.iter().skip_while(|word| base(word) == "env" || word.contains('='));
    let program = base(words.next()?);
    if program != "flatpak" {
        return Some(program);
    }
    let words: Vec<&String> = words.collect();
    let inside = words.iter().find_map(|word| word.strip_prefix("--command="));
    let id = || words.iter().skip(1).find(|word| !word.starts_with('-')).map(|word| word.as_str());
    inside.or_else(id).map(base)
}

fn base(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// The program whose windows carry this class (`WM_CLASS`'s two parts): the one that says so (`StartupWMClass`), else
/// the one of that name.
pub(crate) fn by_class<'a>(entries: &'a [Entry], class: &[String]) -> Option<&'a Entry> {
    let class: Vec<&String> = class.iter().rev().filter(|part| !part.is_empty()).collect();
    let same = |one: &str, other: &str| one.eq_ignore_ascii_case(other);
    class
        .iter()
        .find_map(|part| entries.iter().find(|entry| entry.class.as_ref().is_some_and(|class| same(class, part))))
        .or_else(|| class.iter().find_map(|part| by_id(entries, part)))
        .or_else(|| class.iter().find_map(|part| of_file(entries, part)))
}

/// The program this file is started for. Of several entries of one file (a program and its settings, `--preferences`)
/// the one that says the least when it starts it.
pub(crate) fn of_file<'a>(entries: &'a [Entry], file: &str) -> Option<&'a Entry> {
    let of_it = entries.iter().filter(|entry| entry.file.eq_ignore_ascii_case(file));
    of_it.min_by_key(|entry| words(&entry.start).len())
}

/// The program of this id, or of Snap's name of it (`firefox_firefox` is firefox).
pub(crate) fn by_id<'a>(entries: &'a [Entry], id: &str) -> Option<&'a Entry> {
    let same = |entry: &&Entry| entry.id.eq_ignore_ascii_case(id);
    let snap = |entry: &&Entry| entry.id.split_once('_').is_some_and(|(_, program)| program.eq_ignore_ascii_case(id));
    entries.iter().find(same).or_else(|| entries.iter().find(snap))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALCULATOR: &str = "[Desktop Entry]\nType=Application\nName=Calculator\nName[ru]=Калькулятор\nName[de]=\
        Taschenrechner\nName[ru_RU]=\nExec=gnome-calculator %U\nStartupWMClass=org.gnome.Calculator\n\n\
        [Desktop Action new]\nName=New window\nExec=gnome-calculator --new\n";

    #[test]
    fn a_program_is_read_with_its_names_and_its_start() {
        let entry = parse("org.gnome.Calculator", CALCULATOR, &["ru_RU".into(), "ru".into()]).unwrap();
        assert_eq!(entry.name(), "Калькулятор");
        assert_eq!(entry.names, ["Калькулятор", "Calculator", "Taschenrechner"]);
        assert_eq!((entry.file.as_str(), entry.class.as_deref()), ("gnome-calculator", Some("org.gnome.Calculator")));
        assert!(!entry.hidden);
        assert_eq!(parse("x", CALCULATOR, &[]).unwrap().name(), "Calculator");
    }

    #[test]
    fn what_is_no_program_or_is_removed_is_left_out_and_a_hidden_one_is_kept_for_its_windows() {
        assert_eq!(parse("a", "[Desktop Entry]\nType=Link\nName=Site\nURL=x\n", &[]), None);
        assert_eq!(parse("a", "[Desktop Entry]\nType=Application\nName=Gone\nHidden=true\nExec=a\n", &[]), None);
        assert_eq!(parse("a", "Type=Application\nName=No group\n", &[]), None);
        let hidden = parse("a", "[Desktop Entry]\nType=Application\nName=Tool\nNoDisplay=true\nExec=tool\n", &[]);
        assert!(hidden.unwrap().hidden);
    }

    #[test]
    fn an_exec_line_gives_its_words_and_its_program() {
        let of = |exec: &str| (words(exec), file_of(&words(exec)).unwrap_or_default());
        assert_eq!(of("/usr/bin/firefox %u"), (vec!["/usr/bin/firefox".into()], "firefox".into()));
        assert_eq!(
            of("env GDK_BACKEND=x11 \"/opt/My App/app\" --title=\"100%% \\\"mine\\\"\" %F").0,
            ["env", "GDK_BACKEND=x11", "/opt/My App/app", "--title=100% \"mine\""]
        );
        assert_eq!(of("env GDK_BACKEND=x11 \"/opt/My App/app\" %F").1, "app");
        assert_eq!(of("/snap/bin/firefox %u").1, "firefox");
        let flatpak = "/usr/bin/flatpak run --branch=stable --command=telegram-desktop --file-forwarding org.telegram.\
            desktop @@u %u @@";
        assert_eq!(of(flatpak).1, "telegram-desktop");
        assert_eq!(of("flatpak run org.gnome.Geary").1, "org.gnome.Geary");
        assert_eq!(of("").1, "");
    }

    #[test]
    fn the_first_folder_of_a_name_counts() {
        let root = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("own/firefox.desktop", "[Desktop Entry]\nType=Application\nName=My Firefox\nExec=firefox\n");
        write("own/gone.desktop", "[Desktop Entry]\nType=Application\nName=Gone\nHidden=true\nExec=gone\n");
        write("all/firefox.desktop", "[Desktop Entry]\nType=Application\nName=Firefox\nExec=firefox\n");
        write("all/gone.desktop", "[Desktop Entry]\nType=Application\nName=Gone\nExec=gone\n");
        write("all/kde/konsole.desktop", "[Desktop Entry]\nType=Application\nName=Konsole\nExec=konsole\n");
        write("all/notes.txt", "x");
        let entries = read(&[root.path().join("own"), root.path().join("all"), root.path().join("none")], &[]);
        let read: Vec<(&str, &str)> = entries.iter().map(|entry| (entry.id.as_str(), entry.name())).collect();
        assert_eq!(read, [("firefox", "My Firefox"), ("kde-konsole", "Konsole")]);
    }

    #[test]
    fn the_folders_follow_the_variables_without_the_images_own() {
        let with = |pairs: &'static [(&str, &str)]| {
            move |name: &str| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| OsString::from(value))
        };
        let found = folders(with(&[
            ("HOME", "/own"),
            ("APPDIR", "/tmp/.mount_Duo"),
            ("XDG_DATA_DIRS", "/tmp/.mount_Duo/usr/share:/usr/share:/opt/share"),
        ]));
        let expected = [
            "/own/.local/share/applications",
            "/usr/share/applications",
            "/opt/share/applications",
            "/own/.local/share/flatpak/exports/share/applications",
            "/var/lib/flatpak/exports/share/applications",
            "/var/lib/snapd/desktop/applications",
        ];
        assert_eq!(found, expected.map(PathBuf::from));
        assert_eq!(languages(with(&[("LANG", "ru_RU.UTF-8")])), ["ru_RU", "ru"]);
        assert_eq!(languages(with(&[("LC_ALL", "de"), ("LANG", "ru_RU.UTF-8")])), ["de"]);
        assert!(languages(with(&[("LANG", "C.UTF-8")])).is_empty() && languages(with(&[])).is_empty());
    }

    #[test]
    fn a_window_is_known_by_its_class() {
        let entries = vec![
            Entry { id: "org.telegram.desktop".into(), class: Some("TelegramDesktop".into()), ..Entry::default() },
            Entry { id: "firefox_firefox".into(), file: "firefox".into(), ..Entry::default() },
            Entry { id: "org.gnome.Nautilus".into(), file: "nautilus".into(), ..Entry::default() },
            Entry { id: "code".into(), file: "code".into(), ..Entry::default() },
            Entry {
                id: "org.xfce.mousepad-settings".into(),
                file: "mousepad".into(),
                start: "mousepad --preferences".into(),
                ..Entry::default()
            },
            Entry {
                id: "org.xfce.mousepad".into(),
                file: "mousepad".into(),
                start: "mousepad %U".into(),
                ..Entry::default()
            },
        ];
        let known = |instance: &str, class: &str| {
            by_class(&entries, &[instance.into(), class.into()]).map(|entry| entry.id.clone())
        };
        assert_eq!(known("telegram-desktop", "TelegramDesktop").as_deref(), Some("org.telegram.desktop"));
        assert_eq!(known("Navigator", "firefox").as_deref(), Some("firefox_firefox"));
        assert_eq!(known("org.gnome.Nautilus", "Org.gnome.Nautilus").as_deref(), Some("org.gnome.Nautilus"));
        assert_eq!(known("nautilus", "").as_deref(), Some("org.gnome.Nautilus"));
        let editor = Some("org.xfce.mousepad");
        assert_eq!(known("mousepad", "Mousepad").as_deref(), editor, "not the entry of its settings");
        assert_eq!(known("xterm", "XTerm"), None);
    }
}
