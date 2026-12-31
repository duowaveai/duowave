//! A store of ready phrases in the household's own voice (docs/plans/audio-interface.md, «Готовые фразы своим
//! голосом»): the language pack's constant phrases («Делаю.», «Добавлю.», «На столе.», «Открыто в пульте.»…) and a
//! work's «…: готово.» are synthesized ahead — in the background, when the voice is chosen and at the start — so the
//! first sound of the layer's line comes at once instead of after the voice server's seconds. Only our own voice:
//! Alice's answers in a third of a second anyway.
//!
//! On disk, the key is the voice and the text. A computer keeps both kinds of sound — Ogg/Opus for a station, WAV for its
//! own speakers — in at most 20 MB. A hub on the speaker keeps Ogg/Opus alone, in at most 4: its disk is 31 MB, a WAV
//! takes six times the room, and only a phone asks for one, which the Ogg gives (own_speech.rs, `synthesize_wav`). The
//! phrases used least lately go first. A phrase made another way than now (`MADE`) is not read and goes with the next one
//! kept: it would sound unlike the rest of the talk.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use bytes::Bytes;
use sha2::{Digest, Sha256};

/// The store at most this big: on a computer, and on the speaker itself.
const LIMIT_BYTES: u64 = 20 * 1024 * 1024;
const STATION_LIMIT_BYTES: u64 = 4 * 1024 * 1024;

/// How the kept phrases are made, in their files' names: another mark when the same words of the same voice come out
/// sounding otherwise, so that they are all made again. `even` — every voice at one loudness (audio/even.rs).
const MADE: &str = "even";

/// What kind of sound a phrase is kept as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    /// Ogg/Opus, as a station plays it.
    Opus,
    /// WAV, as a computer's speakers do.
    Wav,
}

impl Sound {
    const ALL: [Sound; 2] = [Sound::Opus, Sound::Wav];

    fn extension(self) -> &'static str {
        match self {
            Sound::Opus => "ogg",
            Sound::Wav => "wav",
        }
    }
}

pub struct PhraseCache {
    dir: PathBuf,
    kinds: &'static [Sound],
    limit: u64,
    /// The texts kept ahead for each voice: a phrase that begins with one of them starts with its sound.
    known: Mutex<BTreeSet<(String, String)>>,
}

/// The stem a phrase is recognized by at the start of a longer one: «Делаю.» → «Делаю».
fn stem(text: &str) -> &str {
    text.trim().trim_end_matches(['.', '!', '?', '…']).trim_end()
}

impl PhraseCache {
    pub fn new(dir: PathBuf) -> PhraseCache {
        if cfg!(feature = "station") {
            PhraseCache::on_a_station(dir)
        } else {
            PhraseCache::with(dir, &Sound::ALL, LIMIT_BYTES)
        }
    }

    /// The store of a hub on the speaker; what an earlier version kept there beyond it goes now.
    pub(super) fn on_a_station(dir: PathBuf) -> PhraseCache {
        let cache = PhraseCache::with(dir, &[Sound::Opus], STATION_LIMIT_BYTES);
        cache.evict();
        cache
    }

    pub(super) fn with(dir: PathBuf, kinds: &'static [Sound], limit: u64) -> PhraseCache {
        PhraseCache { dir, kinds, limit, known: Mutex::new(BTreeSet::new()) }
    }

    /// Whether this kind of sound is kept here at all.
    pub fn keeps(&self, sound: Sound) -> bool {
        self.kinds.contains(&sound)
    }

    fn path(&self, voice: &str, sound: Sound, text: &str) -> PathBuf {
        let mut hash = Sha256::new();
        hash.update(voice.as_bytes());
        hash.update([0]);
        hash.update(text.trim().as_bytes());
        self.dir.join(format!("{}-{MADE}.{}", hex::encode(hash.finalize()), sound.extension()))
    }

    /// The phrase's sound, kept for this voice; reading it makes it the newest.
    pub fn get(&self, voice: &str, sound: Sound, text: &str) -> Option<Bytes> {
        let path = self.path(voice, sound, text);
        let bytes = std::fs::read(&path).ok()?;
        let _ = filetime_now(&path);
        Some(Bytes::from(bytes))
    }

    /// Keeps a phrase's sound for this voice; the oldest go while the store is over its size.
    pub fn put(&self, voice: &str, sound: Sound, text: &str, bytes: &[u8]) {
        if bytes.is_empty() || std::fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let path = self.path(voice, sound, text);
        if let Err(error) = std::fs::write(&path, bytes) {
            tracing::warn!(target: "tts", "a ready phrase is not kept: {error}");
            return;
        }
        self.known
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert((voice.to_string(), text.trim().to_string()));
        self.evict();
    }

    /// A phrase this voice keeps already (from before a restart): a longer one may begin with it.
    pub fn note(&self, voice: &str, text: &str) {
        self.known
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert((voice.to_string(), text.trim().to_string()));
    }

    /// Whether this voice keeps the phrase, in every kind of sound kept here.
    pub fn has(&self, voice: &str, text: &str) -> bool {
        self.kinds.iter().all(|sound| self.path(voice, *sound, text).is_file())
    }

    /// A phrase that begins with a kept one: its sound and what is left to synthesize («Делаю: испанские слова дня.» →
    /// «Делаю.» kept, «испанские слова дня.» left). The longest kept one wins; the whole phrase kept leaves nothing.
    pub fn head(&self, voice: &str, sound: Sound, text: &str) -> Option<(Bytes, String)> {
        let text = text.trim();
        let known: Vec<String> = self
            .known
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .filter(|(whose, _)| whose == voice)
            .map(|(_, known)| known.clone())
            .collect();
        let mut best: Option<(String, String)> = None;
        for known in known {
            let rest = if text == known {
                String::new()
            } else {
                let stem = stem(&known);
                let Some(after) = text.strip_prefix(stem) else { continue };
                // Only at a word's end: «Делаю:» and «Делаю.» begin with «Делаю», «Делаюсь» does not.
                if !after.starts_with([':', '.', ',', ' ', '!', '?']) {
                    continue;
                }
                after.trim_start_matches([':', '.', ',', '!', '?']).trim_start().to_string()
            };
            if best.as_ref().is_none_or(|(kept, _)| known.len() > kept.len()) {
                best = Some((known, rest));
            }
        }
        let (known, rest) = best?;
        Some((self.get(voice, sound, &known)?, rest))
    }

    /// The store kept under its size: the phrases made another way and a kind of sound not kept here go, then the files
    /// read or written longest ago.
    fn evict(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return };
        let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let meta = entry.metadata().ok()?;
                meta.is_file().then(|| (meta.modified().unwrap_or(std::time::UNIX_EPOCH), meta.len(), entry.path()))
            })
            .collect();
        let unkept = |path: &Path| {
            Sound::ALL
                .iter()
                .any(|sound| !self.keeps(*sound) && path.extension().is_some_and(|it| it == sound.extension()))
        };
        let made_now = |path: &Path| {
            path.file_stem().and_then(|stem| stem.to_str()).is_some_and(|stem| stem.ends_with(&format!("-{MADE}")))
        };
        files.retain(|(_, _, path)| (made_now(path) && !unkept(path)) || std::fs::remove_file(path).is_err());
        let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
        files.sort();
        for (_, size, path) in files {
            if total <= self.limit {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(size);
            }
        }
    }
}

/// A file read now counts as new: its time set to now.
fn filetime_now(path: &Path) -> std::io::Result<()> {
    let file = std::fs::OpenOptions::new().append(true).open(path)?;
    file.set_modified(std::time::SystemTime::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A speaker's disk is 31 MB: the WAVs an earlier version left there go at the start, the Oggs stay.
    #[test]
    fn a_hub_on_the_speaker_keeps_ogg_alone_and_lets_go_of_the_wavs_kept_before() {
        let dir = tempfile::tempdir().unwrap();
        let before = PhraseCache::with(dir.path().to_path_buf(), &Sound::ALL, LIMIT_BYTES);
        before.put("v", Sound::Opus, "Делаю.", b"ogg");
        before.put("v", Sound::Wav, "Делаю.", b"wav");
        let cache = PhraseCache::on_a_station(dir.path().to_path_buf());
        assert!(cache.keeps(Sound::Opus) && !cache.keeps(Sound::Wav));
        assert_eq!(cache.get("v", Sound::Wav, "Делаю."), None);
        assert_eq!(cache.get("v", Sound::Opus, "Делаю.").as_deref(), Some(&b"ogg"[..]));
        assert!(cache.has("v", "Делаю."), "nothing to make again");
    }

    #[test]
    fn keeps_a_voices_phrases_apart_by_voice_and_sound_and_starts_a_longer_one_with_a_kept_one() {
        let dir = tempfile::tempdir().unwrap();
        let cache = PhraseCache::with(dir.path().join("phrases"), &Sound::ALL, LIMIT_BYTES);
        assert_eq!(cache.get("silero/xenia", Sound::Opus, "Делаю."), None);
        cache.put("silero/xenia", Sound::Opus, "Делаю.", b"ogg-delayu");
        cache.put("silero/xenia", Sound::Wav, "Делаю.", b"wav-delayu");
        cache.put("silero/xenia", Sound::Opus, "Часы: готово.", b"ogg-gotovo");
        assert!(cache.has("silero/xenia", "Делаю.") && !cache.has("silero/xenia", "Часы: готово."));
        assert_eq!(cache.get("silero/xenia", Sound::Wav, "Делаю.").as_deref(), Some(&b"wav-delayu"[..]));
        assert_eq!(cache.get("piper/irina", Sound::Opus, "Делаю."), None, "another voice keeps its own");

        let head =
            |text: &str| cache.head("silero/xenia", Sound::Opus, text).map(|(bytes, rest)| (bytes.to_vec(), rest));
        assert_eq!(head("Делаю: испанские слова дня."), Some((b"ogg-delayu".to_vec(), "испанские слова дня.".into())));
        assert_eq!(head("Делаю."), Some((b"ogg-delayu".to_vec(), String::new())));
        assert_eq!(
            head("Часы: готово. На стол или примерить?"),
            Some((b"ogg-gotovo".to_vec(), "На стол или примерить?".into()))
        );
        assert_eq!(head("Делаюсь как могу."), None, "only at a word's end");
        assert_eq!(head("Сейчас посмотрю."), None);
        assert_eq!(cache.head("silero/xenia", Sound::Wav, "Часы: готово."), None, "kept as Ogg only");
    }

    /// Phrases kept before the voices were evened: said anew, and their files do not stay.
    #[test]
    fn a_phrase_made_another_way_is_made_again_and_its_file_goes() {
        let dir = tempfile::tempdir().unwrap();
        let cache = PhraseCache::new(dir.path().to_path_buf());
        cache.put("v", Sound::Opus, "Делаю.", b"now");
        let now = cache.path("v", Sound::Opus, "Делаю.");
        let before = now.with_file_name(now.file_name().unwrap().to_str().unwrap().replace("-even", ""));
        std::fs::rename(&now, &before).unwrap();
        assert!(cache.get("v", Sound::Opus, "Делаю.").is_none() && !cache.has("v", "Делаю."));
        cache.put("v", Sound::Opus, "Готово.", b"now");
        assert!(!before.exists());
        assert!(cache.get("v", Sound::Opus, "Готово.").is_some());
    }

    #[test]
    fn the_phrases_used_least_lately_go_first_when_the_store_is_full() {
        let dir = tempfile::tempdir().unwrap();
        let cache = PhraseCache::with(dir.path().to_path_buf(), &Sound::ALL, 25);
        cache.put("v", Sound::Opus, "раз", &[1; 10]);
        std::thread::sleep(std::time::Duration::from_millis(20));
        cache.put("v", Sound::Opus, "два", &[2; 10]);
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(cache.get("v", Sound::Opus, "раз").is_some(), "read now: the newest");
        std::thread::sleep(std::time::Duration::from_millis(20));
        cache.put("v", Sound::Opus, "три", &[3; 10]);
        assert!(cache.get("v", Sound::Opus, "два").is_none(), "used least lately: gone");
        assert!(cache.get("v", Sound::Opus, "раз").is_some() && cache.get("v", Sound::Opus, "три").is_some());
    }
}
