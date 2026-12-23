//! The files of a model on the disk (docs/plans/touch.md, «Установка»): which ones, from where and with which hashes is
//! its description's (catalog.rs). Only these files are fetched, from the pinned revision; a file whose bytes do not
//! match is thrown away and fetched again from the start.
//!
//! The files lie in the model's own folder (`touch/models/<id>`, `home` here) as Hugging Face's own cache lays them out
//! (`hub/models--<owner>--<name>/refs/main`, `snapshots/<revision>/…`): the model's server asks the hub library for the
//! model by its name, and with `HF_HUB_CACHE` set to that `hub` and `HF_HUB_OFFLINE=1` the library finds it here and
//! never goes online.
//!
//! A newer revision mostly changes a small file or two, and Dexter-1's weights are 4.4 GB: an update takes what is the
//! same from the older revision's folder ([`take_over`]) and fetches the rest.

use std::path::{Path, PathBuf};

use super::catalog::{ModelFile, Weights};

/// Where a file is fetched from: the pinned revision, never `main`.
pub fn url_of(weights: &Weights, file: &ModelFile) -> String {
    weights.address.replace("{revision}", weights.revision).replace("{path}", file.path)
}

/// The hub library's cache folder of the model (`HF_HUB_CACHE` of its server).
pub fn hub_dir(home: &Path) -> PathBuf {
    home.join("hub")
}

/// The repository's folder in the hub library's cache.
fn repo_dir(home: &Path, weights: &Weights) -> PathBuf {
    hub_dir(home).join(format!("models--{}", weights.repo.replace('/', "--")))
}

/// The folder of the revisions, one folder each.
pub fn snapshots_dir(home: &Path, weights: &Weights) -> PathBuf {
    repo_dir(home, weights).join("snapshots")
}

/// The pinned revision's own folder, where the files lie.
pub fn snapshot_dir(home: &Path, weights: &Weights) -> PathBuf {
    snapshots_dir(home, weights).join(weights.revision)
}

/// The file that tells the hub library which revision `main` is here.
pub fn main_ref(home: &Path, weights: &Weights) -> PathBuf {
    repo_dir(home, weights).join("refs").join("main")
}

/// A file's place on disk.
pub fn place_of(home: &Path, weights: &Weights, file: &ModelFile) -> PathBuf {
    snapshot_dir(home, weights).join(file.path)
}

/// Whether the file at `place` has the size this one must have.
fn whole(place: &Path, file: &ModelFile) -> bool {
    std::fs::metadata(place).is_ok_and(|meta| meta.is_file() && meta.len() == file.size)
}

/// Whether every file is in place with its size, and the revision is named: what «готово» means on disk. The hashes
/// are checked when a file is fetched, not on every look.
pub fn complete(home: &Path, weights: &Weights) -> bool {
    let named = std::fs::read_to_string(main_ref(home, weights)).is_ok_and(|text| text.trim() == weights.revision);
    named && weights.files.iter().all(|file| whole(&place_of(home, weights, file), file))
}

/// The same file in the folder of a revision pinned before, when it is whole there.
fn older_place(home: &Path, weights: &Weights, file: &ModelFile) -> Option<PathBuf> {
    weights
        .older
        .iter()
        .filter(|(_, changed)| !changed.contains(&file.path))
        .map(|(revision, _)| snapshots_dir(home, weights).join(revision).join(file.path))
        .find(|place| whole(place, file))
}

/// Takes a file over from an older revision's folder: a second name (a hard link) for the bytes that are there, as a
/// download that waits only for its check (`<file>.part`). The downloader then checks its SHA-256 and gives it its own
/// name, or throws this name away and fetches the file; the older revision's file is never written to. A download
/// already begun goes on as it is: it began because the older file could not be taken. True: every byte is here and only
/// the check is left; false: the file is fetched as any other, or is in place already.
pub fn take_over(home: &Path, weights: &Weights, file: &ModelFile) -> bool {
    let place = place_of(home, weights, file);
    let part = part_of(&place);
    if whole(&place, file) {
        return false;
    }
    if part.exists() {
        return whole(&part, file);
    }
    let Some(older) = older_place(home, weights, file) else { return false };
    let folder = part.parent().map_or(Ok(()), std::fs::create_dir_all);
    match folder.and_then(|()| std::fs::hard_link(&older, &part)) {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(target: "touch", "«{}» is fetched again, not taken over: {error}", file.path);
            false
        }
    }
}

/// The bytes that need not come down: whole files, the started parts of others (`<file>.part`), and the files
/// [`take_over`] would take from an older revision.
pub fn bytes_on_disk(home: &Path, weights: &Weights) -> u64 {
    let size = |place: &Path| std::fs::metadata(place).ok().map(|meta| meta.len());
    weights
        .files
        .iter()
        .map(|file| {
            let place = place_of(home, weights, file);
            let here = size(&place).max(size(&part_of(&place)));
            let older = || older_place(home, weights, file).map(|_| file.size);
            here.or_else(older).unwrap_or(0).min(file.size)
        })
        .sum()
}

/// The started download of a file, beside it.
pub fn part_of(place: &Path) -> PathBuf {
    let mut name = place.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(".part");
    place.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::catalog::DEXTER_1;

    const WEIGHTS: &Weights = &DEXTER_1.weights;

    #[test]
    fn a_file_is_fetched_from_the_pinned_revision() {
        let revision = WEIGHTS.revision;
        assert_eq!(
            url_of(WEIGHTS, file("pretrained_model/model.safetensors")),
            format!("https://huggingface.co/SteelmanLabs/Dexter-1-0.8B/resolve/{revision}/pretrained_model/model.safetensors")
        );
    }

    #[test]
    fn the_folder_is_laid_out_as_the_hub_library_reads_it() {
        let home = Path::new("/tmp/touch/models/dexter-1");
        let repo = home.join("hub/models--SteelmanLabs--Dexter-1-0.8B");
        assert_eq!(snapshot_dir(home, WEIGHTS), repo.join("snapshots").join(WEIGHTS.revision));
        assert_eq!(main_ref(home, WEIGHTS), repo.join("refs/main"));
    }

    #[test]
    fn a_folder_with_every_file_and_the_revision_is_complete() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!complete(dir.path(), WEIGHTS));
        for file in WEIGHTS.files {
            let place = place_of(dir.path(), WEIGHTS, file);
            std::fs::create_dir_all(place.parent().unwrap()).unwrap();
            let handle = std::fs::File::create(&place).unwrap();
            handle.set_len(file.size).unwrap();
        }
        assert!(!complete(dir.path(), WEIGHTS), "the revision is not named yet");
        std::fs::create_dir_all(main_ref(dir.path(), WEIGHTS).parent().unwrap()).unwrap();
        std::fs::write(main_ref(dir.path(), WEIGHTS), WEIGHTS.revision).unwrap();
        assert!(complete(dir.path(), WEIGHTS));
        assert_eq!(bytes_on_disk(dir.path(), WEIGHTS), WEIGHTS.bytes());
    }

    fn file(path: &str) -> &'static ModelFile {
        WEIGHTS.files.iter().find(|file| file.path == path).unwrap()
    }

    /// `bytes` as the file of the revision pinned before today's.
    fn older(home: &Path, path: &str, bytes: &[u8]) -> PathBuf {
        let place = snapshots_dir(home, WEIGHTS).join(WEIGHTS.older[0].0).join(path);
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        std::fs::write(&place, bytes).unwrap();
        place
    }

    #[test]
    fn an_update_fetches_only_the_files_the_new_revision_changed() {
        let dir = tempfile::tempdir().unwrap();
        for file in WEIGHTS.files {
            let place = older(dir.path(), file.path, b"");
            std::fs::File::options().write(true).open(place).unwrap().set_len(file.size).unwrap();
        }
        let settings = file("model_settings.json");
        let but_the_settings = WEIGHTS.bytes() - settings.size;
        assert_eq!(bytes_on_disk(dir.path(), WEIGHTS), but_the_settings, "the weights are here already");
        assert!(!take_over(dir.path(), WEIGHTS, settings), "today's settings are other ones");
        assert!(take_over(dir.path(), WEIGHTS, file("pretrained_model/model.safetensors")));
        assert_eq!(bytes_on_disk(dir.path(), WEIGHTS), but_the_settings);
        assert!(!complete(dir.path(), WEIGHTS));
    }

    #[tokio::test(start_paused = true)]
    async fn a_file_taken_over_is_checked_and_the_older_one_is_left_as_it_was() {
        use crate::speech::asr::local::download::{fetch, DownloadError, Expected};
        let fetched = |home: PathBuf| async move {
            let config = file("config.json");
            let expected = Expected { size: config.size, sha256: config.sha256 };
            let (cancel, place) = (tokio_util::sync::CancellationToken::new(), place_of(&home, WEIGHTS, config));
            // No address: whatever is not on the disk does not come.
            fetch(&crate::utils::http::client(), &["http://127.0.0.1:1/".into()], &place, expected, &|_, _| {}, &cancel)
                .await
        };
        let config = b"{\"name\": \"dexter-1-0.8b\"}\n";
        let dir = tempfile::tempdir().unwrap();
        let before = older(dir.path(), "config.json", config);
        let take = |home: &Path| take_over(home, WEIGHTS, file("config.json"));
        let place = |home: &Path| place_of(home, WEIGHTS, file("config.json"));
        assert!(take(dir.path()));
        assert!(take(dir.path()), "a stop before the check: only the check is left");
        assert_eq!(fetched(dir.path().to_path_buf()).await, Ok(()));
        assert_eq!(std::fs::read(place(dir.path())).unwrap(), config);
        assert!(!take(dir.path()), "in place already");
        std::fs::remove_file(&before).unwrap();
        assert_eq!(std::fs::read(place(dir.path())).unwrap(), config);

        let dir = tempfile::tempdir().unwrap();
        let spoiled = older(dir.path(), "config.json", &[b'x'; 26]);
        assert!(take(dir.path()));
        assert!(matches!(fetched(dir.path().to_path_buf()).await, Err(DownloadError::GaveUp(_))));
        assert!(!place(dir.path()).exists(), "other bytes are never taken for the file");
        assert_eq!(std::fs::read(&spoiled).unwrap(), [b'x'; 26]);
        // Its download, stopped halfway: the next try goes on with it and does not take the spoiled file again.
        let part = part_of(&place(dir.path()));
        std::fs::write(&part, &config[..10]).unwrap();
        assert_eq!(bytes_on_disk(dir.path(), WEIGHTS), 10, "the rest of it is still to come");
        assert!(!take(dir.path()));
        assert_eq!(std::fs::read(&part).unwrap(), config[..10]);
    }
}
