//! The pictures and files of an agent's card (docs/plans/own-agent/result-cards.md, «Pictures and files», decision 4):
//! DuoWave takes them itself, and the panel shows only DuoWave's copies, never an address an agent gave.
//!
//! - **An `https://` address** is downloaded once, into the work's own folder: `files/work/<id>` in DATA_DIR
//!   (bus/providers/files/places.rs), which no app and no agent sees. Every address on the way, the redirects too, is
//!   resolved here and judged by utils/net_guard.rs, the agent's proxy's judge: nothing in the home network, on this
//!   computer or a station, and none of this computer's own addresses. A name is refused when any one of its addresses
//!   is. The connection then goes to the very addresses judged, so a name cannot turn into another address between the
//!   check and the connection, and for the same reason it goes straight, by no proxy («Выход в интернет» included). No
//!   cookies, no referer, the redirects followed here by hand, five at most.
//! - **A picture** is JPEG, PNG, WebP or GIF by its first bytes, never by the server's word, at most 2 MB, all its way
//!   in 10 seconds. **A file** is a PDF, a picture, CSV, XLSX, DOCX, TXT or MD by its name and, where the kind has
//!   one, by its first bytes, at most 20 MB, in 60 seconds. The size is counted while the bytes come and cut at the
//!   limit. On the station the copies share its few megabytes of files (STATION_ALL_MAX) with everything else.
//! - **A path** is taken from the built-in agent alone, and only in the folders DuoWave shares with its machine: the
//!   home folder's `Agent` and `Projects/<id>`, which the machine sees as `/opt/data/DuoWave/Agent` and
//!   `/opt/data/DuoWave/Projects/<id>`. A picture there is copied into the work's folder, so that a change of the file
//!   does not change the card. A file stays where it is, and «Открыть» opens the agent's own file. Any other path, a
//!   path with `..`, a link out of those folders and every path of another agent are refused with «дайте https-адрес».
//! - **A copy's name** is the given one made safe for every disk and for an address, short, with its kind's extension;
//!   a name taken already gets « (2)».
//! - **The work's folder goes with the work** (`forget`), and at the start the folders of the works no longer kept go
//!   (`sweep`).

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use async_trait::async_trait;
use tokio::io::AsyncWriteExt;
use unicode_normalization::UnicodeNormalization;
use url::{Host, Url};

use super::agent_cards::{Media, Source, Taken};
use crate::bus::address::Address;
use crate::bus::providers::files::{self, path, work_id, Places, Spot, PROJECTS, STATION_ALL_MAX, WORKS};
use crate::utils::net_guard;

/// Where the built-in agent's machine sees the home folder's shared folders: agent-box/init mounts them there.
pub const MACHINE_HOME: &str = "/opt/data/DuoWave";
/// The agent's own folder of the home folder, `files/home/Agent`: `/opt/data/DuoWave/Agent` in its machine.
pub const AGENT_FOLDER: &str = "Agent";
/// The home folder's folders the machine shares, by the names it sees them by: `Agent`, and `Projects` with a
/// project's folder (`files/project/<id>`) in it.
pub const SHARED_FOLDERS: [&str; 2] = [AGENT_FOLDER, PROJECTS];
/// A picture at most.
pub const PICTURE_MAX: u64 = 2 * MB;
/// A file at most.
pub const FILE_MAX: u64 = 20 * MB;
/// A picture's whole way: the addresses judged, the redirects, the bytes.
pub const PICTURE_TIME: Duration = Duration::from_secs(10);
/// A file's whole way.
pub const FILE_TIME: Duration = Duration::from_secs(60);
/// The redirects followed at most.
pub const REDIRECTS_MAX: usize = 5;

const MB: u64 = 1024 * 1024;
/// The first bytes kept to tell a kind by: a PDF may begin with up to this much before its `%PDF-`.
const HEAD: usize = 1024;
/// The longest stem of a copy's name, in characters.
const STEM_MAX: usize = 60;
/// A copy's stem when nothing of the given name is left.
const PICTURE_STEM: &str = "picture";
const FILE_STEM: &str = "file";

/// What each work took already, by the address or the file given: the same thing is not taken twice.
type Remembered = HashMap<String, HashMap<String, Taken>>;

/// Takes the pictures and files of the agents' cards (the `Media` of agent_cards.rs). Made once in the gateway's wiring
/// with the folders' places and a way to this computer's own addresses, and given to the home line
/// (`HomeLine::set_media`); the talk's works call `forget` and `sweep`.
pub struct AgentMedia {
    places: Places,
    /// This computer's own addresses now: the agent's proxy's `own_addresses` on a computer, none on a station.
    own_addresses: fn() -> Vec<IpAddr>,
    taken: Mutex<Remembered>,
    picture_time: Duration,
    file_time: Duration,
    /// The checks alone: a server at 127.0.0.1, by plain http, counts as the internet.
    loopback: bool,
}

/// What is asked for: a picture of the card, or its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    Picture,
    File,
}

impl Want {
    fn max(self) -> u64 {
        match self {
            Want::Picture => PICTURE_MAX,
            Want::File => FILE_MAX,
        }
    }

    fn accept(self) -> &'static str {
        match self {
            Want::Picture => "image/webp,image/png,image/jpeg,image/gif",
            Want::File => "*/*",
        }
    }
}

/// The kinds taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Jpeg,
    Png,
    Webp,
    Gif,
    Pdf,
    Csv,
    Xlsx,
    Docx,
    Txt,
    Md,
}

impl Kind {
    /// The extension a copy of this kind bears.
    fn extension(self) -> &'static str {
        match self {
            Kind::Jpeg => "jpg",
            Kind::Png => "png",
            Kind::Webp => "webp",
            Kind::Gif => "gif",
            Kind::Pdf => "pdf",
            Kind::Csv => "csv",
            Kind::Xlsx => "xlsx",
            Kind::Docx => "docx",
            Kind::Txt => "txt",
            Kind::Md => "md",
        }
    }

    fn picture(self) -> bool {
        matches!(self, Kind::Jpeg | Kind::Png | Kind::Webp | Kind::Gif)
    }

    /// The kind a name's extension says, of the kinds taken.
    fn by_extension(extension: &str) -> Option<Kind> {
        Some(match extension.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" => Kind::Jpeg,
            "png" => Kind::Png,
            "webp" => Kind::Webp,
            "gif" => Kind::Gif,
            "pdf" => Kind::Pdf,
            "csv" => Kind::Csv,
            "xlsx" => Kind::Xlsx,
            "docx" => Kind::Docx,
            "txt" => Kind::Txt,
            "md" => Kind::Md,
            _ => return None,
        })
    }

    /// The picture the first bytes are, whatever a name or a server says. No SVG: it is a text that can run a script.
    fn picture_of(head: &[u8]) -> Option<Kind> {
        if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Kind::Jpeg)
        } else if head.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Kind::Png)
        } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
            Some(Kind::Gif)
        } else if head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP" {
            Some(Kind::Webp)
        } else {
            None
        }
    }

    /// The kind the first bytes tell by themselves: a picture or a PDF. The other kinds need their name.
    fn of_bytes(head: &[u8]) -> Option<Kind> {
        Kind::picture_of(head).or_else(|| Kind::Pdf.fits(head).then_some(Kind::Pdf))
    }

    /// Whether the first bytes agree with the kind: a picture's own magic (any of the four, its extension follows
    /// its bytes), a PDF's `%PDF-`, the ZIP an XLSX and a DOCX are, no zero byte in a text.
    fn fits(self, head: &[u8]) -> bool {
        match self {
            Kind::Jpeg | Kind::Png | Kind::Webp | Kind::Gif => Kind::picture_of(head).is_some(),
            Kind::Pdf => head.windows(5).any(|window| window == b"%PDF-"),
            Kind::Xlsx | Kind::Docx => head.starts_with(b"PK\x03\x04"),
            Kind::Csv | Kind::Txt | Kind::Md => !head.contains(&0),
        }
    }
}

/// The way out to an address on the internet, for what DuoWave takes itself (a card's picture, a page Thinking reads):
/// every address on the way, the redirects too, resolved and judged by utils/net_guard.rs, the connection held to the
/// addresses judged, straight and by no proxy, with no cookies and no referer.
#[derive(Clone, Copy)]
pub struct Guard {
    /// This computer's own addresses now: refused as the home network is.
    pub own_addresses: fn() -> Vec<IpAddr>,
    /// The checks alone: a server at 127.0.0.1, by plain http, counts as the internet.
    pub loopback: bool,
}

impl Guard {
    /// The answer at an address: the redirects followed by hand, each judged before it is reached, five at most; the
    /// address that answered with it.
    pub async fn get(&self, start: Url, accept: &str) -> Result<(Url, reqwest::Response), String> {
        let mut url = start;
        let mut redirects = 0;
        loop {
            // Nothing of a person's goes with the request: no name and password in the address.
            let _ = url.set_username("");
            let _ = url.set_password(None);
            let client = self.client_for(&url).await?;
            let response = client
                .get(url.clone())
                .header(reqwest::header::ACCEPT, accept)
                .send()
                .await
                .map_err(|error| not_downloaded(&url, &error))?;
            if !response.status().is_redirection() {
                return Ok((url, response));
            }
            let next = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|location| location.to_str().ok())
                .and_then(|location| url.join(location).ok())
                .ok_or_else(|| answered(response.status()))?;
            redirects += 1;
            if redirects > REDIRECTS_MAX {
                return Err(crate::tr!("Слишком много переадресаций: больше {most}.", most = REDIRECTS_MAX));
            }
            url = next;
        }
    }

    /// A client for one address: its scheme checked, its host's addresses judged, and its connection held to them.
    async fn client_for(&self, url: &Url) -> Result<reqwest::Client, String> {
        let plain_here =
            self.loopback && url.scheme() == "http" && matches!(url.host(), Some(Host::Ipv4(ip)) if ip.is_loopback());
        if url.scheme() != "https" && !plain_here {
            return Err(not_https(url.as_str()));
        }
        let host = url.host_str().unwrap_or_default().to_string();
        let port = url.port_or_known_default().ok_or_else(|| not_https(url.as_str()))?;
        let ips: Vec<IpAddr> = match url.host() {
            Some(Host::Ipv4(ip)) => vec![IpAddr::V4(ip)],
            Some(Host::Ipv6(ip)) => vec![IpAddr::V6(ip)],
            Some(Host::Domain(name)) => {
                if net_guard::local_name(name) {
                    return Err(at_home(&host));
                }
                let found = tokio::net::lookup_host((name, port))
                    .await
                    .map_err(|error| crate::tr!("Не найти {host}: {error}", host = host, error = error))?;
                found.map(|address| address.ip()).collect()
            }
            None => return Err(not_https(url.as_str())),
        };
        self.judge(&host, &ips)?;
        let mut builder = crate::utils::http::client_builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .referer(false)
            .https_only(!plain_here)
            .dns_resolver(NoLookup);
        if let Some(Host::Domain(name)) = url.host() {
            let addresses: Vec<SocketAddr> = ips.iter().map(|ip| SocketAddr::new(*ip, port)).collect();
            builder = builder.resolve_to_addrs(name, &addresses);
        }
        builder.build().map_err(|error| not_downloaded(url, &error))
    }

    /// Every address of a host judged: none in the home network, on this computer or a station, none of this
    /// computer's own. One refused refuses the host, since the connection may go to any of them.
    pub fn judge(&self, host: &str, ips: &[IpAddr]) -> Result<(), String> {
        if ips.is_empty() {
            return Err(crate::tr!("Не найти {host}: {error}", host = host, error = "no address"));
        }
        let own: Vec<IpAddr> = (self.own_addresses)().into_iter().map(|ip| ip.to_canonical()).collect();
        let refused = |ip: &IpAddr| {
            let ip = ip.to_canonical();
            !(self.loopback && ip.is_loopback()) && (net_guard::refused(ip) || own.contains(&ip))
        };
        if ips.iter().any(refused) {
            return Err(at_home(host));
        }
        Ok(())
    }
}

/// The resolver for every name but the one judged: none. A name the judge has not seen is never looked up.
struct NoLookup;

impl reqwest::dns::Resolve for NoLookup {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let error: Box<dyn std::error::Error + Send + Sync> = format!("{} was not judged", name.as_str()).into();
        Box::pin(std::future::ready(Err::<reqwest::dns::Addrs, _>(error)))
    }
}

/// The bytes of a copy while they come: a hidden file in the work's folder (`.…part`, never listed nor read on the
/// bus), removed unless kept.
struct Part {
    path: PathBuf,
    kept: bool,
}

impl Part {
    fn new(folder: &Path) -> Result<(Part, std::fs::File), String> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        loop {
            let path = folder.join(format!(".{}-{}.part", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return Ok((Part { path, kept: false }, file)),
                // A piece an earlier run left under the same name (sweep takes those away at the start).
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(not_kept(error)),
            }
        }
    }

    /// The bytes kept under a free name of the folder; the name.
    fn keep(mut self, folder: &Path, stem: &str, kind: Kind) -> Result<String, String> {
        let name = reserve(folder, stem, kind)?;
        let at = folder.join(&name);
        if let Err(error) = std::fs::rename(&self.path, &at) {
            let _ = std::fs::remove_file(&at);
            return Err(not_kept(error));
        }
        self.kept = true;
        Ok(name)
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if !self.kept {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

impl AgentMedia {
    /// `own_addresses`: this computer's own addresses as its interfaces say now (`own_agent::proxy::own_addresses`
    /// in duowave-pc); `Vec::new` on a station.
    pub fn new(places: Places, own_addresses: fn() -> Vec<IpAddr>) -> Arc<AgentMedia> {
        Arc::new(AgentMedia {
            places,
            own_addresses,
            taken: Mutex::new(HashMap::new()),
            picture_time: PICTURE_TIME,
            file_time: FILE_TIME,
            loopback: false,
        })
    }

    /// The work's folder goes with the work: what DuoWave took for its cards.
    pub fn forget(&self, work: &str) {
        self.memo().remove(work);
        let Some(folder) = self.places.work(work) else { return };
        match path::remove_any(&folder) {
            Ok(()) => tracing::info!(target: "mcp", "work {work}: the pictures and files of its cards removed"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => tracing::warn!(target: "mcp", "work {work}: its folder is not removed: {error}"),
        }
    }

    /// At the start, with the works still kept: the folders of the others go (a work dropped after its month, or
    /// removed while the gateway was off), and in the kept ones the pieces of a download cut short. How many went.
    pub fn sweep(&self, kept: &HashSet<String>) -> usize {
        let Ok(entries) = std::fs::read_dir(self.places.works()) else { return 0 };
        let mut gone = 0;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let at = entry.path();
            let folder = at.symlink_metadata().is_ok_and(|meta| meta.is_dir());
            if folder && work_id(&name) && kept.contains(&name) {
                for piece in std::fs::read_dir(&at).into_iter().flatten().flatten() {
                    let piece_name = piece.file_name().to_string_lossy().to_string();
                    if piece_name.starts_with('.') && piece_name.ends_with(".part") {
                        let _ = std::fs::remove_file(piece.path());
                    }
                }
                continue;
            }
            match path::remove_any(&at) {
                Ok(()) => gone += 1,
                Err(error) => tracing::warn!(target: "mcp", "the works' folder {name} is not removed: {error}"),
            }
        }
        if gone > 0 {
            tracing::info!(target: "mcp", "{gone} folder(s) of works no longer kept removed");
        }
        gone
    }

    fn memo(&self) -> MutexGuard<'_, Remembered> {
        self.taken.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// What the work took before from the same address or the same unchanged file, while its copy is still there.
    fn remembered(&self, work: &str, key: &str) -> Option<Taken> {
        let taken = self.memo().get(work)?.get(key)?.clone();
        let name = taken.address.rsplit('/').next()?;
        self.places.work(work)?.join(name).is_file().then_some(taken)
    }

    fn remember(&self, work: &str, key: &str, taken: &Taken) {
        self.memo().entry(work.to_string()).or_default().insert(key.to_string(), taken.clone());
    }

    fn folder(&self, work: &str) -> Result<PathBuf, String> {
        self.places.work(work).ok_or_else(|| crate::tr!("Нет папки для работы {work}.", work = work))
    }

    /// The most a new copy may take: its kind's most, and on the station no more than its files have left.
    fn limit(&self, max: u64) -> Result<u64, String> {
        if !self.places.station {
            return Ok(max);
        }
        let used = Places::size_of(&self.places.files);
        match STATION_ALL_MAX.checked_sub(used) {
            Some(left) if left > 0 => Ok(max.min(left)),
            _ => Err(no_room(used)),
        }
    }

    /// Why a copy longer than its limit is not kept: its kind's most, or the station's room.
    fn too_big(&self, max: u64, limit: u64) -> String {
        if limit < max {
            no_room(Places::size_of(&self.places.files))
        } else {
            crate::tr!("файл больше {max} МБ", max = max / MB)
        }
    }

    /// An address downloaded into the work's folder, once: the same address again gets the copy it has.
    async fn download(&self, work: &str, given: &str, want: Want) -> Result<Taken, String> {
        let folder = self.folder(work)?;
        if let Some(taken) = self.remembered(work, given) {
            return Ok(taken);
        }
        let start = Url::parse(given.trim()).map_err(|_| not_https(given))?;
        let time = match want {
            Want::Picture => self.picture_time,
            Want::File => self.file_time,
        };
        let taken = match tokio::time::timeout(time, self.fetch(work, &folder, start, want)).await {
            Ok(taken) => taken?,
            Err(_) => return Err(crate::tr!("Не скачалось за {seconds} с.", seconds = time.as_secs())),
        };
        self.remember(work, given, &taken);
        Ok(taken)
    }

    /// The way to the bytes, address by address, each judged before it is reached; then the bytes, into the work's
    /// folder under a safe name.
    async fn fetch(&self, work: &str, folder: &Path, start: Url, want: Want) -> Result<Taken, String> {
        let guard = Guard { own_addresses: self.own_addresses, loopback: self.loopback };
        let (url, mut response) = guard.get(start.clone(), want.accept()).await?;
        if !response.status().is_success() {
            return Err(answered(response.status()));
        }
        let max = want.max();
        let limit = self.limit(max)?;
        if response.content_length().is_some_and(|length| length > limit) {
            return Err(self.too_big(max, limit));
        }
        let disposition = response
            .headers()
            .get(reqwest::header::CONTENT_DISPOSITION)
            .and_then(|value| disposition_name(&String::from_utf8_lossy(value.as_bytes())));
        std::fs::create_dir_all(folder).map_err(not_kept)?;
        let (part, file) = Part::new(folder)?;
        let mut file = tokio::fs::File::from_std(file);
        let mut head = Vec::with_capacity(HEAD);
        let mut size = 0u64;
        while let Some(chunk) = response.chunk().await.map_err(|error| not_downloaded(&url, &error))? {
            size += chunk.len() as u64;
            if size > limit {
                return Err(self.too_big(max, limit));
            }
            if head.len() < HEAD {
                let take = (HEAD - head.len()).min(chunk.len());
                head.extend_from_slice(&chunk[..take]);
            }
            file.write_all(&chunk).await.map_err(not_kept)?;
        }
        file.flush().await.map_err(not_kept)?;
        drop(file);
        let (kind, stem) = match want {
            Want::Picture => {
                let kind = Kind::picture_of(&head).ok_or_else(not_a_picture)?;
                let stem = name_in(&start).map(|name| split(&name).0.to_string()).unwrap_or_default();
                (kind, safe_stem(&stem, PICTURE_STEM))
            }
            Want::File => {
                let names: Vec<String> = [name_in(&start), name_in(&url), disposition].into_iter().flatten().collect();
                file_kind(&names, &head)?
            }
        };
        let name = part.keep(folder, &stem, kind)?;
        Ok(Taken { address: copy_address(work, &name)?, size: Some(size) })
    }

    /// Every address of a host judged (`Guard::judge`).
    #[cfg(test)]
    fn judge(&self, host: &str, ips: &[IpAddr]) -> Result<(), String> {
        Guard { own_addresses: self.own_addresses, loopback: self.loopback }.judge(host, ips)
    }

    /// Where a path of the built-in agent's machine is in the home folder: the built-in agent's only, in its shared
    /// folders only, a project's folder itself no link out of `Projects`.
    fn agent_spot(&self, given: &str, own: bool) -> Result<(Address, Spot), String> {
        if !own {
            return Err(not_own(given));
        }
        let address = machine_address(given).ok_or_else(|| not_shared(given))?;
        let spot = self.places.spot(&address).ok_or_else(|| not_shared(given))?;
        if spot.kind == files::Kind::Project {
            let inside = path::root(&spot.root)
                .ok()
                .zip(path::root(&self.places.projects()).ok())
                .is_some_and(|(root, projects)| root.starts_with(&projects) && root != projects);
            if !inside {
                return Err(not_in_folders(given));
            }
        }
        Ok((address, spot))
    }

    /// A picture of the built-in agent's folders, copied into the work's folder so that a change of the file does not
    /// change the card; the same file unchanged is not copied twice.
    fn copy_picture(&self, work: &str, given: &str, own: bool) -> Result<Taken, String> {
        let (_, spot) = self.agent_spot(given, own)?;
        let folder = self.folder(work)?;
        let (mut source, _) = path::open(&spot.root, &spot.rest).map_err(|_| not_in_folders(given))?;
        let meta = source.metadata().map_err(|_| not_in_folders(given))?;
        if !meta.is_file() {
            return Err(not_in_folders(given));
        }
        let key = format!("{given}\n{}\n{:?}", meta.len(), meta.modified().ok());
        if let Some(taken) = self.remembered(work, &key) {
            return Ok(taken);
        }
        let limit = self.limit(PICTURE_MAX)?;
        if meta.len() > limit {
            return Err(self.too_big(PICTURE_MAX, limit));
        }
        let mut bytes = Vec::new();
        Read::by_ref(&mut source).take(limit + 1).read_to_end(&mut bytes).map_err(|_| not_in_folders(given))?;
        if bytes.len() as u64 > limit {
            return Err(self.too_big(PICTURE_MAX, limit));
        }
        let kind = Kind::picture_of(&bytes).ok_or_else(not_a_picture)?;
        let stem = spot.rest.last().map(|name| split(name).0.to_string()).unwrap_or_default();
        std::fs::create_dir_all(&folder).map_err(not_kept)?;
        let (part, mut file) = Part::new(&folder)?;
        file.write_all(&bytes).map_err(not_kept)?;
        drop(file);
        let name = part.keep(&folder, &safe_stem(&stem, PICTURE_STEM), kind)?;
        let taken = Taken { address: copy_address(work, &name)?, size: Some(bytes.len() as u64) };
        self.remember(work, &key, &taken);
        Ok(taken)
    }

    /// A file of the built-in agent's folders: it stays where it is, its kind checked by its name and its first bytes
    /// («Открыть» opens it with this computer's own program); the card names it by its home folder's address.
    fn agent_file(&self, given: &str, own: bool) -> Result<Taken, String> {
        let (address, spot) = self.agent_spot(given, own)?;
        let (mut file, _) = path::open(&spot.root, &spot.rest).map_err(|_| not_in_folders(given))?;
        let meta = file.metadata().map_err(|_| not_in_folders(given))?;
        if !meta.is_file() {
            return Err(not_in_folders(given));
        }
        let mut head = Vec::with_capacity(HEAD);
        Read::by_ref(&mut file).take(HEAD as u64).read_to_end(&mut head).map_err(|_| not_in_folders(given))?;
        let name = spot.rest.last().cloned().unwrap_or_default();
        let kind = split(&name).1.as_deref().and_then(Kind::by_extension).ok_or_else(not_taken_kind)?;
        if !kind.fits(&head) {
            return Err(not_inside(&name, kind));
        }
        Ok(Taken { address: address.as_str().to_string(), size: Some(meta.len()) })
    }
}

#[async_trait]
impl Media for AgentMedia {
    async fn picture(&self, work: &str, from: &Source, own: bool) -> Result<Taken, String> {
        match from {
            Source::Address(address) => self.download(work, address, Want::Picture).await,
            Source::Path(given) => self.copy_picture(work, given, own),
        }
    }

    async fn file(&self, work: &str, from: &Source, own: bool) -> Result<Taken, String> {
        match from {
            Source::Address(address) => self.download(work, address, Want::File).await,
            Source::Path(given) => self.agent_file(given, own),
        }
    }
}

/// A path of the built-in agent's machine at its home folder's address: `/opt/data/DuoWave/Agent/films.pdf` is
/// `files/home/Agent/films.pdf`, `/opt/data/DuoWave/Projects/Ремонт/смета.csv` is `files/project/Ремонт/смета.csv`.
/// None for a path elsewhere, a path with `.` or `..`, and a shared folder itself.
pub fn machine_address(path: &str) -> Option<Address> {
    let rest = path.trim().strip_prefix(MACHINE_HOME)?.strip_prefix('/')?;
    let parts: Vec<&str> = rest.split('/').filter(|part| !part.is_empty()).collect();
    if parts.iter().any(|part| *part == "." || *part == "..") {
        return None;
    }
    let address = match parts.as_slice() {
        [AGENT_FOLDER, rest @ ..] if !rest.is_empty() => format!("files/home/{AGENT_FOLDER}/{}", rest.join("/")),
        [PROJECTS, project, rest @ ..] if !rest.is_empty() => format!("files/project/{project}/{}", rest.join("/")),
        _ => return None,
    };
    Address::parse(&address).ok()
}

/// The address of a copy in the work's folder: `files/work/<work>/<name>`.
fn copy_address(work: &str, name: &str) -> Result<String, String> {
    Address::parse(&format!("files/{WORKS}/{work}/{name}")).map(|address| address.as_str().to_string())
}

/// A free name in the folder, taken at once (made there empty, so two copies never get one name): «постер.jpg», else
/// «постер (2).jpg», «постер (3).jpg»…
fn reserve(folder: &Path, stem: &str, kind: Kind) -> Result<String, String> {
    for n in 1..1000 {
        let name = match n {
            1 => format!("{stem}.{}", kind.extension()),
            _ => format!("{stem} ({n}).{}", kind.extension()),
        };
        match std::fs::OpenOptions::new().write(true).create_new(true).open(folder.join(&name)) {
            Ok(_) => return Ok(name),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(not_kept(error)),
        }
    }
    Err(not_kept(std::io::Error::other("no free name")))
}

/// A downloaded file's kind and stem: the first name given (the address's, the last address's, the server's) whose
/// extension is a kind taken, its first bytes agreeing; else the kind its bytes alone tell (a PDF, a picture), under
/// the first name's stem. A picture's extension follows its bytes.
fn file_kind(names: &[String], head: &[u8]) -> Result<(Kind, String), String> {
    for name in names {
        let (stem, extension) = split(name);
        let Some(kind) = extension.as_deref().and_then(Kind::by_extension) else { continue };
        if !kind.fits(head) {
            return Err(not_inside(name, kind));
        }
        let kind = if kind.picture() { Kind::picture_of(head).unwrap_or(kind) } else { kind };
        return Ok((kind, safe_stem(stem, FILE_STEM)));
    }
    let kind = Kind::of_bytes(head).ok_or_else(not_taken_kind)?;
    let stem = names.first().map(|name| split(name).0.to_string()).unwrap_or_default();
    Ok((kind, safe_stem(&stem, FILE_STEM)))
}

/// A name split into its stem and its extension (lower case, 1 to 8 Latin letters or digits); a name without one is
/// all stem.
fn split(name: &str) -> (&str, Option<String>) {
    match name.rsplit_once('.') {
        Some((stem, extension))
            if !stem.is_empty()
                && (1..=8).contains(&extension.len())
                && extension.bytes().all(|byte| byte.is_ascii_alphanumeric()) =>
        {
            (stem, Some(extension.to_ascii_lowercase()))
        }
        _ => (name, None),
    }
}

/// A stem safe on every disk and as a part of an address: composed letters, one line, none of the signs a disk or an
/// address refuses, not hidden, at most 60 characters; `default` when nothing is left.
fn safe_stem(stem: &str, default: &str) -> String {
    let edge = |c: char| c.is_whitespace() || c == '.';
    let kept: String = stem.nfc().filter(|c| !c.is_control() && !r#"/\:*?"<>|"#.contains(*c)).collect();
    let cut: String = kept.trim_matches(edge).chars().take(STEM_MAX).collect();
    let cut = cut.trim_end_matches(edge);
    match cut {
        "" => default.to_string(),
        cut if windows_device(cut) => format!("{cut}_"),
        cut => cut.to_string(),
    }
}

/// A name Windows keeps for a device, whatever its extension: CON, PRN, AUX, NUL, COM1 to COM9, LPT1 to LPT9.
fn windows_device(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit())
}

/// The last part of an address's path, decoded: «постер.jpg» of `https://example.com/img/%D0%BF…jpg?w=300`.
fn name_in(url: &Url) -> Option<String> {
    url.path_segments()?.rev().find(|segment| !segment.is_empty()).map(unescaped).filter(|name| !name.is_empty())
}

/// The file's name a server gives in `Content-Disposition`: `filename*=UTF-8''…` before `filename="…"`, without
/// the folders a name may carry.
fn disposition_name(value: &str) -> Option<String> {
    let mut plain = None;
    for field in value.split(';') {
        let Some((key, raw)) = field.split_once('=') else { continue };
        let raw = raw.trim().trim_matches('"');
        match key.trim().to_ascii_lowercase().as_str() {
            "filename*" => {
                let encoded = raw.splitn(3, '\'').nth(2).unwrap_or(raw);
                let name = unescaped(encoded);
                if !name.is_empty() {
                    plain = Some(name);
                    break;
                }
            }
            "filename" if plain.is_none() && !raw.is_empty() => plain = Some(raw.to_string()),
            _ => {}
        }
    }
    plain.and_then(|name| name.rsplit(['/', '\\']).next().map(str::to_string)).filter(|name| !name.is_empty())
}

/// `%D0%BF` and its like decoded, as an address's path and a server's `filename*` carry a name; a broken escape stays
/// as it is.
fn unescaped(text: &str) -> String {
    let bytes = text.as_bytes();
    let digit = |at: usize| bytes.get(at).and_then(|byte| (*byte as char).to_digit(16));
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match (bytes[at], digit(at + 1), digit(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// An address cut for a refusal's words.
fn short(address: &str) -> String {
    address.chars().take(200).collect()
}

fn not_https(address: &str) -> String {
    crate::tr!("Берём только https-адреса: {address}", address = short(address))
}

fn at_home(host: &str) -> String {
    crate::tr!("{host} в домашней сети или на этом компьютере: оттуда не скачиваем.", host = host)
}

fn not_downloaded(url: &Url, error: &reqwest::Error) -> String {
    crate::tr!(
        "Не скачать {address}: {why}",
        address = short(url.as_str()),
        why = crate::utils::http::why_failed(error)
    )
}

fn answered(status: reqwest::StatusCode) -> String {
    crate::tr!("Сайт ответил {status}.", status = status.as_u16())
}

fn not_own(path: &str) -> String {
    crate::tr!("Путь {path} берём только у встроенного агента: дайте https-адрес.", path = short(path))
}

fn not_shared(path: &str) -> String {
    crate::tr!("Путь {path} не в папках Agent и Projects: дайте https-адрес.", path = short(path))
}

fn not_in_folders(path: &str) -> String {
    crate::tr!("Файла {path} нет в папках агента: дайте https-адрес.", path = short(path))
}

fn not_a_picture() -> String {
    crate::tr!("Это не картинка JPEG, PNG, WebP или GIF.")
}

fn not_taken_kind() -> String {
    crate::tr!("Такие файлы не берём: только PDF, картинки, CSV, XLSX, DOCX, TXT и MD.")
}

fn not_inside(name: &str, kind: Kind) -> String {
    crate::tr!("Внутри «{name}» не {kind}.", name = name, kind = kind.extension().to_uppercase())
}

fn not_kept(error: std::io::Error) -> String {
    crate::tr!("Не сохранить в папку работы: {error}", error = error)
}

fn no_room(used: u64) -> String {
    crate::tr!(
        "на колонке нет памяти под файлы: занято {used} КБ из {max} КБ",
        used = used / 1024,
        max = STATION_ALL_MAX / 1024
    )
}

#[cfg(test)]
impl AgentMedia {
    /// For the checks: a server at 127.0.0.1 by plain http counts as the internet, and the waits are `time`.
    fn for_tests(places: Places, time: Duration) -> AgentMedia {
        AgentMedia {
            places,
            own_addresses: Vec::new,
            taken: Mutex::new(HashMap::new()),
            picture_time: time,
            file_time: time,
            loopback: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

    fn places(dir: &Path) -> Places {
        Places::new(&dir.join("data"), &dir.join("content"), false).with_home(Some(dir.join("DuoWave")))
    }

    fn png(size: usize) -> Vec<u8> {
        let mut bytes = PNG.to_vec();
        bytes.resize(size, 7);
        bytes
    }

    /// The names in a folder, the hidden ones too, in order.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().to_string()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }

    fn reply(status: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
        let mut head = format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        let mut out = head.into_bytes();
        out.extend_from_slice(body);
        out
    }

    /// The test server's answer to a path.
    fn answer(target: &str) -> Vec<u8> {
        let image = [("Content-Type", "image/png")];
        match target {
            "/cat.png" | "/a/poster.png" | "/b/poster.png" | "/%D0%BF%D0%BE%D1%81%D1%82%D0%B5%D1%80.png" => {
                reply("200 OK", &image, &png(100))
            }
            // A GIF the server calls a page: a GIF all the same.
            "/cat.gif" => reply("200 OK", &[("Content-Type", "text/html")], b"GIF89a\x01\x00\x01\x00"),
            // An SVG the server calls a PNG: no picture.
            "/svg.png" => reply("200 OK", &image, b"<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"/>"),
            // 3 MB without their length said: the connection's end ends them.
            "/big.png" => {
                let mut out = b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n".to_vec();
                out.extend(png(3 * MB as usize));
                out
            }
            "/said-big.png" => {
                b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 3145728\r\nConnection: close\r\n\r\n"
                    .to_vec()
            }
            "/hop" => reply("302 Found", &[("Location", "/cat.png")], b""),
            "/loop" => reply("302 Found", &[("Location", "/loop")], b""),
            "/to-home" => reply("302 Found", &[("Location", "https://192.168.1.1/cat.png")], b""),
            "/to-name" => reply("307 Temporary Redirect", &[("Location", "https://printer.local/cat.png")], b""),
            "/to-plain" => reply("301 Moved Permanently", &[("Location", "http://example.com/cat.png")], b""),
            "/films" => reply(
                "200 OK",
                &[
                    ("Content-Type", "application/octet-stream"),
                    (
                        "Content-Disposition",
                        "attachment; filename=\"films.pdf\"; filename*=UTF-8''%D0%A4%D0%B8%D0%BB%D1%8C%D0%BC%D1%8B.pdf",
                    ),
                ],
                b"%PDF-1.7\n%films\n",
            ),
            "/fake.pdf" => reply("200 OK", &[("Content-Type", "application/pdf")], b"<html>not found</html>"),
            "/run.sh" => reply("200 OK", &[], b"#!/bin/sh\necho hi\n"),
            "/data.csv" => reply("200 OK", &[], b"a,b\n1,2\n"),
            "/table.xlsx" => reply("200 OK", &[], b"PK\x03\x04 the rest of a table"),
            "/text.xlsx" => reply("200 OK", &[], b"a,b\n1,2\n"),
            _ => reply("404 Not Found", &[], b""),
        }
    }

    /// A server at 127.0.0.1 for the checks: a request a connection, each path its answer; `/slow` never answers.
    async fn server() -> SocketAddr {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut head = Vec::new();
                    let mut buffer = [0u8; 1024];
                    while !head.windows(4).any(|window| window == b"\r\n\r\n") && head.len() < 16 * 1024 {
                        match stream.read(&mut buffer).await {
                            Ok(0) | Err(_) => return,
                            Ok(read) => head.extend_from_slice(&buffer[..read]),
                        }
                    }
                    let request = String::from_utf8_lossy(&head).to_string();
                    let target = request.split_whitespace().nth(1).unwrap_or("/").to_string();
                    if target == "/slow" {
                        tokio::time::sleep(Duration::from_secs(30)).await;
                        return;
                    }
                    let _ = stream.write_all(&answer(&target)).await;
                    let _ = stream.shutdown().await;
                });
            }
        });
        at
    }

    fn address(at: SocketAddr, path: &str) -> Source {
        Source::Address(format!("http://{at}{path}"))
    }

    #[tokio::test]
    async fn only_https_and_nothing_of_the_home_or_this_computer() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        // 8.8.4.4 stands for an address of this computer's own: refused before anything is reached.
        let media = AgentMedia::new(places.clone(), || vec!["8.8.4.4".parse().unwrap()]);
        for given in [
            "http://example.com/cat.png",
            "ftp://example.com/cat.png",
            "file:///etc/passwd",
            "data:image/png;base64,iVBORw0KGgo=",
            "cat.png",
        ] {
            let why = media.picture("7", &Source::Address(given.into()), true).await.unwrap_err();
            assert!(why.contains("https"), "{given}: {why}");
        }
        for given in [
            "https://192.168.1.1/cat.png",
            "https://10.0.0.7/cat.png",
            "https://100.64.0.1/cat.png",
            "https://127.0.0.1/cat.png",
            "https://2130706433/cat.png",
            "https://169.254.169.254/latest/meta-data",
            "https://[::1]/cat.png",
            "https://[fd00::1]/cat.png",
            "https://[::ffff:192.168.1.1]/cat.png",
            "https://localhost/cat.png",
            "https://printer.local/cat.png",
            "https://router.home.arpa./cat.png",
            "https://8.8.4.4/cat.png",
        ] {
            let why = media.file("7", &Source::Address(given.into()), true).await.unwrap_err();
            assert!(why.contains("в домашней сети"), "{given}: {why}");
        }
        assert!(!places.works().exists(), "nothing taken, no folder made");
        // The judge of the addresses a name has: one refused refuses them all.
        let judge = |ips: &[&str]| {
            let ips: Vec<IpAddr> = ips.iter().map(|ip| ip.parse().unwrap()).collect();
            media.judge("example.com", &ips)
        };
        assert!(judge(&["93.184.215.14", "2606:2800:21f:cb07:6820:80da:af6b:8b2c"]).is_ok());
        assert!(judge(&["93.184.215.14", "192.168.1.20"]).is_err());
        assert!(judge(&["93.184.215.14", "8.8.4.4"]).is_err(), "this computer's own");
        assert!(judge(&[]).is_err());
    }

    #[tokio::test]
    async fn a_picture_is_known_by_its_bytes_and_taken_once() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        let media = AgentMedia::for_tests(places.clone(), Duration::from_secs(10));
        let at = server().await;
        let taken = media.picture("7", &address(at, "/cat.png"), false).await.unwrap();
        assert_eq!(taken, Taken { address: "files/work/7/cat.png".into(), size: Some(100) });
        assert_eq!(std::fs::read(places.works().join("7/cat.png")).unwrap(), png(100));
        assert_eq!(media.picture("7", &address(at, "/cat.png"), false).await.unwrap(), taken, "downloaded once");
        let gif = media.picture("7", &address(at, "/cat.gif"), false).await.unwrap();
        assert_eq!(gif.address, "files/work/7/cat.gif", "by its bytes, not by the server's word");
        let why = media.picture("7", &address(at, "/svg.png"), false).await.unwrap_err();
        assert!(why.contains("не картинка"), "{why}");
        let named = media.picture("7", &address(at, "/%D0%BF%D0%BE%D1%81%D1%82%D0%B5%D1%80.png"), false).await;
        assert_eq!(named.unwrap().address, "files/work/7/постер.png");
        // Taken again after it was removed: downloaded anew.
        std::fs::remove_file(places.works().join("7/cat.png")).unwrap();
        assert_eq!(media.picture("7", &address(at, "/cat.png"), false).await.unwrap(), taken);
        assert_eq!(names(&places.works().join("7")), ["cat.gif", "cat.png", "постер.png"], "no piece left behind");
    }

    #[tokio::test]
    async fn every_address_on_the_way_is_judged() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        let media = AgentMedia::for_tests(places.clone(), Duration::from_secs(10));
        let at = server().await;
        assert_eq!(media.picture("7", &address(at, "/hop"), false).await.unwrap().address, "files/work/7/hop.png");
        for (path, words) in [
            ("/to-home", "в домашней сети"),
            ("/to-name", "в домашней сети"),
            ("/to-plain", "https"),
            ("/loop", "переадресаций"),
            ("/missing.png", "404"),
        ] {
            let why = media.picture("7", &address(at, path), false).await.unwrap_err();
            assert!(why.contains(words), "{path}: {why}");
        }
        assert_eq!(names(&places.works().join("7")), ["hop.png"]);
    }

    #[tokio::test]
    async fn the_size_is_cut_while_the_bytes_come() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        let media = AgentMedia::for_tests(places.clone(), Duration::from_secs(10));
        let at = server().await;
        let why = media.picture("7", &address(at, "/big.png"), false).await.unwrap_err();
        assert!(why.contains("больше 2 МБ"), "{why}");
        let why = media.picture("7", &address(at, "/said-big.png"), false).await.unwrap_err();
        assert!(why.contains("больше 2 МБ"), "its length said: refused before its bytes: {why}");
        assert_eq!(names(&places.works().join("7")), Vec::<String>::new(), "nothing of it kept");
        // As a file the same picture fits: a file may be 20 MB.
        let file = media.file("7", &address(at, "/big.png"), false).await.unwrap();
        assert_eq!(file, Taken { address: "files/work/7/big.png".into(), size: Some(3 * MB) });
    }

    #[tokio::test]
    async fn a_download_has_its_time() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        let media = AgentMedia::for_tests(places.clone(), Duration::from_secs(1));
        let at = server().await;
        let started = std::time::Instant::now();
        let why = media.picture("7", &address(at, "/slow"), false).await.unwrap_err();
        assert!(why.contains("за 1 с"), "{why}");
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(names(&places.works().join("7")), Vec::<String>::new());
    }

    #[tokio::test]
    async fn a_file_is_known_by_its_name_and_its_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        let media = AgentMedia::for_tests(places.clone(), Duration::from_secs(10));
        let at = server().await;
        let films = media.file("7", &address(at, "/films"), false).await.unwrap();
        assert_eq!(films, Taken { address: "files/work/7/Фильмы.pdf".into(), size: Some(16) });
        assert_eq!(media.file("7", &address(at, "/data.csv"), false).await.unwrap().address, "files/work/7/data.csv");
        let table = media.file("7", &address(at, "/table.xlsx"), false).await.unwrap();
        assert_eq!(table.address, "files/work/7/table.xlsx");
        for (path, words) in [("/fake.pdf", "не PDF"), ("/text.xlsx", "не XLSX"), ("/run.sh", "не берём")] {
            let why = media.file("7", &address(at, path), false).await.unwrap_err();
            assert!(why.contains(words), "{path}: {why}");
        }
        assert_eq!(names(&places.works().join("7")), ["data.csv", "table.xlsx", "Фильмы.pdf"]);
    }

    #[tokio::test]
    async fn a_name_taken_gets_its_number() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        let media = AgentMedia::for_tests(places.clone(), Duration::from_secs(10));
        let at = server().await;
        let first = media.picture("7", &address(at, "/a/poster.png"), false).await.unwrap();
        let second = media.picture("7", &address(at, "/b/poster.png"), false).await.unwrap();
        assert_eq!(
            (first.address.as_str(), second.address.as_str()),
            ("files/work/7/poster.png", "files/work/7/poster (2).png")
        );
        let folder = places.works().join("8");
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(reserve(&folder, "смета", Kind::Csv).unwrap(), "смета.csv");
        assert_eq!(reserve(&folder, "смета", Kind::Csv).unwrap(), "смета (2).csv");
        assert_eq!(reserve(&folder, "смета", Kind::Pdf).unwrap(), "смета.pdf");
    }

    #[tokio::test]
    async fn the_station_keeps_its_few_megabytes() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), true);
        std::fs::create_dir_all(places.files.join("home/Photos")).unwrap();
        std::fs::write(places.files.join("home/Photos/big.jpg"), vec![0u8; STATION_ALL_MAX as usize - 50]).unwrap();
        let media = AgentMedia::for_tests(places.clone(), Duration::from_secs(10));
        let at = server().await;
        let why = media.picture("7", &address(at, "/cat.png"), false).await.unwrap_err();
        assert!(why.contains("на колонке нет памяти"), "{why}");
    }

    #[test]
    fn a_kind_is_told_by_its_first_bytes() {
        assert_eq!(Kind::picture_of(b"\xFF\xD8\xFF\xE0\x00\x10JFIF"), Some(Kind::Jpeg));
        assert_eq!(Kind::picture_of(PNG), Some(Kind::Png));
        assert_eq!(Kind::picture_of(b"GIF87a"), Some(Kind::Gif));
        assert_eq!(Kind::picture_of(b"RIFF\x10\x00\x00\x00WEBPVP8 "), Some(Kind::Webp));
        assert_eq!(Kind::picture_of(b"RIFF\x10\x00\x00\x00WAVEfmt "), None);
        assert_eq!(Kind::picture_of(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"), None);
        assert_eq!(Kind::picture_of(b""), None);
        assert!(Kind::Pdf.fits(b"\r\n\r\n%PDF-1.4"));
        assert!(!Kind::Pdf.fits(b"<html>"));
        assert!(Kind::Docx.fits(b"PK\x03\x04") && !Kind::Docx.fits(b"%PDF-1.4"));
        assert!(Kind::Csv.fits(b"a;b\n") && !Kind::Txt.fits(b"MZ\x90\x00\x03\x00"));
        let names = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let pdf = b"%PDF-1.7";
        assert_eq!(file_kind(&names(&["report.php", "x", "Отчёт.pdf"]), pdf), Ok((Kind::Pdf, "Отчёт".into())));
        assert_eq!(file_kind(&names(&["download"]), pdf), Ok((Kind::Pdf, "download".into())));
        assert_eq!(file_kind(&names(&["photo.png"]), b"\xFF\xD8\xFF\xE0"), Ok((Kind::Jpeg, "photo".into())));
        assert_eq!(file_kind(&names(&["notes.MD"]), b"# notes"), Ok((Kind::Md, "notes".into())));
        assert_eq!(file_kind(&[], pdf), Ok((Kind::Pdf, "file".into())));
        assert!(file_kind(&names(&["a.pdf"]), b"<html>").unwrap_err().contains("не PDF"));
        assert!(file_kind(&names(&["setup.exe"]), b"MZ\x90\x00").unwrap_err().contains("не берём"));
        assert!(file_kind(&names(&["notes"]), b"plain words").unwrap_err().contains("не берём"));
    }

    #[test]
    fn names_are_safe_and_short() {
        assert_eq!(split("Отчёт.PDF"), ("Отчёт", Some("pdf".into())));
        assert_eq!(split("archive.tar.gz"), ("archive.tar", Some("gz".into())));
        assert_eq!(split(".bashrc"), (".bashrc", None));
        assert_eq!(split("a.not an extension"), ("a.not an extension", None));
        assert_eq!(safe_stem("..", "file"), "file");
        assert_eq!(safe_stem(" .hidden. ", "file"), "hidden");
        assert_eq!(safe_stem("a:b*c?d\"e<f>g|h\\i/j", "file"), "abcdefghij");
        assert_eq!(safe_stem("two\nlines\t", "file"), "twolines");
        assert_eq!(safe_stem("CON", "file"), "CON_");
        assert_eq!(safe_stem("com7", "file"), "com7_");
        assert_eq!(safe_stem("и\u{306}", "file"), "й", "composed");
        assert_eq!(safe_stem(&"я".repeat(80), "file").chars().count(), 60);
        assert_eq!(unescaped("%D0%BF%zz%2"), "п%zz%2");
        assert_eq!(disposition_name("attachment; filename=\"report.pdf\""), Some("report.pdf".into()));
        assert_eq!(
            disposition_name("attachment; filename*=UTF-8''%D0%A4.pdf; filename=\"F.pdf\""),
            Some("Ф.pdf".into())
        );
        assert_eq!(disposition_name("attachment; filename=\"../../etc/x.pdf\""), Some("x.pdf".into()));
        assert_eq!(disposition_name("inline"), None);
        let url = Url::parse("https://example.com/img/%D0%BF.jpg?w=300#top").unwrap();
        assert_eq!(name_in(&url), Some("п.jpg".into()));
        assert_eq!(name_in(&Url::parse("https://example.com/").unwrap()), None);
    }

    #[test]
    fn the_machines_paths_are_the_home_folders_addresses() {
        let at = |path: &str| machine_address(path).map(|address| address.as_str().to_string());
        assert_eq!(at("/opt/data/DuoWave/Agent/films.pdf").as_deref(), Some("files/home/Agent/films.pdf"));
        assert_eq!(at("/opt/data/DuoWave/Agent//out/a.png").as_deref(), Some("files/home/Agent/out/a.png"));
        assert_eq!(
            at("/opt/data/DuoWave/Projects/Ремонт/план/смета.csv").as_deref(),
            Some("files/project/Ремонт/план/смета.csv")
        );
        for path in [
            "/opt/data/DuoWave/Agent",
            "/opt/data/DuoWave/Agent/",
            "/opt/data/DuoWave/Projects/Ремонт",
            "/opt/data/DuoWave/Photos/a.jpg",
            "/opt/data/DuoWave/Agent/../secret.png",
            "/opt/data/DuoWave/Agent/./a.png",
            "/opt/data/DuoWaveX/Agent/a.png",
            "/opt/data/DuoWave",
            "/etc/passwd",
            "opt/data/DuoWave/Agent/a.png",
            "/opt/data/DuoWave/Agent/a\\b.png",
        ] {
            assert_eq!(at(path), None, "{path}");
        }
    }

    #[tokio::test]
    async fn the_built_in_agents_folders_and_no_other_path() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        let home = places.home.clone();
        std::fs::create_dir_all(home.join("Agent/out")).unwrap();
        std::fs::create_dir_all(home.join("Projects/Ремонт")).unwrap();
        std::fs::write(home.join("Agent/films.pdf"), b"%PDF-1.7 films").unwrap();
        std::fs::write(home.join("Agent/out/poster.png"), png(40)).unwrap();
        std::fs::write(home.join("Agent/run.command"), b"#!/bin/sh\n").unwrap();
        std::fs::write(home.join("Agent/fake.pdf"), b"<html>").unwrap();
        std::fs::write(home.join("Projects/Ремонт/смета.csv"), b"a,b\n").unwrap();
        std::fs::write(dir.path().join("secret.png"), png(40)).unwrap();
        let media = AgentMedia::new(places.clone(), Vec::new);
        let path = |rest: &str| Source::Path(format!("{MACHINE_HOME}/{rest}"));
        // A file stays where it is: the card names it by its home folder's address.
        let films = media.file("7", &path("Agent/films.pdf"), true).await.unwrap();
        assert_eq!(films, Taken { address: "files/home/Agent/films.pdf".into(), size: Some(14) });
        let estimate = media.file("7", &path("Projects/Ремонт/смета.csv"), true).await.unwrap();
        assert_eq!(estimate.address, "files/project/Ремонт/смета.csv");
        assert!(media.file("7", &path("Agent/run.command"), true).await.unwrap_err().contains("не берём"));
        assert!(media.file("7", &path("Agent/fake.pdf"), true).await.unwrap_err().contains("не PDF"));
        assert!(!places.works().join("7").exists(), "a file that stays makes no copy");
        // A picture is copied: a change of the file does not change the card, and the changed one is copied anew.
        let poster = media.picture("7", &path("Agent/out/poster.png"), true).await.unwrap();
        assert_eq!(poster, Taken { address: "files/work/7/poster.png".into(), size: Some(40) });
        assert_eq!(media.picture("7", &path("Agent/out/poster.png"), true).await.unwrap(), poster);
        std::fs::write(home.join("Agent/out/poster.png"), png(41)).unwrap();
        assert_eq!(std::fs::read(places.works().join("7/poster.png")).unwrap(), png(40));
        let changed = media.picture("7", &path("Agent/out/poster.png"), true).await.unwrap();
        assert_eq!(changed.address, "files/work/7/poster (2).png");
        assert!(media.picture("7", &path("Agent/films.pdf"), true).await.unwrap_err().contains("не картинка"));
        // Refused, with the words the agent gets: another agent's path, `..`, other folders, a folder, nothing there,
        // a hidden file.
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut refused = vec![
            (path("Agent/films.pdf"), false),
            (path("Agent/../secret.png"), true),
            (path("Photos/a.png"), true),
            (path("Agent"), true),
            (path("Projects/Ремонт"), true),
            (path("Agent/out"), true),
            (path("Agent/nothing.png"), true),
            (path("Agent/.poster.png"), true),
            (Source::Path("/etc/passwd".into()), true),
        ];
        #[cfg(unix)]
        {
            // A link out of the folders, and a project's folder that is a link out of Projects.
            std::os::unix::fs::symlink(dir.path().join("secret.png"), home.join("Agent/link.png")).unwrap();
            std::os::unix::fs::symlink(dir.path(), home.join("Projects/away")).unwrap();
            refused.push((path("Agent/link.png"), true));
            refused.push((path("Projects/away/secret.png"), true));
        }
        for (source, own) in &refused {
            let why = media.picture("7", source, *own).await.unwrap_err();
            assert!(why.contains("дайте https-адрес"), "{source:?}: {why}");
            let why = media.file("7", source, *own).await.unwrap_err();
            assert!(why.contains("дайте https-адрес"), "{source:?}: {why}");
        }
        assert_eq!(names(&places.works().join("7")), ["poster (2).png", "poster.png"]);
    }

    #[test]
    fn a_works_folder_goes_with_the_work() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        let media = AgentMedia::new(places.clone(), Vec::new);
        for work in ["7", "8", "9"] {
            std::fs::create_dir_all(places.works().join(work)).unwrap();
            std::fs::write(places.works().join(work).join("a.png"), png(20)).unwrap();
        }
        std::fs::write(places.works().join("8/.1-1.part"), b"cut short").unwrap();
        std::fs::write(places.works().join("stray.txt"), b"x").unwrap();
        std::fs::create_dir_all(places.works().join("not an id")).unwrap();
        std::fs::create_dir_all(home_photos(&places)).unwrap();
        media.forget("7");
        assert!(!places.works().join("7").exists());
        media.forget("7");
        media.forget("../DuoWave");
        let kept: HashSet<String> = ["8".to_string(), "10".to_string()].into();
        assert_eq!(media.sweep(&kept), 3, "9, a stray file, a folder no work bears");
        assert_eq!(names(&places.works()), ["8"]);
        assert_eq!(names(&places.works().join("8")), ["a.png"], "a piece cut short goes, the copies stay");
        assert!(home_photos(&places).is_dir(), "nothing outside the works' folders is touched");
        assert_eq!(AgentMedia::new(Places::new(&dir.path().join("none"), dir.path(), false), Vec::new).sweep(&kept), 0);
    }

    fn home_photos(places: &Places) -> PathBuf {
        places.home.join("Photos")
    }
}
