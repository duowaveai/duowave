//! A file that a connection's program on this computer made and named in its answer (`file://…`,
//! docs/plans/show-in-chat.md, stage 2). A program names any path it likes, so only what this very call can have made is
//! taken: a plain file, written since the call began, of a kind that is shown, every link followed first.

use std::path::PathBuf;

use reqwest::Url;

use crate::talk::given::Limits;

/// A disk that keeps whole seconds writes a time a little before the call's.
const SLACK_MS: u64 = 2_000;

/// The place of the file the address names; none when it is not to be taken.
pub fn of(address: &str, since: u64) -> Option<PathBuf> {
    let url = Url::parse(address).ok().filter(|url| url.scheme() == "file")?;
    let place = std::fs::canonicalize(url.to_file_path().ok()?).ok()?;
    let meta = std::fs::symlink_metadata(&place).ok()?;
    let written = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64;
    let hidden = place.components().any(|part| part.as_os_str().to_string_lossy().starts_with('.'));
    let fits = meta.is_file() && meta.len() > 0 && meta.len() <= Limits::COMPUTER.each;
    (fits && !hidden && written + SLACK_MS >= since).then_some(place)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::time::now_ms;

    #[test]
    fn only_what_the_call_made_is_taken() {
        // Its own folder of a plain name: the test's temporary one begins with a dot.
        let dir = tempfile::Builder::new().prefix("made").tempdir().unwrap();
        let place = dir.path().join("scene.png");
        std::fs::write(&place, b"x").unwrap();
        let address = Url::from_file_path(&place).unwrap().to_string();
        assert_eq!(of(&address, now_ms()), std::fs::canonicalize(&place).ok());
        assert_eq!(of(&address, now_ms() + 60_000), None, "written before the call");
        assert_eq!(of("https://x.example/scene.png", 0), None);
        assert_eq!(of(Url::from_file_path(dir.path()).unwrap().as_ref(), 0), None, "a folder");
        let secret = dir.path().join(".ssh");
        std::fs::create_dir(&secret).unwrap();
        std::fs::write(secret.join("id"), b"key").unwrap();
        #[cfg(unix)]
        {
            let link = dir.path().join("photo.png");
            std::os::unix::fs::symlink(secret.join("id"), &link).unwrap();
            assert_eq!(of(Url::from_file_path(&link).unwrap().as_ref(), 0), None, "a link to a hidden file");
        }
    }
}
