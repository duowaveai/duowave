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

/// This Mac's processor as the files name it.
pub fn this_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x86_64"
    }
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
pub fn file_name(kind: &BoxKind, arch: &str) -> String {
    format!("duowave-agent-box{}-{}-{arch}.tar", infix(kind), kind.number)
}

/// Where the file is downloaded from.
pub fn url(kind: &BoxKind, file: &BoxFile) -> String {
    format!("{RELEASES}/{}/{}", tag(kind), file_name(kind, file.arch))
}

#[cfg(test)]
mod tests {
    use super::super::boxes::{HERMES, LIGHT};
    use super::*;

    #[test]
    fn names_each_boxs_release_file() {
        let file = BoxFile { arch: "aarch64", size: 1, sha256: "00" };
        let n = HERMES.number;
        assert_eq!(url(&HERMES, &file), format!("{RELEASES}/agent-box-{n}/duowave-agent-box-{n}-aarch64.tar"));
        let n = LIGHT.number;
        assert_eq!(
            url(&LIGHT, &file),
            format!("{RELEASES}/agent-box-light-{n}/duowave-agent-box-light-{n}-aarch64.tar")
        );
        assert!(["aarch64", "x86_64"].contains(&this_arch()));
    }
}
