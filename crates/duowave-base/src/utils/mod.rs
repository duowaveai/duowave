//! Small helpers every module uses: time stamps, ids, the outgoing HTTP client.

pub mod http;
pub mod jwt;
pub mod mirrors;
pub mod net;
pub mod net_guard;
pub mod preview;
pub mod verify;

pub mod time {
    use chrono::{SecondsFormat, Utc};

    /// Now as JavaScript's toISOString wrote it: `2026-11-06T02:11:00.331Z` (the database's and the API's format).
    pub fn now_iso() -> String {
        Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
    }

    /// A time as the API writes it.
    pub fn iso(at: chrono::DateTime<Utc>) -> String {
        at.to_rfc3339_opts(SecondsFormat::Millis, true)
    }

    /// Milliseconds since the epoch, as Date.now().
    pub fn now_ms() -> u64 {
        Utc::now().timestamp_millis().max(0) as u64
    }

    /// Whether a kept time is further back than this; one that does not read is.
    pub fn older_than(at: &str, age: std::time::Duration) -> bool {
        at.parse::<chrono::DateTime<Utc>>()
            .map(|at| Utc::now().signed_duration_since(at).to_std().unwrap_or_default() > age)
            .unwrap_or(true)
    }
}

pub mod ids {
    /// A plugin's id: lower case letters, digits and dashes, a letter first; the folder bears it.
    pub fn valid_package_id(id: &str) -> bool {
        let mut chars = id.chars();
        chars.next().is_some_and(|first| first.is_ascii_lowercase())
            && id.len() <= 32
            && !id.ends_with('-')
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    }

    /// A random id: a UUID v4, as crypto.randomUUID() gave.
    pub fn uuid() -> String {
        uuid::Uuid::new_v4().to_string()
    }

    /// `n` random bytes.
    pub fn random_bytes(n: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; n];
        rand::fill(&mut bytes[..]);
        bytes
    }

    /// `n` random bytes as hex.
    pub fn random_hex(n: usize) -> String {
        hex::encode(random_bytes(n))
    }
}

/// Permissions for files that hold people's data: the owner only (no-op where there are no Unix modes).
pub mod files {
    use std::path::Path;

    /// Free bytes on the disk that holds a path, the nearest existing folder above it asked when it is not there yet; 0
    /// when the system does not say (the hearing core's).
    pub use duowave_hearing::local::disk::free_bytes;

    /// The bytes of a file, or of a folder and everything in it; links are not followed, and 0 is nothing there.
    pub fn size_of(path: &Path) -> u64 {
        let Ok(meta) = std::fs::symlink_metadata(path) else { return 0 };
        if !meta.is_dir() {
            return meta.len();
        }
        std::fs::read_dir(path).map(|entries| entries.flatten().map(|entry| size_of(&entry.path())).sum()).unwrap_or(0)
    }

    pub fn owner_only(path: &Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = std::fs::metadata(path) {
                let mode = if meta.is_dir() { 0o700 } else { 0o600 };
                let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
            }
        }
        #[cfg(not(unix))]
        let _ = path;
    }

    /// The path as it is on disk, in the form other programs take: `std::fs::canonicalize`, and on Windows without
    /// its `\\?\` prefix when the plain form names the same place. `git clone` refused a folder given as
    /// `\\?\C:\…`: a work in a folder never made its copy on Windows (CI 0.18.1, 22.11).
    pub fn canonical(path: &Path) -> std::io::Result<std::path::PathBuf> {
        let real = std::fs::canonicalize(path)?;
        Ok(plain(real))
    }

    /// `\\?\C:\a` → `C:\a` and `\\?\UNC\host\share\a` → `\\host\share\a`, when short enough for the plain form;
    /// anything else as it is. A no-op off Windows.
    pub fn plain(path: std::path::PathBuf) -> std::path::PathBuf {
        #[cfg(windows)]
        {
            let text = path.to_string_lossy();
            if text.len() < 260 {
                if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
                    return std::path::PathBuf::from(format!(r"\\{rest}"));
                }
                if let Some(rest) = text.strip_prefix(r"\\?\") {
                    let drive = rest.as_bytes();
                    if drive.len() >= 3 && drive[0].is_ascii_alphabetic() && drive[1] == b':' && drive[2] == b'\\' {
                        return std::path::PathBuf::from(rest);
                    }
                }
            }
        }
        path
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn a_canonical_path_names_the_same_place_without_a_verbatim_prefix() {
            let dir = tempfile::tempdir().unwrap();
            let real = super::canonical(dir.path()).unwrap();
            assert_eq!(std::fs::canonicalize(&real).unwrap(), std::fs::canonicalize(dir.path()).unwrap());
            assert!(!real.to_string_lossy().starts_with(r"\\?\"), "{}", real.display());
            #[cfg(windows)]
            {
                use std::path::PathBuf;
                assert_eq!(super::plain(PathBuf::from(r"\\?\C:\Users\a")), PathBuf::from(r"C:\Users\a"));
                assert_eq!(super::plain(PathBuf::from(r"\\?\UNC\nas\share\a")), PathBuf::from(r"\\nas\share\a"));
                assert_eq!(super::plain(PathBuf::from(r"\\?\Volume{x}\a")), PathBuf::from(r"\\?\Volume{x}\a"));
            }
        }
    }
}

/// Programs this gateway starts.
pub mod process {
    use std::ffi::{OsStr, OsString};
    use std::path::Path;

    /// Windows: a program with no console of its own to show (CREATE_NO_WINDOW).
    #[cfg(windows)]
    const NO_WINDOW: u32 = 0x0800_0000;

    /// A program the gateway runs behind the scenes. The desktop app has no console on Windows, so a console program
    /// started plainly opens one of its own: a black window for every `reg`, `git` or `claude` (the feedback of 22.12:
    /// they flashed all the time). On Linux it takes nothing of the AppImage the app may run from (`outside_image`).
    /// Every start goes through here but the ones a person is meant to see; the test `every_program_is_started_quietly`
    /// keeps it so.
    pub fn quiet(program: impl AsRef<OsStr>) -> tokio::process::Command {
        quiet_std(program).into()
    }

    /// `quiet` for a program waited for on this thread.
    pub fn quiet_std(program: impl AsRef<OsStr>) -> std::process::Command {
        let mut command = std::process::Command::new(program);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, NO_WINDOW);
        if cfg!(target_os = "linux") {
            for (name, value) in outside_image(std::env::vars_os(), std::env::var_os("APPDIR").as_deref()) {
                match value {
                    Some(value) => command.env(name, value),
                    None => command.env_remove(name),
                };
            }
        }
        command
    }

    /// What to change of the variables for a program started from inside an AppImage. The image's start sets the places
    /// of the loader's, Python's, Perl's and GTK's own files to its folder (AppRun and its hooks), and another program
    /// would look there: a Python of ours does not start at all (`PYTHONHOME`). Of a list of folders the person's stay.
    /// None: leave the variable out. DuoWave's own variables are left as they are.
    fn outside_image(
        variables: impl Iterator<Item = (OsString, OsString)>,
        image: Option<&OsStr>,
    ) -> Vec<(OsString, Option<OsString>)> {
        /// Set by the image's start and without its folder inside.
        const OF_THE_IMAGE: [&str; 7] =
            ["APPDIR", "APPIMAGE", "ARGV0", "OWD", "GDK_BACKEND", "GTK_THEME", "PYTHONDONTWRITEBYTECODE"];
        let Some(image) = image.map(Path::new).filter(|image| image.is_absolute()) else { return Vec::new() };
        let change = |(name, value): (OsString, OsString)| {
            let known = name.to_str().unwrap_or_default();
            if OF_THE_IMAGE.contains(&known) {
                return Some((name, None));
            }
            let parts: Vec<_> = std::env::split_paths(&value).collect();
            if known.starts_with("DUOWAVE_") || !parts.iter().any(|part| part.starts_with(image)) {
                return None;
            }
            let left = parts.into_iter().filter(|part| !part.as_os_str().is_empty() && !part.starts_with(image));
            let left = std::env::join_paths(left).ok().filter(|left| !left.is_empty());
            Some((name, left))
        };
        variables.filter_map(change).collect()
    }

    /// Windows: the program and every program it started, at once (`taskkill /T /F`) — Windows has no signals and no
    /// process groups to send them to; a program killed alone leaves its children running (Claude Code's commands,
    /// uv's Python), holding files and ports. It returns at once; taskkill is waited for on a thread of its own.
    #[cfg(windows)]
    pub fn kill_tree(pid: u32) {
        let mut kill = quiet_std("taskkill");
        kill.args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if let Ok(mut child) = kill.spawn() {
            std::thread::spawn(move || child.wait());
        }
    }

    #[cfg(test)]
    mod tests {
        use std::path::{Path, PathBuf};

        /// Programs Windows does not have, and `explorer`, which has a window and no console.
        const NO_CONSOLE_ON_WINDOWS: &[&str] = &[
            "aplay",
            "caffeinate",
            "defaults",
            "explorer",
            "explorer.exe",
            "kill",
            "mount",
            "open",
            "osascript",
            "pkexec",
            "ps",
            "qlmanage",
            "say",
            "sh",
            "sips",
            "sleep",
            "stty",
            "sw_vers",
            "sync",
            "sysctl",
            "systemd-inhibit",
            "true",
            "xdg-open",
        ];

        /// Places that start a program named by a variable, or show its window, on purpose: the file, what is started,
        /// why.
        const ON_PURPOSE: &[(&str, &str, &str)] = &[
            ("duowave-base/src/utils/mod.rs", "program", "`quiet` and `quiet_std` themselves"),
            ("duowave-base/src/core/identity/home.rs", "program", "a Mac's ioreg and sysctl"),
            ("duowave-dictation/src/sounds/mute.rs", "program", "Linux only"),
            ("duowave-hearing/src/local/supervisor.rs", "&self.exe", "below this crate; sets the flag itself"),
            ("duowave-apps/src/client/files.rs", "program", "open, explorer or xdg-open: the person's own window"),
            ("duowave-home/src/updates/install.rs", "current", "the gateway itself again, in the terminal it had"),
            ("duowave-pc/src/platform/terminal.rs", "\"cmd\"", "a terminal the person asked for"),
            ("duowave-pc/src/platform/terminal.rs", "terminal", "Linux only"),
            ("duowave-pc/src/own_agent/machine_krun.rs", "exe", "Unix only: this program as a machine's worker"),
            ("duowave-line/src/main.rs", "program", "in the agent's Linux box only"),
        ];

        fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if !path.ends_with("target") && !path.ends_with("tests") {
                        sources(&path, found);
                    }
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    found.push(path);
                }
            }
        }

        /// A console program started with `Command::new` flashes a black window over the desktop app on Windows: it
        /// goes through `quiet` or `quiet_std`, or is named above with its reason. Tests are not read.
        #[test]
        fn every_program_is_started_quietly() {
            // Written in two halves, so this file does not find itself.
            const CALL: &str = concat!("Command::", "new(");
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let mut files = Vec::new();
            for dir in ["crates", "gateway/src", "desktop/src-tauri/src"] {
                sources(&root.join(dir), &mut files);
            }
            assert!(files.len() > 100, "the sources are read: {}", files.len());
            let mut loud = Vec::new();
            for file in files {
                let name = file.to_string_lossy().replace('\\', "/");
                if ["tests.rs", "testing.rs", "test_stub.rs", "machine_check.rs"]
                    .iter()
                    .any(|test| name.ends_with(test))
                {
                    continue;
                }
                let text = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
                // The crates' own tests stand at the end of a file, at the margin.
                let code = text.split("\n#[cfg(test)]\nmod tests {").next().unwrap_or_default();
                for (line, words) in code.lines().enumerate() {
                    if words.trim_start().starts_with("//") {
                        continue;
                    }
                    for (_, after) in words.match_indices(CALL).map(|(at, call)| (at, &words[at + call.len()..])) {
                        let program = after.split(')').next().unwrap_or_default();
                        let literal = program.trim_matches('"');
                        let elsewhere = literal.starts_with('/') || NO_CONSOLE_ON_WINDOWS.contains(&literal);
                        let named = program.starts_with('"') && elsewhere;
                        let on_purpose = ON_PURPOSE.iter().any(|(at, what, _)| name.ends_with(at) && *what == program);
                        if !named && !on_purpose {
                            loud.push(format!("{name}:{}: {}", line + 1, words.trim()));
                        }
                    }
                }
            }
            assert!(loud.is_empty(), "start these through utils::process::quiet:\n{}", loud.join("\n"));
        }

        /// What AppRun and the image's GTK hook set (an x86_64 AppImage of Tauri's), beside a person's own.
        #[test]
        #[cfg(unix)]
        fn a_started_program_takes_nothing_of_the_image() {
            use std::ffi::OsStr;
            let variables = [
                ("APPDIR", "/tmp/.mount_Duo"),
                ("PYTHONHOME", "/tmp/.mount_Duo/usr/"),
                ("PYTHONPATH", "/tmp/.mount_Duo/usr/share/pyshared/:"),
                ("PYTHONDONTWRITEBYTECODE", "1"),
                ("GDK_BACKEND", "x11"),
                ("LD_LIBRARY_PATH", "/tmp/.mount_Duo/usr/lib/:/tmp/.mount_Duo/lib/:/opt/cuda/lib"),
                ("PATH", "/tmp/.mount_Duo/usr/bin/:/usr/bin:/bin"),
                ("DUOWAVE_UV", "/tmp/.mount_Duo/usr/bin/uv"),
                ("HOME", "/home/a"),
                ("LS_COLORS", "di=01;34:ln=01;36"),
            ];
            let given = || variables.iter().map(|(name, value)| ((*name).into(), (*value).into()));
            let changed = super::outside_image(given(), Some(OsStr::new("/tmp/.mount_Duo")));
            let changed: Vec<(&str, Option<&str>)> = changed
                .iter()
                .map(|(name, value)| (name.to_str().unwrap(), value.as_ref().map(|value| value.to_str().unwrap())))
                .collect();
            assert_eq!(
                changed,
                [
                    ("APPDIR", None),
                    ("PYTHONHOME", None),
                    ("PYTHONPATH", None),
                    ("PYTHONDONTWRITEBYTECODE", None),
                    ("GDK_BACKEND", None),
                    ("LD_LIBRARY_PATH", Some("/opt/cuda/lib")),
                    ("PATH", Some("/usr/bin:/bin")),
                ]
            );
            assert!(super::outside_image(given(), None).is_empty(), "no image: the variables are the person's own");
        }
    }
}

/// Programs a test stands in for: `duowave-test-stub` (src/bin/test_stub.rs), built beside the test's own program
/// (`target/<profile>/`, the test being in `target/<profile>/deps/`). The tests of the crates above take it too (feature
/// `testing`).
#[cfg(any(test, feature = "testing"))]
pub mod test_stub {
    use std::path::{Path, PathBuf};

    /// The stub put at `dir/<role>` (`.exe` on Windows) — its name is its role: `claude`, `acp-stub`, `python`. The
    /// path to it.
    pub fn put(dir: &Path, role: &str) -> PathBuf {
        put_at(&dir.join(format!("{role}{}", std::env::consts::EXE_SUFFIX)))
    }

    /// The stub put at exactly this path — its file name is its role. On Windows a path without `.exe` gets a copy
    /// with it too: Windows runs `python.exe` for `…/python`, while the gateway looks for `…/python` itself (the voice
    /// lab pretends a Mac, where the engine's Python is env/bin/python).
    pub fn put_at(program: &Path) -> PathBuf {
        let built = built();
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        // A new file, not the old one written over: macOS kills (signal 9) a program run before and then rewritten in
        // place, as a test that puts the stub again after a «restart» does.
        let _ = std::fs::remove_file(program);
        std::fs::copy(&built, program).unwrap();
        if cfg!(windows) && program.extension().is_none() {
            std::fs::copy(&built, program.with_extension("exe")).unwrap();
        }
        program.to_path_buf()
    }

    /// The stub as `role`, once per test program, beside the build (`<profile>/duowave-test-stub-roles/`): for a test
    /// that only needs a program to run, not a folder of its own around it.
    pub fn role(role: &str) -> PathBuf {
        static PUT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let dir = built().parent().unwrap().join("duowave-test-stub-roles");
        let program = dir.join(format!("{role}{}", std::env::consts::EXE_SUFFIX));
        let mut put = PUT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !put.iter().any(|known| known == role) {
            // Beside the new one first, then renamed over: a program another test still runs is never written into.
            let fresh = dir.join(format!("{role}.{}.new", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::copy(built(), &fresh).unwrap();
            if std::fs::rename(&fresh, &program).is_err() {
                let _ = std::fs::remove_file(&fresh);
                assert!(program.is_file(), "{} not put", program.display());
            }
            put.push(role.to_string());
        }
        program
    }

    /// The stub as the build made it.
    /// Looked for up from the test's own program, not at a fixed depth: cargo up to 1.99 puts a library's tests in
    /// `target/<profile>/deps/`, 1.100 in `target/<profile>/build/duowave/<hash>/out/` — the stub stays in
    /// `target/<profile>/` either way (0.18.0's CI, 22.11: 42 tests on Linux could not find it).
    pub fn built() -> PathBuf {
        let exe = std::env::current_exe().expect("the test's own path");
        let name = format!("duowave-test-stub{}", std::env::consts::EXE_SUFFIX);
        let found = exe.ancestors().skip(1).map(|dir| dir.join(&name)).find(|candidate| candidate.is_file());
        found.unwrap_or_else(|| {
            panic!(
                "no {name} above {}: `cargo test -p duowave` builds it; for `--lib` alone, first `cargo build -p \
                 duowave --bin duowave-test-stub`",
                exe.display()
            )
        })
    }
}
