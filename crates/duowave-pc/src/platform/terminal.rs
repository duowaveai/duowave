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
    fn the_command_file_removes_itself_and_stays_open() {
        let text = command_file("cd /w && claude --resume a");
        assert!(text.starts_with("#!/bin/sh\nrm -f -- \"$0\"\n"));
        assert!(text.contains("\ncd /w && claude --resume a\n"));
        assert!(text.ends_with("exec \"${SHELL:-/bin/zsh}\" -l\n"));
    }
}
