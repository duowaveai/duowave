//! The hub's snapshot and its install (docs/plans/self-host.md, 2.3).
//!
//! The old hub packs the home: the database (`VACUUM INTO`, read only) with its secrets sealed again under the move's
//! one-time key — the hub's own key never leaves it —, the skills, the packages, the apps' files and history, the
//! content, and the works' files (`files/work`: what the works' cards show). The archive goes in pieces of at most 8 MB, each sealed (AES-256-GCM, bound to the move, its place and
//! their count) and named by its sha256. The person's own files (`files/home`) stay where they are.
//!
//! The new hub keeps the pieces in a folder of its own and checks each; nothing else on it changes until the commit.
//! At the commit it opens them with the key the commit brings, seals the secrets again under its own key and starts
//! again. At that start, before the database opens (`install_at_start`), its own database is set aside and the
//! snapshot's put in place, with what is this device's own kept from its own: its gateway id, its local settings, its
//! link's identity and pairings (`helping:*`), its folders. A failed install puts its own database back and leaves
//! `hub-install.failed` saying why; the old hub reads it and goes on as the hub.
//!
//! The old hub steps down the same way (`step_down_at_start`): its home's database is set aside as a file, for
//! «Вернуть хаб сюда», the home's folders with it, and it starts again with its own parts only — a device joined to
//! the new hub. Nothing of the home stays in place beside a database that no longer knows it: the start's sweeps
//! would take it for leftovers (the hand check of 15.12 lost the works' files so).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::placement::transfer::LOCAL_SETTINGS;
use crate::secrets::secret_box::{Key, KEY_BYTES};
use crate::secrets::SecretsService;
use crate::storage::Db;
use crate::utils::files::{free_bytes, owner_only, size_of};
use crate::utils::time::now_iso;

/// Room a move leaves free on a disk beside what it writes: the database keeps growing a little meanwhile.
pub const SPARE: u64 = 256 * 1024 * 1024;

/// The largest piece sent over the link.
pub const PIECE: usize = 8 * 1024 * 1024;
/// The folders of the home that go with the hub, by their names in the snapshot.
pub const FOLDERS: [&str; 7] =
    ["skills", "packages", "packages-dev", "package-history", "plugin-files", "content", "works"];
/// Secrets that are each device's own, kept where they are: the link's identity and the homes it helps, the pair's and
/// the ears' keys, the pair's door, the agent's machine, the work systems and the stations of this computer, the
/// panel's sign-in.
pub const OWN_SECRETS: [&str; 10] = [
    "helping:",
    "placement:peer",
    "earof:",
    "earkey:",
    "helper:home-computer:",
    "own-agent:",
    "harness:",
    "work-system:",
    "station-ssh:",
    "panel:",
];
/// Tables that are each device's own: the folders attached here and the works led in them.
pub const OWN_TABLES: [&str; 2] = ["folders", "folder_works"];
/// The state row of this gateway's own id (src/core/identity/home.rs).
const OWN_ID: &str = "gateway-self";
/// The state row of the home its key is (src/core/identity/home.rs): kept by a device that steps down.
const OWN_HOME: &str = "home-of-key";
/// Where the old hub packs its pieces: `<state>/hub-move/<move>`.
const MOVES: &str = "hub-move";
/// Where the new hub keeps the pieces it took: `<state>/hub-incoming/<move>`.
const INCOMING: &str = "hub-incoming";
/// The commit's word to the next start.
const INSTALL: &str = "hub-install.json";
/// What the last install did, for the event and the old hub.
const INSTALLED: &str = "hub-installed.json";
/// Why the last install failed.
const FAILED: &str = "hub-install.failed";
/// The old hub to pair with as its Турбо once the snapshot is in place.
const JOIN: &str = "hub-join.json";
/// The old hub's word to its next start: step down.
const STEP_DOWN: &str = "hub-step-down.json";
/// What the step-down did, for the event.
const STEPPED_DOWN: &str = "hub-stepped-down.json";
/// The old hub after its commit: it waits for the new hub's link or word.
const WAITING: &str = "hub-waiting.json";
const DB_FILE: &str = "duowave.sqlite";
const TAG: usize = 16;

/// A fresh one-time key for a move.
pub fn new_key() -> Key {
    let mut key = [0u8; KEY_BYTES];
    key.copy_from_slice(&crate::utils::ids::random_bytes(KEY_BYTES));
    key
}

/// The key for one use of the move's key: the pieces, or the secrets in the snapshot.
fn derived(key: &Key, what: &str) -> Key {
    let mut hasher = Sha256::new();
    hasher.update(b"duowave hub move\0");
    hasher.update(what.as_bytes());
    hasher.update(key);
    hasher.finalize().into()
}

/// The key the snapshot's secrets are sealed with.
pub fn secrets_key(key: &Key) -> Key {
    derived(key, "secrets")
}

fn nonce(index: u32) -> [u8; 12] {
    let mut nonce = [0u8; 12];
    nonce[4..].copy_from_slice(&u64::from(index).to_be_bytes());
    nonce
}

fn aad(move_id: &str, index: u32, count: u32) -> Vec<u8> {
    format!("duowave-hub:{move_id}:{index}:{count}").into_bytes()
}

/// A piece sealed: bound to the move, its place and the count, so none is taken for another or left out unseen.
pub fn seal_piece(key: &Key, move_id: &str, index: u32, count: u32, plain: &[u8]) -> Vec<u8> {
    let cipher = Aes256Gcm::new_from_slice(&derived(key, "pieces")).expect("a 32-byte key");
    let nonce = nonce(index);
    cipher
        .encrypt(&Nonce::from(nonce), Payload { msg: plain, aad: &aad(move_id, index, count) })
        .expect("AES-GCM seals any piece")
}

/// A piece opened; None when the key, the move, its place or the count do not fit.
pub fn open_piece(key: &Key, move_id: &str, index: u32, count: u32, sealed: &[u8]) -> Option<Vec<u8>> {
    if sealed.len() < TAG {
        return None;
    }
    let cipher = Aes256Gcm::new_from_slice(&derived(key, "pieces")).ok()?;
    cipher.decrypt(&Nonce::from(nonce(index)), Payload { msg: sealed, aad: &aad(move_id, index, count) }).ok()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// A move's id: `m-` and 12 hex characters; anything else is no move.
pub fn valid_move(id: &str) -> bool {
    id.len() == 14 && id.starts_with("m-") && id[2..].bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn new_move() -> String {
    format!("m-{}", crate::utils::ids::random_hex(6))
}

/// The name in the snapshot of a folder at `path` on this gateway.
fn folder_name(config: &Config, path: &Path) -> Option<String> {
    FOLDERS.iter().find(|name| folder_path(config, name).as_deref() == Some(path)).map(|name| name.to_string())
}

/// Where a folder of the snapshot is on this gateway; None for a name that is none of `FOLDERS`.
pub fn folder_path(config: &Config, name: &str) -> Option<PathBuf> {
    match name {
        "skills" => config.skills.state_dir.as_ref().map(|dir| dir.join("skills")),
        "packages" => Some(config.plugins.packages_dir.clone()),
        "packages-dev" => Some(config.plugins.dev_dir.clone()),
        "package-history" => Some(config.plugins.history_dir()),
        "plugin-files" => Some(crate::plugins::files::root_of(&config.data_dir)),
        "content" => Some(config.skills.content_dir.clone()),
        // The works' files: what DuoWave took for the works' cards (`files/work/<id>`, places.rs in duowave-apps).
        "works" => Some(config.data_dir.clone().unwrap_or_else(|| PathBuf::from("data")).join("files").join("work")),
        _ => None,
    }
}

// ── Room on the disks ──

/// The home's size as a move packs it, before it is packed: the database with its journal, and the folders that go
/// with the hub. The archive's headers add a little, which `SPARE` covers.
pub fn home_size(config: &Config, database: &Path) -> u64 {
    let journal = PathBuf::from(format!("{}-wal", database.display()));
    let folders: u64 = FOLDERS.iter().filter_map(|name| folder_path(config, name)).map(|path| size_of(&path)).sum();
    size_of(database) + size_of(&journal) + folders
}

/// What the old hub needs free to pack a home of this size: the archive, then its sealed pieces beside it.
pub fn room_to_pack(size: u64) -> u64 {
    size.saturating_mul(2).saturating_add(SPARE)
}

/// What the new hub needs free to take a home of this size: its pieces, opened one by one straight into the home, each
/// removed once read (`commit`).
pub fn room_to_take(size: u64) -> u64 {
    size.saturating_add(PIECE as u64).saturating_add(SPARE)
}

/// Whether the disk of a path has `need` bytes free; when not, both sizes in people's words. A disk that does not say
/// how much is free is not held up.
pub fn room(at: &Path, need: u64) -> Result<(), (String, String)> {
    let free = free_bytes(at);
    if free == 0 || free >= need {
        return Ok(());
    }
    Err((size_words(need), size_words(free)))
}

/// A size as people read it: «850 МБ», «1,4 ГБ», «12 ГБ».
pub fn size_words(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * MB;
    if bytes < GB {
        return crate::tr!("{size} МБ", size = bytes.div_ceil(MB));
    }
    let tenths = bytes.saturating_mul(10).div_ceil(GB);
    if tenths >= 100 || tenths.is_multiple_of(10) {
        return crate::tr!("{size} ГБ", size = tenths.div_ceil(10));
    }
    crate::tr!("{whole},{tenth} ГБ", whole = tenths / 10, tenth = tenths % 10)
}

// ── What moves set aside ──

/// A copy a move left on this device: the old hub's home database after it stepped down (`hub-moved-*`), a new hub's
/// own database from before its install (`hub-before-*`), a folder of its own from before (`<folder>.before-hub-*`).
/// Nothing reads them again: they are there for a person who wants something back by hand.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub path: PathBuf,
    pub bytes: u64,
}

/// The copies moves left on this device.
pub fn kept(state_dir: &Path, config: &Config) -> Vec<Kept> {
    let named = |dir: &Path, start: &str| -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| entry.file_name().to_string_lossy().starts_with(start))
                    .map(|entry| entry.path())
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut found = named(state_dir, "hub-moved-");
    found.extend(named(state_dir, "hub-before-"));
    for name in FOLDERS {
        let Some(target) = folder_path(config, name) else { continue };
        let (Some(parent), Some(file)) = (target.parent(), target.file_name()) else { continue };
        found.extend(named(parent, &format!("{}.before-hub-", file.to_string_lossy())));
    }
    found.sort();
    found.dedup();
    found.into_iter().map(|path| Kept { bytes: size_of(&path), path }).collect()
}

/// The copies moves left, removed: how many went, and their bytes.
pub fn remove_kept(state_dir: &Path, config: &Config) -> (usize, u64) {
    let mut removed = (0, 0);
    for kept in kept(state_dir, config) {
        let gone =
            if kept.path.is_dir() { std::fs::remove_dir_all(&kept.path) } else { std::fs::remove_file(&kept.path) };
        match gone {
            Ok(()) => removed = (removed.0 + 1, removed.1 + kept.bytes),
            Err(error) => tracing::warn!(target: "home", "hub: {} is not removed: {error}", kept.path.display()),
        }
    }
    removed
}

// ── The old hub: the snapshot ──

/// The snapshot packed and sealed: its pieces in `dir`, each one's sha256, the archive's size, the move's key.
pub struct Packed {
    pub dir: PathBuf,
    pub sums: Vec<String>,
    pub bytes: u64,
    pub key: Key,
}

impl Packed {
    pub fn count(&self) -> u32 {
        self.sums.len() as u32
    }

    pub fn piece(&self, index: u32) -> std::io::Result<Vec<u8>> {
        std::fs::read(self.dir.join(format!("piece-{index}")))
    }
}

/// The old hub's pieces of a move.
pub fn move_dir(state_dir: &Path, move_id: &str) -> PathBuf {
    state_dir.join(MOVES).join(move_id)
}

/// The home packed for a move (the database read only, nothing in the home changes): its pieces in
/// `<state>/hub-move/<move>`. The archive itself is removed once sealed.
pub fn pack(config: &Config, db: &Db, secrets: &SecretsService, move_id: &str) -> Result<Packed, String> {
    let state_dir = config.skills.state_dir.clone().ok_or_else(|| crate::tr!("У этого хаба нет папки данных."))?;
    let database = db.file().ok_or_else(|| crate::tr!("У этого хаба нет папки данных."))?.to_path_buf();
    let dir = move_dir(&state_dir, move_id);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    owner_only(&dir);
    let key = new_key();
    let copy = dir.join(DB_FILE);
    // What waits in the event log's queue goes into the snapshot too: the move's own start is the last of it.
    crate::course::flush(db);
    crate::secrets::backup::snapshot(&database, &copy).map_err(|error| error.to_string())?;
    owner_only(&copy);
    {
        let connection = Connection::open(&copy).map_err(|error| error.to_string())?;
        secrets.seal_into(&connection, &secrets_key(&key)).map_err(|error| error.to_string())?;
    }
    let archive = dir.join("snapshot.tar");
    write_archive(config, &copy, &archive).map_err(|error| error.to_string())?;
    let _ = std::fs::remove_file(&copy);
    let sealed = seal_archive(&archive, &dir, move_id, &key).map_err(|error| error.to_string());
    let bytes = std::fs::metadata(&archive).map(|meta| meta.len()).unwrap_or(0);
    let _ = std::fs::remove_file(&archive);
    Ok(Packed { dir, sums: sealed?, bytes, key })
}

fn write_archive(config: &Config, database: &Path, archive: &Path) -> std::io::Result<()> {
    let file = std::fs::File::create(archive)?;
    owner_only(archive);
    let mut builder = tar::Builder::new(std::io::BufWriter::new(file));
    builder.follow_symlinks(false);
    builder.append_path_with_name(database, DB_FILE)?;
    for name in FOLDERS {
        if let Some(path) = folder_path(config, name).filter(|path| path.is_dir()) {
            builder.append_dir_all(format!("folders/{name}"), &path)?;
        }
    }
    builder.into_inner()?.flush()
}

/// The archive in sealed pieces `piece-<i>`; their sums.
fn seal_archive(archive: &Path, dir: &Path, move_id: &str, key: &Key) -> std::io::Result<Vec<String>> {
    let length = std::fs::metadata(archive)?.len();
    let count = (length.div_ceil(PIECE as u64)).max(1) as u32;
    let mut file = std::fs::File::open(archive)?;
    let mut sums = Vec::with_capacity(count as usize);
    let mut buffer = vec![0u8; PIECE];
    for index in 0..count {
        let mut filled = 0;
        while filled < PIECE {
            let read = file.read(&mut buffer[filled..])?;
            if read == 0 {
                break;
            }
            filled += read;
        }
        let sealed = seal_piece(key, move_id, index, count, &buffer[..filled]);
        let path = dir.join(format!("piece-{index}"));
        std::fs::write(&path, &sealed)?;
        owner_only(&path);
        sums.push(sha256_hex(&sealed));
    }
    Ok(sums)
}

/// The old hub's pieces gone (a move ended either way).
pub fn forget_move(state_dir: &Path, move_id: &str) {
    let _ = std::fs::remove_dir_all(move_dir(state_dir, move_id));
}

// ── The new hub: the pieces taken, checked, opened ──

/// What the new hub was told of a move at its first question, kept beside its pieces.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Incoming {
    #[serde(rename = "move")]
    pub id: String,
    /// The home's id, and the epoch the move brings.
    pub home: String,
    pub epoch: u64,
    /// The old hub: its gateway's id and name.
    pub from: String,
    pub from_name: String,
    /// The pieces' sums once `ready` gave them.
    #[serde(default)]
    pub sums: Vec<String>,
    #[serde(default)]
    pub bytes: u64,
}

pub fn incoming_dir(state_dir: &Path, move_id: &str) -> PathBuf {
    state_dir.join(INCOMING).join(move_id)
}

/// The move this gateway takes now; None when it takes none.
pub fn incoming(state_dir: &Path) -> Option<Incoming> {
    let dir = state_dir.join(INCOMING);
    let entries = std::fs::read_dir(&dir).ok()?;
    entries
        .flatten()
        .filter_map(|entry| std::fs::read(entry.path().join("move.json")).ok())
        .filter_map(|bytes| serde_json::from_slice::<Incoming>(&bytes).ok())
        .find(|incoming| valid_move(&incoming.id))
}

/// A move taken from its first question: any other move's pieces go (one move at a time), this one's stay.
pub fn begin(state_dir: &Path, told: &Incoming) -> std::io::Result<()> {
    let root = state_dir.join(INCOMING);
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten().filter(|entry| entry.file_name().to_string_lossy() != told.id) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    let dir = incoming_dir(state_dir, &told.id);
    std::fs::create_dir_all(&dir)?;
    owner_only(&root);
    owner_only(&dir);
    if incoming(state_dir).is_some_and(|kept| kept.id == told.id) {
        return Ok(());
    }
    write_json(&dir.join("move.json"), told)
}

/// The pieces held, by their place: those whose bytes are written and whose sum was checked.
pub fn held(state_dir: &Path, move_id: &str) -> Vec<u32> {
    let dir = incoming_dir(state_dir, move_id);
    let mut held: Vec<u32> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().to_string();
                    name.strip_prefix("piece-")
                        .and_then(|index| index.strip_suffix(".sum"))
                        .and_then(|i| i.parse().ok())
                })
                .filter(|index: &u32| dir.join(format!("piece-{index}")).is_file())
                .collect()
        })
        .unwrap_or_default();
    held.sort_unstable();
    held
}

/// A piece taken: its bytes must have the sum it came with; written whole, then named.
pub fn store_piece(state_dir: &Path, move_id: &str, index: u32, sum: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > PIECE + TAG {
        return Err(crate::tr!("Кусок больше 8 МБ."));
    }
    if sha256_hex(bytes) != sum.to_ascii_lowercase() {
        return Err(crate::tr!("Кусок пришёл с ошибкой: его сумма не сходится."));
    }
    let dir = incoming_dir(state_dir, move_id);
    if !dir.join("move.json").is_file() {
        return Err(crate::tr!("Такого переезда здесь нет: начните его заново."));
    }
    let path = dir.join(format!("piece-{index}"));
    let part = dir.join(format!("piece-{index}.part"));
    std::fs::write(&part, bytes).map_err(|error| error.to_string())?;
    owner_only(&part);
    std::fs::rename(&part, &path).map_err(|error| error.to_string())?;
    std::fs::write(dir.join(format!("piece-{index}.sum")), sum).map_err(|error| error.to_string())?;
    Ok(())
}

/// Every piece of the list is here with its sum: kept with the move for the commit.
pub fn ready(state_dir: &Path, move_id: &str, sums: &[String], bytes: u64) -> Result<(), String> {
    let dir = incoming_dir(state_dir, move_id);
    let mut told = read_json::<Incoming>(&dir.join("move.json"))
        .ok_or_else(|| crate::tr!("Такого переезда здесь нет: начните его заново."))?;
    if sums.is_empty() {
        return Err(crate::tr!("В снимке нет ни одного куска."));
    }
    for (index, sum) in sums.iter().enumerate() {
        let piece = std::fs::read(dir.join(format!("piece-{index}")))
            .map_err(|_| crate::tr!("Нет куска {index}: его нужно прислать снова.", index = index))?;
        if sha256_hex(&piece) != sum.to_ascii_lowercase() {
            let _ = std::fs::remove_file(dir.join(format!("piece-{index}.sum")));
            return Err(crate::tr!("Кусок {index} не сходится: его нужно прислать снова.", index = index));
        }
    }
    told.sums = sums.to_vec();
    told.bytes = bytes;
    write_json(&dir.join("move.json"), &told).map_err(|error| error.to_string())
}

/// A move given up before its commit: its pieces go.
pub fn abort(state_dir: &Path, move_id: &str) {
    let _ = std::fs::remove_dir_all(incoming_dir(state_dir, move_id));
}

/// A commit not put in place yet, dropped with its snapshot: the old hub stayed the hub («Остаться хабом здесь»).
pub fn drop_commit(state_dir: &Path, move_id: &str) {
    if read_json::<Install>(&state_dir.join(INSTALL)).is_some_and(|install| install.id == move_id) {
        let _ = std::fs::remove_file(state_dir.join(INSTALL));
    }
    abort(state_dir, move_id);
}

/// What the commit brings beside the key: the old hub, to pair with as its Турбо.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Join {
    /// The old hub's link addresses, tried in turn.
    pub urls: Vec<String>,
    /// The connection key it armed for the new hub.
    pub key: String,
    pub name: String,
}

/// The commit's word to the next start.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Install {
    #[serde(rename = "move")]
    id: String,
    home: String,
    epoch: u64,
    from: String,
    from_name: String,
    bytes: u64,
    ms: u64,
    folders: Vec<String>,
    join: Join,
}

/// The commit: the pieces opened with the move's key into the home beside them, the secrets sealed again under
/// this gateway's own key; the next start installs it (`install_at_start`). `ms`: how long the move took so far.
pub fn commit(
    state_dir: &Path,
    secrets: &SecretsService,
    move_id: &str,
    key: &Key,
    join: Join,
    ms: u64,
) -> Result<(), String> {
    let dir = incoming_dir(state_dir, move_id);
    let told = read_json::<Incoming>(&dir.join("move.json"))
        .ok_or_else(|| crate::tr!("Такого переезда здесь нет: начните его заново."))?;
    if told.sums.is_empty() {
        return Err(crate::tr!("Снимок ещё не собран целиком."));
    }
    let count = told.sums.len() as u32;
    let unpacked = dir.join("unpacked");
    let _ = std::fs::remove_dir_all(&unpacked);
    std::fs::create_dir_all(&unpacked).map_err(|error| error.to_string())?;
    owner_only(&unpacked);
    // The pieces opened one by one straight into the home, each removed once read: the home takes about its own size
    // here, not an archive's beside it as well (`room_to_take`).
    let mut pieces =
        Opened { dir: &dir, key, move_id, sums: &told.sums, next: 0, at: std::io::Cursor::new(Vec::new()), why: None };
    let unpacking = tar::Archive::new(&mut pieces).unpack(&unpacked);
    if let Some(why) = pieces.why.take() {
        return Err(why);
    }
    unpacking.map_err(|error| error.to_string())?;
    let database = unpacked.join(DB_FILE);
    if !database.is_file() {
        return Err(crate::tr!("В снимке нет базы дома."));
    }
    owner_only(&database);
    {
        let connection = Connection::open(&database).map_err(|error| error.to_string())?;
        let (kept, dropped) = secrets.reseal_from(&connection, &secrets_key(key)).map_err(|error| error.to_string())?;
        tracing::info!(target: "home", "hub move {move_id}: {kept} secret(s) sealed again here, {dropped} dropped");
    }
    let folders = FOLDERS
        .iter()
        .filter(|name| unpacked.join("folders").join(name).is_dir())
        .map(|name| name.to_string())
        .collect();
    for index in 0..count {
        let _ = std::fs::remove_file(dir.join(format!("piece-{index}")));
    }
    let install = Install {
        id: move_id.to_string(),
        home: told.home,
        epoch: told.epoch,
        from: told.from,
        from_name: told.from_name,
        bytes: told.bytes,
        ms,
        folders,
        join,
    };
    write_json(&state_dir.join(INSTALL), &install).map_err(|error| error.to_string())
}

/// Where a move this gateway took stands: `committed` (installed at the next start), `installed`, `failed` with why;
/// None for a move it knows nothing of.
pub fn outcome(state_dir: &Path, move_id: &str) -> Option<(&'static str, Option<String>)> {
    if read_json::<Install>(&state_dir.join(INSTALL)).is_some_and(|install| install.id == move_id) {
        return Some(("committed", None));
    }
    if read_json::<Installed>(&state_dir.join(INSTALLED)).is_some_and(|installed| installed.id == move_id) {
        return Some(("installed", None));
    }
    let failed = read_json::<serde_json::Value>(&state_dir.join(FAILED))?;
    (failed.get("move").and_then(serde_json::Value::as_str) == Some(move_id))
        .then(|| ("failed", failed.get("why").and_then(serde_json::Value::as_str).map(str::to_string)))
}

// ── The new hub's next start: the install ──

/// A move's pieces read in turn as one archive: each checked against its sum, opened with the move's key, then removed.
struct Opened<'a> {
    dir: &'a Path,
    key: &'a Key,
    move_id: &'a str,
    sums: &'a [String],
    next: u32,
    at: std::io::Cursor<Vec<u8>>,
    /// Why a piece did not open, in people's words.
    why: Option<String>,
}

impl Opened<'_> {
    fn refuse(&mut self, why: String) -> std::io::Error {
        self.why = Some(why.clone());
        std::io::Error::other(why)
    }
}

impl Read for Opened<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let read = self.at.read(buf)?;
            if read > 0 || buf.is_empty() || self.next as usize >= self.sums.len() {
                return Ok(read);
            }
            let (index, count) = (self.next, self.sums.len() as u32);
            let path = self.dir.join(format!("piece-{index}"));
            let sealed = std::fs::read(&path)?;
            if sha256_hex(&sealed) != self.sums[index as usize] {
                return Err(
                    self.refuse(crate::tr!("Кусок {index} не сходится: его нужно прислать снова.", index = index))
                );
            }
            let Some(plain) = open_piece(self.key, self.move_id, index, count, &sealed) else {
                return Err(self.refuse(crate::tr!("Снимок не открылся этим ключом.")));
            };
            let _ = std::fs::remove_file(&path);
            self.at = std::io::Cursor::new(plain);
            self.next += 1;
        }
    }
}

/// What an install did: the event's facts, and the old hub to pair with.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Installed {
    #[serde(rename = "move")]
    pub id: String,
    pub home: String,
    pub epoch: u64,
    pub from: String,
    pub from_name: String,
    pub bytes: u64,
    pub ms: u64,
    pub at: String,
    /// Where this gateway's own database was set aside.
    pub aside: String,
    /// The home's folders put in place, by their names in the snapshot.
    #[serde(default)]
    pub folders: Vec<String>,
    /// The event `hub.moved` was written.
    #[serde(default)]
    pub told: bool,
}

/// At the start, before the database opens: a committed snapshot put in place, this gateway's own parts kept. Its own
/// database and folders are set aside first and put back when anything fails, `hub-install.failed` saying why. Ok(None)
/// when nothing waits.
pub fn install_at_start(state_dir: &Path, config: &Config) -> Result<Option<Installed>, String> {
    let marker = state_dir.join(INSTALL);
    if !marker.is_file() {
        return Ok(None);
    }
    let install = match read_json::<Install>(&marker) {
        Some(install) => install,
        None => {
            let _ = std::fs::remove_file(&marker);
            return Err("hub install: its word does not read".into());
        }
    };
    let _ = std::fs::remove_file(&marker);
    let unpacked = incoming_dir(state_dir, &install.id).join("unpacked");
    let stamp = now_iso().replace([':', '.'], "-");
    let aside = state_dir.join(format!("hub-before-{stamp}"));
    let mut moved_folders: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let result = (|| -> Result<(), String> {
        set_aside(state_dir, &aside)?;
        std::fs::rename(unpacked.join(DB_FILE), state_dir.join(DB_FILE)).map_err(|error| error.to_string())?;
        owner_only(&state_dir.join(DB_FILE));
        keep_own(&state_dir.join(DB_FILE), &aside.join(DB_FILE), &install)?;
        for name in &install.folders {
            let Some(target) = folder_path(config, name) else { continue };
            let before = if target.exists() {
                let before = PathBuf::from(format!("{}.before-hub-{stamp}", target.display()));
                move_path(&target, &before).map_err(|error| error.to_string())?;
                Some(before)
            } else {
                None
            };
            moved_folders.push((target.clone(), before));
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            move_path(&unpacked.join("folders").join(name), &target).map_err(|error| error.to_string())?;
        }
        // The database opens and takes this build's migrations, or the install is undone.
        Db::open(Some(state_dir)).map(drop).map_err(|error| error.to_string())
    })();
    if let Err(why) = result {
        tracing::error!(target: "home", "hub move {}: the install failed, this gateway's own put back: {why}", install.id);
        for (target, before) in moved_folders.into_iter().rev() {
            let _ = std::fs::remove_dir_all(&target);
            if let Some(before) = before {
                let _ = move_path(&before, &target);
            }
        }
        put_back(state_dir, &aside);
        let failed = serde_json::json!({ "move": install.id, "why": why, "at": now_iso() });
        let _ = write_json(&state_dir.join(FAILED), &failed);
        return Err(why);
    }
    let _ = std::fs::remove_dir_all(incoming_dir(state_dir, &install.id));
    let _ = std::fs::remove_file(state_dir.join(FAILED));
    let installed = Installed {
        id: install.id.clone(),
        home: install.home.clone(),
        epoch: install.epoch,
        from: install.from.clone(),
        from_name: install.from_name.clone(),
        bytes: install.bytes,
        ms: install.ms,
        at: now_iso(),
        aside: aside.display().to_string(),
        folders: moved_folders.iter().filter_map(|(target, _)| folder_name(config, target)).collect(),
        told: false,
    };
    write_json(&state_dir.join(INSTALLED), &installed).map_err(|error| error.to_string())?;
    write_json(&state_dir.join(JOIN), &install.join).map_err(|error| error.to_string())?;
    tracing::info!(target: "home", "hub move {}: the home is here now, epoch {}", install.id, install.epoch);
    Ok(Some(installed))
}

/// The last install, when its event is not written yet.
pub fn installed_untold(state_dir: &Path) -> Option<Installed> {
    read_json::<Installed>(&state_dir.join(INSTALLED)).filter(|installed| !installed.told)
}

pub fn mark_told(state_dir: &Path, mut installed: Installed) {
    installed.told = true;
    let _ = write_json(&state_dir.join(INSTALLED), &installed);
}

/// The old hub this new hub pairs with as its Турбо; None once paired (or never moved).
pub fn join_waiting(state_dir: &Path) -> Option<Join> {
    read_json(&state_dir.join(JOIN))
}

pub fn joined(state_dir: &Path) {
    let _ = std::fs::remove_file(state_dir.join(JOIN));
}

/// The database and its journal files moved into `aside` (made now).
fn set_aside(state_dir: &Path, aside: &Path) -> Result<(), String> {
    std::fs::create_dir_all(aside).map_err(|error| error.to_string())?;
    owner_only(aside);
    for suffix in ["", "-wal", "-shm"] {
        let from = state_dir.join(format!("{DB_FILE}{suffix}"));
        if from.exists() {
            std::fs::rename(&from, aside.join(format!("{DB_FILE}{suffix}"))).map_err(|error| error.to_string())?;
        }
    }
    if !aside.join(DB_FILE).is_file() {
        return Err("hub install: this gateway has no database to set aside".into());
    }
    Ok(())
}

/// The database set aside put back in its place.
fn put_back(state_dir: &Path, aside: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(state_dir.join(format!("{DB_FILE}{suffix}")));
    }
    for suffix in ["", "-wal", "-shm"] {
        let from = aside.join(format!("{DB_FILE}{suffix}"));
        if from.exists() {
            let _ = std::fs::rename(&from, state_dir.join(format!("{DB_FILE}{suffix}")));
        }
    }
    let _ = std::fs::remove_dir(aside);
}

/// A file or folder moved: renamed, else copied and the original removed (another disk).
fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_all(from, to)?;
    if from.is_dir() {
        std::fs::remove_dir_all(from)
    } else {
        std::fs::remove_file(from)
    }
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    if meta.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_all(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else if meta.file_type().is_symlink() {
        Ok(())
    } else {
        std::fs::copy(from, to).map(drop)
    }
}

/// This gateway's own parts from its own database (`own`) into the snapshot's (`home`): its local settings, its own
/// secrets, its id, its folders; the home's epoch is the move's.
fn keep_own(home: &Path, own: &Path, install: &Install) -> Result<(), String> {
    let connection = Connection::open(home).map_err(|error| error.to_string())?;
    attach(&connection, own)?;
    let settings = in_list(LOCAL_SETTINGS.iter().copied());
    let run = || -> rusqlite::Result<()> {
        keep_rows(&connection, "settings", &format!("key IN ({settings})"))?;
        keep_rows(&connection, "secrets", &prefixes("id", &OWN_SECRETS))?;
        keep_rows(&connection, "state", &format!("kind = '{OWN_ID}' AND device = ''"))?;
        for table in OWN_TABLES {
            keep_rows(&connection, table, "1")?;
        }
        set_setting(&connection, "hub_epoch", &serde_json::json!(install.epoch))?;
        drop_own_entry(&connection)?;
        // The hub is here now: a step-down of before («Вернуть хаб сюда») is over.
        connection.execute("DELETE FROM main.settings WHERE key = 'hub_moved'", [])?;
        Ok(())
    };
    let result = run();
    let _ = connection.execute_batch("DETACH DATABASE own");
    result.map_err(|error| error.to_string())
}

fn attach(connection: &Connection, other: &Path) -> Result<(), String> {
    connection
        .execute("ATTACH DATABASE ?1 AS own", params![other.to_string_lossy()])
        .map(drop)
        .map_err(|error| error.to_string())
}

/// `'a', 'b'` for SQL: the names are this program's own, quotes doubled all the same.
fn in_list<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names.map(|name| format!("'{}'", name.replace('\'', "''"))).collect::<Vec<_>>().join(", ")
}

/// `column` starting with one of the prefixes, for SQL.
fn prefixes(column: &str, prefixes: &[&str]) -> String {
    let parts: Vec<String> = prefixes
        .iter()
        .map(|prefix| format!("substr({column}, 1, {}) = '{}'", prefix.chars().count(), prefix.replace('\'', "''")))
        .collect();
    format!("({})", parts.join(" OR "))
}

fn columns(connection: &Connection, schema: &str, table: &str) -> rusqlite::Result<Vec<String>> {
    let mut statement = connection.prepare(&format!("PRAGMA {schema}.table_info({table})"))?;
    let names = statement.query_map([], |row| row.get::<_, String>(1))?;
    names.collect()
}

/// The rows of `table` that `filter` picks, taken from `own` into `main`: the same rows of `main` replaced. Only the
/// columns both have: one side may be a build newer than the other. A table either side lacks is passed by.
fn keep_rows(connection: &Connection, table: &str, filter: &str) -> rusqlite::Result<usize> {
    let (main, own) = (columns(connection, "main", table)?, columns(connection, "own", table)?);
    if main.is_empty() || own.is_empty() {
        return Ok(0);
    }
    let shared: Vec<String> =
        main.into_iter().filter(|column| own.contains(column)).map(|column| format!("\"{column}\"")).collect();
    let list = shared.join(", ");
    connection.execute(&format!("DELETE FROM main.\"{table}\" WHERE {filter}"), [])?;
    connection.execute(
        &format!("INSERT INTO main.\"{table}\" ({list}) SELECT {list} FROM own.\"{table}\" WHERE {filter}"),
        [],
    )
}

/// The home's helpers list as the old hub kept it names this gateway too, the Турбо it was: a hub is no Турбо of
/// itself (the hand check of 15.12 showed the hub twice, as itself and as «Турбо на связи»). That entry goes, its pin
/// and its key with it; this gateway's own id says which one it is, never its address.
fn drop_own_entry(connection: &Connection) -> rusqlite::Result<()> {
    use rusqlite::OptionalExtension;
    use serde_json::Value;
    let own: Option<String> = connection
        .query_row("SELECT items FROM main.state WHERE kind = ?1 AND device = ''", params![OWN_ID], |row| row.get(0))
        .optional()?;
    let Some(own) = own.and_then(|text| serde_json::from_str::<String>(&text).ok()) else { return Ok(()) };
    let setting = |key: &str| -> rusqlite::Result<Option<Value>> {
        let text: Option<String> = connection
            .query_row("SELECT value FROM main.settings WHERE key = ?1", params![key], |row| row.get(0))
            .optional()?;
        Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
    };
    let Some(Value::Array(list)) = setting("helpers")? else { return Ok(()) };
    let (mine, rest): (Vec<Value>, Vec<Value>) =
        list.into_iter().partition(|entry| entry.get("helperId").and_then(Value::as_str) == Some(own.as_str()));
    if mine.is_empty() {
        return Ok(());
    }
    set_setting(connection, "helpers", &Value::Array(rest))?;
    let ids: Vec<&str> = mine.iter().filter_map(|entry| entry.get("id").and_then(Value::as_str)).collect();
    if let Some(Value::Object(mut pins)) = setting("helper_pins")? {
        pins.retain(|id, _| !ids.contains(&id.as_str()));
        set_setting(connection, "helper_pins", &Value::Object(pins))?;
    }
    for id in ids {
        connection.execute("DELETE FROM main.secrets WHERE id = ?1", params![format!("helper:{id}:key")])?;
    }
    Ok(())
}

fn set_setting(connection: &Connection, key: &str, value: &serde_json::Value) -> rusqlite::Result<usize> {
    connection.execute(
        "INSERT INTO main.settings (key, value, is_default, updated_at) VALUES (?1, ?2, 0, ?3)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value, is_default = 0, updated_at = excluded.updated_at",
        params![key, value.to_string(), now_iso()],
    )
}

// ── The old hub's next start: the step-down ──

/// Where the hub went: the old hub's local setting `hub_moved` once it stepped down.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Moved {
    /// The home's id and its epoch after the move.
    pub home: String,
    pub epoch: u64,
    /// The new hub: its gateway's id, name and the addresses its panel answers at.
    pub to: String,
    pub to_name: String,
    #[serde(default)]
    pub urls: Vec<String>,
    pub at: String,
    /// Where the home's database was set aside, for «Вернуть хаб сюда».
    #[serde(default)]
    pub kept: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub ms: u64,
    #[serde(default)]
    pub told: bool,
    /// The stations that answer here as the usual Alice after the move, by their device's tag: the ones whose voice
    /// went to Yandex before it (docs/plans/self-host.md, 2.3). Any other station is refused here, so a move never sends
    /// the voice of a station in «Ваш ИИ» to Yandex.
    #[serde(default)]
    pub alice: Vec<String>,
    /// The home's folders set aside with its database at the step-down, by their names in the snapshot.
    #[serde(default)]
    pub folders: Vec<String>,
}

/// Where the hub went, on a device that was the hub: its own (`transfer::LOCAL_SETTINGS`).
pub const HUB_MOVED: crate::core::settings::SettingDefinition<Moved> = crate::core::settings::SettingDefinition {
    key: "hub_moved",
    scope: crate::core::settings::SettingScope::Global,
    description: "Куда переехал хаб",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// The old hub after its commit, waiting for the new hub (kept on disk: a start meanwhile waits on, paused).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Waiting {
    #[serde(rename = "move")]
    pub id: String,
    /// The Турбо's entry here.
    pub helper: String,
    pub moved: Moved,
}

/// The commit went: the old hub waits for the new one from now on, through its starts.
pub fn wait_for_new_hub(state_dir: &Path, waiting: &Waiting) -> std::io::Result<()> {
    write_json(&state_dir.join(WAITING), waiting)
}

/// The old hub's wait after its commit, if any.
pub fn waiting(state_dir: &Path) -> Option<Waiting> {
    read_json(&state_dir.join(WAITING))
}

/// The wait is over: the new hub did not take the home, this hub goes on.
pub fn wait_over(state_dir: &Path) {
    let _ = std::fs::remove_file(state_dir.join(WAITING));
}

/// The old hub's word to its next start: step down to `moved`.
pub fn step_down_later(state_dir: &Path, moved: &Moved) -> std::io::Result<()> {
    write_json(&state_dir.join(STEP_DOWN), moved)?;
    wait_over(state_dir);
    Ok(())
}

/// At the start, before the database opens: the old hub that saw the new one's link steps down. Its home's database is
/// set aside as a file (for «Вернуть хаб сюда»); a fresh one takes its own parts only — its local settings and own
/// secrets, the home's name and key (it stays a device of that home), its id, the people who sign in at it, its
/// folders, the stations it let in (their voice still comes here) — and says where the hub went (`hub_moved`).
/// Anything failing puts the home's database back as it was.
pub fn step_down_at_start(state_dir: &Path, config: &Config) -> Result<Option<Moved>, String> {
    let marker = state_dir.join(STEP_DOWN);
    if !marker.is_file() {
        return Ok(None);
    }
    let Some(mut moved) = read_json::<Moved>(&marker) else {
        let _ = std::fs::remove_file(&marker);
        return Err("hub step-down: its word does not read".into());
    };
    let _ = std::fs::remove_file(&marker);
    let stamp = now_iso().replace([':', '.'], "-");
    let kept = state_dir.join(format!("hub-moved-{stamp}"));
    moved.kept = kept.display().to_string();
    let result = (|| -> Result<(), String> {
        set_aside(state_dir, &kept)?;
        drop(Db::open(Some(state_dir)).map_err(|error| error.to_string())?);
        let connection = Connection::open(state_dir.join(DB_FILE)).map_err(|error| error.to_string())?;
        attach(&connection, &kept.join(DB_FILE))?;
        let settings = in_list(LOCAL_SETTINGS.iter().copied().chain(["home_identity"]));
        let run = || -> rusqlite::Result<()> {
            keep_rows(&connection, "settings", &format!("key IN ({settings})"))?;
            keep_rows(&connection, "secrets", &prefixes("id", &OWN_SECRETS))?;
            keep_rows(&connection, "secrets", "id = 'home:key'")?;
            keep_rows(&connection, "state", &format!("kind IN ('{OWN_ID}', '{OWN_HOME}') AND device = ''"))?;
            keep_rows(&connection, "users", "1")?;
            keep_rows(&connection, "user_settings", "1")?;
            // The stations it let in stay let in: a second one would be a new station to a fresh database, refused.
            keep_rows(&connection, "stations", "1")?;
            for table in OWN_TABLES {
                keep_rows(&connection, table, "1")?;
            }
            set_setting(&connection, "hub_epoch", &serde_json::json!(moved.epoch))?;
            set_setting(&connection, "hub_moved", &serde_json::to_value(&moved).unwrap_or_default())?;
            Ok(())
        };
        let result = run();
        let _ = connection.execute_batch("DETACH DATABASE own");
        result.map_err(|error| error.to_string())
    })();
    if let Err(why) = result {
        tracing::error!(target: "home", "hub step-down: failed, the home's database put back: {why}");
        put_back(state_dir, &kept);
        return Err(why);
    }
    // The home's folders go aside with its database: the new hub has them, and here a database that no longer knows
    // the home would take them for leftovers. One that does not move stays where it is, said in the log.
    for name in FOLDERS {
        let Some(target) = folder_path(config, name).filter(|path| path.exists()) else { continue };
        let aside = kept.join("folders").join(name);
        let gone = std::fs::create_dir_all(kept.join("folders")).and_then(|()| move_path(&target, &aside));
        match gone {
            Ok(()) => moved.folders.push(name.to_string()),
            Err(error) => tracing::warn!(target: "home", "hub step-down: the folder {name} stays in place: {error}"),
        }
    }
    write_json(&state_dir.join(STEPPED_DOWN), &moved).map_err(|error| error.to_string())?;
    tracing::info!(target: "home", "hub step-down: the hub is «{}» now; the home's database is in {}", moved.to_name, kept.display());
    Ok(Some(moved))
}

/// The last step-down, when its event is not written yet.
pub fn stepped_down_untold(state_dir: &Path) -> Option<Moved> {
    read_json::<Moved>(&state_dir.join(STEPPED_DOWN)).filter(|moved| !moved.told)
}

pub fn mark_stepped_down_told(state_dir: &Path, mut moved: Moved) {
    moved.told = true;
    let _ = write_json(&state_dir.join(STEPPED_DOWN), &moved);
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let part = PathBuf::from(format!("{}.part", path.display()));
    std::fs::write(&part, serde_json::to_vec_pretty(value).unwrap_or_default())?;
    owner_only(&part);
    std::fs::rename(&part, path)
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// A setting as stored in a database file, unparsed: tests.
#[cfg(test)]
fn stored(path: &Path, key: &str) -> Option<serde_json::Value> {
    use rusqlite::OptionalExtension;
    let connection = Connection::open(path).ok()?;
    let text: Option<String> = connection
        .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |row| row.get(0))
        .optional()
        .ok()
        .flatten();
    text.and_then(|text| serde_json::from_str(&text).ok())
}

#[cfg(test)]
mod tests;
