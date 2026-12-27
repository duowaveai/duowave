//! A terminal window on this computer, running one command in a folder: a work its system opens where it lives
//! («Открыть в «Claude Code»», owner 19.12: `claude --resume <session>` in the session's folder). The window stays
//! after the command ends, with the person's shell.
//!
//! - macOS: a small `.command` file, opened the way a double click opens it (Terminal, or the terminal the person
//!   chose for such files). Nothing asks to control another app. The file removes itself when it starts.
//! - Windows: a new `cmd` window (`start`), kept open with `/k`.
//! - Linux: the first terminal there is: the system's choice (`x-terminal-emulator`), then GNOME's, KDE's, Xfce's,
//!   kitty, Alacritty, xterm.

use std::path::Path;

/// Runs `program args…` in `dir` (when given) in a new terminal window. Err: no terminal could be started.
pub async fn run_in_terminal(dir: Option<&str>, program: &Path, args: &[&str]) -> Result<(), String> {
    let line = shell_line(dir, program, args);
    if cfg!(target_os = "macos") {
        return mac(&line).await;
    }
    if cfg!(windows) {
        return windows(dir, program, args);
    }
    linux(&line)
}

/// Brings forward the app whose window or tab this process runs in (macOS). Not which tab: that would ask to control
/// the other app. False: no such app was found, or it did not open.
pub async fn bring_forward(pid: u32) -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let listed = tokio::process::Command::new("/bin/ps").args(["-axo", "pid=,ppid=,comm="]).output().await;
    let Ok(listed) = listed else { return false };
    let Some(app) = app_of(&String::from_utf8_lossy(&listed.stdout), pid) else { return false };
    let opened = tokio::process::Command::new("/usr/bin/open").arg("-a").arg(app).status().await;
    opened.is_ok_and(|status| status.success())
}

/// The app a process belongs to, by `ps`'s lines of `pid ppid path`: the farthest of its parents that lies in an
/// `.app`. The process itself does not count, it may be in a bundle of its own (Claude Code is).
fn app_of(processes: &str, pid: u32) -> Option<String> {
    let mut parents = std::collections::HashMap::new();
    for line in processes.lines() {
        let mut words = line.trim_start().splitn(2, char::is_whitespace);
        let Some(Ok(pid)) = words.next().map(str::parse::<u32>) else { continue };
        let mut rest = words.next().unwrap_or_default().trim_start().splitn(2, char::is_whitespace);
        let Some(Ok(parent)) = rest.next().map(str::parse::<u32>) else { continue };
        parents.insert(pid, (parent, rest.next().unwrap_or_default().trim()));
    }
    let (mut at, mut app) = (parents.get(&pid)?.0, None);
    // Each is taken out as it is passed: a list read while processes changed cannot lead in a circle.
    while let Some((parent, path)) = parents.remove(&at) {
        if let Some(end) = path.find(".app/Contents/") {
            app = Some(path[..end + ".app".len()].to_string());
        } else if path.rsplit('/').next().is_some_and(|name| name.starts_with("iTermServer")) {
            // iTerm keeps its shells under a server of its own, outside its bundle.
            app = Some("iTerm".into());
        }
        at = parent;
    }
    app
}

/// The command as a POSIX shell line: into the folder, then the program with its arguments, each quoted.
fn shell_line(dir: Option<&str>, program: &Path, args: &[&str]) -> String {
    let call = std::iter::once(quoted(&program.to_string_lossy()))
        .chain(args.iter().map(|arg| quoted(arg)))
        .collect::<Vec<_>>()
        .join(" ");
    match dir {
        Some(dir) => format!("cd {} && {call}", quoted(dir)),
        None => call,
    }
}

/// A word for a POSIX shell: as it is when it is plain, else in single quotes.
fn quoted(text: &str) -> String {
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+=:@".contains(c)) {
        return text.to_string();
    }
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The `.command` file's text: it removes itself, runs the line, then stays in the person's shell.
fn command_file(line: &str) -> String {
    format!("#!/bin/sh\nrm -f -- \"$0\"\n{line}\nexec \"${{SHELL:-/bin/zsh}}\" -l\n")
}

async fn mac(line: &str) -> Result<(), String> {
    let name = format!("duowave-{}.command", crate::utils::ids::random_hex(6));
    let file = std::env::temp_dir().join(name);
    std::fs::write(&file, command_file(line)).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700)).map_err(|error| error.to_string())?;
    }
    let status = tokio::process::Command::new("/usr/bin/open").arg(&file).status().await;
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => {
            let _ = std::fs::remove_file(&file);
            Err(format!("open: {status}"))
        }
        Err(error) => {
            let _ = std::fs::remove_file(&file);
            Err(error.to_string())
        }
    }
}

#[cfg(windows)]
fn windows(dir: Option<&str>, program: &Path, args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let mut call = format!("\"{}\"", program.display());
    for arg in args {
        call.push(' ');
        call.push_str(arg);
    }
    let inner = match dir {
        Some(dir) => format!("cd /d \"{dir}\" && {call}"),
        None => call,
    };
    std::process::Command::new("cmd")
        .raw_arg(format!("/c start \"\" cmd /k \"{inner}\""))
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(not(windows))]
fn windows(_dir: Option<&str>, _program: &Path, _args: &[&str]) -> Result<(), String> {
    Err("not Windows".into())
}

/// The terminals tried on Linux, each with the words before the command it runs.
const LINUX_TERMINALS: [(&str, &[&str]); 7] = [
    ("x-terminal-emulator", &["-e"]),
    ("gnome-terminal", &["--"]),
    ("konsole", &["-e"]),
    ("xfce4-terminal", &["-x"]),
    ("kitty", &[]),
    ("alacritty", &["-e"]),
    ("xterm", &["-e"]),
];

fn linux(line: &str) -> Result<(), String> {
    let script = format!("{line}; exec \"${{SHELL:-sh}}\"");
    for (terminal, before) in LINUX_TERMINALS {
        let started = std::process::Command::new(terminal).args(before).args(["sh", "-c", &script]).spawn();
        match started {
            Ok(_) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("{terminal}: {error}")),
        }
    }
    Err("none of x-terminal-emulator, gnome-terminal, konsole, xfce4-terminal, kitty, alacritty, xterm".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_goes_into_the_folder_and_quotes_what_needs_it() {
        let line = shell_line(Some("/Users/user/My Site"), Path::new("/opt/bin/claude"), &["--resume", "abc-123"]);
        assert_eq!(line, "cd '/Users/user/My Site' && /opt/bin/claude --resume abc-123");
        assert_eq!(shell_line(None, Path::new("claude"), &["--resume", "x"]), "claude --resume x");
        assert_eq!(quoted("it's"), r"'it'\''s'");
    }

    #[test]
    fn the_app_of_a_session_is_the_farthest_parent_in_a_bundle() {
        let processes = "    1     0 /sbin/launchd
  700     1 /Applications/Tabby.app/Contents/MacOS/Tabby
  701   700 /bin/zsh
  702   701 claude
  800     1 /Applications/My Terminal.app/Contents/MacOS/My Terminal
  801   800 /Applications/My Terminal.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper
  802   801 /Library/claude.app/Contents/MacOS/claude
  900     1 /Library/Application Support/iTerm2/iTermServer-3.6.1
  901   900 /bin/zsh
  902   901 claude
  950     1 tmux
  951   950 /Library/claude.app/Contents/MacOS/claude
";
        let app = |pid| app_of(processes, pid);
        assert_eq!(app(702).as_deref(), Some("/Applications/Tabby.app"));
        assert_eq!(app(802).as_deref(), Some("/Applications/My Terminal.app"));
        assert_eq!(app(902).as_deref(), Some("iTerm"));
        assert_eq!(app(951), None, "in tmux no app is its parent, and its own bundle is not its window");
        assert_eq!(app(5), None, "gone");
        assert_eq!(app_of("7 8 a\n8 7 b\n", 7), None, "no circle");
    }

    #[test]
    fn the_command_file_removes_itself_and_stays_open() {
        let text = command_file("cd /w && claude --resume a");
        assert!(text.starts_with("#!/bin/sh\nrm -f -- \"$0\"\n"));
        assert!(text.contains("\ncd /w && claude --resume a\n"));
        assert!(text.ends_with("exec \"${SHELL:-/bin/zsh}\" -l\n"));
    }
}
