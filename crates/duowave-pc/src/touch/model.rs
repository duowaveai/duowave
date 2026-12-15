//! The model «Управление экраном» downloads (docs/plans/touch.md, «Установка»): Dexter-1 0.8B of Steelman Labs,
//! Apache-2.0, at a pinned revision, each file with its size and SHA-256. Only these files are fetched, and only from
//! Hugging Face; a file whose bytes do not match is thrown away and fetched again from the start.
//!
//! The files are laid out as Hugging Face's own cache lays them out (`models--<owner>--<name>/refs/main`,
//! `snapshots/<revision>/…`): the Dexter server asks the hub library for the model by its name, and with
//! `HF_HUB_CACHE` set to this folder and `HF_HUB_OFFLINE=1` the library finds it here and never goes online.

use std::path::{Path, PathBuf};

/// The model's repository on Hugging Face.
pub const REPO: &str = "SteelmanLabs/Dexter-1-0.8B";
/// The revision the files below were taken from (15.12.2026).
pub const REVISION: &str = "145b45ae6225c1623f0da38c93705b7cb0a6a4c6";
/// The repository's folder in the hub library's cache.
const CACHE_FOLDER: &str = "models--SteelmanLabs--Dexter-1-0.8B";

/// One file of the model: its path in the repository, its size in bytes and its SHA-256.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFile {
    pub path: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// Every file the server reads, and the license that comes with the weights.
pub const FILES: &[ModelFile] = &[
    ModelFile {
        path: "LICENSE",
        size: 11358,
        sha256: "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
    },
    ModelFile {
        path: "config.json",
        size: 26,
        sha256: "8adea425017f5883b9a8ea1471edf623332891faf003e018a4356bdaed88d53f",
    },
    ModelFile {
        path: "model_settings.json",
        size: 308,
        sha256: "a8abcd35b70e40b2e25e99161fe21b9371439e6bf3884f3da1583630d0384d09",
    },
    ModelFile {
        path: "pretrained_model/config.json",
        size: 883,
        sha256: "95caed4e8ce6f4f0ffd008975ebe009c558ef317a85d4a817bb670e5d35fa63e",
    },
    ModelFile {
        path: "pretrained_model/model.safetensors",
        size: 4_433_456_944,
        sha256: "55ba0e092d13f1369c4c2966d5d9c35be05011b38d0451a3bd19b5839fa13639",
    },
    ModelFile {
        path: "pretrained_model/policy_preprocessor_step_5_normalizer_processor.safetensors",
        size: 368,
        sha256: "3f72decee9d0bb0ae2d22153de5542b74efdc28b8c1eadd04c51876bf231101c",
    },
    ModelFile {
        path: "processor/chat_template.jinja",
        size: 7755,
        sha256: "273d8e0e683b885071fb17e08d71e5f2a5ddfb5309756181681de4f5a1822d80",
    },
    ModelFile {
        path: "processor/config.json",
        size: 2584,
        sha256: "84670ee6ab7185bc4b4fe7a65a9d4fc86ea7196ec994b26fc6102b19887cca93",
    },
    ModelFile {
        path: "processor/merges.txt",
        size: 3_353_259,
        sha256: "a9d356d7bdf1ef4949e3e748e95b8e10ad9d4e2e838eddc38a0a7b6b94d1db8d",
    },
    ModelFile {
        path: "processor/preprocessor_config.json",
        size: 390,
        sha256: "27225450ac9c6529872ee1924fcb0962ff5634834f817040f444118116f4e516",
    },
    ModelFile {
        path: "processor/tokenizer.json",
        size: 12_807_982,
        sha256: "5f9e4d4901a92b997e463c1f46055088b6cca5ca61a6522d1b9f64c4bb81cb42",
    },
    ModelFile {
        path: "processor/tokenizer_config.json",
        size: 16709,
        sha256: "49e2b6e395f959f077f1e992b338919c0d4a9732fc6e613995e06557f843500c",
    },
    ModelFile {
        path: "processor/video_preprocessor_config.json",
        size: 385,
        sha256: "7768af27c1fafa9cc9011c1dc20067e03f8915e03b63504550e11d5066986d13",
    },
    ModelFile {
        path: "processor/vocab.json",
        size: 6_722_759,
        sha256: "ce99b4cb2983d118806ce0a8b777a35b093e2000a503ebde25853284c9dfa003",
    },
];

/// All the model's bytes: what the page says before «Скачать».
pub fn total_bytes() -> u64 {
    FILES.iter().map(|file| file.size).sum()
}

/// Where a file is fetched from: the pinned revision, never `main`.
pub fn url_of(file: &ModelFile) -> String {
    format!("https://huggingface.co/{REPO}/resolve/{REVISION}/{}", file.path)
}

/// The hub library's cache folder of «Управление экраном» (`HF_HUB_CACHE` of the server): `<touch>/hub`.
pub fn hub_dir(touch_dir: &Path) -> PathBuf {
    touch_dir.join("hub")
}

/// The pinned revision's own folder, where the files lie.
pub fn snapshot_dir(touch_dir: &Path) -> PathBuf {
    hub_dir(touch_dir).join(CACHE_FOLDER).join("snapshots").join(REVISION)
}

/// The file that tells the hub library which revision `main` is here.
pub fn main_ref(touch_dir: &Path) -> PathBuf {
    hub_dir(touch_dir).join(CACHE_FOLDER).join("refs").join("main")
}

/// A file's place on disk.
pub fn place_of(touch_dir: &Path, file: &ModelFile) -> PathBuf {
    snapshot_dir(touch_dir).join(file.path)
}

/// Whether every file is in place with its size, and the revision is named: what «готово» means on disk. The hashes
/// are checked when a file is fetched, not on every look.
pub fn complete(touch_dir: &Path) -> bool {
    let named = std::fs::read_to_string(main_ref(touch_dir)).is_ok_and(|text| text.trim() == REVISION);
    named
        && FILES
            .iter()
            .all(|file| std::fs::metadata(place_of(touch_dir, file)).is_ok_and(|meta| meta.len() == file.size))
}

/// The bytes already on disk: whole files and the started parts of the others (`<file>.part`).
pub fn bytes_on_disk(touch_dir: &Path) -> u64 {
    FILES
        .iter()
        .map(|file| {
            let place = place_of(touch_dir, file);
            let whole = std::fs::metadata(&place).map(|meta| meta.len()).unwrap_or(0);
            let part = std::fs::metadata(part_of(&place)).map(|meta| meta.len()).unwrap_or(0);
            whole.max(part).min(file.size)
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

    #[test]
    fn the_files_add_up_to_the_weights_and_the_small_files() {
        assert_eq!(total_bytes(), 4_456_381_710);
        assert!(FILES.iter().all(|file| file.sha256.len() == 64 && file.sha256.chars().all(|c| c.is_ascii_hexdigit())));
        let mut paths: Vec<&str> = FILES.iter().map(|file| file.path).collect();
        paths.dedup();
        assert_eq!(paths.len(), FILES.len());
    }

    #[test]
    fn a_file_is_fetched_from_the_pinned_revision() {
        let weights = FILES.iter().find(|file| file.path.ends_with("model.safetensors")).unwrap();
        assert_eq!(
            url_of(weights),
            format!("https://huggingface.co/SteelmanLabs/Dexter-1-0.8B/resolve/{REVISION}/pretrained_model/model.safetensors")
        );
    }

    #[test]
    fn the_folder_is_laid_out_as_the_hub_library_reads_it() {
        let touch = Path::new("/tmp/touch");
        assert_eq!(
            snapshot_dir(touch),
            Path::new("/tmp/touch/hub/models--SteelmanLabs--Dexter-1-0.8B/snapshots").join(REVISION)
        );
        assert_eq!(main_ref(touch), Path::new("/tmp/touch/hub/models--SteelmanLabs--Dexter-1-0.8B/refs/main"));
    }

    #[test]
    fn a_folder_with_every_file_and_the_revision_is_complete() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!complete(dir.path()));
        for file in FILES {
            let place = place_of(dir.path(), file);
            std::fs::create_dir_all(place.parent().unwrap()).unwrap();
            let handle = std::fs::File::create(&place).unwrap();
            handle.set_len(file.size).unwrap();
        }
        assert!(!complete(dir.path()), "the revision is not named yet");
        std::fs::create_dir_all(main_ref(dir.path()).parent().unwrap()).unwrap();
        std::fs::write(main_ref(dir.path()), REVISION).unwrap();
        assert!(complete(dir.path()));
        assert_eq!(bytes_on_disk(dir.path()), total_bytes());
    }
}
