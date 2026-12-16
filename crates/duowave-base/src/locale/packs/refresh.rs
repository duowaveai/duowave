//! The packs from our server (docs/plans/multilingual-speech.md, «The foundation»).
//!
//! `https://packages.duowave.app/packs/`: `index.json` with its `.minisig` — for every kind and language its version,
//! format, status and sha256 — and `<kind>/<code>.json`. One signature per publish: a pack is taken only when its hash
//! is the one the signed index names. The signature is the packages keys' (`PACKAGES_PUBKEY`, else
//! `gateway/packages.pub`), checked by the hearing core's code (`duowave_hearing::signed`).
//!
//! - At the start the kept copies are taken, the index's signature and each pack's hash checked again; then the index
//!   is fetched, at the start and every 24 hours, and at once when a new language is held.
//! - A pack is fetched when the index has a newer version of a kind and language the home holds.
//! - Copies are kept in `STATE_DIR/packs/`: the index with its signature, `<kind>/<code>.json`, and `heard.json`, the
//!   languages the recognizer reported here.
//! - Before the server serves them the index answers 404: the log says so at `info`, once a pass (a day), nothing is
//!   shown to anyone, and the built-in packs serve.
//! - Nothing reaches the server but the language codes the home asks for.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use duowave_hearing::signed::{self, SignedError};
use minisign_verify::PublicKey;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use super::{Kind, Packs, Status};

/// Our server's packs.
pub const SERVER: &str = "https://packages.duowave.app/packs";

/// The index's own format this build reads.
pub const INDEX_FORMAT: u32 = 1;

/// How often the index is asked.
const EVERY: Duration = Duration::from_secs(24 * 3600);

/// The longest a pack may be.
const LIMIT: usize = 2 * 1024 * 1024;

/// The signed index: for every kind and language, the pack's version, format, status and hash.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Index {
    pub format: u32,
    /// Kind name → language code → its pack.
    #[serde(default)]
    pub packs: BTreeMap<String, BTreeMap<String, Entry>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub version: u64,
    pub format: u32,
    #[serde(default)]
    pub status: Status,
    /// The pack file's sha256, lower-case hex.
    pub sha256: String,
}

/// What one pass did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pass {
    /// The server has no packs yet (the index answers 404).
    pub not_served: bool,
    /// Packs taken: kind and language.
    pub taken: Vec<(Kind, String)>,
    /// Packs refused, with why.
    pub refused: Vec<(Kind, String, String)>,
}

/// Keeps the home's packs fresh from our server.
pub struct Refresh {
    packs: Arc<Packs>,
    folder: PathBuf,
    server: String,
    keys: Vec<PublicKey>,
    http: reqwest::Client,
}

impl Refresh {
    /// `keys`: the packages keys' text (minisign lines or `.pub` files); none — no refresh.
    pub fn new(
        packs: Arc<Packs>,
        folder: PathBuf,
        server: &str,
        keys: &[String],
        http: reqwest::Client,
    ) -> Result<Refresh, SignedError> {
        let keys = signed::public_keys(keys)?;
        if keys.is_empty() {
            return Err(SignedError::Key("no key".into()));
        }
        Ok(Refresh { packs, folder, server: server.trim_end_matches('/').to_string(), keys, http })
    }

    fn index_path(&self) -> PathBuf {
        self.folder.join("index.json")
    }

    fn pack_path(&self, kind: Kind, code: &str) -> PathBuf {
        self.folder.join(kind.as_str()).join(format!("{code}.json"))
    }

    fn heard_path(&self) -> PathBuf {
        self.folder.join("heard.json")
    }

    /// The kept copies, at the start: the languages heard here, and every kept pack whose hash the kept index (its
    /// signature checked again) names.
    pub fn take_kept(&self) -> Vec<(Kind, String)> {
        if let Ok(text) = std::fs::read_to_string(self.heard_path()) {
            if let Ok(codes) = serde_json::from_str::<Vec<String>>(&text) {
                self.packs.set_heard(codes);
            }
        }
        let Some(kept) = signed::read_kept(&self.index_path(), &self.keys) else { return Vec::new() };
        let Ok(index) = serde_json::from_slice::<Index>(&kept.data) else { return Vec::new() };
        self.packs.set_offered(offered(&index));
        self.packs.set_indexed(indexed(&index));
        let mut taken = Vec::new();
        for (kind, code, entry) in entries(&index) {
            if !self.packs.registered(kind) {
                continue;
            }
            let Ok(bytes) = std::fs::read(self.pack_path(kind, &code)) else { continue };
            if hash(&bytes) != entry.sha256 {
                continue;
            }
            let Ok(text) = String::from_utf8(bytes) else { continue };
            match self.packs.offer(kind, &code, &text) {
                Ok(_) => taken.push((kind, code)),
                Err(super::Refusal::NotNewer { .. }) => {}
                Err(refusal) => tracing::warn!(target: "packs", "the kept {kind} pack of {code} is refused: {refusal}"),
            }
        }
        if !taken.is_empty() {
            tracing::info!(target: "packs", "kept packs in use: {}", said(&taken));
        }
        taken
    }

    /// One pass: the index, then every newer pack of a language the home holds.
    pub async fn once(&self) -> Pass {
        self.keep_heard();
        let mut pass = Pass::default();
        let url = format!("{}/index.json", self.server);
        let signed = match signed::fetch(&self.http, &url, &self.keys).await {
            Ok(signed) => signed,
            Err(SignedError::Http { status: 404, url: missing }) if missing == url => {
                tracing::info!(target: "packs", "the server has no packs yet: the built-in ones serve");
                pass.not_served = true;
                return pass;
            }
            Err(error) => {
                tracing::warn!(target: "packs", "the packs' index is not taken: {error}");
                return pass;
            }
        };
        let index = match serde_json::from_slice::<Index>(&signed.data) {
            Ok(index) if index.format <= INDEX_FORMAT => index,
            Ok(index) => {
                tracing::warn!(target: "packs", "the packs' index is of format {}: this build reads {INDEX_FORMAT}", index.format);
                return pass;
            }
            Err(error) => {
                tracing::warn!(target: "packs", "the packs' index does not read: {error}");
                return pass;
            }
        };
        self.packs.set_offered(offered(&index));
        self.packs.set_indexed(indexed(&index));
        let held = self.packs.held();
        for (kind, code, entry) in entries(&index) {
            if !self.packs.registered(kind) || !held.contains(&code) {
                continue;
            }
            let current = self.packs.header(kind, &code).map_or(0, |header| header.version);
            if entry.version <= current {
                continue;
            }
            if self.packs.format(kind).is_some_and(|reads| entry.format > reads) {
                let why =
                    format!("format {}: this build reads up to {}", entry.format, self.packs.format(kind).unwrap_or(0));
                pass.refused.push((kind, code, why));
                continue;
            }
            match self.fetch_pack(kind, &code, entry).await {
                Ok(()) => pass.taken.push((kind, code)),
                Err(why) => pass.refused.push((kind, code, why)),
            }
        }
        if let Err(error) = signed::keep(&self.index_path(), &signed) {
            tracing::warn!(target: "packs", "the packs' index is not kept: {error}");
        }
        if !pass.taken.is_empty() {
            tracing::info!(target: "packs", "packs taken from the server: {}", said(&pass.taken));
        }
        for (kind, code, why) in &pass.refused {
            tracing::warn!(target: "packs", "the server's {kind} pack of {code} is refused: {why}");
        }
        pass
    }

    /// A pack the index names: its hash the index's, its version the index's, its kind's check passed; then kept.
    async fn fetch_pack(&self, kind: Kind, code: &str, entry: &Entry) -> Result<(), String> {
        let url = format!("{}/{}/{code}.json", self.server, kind.as_str());
        let bytes = get(&self.http, &url).await?;
        if hash(&bytes) != entry.sha256 {
            return Err("its hash is not the one the index names".into());
        }
        let text = String::from_utf8(bytes).map_err(|_| "not UTF-8".to_string())?;
        let header = super::Header::of(&text)?;
        if header.version != entry.version {
            return Err(format!("it says version {}, the index {}", header.version, entry.version));
        }
        self.packs.offer(kind, code, &text).map_err(|refusal| refusal.to_string())?;
        let path = self.pack_path(kind, code);
        if let Err(error) = write_whole(&path, text.as_bytes()) {
            tracing::warn!(target: "packs", "the {kind} pack of {code} is in use, not kept: {error}");
        }
        Ok(())
    }

    /// The languages heard here, kept for the next start.
    fn keep_heard(&self) {
        let heard = self.packs.heard();
        if heard.is_empty() {
            return;
        }
        if let Ok(text) = serde_json::to_string(&heard) {
            let _ = write_whole(&self.heard_path(), text.as_bytes());
        }
    }

    /// The kept copies now, then a pass at once, every 24 hours and whenever a new language is held; until `stop`.
    pub fn start(self, stop: CancellationToken) -> tokio::task::JoinHandle<()> {
        self.take_kept();
        tokio::spawn(async move {
            loop {
                self.once().await;
                tokio::select! {
                    _ = stop.cancelled() => break,
                    _ = tokio::time::sleep(EVERY) => {}
                    _ = self.packs.wake.notified() => {}
                }
            }
        })
    }
}

/// Every pack the index names, by kind and language; kinds this build does not know are left out.
fn entries(index: &Index) -> Vec<(Kind, String, &Entry)> {
    let mut out = Vec::new();
    for (kind, languages) in &index.packs {
        let Some(kind) = Kind::parse(kind) else { continue };
        for (code, entry) in languages {
            if let Some(code) = crate::locale::normalize(code) {
                out.push((kind, code, entry));
            }
        }
    }
    out
}

/// The languages the index has packs of: a draft while any speech kind of it is; a language without the commands'
/// pack does not speak, so it is left out.
fn offered(index: &Index) -> BTreeMap<String, Status> {
    let mut out: BTreeMap<String, Status> = BTreeMap::new();
    let entries = entries(index);
    for (kind, code, _) in &entries {
        if *kind == Kind::Commands {
            out.insert(code.clone(), Status::Checked);
        }
    }
    for (kind, code, entry) in &entries {
        if Kind::SPEECH.contains(kind) && entry.status == Status::Draft {
            if let Some(status) = out.get_mut(code) {
                *status = Status::Draft;
            }
        }
    }
    out
}

fn said(packs: &[(Kind, String)]) -> String {
    packs.iter().map(|(kind, code)| format!("{kind}/{code}")).collect::<Vec<_>>().join(", ")
}

/// Every kind's languages in the index, with the status of each pack.
fn indexed(index: &Index) -> BTreeMap<Kind, BTreeMap<String, Status>> {
    let mut out: BTreeMap<Kind, BTreeMap<String, Status>> = BTreeMap::new();
    for (kind, code, entry) in entries(index) {
        out.entry(kind).or_default().insert(code, entry.status);
    }
    out
}

/// A pack's sha256 as the index writes it.
pub fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

async fn get(http: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let response = http.get(url).timeout(Duration::from_secs(60)).send().await.map_err(|error| error.to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    if response.content_length().is_some_and(|length| length > LIMIT as u64) {
        return Err("larger than a pack may be".into());
    }
    let bytes = response.bytes().await.map_err(|error| error.to_string())?;
    if bytes.len() > LIMIT {
        return Err("larger than a pack may be".into());
    }
    Ok(bytes.to_vec())
}

fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut part = path.as_os_str().to_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, path)
}
