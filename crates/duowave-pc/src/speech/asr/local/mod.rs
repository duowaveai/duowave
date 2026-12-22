//! Recognition on this computer itself, without Python or a server: the hearing core's (crates/duowave-hearing,
//! `local`), GigaAM, Parakeet and Whisper as GGUF through transcribe.cpp in a worker of this program. The gateway
//! starts it with DuoWave's HTTP client and words ([`options`]).
//!
//! - recognizer.rs — the gateway's `SpeechRecognizer` over the core's supervisor;
//! - words.rs — what recognition tells a person, in DuoWave's words, as before the core moved out;
//! - `crates/duowave-pc/edition.json` — DuoWave's edition: every language, the catalog's choices, the catalog and the
//!   language packs refreshed from packages.duowave.app ([`start_data`]).
//!
//! The worker runs only in a build with `local-asr` ([`AVAILABLE`]), which every program that may start a worker
//! checks for first ([`is_worker_invocation`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use duowave_hearing::edition::Edition;

#[cfg(feature = "local-asr")]
pub use duowave_hearing::local::run_worker;
pub use duowave_hearing::local::{
    catalog, disk, download, is_worker_invocation, protocol, supervisor, AVAILABLE, CPU_ONLY_FLAG, WORKER_FLAG,
};

pub mod recognizer;
pub mod words;

/// DuoWave's edition of the hearing core.
pub const EDITION: &str = include_str!("../../../../edition.json");

/// How often the catalog and the packs are asked for anew while the program runs.
const REFRESH_EVERY: Duration = Duration::from_secs(24 * 3600);

/// Hands the core DuoWave's edition and what was kept since the last refresh (in `<dir>/catalog`), then refreshes
/// the catalog and the language packs in the background, once at the start and once a day. Called before the
/// recognition starts.
pub fn start_data(dir: &Path) {
    let edition = Edition::parse(EDITION).expect("DuoWave's edition reads (its test says so)");
    duowave_hearing::edition::set(edition.clone());
    let folder = dir.join("catalog");
    let taken = duowave_hearing::sources::take_kept(&folder, &edition);
    if taken.catalog || taken.packs {
        tracing::info!(target: "speech", "recognition data kept since the last refresh: {taken:?}");
    }
    let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
    runtime.spawn(async move {
        let http = crate::utils::http::client();
        loop {
            duowave_hearing::sources::refresh(&http, &edition, &folder).await;
            tokio::time::sleep(REFRESH_EVERY).await;
        }
    });
}

/// The options of this computer's recognition as DuoWave starts it: its own HTTP client, its words.
pub fn options(
    dir: PathBuf,
    mirror: Option<String>,
    language: Option<String>,
    gpu: bool,
) -> supervisor::LocalAsrOptions {
    let room = dir.clone();
    let mut options = supervisor::LocalAsrOptions::new(dir, mirror, language, gpu, crate::utils::http::client());
    options.wording = Arc::new(words::DuoWaveWords);
    // A computer that is not weak fetches the language's better model first (docs/plans/simpler-hub.md, 6c).
    options.better = Arc::new(move || crate::machine::tier_now(&room).takes_better());
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The edition's keys are the packages keys (gateway/packages.pub): a rotation changes both.
    #[test]
    fn duowave_s_edition_reads_and_trusts_the_packages_keys() {
        let edition = Edition::parse(EDITION).unwrap();
        assert!(edition.offers("ru") && edition.offers("haw"));
        let sources = edition.sources.unwrap();
        let packages: Vec<String> = include_str!("../../../../../../gateway/packages.pub")
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("untrusted comment:"))
            .map(str::to_string)
            .collect();
        assert_eq!(sources.keys, packages);
    }
}
