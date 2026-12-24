//! Where a box's files come from (agent-box/README.md): the release of its tag, `agent-box-<number>` for Hermes's box
//! and `agent-box-<box>-<number>` for any other (boxes.rs names each box's number and files). A file that does not match
//! its size and sha256 is deleted, never started.

use super::boxes::BoxKind;

/// Where the releases are: a tag's files are under `<RELEASES>/<tag>/`.
pub const RELEASES: &str = "https://github.com/duowaveai/duowave/releases/download";

/// One processor's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoxFile {
    /// `aarch64` or `x86_64`.
    pub arch: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// Which form of a box a machine takes. Both are of the same root and the same number (agent-box/build.sh).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// Our kernel and a disk: a machine of our own.
    Disk,
    /// A container image: a machine another system keeps (a WSL container session).
    Image,
}

/// The computer's processor as the files name it. On Windows it is asked of the system: the app for x64 runs on a
/// computer with an ARM processor too.
pub fn this_arch() -> &'static str {
    #[cfg(windows)]
    if on_arm_windows() {
        return "aarch64";
    }
    if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x86_64"
    }
}

#[cfg(windows)]
fn on_arm_windows() -> bool {
    use windows_sys::Win32::System::SystemInformation::{IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_ARM64};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
    let (mut process, mut native): (IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE) = (0, 0);
    // SAFETY: this process's own handle, and two numbers to write to.
    let answered = unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, &mut native) };
    answered != 0 && native == IMAGE_FILE_MACHINE_ARM64
}

/// The box's name in its tag and its files: none for Hermes's (the first box's names stay), `-<box>` for any other.
fn infix(kind: &BoxKind) -> String {
    if kind.id == super::boxes::HERMES.id {
        String::new()
    } else {
        format!("-{}", kind.id)
    }
}

/// The release's tag of the box's number.
pub fn tag(kind: &BoxKind) -> String {
    format!("agent-box{}-{}", infix(kind), kind.number)
}

/// The file's name in the release (agent-box/build.sh).
pub fn file_name(kind: &BoxKind, form: Form, arch: &str) -> String {
    let form = match form {
        Form::Disk => "",
        Form::Image => "-image",
    };
    format!("duowave-agent-box{}-{}-{arch}{form}.tar", infix(kind), kind.number)
}

/// Where the file is downloaded from.
pub fn url(kind: &BoxKind, form: Form, file: &BoxFile) -> String {
    format!("{RELEASES}/{}/{}", tag(kind), file_name(kind, form, file.arch))
}

#[cfg(test)]
mod tests {
    use super::super::boxes::{HERMES, LIGHT};
    use super::*;

    #[test]
    fn names_each_boxs_release_file() {
        let file = BoxFile { arch: "aarch64", size: 1, sha256: "00" };
        let n = HERMES.number;
        assert_eq!(
            url(&HERMES, Form::Disk, &file),
            format!("{RELEASES}/agent-box-{n}/duowave-agent-box-{n}-aarch64.tar")
        );
        assert_eq!(
            url(&HERMES, Form::Image, &file),
            format!("{RELEASES}/agent-box-{n}/duowave-agent-box-{n}-aarch64-image.tar")
        );
        let n = LIGHT.number;
        assert_eq!(
            url(&LIGHT, Form::Disk, &file),
            format!("{RELEASES}/agent-box-light-{n}/duowave-agent-box-light-{n}-aarch64.tar")
        );
        assert!(["aarch64", "x86_64"].contains(&this_arch()));
    }
}
