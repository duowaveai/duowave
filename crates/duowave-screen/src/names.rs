//! A program by the name a person says.

use std::time::{Duration, Instant};

/// A program not found is looked for anew when the list is older than this: it may have come since.
const KEPT: Duration = Duration::from_secs(60);

/// A program this computer can start.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Entry {
    /// What the rules know it by.
    pub id: String,
    /// Its names, the one people see here first.
    pub names: Vec<String>,
    /// Its program's file, without the ending: `chrome`, `nautilus`.
    pub file: String,
    /// What starts it: its place in the folder of programs on Windows, the `Exec` line on Linux.
    pub start: String,
    /// The class its windows carry on X11, when it says one.
    pub class: Option<String>,
    /// Not in the menu of programs: known by its windows, not opened by its name.
    pub hidden: bool,
}

impl Entry {
    /// The name people see.
    pub fn name(&self) -> &str {
        self.names.first().map_or(&self.id, |name| name)
    }
}

/// The programs of this computer, read when they are asked for first.
pub(crate) struct Shelf {
    entries: Vec<Entry>,
    read: Option<Instant>,
    from: fn() -> Vec<Entry>,
}

impl Shelf {
    pub const fn new(from: fn() -> Vec<Entry>) -> Shelf {
        Shelf { entries: Vec::new(), read: None, from }
    }

    /// The program `wanted` finds among them.
    pub fn get(&mut self, wanted: impl Fn(&[Entry]) -> Option<&Entry>) -> Option<Entry> {
        if let Some(entry) = wanted(&self.entries) {
            return Some(entry.clone());
        }
        if self.read.is_some_and(|read| read.elapsed() < KEPT) {
            return None;
        }
        self.entries = (self.from)();
        self.read = Some(Instant::now());
        wanted(&self.entries).cloned()
    }

    /// All of them, for whoever looks at a window.
    #[cfg(target_os = "linux")]
    pub fn all(&mut self) -> &[Entry] {
        if self.read.is_none_or(|read| read.elapsed() >= KEPT) {
            self.entries = (self.from)();
            self.read = Some(Instant::now());
        }
        &self.entries
    }
}

/// A name as it is compared: its case, «ё» and double spaces do not matter.
pub(crate) fn fold(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase().replace('ё', "е")
}

/// The program somebody names: by its name in any language, or its id, or its file («code» is Visual Studio Code); then
/// the only one with these words in its name («Chrome» is Google Chrome). Two with the words say neither: whoever asked
/// says it fuller.
pub(crate) fn pick<'a>(entries: &'a [Entry], asked: &str) -> Option<&'a Entry> {
    let asked = fold(asked);
    let asked = [".exe", ".desktop"].iter().find_map(|end| asked.strip_suffix(end)).unwrap_or(&asked);
    if asked.is_empty() {
        return None;
    }
    let shown = || entries.iter().filter(|entry| !entry.hidden);
    let called = |entry: &&Entry| entry.names.iter().any(|name| fold(name) == asked);
    let by_file = |entry: &&Entry| fold(&entry.id) == asked || fold(&entry.file) == asked;
    if let Some(entry) = shown().find(called).or_else(|| shown().find(by_file)) {
        return Some(entry);
    }
    let words = words(asked);
    let mut like = shown().filter(|entry| entry.names.iter().any(|name| holds(&self::words(&fold(name)), &words)));
    let first = like.next()?;
    like.all(|entry| entry.id == first.id).then_some(first)
}

/// The file a shortcut's program runs, in small letters, which is what its windows are of. Not always the one the
/// shortcut starts: Squirrel's installer (Discord, Slack) starts a program by its updater, `update.exe --processStart
/// Discord.exe`. None: many programs start by this one (a browser's helper for sites as programs, `chrome_proxy.exe`),
/// and only the shortcut tells them apart.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn runs(target: &str, arguments: &str) -> Option<String> {
    let (target, arguments) = (target.to_lowercase(), arguments.to_lowercase());
    let file = if target == "update.exe" {
        let (_, started) = arguments.split_once("--processstart")?;
        let started = started.trim_start_matches(['=', ' ']);
        match started.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next()?.to_owned(),
            None => started.split(' ').next()?.to_owned(),
        }
    } else {
        target
    };
    (file.ends_with(".exe") && !file.ends_with("_proxy.exe")).then_some(file)
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_owned).collect()
}

/// The asked words stand together in the name.
fn holds(name: &[String], asked: &[String]) -> bool {
    !asked.is_empty() && name.windows(asked.len()).any(|window| window == asked)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, names: &[&str], file: &str) -> Entry {
        Entry {
            id: id.into(),
            names: names.iter().map(|name| (*name).into()).collect(),
            file: file.into(),
            ..Entry::default()
        }
    }

    fn shelf() -> Vec<Entry> {
        vec![
            entry("org.gnome.Calculator", &["Calculator", "Калькулятор"], "gnome-calculator"),
            entry("chrome.exe", &["Google Chrome"], "chrome"),
            entry("code.exe", &["Visual Studio Code"], "code"),
            entry("devenv.exe", &["Visual Studio 2026"], "devenv"),
            Entry { hidden: true, ..entry("wizard", &["Setup"], "wizard") },
        ]
    }

    fn picked(asked: &str) -> Option<String> {
        pick(&shelf(), asked).map(|entry| entry.id.clone())
    }

    #[test]
    fn a_shortcut_is_of_the_program_it_really_starts() {
        for (target, arguments, file) in [
            ("Telegram.exe", "", Some("telegram.exe")),
            ("Update.exe", "--processStart Discord.exe", Some("discord.exe")),
            ("Update.exe", "--processStart \"Some Chat.exe\" --process-start-args \"--quiet\"", Some("some chat.exe")),
            ("Update.exe", "", None),
            ("chrome_proxy.exe", "--profile-directory=Default --app-id=abc", None),
            ("notes.txt", "", None),
        ] {
            assert_eq!(runs(target, arguments).as_deref(), file, "{target} {arguments}");
        }
    }

    #[test]
    fn a_program_is_found_by_its_name_in_any_language_its_file_or_a_part_of_the_name() {
        for (asked, id) in [
            ("калькулятор", "org.gnome.Calculator"),
            (" Calculator ", "org.gnome.Calculator"),
            ("Chrome", "chrome.exe"),
            ("google  chrome", "chrome.exe"),
            ("code", "code.exe"),
            ("Chrome.exe", "chrome.exe"),
            ("visual studio code", "code.exe"),
            ("org.gnome.Calculator.desktop", "org.gnome.Calculator"),
        ] {
            assert_eq!(picked(asked).as_deref(), Some(id), "{asked}");
        }
    }

    #[test]
    fn the_programs_are_read_once_while_they_are_fresh() {
        use std::sync::atomic::{AtomicU32, Ordering};
        static READ: AtomicU32 = AtomicU32::new(0);
        let mut shelf = Shelf::new(|| {
            READ.fetch_add(1, Ordering::Relaxed);
            super::tests::shelf()
        });
        assert_eq!(shelf.get(|entries| pick(entries, "Chrome")).unwrap().id, "chrome.exe");
        assert_eq!(shelf.get(|entries| pick(entries, "Почта")), None);
        assert_eq!(READ.load(Ordering::Relaxed), 1, "a name not found does not read them again at once");
    }

    #[test]
    fn a_name_two_programs_carry_or_none_says_nothing() {
        for asked in ["Visual Studio", "Chro", "Почта", "", "  ", "Setup"] {
            assert_eq!(picked(asked), None, "{asked}");
        }
    }
}
