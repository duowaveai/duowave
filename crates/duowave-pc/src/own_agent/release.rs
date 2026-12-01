//! Which machine this build of DuoWave runs (agent-box/README.md): its number, Hermes's version inside it, and each
//! processor's file with its size and sha256. The file comes from the release `agent-box-<number>`; a file that does
//! not match is deleted, never started.

/// The machine's own number (agent-box/VERSION).
pub const BOX_VERSION: &str = "1";
/// Hermes inside it (agent-box/Dockerfile, `HERMES_VERSION`).
pub const HERMES_VERSION: &str = "0.23.5";
/// Where the releases are: the tag's files are under `<RELEASES>/agent-box-<number>/`.
pub const RELEASES: &str = "https://github.com/duowaveai/duowave/releases/download";

/// One processor's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoxFile {
    /// `aarch64` or `x86_64`.
    pub arch: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// The files of `agent-box-<BOX_VERSION>`, once the release is built (agent-box/README.md, «Release»). Until then
/// a machine comes only from a file named by AGENT_BOX_FILE.
pub const FILES: &[BoxFile] = &[];

/// This Mac's processor as the files name it.
pub fn this_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x86_64"
    }
}

/// The file for this Mac, when the release has one.
pub fn file_here() -> Option<&'static BoxFile> {
    FILES.iter().find(|file| file.arch == this_arch())
}

/// The file's name in the release.
pub fn file_name(arch: &str) -> String {
    format!("duowave-agent-box-{BOX_VERSION}-{arch}.tar")
}

/// Where the file is downloaded from.
pub fn url(file: &BoxFile) -> String {
    format!("{RELEASES}/agent-box-{BOX_VERSION}/{}", file_name(file.arch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_release_file() {
        let file = BoxFile { arch: "aarch64", size: 1, sha256: "00" };
        assert_eq!(
            url(&file),
            format!("{RELEASES}/agent-box-{BOX_VERSION}/duowave-agent-box-{BOX_VERSION}-aarch64.tar")
        );
        assert!(["aarch64", "x86_64"].contains(&this_arch()));
    }
}
