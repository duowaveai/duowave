//! The programs «Управление экраном» knows by what they are, on the three systems (docs/plans/touch-windows-linux.md,
//! «Programs»): whose Return sends, whose keys delete, where the browser's keys work, what is never touched. An id is a
//! Mac's bundle id; on Windows the program's file name in small letters, or the whole id of a Store program (a package, the
//! publisher's mark, the program in it), known here by its package's name; on Linux the name of its .desktop file (a
//! distribution's, Flatpak's, Snap's). A program not listed is an ordinary one.

/// What a program is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Browser,
    /// A file manager.
    Files,
    Mail,
    Messenger,
    /// A keeper of passwords, and the system's own question for one: never touched.
    Passwords,
}

/// DuoWave itself, on every system.
pub const OWN: &str = "app.duowave.desktop";

const KNOWN: [(Kind, &[&str]); 5] = [
    (
        Kind::Browser,
        &[
            "com.apple.Safari",
            "com.google.Chrome",
            "org.mozilla.firefox",
            "com.microsoft.edgemac",
            "company.thebrowser.Browser",
            "com.brave.Browser",
            "com.operasoftware.Opera",
            "com.vivaldi.Vivaldi",
            "chrome.exe",
            "firefox.exe",
            "Mozilla.Firefox",
            "msedge.exe",
            "arc.exe",
            "brave.exe",
            "opera.exe",
            "vivaldi.exe",
            "google-chrome",
            "chromium",
            "chromium-browser",
            "chromium_chromium",
            "org.chromium.Chromium",
            "firefox",
            "firefox-esr",
            "firefox_firefox",
            "microsoft-edge",
            "com.microsoft.Edge",
            "brave-browser",
            "brave_brave",
            "opera",
            "vivaldi-stable",
            "org.gnome.Epiphany",
        ],
    ),
    (
        Kind::Files,
        &[
            "com.apple.finder",
            "explorer.exe",
            "org.gnome.Nautilus",
            "org.kde.dolphin",
            "nemo",
            "thunar",
            "caja-browser",
            "pcmanfm",
            "io.elementary.files",
            "com.system76.CosmicFiles",
        ],
    ),
    (
        Kind::Mail,
        &[
            "com.apple.mail",
            "outlook.exe",
            "olk.exe",
            "Microsoft.OutlookForWindows",
            "microsoft.windowscommunicationsapps",
            "thunderbird.exe",
            "thunderbird",
            "thunderbird_thunderbird",
            "org.mozilla.Thunderbird",
            "net.thunderbird.Thunderbird",
            "org.gnome.Evolution",
            "org.gnome.Geary",
            "org.kde.kmail2",
        ],
    ),
    (
        Kind::Messenger,
        &[
            "com.apple.MobileSMS",
            "ru.keepcoder.Telegram",
            "org.telegram.desktop",
            "net.whatsapp.WhatsApp",
            "desktop.WhatsApp",
            "com.tinyspeck.slackmacgap",
            "com.hnc.Discord",
            "telegram.exe",
            "TelegramMessengerLLP.TelegramDesktop",
            "whatsapp.exe",
            "5319275A.WhatsAppDesktop",
            "slack.exe",
            "91750D7E.Slack",
            "discord.exe",
            "ms-teams.exe",
            "MSTeams",
            "signal.exe",
            "telegramdesktop",
            "telegram-desktop",
            "telegram-desktop_telegram-desktop",
            "slack",
            "slack_slack",
            "com.slack.Slack",
            "discord",
            "discord_discord",
            "com.discordapp.Discord",
            "signal-desktop",
            "signal-desktop_signal-desktop",
            "org.signal.Signal",
            "element-desktop",
            "im.riot.Riot",
        ],
    ),
    (
        Kind::Passwords,
        &[
            "com.apple.keychainaccess",
            "com.apple.Passwords",
            "keepass.exe",
            "keepassxc.exe",
            "bitwarden.exe",
            "8bitSolutionsLLC.bitwardendesktop",
            "1password.exe",
            "Agilebits.1Password",
            "credentialuibroker.exe",
            "org.keepassxc.KeePassXC",
            "keepassxc_keepassxc",
            "bitwarden",
            "bitwarden_bitwarden",
            "com.bitwarden.desktop",
            "1password",
            "com.onepassword.OnePassword",
            "org.gnome.seahorse.Application",
            "org.gnome.World.Secrets",
            "org.kde.kwalletmanager",
        ],
    ),
];

fn listed(kind: Kind) -> &'static [&'static str] {
    KNOWN.iter().find(|(known, _)| *known == kind).map_or(&[], |(_, ids)| ids)
}

/// Whether the program of this id is of that kind.
pub fn is(kind: Kind, id: &str) -> bool {
    let id = match id.split_once('!') {
        // `MSTeams_8wekyb3d8bbwe!MSTeams`: the package is MSTeams.
        Some((family, _)) => family.rsplit_once('_').map_or(family, |(package, _)| package),
        None => id,
    };
    listed(kind).iter().any(|known| known.eq_ignore_ascii_case(id))
}

/// Whether the program is never touched, whatever the list says: DuoWave itself, which never answers its own questions,
/// and the keepers of passwords, which are the person's alone.
pub fn never(id: &str) -> bool {
    id == OWN || is(Kind::Passwords, id)
}

/// Those programs by their ids, for the page.
pub fn never_touched() -> Vec<&'static str> {
    [OWN].iter().chain(listed(Kind::Passwords)).copied().collect()
}

/// What may be a program's id: no path, no quotes, nothing a file name cannot have.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 255
        && id.trim() == id
        && !id.contains(|c: char| c.is_control() || "/\\:*?\"<>|".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_known_on_each_system() {
        for (kind, ids) in [
            (Kind::Browser, ["com.apple.Safari", "chrome.exe", "org.mozilla.firefox"]),
            (Kind::Files, ["com.apple.finder", "explorer.exe", "org.gnome.Nautilus"]),
            (Kind::Mail, ["com.apple.mail", "OUTLOOK.EXE", "org.gnome.Evolution"]),
            (Kind::Messenger, ["com.hnc.Discord", "slack.exe", "org.telegram.desktop"]),
            (Kind::Passwords, ["com.apple.Passwords", "KeePassXC.exe", "com.bitwarden.desktop"]),
        ] {
            assert!(ids.iter().all(|id| is(kind, id)), "{kind:?}");
        }
        assert!(is(Kind::Messenger, "MSTeams_8wekyb3d8bbwe!MSTeams"), "a Store program by its package");
        assert!(is(Kind::Messenger, "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"));
        assert!(!is(Kind::Browser, "notepad.exe") && !is(Kind::Messenger, "") && !is(Kind::Files, "a!b"));
    }

    #[test]
    fn one_program_is_of_one_kind() {
        let mut ids: Vec<String> = KNOWN.iter().flat_map(|(_, ids)| *ids).map(|id| id.to_lowercase()).collect();
        let all = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), all);
        assert!(KNOWN.iter().flat_map(|(_, ids)| *ids).all(|id| valid_id(id)));
    }

    #[test]
    fn duowave_and_the_keepers_of_passwords_are_never_touched() {
        for id in [OWN, "com.apple.keychainaccess", "bitwarden.exe", "org.keepassxc.KeePassXC"] {
            assert!(never(id) && never_touched().contains(&id), "{id}");
        }
        assert!(!never("com.apple.Notes") && !never(""));
    }

    #[test]
    fn an_id_is_a_file_name_a_store_id_or_a_bundle_id() {
        for id in ["com.apple.Notes", "Docker Desktop.exe", "Яндекс Музыка.exe", "MSTeams_8wekyb3d8bbwe!MSTeams"]
        {
            assert!(valid_id(id), "{id}");
        }
        for id in ["", "../etc", "a\\b", "a\"b", "a\nb", " a", "c:"] {
            assert!(!valid_id(id), "{id:?}");
        }
    }
}
