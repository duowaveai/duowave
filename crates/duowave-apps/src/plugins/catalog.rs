//! The packages' catalog (docs/plans/characters.md, sections 2 and 4): one feed for every kind of package —
//! characters first — as static files on our site, read when the panel opens the catalog and not more often than
//! every 6 hours, with its ETag. Its last good copy and the previews it names live in `DATA_DIR/packages-catalog/`:
//! without the network the panel sees that copy, and the site never learns who looks at what. A feed that does not
//! parse leaves the copy before it in place and says why.
//!
//! The feed comes from PACKAGES_FEED_URL, else the one built in at release (DUOWAVE_PACKAGES_FEED); `off` keeps the
//! gateway off the network for it, and so does the owner's switch (setting `packages_catalog`). HTTPS only (HTTP for
//! this computer, to try a catalog), and every file it names from the same origin. Nothing installs by itself: a
//! person with the right presses the button. The one exception is the shelf (`update_shelf`): a system package of
//! data («Рецепты») takes its newer version from the signed main feed by itself and stays a system one. Until the catalog is signed (stage 8), plugins and apps in it are listed
//! and never installed — only packages without code.
//!
//! The main feed may name extra feeds (`feeds`, up to 4: docs/plans/catalog-feeds.md) — our store, a partner's. Each is
//! read after it, into its own folder `packages-catalog/feeds/<name by its address>/` with its own ETag and state; a
//! feed the main one no longer names goes with its copy. Their packages come after the main's, in the main's order,
//! and an id an earlier feed has is not taken from a later one. Every file from the package's own feed's origin;
//! `verified` only when the main feed's declaration allows it; code from them only when the signed main feed pinned
//! that very archive by its hash (`recommends`, `code_allowed`). Only the main feed names feeds: an extra feed's own `feeds` are not followed.
//!
//! Own sources (docs/plans/custom-feeds.md): feeds the admin adds here by a link, after a warning — read after the
//! main feed's, kept in `packages-catalog/sources.json` (up to 4), vouched for and given code only by the main feed's
//! pin of the very archive (the YouTube app of a separate feed, docs/plugins/apps/youtube-turbo.md). One that answers 404
//! or 410 is closed: its copy goes and what was installed from it is hidden.
//!
//! The demo feed (owner 22.11): a release may carry one more feed's address, DUOWAVE_DEMO_FEED — a secret of the
//! release build, never in the code or the public repository. A gateway puts it among its own sources once, by itself,
//! the first time its catalog starts (mark `demo-seeded` beside `sources.json`): every new home has the demo
//! characters without typing a link, and the admin removes it like any own source — it does not come back.
//!
//! Mirrors (docs/plans/package-mirror.md, utils/mirrors.rs): the extra feeds and the own sources, their archives and
//! previews may also come from a mirror when their own host fails or stalls. The address stays the feed's own
//! everywhere; only the bytes come from elsewhere, and they are checked as if they came from the feed. Only the feed's
//! own host closes an own source (404, 410): a mirror without the feed (404) is a mirror behind, and its 410 says the
//! feed was closed where it copies from. The main feed is read from its own host only (owner, 24.11).
//!
//! A feed may say a package is `hidden`: it is not listed or installed, and the installed one that came from that very
//! feed is hidden here (registry `hidden`) — not listed, its code off, its characters not offered — until the feed
//! stops saying so.
//!
//! A feed may also keep a whole package out of sight (`unlisted: true`): it installs as any other, but the catalog's
//! view and the voice leave it out unless the admin turned on the hidden developer option «Показывать скрытые пакеты»
//! (setting packages.show_hidden), or it is installed here — then its card and updates are the household's.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::Digest;

use super::catalog_pages::{self, Wanted};
use super::controller::{PackageView, PlacementNow, PluginHost};
use super::install::{self, Expected, MAX_ARCHIVE};
use super::manifest::{
    agent_card, author_of, valid_id, AgentCard, Author, PackageKind, Permission, HOST_API, MAX_LICENSE,
};
use super::registry;
use crate::config::PluginsConfig;
use crate::core::availability::Placement;
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::mcp::mcp_cards::{Card, Later, Source};
use crate::platform::http::ApiError;
use crate::settings::definitions::{PACKAGES_CATALOG, PACKAGES_SHOW_HIDDEN};
use crate::settings::SettingsService;
use crate::storage::Db;
use crate::utils::mirrors::{self, Mirrors};
use crate::utils::time::now_iso;

/// The feed built into a release; none in a local build.
const BUILT_IN_FEED: Option<&str> = option_env!("DUOWAVE_PACKAGES_FEED");
/// The demo feed a release puts among the own sources once; none in a local build.
const BUILT_IN_DEMO: Option<&str> = option_env!("DUOWAVE_DEMO_FEED");
/// Beside `sources.json`: the demo feed was put there once — removed, it is not put again.
const DEMO_MARK: &str = "demo-seeded";
/// The feed format this gateway reads.
pub const FEED_FORMAT: u64 = 1;
/// The feed is read again after this long.
const FRESH: Duration = Duration::from_secs(6 * 3600);
/// The system packages that take a newer signed version from the catalog by themselves (the shelf, stage 6 of
/// docs/plans/widgets-apps.md); other built-ins later.
const SHELF_KINDS: &[PackageKind] = &[PackageKind::Recipes];
/// The shelf's first look after the start.
const SHELF_FIRST: Duration = Duration::from_secs(90);
/// A copy through the home server that came older than `FRESH` is asked again this often.
const HOME_AGAIN: Duration = Duration::from_secs(15 * 60);
const FEED_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_FEED: u64 = 1024 * 1024;
/// A feed without pages beside it (its index answered 404 or 410) is not asked for them again for this long.
const NO_PAGES_AGAIN: Duration = Duration::from_secs(24 * 3600);
/// A feed's file refused goes to the event log once a feed and reason in this long (`catalog.refused`).
const REFUSED_AGAIN: Duration = Duration::from_secs(24 * 3600);
/// A feed's pages and texts asked for at once.
const PAGES_AT_ONCE: usize = 4;
/// A preview: the picture and up to three phrases.
const MAX_IMAGE: u64 = 256 * 1024;
const MAX_SAMPLE: u64 = 64 * 1024;
const MAX_SAMPLES: usize = 3;
/// What its page shows of the phrases to say and of «Что нового» (docs/plans/app-windows.md): so many, so long each.
const MAX_PHRASES: usize = 12;
const MAX_NEWS: usize = 6;
const MAX_LINE: usize = 200;
/// A preview that did not come (no network, a timeout, a full disk) is asked again at a later read of its feed, not
/// sooner than this: «check now» pressed again and again does not ask it each time.
const PREVIEW_AGAIN: Duration = Duration::from_secs(15 * 60);
/// Previews fetched at once, and how long a read waits for its previews before it answers: the rest come behind it.
const PREVIEWS_AT_ONCE: usize = 4;
const PREVIEWS_WAIT: Duration = Duration::from_secs(3);
const ARCHIVE_TIMEOUT: Duration = Duration::from_secs(120);
/// The extra feeds the main one may name.
const MAX_FEEDS: usize = 4;
/// An extra feed's title for people, at most.
const MAX_FEED_TITLE: usize = 40;
/// The extra feeds' folders, in the catalog's own: `feeds/<name by the address>/`.
const FEEDS_DIR: &str = "feeds";
/// The own sources the admin added here: `[{url, addedAt}]`.
const SOURCES_FILE: &str = "sources.json";
/// Own sources, at most.
pub const MAX_SOURCES: usize = 4;

/// Where the feed is, as the configuration and the build say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedSource {
    /// PACKAGES_FEED_URL=off.
    Off,
    /// Neither the environment nor the build names one.
    Missing,
    Url(String),
}

impl FeedSource {
    pub fn of(configured: Option<&str>, built_in: Option<&str>) -> FeedSource {
        match configured.map(str::trim).filter(|url| !url.is_empty()) {
            Some(url) if url.eq_ignore_ascii_case("off") => FeedSource::Off,
            Some(url) => FeedSource::Url(url.to_string()),
            None => match built_in.map(str::trim).filter(|url| !url.is_empty()) {
                Some(url) => FeedSource::Url(url.to_string()),
                None => FeedSource::Missing,
            },
        }
    }
}

/// A feed's address the gateway may read: HTTPS, or HTTP on this computer (a catalog being tried).
pub fn feed_url(text: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(text).map_err(|_| crate::tr!(plugins::catalog_address_text, text = text))?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1"));
    match url.scheme() {
        "https" => Ok(url),
        "http" if local => Ok(url),
        _ => Err(crate::tr!(plugins::catalog_only_over)),
    }
}

/// A file the feed names, from the feed's own origin (scheme, host, port); None when it is anywhere else.
pub fn same_origin(base: &url::Url, reference: &str) -> Option<url::Url> {
    let url = base.join(reference).ok()?;
    (url.origin() == base.origin()).then_some(url)
}

/// A package's texts in one language of its feed's `locales`; what is missing there is its own language's.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EntryTexts {
    pub title: Option<String>,
    pub description: Option<String>,
    pub phrases: Vec<String>,
    pub news: Vec<String>,
}

/// A package in the feed, checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub kind: PackageKind,
    pub version: semver::Version,
    pub title: String,
    pub description: Option<String>,
    pub api: String,
    pub runs: Vec<Placement>,
    /// `prefer: home` from the feed: on a station with a Турбо, it runs there (docs/plans/home-and-devices.md, 5б).
    pub prefer_home: bool,
    /// `personal: true` from the feed: it keeps something of each person's own and is told who opened it (person.rs).
    pub personal: bool,
    /// `connects` from the feed: the services of «Подключения» it signs in to with the person's own account.
    pub connects: Vec<String>,
    pub min_gateway: Option<semver::Version>,
    pub url: url::Url,
    pub sha256: String,
    pub size: u64,
    pub image: Option<url::Url>,
    pub samples: Vec<url::Url>,
    /// What it will need (an engine, room): the same language as a voice's `needs`, as the feed gives it.
    pub needs: Value,
    pub license: Option<String>,
    /// Who made it (`author` of the feed, from its manifest): a package of the community names its author.
    pub author: Option<Author>,
    pub verified: bool,
    /// Its `budget.memoryMb`, as the feed tells it: on the station, what does not fit is shown as not going here.
    pub memory_mb: Option<u64>,
    /// Code's engine as the feed says (`runtime`: js, wasm, mcp, process, node) and its rights (`permissions`): the
    /// catalog's card shows them before the install (docs/plans/feed.md, stage 9).
    pub runtime: Option<String>,
    pub permissions: Vec<String>,
    /// An app's archives by platform (`platforms`): the station takes `linux-aarch64`'s, a Mac `darwin-arm64`'s.
    pub platforms: BTreeMap<String, Archive>,
    /// Who puts it out: its own `publisher`; an extra feed's package — the one the main feed names for that feed,
    /// whatever the package says.
    pub publisher: Option<String>,
    /// The extra feed it comes from; None — the main one.
    pub extra: Option<ExtraFeed>,
    /// The languages it speaks, its own first (`languages`), and its texts in the others (`locales`): the catalog
    /// shows it in the person's language (docs/plans/i18n.md).
    pub languages: Vec<String>,
    /// The languages a character speaks as itself (`speaks`): its source and those it has a kit in. `languages` also
    /// names those its card is only translated into. Empty — the feed does not say.
    pub speaks: Vec<String>,
    /// The word that wakes the home for it, by language, as people say it (`word`): a character's, or an app's own.
    /// Empty — it has none, or its feed does not say.
    pub words: BTreeMap<String, String>,
    /// The home's word app (`characterWords`): it also hears the words that characters bring (words.rs).
    pub character_words: bool,
    pub locales: BTreeMap<String, EntryTexts>,
    /// What to say to it (`phrases`, from its manifest's intents) and what this version brings (`news`), a sentence
    /// each, in its own language: its page shows them before it is here (docs/plans/app-windows.md).
    pub phrases: Vec<String>,
    pub news: Vec<String>,
    /// An app's faces (`faces`: widget, skill, window, schedule): MagicPlace filters by them
    /// (docs/plans/magicplace.md). None for a character or a theme.
    pub faces: Vec<String>,
    /// The catalog recommends it (`recommended`): the main feed's word, or that of an extra feed it vouches for —
    /// never an own source's.
    pub recommended: bool,
    /// When it came into the catalog (`addedAt`, RFC 3339): MagicPlace's «Новое».
    pub added_at: Option<String>,
    /// What it downloads by itself besides its archive (`downloads`): MagicPlace says it in words before the install.
    pub downloads: Vec<Download>,
    /// The feed keeps it out of sight (`unlisted`): a whole entry, installable, but not listed in MagicPlace, the
    /// characters' catalog or by voice unless the admin turned on «Показывать скрытые пакеты» (packages.show_hidden,
    /// the hidden developer options). Not `hidden`, the feed's kill switch, which takes a package away from everyone.
    pub unlisted: bool,
    /// The feed keeps it out of the phone app (`hideInApp`, docs/plans/mobile-app.md): the hub does not list it there,
    /// installed or not, and does not install it from there. The panel sees it as any other.
    pub hide_in_app: bool,
    /// The main feed pinned this very archive by its hash (`recommends`): we looked at its code. Code of an extra
    /// feed or an own source installs only so, and only from a signed main feed (`code_allowed`).
    pub pinned: bool,
    /// An agent's card (`agent`, kind `agent` only): what to install, how to sign in, its terms — shown before the
    /// install (docs/plans/router-and-works.md, 7б).
    pub agent: Option<AgentCard>,
    /// The packages that go with it (`companions`, the manifest's): installing one offers the other.
    pub companions: Vec<crate::plugins::manifest::Companion>,
    /// What its files take unpacked, bytes (`unpacked`): the room it needs, said before the install.
    pub unpacked: Option<u64>,
    /// A connection card's body (`connection`, kind `connection` only), as the feed gives it: mcp_cards.rs reads and
    /// checks it for the feed it comes from (docs/plans/connections.md, §1).
    pub connection: Option<Value>,
    /// A set's list (`set`, kind `set` only): its skills, the apps it installs and the services it works with
    /// (docs/plans/connections.md, §4), shown before «Добавить».
    pub set: Option<Value>,
}

/// Something a package downloads by itself besides its archive: Remotion and a browser for drawing, a model.
#[derive(Debug, Clone, PartialEq)]
pub struct Download {
    pub id: String,
    pub title: String,
    /// About how much, MB.
    pub mb: u64,
    /// `install` or `first-use`.
    pub when: String,
    /// Its title in the package's other languages (`locales.<code>.downloads.<id>`).
    pub titles: BTreeMap<String, String>,
}

/// An app's faces as the feed may name them, in the order MagicPlace shows them.
pub const FACES: [&str; 4] = ["widget", "skill", "window", "schedule"];
/// The downloads a package may name, at most.
const MAX_DOWNLOADS: usize = 8;
/// Our Node's archive, about: what an app on Node downloads first when the gateway has no Node yet.
pub const NODE_DOWNLOAD_MB: u64 = 50;

/// An extra feed the main one names (`feeds`): read after it, its packages after the main's.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraFeed {
    pub url: url::Url,
    /// Who puts out its packages: lowercase Latin letters, digits and «-».
    pub publisher: String,
    /// What a person sees it called: its publisher when the main feed gives no title.
    pub title: String,
    /// Whether its packages' `verified` stands: without it they count as not checked by us, whatever it says.
    pub verified: bool,
    /// An own source the admin added here, not one the main feed names.
    pub own: bool,
}

/// An archive of the feed: its address, its hash, its size.
#[derive(Debug, Clone, PartialEq)]
pub struct Archive {
    pub url: url::Url,
    pub sha256: String,
    pub size: u64,
}

impl Entry {
    /// Its title and description in the first language of `preferences` it has them in; none — its own.
    pub fn texts_in(&self, preferences: &[String]) -> (String, Option<String>) {
        let own = self.languages.first().map(String::as_str).unwrap_or(crate::locale::SOURCE);
        for code in preferences {
            if code == own {
                break;
            }
            if let Some(texts) = self.locales.get(code) {
                return (
                    texts.title.clone().unwrap_or_else(|| self.title.clone()),
                    texts.description.clone().or_else(|| self.description.clone()),
                );
            }
        }
        (self.title.clone(), self.description.clone())
    }

    /// The lines `own` of its texts in the first language of `preferences` that has them, else in its own language.
    fn lines_in(&self, preferences: &[String], own: &[String], lines: fn(&EntryTexts) -> &Vec<String>) -> Vec<String> {
        let source = self.languages.first().map(String::as_str).unwrap_or(crate::locale::SOURCE);
        let given = preferences
            .iter()
            .take_while(|code| code.as_str() != source)
            .find_map(|code| self.locales.get(code).map(lines).filter(|lines| !lines.is_empty()));
        given.cloned().unwrap_or_else(|| own.to_vec())
    }

    /// The word that wakes the home for it in the first language of `preferences` it has one in, else in its own: the
    /// order of `Character::word_in`, so its card says the word the home will hear.
    pub fn word_in(&self, preferences: &[String]) -> Option<String> {
        let own = self.languages.first().map(String::as_str).unwrap_or(crate::locale::SOURCE);
        let told = preferences.iter().find_map(|code| self.words.get(code)).or_else(|| self.words.get(own));
        told.or_else(|| self.words.values().next()).cloned()
    }

    /// Its title and description in every language it has, its own first: MagicPlace searches them all. A language
    /// whose translation lacks one takes its own.
    pub fn all_texts(&self) -> Vec<(String, String, Option<String>)> {
        let own = self.languages.first().map(String::as_str).unwrap_or(crate::locale::SOURCE).to_string();
        let mut texts = vec![(own.clone(), self.title.clone(), self.description.clone())];
        for (code, given) in &self.locales {
            if *code == own {
                continue;
            }
            texts.push((
                code.clone(),
                given.title.clone().unwrap_or_else(|| self.title.clone()),
                given.description.clone().or_else(|| self.description.clone()),
            ));
        }
        texts
    }

    /// A download's title in the first language of `preferences` it has one in; none — its own.
    pub fn download_title(&self, download: &Download, preferences: &[String]) -> String {
        let own = self.languages.first().map(String::as_str).unwrap_or(crate::locale::SOURCE);
        for code in preferences {
            if code == own {
                break;
            }
            if let Some(title) = download.titles.get(code) {
                return title.clone();
            }
        }
        download.title.clone()
    }

    /// Where it works, in MagicPlace's words, whatever gateway asks — [`place_of`] without a gateway.
    pub fn place(&self) -> Option<&'static str> {
        place_of(self.kind, self.runtime.as_deref() == Some("mcp"), &self.runs, None)
    }

    /// Where it works for the gateway at `placement`: an app for both a station and a computer works where it is
    /// installed — `station` on a station's gateway (DuoGram), `computer` on a computer's.
    pub fn place_at(&self, placement: Placement) -> Option<&'static str> {
        place_of(self.kind, self.runtime.as_deref() == Some("mcp"), &self.runs, Some(placement))
    }

    /// The archive for this machine: its platform's, else the one archive.
    pub fn archive(&self) -> Archive {
        self.platforms.get(&super::manifest::platform()).cloned().unwrap_or_else(|| Archive {
            url: self.url.clone(),
            sha256: self.sha256.clone(),
            size: self.size,
        })
    }
}

/// The feed, checked: its packages, and what of it was left out and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Feed {
    pub updated_at: Option<String>,
    pub packages: Vec<Entry>,
    pub skipped: Vec<String>,
    /// Signed with the catalog's key (`catalog.json.minisig`): code may come from it (stage 8).
    pub signed: bool,
    /// The extra feeds it names: the main feed's are read, an extra one's are not followed.
    pub feeds: Vec<ExtraFeed>,
    /// The packages it says to hide (`hidden: true`): not in `packages`, and an installed one from this feed is hidden.
    pub hidden: std::collections::BTreeSet<String>,
    /// Packages of other feeds the catalog looked at and recommends, each by its archive's hash (`recommends`,
    /// docs/plans/magicplace.md): taken from the main feed only.
    pub recommends: Vec<Pin>,
    /// Its characters' catchphrases (`phrases`, src/characters/catchphrases.rs): of the packages installed from it.
    pub phrases: crate::characters::catchphrases::FeedPhrases,
}

/// A package of another feed the catalog looked at: that feed's address, the package's id, its archive's sha256.
/// Without the address (`feed` left out) the pin is the archive alone, at whatever feed added here brings it: the
/// catalog recommends a package of a feed whose address is kept from people — a demo shown to a few — without naming
/// it. The archive is the same bytes we looked at wherever it comes from: the install checks its hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub feed: Option<url::Url>,
    pub id: String,
    pub sha256: String,
}

impl Pin {
    /// This pin is this package of this feed: the very archive, at the feed it names — or at any, when it names none.
    fn is(&self, feed: &url::Url, id: &str, sha256: &str) -> bool {
        self.feed.as_ref().is_none_or(|pinned| pinned == feed)
            && self.id == id
            && self.sha256 == sha256.to_ascii_lowercase()
    }
}

/// The packages of other feeds the main one may recommend, at most.
const MAX_RECOMMENDS: usize = 32;

/// A pin as the feed names it: the feed's address as a feed's (HTTPS) or none at all, an id, 64 hex digits; else None.
fn pin(value: &Value) -> Option<Pin> {
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    let feed = match value.get("feed") {
        None => None,
        Some(_) => Some(feed_url(text("feed")?).ok()?),
    };
    let id = text("id").filter(|id| valid_id(id))?.to_string();
    let sha256 = text("sha256").filter(|sha| sha.len() == 64 && sha.chars().all(|c| c.is_ascii_hexdigit()))?;
    Some(Pin { feed, id, sha256: sha256.to_ascii_lowercase() })
}

/// The catalog's signature: the feed's own address and `.minisig`, from the same origin.
pub const SIGNATURE_SUFFIX: &str = ".minisig";

/// «Где что работает» beside the feed (src/egress/reach.rs) and its largest size.
const REACH: &str = "reach.json";
const MAX_REACH: u64 = 256 * 1024;
const MAX_SIGNATURE: u64 = 8 * 1024;

/// The keys the catalog is signed with, built into the program the way the updates' are, apart from them (a leaked
/// catalog key gives no gateway release): minisign's `.pub` files one after another — the release key, then a reserve
/// kept offline for the day the release key is lost or leaks (docs/plans/key-rotation.md, «Ключ каталога»). A feed
/// signed by any of them is signed. PACKAGES_PUBKEY replaces them. Empty: no key — no code from the catalog.
pub use crate::config::BUILT_IN_KEYS;

impl Feed {
    /// A catalog of nothing yet: own sources' packages go into it when the main feed has no copy here.
    fn empty() -> Feed {
        Feed {
            updated_at: None,
            packages: Vec::new(),
            skipped: Vec::new(),
            signed: false,
            feeds: Vec::new(),
            hidden: Default::default(),
            recommends: Vec::new(),
            phrases: Default::default(),
        }
    }

    /// The newest version of each package, in the feed's order.
    pub fn newest(&self) -> Vec<&Entry> {
        let mut seen: Vec<&Entry> = Vec::new();
        for entry in &self.packages {
            match seen.iter_mut().find(|known| known.id == entry.id) {
                Some(known) if known.version < entry.version => *known = entry,
                Some(_) => {}
                None => seen.push(entry),
            }
        }
        seen
    }

    /// A package by id: the version asked for, or its newest.
    pub fn find(&self, id: &str, version: Option<&str>) -> Option<&Entry> {
        match version {
            Some(version) => self.packages.iter().find(|entry| entry.id == id && entry.version.to_string() == version),
            None => self.newest().into_iter().find(|entry| entry.id == id),
        }
    }

    /// An extra feed's packages after these, marked as its own: its publisher, and `verified` only when its
    /// declaration allows. An id these have already is not taken: what was left out, and whose the id is.
    fn take(&mut self, extra: &ExtraFeed, copy: Feed) -> Vec<String> {
        let mut known: BTreeMap<String, String> = BTreeMap::new();
        for entry in &self.packages {
            let whose = entry.extra.as_ref().map_or_else(|| "the main feed".to_string(), |extra| extra.url.to_string());
            known.entry(entry.id.clone()).or_insert(whose);
        }
        let mut left = Vec::new();
        for mut entry in copy.packages {
            if let Some(whose) = known.get(&entry.id) {
                let refused = format!("{} (in {whose} already)", entry.id);
                if !left.contains(&refused) {
                    left.push(refused);
                }
                continue;
            }
            entry.publisher = Some(extra.publisher.clone());
            entry.verified &= extra.verified;
            // We recommend only what we vouch for: never what an own source or an unvouched feed says of itself.
            entry.recommended &= extra.verified && !extra.own;
            // A package of it the main feed looked at and recommends — that very archive, by its hash: recommended and
            // checked. Another archive under the same id is not what we looked at. An app built per platform: the
            // archive this machine takes (its platform's), the one installed here.
            let archive = entry.archive();
            let pinned = self.recommends.iter().any(|pin| pin.is(&extra.url, &entry.id, &archive.sha256));
            if pinned {
                entry.recommended = true;
                entry.verified = true;
                entry.pinned = true;
            }
            entry.extra = Some(extra.clone());
            self.packages.push(entry);
        }
        left
    }
}

/// An extra feed as the main one declares it: HTTPS as the main, its publisher an id, a title for people.
fn extra_feed(value: &Value) -> Result<ExtraFeed, String> {
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    let url = feed_url(text("url").ok_or_else(|| crate::tr!(plugins::feeds_no_url))?)
        .map_err(|problem| format!("feeds: {problem}"))?;
    let publisher = text("publisher")
        .filter(|publisher| valid_id(publisher))
        .ok_or_else(|| crate::tr!(plugins::feeds_url_publisher, url = url))?
        .to_string();
    let title = text("title").map(|title| title.chars().take(MAX_FEED_TITLE).collect());
    let verified = value.get("verified").and_then(Value::as_bool).unwrap_or(false);
    Ok(ExtraFeed { url, title: title.unwrap_or_else(|| publisher.clone()), publisher, verified, own: false })
}

/// An own source as a feed: its host is its title and (in letters an id takes) its publisher; never vouched for.
pub fn own_feed(url: &url::Url) -> ExtraFeed {
    let host = url.host_str().unwrap_or("source").to_ascii_lowercase();
    let letters: String = host.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let mut publisher: String = letters.trim_matches('-').chars().take(32).collect();
    publisher = publisher.trim_end_matches('-').to_string();
    if !valid_id(&publisher) {
        publisher = "own".into();
    }
    let title = match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host,
    };
    ExtraFeed {
        url: url.clone(),
        publisher,
        title: title.chars().take(MAX_FEED_TITLE).collect(),
        verified: false,
        own: true,
    }
}

/// An own source as `sources.json` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnSource {
    url: String,
    added_at: String,
}

/// An extra feed's folder name by its address: the host to read, and a hash of the whole address — never a version.
fn feed_folder(url: &url::Url) -> String {
    let host: String = url
        .host_str()
        .unwrap_or("feed")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c.to_ascii_lowercase() } else { '_' })
        .collect();
    format!("{host}-{}", hex::encode(&sha2::Sha256::digest(url.as_str().as_bytes())[..4]))
}

/// A list of short lines in a feed's entry or its translation; what is not a line is left out.
fn lines(value: &Value, key: &str, most: usize) -> Vec<String> {
    let given = value.get(key).and_then(Value::as_array).into_iter().flatten();
    let read = given.filter_map(Value::as_str).map(str::trim).filter(|line| !line.is_empty());
    read.take(most).map(|line| line.chars().take(MAX_LINE).collect()).collect()
}

fn entry(value: &Value, base: &url::Url) -> Result<Entry, String> {
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    let id = text("id").filter(|id| valid_id(id)).ok_or_else(|| crate::tr!(plugins::id_lower_case))?.to_string();
    let at = |problem: &str| format!("{id}: {problem}");
    let kind =
        PackageKind::parse(text("kind").unwrap_or("plugin")).ok_or_else(|| at(&crate::tr!(plugins::kind_no_such)))?;
    let version = text("version").and_then(|v| semver::Version::parse(v).ok()).ok_or_else(|| at("version"))?;
    let title: String = text("title").ok_or_else(|| at(&crate::tr!(plugins::no_title)))?.chars().take(80).collect();
    let description = text("description").map(|text| text.chars().take(500).collect());
    let codes = |key: &str| -> Vec<String> {
        let codes = value.get(key).and_then(Value::as_array).into_iter().flatten();
        codes.filter_map(Value::as_str).filter_map(crate::locale::normalize).take(40).collect()
    };
    let languages = codes("languages");
    let speaks = codes("speaks");
    let words = value.get("word").and_then(Value::as_object).into_iter().flatten();
    let words = words
        .filter_map(|(code, word)| {
            let word = word.as_str().map(str::trim).filter(|word| !word.is_empty() && word.chars().count() <= 40)?;
            Some((crate::locale::normalize(code)?, word.to_string()))
        })
        .collect();
    let locales: BTreeMap<String, EntryTexts> = value
        .get("locales")
        .and_then(Value::as_object)
        .map(|locales| {
            locales
                .iter()
                .filter_map(|(code, texts)| {
                    let code = crate::locale::normalize(code)?;
                    let field = |key: &str, limit: usize| {
                        texts
                            .get(key)
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|text| !text.is_empty())
                            .map(|text| text.chars().take(limit).collect::<String>())
                    };
                    Some((
                        code,
                        EntryTexts {
                            title: field("title", 80),
                            description: field("description", 500),
                            phrases: lines(texts, "phrases", MAX_PHRASES),
                            news: lines(texts, "news", MAX_NEWS),
                        },
                    ))
                })
                .take(40)
                .collect()
        })
        .unwrap_or_default();
    let api = text("api").unwrap_or("^1").to_string();
    semver::VersionReq::parse(&api).map_err(|_| at("api"))?;
    let runs: Vec<Placement> = match value.get("runs").and_then(Value::as_array) {
        Some(names) => names.iter().filter_map(|name| name.as_str().and_then(Placement::parse)).collect(),
        None => Placement::ALL.to_vec(),
    };
    let min_gateway = match text("minGateway") {
        Some(min) => Some(semver::Version::parse(min.trim_start_matches('v')).map_err(|_| at("minGateway"))?),
        None => None,
    };
    let url =
        text("url").and_then(|url| same_origin(base, url)).ok_or_else(|| at(&crate::tr!(plugins::url_archive_from)))?;
    let sha256 = text("sha256")
        .filter(|sha| sha.len() == 64 && sha.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| at(&crate::tr!(plugins::sha256_64_hexadecimal)))?
        .to_ascii_lowercase();
    let size = value.get("size").and_then(Value::as_u64).filter(|size| (1..=MAX_ARCHIVE).contains(size));
    let size = size.ok_or_else(|| at(&crate::tr!(plugins::size_archive_size)))?;
    let preview = value.get("preview");
    let image = preview.and_then(|preview| preview.get("image")).and_then(Value::as_str);
    let image = match image {
        Some(image) => Some(same_origin(base, image).ok_or_else(|| at(&crate::tr!(plugins::preview_image_from)))?),
        None => None,
    };
    let mut samples = Vec::new();
    for sample in preview.and_then(|preview| preview.get("samples")).and_then(Value::as_array).into_iter().flatten() {
        let sample = sample.as_str().and_then(|sample| same_origin(base, sample));
        samples.push(sample.ok_or_else(|| at(&crate::tr!(plugins::preview_samples_from)))?);
    }
    samples.truncate(MAX_SAMPLES);
    let needs = match value.get("needs") {
        None => Value::Array(Vec::new()),
        Some(Value::Array(needs)) if needs.iter().all(Value::is_object) => Value::Array(needs.clone()),
        Some(_) => return Err(at(&crate::tr!(plugins::needs_list))),
    };
    let license = text("license").map(|license| license.chars().take(MAX_LICENSE).collect());
    // A wrong author leaves the entry as it is, without the line: the catalog's own build checks it (tools/check.mjs).
    let author = author_of(value.get("author")).ok().flatten();
    let publisher = text("publisher").filter(|publisher| valid_id(publisher)).map(str::to_string);
    let verified = value.get("verified").and_then(Value::as_bool).unwrap_or(false);
    let memory_mb = value.pointer("/budget/memoryMb").and_then(Value::as_u64);
    let runtime = text("runtime").filter(|runtime| runtime.len() <= 16).map(str::to_string);
    let permissions = value
        .get("permissions")
        .and_then(Value::as_array)
        .map(|rights| {
            rights.iter().filter_map(Value::as_str).take(40).map(|right| right.chars().take(120).collect()).collect()
        })
        .unwrap_or_default();
    let mut platforms = BTreeMap::new();
    for (key, archive) in value.get("platforms").and_then(Value::as_object).into_iter().flatten() {
        let url = archive.get("url").and_then(Value::as_str).and_then(|url| same_origin(base, url));
        let sha256 = archive
            .get("sha256")
            .and_then(Value::as_str)
            .filter(|sha| sha.len() == 64 && sha.chars().all(|c| c.is_ascii_hexdigit()));
        let size = archive.get("size").and_then(Value::as_u64).filter(|size| (1..=MAX_ARCHIVE).contains(size));
        match (url, sha256, size) {
            (Some(url), Some(sha256), Some(size)) => {
                platforms.insert(key.clone(), Archive { url, sha256: sha256.to_ascii_lowercase(), size });
            }
            _ => return Err(at(&crate::tr!(plugins::platforms_key_url, key = key))),
        }
    }
    // MagicPlace's fields (docs/plans/magicplace.md): optional, and one that does not read is left out, never the
    // package.
    let faces = value
        .get("faces")
        .and_then(Value::as_array)
        .map(|named| {
            FACES
                .iter()
                .filter(|face| named.iter().any(|item| item.as_str() == Some(**face)))
                .map(|face| face.to_string())
                .collect()
        })
        .unwrap_or_default();
    let recommended = value.get("recommended").and_then(Value::as_bool).unwrap_or(false);
    let added_at = text("addedAt").filter(|at| chrono::DateTime::parse_from_rfc3339(at).is_ok()).map(str::to_string);
    let unlisted = value.get("unlisted").and_then(Value::as_bool).unwrap_or(false);
    let hide_in_app = value.get("hideInApp").and_then(Value::as_bool).unwrap_or(false);
    let downloads = downloads_of(value);
    // The packages that go with it: each `{id, why?}`, another one's id; anything else is left out.
    let companions = value
        .get("companions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let other = item.get("id").and_then(Value::as_str)?.trim();
            (valid_id(other) && other != id).then(|| crate::plugins::manifest::Companion {
                id: other.to_string(),
                why: item.get("why").and_then(Value::as_str).map(|why| why.trim().chars().take(200).collect()),
            })
        })
        .take(crate::plugins::manifest::MAX_COMPANIONS)
        .collect();
    let connects = value.get("connects").and_then(Value::as_array).into_iter().flatten();
    let connects =
        connects.filter_map(Value::as_str).filter(|service| valid_id(service)).take(4).map(str::to_string).collect();
    let unpacked = value.get("unpacked").and_then(Value::as_u64).filter(|bytes| *bytes > 0);
    // An agent's card says what it is: one without a whole card is not listed.
    let agent = match kind {
        PackageKind::Agent => {
            let card = value.get("agent").and_then(Value::as_object).ok_or_else(|| at("agent"))?;
            let mut problems = Vec::new();
            let card = agent_card(card, &mut problems);
            if !problems.is_empty() {
                return Err(at(&problems.join("; ")));
            }
            card
        }
        _ => None,
    };
    // A connection card's body or a set's list: one without it is not listed.
    let connection = match kind {
        PackageKind::Connection => {
            Some(value.get("connection").filter(|body| body.is_object()).ok_or_else(|| at("connection"))?.clone())
        }
        _ => None,
    };
    let set = match kind {
        PackageKind::Set => Some(value.get("set").filter(|list| list.is_object()).ok_or_else(|| at("set"))?.clone()),
        _ => None,
    };
    Ok(Entry {
        id,
        kind,
        version,
        title,
        description,
        api,
        runs,
        prefer_home: text("prefer") == Some("home"),
        personal: value.get("personal").and_then(Value::as_bool).unwrap_or(false),
        connects,
        min_gateway,
        url,
        sha256,
        size,
        image,
        samples,
        needs,
        license,
        author,
        verified,
        memory_mb,
        runtime,
        permissions,
        platforms,
        publisher,
        extra: None,
        languages,
        speaks,
        words,
        character_words: value.get("characterWords").and_then(Value::as_bool).unwrap_or(false),
        locales,
        phrases: lines(value, "phrases", MAX_PHRASES),
        news: lines(value, "news", MAX_NEWS),
        faces,
        recommended,
        added_at,
        downloads,
        unlisted,
        hide_in_app,
        pinned: false,
        agent,
        companions,
        unpacked,
        connection,
        set,
    })
}

/// A package's `downloads` as the feed names them, with their titles in other languages: each one whole — an id,
/// a title, about how many MB, `install` or `first-use` — or left out.
fn downloads_of(value: &Value) -> Vec<Download> {
    let titles = |id: &str| -> BTreeMap<String, String> {
        value
            .get("locales")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(code, texts)| {
                let title = texts.pointer(&format!("/downloads/{id}")).and_then(Value::as_str)?.trim();
                let code = crate::locale::normalize(code)?;
                (!title.is_empty()).then(|| (code, title.chars().take(80).collect()))
            })
            .collect()
    };
    value
        .get("downloads")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let id = item.get("id").and_then(Value::as_str).filter(|id| valid_id(id))?;
            let title = item.get("title").and_then(Value::as_str).map(str::trim).filter(|title| !title.is_empty())?;
            let mb = item.get("mb").and_then(Value::as_u64).filter(|mb| (1..=100_000).contains(mb))?;
            let when =
                item.get("when").and_then(Value::as_str).filter(|when| matches!(*when, "install" | "first-use"))?;
            Some(Download {
                id: id.to_string(),
                title: title.chars().take(80).collect(),
                mb,
                when: when.to_string(),
                titles: titles(id),
            })
        })
        .take(MAX_DOWNLOADS)
        .collect()
}

/// Reads a feed by its schema: the whole of it must be one (format 1, a list of packages); a package in it that is
/// not one is left out with its reason, and so is an extra feed it names (`feeds`) that is not one, or past the 4th.
pub fn parse_feed(text: &str, base: &url::Url) -> Result<Feed, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|error| crate::tr!(plugins::not_json_error, error = error))?;
    match value.get("format").and_then(Value::as_u64) {
        Some(FEED_FORMAT) => {}
        Some(other) => return Err(crate::tr!(plugins::format_other_this, other = other, FEED_FORMAT = FEED_FORMAT)),
        None => return Err(crate::tr!(plugins::no_format)),
    }
    let list = value.get("packages").and_then(Value::as_array).ok_or_else(|| crate::tr!(plugins::no_packages_list))?;
    let mut feed =
        Feed { updated_at: value.get("updatedAt").and_then(Value::as_str).map(str::to_string), ..Feed::empty() };
    for item in list {
        // A package to hide needs its id alone: no archive, no previews.
        if item.get("hidden").and_then(Value::as_bool) == Some(true) {
            match item.get("id").and_then(Value::as_str).map(str::trim).filter(|id| valid_id(id)) {
                Some(id) => {
                    feed.hidden.insert(id.to_string());
                }
                None => feed.skipped.push(crate::tr!(plugins::hidden_no_id)),
            }
            continue;
        }
        match entry(item, base) {
            Ok(entry) if feed.packages.iter().any(|known| known.id == entry.id && known.version == entry.version) => {
                feed.skipped.push(crate::tr!(plugins::id_version_twice, id = entry.id, version = entry.version));
            }
            Ok(entry) => feed.packages.push(entry),
            Err(problem) => feed.skipped.push(problem),
        }
    }
    match value.get("feeds") {
        None | Some(Value::Null) => {}
        Some(Value::Array(feeds)) => {
            for item in feeds {
                match extra_feed(item) {
                    Ok(extra) if extra.url == *base || feed.feeds.iter().any(|known| known.url == extra.url) => {
                        feed.skipped.push(crate::tr!(plugins::feeds_url_this, url = extra.url));
                    }
                    Ok(extra) if feed.feeds.len() == MAX_FEEDS => {
                        feed.skipped.push(crate::tr!(plugins::feeds_url_more, url = extra.url, MAX_FEEDS = MAX_FEEDS));
                    }
                    Ok(extra) => feed.feeds.push(extra),
                    Err(problem) => feed.skipped.push(problem),
                }
            }
        }
        Some(_) => feed.skipped.push(crate::tr!(plugins::feeds_list_of)),
    }
    // Packages of other feeds the catalog looked at and recommends: read at any feed, taken from the main one alone
    // (`take` reads the merged main's).
    for item in value.get("recommends").and_then(Value::as_array).into_iter().flatten().take(MAX_RECOMMENDS) {
        match pin(item) {
            Some(pin) => feed.recommends.push(pin),
            None => feed.skipped.push(crate::tr!(plugins::recommends_package_id)),
        }
    }
    // Its characters' catchphrases: said by the packages installed from this very feed.
    let (phrases, left) = crate::characters::catchphrases::parse(value.get("phrases"));
    feed.phrases = phrases;
    feed.skipped.extend(left);
    Ok(feed)
}

/// What the cache remembers of the last read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fetched {
    url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    etag: Option<String>,
    /// RFC 3339.
    fetched_at: String,
    /// An own source that answered 404 or 410: closed, its copy gone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    closed: bool,
    /// The copy is the feed's pages (catalog_pages.rs): `catalog/` in the folder, and `etag` its index's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pages: bool,
}

/// What a feed's folder remembers of its last read.
fn fetched_in(dir: &Path) -> Option<Fetched> {
    let text = std::fs::read_to_string(dir.join("state.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// A feed's last good copy, when the folder holds this address's: its text (the feed itself, or its pages joined,
/// catalog_pages.rs) and, for pages, the bytes of the index their signature is over.
fn copy_in(dir: &Path, url: &url::Url) -> Option<(String, Option<Vec<u8>>)> {
    let fetched = fetched_in(dir).filter(|fetched| fetched.url == url.as_str())?;
    if fetched.pages {
        let (text, index) = catalog_pages::read_copy(&dir.join(catalog_pages::FOLDER), url)?;
        return Some((text, Some(index)));
    }
    std::fs::read_to_string(dir.join("catalog.json")).ok().map(|text| (text, None))
}

/// A feed's last good copy as text, when the folder holds this address's.
fn text_in(dir: &Path, url: &url::Url) -> Option<String> {
    copy_in(dir, url).map(|(text, _)| text)
}

/// Whether the folder holds a copy of this address's, without reading it: the feed itself or its pages' index.
fn has_copy(dir: &Path, url: &url::Url) -> bool {
    fetched_in(dir).is_some_and(|fetched| {
        fetched.url == url.as_str()
            && if fetched.pages {
                dir.join(catalog_pages::FOLDER).join(catalog_pages::INDEX).is_file()
            } else {
                dir.join("catalog.json").is_file()
            }
    })
}

/// The copy of a feed itself goes, with its signature: its pages are the copy now.
fn forget_feed_copy(dir: &Path) {
    let _ = std::fs::remove_file(dir.join("catalog.json"));
    let _ = std::fs::remove_file(dir.join(format!("catalog.json{SIGNATURE_SUFFIX}")));
}

/// How long the copies read stay in memory with nobody asking: a station has little of it.
const KEPT_IDLE: Duration = Duration::from_secs(30);

/// The copies of the feeds as read last: the packages of all of them, and what was left out.
struct KeptCopy {
    url: url::Url,
    stamp: Vec<FileStamp>,
    copy: Option<Merged>,
    used: std::time::Instant,
}

/// The main feed's copy with the extra ones after it, and what of them was left out, by feed.
type Merged = (Arc<Feed>, Arc<Vec<String>>);

/// A file as it stood when it was read: its path, its length and its marks of a change.
type FileStamp = (PathBuf, u64, Option<std::time::SystemTime>, (u64, i64, i64));

/// A file's marks a write cannot leave as they were: its number on the disk and the time of its last change of any
/// kind, which no program sets. Windows gives neither: there the length and the time of the write are what tells.
#[cfg(unix)]
fn marks(meta: &std::fs::Metadata) -> (u64, i64, i64) {
    use std::os::unix::fs::MetadataExt;
    (meta.ino(), meta.ctime(), meta.ctime_nsec())
}

#[cfg(not(unix))]
fn marks(_: &std::fs::Metadata) -> (u64, i64, i64) {
    (0, 0, 0)
}

fn stamp_file(path: PathBuf, stamp: &mut Vec<FileStamp>) {
    if let Ok(meta) = std::fs::metadata(&path) {
        stamp.push((path, meta.len(), meta.modified().ok(), marks(&meta)));
    }
}

/// Every file under a folder, in order.
fn stamp_folder(dir: &Path, stamp: &mut Vec<FileStamp>) {
    let mut paths: Vec<PathBuf> =
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            stamp_folder(&path, stamp);
        } else {
            stamp_file(path, stamp);
        }
    }
}

/// The files a feed's copy is read from: what its folder remembers, the feed itself or its pages, the signatures.
fn stamp_copy(dir: &Path, stamp: &mut Vec<FileStamp>) {
    stamp_file(dir.join("state.json"), stamp);
    stamp_file(dir.join("catalog.json"), stamp);
    stamp_file(dir.join(format!("catalog.json{SIGNATURE_SUFFIX}")), stamp);
    stamp_folder(&dir.join(catalog_pages::FOLDER), stamp);
}

/// How a feed's address answered.
enum Answer {
    /// The feed's text and its ETag.
    Text(String, Option<String>),
    /// 304: the copy here is the one.
    Same,
    /// No answer at all: the network.
    Unreachable(String),
    /// An answer that broke off midway.
    Broken(String),
    Status(reqwest::StatusCode),
    /// More than a feed may be.
    TooBig,
}

/// Asks a feed's address for it, with the ETag of the copy here: at most `max` bytes. With `stall`, no byte for that
/// long is a failure on the way (a mirror is asked next, `ask_through`).
async fn ask(url: &url::Url, etag: Option<&str>, stall: Option<Duration>, max: u64) -> Answer {
    let client = match stall {
        None => crate::utils::http::client(),
        Some(stall) => match crate::utils::http::client_builder().read_timeout(stall).build() {
            Ok(client) => client,
            Err(error) => return Answer::Unreachable(error.to_string()),
        },
    };
    let mut request = client.get(url.as_str()).timeout(FEED_TIMEOUT);
    if let Some(etag) = etag {
        request = request.header(reqwest::header::IF_NONE_MATCH, etag);
    }
    let mut response = match request.send().await {
        Ok(response) => response,
        Err(error) => return Answer::Unreachable(crate::utils::http::why_failed(&error)),
    };
    if response.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Answer::Same;
    }
    if !response.status().is_success() {
        return Answer::Status(response.status());
    }
    let etag = response.headers().get(reqwest::header::ETAG).and_then(|value| value.to_str().ok()).map(str::to_string);
    let mut body = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                body.extend_from_slice(&chunk);
                if body.len() as u64 > max {
                    return Answer::TooBig;
                }
            }
            Ok(None) => break,
            Err(error) => return Answer::Broken(crate::utils::http::why_failed(&error)),
        }
    }
    Answer::Text(String::from_utf8_lossy(&body).into_owned(), etag)
}

/// Whether a package's manifest has a character whose voice is of no known origin (`voiceOrigin: unknown`).
fn unknown_voice(dir: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(dir.join("manifest.json")) else { return false };
    let Ok(manifest) = serde_json::from_str::<Value>(&text) else { return false };
    manifest
        .pointer("/contributes/characters")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|character| character.get("voiceOrigin").and_then(Value::as_str) == Some("unknown"))
}

/// A preview's kind by its first bytes: a picture (WebP, PNG — never SVG) or Opus in Ogg.
fn preview_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"OggS") {
        Some("ogg")
    } else {
        None
    }
}

pub fn content_type(extension: &str) -> &'static str {
    match extension {
        "png" => "image/png",
        "webp" => "image/webp",
        "ogg" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

/// How a package of the feed stands here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryState {
    Available,
    Installed,
    Update,
    Incompatible,
    /// A plugin or an app from a catalog without a signature: listed, never installed (stage 8).
    NeedsSignature,
}

#[cfg(test)]
pub const NEEDS_SIGNATURE: &str = "Плагины и приложения ставятся из каталога только с его подписью: у этой сборки нет ключа каталога (PACKAGES_PUBKEY) или подпись ленты не сошлась.";

pub fn needs_signature() -> String {
    crate::tr!(plugins::plugins_and_apps)
}

/// Whether code — a plugin, an app — of this entry may be installed: from the signed main feed; from an extra feed or
/// an own source only when the signed main feed pinned that very archive by its hash (`recommends`: we looked at the
/// code) — for an app built per platform, the archive this machine takes.
pub fn code_allowed(entry: &Entry, signed: bool) -> bool {
    signed && (entry.extra.is_none() || entry.pinned)
}

/// Whether what needs the signature may come from where this entry comes: code as `code_allowed` says; an agent's card
/// — it names a program to run on this computer — and what a model reads as its instructions — the recipes, a skill, an
/// app's texts — only from the signed main feed, never pinned from another; the rest from anywhere.
fn signed_kind_allowed(entry: &Entry, signed: bool) -> bool {
    match entry.kind {
        PackageKind::Plugin | PackageKind::App => code_allowed(entry, signed),
        PackageKind::Agent | PackageKind::Recipes | PackageKind::Skill | PackageKind::Content => {
            signed && entry.extra.is_none()
        }
        _ => true,
    }
}

/// Whether a package of the feed can be installed here, and how it stands against the installed version. Code — a
/// plugin, an app — only as `code_allowed` says; on the station, only what fits the plugins' free memory.
pub fn entry_state(
    entry: &Entry,
    installed: Option<&semver::Version>,
    placement: Placement,
    signed: bool,
    free_mb: Option<u64>,
) -> (EntryState, Option<String>) {
    entry_state_at(entry, installed, placement, signed, free_mb, false)
}

/// The same, with a Турбо of the home that gives the apps (`turbo_apps`, docs/plans/home-and-devices.md, stage 5б): on
/// a station, the home's centre, an app for a computer is installed as its face — its phrases, window and widget here,
/// its code on the Турбо, installed there over the link.
pub fn entry_state_at(
    entry: &Entry,
    installed: Option<&semver::Version>,
    placement: Placement,
    signed: bool,
    free_mb: Option<u64>,
    turbo_apps: bool,
) -> (EntryState, Option<String>) {
    let stands = standing(entry, installed, placement, signed, free_mb, turbo_apps);
    (stands.state, stands.reason)
}

/// How a package of the feed stands here, and what is in its way.
struct Standing {
    state: EntryState,
    /// Why it cannot be installed here.
    reason: Option<String>,
    /// The DuoWave it needs, when only this one's version is in the way: an update of DuoWave opens it.
    needs_gateway: Option<semver::Version>,
}

/// The DuoWave a package needs, when it is newer than this one.
fn newer_needed(entry: &Entry) -> Option<&semver::Version> {
    let gateway = semver::Version::parse(crate::VERSION).unwrap_or_else(|_| semver::Version::new(0, 0, 0));
    entry.min_gateway.as_ref().filter(|min| **min > gateway)
}

fn standing(
    entry: &Entry,
    installed: Option<&semver::Version>,
    placement: Placement,
    signed: bool,
    free_mb: Option<u64>,
    turbo_apps: bool,
) -> Standing {
    let stands = |state, reason| Standing { state, reason, needs_gateway: None };
    let face = is_face(entry, placement, turbo_apps);
    if !signed_kind_allowed(entry, signed) {
        // What is installed stays installed; a new version of code waits for a signed feed or our look at it.
        let why = match &entry.extra {
            Some(extra) if signed => {
                crate::tr!(plugins::apps_from_feed, extra = extra.title)
            }
            _ => needs_signature(),
        };
        return match installed {
            Some(installed) if *installed >= entry.version => stands(EntryState::Installed, None),
            _ => stands(EntryState::NeedsSignature, Some(why)),
        };
    }
    if entry.kind == PackageKind::App
        && !face
        && !entry.platforms.is_empty()
        && !entry.platforms.contains_key(&super::manifest::platform())
    {
        // A word of its own is heard by the speaker itself: on a computer the honest reason is the speaker's, not the
        // platform's (owner's hand check 01.12, the hub on a Mac: «нет сборки под эту платформу (darwin-arm64)»).
        let why = if entry.permissions.iter().any(|right| right == "call:system/activator") {
            crate::tr!(plugins::word_is_heard)
        } else {
            crate::tr!(plugins::no_build_for, platform = super::manifest::platform())
        };
        return stands(EntryState::Incompatible, Some(why));
    }
    if placement.on_station() && !face && matches!(entry.kind, PackageKind::Plugin | PackageKind::App) {
        if let (Some(need), Some(free)) = (entry.memory_mb, free_mb) {
            if need > free && installed.is_none() {
                return stands(
                    EntryState::Incompatible,
                    Some(crate::tr!(plugins::speaker_will_not, need = need, free = free)),
                );
            }
        }
    }
    if !super::manifest::fits(&entry.runs, placement) && !face {
        let why = crate::tr!(plugins::does_not_work, placement = placement.title_text());
        return stands(EntryState::Incompatible, Some(why));
    }
    if let Some(min) = newer_needed(entry) {
        let why = crate::tr!(plugins::duowave_min_or, min = min, gateway = crate::VERSION);
        return Standing { needs_gateway: Some(min.clone()), ..stands(EntryState::Incompatible, Some(why)) };
    }
    // The Host API is code's: a character or a theme is data, any version of it reads.
    let coded = matches!(entry.kind, PackageKind::Plugin | PackageKind::App);
    if coded && !semver::VersionReq::parse(&entry.api).is_ok_and(|requirement| requirement.matches(&HOST_API)) {
        let why = crate::tr!(plugins::host_api_api, api = entry.api, HOST_API = HOST_API);
        return stands(EntryState::Incompatible, Some(why));
    }
    match installed {
        Some(installed) if *installed < entry.version => stands(EntryState::Update, None),
        Some(_) => stands(EntryState::Installed, None),
        None => stands(EntryState::Available, None),
    }
}

/// Where a package works, in MagicPlace's words: `gateway` (a plugin: QuickJS, WASM), `computer` (an app, its own
/// program beside the gateway on a computer), `station` (an app that runs on the station only: AirPlay; or an app
/// for both installed on a station's gateway — it runs there, not on the Турбо), `network` (a plugin on MCP: a
/// service out there). None for data. `here` — the gateway's placement, when known.
pub fn place_of(kind: PackageKind, mcp: bool, runs: &[Placement], here: Option<Placement>) -> Option<&'static str> {
    match kind {
        PackageKind::Plugin if mcp => Some("network"),
        PackageKind::Plugin => Some("gateway"),
        PackageKind::App if !runs.is_empty() && !runs.contains(&Placement::Pc) => Some("station"),
        PackageKind::App if here.is_some_and(|here| here.on_station() && super::manifest::fits(runs, here)) => {
            Some("station")
        }
        PackageKind::App => Some("computer"),
        _ => None,
    }
}

/// An app installed here as its face only, its code on the home's Турбо (stage 5б): on a station with a Турбо that
/// gives the apps, an app for a computer that does not run on the station itself.
pub fn is_face(entry: &Entry, placement: Placement, turbo_apps: bool) -> bool {
    turbo_apps
        && placement.on_station()
        && entry.kind == PackageKind::App
        && !super::manifest::fits(&entry.runs, placement)
        && entry.runs.contains(&Placement::Pc)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PreviewView {
    /// `/api/v1/packages/catalog/{id}/preview/image?v={version}`, when the picture is here. The version makes a new
    /// address for a new version: the panel keeps a preview by its address for an hour.
    pub image: Option<String>,
    /// `/api/v1/packages/catalog/{id}/preview/{n}?v={version}`, from 1.
    pub samples: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntryView {
    pub id: String,
    pub kind: PackageKind,
    pub version: String,
    pub title: String,
    pub description: Option<String>,
    /// The languages it has texts in, its own first; a package that names none speaks the gateway's source language.
    pub languages: Vec<String>,
    /// The languages a character speaks as itself: its own, and those it has a kit in. The panel offers characters in
    /// the interface's language and the others behind a link (owner, 01.12). None for other kinds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speaks: Option<Vec<String>>,
    /// The word that wakes the home for it, in the request's language: a character's, or an app's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word: Option<String>,
    /// The home's word app: it also hears the words that characters bring.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub character_words: bool,
    pub license: Option<String>,
    pub author: Option<Author>,
    pub verified: bool,
    pub runs: Vec<&'static str>,
    pub min_gateway: Option<String>,
    pub needs: Value,
    pub preview: PreviewView,
    /// The version installed here.
    pub installed: Option<String>,
    pub state: EntryState,
    /// Why it cannot be installed here.
    pub reason: Option<String>,
    /// The DuoWave it needs to come in here, when only this one's version is in the way.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_gateway: Option<String>,
    /// Who puts it out: an extra feed's declared publisher, else the package's own.
    pub publisher: Option<String>,
    /// The title of the extra feed it comes from; None — the main feed.
    pub source: Option<String>,
    /// It comes from an own source the admin added here.
    pub own: bool,
    /// Code's engine (js, wasm, mcp, process, node) and its rights, from the feed.
    pub runtime: Option<String>,
    pub permissions: Vec<String>,
    /// Code from the main feed that the catalog's key signed: «Подписано DuoWave».
    pub signed: bool,
    /// MagicPlace (docs/plans/magicplace.md): an app's faces (widget, skill, window, schedule)…
    pub faces: Vec<String>,
    /// …where it works: `gateway`, `computer`, `network`; None for a character or a theme…
    pub place: Option<&'static str>,
    /// …and whether on a station with a Турбо it runs there (`prefer: home`)…
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub prefer_home: bool,
    /// …it keeps something of each person's own and is told who opened it (`personal`, person.rs)…
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub personal: bool,
    /// …the services of «Подключения» it signs in to with the person's own account (`connects`)…
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub connects: Vec<String>,
    /// …the catalog recommends it…
    pub recommended: bool,
    /// …when it came into the catalog…
    pub added_at: Option<String>,
    /// …its title and description in every language it has, its own first — the search reads them all…
    pub texts: Vec<TextsView>,
    /// …what to say to it and what its version brings, in the request's language: its page shows them before the
    /// install and the update (docs/plans/app-windows.md)…
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub phrases: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub news: Vec<String>,
    /// …what it will download, in the request's language, our Node first when an app on Node will need it…
    pub downloads: Vec<DownloadView>,
    /// …and, when its newer version needs a newer gateway than this one, that version: «после обновления DuoWave».
    pub waits: Option<String>,
    /// A plugin or an app installed here: whether it is switched on — one that is off gets «Включить», not «Открыть».
    pub on: Option<bool>,
    /// The feed keeps it out of sight (`unlisted`): listed only while «Показывать скрытые пакеты» is on, or when it is
    /// installed here.
    pub unlisted: bool,
    /// The feed keeps it out of the phone app (`hideInApp`): the panel may mark it; the phone never gets it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_in_app: bool,
    /// Its icon as a picture (docs/plans/mobile-app.md): the feed's picture, else a built-in app's emoji. None — the
    /// client draws its letter.
    pub icon_url: Option<String>,
    /// An agent's card: its program and how to install it, its sign-in, its terms, whether it asks before commands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentCard>,
    /// The packages that go with it: installing it offers them, its card shows them.
    pub companions: Vec<crate::plugins::manifest::Companion>,
    /// What it takes, said before the install: its budget of RAM (code's) and the room its files need, MB (the files
    /// unpacked, else the archive this machine takes).
    pub memory_mb: Option<u64>,
    pub size_mb: Option<u64>,
    /// Installed here, on, and asleep for want of RAM (it wakes by itself): «спит» on its pair's card.
    pub asleep: bool,
    /// A set's list as its feed entry gives it (docs/plans/connections.md, §4): its skills, apps, «Работает с».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set: Option<Value>,
}

/// A package's title and description in one language.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextsView {
    pub lang: String,
    pub title: String,
    pub description: Option<String>,
}

/// Something a package will download: what, about how much, when (`install`, `first-use`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DownloadView {
    pub id: String,
    pub title: String,
    pub mb: u64,
    pub when: String,
}

/// The gateway's version that an installed package's newer version waits for: it is newer than this gateway and is
/// the only reason the newer version does not go here.
fn waits_for(entry: &Entry, installed: Option<&semver::Version>, state: EntryState) -> Option<String> {
    let installed = installed?;
    if state != EntryState::Incompatible || *installed >= entry.version {
        return None;
    }
    newer_needed(entry).map(ToString::to_string)
}

/// An extra feed for the panel: whose it is, what it is called, how its last read went.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedView {
    pub url: String,
    pub publisher: String,
    pub title: String,
    pub fetched_at: Option<String>,
    /// The last read did not reach it: its packages are from the copy before.
    pub offline: bool,
    pub problem: Option<String>,
    /// Its packages taken into the catalog: an id an earlier feed has is not counted.
    pub count: usize,
    /// An own source the admin added here (removable), not one the main feed names.
    pub own: bool,
    /// An own source that answered 404 or 410: its packages are gone from the catalog, the installed ones hidden.
    pub closed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogView {
    /// The feed is signed by the catalog's key: plugins and apps install from it.
    pub signed: bool,
    /// This gateway has the catalog's key at all.
    pub keyed: bool,
    /// A feed is named (the environment or the build), and not `off`.
    pub configured: bool,
    /// The owner's switch (setting packages_catalog).
    pub enabled: bool,
    /// The hidden developer option «Показывать скрытые пакеты» (setting packages.show_hidden).
    pub show_hidden: bool,
    pub url: Option<String>,
    pub fetched_at: Option<String>,
    /// The last read did not reach the feed: this is the copy before.
    pub offline: bool,
    pub problem: Option<String>,
    pub packages: Vec<CatalogEntryView>,
    /// The extra feeds the main one names, in its order, then the own sources added here.
    pub feeds: Vec<FeedView>,
    /// Previews are still coming behind the read: the panel asks again in a while for their pictures.
    pub previews_coming: bool,
}

#[derive(Default)]
struct Status {
    offline: bool,
    problem: Option<String>,
    /// Updates told on the bus already: each version once.
    announced: HashSet<String>,
    /// The extra feeds' by their address: each one named since the gateway started, read or not.
    extras: BTreeMap<String, FeedStatus>,
    /// When the copy last came through the home server (`through_home`): a copy that came old (the computer could not
    /// read its feed either) is asked again after `HOME_AGAIN`, not at every look.
    through_home: Option<std::time::Instant>,
    /// The feeds without pages beside them (their index answered 404 or 410), by address: since when.
    no_pages: HashMap<String, std::time::Instant>,
    /// The refusals written to the event log, by feed and reason: when (`refused`).
    refused: HashMap<(String, &'static str), std::time::Instant>,
    /// The languages whose texts were asked for since the gateway started: one held later wakes a read once.
    texts_tried: HashSet<String>,
    /// The feeds whose pages were asked for since the gateway started: a copy of the feed itself asks once, at the first
    /// look after a start (`pages_untried`).
    pages_tried: HashSet<String>,
}

/// A preview that did not come: from which address, when, and whether it cannot come at all (no file there, larger
/// than a preview may be, not WebP, PNG or Opus) — then it is not asked again before its version or address changes.
struct Miss {
    url: String,
    at: std::time::Instant,
    lasting: bool,
}

/// A preview to fetch: the package's id (for the journal), its key in `misses`, its folder, its file's name without
/// the extension, its address and how large it may be.
struct PreviewJob {
    id: String,
    key: (PathBuf, PathBuf),
    dir: PathBuf,
    name: String,
    url: url::Url,
    max: u64,
}

/// How an extra feed's last read went.
#[derive(Debug, Clone, Default)]
struct FeedStatus {
    offline: bool,
    problem: Option<String>,
}

/// How a read of a feed's pages went (`read_pages`).
enum Paged {
    /// The copy's index is the one, with the texts of every language held: nothing new.
    Same,
    /// A new copy is here: its text, joined, and whether its index's signature holds (none: an extra feed, or no
    /// catalog keys to check it with).
    New { text: String, signed: Option<bool> },
    /// The copy before stays: for the network (`why` the failure), or for what the site gave (`why` what).
    Failed { offline: bool, why: String },
}

/// How a read of the main feed went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    /// A new copy is here.
    New,
    /// The copy before stays: the feed is the same, or it failed.
    Kept,
    /// It came through the home server, and the extra feeds' copies with it.
    Home,
}

pub struct CatalogDeps {
    pub config: PluginsConfig,
    pub host: Arc<PluginHost>,
    pub db: Arc<Db>,
    pub settings: Arc<SettingsService>,
    pub events: EventBus,
    pub placement: PlacementNow,
    /// The home server, on the station with one: the catalog and its archives through it when the station has no
    /// internet of its own (stage 9, «через Mac»). The station checks the feed's signature and the archives' hashes
    /// itself.
    pub home: Option<Arc<dyn super::controller::HomeLink>>,
    /// The home's Турбо that gives the apps (docs/plans/home-and-devices.md, stage 5б): an app for a computer is
    /// installed here as its face and its code there, over the link.
    pub apps: Option<Arc<dyn super::controller::HomeLink>>,
}

pub struct PackageCatalog {
    source: FeedSource,
    home: Option<Arc<dyn super::controller::HomeLink>>,
    apps: Option<Arc<dyn super::controller::HomeLink>>,
    /// The catalog's signing keys: code installs only from a feed one of them signed; none, no code.
    keys: Vec<minisign_verify::PublicKey>,
    dir: PathBuf,
    host: Arc<PluginHost>,
    db: Arc<Db>,
    settings: Arc<SettingsService>,
    events: EventBus,
    placement: PlacementNow,
    status: Mutex<Status>,
    /// One read of the feed at a time.
    reading: tokio::sync::Mutex<()>,
    /// The previews that did not come, by their feed's folder and their file without its extension. In memory only:
    /// nothing written on a station's small disk, and a start asks each one again.
    misses: Mutex<HashMap<(PathBuf, PathBuf), Miss>>,
    /// The previews being fetched now, by their file without its extension: some come behind a read (`previews`).
    fetching: Mutex<HashSet<PathBuf>>,
    /// The catalog itself, for the previews that come behind a read.
    me: std::sync::Weak<PackageCatalog>,
    /// One install, update or removal at a time.
    installing: tokio::sync::Mutex<()>,
    /// Where our Node lies, and a Node of one's own (DUOWAVE_NODE): whether an app on Node downloads it first.
    node_dir: PathBuf,
    own_node: Option<PathBuf>,
    /// Where else the extra feeds and the own sources may be asked (utils/mirrors.rs).
    mirrors: Mirrors,
    /// The copies here as last read and checked, while their files stay as they were (`merged`).
    kept: Mutex<Option<KeptCopy>>,
    /// The languages a test holds, instead of the home's.
    #[cfg(any(test, feature = "testing"))]
    held: Mutex<Option<Vec<String>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Writes a file whole: beside it first, then renamed over it.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(&temporary, path)
}

impl PackageCatalog {
    pub fn new(deps: CatalogDeps) -> Arc<PackageCatalog> {
        let source = FeedSource::of(deps.config.feed_url.as_deref(), BUILT_IN_FEED);
        let catalog = PackageCatalog::with_source(deps, source);
        catalog.seed_demo(BUILT_IN_DEMO);
        catalog
    }

    /// The demo feed among the own sources, once (see the module's doc): not when it is there already, nor when the own
    /// sources are full; the mark is left either way, so a removed one stays removed.
    fn seed_demo(&self, demo: Option<&str>) {
        let Some(link) = demo.map(str::trim).filter(|link| !link.is_empty()) else { return };
        let mark = self.dir.join(DEMO_MARK);
        if mark.exists() {
            return;
        }
        let url = match feed_url(link) {
            Ok(url) => url,
            Err(problem) => {
                tracing::warn!(target: "plugins", "packages catalog: the demo feed does not read as a link: {problem}");
                return;
            }
        };
        let mut sources = self.sources();
        if !sources.iter().any(|source| feed_url(&source.url).ok().as_ref() == Some(&url))
            && sources.len() < MAX_SOURCES
        {
            sources.push(OwnSource { url: url.to_string(), added_at: now_iso() });
            if let Err(error) = self.write_sources(&sources) {
                tracing::warn!(target: "plugins", "packages catalog: the demo feed not kept: {}", error.message);
                return;
            }
            tracing::info!(target: "plugins", "packages catalog: the demo feed is among the own sources");
        }
        if let Err(error) = write_whole(&mark, now_iso().as_bytes()) {
            tracing::warn!(target: "plugins", "packages catalog: the demo mark not kept: {error}");
        }
    }

    /// The same, with the feed named here: tests.
    pub fn with_source(deps: CatalogDeps, source: FeedSource) -> Arc<PackageCatalog> {
        // A list, one key per line, read whole: a line that does not read leaves no key at all, never a shorter list.
        let keys = match deps.config.catalog_key.as_deref().map(crate::utils::verify::public_keys) {
            None => Vec::new(),
            Some(Ok(keys)) => keys,
            Some(Err(error)) => {
                tracing::warn!(target: "plugins", "packages catalog: its keys do not read ({error}): no code from the catalog");
                Vec::new()
            }
        };
        Arc::new_cyclic(|me| PackageCatalog {
            source,
            home: deps.home.clone(),
            apps: deps.apps.clone(),
            keys,
            dir: deps.config.catalog_dir.clone(),
            host: deps.host,
            db: deps.db,
            settings: deps.settings,
            events: deps.events,
            placement: deps.placement,
            status: Mutex::new(Status::default()),
            reading: tokio::sync::Mutex::new(()),
            misses: Mutex::new(HashMap::new()),
            fetching: Mutex::new(HashSet::new()),
            me: me.clone(),
            installing: tokio::sync::Mutex::new(()),
            node_dir: deps.config.node_dir.clone(),
            own_node: deps.config.own_node.clone(),
            mirrors: Mirrors::new(deps.config.mirrors.as_deref(), Some(deps.config.catalog_dir.join(mirrors::MEMORY))),
            kept: Mutex::new(None),
            #[cfg(any(test, feature = "testing"))]
            held: Mutex::new(None),
        })
    }

    pub fn enabled(&self) -> bool {
        self.settings.get(&PACKAGES_CATALOG, None).unwrap_or(true)
    }

    /// The owner's switch.
    pub fn set_enabled(&self, enabled: bool, actor: Option<Actor>) -> Result<(), ApiError> {
        self.settings.set(&PACKAGES_CATALOG, &enabled, actor)
    }

    /// The hidden developer option «Показывать скрытые пакеты»: the feeds' unlisted packages are listed too. Off
    /// unless the admin turns it on.
    pub fn show_hidden(&self) -> bool {
        self.settings.get(&PACKAGES_SHOW_HIDDEN, None).unwrap_or(false)
    }

    pub fn set_show_hidden(&self, show: bool, actor: Option<Actor>) -> Result<(), ApiError> {
        self.settings.set(&PACKAGES_SHOW_HIDDEN, &show, actor)
    }

    /// The feed's address, checked; the reason when it cannot be read.
    fn url(&self) -> Option<Result<url::Url, String>> {
        match &self.source {
            FeedSource::Url(url) => Some(feed_url(url)),
            FeedSource::Off | FeedSource::Missing => None,
        }
    }

    fn fetched(&self) -> Option<Fetched> {
        fetched_in(&self.dir)
    }

    /// The last good copy of the main feed, read again, its signature checked again: the feed's, or its pages' index's.
    fn main_copy(&self, url: &url::Url) -> Option<Feed> {
        let (text, index) = copy_in(&self.dir, url)?;
        let mut feed = parse_feed(&text, url).ok()?;
        feed.signed = match index {
            Some(index) => self.signed_by(&index, &self.pages_dir().join(catalog_pages::INDEX_SIGNATURE)),
            None => self.signed(text.as_bytes()),
        };
        Some(feed)
    }

    /// The extra feeds the main feed's copy names.
    fn declared(&self, url: &url::Url) -> Vec<ExtraFeed> {
        self.merged(url).map(|(feed, _)| feed.feeds.clone()).unwrap_or_default()
    }

    /// An extra feed's folder: its copy, its state, its previews.
    fn extra_dir(&self, url: &url::Url) -> PathBuf {
        self.dir.join(FEEDS_DIR).join(feed_folder(url))
    }

    /// The catalog as its copies here have it: the main feed's packages, then each extra feed's in the order the main
    /// one names them, then the own sources' — an id an earlier feed has is not taken from a later one. With what was
    /// left out so, by feed. Without a copy of the main feed, the own sources' alone.
    ///
    /// Read once and kept while its files stay as they were: every picture, every open panel and every phrase asks
    /// for it, and a whole read (each page's hash, the signature, the JSON) took a Lite 2 most of a second, over and
    /// over (28.12). Whoever comes meanwhile waits for that one read. Gone from memory `KEPT_IDLE` after the last look.
    fn merged(&self, url: &url::Url) -> Option<Merged> {
        let mut kept = lock(&self.kept);
        let stamp = self.stamp();
        if let Some(kept) = kept.as_mut().filter(|kept| kept.url == *url && kept.stamp == stamp) {
            kept.used = std::time::Instant::now();
            return kept.copy.clone();
        }
        // The old one goes before the new one is read: the two together are too much for a station.
        let forgetting = kept.take().is_some();
        let copy = self.read_merged(url).map(|(feed, left)| (Arc::new(feed), Arc::new(left)));
        *kept = Some(KeptCopy { url: url.clone(), stamp, copy: copy.clone(), used: std::time::Instant::now() });
        drop(kept);
        if !forgetting {
            self.forget_when_idle();
        }
        copy
    }

    /// The files the copies are read from, as they stand now.
    fn stamp(&self) -> Vec<FileStamp> {
        let mut stamp = Vec::new();
        stamp_copy(&self.dir, &mut stamp);
        stamp_file(self.dir.join(SOURCES_FILE), &mut stamp);
        let mut extras: Vec<PathBuf> = std::fs::read_dir(self.dir.join(FEEDS_DIR))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .collect();
        extras.sort();
        extras.iter().for_each(|dir| stamp_copy(dir, &mut stamp));
        stamp
    }

    /// The kept copies leave the memory once nobody asked for them for `KEPT_IDLE`. Without a runtime (a plain test)
    /// they stay.
    fn forget_when_idle(&self) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        let me = self.me.clone();
        runtime.spawn(async move {
            let mut left = KEPT_IDLE;
            loop {
                tokio::time::sleep(left).await;
                let Some(catalog) = me.upgrade() else { return };
                let mut kept = lock(&catalog.kept);
                let idle = kept.as_ref().map_or(KEPT_IDLE, |kept| kept.used.elapsed());
                if idle >= KEPT_IDLE {
                    *kept = None;
                    return;
                }
                left = KEPT_IDLE - idle;
            }
        });
    }

    fn read_merged(&self, url: &url::Url) -> Option<(Feed, Vec<String>)> {
        let main = self.main_copy(url);
        let own = self.own_among(url, main.as_ref().map_or(&[], |feed| &feed.feeds));
        let mut feed = match main {
            Some(feed) => feed,
            None if own.iter().any(|extra| text_in(&self.extra_dir(&extra.url), &extra.url).is_some()) => Feed::empty(),
            None => return None,
        };
        let mut left = Vec::new();
        for extra in feed.feeds.clone().into_iter().chain(own) {
            let Some(text) = text_in(&self.extra_dir(&extra.url), &extra.url) else { continue };
            let Ok(copy) = parse_feed(&text, &extra.url) else { continue };
            let refused = feed.take(&extra, copy);
            left.extend(refused.into_iter().map(|refused| format!("{}: {refused}", extra.url)));
        }
        Some((feed, left))
    }

    /// The own sources as `sources.json` keeps them.
    fn sources(&self) -> Vec<OwnSource> {
        std::fs::read_to_string(self.dir.join(SOURCES_FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn write_sources(&self, sources: &[OwnSource]) -> Result<(), ApiError> {
        let text = serde_json::to_vec_pretty(sources).map_err(ApiError::internal)?;
        write_whole(&self.dir.join(SOURCES_FILE), &text).map_err(ApiError::internal)
    }

    /// The own sources added here, as feeds: one the main feed is, or names already, is read as that one.
    fn own_feeds(&self, main: &url::Url) -> Vec<ExtraFeed> {
        self.own_among(main, &self.declared(main))
    }

    fn own_among(&self, main: &url::Url, declared: &[ExtraFeed]) -> Vec<ExtraFeed> {
        self.sources()
            .into_iter()
            .filter_map(|source| feed_url(&source.url).ok())
            .filter(|url| url != main && !declared.iter().any(|extra| extra.url == *url))
            .map(|url| own_feed(&url))
            .collect()
    }

    /// Every feed read after the main one: the ones it names, then the own sources.
    fn extras(&self, main: &url::Url) -> Vec<ExtraFeed> {
        let mut extras = self.declared(main);
        extras.extend(self.own_feeds(main));
        extras
    }

    /// The last good copies, read again: the main feed's (its signature checked again) and the extra feeds' after it.
    fn copy(&self, url: &url::Url) -> Option<Arc<Feed>> {
        self.merged(url).map(|(feed, _)| feed)
    }

    /// A character's catchphrases as the feed its package came from gives them in its last good copy here
    /// (`phrases`): none for a package put by hand or hidden, or when that feed has none for it — a feed adds, changes
    /// or drops them without a new version of the package.
    pub fn catchphrases(
        &self,
        package: &str,
        character: &str,
    ) -> Option<crate::characters::catchphrases::Catchphrases> {
        let main = self.url()?.ok()?;
        let choice = registry::choices(&self.db).remove(package)?;
        if choice.source != registry::SOURCE_CATALOG || choice.hidden {
            return None;
        }
        let feed = match choice.feed {
            Some(feed) => feed_url(&feed).ok()?,
            None => main.clone(),
        };
        if feed == main {
            return self.copy(&main)?.phrases.get(package)?.get(character).cloned();
        }
        let text = text_in(&self.extra_dir(&feed), &feed)?;
        parse_feed(&text, &feed).ok()?.phrases.remove(package)?.remove(character)
    }

    /// The feed as its copies here have it, nothing downloaded; None without a feed or a copy.
    fn copy_here(&self) -> Option<Arc<Feed>> {
        let Some(Ok(url)) = self.url() else { return None };
        self.copy(&url)
    }

    /// The packages the feed keeps out of the phone app (`hideInApp`), by its copies here.
    pub fn hidden_in_app(&self) -> HashSet<String> {
        self.copy_here()
            .map(|feed| {
                feed.newest().into_iter().filter(|entry| entry.hide_in_app).map(|entry| entry.id.clone()).collect()
            })
            .unwrap_or_default()
    }

    /// The installed packages' icons as pictures by their id (docs/plans/mobile-app.md): each one's preview from the feed
    /// when the picture is here, else a built-in app's emoji. The feed is read once for all of them.
    pub fn icon_urls(&self, ids: &[&str]) -> HashMap<String, String> {
        let mut icons = self.pictures(ids);
        let built_in = ids.iter().filter_map(|id| Some(((*id).to_string(), crate::icons::app_url(id)?)));
        for (id, url) in built_in {
            icons.entry(id).or_insert(url);
        }
        icons
    }

    /// The pictures of these packages by their id: the previews from the feed that are here. The feed is read once.
    pub fn pictures(&self, ids: &[&str]) -> HashMap<String, String> {
        let Some(feed) = self.copy_here().filter(|_| !ids.is_empty()) else { return HashMap::new() };
        let newest = feed.newest();
        let pictured = newest.into_iter().filter(|entry| ids.contains(&entry.id.as_str())).filter_map(|entry| {
            self.preview_file(&self.preview_dir(entry), "image")?;
            let url = format!("/api/v1/packages/catalog/{}/preview/image?v={}", entry.id, entry.version);
            Some((entry.id.clone(), url))
        });
        pictured.collect()
    }

    /// The catalog's connection cards as its copies have them (docs/plans/connections.md, §1): read in place, nothing
    /// downloaded. A card of the signed main feed is DuoWave's; one of an extra feed or an own source is checked for
    /// what such a source may not bring, and one that brings it is left out. A hidden card is left out too, and an
    /// unlisted one unless «Показывать скрытые пакеты» is on; one for a newer DuoWave is in `later_cards`.
    pub fn connection_cards(&self) -> Vec<Card> {
        self.connections(|entry, card, source| {
            if newer_needed(entry).is_some() {
                return None;
            }
            Card::read(card, source)
                .map_err(|why| {
                    tracing::info!(target: "catalog", "{}: the connection card is left out: {why}", entry.id);
                })
                .ok()
        })
    }

    /// The connection cards that need a newer DuoWave than this one, by the same rules: named with the version, never
    /// read whole.
    pub fn later_cards(&self) -> Vec<Later> {
        self.connections(|entry, card, source| Later::read(card, newer_needed(entry)?.clone(), source))
    }

    /// Each connection entry of the copies that is not hidden, read by `read` as the card's own shape and its source.
    fn connections<T>(&self, read: impl Fn(&Entry, &Value, Source) -> Option<T>) -> Vec<T> {
        let Some(Ok(url)) = self.url() else { return Vec::new() };
        if !self.enabled() {
            return Vec::new();
        }
        let Some((feed, _)) = self.merged(&url) else { return Vec::new() };
        let show_hidden = self.settings.get(&PACKAGES_SHOW_HIDDEN, None).unwrap_or(false);
        feed.newest()
            .into_iter()
            .filter(|entry| entry.kind == PackageKind::Connection && (show_hidden || !entry.unlisted))
            .filter_map(|entry| {
                let source = match &entry.extra {
                    None => Source::Main { signed: feed.signed },
                    Some(extra) => Source::Other {
                        feed: extra.url.to_string(),
                        publisher: extra.publisher.clone(),
                        own: extra.own,
                    },
                };
                let locales: serde_json::Map<String, Value> = entry
                    .locales
                    .iter()
                    .map(|(code, texts)| {
                        let texts = serde_json::json!({ "title": texts.title, "description": texts.description });
                        (code.clone(), texts)
                    })
                    .collect();
                let card = serde_json::json!({
                    "id": entry.id,
                    "version": entry.version.to_string(),
                    "title": entry.title,
                    "description": entry.description,
                    "languages": entry.languages,
                    "locales": locales,
                    "connection": entry.connection,
                    "hideInApp": entry.hide_in_app,
                });
                read(entry, &card, source)
            })
            .collect()
    }

    /// Whether the main feed's copy names an extra feed without a copy here that was not read since the gateway
    /// started: one updated over a copy an older gateway wrote reads the catalog now, not in six hours.
    fn untried(&self, url: &url::Url) -> bool {
        let declared = self.extras(url);
        let status = lock(&self.status);
        declared.iter().any(|extra| {
            !status.extras.contains_key(extra.url.as_str()) && !has_copy(&self.extra_dir(&extra.url), &extra.url)
        })
    }

    /// Whether the feed's text is signed by one of the catalog's keys (`catalog.json.minisig` beside the copy): the
    /// reserve's signature holds as well as the release key's, so the catalog moves to it without a gateway release.
    fn signed(&self, text: &[u8]) -> bool {
        self.signed_by(text, &self.dir.join(format!("catalog.json{SIGNATURE_SUFFIX}")))
    }

    /// Whether `text` is signed by one of the catalog's keys, by the signature in the file `signature`.
    fn signed_by(&self, text: &[u8], signature: &Path) -> bool {
        if self.keys.is_empty() {
            return false;
        }
        let Ok(signature) = std::fs::read_to_string(signature) else { return false };
        crate::utils::verify::verify_any(&self.keys, text, &signature).is_ok()
    }

    /// The signature's address: the feed's path and `.minisig`, the same origin.
    fn signature_url(url: &url::Url) -> url::Url {
        let mut signature = url.clone();
        signature.set_path(&format!("{}{SIGNATURE_SUFFIX}", url.path()));
        signature.set_query(None);
        signature
    }

    /// The feed as it stands: read again when there is no copy, the copy is older than 6 hours or `refresh` says
    /// so — and only with the switch on; the copy otherwise, or when the network fails. The extra feeds the main one
    /// names are read after it each time, and their packages come after its own.
    pub async fn feed(&self, refresh: bool) -> Option<Arc<Feed>> {
        let url = match self.url()? {
            Ok(url) => url,
            Err(problem) => {
                lock(&self.status).problem = Some(problem);
                return None;
            }
        };
        if self.enabled() {
            let stale = |fetched: Option<Fetched>| match fetched.filter(|fetched| fetched.url == url.as_str()) {
                None => true,
                Some(fetched) => chrono::DateTime::parse_from_rfc3339(&fetched.fetched_at).map_or(true, |at| {
                    chrono::Utc::now().signed_duration_since(at).to_std().is_ok_and(|age| age > FRESH)
                }),
            };
            let rested = || lock(&self.status).through_home.is_some_and(|at| at.elapsed() < HOME_AGAIN);
            let due = || {
                refresh
                    || (stale(self.fetched()) && !rested())
                    || !has_copy(&self.dir, &url)
                    || self.untried(&url)
                    || self.texts_wanted(&url)
                    || self.pages_untried(&url)
            };
            if due() {
                let _turn = self.reading.lock().await;
                // Another reader may have read it while this one waited.
                if due() {
                    let read = self.read(&url, refresh).await;
                    if read == Read::New || !self.dir.join(REACH).exists() {
                        self.read_reach(&url).await;
                    }
                    self.read_extras(&url, read).await;
                }
            }
        }
        self.copy(&url)
    }

    /// «Где что работает» (docs/plans/own-server.md; src/egress/reach.rs): `reach.json` beside the feed, signed as the
    /// feed is when the gateway has the catalog's keys, kept beside the copy. None there, or its signature does not
    /// match — the copy before stays (and the gateway's built-in one under it).
    async fn read_reach(&self, url: &url::Url) {
        let Ok(address) = url.join(REACH) else { return };
        let Ok(text) = install::download(address.as_str(), MAX_REACH, FEED_TIMEOUT).await else { return };
        if serde_json::from_slice::<Value>(&text).is_err() {
            tracing::warn!(target: "plugins", "packages catalog: {REACH} is not JSON; the copy before stays");
            return;
        }
        if !self.keys.is_empty() {
            let signature = install::download(&format!("{address}{SIGNATURE_SUFFIX}"), MAX_SIGNATURE, FEED_TIMEOUT)
                .await
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok());
            let signed = signature
                .is_some_and(|signature| crate::utils::verify::verify_any(&self.keys, &text, &signature).is_ok());
            if !signed {
                tracing::warn!(target: "plugins", "packages catalog: {REACH} unsigned or its signature does not match");
                return;
            }
        }
        if let Err(error) = write_whole(&self.dir.join(REACH), &text) {
            tracing::warn!(target: "plugins", "packages catalog: {REACH} not kept: {error}");
        }
    }

    /// The copy of the main feed's pages: `catalog/` in its folder.
    fn pages_dir(&self) -> PathBuf {
        self.dir.join(catalog_pages::FOLDER)
    }

    /// The languages whose texts the catalog keeps: the ones this home holds (the language packs' `held`: ru, en, the
    /// household's, every one heard here and every one a person picked for the panel).
    fn held_languages(&self) -> Vec<String> {
        #[cfg(any(test, feature = "testing"))]
        if let Some(held) = lock(&self.held).clone() {
            return held;
        }
        crate::locale::packs::global().held()
    }

    /// The languages a test holds, instead of the home's.
    #[cfg(any(test, feature = "testing"))]
    pub fn hold_languages(&self, held: &[&str]) {
        *lock(&self.held) = Some(held.iter().map(|code| code.to_string()).collect());
    }

    /// Whether the copy of the main feed's pages lacks the texts of a language held here that were not asked for since
    /// the gateway started: a language a person just picked brings its texts now, not in six hours.
    fn texts_wanted(&self, url: &url::Url) -> bool {
        let missing = catalog_pages::missing_texts(&self.pages_dir(), url, &self.held_languages());
        let status = lock(&self.status);
        missing.iter().any(|code| !status.texts_tried.contains(code))
    }

    /// Whether the copy of the main feed is the feed itself and its pages were not asked for since the gateway started: a
    /// hub updated to read pages takes them at the first look, not when the copy is six hours old. Once a start: a site
    /// without pages, or no network, waits for the next start or for the copy's age.
    fn pages_untried(&self, url: &url::Url) -> bool {
        let paged = self.fetched().is_some_and(|fetched| fetched.url == url.as_str() && fetched.pages);
        !paged && !lock(&self.status).pages_tried.contains(url.as_str())
    }

    /// The event log's `catalog.refused` (docs/plans/catalog-pages.md, «Events»): a feed's file this hub did not take,
    /// and why (`too_big`, `signature`, `hash`, `missing` or `format`). Once a feed and reason a day.
    fn refused(&self, feed: &url::Url, file: &url::Url, why: &'static str) {
        {
            let mut status = lock(&self.status);
            let key = (feed.to_string(), why);
            if status.refused.get(&key).is_some_and(|at| at.elapsed() < REFUSED_AGAIN) {
                return;
            }
            status.refused.insert(key, std::time::Instant::now());
        }
        use crate::course::{kinds, Event, How};
        let data = serde_json::json!({ "feed": feed.as_str(), "file": file.as_str(), "why": why });
        self.db.course().write(
            Event::new(crate::course::NONE, kinds::CATALOG_REFUSED, crate::course::DUOWAVE, How::Seen).data(data),
        );
    }

    /// A file of a feed's pages: the main feed's from its own host alone, an extra feed's from its mirror too.
    async fn fetch_page(&self, url: &url::Url, extra: bool) -> Result<Vec<u8>, install::Failed> {
        if extra {
            self.fetch_through(url, catalog_pages::MAX_PAGE, FEED_TIMEOUT).await
        } else {
            install::fetch(url.as_str(), catalog_pages::MAX_PAGE, FEED_TIMEOUT).await
        }
    }

    /// A feed's pages (catalog_pages.rs), when its site has them: `catalog/index.json` beside the feed, then each page
    /// and the texts of the languages held here that the copy does not have yet, each taken only when its hash is the
    /// one the index names. The files come into `<dir>/catalog/` by their hashes, and the index and `state.json` are
    /// written last: anything that does not come or does not match keeps the copy before. `Err(None)`: no pages there
    /// (404, 410: not asked again for a day), or the index did not answer and the copy here is not in pages: the feed
    /// itself is read as before, and the home server after it. `Err(Some(answer))`: the index did not answer while the
    /// copy here is in pages: that answer is settled as the feed's would be (the home server, offline), and the feed
    /// itself is not read in its place, since it lacks the packages only pages carry. `extra`: an extra feed or an own
    /// source, read through its mirror too, its index not signed.
    async fn read_pages(&self, dir: &Path, url: &url::Url, extra: bool) -> Result<Paged, Option<Answer>> {
        let Some(index_url) = catalog_pages::index_url(url) else { return Err(None) };
        // The languages held are asked for now, whatever comes: one held later wakes a single read (`texts_wanted`),
        // not one at every look while the site does not answer.
        let held = self.held_languages();
        {
            let mut status = lock(&self.status);
            status.texts_tried.extend(held.iter().cloned());
            status.pages_tried.insert(url.to_string());
        }
        if lock(&self.status).no_pages.get(url.as_str()).is_some_and(|at| at.elapsed() < NO_PAGES_AGAIN) {
            return Err(None);
        }
        let folder = dir.join(catalog_pages::FOLDER);
        let known = fetched_in(dir).filter(|fetched| fetched.url == url.as_str() && fetched.pages);
        let paged_here = known.is_some() && folder.join(catalog_pages::INDEX).is_file();
        let etag = known.and_then(|fetched| fetched.etag).filter(|_| paged_here);
        // The site may be published between the index and its pages: then the index is asked once more.
        for again in [false, true] {
            let etag = if again { None } else { etag.clone() };
            let answer = if extra {
                self.ask_through(&index_url, etag.as_deref(), catalog_pages::MAX_INDEX).await
            } else {
                ask(&index_url, etag.as_deref(), None, catalog_pages::MAX_INDEX).await
            };
            let (index_text, new_etag, same) = match answer {
                Answer::Text(text, new_etag) => (text, new_etag, false),
                Answer::Same => match std::fs::read_to_string(folder.join(catalog_pages::INDEX)) {
                    Ok(text) => (text, etag, true),
                    Err(_) => return Err(None),
                },
                Answer::Status(reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::GONE) => {
                    lock(&self.status).no_pages.insert(url.to_string(), std::time::Instant::now());
                    return Err(None);
                }
                Answer::TooBig => {
                    self.refused(url, &index_url, "too_big");
                    let why = crate::tr!(plugins::index_larger, max = catalog_pages::MAX_INDEX / 1024);
                    return Ok(Paged::Failed { offline: false, why });
                }
                answer @ (Answer::Unreachable(_) | Answer::Broken(_) | Answer::Status(_)) => {
                    return Err(paged_here.then_some(answer));
                }
            };
            let index = match catalog_pages::parse_index(&index_text, &index_url) {
                Ok(index) => index,
                Err(why) => {
                    self.refused(url, &index_url, "format");
                    return Ok(Paged::Failed { offline: false, why });
                }
            };
            let wanted = index.wanted(&folder, &held);
            if wanted.iter().map(|wanted| wanted.file.size).sum::<u64>() > catalog_pages::MAX_COPY {
                self.refused(url, &index_url, "too_big");
                let why = crate::tr!(plugins::pages_larger, max = catalog_pages::MAX_COPY / 1024 / 1024);
                return Ok(Paged::Failed { offline: false, why });
            }
            let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            let mut coming: Vec<Wanted> = Vec::new();
            for wanted in &wanted {
                match catalog_pages::kept(wanted) {
                    Some(bytes) => {
                        files.insert(wanted.file.sha256.clone(), bytes);
                    }
                    None => coming.push(wanted.clone()),
                }
            }
            if same && coming.is_empty() {
                let fetched =
                    Fetched { url: url.to_string(), etag: new_etag, fetched_at: now_iso(), closed: false, pages: true };
                let _ = write_whole(&dir.join("state.json"), &serde_json::to_vec(&fetched).unwrap_or_default());
                return Ok(Paged::Same);
            }
            let mut came: Vec<(Wanted, Result<Vec<u8>, install::Failed>)> = Vec::new();
            for group in coming.chunks(PAGES_AT_ONCE) {
                let mut asks = Vec::with_capacity(group.len());
                for wanted in group {
                    asks.push(self.fetch_page(&wanted.file.url, extra));
                }
                let answers = futures::future::join_all(asks).await;
                came.extend(group.iter().cloned().zip(answers));
            }
            let mut gone = None;
            for (wanted, result) in came {
                let name = catalog_pages::short(&wanted.file.sha256).to_string();
                match result {
                    Ok(bytes) if catalog_pages::hash(&bytes) == wanted.file.sha256 => {
                        if let Err(error) = write_whole(&wanted.path, &bytes) {
                            return Ok(Paged::Failed { offline: false, why: error.to_string() });
                        }
                        files.insert(wanted.file.sha256.clone(), bytes);
                    }
                    Ok(_) => {
                        self.refused(url, &wanted.file.url, "hash");
                        let why = crate::tr!(plugins::page_not_the_one, name = name);
                        return Ok(Paged::Failed { offline: false, why });
                    }
                    Err(failed) if failed.missing => gone = Some((wanted.file.url.clone(), name)),
                    Err(failed) if failed.too_big => {
                        self.refused(url, &wanted.file.url, "too_big");
                        let why = crate::tr!(plugins::page_larger, name = name, max = catalog_pages::MAX_PAGE / 1024);
                        return Ok(Paged::Failed { offline: false, why });
                    }
                    Err(failed) => return Ok(Paged::Failed { offline: true, why: failed.message }),
                }
            }
            if let Some((file, name)) = gone {
                if !again {
                    continue;
                }
                self.refused(url, &file, "missing");
                return Ok(Paged::Failed { offline: false, why: crate::tr!(plugins::page_named_missing, name = name) });
            }
            let joined =
                catalog_pages::join(&index, &files, &held).and_then(|text| parse_feed(&text, url).map(|_| text));
            let text = match joined {
                Ok(text) => text,
                Err(why) => {
                    self.refused(url, &index_url, "format");
                    return Ok(Paged::Failed { offline: false, why });
                }
            };
            // Its signature, when the gateway has the catalog's keys: code comes only from pages whose index one of
            // them signed.
            let signature_file = folder.join(catalog_pages::INDEX_SIGNATURE);
            let signature = if extra || self.keys.is_empty() {
                None
            } else if same {
                std::fs::read(&signature_file).ok()
            } else {
                let address = format!("{index_url}{SIGNATURE_SUFFIX}");
                install::download(&address, MAX_SIGNATURE, FEED_TIMEOUT).await.ok()
            };
            let fetched =
                Fetched { url: url.to_string(), etag: new_etag, fetched_at: now_iso(), closed: false, pages: true };
            let written = match &signature {
                Some(signature) => write_whole(&signature_file, signature),
                None => match std::fs::remove_file(&signature_file) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                    _ => Ok(()),
                },
            }
            .and_then(|()| write_whole(&folder.join(catalog_pages::INDEX), index_text.as_bytes()))
            .and_then(|()| write_whole(&dir.join("state.json"), &serde_json::to_vec(&fetched).unwrap_or_default()));
            if let Err(error) = written {
                return Ok(Paged::Failed { offline: false, why: error.to_string() });
            }
            catalog_pages::tidy(&folder, &wanted);
            forget_feed_copy(dir);
            let signed = (!extra && !self.keys.is_empty()).then(|| {
                signature.as_deref().and_then(|signature| std::str::from_utf8(signature).ok()).is_some_and(
                    |signature| crate::utils::verify::verify_any(&self.keys, index_text.as_bytes(), signature).is_ok(),
                )
            });
            if signed == Some(false) {
                self.refused(url, &index_url, "signature");
            }
            return Ok(Paged::New { text, signed });
        }
        Err(None)
    }

    /// A read of the main feed's pages, settled as a read of the feed itself is: the previews, the status, the log.
    async fn took_pages(&self, url: &url::Url, paged: Paged) -> Read {
        let settle = |offline: bool, problem: Option<String>| {
            let mut status = lock(&self.status);
            status.offline = offline;
            status.problem = problem;
        };
        match paged {
            Paged::Same => {
                self.previews_again(&self.dir, url).await;
                settle(false, None);
                Read::Kept
            }
            Paged::Failed { offline, why } => {
                tracing::warn!(target: "plugins", "packages catalog: {url}: {why}; the copy before stays");
                let problem = if offline {
                    crate::tr!(plugins::catalog_is_unavailable, error = why)
                } else {
                    crate::tr!(plugins::catalog_not_taken, problem = why)
                };
                settle(offline, Some(problem));
                Read::Kept
            }
            Paged::New { text, signed } => {
                let Ok(feed) = parse_feed(&text, url) else { return Read::Kept };
                for skipped in &feed.skipped {
                    tracing::warn!(target: "plugins", "packages catalog: left out — {skipped}");
                }
                self.previews(&self.dir, &feed).await;
                if signed == Some(false) {
                    tracing::warn!(target: "plugins", "packages catalog: its index's signature is missing or does not match: no code from it");
                    settle(false, Some(crate::tr!(plugins::catalog_signature_did)));
                    return Read::New;
                }
                settle(false, None);
                tracing::info!(target: "plugins", "packages catalog: {} package(s) from {url} in pages", feed.packages.len());
                Read::New
            }
        }
    }

    /// Reads the main feed: a new copy with its previews, or the copy before and why. `refresh` — a person asked to
    /// check now: through the home server too, its copy is read again first.
    async fn read(&self, url: &url::Url, refresh: bool) -> Read {
        let unanswered = match self.read_pages(&self.dir, url, false).await {
            Ok(paged) => return self.took_pages(url, paged).await,
            Err(unanswered) => unanswered,
        };
        // The feed itself: the copy's ETag is its only when the copy is the feed, not its pages.
        let known = self.fetched().filter(|fetched| fetched.url == url.as_str() && !fetched.pages);
        let etag =
            known.as_ref().and_then(|fetched| fetched.etag.clone()).filter(|_| self.dir.join("catalog.json").exists());
        let failed = |problem: String| {
            tracing::warn!(target: "plugins", "packages catalog: {problem}; the copy before stays");
            let mut status = lock(&self.status);
            status.offline = false;
            status.problem = Some(problem);
            Read::Kept
        };
        let offline = |error: String| {
            tracing::warn!(target: "plugins", "packages catalog: {url}: {error}; the copy before stays");
            let mut status = lock(&self.status);
            status.offline = true;
            status.problem = Some(crate::tr!(plugins::catalog_is_unavailable, error = error));
            Read::Kept
        };
        let answer = match unanswered {
            Some(answer) => answer,
            None => ask(url, etag.as_deref(), None, MAX_FEED).await,
        };
        let (text, new_etag) = match answer {
            Answer::Text(text, new_etag) => (text, new_etag),
            Answer::Same => {
                let fetched =
                    Fetched { url: url.to_string(), etag, fetched_at: now_iso(), closed: false, pages: false };
                let _ = write_whole(&self.dir.join("state.json"), &serde_json::to_vec(&fetched).unwrap_or_default());
                self.previews_again(&self.dir, url).await;
                let mut status = lock(&self.status);
                status.offline = false;
                status.problem = None;
                return Read::Kept;
            }
            // No internet of its own: the computer at home may have it.
            Answer::Unreachable(error) => {
                return if self.through_home(url, refresh).await { Read::Home } else { offline(error) };
            }
            Answer::Broken(error) => return offline(error),
            Answer::Status(code) => {
                if code.is_server_error() && self.through_home(url, refresh).await {
                    return Read::Home;
                }
                return failed(crate::tr!(plugins::catalog_answered_http, code = code));
            }
            Answer::TooBig => {
                self.refused(url, url, "too_big");
                return failed(crate::tr!(plugins::catalog_is_larger, max_feed = MAX_FEED / 1024));
            }
        };
        let now = now_iso();
        let feed = match parse_feed(&text, url) {
            Ok(feed) => feed,
            Err(problem) => return failed(crate::tr!(plugins::catalog_could_not, problem = problem)),
        };
        for skipped in &feed.skipped {
            tracing::warn!(target: "plugins", "packages catalog: left out — {skipped}");
        }
        self.previews(&self.dir, &feed).await;
        // Its signature, when the gateway has the catalog's keys: code comes only from a feed one of them signed.
        let signature = if self.keys.is_empty() {
            None
        } else {
            install::download(Self::signature_url(url).as_str(), MAX_SIGNATURE, FEED_TIMEOUT).await.ok()
        };
        let fetched = Fetched { url: url.to_string(), etag: new_etag, fetched_at: now, closed: false, pages: false };
        let signature_file = self.dir.join(format!("catalog.json{SIGNATURE_SUFFIX}"));
        let written = write_whole(&self.dir.join("catalog.json"), text.as_bytes())
            .and_then(|()| match &signature {
                Some(signature) => write_whole(&signature_file, signature),
                None => match std::fs::remove_file(&signature_file) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                    _ => Ok(()),
                },
            })
            .and_then(|()| {
                write_whole(&self.dir.join("state.json"), &serde_json::to_vec(&fetched).unwrap_or_default())
            });
        if let Err(error) = written {
            return failed(crate::tr!(plugins::catalog_copy_was, error = error));
        }
        // The copy is the feed now: the pages of a copy before go.
        let _ = std::fs::remove_dir_all(self.pages_dir());
        if !self.keys.is_empty() && !self.signed(text.as_bytes()) {
            self.refused(url, &Self::signature_url(url), "signature");
            tracing::warn!(target: "plugins", "packages catalog: its signature is missing or does not match: no code from it");
            lock(&self.status).problem = Some(crate::tr!(plugins::catalog_signature_did));
            return Read::New;
        }
        {
            let mut status = lock(&self.status);
            status.offline = false;
            status.problem = None;
        }
        tracing::info!(target: "plugins", "packages catalog: {} package(s) from {url}", feed.packages.len());
        Read::New
    }

    /// After a read of the main feed: each extra feed its copy names is read in turn — unless they came through the
    /// home server with it — and the folders of the ones it no longer names go. When anything new came, the ids a
    /// later feed could not take are logged and the installed packages with newer versions told.
    async fn read_extras(&self, url: &url::Url, main: Read) {
        let declared = self.declared(url);
        let own = self.own_feeds(url);
        self.forget_extras(&declared.iter().chain(&own).cloned().collect::<Vec<_>>());
        let mut new = main != Read::Kept;
        if main != Read::Home {
            for extra in &declared {
                new |= self.read_extra(extra).await;
            }
        }
        // The own sources: read here even when the main feed came through the home server — it does not bring them.
        for extra in &own {
            new |= self.read_extra(extra).await;
        }
        {
            // Each one named counts as tried now, the ones a home server did not bring too.
            let mut status = lock(&self.status);
            for extra in declared.iter().chain(&own) {
                status.extras.entry(extra.url.to_string()).or_default();
            }
        }
        if !new {
            return;
        }
        self.apply_hidden(url);
        let Some((feed, left)) = self.merged(url) else { return };
        for refused in left.iter() {
            tracing::warn!(target: "plugins", "packages catalog: not taken from {refused}");
        }
        self.announce(&feed);
    }

    /// The installed packages each feed hides, by the copies here: one installed from a feed is hidden while that feed
    /// says `hidden` for it, or is an own source that closed; shown again when it stops. A package from a feed with no
    /// word here (no copy, not named any more) stays as it was. One from the catalog before 0.6.0 (no feed noted) is
    /// the main feed's.
    fn apply_hidden(&self, main: &url::Url) {
        // By feed address: the ids it hides, or None — it closed and hides all.
        let mut hides: BTreeMap<String, Option<std::collections::BTreeSet<String>>> = BTreeMap::new();
        if let Some(copy) = self.main_copy(main) {
            hides.insert(main.to_string(), Some(copy.hidden));
        }
        for extra in self.extras(main) {
            let dir = self.extra_dir(&extra.url);
            let closed = fetched_in(&dir).is_some_and(|fetched| fetched.closed && fetched.url == extra.url.as_str());
            if extra.own && closed {
                hides.insert(extra.url.to_string(), None);
            } else if let Some(copy) = text_in(&dir, &extra.url).and_then(|text| parse_feed(&text, &extra.url).ok()) {
                hides.insert(extra.url.to_string(), Some(copy.hidden));
            }
        }
        let mut changed = Vec::new();
        for (id, choice) in registry::choices(&self.db) {
            if choice.source != registry::SOURCE_CATALOG {
                continue;
            }
            let feed = choice.feed.clone().unwrap_or_else(|| main.to_string());
            let Some(hides) = hides.get(&feed) else { continue };
            let hidden = hides.as_ref().is_none_or(|ids| ids.contains(&id));
            match registry::set_hidden(&self.db, &id, hidden) {
                Ok(true) => changed.push((id, hidden)),
                Ok(false) => {}
                Err(error) => tracing::warn!(target: "plugins", "{id}: hidden is not noted: {error}"),
            }
        }
        if changed.is_empty() {
            return;
        }
        self.host.rescan();
        for (id, hidden) in changed {
            let change = if hidden { "hidden" } else { "shown" };
            tracing::info!(target: "plugins", "{id}: {change} by its feed");
            self.host.announce(&id, change, None, None);
        }
    }

    /// Reads an extra feed into its folder: a new copy with its previews, or the copy before and why. Whether a new
    /// copy came.
    async fn read_extra(&self, extra: &ExtraFeed) -> bool {
        let (url, title) = (&extra.url, &extra.title);
        let dir = self.extra_dir(url);
        let unanswered = match self.read_pages(&dir, url, true).await {
            Err(unanswered) => unanswered,
            Ok(paged) => {
                let outcome = match paged {
                    Paged::Same => {
                        self.previews_again(&dir, url).await;
                        Ok(false)
                    }
                    Paged::New { text, .. } => match parse_feed(&text, url) {
                        Ok(feed) => {
                            for skipped in &feed.skipped {
                                tracing::warn!(target: "plugins", "packages catalog: {url}: left out — {skipped}");
                            }
                            self.previews(&dir, &feed).await;
                            tracing::info!(target: "plugins", "packages catalog: {} package(s) from {url} in pages ({})", feed.packages.len(), extra.publisher);
                            Ok(true)
                        }
                        Err(problem) => {
                            Err((false, crate::tr!(plugins::feed_title_could, title = title, problem = problem)))
                        }
                    },
                    Paged::Failed { offline: true, why } => {
                        Err((true, crate::tr!(plugins::feed_title_is, title = title, error = why)))
                    }
                    Paged::Failed { offline: false, why } => {
                        Err((false, crate::tr!(plugins::feed_title_not_taken, title = title, problem = why)))
                    }
                };
                return self.settle_extra(url, outcome);
            }
        };
        // The feed itself: the copy's ETag is its only when the copy is the feed, not its pages. Its pages' index that
        // did not answer, while the copy here is in pages, is settled as the feed's answer, the feed not read.
        let known = fetched_in(&dir).filter(|fetched| fetched.url == url.as_str() && !fetched.pages);
        let etag = known.and_then(|fetched| fetched.etag).filter(|_| dir.join("catalog.json").exists());
        let mut answer = match unanswered {
            Some(answer) => answer,
            None => self.ask_through(url, etag.as_deref(), MAX_FEED).await,
        };
        // Closed to this gateway, open to the computer at home (a tester's Station Mini 2, 22.11: DuoWave Store and the
        // demo feed did not answer it, the computer beside it read them): the computer's copy, when it reads that feed.
        // As for the main feed, a server's error too (a proxy in front of the feed answers 5xx when it cannot pass).
        let mut through_home: Option<Option<String>> = None;
        let failed = match &answer {
            Answer::Unreachable(error) | Answer::Broken(error) => Some(error.clone()),
            Answer::Status(code) if code.is_server_error() => Some(format!("HTTP {code}")),
            _ => None,
        };
        if let Some(error) = failed {
            match self.extra_through_home(url).await {
                Ok((text, fetched_at)) => {
                    through_home = Some(fetched_at);
                    answer = Answer::Text(text, None);
                }
                Err(Some(why)) => {
                    answer = Answer::Unreachable(crate::tr!(plugins::error_not_through, error = error, why = why));
                }
                Err(None) => {}
            }
        }
        // A new copy, or none: (offline, why).
        let outcome = match answer {
            Answer::Same => {
                let fetched =
                    Fetched { url: url.to_string(), etag, fetched_at: now_iso(), closed: false, pages: false };
                let _ = write_whole(&dir.join("state.json"), &serde_json::to_vec(&fetched).unwrap_or_default());
                self.previews_again(&dir, url).await;
                Ok(false)
            }
            Answer::Unreachable(error) | Answer::Broken(error) => {
                Err((true, crate::tr!(plugins::feed_title_is, title = title, error = error)))
            }
            // An own source taken down: closed — its copy goes, and what came from it is hidden.
            Answer::Status(code)
                if extra.own && matches!(code, reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::GONE) =>
            {
                let was = fetched_in(&dir).is_some_and(|fetched| fetched.closed && fetched.url == url.as_str());
                let _ = std::fs::remove_dir_all(&dir);
                let fetched =
                    Fetched { url: url.to_string(), etag: None, fetched_at: now_iso(), closed: true, pages: false };
                let _ = write_whole(&dir.join("state.json"), &serde_json::to_vec(&fetched).unwrap_or_default());
                if !was {
                    tracing::info!(target: "plugins", "packages catalog: {url}: HTTP {code} — the own source is closed");
                }
                let mut status = lock(&self.status);
                status.extras.insert(
                    url.to_string(),
                    FeedStatus {
                        offline: false,
                        problem: Some(crate::tr!(plugins::source_title_is, title = title, code = code)),
                    },
                );
                return !was;
            }
            Answer::Status(code) => Err((false, crate::tr!(plugins::feed_title_answered, title = title, code = code))),
            Answer::TooBig => {
                self.refused(url, url, "too_big");
                Err((false, crate::tr!(plugins::feed_title_is_larger, title = title, max_feed = MAX_FEED / 1024)))
            }
            Answer::Text(text, new_etag) => match parse_feed(&text, url) {
                Err(problem) => Err((false, crate::tr!(plugins::feed_title_could, title = title, problem = problem))),
                Ok(feed) => {
                    for skipped in &feed.skipped {
                        tracing::warn!(target: "plugins", "packages catalog: {url}: left out — {skipped}");
                    }
                    if !feed.feeds.is_empty() {
                        tracing::info!(target: "plugins", "packages catalog: {url}: names feeds of its own — only the main feed's are read");
                    }
                    self.previews(&dir, &feed).await;
                    // Through the computer: as old as it says its copy is.
                    let fetched_at = through_home.clone().flatten().unwrap_or_else(now_iso);
                    let fetched =
                        Fetched { url: url.to_string(), etag: new_etag, fetched_at, closed: false, pages: false };
                    let written = write_whole(&dir.join("catalog.json"), text.as_bytes()).and_then(|()| {
                        write_whole(&dir.join("state.json"), &serde_json::to_vec(&fetched).unwrap_or_default())
                    });
                    match written {
                        Ok(()) => {
                            // The copy is the feed now: the pages of a copy before go.
                            let _ = std::fs::remove_dir_all(dir.join(catalog_pages::FOLDER));
                            let way = if through_home.is_some() { " through the home server" } else { "" };
                            tracing::info!(target: "plugins", "packages catalog: {} package(s) from {url}{way} ({})", feed.packages.len(), extra.publisher);
                            Ok(true)
                        }
                        Err(error) => Err((false, crate::tr!(plugins::copy_of_feed, title = title, error = error))),
                    }
                }
            },
        };
        self.settle_extra(url, outcome)
    }

    /// An extra feed's read settled: its status, and whether a new copy came.
    fn settle_extra(&self, url: &url::Url, outcome: Result<bool, (bool, String)>) -> bool {
        let mut status = lock(&self.status);
        let state = status.extras.entry(url.to_string()).or_default();
        match outcome {
            Ok(new) => {
                *state = FeedStatus::default();
                new
            }
            Err((offline, problem)) => {
                tracing::warn!(target: "plugins", "packages catalog: {url}: {problem}; the copy before stays");
                *state = FeedStatus { offline, problem: Some(problem) };
                false
            }
        }
    }

    /// The extra feeds the main one no longer names (and the own sources no longer added): their folders go, and
    /// what was known of them.
    fn forget_extras(&self, declared: &[ExtraFeed]) {
        let named: HashSet<String> = declared.iter().map(|extra| feed_folder(&extra.url)).collect();
        for folder in std::fs::read_dir(self.dir.join(FEEDS_DIR)).into_iter().flatten().flatten() {
            let name = folder.file_name().to_string_lossy().into_owned();
            // A version's folder is the previews of a main feed's package that happens to be called `feeds`.
            if named.contains(&name) || semver::Version::parse(&name).is_ok() {
                continue;
            }
            tracing::info!(target: "plugins", "packages catalog: the feed {name} is no longer named — its copy goes");
            let _ = std::fs::remove_dir_all(folder.path());
        }
        lock(&self.status).extras.retain(|url, _| declared.iter().any(|extra| extra.url.as_str() == url));
    }

    /// An extra feed through the home server (`/home/v1/catalog/feed`), when this gateway cannot read it itself: the
    /// computer's copy and when it was read (`fetchedAt`). Err(None) — no computer at home to ask; Err(why) — it was
    /// asked and has no copy (it does not read that feed, or it is older than this way: 404), or did not answer. Its
    /// packages are taken as any extra feed's: code only by the main feed's pin of the very archive, which the
    /// installer checks by its hash.
    async fn extra_through_home(&self, url: &url::Url) -> Result<(String, Option<String>), Option<String>> {
        let Some((home, key)) = self.home.as_ref().and_then(|home| home.up()) else { return Err(None) };
        let answer = crate::utils::http::client_without_redirects()
            .get(format!("{}/home/v1/catalog/feed", home.trim_end_matches('/')))
            .query(&[("url", url.as_str())])
            .bearer_auth(key)
            .timeout(FEED_TIMEOUT * 2)
            .send()
            .await
            .map_err(|error| Some(crate::utils::http::why_failed(&error)))?;
        let status = answer.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(Some(crate::tr!(plugins::computer_does_not)));
        }
        if !status.is_success() {
            return Err(Some(format!("HTTP {status}")));
        }
        let body: Value = answer.json().await.map_err(|error| Some(crate::utils::http::why_failed(&error)))?;
        let body = body.get("message").cloned().unwrap_or(body);
        let text = body
            .get("feed")
            .and_then(Value::as_str)
            .filter(|_| body.get("url").and_then(Value::as_str) == Some(url.as_str()))
            .ok_or_else(|| Some(crate::tr!(plugins::computer_does_not)))?;
        let fetched_at = body
            .get("fetchedAt")
            .and_then(Value::as_str)
            .filter(|at| {
                chrono::DateTime::parse_from_rfc3339(at)
                    .is_ok_and(|at| at.with_timezone(&chrono::Utc) <= chrono::Utc::now())
            })
            .map(str::to_string);
        tracing::info!(target: "plugins", "packages catalog: {url}: closed to this gateway, its copy through the home server");
        Ok((text.to_string(), fetched_at))
    }

    /// The feed through the home server (`/home/v1/catalog`): its copy of the same feed and its signature, written here
    /// as if read; the signature is checked here with this gateway's own key. The extra feeds' copies come with it
    /// (`feeds`: none from a computer older than them — the main feed alone then). Whether it came. The copy is as old
    /// as the computer says it is (`fetchedAt`), not as old as this moment: a copy six hours old is read again soon,
    /// and the computer reads its feed again when it is that old (`fresh` — at once, a person here asked to check now).
    async fn through_home(&self, url: &url::Url, fresh: bool) -> bool {
        let Some((home, key)) = self.home.as_ref().and_then(|home| home.up()) else { return false };
        let answer = crate::utils::http::client_without_redirects()
            // The languages it keeps: the computer gives the texts of these alone (`export_for_station`).
            .get(format!(
                "{}/home/v1/catalog?pages={}{}",
                home.trim_end_matches('/'),
                self.held_languages().join(","),
                if fresh { "&fresh=1" } else { "" }
            ))
            .bearer_auth(key)
            // The computer may read its feed and the feeds it names before it answers.
            .timeout(FEED_TIMEOUT * 3)
            .send()
            .await;
        let Ok(answer) = answer else { return false };
        let Ok(body) = answer.json::<Value>().await else { return false };
        let body = body.get("message").cloned().unwrap_or(body);
        if body.get("url").and_then(Value::as_str) != Some(url.as_str()) {
            return false;
        }
        // When the computer read it (a computer before 20.11 does not say: now, as before).
        let fetched_at = body
            .get("fetchedAt")
            .and_then(Value::as_str)
            .filter(|at| {
                chrono::DateTime::parse_from_rfc3339(at)
                    .is_ok_and(|at| at.with_timezone(&chrono::Utc) <= chrono::Utc::now())
            })
            .map(str::to_string)
            .unwrap_or_else(now_iso);
        let feed = match body.get("pages").filter(|pages| pages.is_object()) {
            Some(pages) => self.pages_from_home(url, pages, &fetched_at),
            None => self.feed_from_home(url, &body, &fetched_at),
        };
        let Some(feed) = feed else { return false };
        // The extra feeds' copies, of the feeds this main one names.
        for copy in body.get("feeds").and_then(Value::as_array).into_iter().flatten() {
            let address = copy.get("url").and_then(Value::as_str);
            let Some(extra) = feed.feeds.iter().find(|extra| Some(extra.url.as_str()) == address) else { continue };
            let Some(text) = copy.get("feed").and_then(Value::as_str) else { continue };
            if parse_feed(text, &extra.url).is_err() {
                continue;
            }
            let dir = self.extra_dir(&extra.url);
            let fetched = Fetched {
                url: extra.url.to_string(),
                etag: None,
                fetched_at: fetched_at.clone(),
                closed: false,
                pages: false,
            };
            let written = write_whole(&dir.join("catalog.json"), text.as_bytes())
                .and_then(|()| write_whole(&dir.join("state.json"), &serde_json::to_vec(&fetched).unwrap_or_default()));
            if written.is_ok() {
                lock(&self.status).extras.insert(extra.url.to_string(), FeedStatus::default());
            }
        }
        {
            let mut status = lock(&self.status);
            status.offline = false;
            status.problem = None;
            status.through_home = Some(std::time::Instant::now());
        }
        tracing::info!(target: "plugins", "packages catalog: {} package(s) through the home server", feed.packages.len());
        true
    }

    /// The feed itself from the home server, with its signature, written here as if read: the copy of its pages before
    /// goes. None when it does not read or is not written.
    fn feed_from_home(&self, url: &url::Url, body: &Value, fetched_at: &str) -> Option<Feed> {
        let text = body.get("feed").and_then(Value::as_str)?;
        let feed = parse_feed(text, url).ok()?;
        let fetched = Fetched {
            url: url.to_string(),
            etag: None,
            fetched_at: fetched_at.to_string(),
            closed: false,
            pages: false,
        };
        let signature_file = self.dir.join(format!("catalog.json{SIGNATURE_SUFFIX}"));
        write_whole(&self.dir.join("catalog.json"), text.as_bytes())
            .and_then(|()| match body.get("signature").and_then(Value::as_str) {
                Some(signature) => write_whole(&signature_file, signature.as_bytes()),
                None => std::fs::remove_file(&signature_file).or(Ok(())),
            })
            .and_then(|()| write_whole(&self.dir.join("state.json"), &serde_json::to_vec(&fetched).unwrap_or_default()))
            .ok()?;
        let _ = std::fs::remove_dir_all(self.pages_dir());
        Some(feed)
    }

    /// The feed's pages from the home server (`pages`: its index, the index's signature and each file it names that the
    /// computer has, by hash), written here as if read: every page and the texts of the languages held here, each
    /// checked against the index here. The index's signature is checked at every read of the copy, with this
    /// gateway's own keys. None when a page is missing or does not match.
    fn pages_from_home(&self, url: &url::Url, pages: &Value, fetched_at: &str) -> Option<Feed> {
        let index_text = pages.get("index").and_then(Value::as_str)?;
        let index = catalog_pages::parse_index(index_text, &catalog_pages::index_url(url)?).ok()?;
        let folder = self.pages_dir();
        let held = self.held_languages();
        let wanted = index.wanted(&folder, &held);
        let given = pages.get("files").and_then(Value::as_object);
        let mut files = BTreeMap::new();
        for wanted in &wanted {
            let bytes = match catalog_pages::kept(wanted) {
                Some(bytes) => bytes,
                None => {
                    let text = given.and_then(|given| given.get(&wanted.file.sha256)).and_then(Value::as_str);
                    let Some(text) = text else {
                        // Texts the computer does not keep: the packages show in their own language.
                        if wanted.language.is_some() {
                            continue;
                        }
                        return None;
                    };
                    if catalog_pages::hash(text.as_bytes()) != wanted.file.sha256 {
                        return None;
                    }
                    write_whole(&wanted.path, text.as_bytes()).ok()?;
                    text.as_bytes().to_vec()
                }
            };
            files.insert(wanted.file.sha256.clone(), bytes);
        }
        let joined = catalog_pages::join(&index, &files, &held).ok()?;
        let feed = parse_feed(&joined, url).ok()?;
        let signature_file = folder.join(catalog_pages::INDEX_SIGNATURE);
        let fetched = Fetched {
            url: url.to_string(),
            etag: None,
            fetched_at: fetched_at.to_string(),
            closed: false,
            pages: true,
        };
        let written = match pages.get("signature").and_then(Value::as_str) {
            Some(signature) => write_whole(&signature_file, signature.as_bytes()),
            None => std::fs::remove_file(&signature_file).or(Ok(())),
        }
        .and_then(|()| write_whole(&folder.join(catalog_pages::INDEX), index_text.as_bytes()))
        .and_then(|()| write_whole(&self.dir.join("state.json"), &serde_json::to_vec(&fetched).unwrap_or_default()));
        written.ok()?;
        catalog_pages::tidy(&folder, &wanted);
        forget_feed_copy(&self.dir);
        Some(feed)
    }

    /// A file of the feed (an archive, a preview): straight or from its mirror, or through the home server when that
    /// fails.
    async fn download(&self, url: &url::Url, max: u64, timeout: Duration) -> Result<Vec<u8>, install::Failed> {
        match self.fetch_through(url, max, timeout).await {
            Ok(bytes) => Ok(bytes),
            Err(failed) => {
                let Some((home, key)) = self.home.as_ref().and_then(|home| home.up()) else { return Err(failed) };
                let answer = crate::utils::http::client_without_redirects()
                    .get(format!("{}/home/v1/catalog/file", home.trim_end_matches('/')))
                    .query(&[("url", url.as_str())])
                    .bearer_auth(key)
                    .timeout(timeout)
                    .send()
                    .await
                    .map_err(|_| failed.clone())?;
                let status = answer.status();
                if !status.is_success() {
                    return Err(install::Failed {
                        message: crate::tr!(plugins::error_through_computer, error = failed.message, status = status),
                        missing: failed.missing || matches!(status.as_u16(), 404 | 410),
                        too_big: failed.too_big,
                    });
                }
                let bytes = answer.bytes().await.map_err(|_| failed.clone())?;
                if bytes.len() as u64 > max {
                    return Err(install::Failed {
                        message: crate::tr!(plugins::file_is_larger_than_max, max = max / 1024),
                        missing: false,
                        too_big: true,
                    });
                }
                Ok(bytes.to_vec())
            }
        }
    }

    /// `ask` at the feed's own address, then at its mirror's (utils/mirrors.rs). A failure on the way or a server's
    /// error moves on to the next source; so does a mirror's 404 (a mirror behind, or one without this feed), while its
    /// 410 is taken as said: the feed was closed where the mirror copies from. The feed's own answer when none came.
    async fn ask_through(&self, url: &url::Url, etag: Option<&str>, max: u64) -> Answer {
        let sources = self.mirrors.sources(url);
        let (mut own, mut last) = (None, None);
        for (n, source) in sources.iter().enumerate() {
            // The last source is waited for to the end: there is nothing to move on to.
            let stall = (n + 1 < sources.len()).then_some(mirrors::STALL);
            let answer = ask(&source.url, etag, stall, max).await;
            let next = match &answer {
                Answer::Unreachable(_) | Answer::Broken(_) => true,
                Answer::Status(code) => {
                    code.is_server_error() || (source.mirror && *code == reqwest::StatusCode::NOT_FOUND)
                }
                _ => false,
            };
            if !next {
                if sources.len() > 1 {
                    self.mirrors.answered(source);
                    if source.mirror {
                        tracing::info!(target: "plugins", "packages catalog: {url}: from its mirror");
                    }
                }
                return answer;
            }
            if source.mirror {
                last = Some(answer);
            } else {
                own = Some(answer);
            }
        }
        own.or(last).unwrap_or_else(|| Answer::Unreachable(String::new()))
    }

    /// A file at `url`, from the feed's own host or from its mirror (utils/mirrors.rs): a failure on the way, a
    /// server's error or a stall moves on to the next source. The feed's own host saying the file is not there (404,
    /// 410), or a file too big, is the answer. The feed's own failure when none came. Without a mirror: `install::fetch`.
    async fn fetch_through(&self, url: &url::Url, max: u64, timeout: Duration) -> Result<Vec<u8>, install::Failed> {
        let sources = self.mirrors.sources(url);
        let (mut own, mut last) = (None, None);
        for (n, source) in sources.iter().enumerate() {
            // The last source is waited for to the end: there is nothing to move on to.
            let stall = (n + 1 < sources.len()).then_some(mirrors::STALL);
            match install::fetch_within(source.url.as_str(), max, timeout, stall).await {
                Ok(bytes) => {
                    if sources.len() > 1 {
                        self.mirrors.answered(source);
                        if source.mirror {
                            tracing::info!(target: "plugins", "packages catalog: {url}: from its mirror");
                        }
                    }
                    return Ok(bytes);
                }
                Err(failed) if failed.too_big || (failed.missing && !source.mirror) => return Err(failed),
                Err(failed) if source.mirror => last = Some(failed),
                Err(failed) => own = Some(failed),
            }
        }
        Err(own.or(last).unwrap_or_else(|| install::Failed { message: String::new(), missing: false, too_big: false }))
    }

    /// Whether `export_for_station` has a copy to give, without reading the copy: the feed's address, its folder's
    /// note that the copy there is of that address, and the file. The helper's contract asks it at every look of a
    /// station (home_server/serve.rs, ability `catalog`); the whole feed is too much to read every 15 s.
    pub fn has_copy_for_station(&self) -> bool {
        let Some(Ok(url)) = self.url() else { return false };
        has_copy(&self.dir, &url)
    }

    /// For the station's gateway that leans on this computer: the copy of the feed, and the copies of the extra feeds it
    /// names (`feeds: [{url, feed}]`). A station that reads pages (`pages`: the languages it keeps, `ru,en,…`) gets the
    /// copy's pages as they are here, when the copy is in pages: the index, its signature, every page and the texts of
    /// those languages that are here, by hash; the station checks them itself. Else the feed itself with its signature:
    /// when the copy here is in pages, `catalog.json` is read for it now (the site keeps it for gateways before pages),
    /// and when that fails it gets the pages joined, unsigned.
    pub async fn export_for_station(&self, pages: Option<&str>) -> Option<Value> {
        let url = self.url().and_then(Result::ok)?;
        let fetched = self.fetched().filter(|fetched| fetched.url == url.as_str());
        let paged = fetched.as_ref().is_some_and(|fetched| fetched.pages);
        // When this computer read it: the station keeps the copy as old as it is.
        let fetched_at = fetched.map(|fetched| fetched.fetched_at);
        if let Some(languages) = pages.filter(|_| paged) {
            let folder = self.pages_dir();
            let index = std::fs::read_to_string(folder.join(catalog_pages::INDEX)).ok()?;
            let signature = std::fs::read_to_string(folder.join(catalog_pages::INDEX_SIGNATURE)).ok();
            let parsed = catalog_pages::parse_index(&index, &catalog_pages::index_url(&url)?).ok()?;
            let languages: Vec<String> =
                languages.split(',').filter(|code| catalog_pages::language_code(code)).map(str::to_string).collect();
            let files: serde_json::Map<String, Value> = parsed
                .wanted(&folder, &languages)
                .iter()
                .filter_map(|wanted| {
                    let text = String::from_utf8(catalog_pages::kept(wanted)?).ok()?;
                    Some((wanted.file.sha256.clone(), Value::String(text)))
                })
                .collect();
            return Some(serde_json::json!({
                "url": url.as_str(), "pages": { "index": index, "signature": signature, "files": files },
                "feeds": self.extra_copies(&url), "fetchedAt": fetched_at
            }));
        }
        let (feed, signature) = if paged {
            match ask(&url, None, None, MAX_FEED).await {
                Answer::Text(text, _) => {
                    let signature = install::download(Self::signature_url(&url).as_str(), MAX_SIGNATURE, FEED_TIMEOUT)
                        .await
                        .ok()
                        .and_then(|bytes| String::from_utf8(bytes).ok());
                    (text, signature)
                }
                _ => (text_in(&self.dir, &url)?, None),
            }
        } else {
            let feed = text_in(&self.dir, &url)?;
            (feed, std::fs::read_to_string(self.dir.join(format!("catalog.json{SIGNATURE_SUFFIX}"))).ok())
        };
        Some(serde_json::json!({
            "url": url.as_str(), "feed": feed, "signature": signature, "feeds": self.extra_copies(&url),
            "fetchedAt": fetched_at
        }))
    }

    /// The copies of the extra feeds the main one names, for a station: `[{url, feed}]`.
    fn extra_copies(&self, url: &url::Url) -> Vec<Value> {
        self.declared(url)
            .into_iter()
            .filter_map(|extra| {
                let copy = text_in(&self.extra_dir(&extra.url), &extra.url)?;
                Some(serde_json::json!({ "url": extra.url.as_str(), "feed": copy }))
            })
            .collect()
    }

    /// For the station's gateway that cannot read one of its extra feeds itself (a tester's Station Mini 2, 22.11:
    /// DuoWave Store and the demo feed closed to it, open to the computer beside it): this computer's copy of that
    /// feed, when it reads it too — one the main feed names or an own source added here — with when it was read. None
    /// for a feed this computer does not read: it is no proxy for any address.
    pub fn feed_for_station(&self, wanted: &str) -> Option<Value> {
        let main = self.url().and_then(Result::ok)?;
        let wanted = feed_url(wanted).ok()?;
        let extra = self.extras(&main).into_iter().find(|extra| extra.url == wanted)?;
        let dir = self.extra_dir(&extra.url);
        let feed = text_in(&dir, &extra.url)?;
        let fetched_at = fetched_in(&dir).map(|fetched| fetched.fetched_at);
        Some(serde_json::json!({ "url": extra.url.as_str(), "feed": feed, "fetchedAt": fetched_at }))
    }

    /// A file for the station: only from the origin of a feed this computer reads — the main one, an extra one it
    /// names, or an own source added here (the demo characters' archives, 22.11).
    pub async fn fetch_for_station(&self, wanted: &str) -> Result<Vec<u8>, ApiError> {
        let base =
            self.url().and_then(Result::ok).ok_or_else(|| ApiError::conflict(crate::tr!(plugins::catalog_is_not)))?;
        let extras = self.extras(&base).into_iter().map(|extra| extra.url);
        let url = std::iter::once(base).chain(extras).find_map(|base| same_origin(&base, wanted));
        let url = url.ok_or_else(|| ApiError::forbidden(crate::tr!(plugins::catalog_files_only)))?;
        self.fetch_through(&url, MAX_ARCHIVE, ARCHIVE_TIMEOUT)
            .await
            .map_err(|failed| ApiError::bad_gateway(failed.message))
    }

    /// After a read that found the feed the same (304): the previews its copy here names that did not come before —
    /// a timeout at the first read, say — asked again, by the rules of `previews`.
    async fn previews_again(&self, root: &Path, url: &url::Url) {
        let Some(feed) = text_in(root, url).and_then(|text| parse_feed(&text, url).ok()) else { return };
        self.previews(root, &feed).await;
    }

    /// The previews of a feed's packages that are not here yet, in its folder; the ones of versions it no longer
    /// names go. One that did not come waits `PREVIEW_AGAIN`; one that cannot come waits for a new version or address.
    ///
    /// They come `PREVIEWS_AT_ONCE` at a time, and the read waits for them `PREVIEWS_WAIT` at most: the rest come
    /// behind it, and the view says so (`previews_coming`) — the panel shows the list and asks again for the pictures
    /// (test 26.11: a first look at MagicPlace waited over a minute for a demo feed's previews, one by one, through
    /// its mirror). A file being fetched already, for a read before, is not fetched twice.
    async fn previews(&self, root: &Path, feed: &Feed) {
        let mut kept: HashSet<PathBuf> = HashSet::new();
        let mut wanted = Vec::new();
        for entry in feed.newest() {
            let dir = root.join(&entry.id).join(entry.version.to_string());
            kept.insert(dir.clone());
            let files =
                entry.image.iter().map(|url| ("image".to_string(), url, MAX_IMAGE)).chain(
                    entry.samples.iter().enumerate().map(|(n, url)| (format!("sample-{}", n + 1), url, MAX_SAMPLE)),
                );
            for (name, url, max) in files {
                if self.preview_file(&dir, &name).is_some() {
                    continue;
                }
                let key = (root.to_path_buf(), dir.join(&name));
                let resting = lock(&self.misses).get(&key).is_some_and(|miss| {
                    miss.url == url.as_str() && (miss.lasting || miss.at.elapsed() < PREVIEW_AGAIN)
                });
                if !resting {
                    wanted.push(PreviewJob {
                        id: entry.id.clone(),
                        key,
                        dir: dir.clone(),
                        name,
                        url: url.clone(),
                        max,
                    });
                }
            }
        }
        // What this feed no longer names is not remembered either.
        lock(&self.misses)
            .retain(|(feed, file), _| feed != root || file.parent().is_some_and(|dir| kept.contains(dir)));
        self.forget_old_previews(root, &kept);

        let jobs: Vec<PreviewJob> = {
            let mut fetching = lock(&self.fetching);
            wanted.into_iter().filter(|job| fetching.insert(job.key.1.clone())).collect()
        };
        if jobs.is_empty() {
            return;
        }
        match self.me.upgrade() {
            Some(me) => {
                let behind = tokio::spawn(async move { me.fetch_previews(jobs).await });
                // Past the wait the task goes on by itself: a dropped handle does not stop it.
                let _ = tokio::time::timeout(PREVIEWS_WAIT, behind).await;
            }
            None => self.fetch_previews(jobs).await,
        }
    }

    /// Whether previews are still coming behind a read.
    fn previews_coming(&self) -> bool {
        !lock(&self.fetching).is_empty()
    }

    async fn fetch_previews(&self, jobs: Vec<PreviewJob>) {
        use futures::StreamExt;
        futures::stream::iter(jobs)
            .for_each_concurrent(PREVIEWS_AT_ONCE, |job| async move {
                self.fetch_preview(&job).await;
                lock(&self.fetching).remove(&job.key.1);
            })
            .await;
    }

    async fn fetch_preview(&self, job: &PreviewJob) {
        let PreviewJob { id, key, dir, name, url, max } = job;
        let lasting = match self.fetch_through(url, *max, FEED_TIMEOUT).await {
            Ok(bytes) => match preview_kind(&bytes) {
                Some(extension) if (name == "image") == (extension != "ogg") => {
                    match write_whole(&dir.join(format!("{name}.{extension}")), &bytes) {
                        Ok(()) => {
                            lock(&self.misses).remove(key);
                            return;
                        }
                        Err(error) => {
                            tracing::warn!(target: "plugins", "packages catalog: {}: {error}", dir.display());
                            false
                        }
                    }
                }
                _ => {
                    tracing::warn!(target: "plugins", "packages catalog: {id} {name}: not WebP, PNG or Opus");
                    true
                }
            },
            Err(failed) => {
                tracing::warn!(target: "plugins", "packages catalog: {id} {name}: {}", failed.message);
                failed.missing || failed.too_big
            }
        };
        let miss = Miss { url: url.to_string(), at: std::time::Instant::now(), lasting };
        lock(&self.misses).insert(key.clone(), miss);
    }

    /// The folders of packages and versions a feed no longer has, in its folder.
    fn forget_old_previews(&self, root: &Path, kept: &HashSet<PathBuf>) {
        // Folders of packages and versions the feed no longer has.
        for package in std::fs::read_dir(root).into_iter().flatten().flatten() {
            if !package.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            for version in std::fs::read_dir(package.path()).into_iter().flatten().flatten() {
                // The extra feeds' folders are theirs (in `feeds`, beside a version of a package of that name), and so is
                // the copy of the feed's pages (in `catalog`).
                let extra = (package.file_name() == FEEDS_DIR || package.file_name() == catalog_pages::FOLDER)
                    && semver::Version::parse(&version.file_name().to_string_lossy()).is_err();
                if !extra && !kept.contains(&version.path()) {
                    let _ = std::fs::remove_dir_all(version.path());
                }
            }
            let _ = std::fs::remove_dir(package.path());
        }
    }

    /// A package's previews: in its feed's folder, by its id and version.
    fn preview_dir(&self, entry: &Entry) -> PathBuf {
        let feed = match &entry.extra {
            Some(extra) => self.extra_dir(&extra.url),
            None => self.dir.clone(),
        };
        feed.join(&entry.id).join(entry.version.to_string())
    }

    /// A preview's file in a version's folder: `image.webp`, `sample-1.ogg`.
    fn preview_file(&self, dir: &Path, name: &str) -> Option<(PathBuf, &'static str)> {
        ["webp", "png", "ogg"].into_iter().find_map(|extension| {
            let file = dir.join(format!("{name}.{extension}"));
            file.is_file().then(|| (file, content_type(extension)))
        })
    }

    /// The installed packages the feed has newer versions of: told on the bus, each version once.
    fn announce(&self, feed: &Feed) {
        let mut fresh = Vec::new();
        for package in self.host.installed_all() {
            // The texts of an app update by themselves (content.rs): nothing to tell a person.
            if package.manifest.kind == PackageKind::Content {
                continue;
            }
            let Some(entry) = feed.find(&package.manifest.id, None) else { continue };
            if entry.version > package.manifest.version {
                let update = format!("{} {}", entry.id, entry.version);
                if lock(&self.status).announced.insert(update.clone()) {
                    fresh.push(update);
                }
            }
        }
        if !fresh.is_empty() {
            tracing::info!(target: "plugins", "packages catalog: newer versions — {}", fresh.join(", "));
            self.events.emit(GatewayEvent::PackagesCatalog { updates: fresh });
        }
    }

    /// The catalog for the panel: every package of the feeds (its newest version) and how it stands here, and how each
    /// extra feed stands.
    pub async fn view(&self, refresh: bool) -> CatalogView {
        self.view_for(refresh, false).await
    }

    /// The catalog for a client: in the phone app (`in_app`) without the packages the feed keeps out of it.
    pub async fn view_for(&self, refresh: bool, in_app: bool) -> CatalogView {
        self.host.rescan();
        let feed = self.feed(refresh).await;
        let fetched_at = self
            .url()
            .and_then(Result::ok)
            .and_then(|url| self.fetched().filter(|fetched| fetched.url == url.as_str()))
            .map(|fetched| fetched.fetched_at);
        let placement = (self.placement)();
        let signed = feed.as_ref().is_some_and(|feed| feed.signed);
        let free_mb = self.host.free_memory_mb();
        let turbo_apps = self.turbo_apps();
        let installed: BTreeMap<String, semver::Version> = self
            .host
            .installed_all()
            .into_iter()
            .map(|package| (package.manifest.id.clone(), package.manifest.version.clone()))
            .collect();
        // The entries in the request's language, else English (docs/plans/i18n.md).
        let languages = crate::locale::preferences(&self.settings);
        // An app on Node downloads our Node first, once, when the gateway has none yet.
        let node_missing = crate::apps::node::needs_download(&self.node_dir, self.own_node.as_deref());
        let show_hidden = self.show_hidden();
        let sleeping = self.host.sleeping();
        // A system package updates itself from the feed (`update_shelf`): no card of its own here.
        let system = super::bundled::system_ids();
        let packages = feed
            .as_ref()
            .map(|feed| {
                feed.newest()
                    .into_iter()
                    .filter(|entry| !system.contains(&entry.id))
                    // A connection's card is listed by «Подключения» (`/api/v1/mcp`), with the built-in ones: it is
                    // connected there, never installed (docs/plans/connections.md, §1).
                    .filter(|entry| entry.kind != PackageKind::Connection)
                    // The texts of an app come with it and update by themselves (content.rs): no card of their own.
                    .filter(|entry| entry.kind != PackageKind::Content)
                    // An unlisted package shows while the hidden developer option is on, or once it is installed
                    // here: its updates and its card are the household's.
                    .filter(|entry| !entry.unlisted || show_hidden || installed.contains_key(&entry.id))
                    .filter(|entry| !(in_app && entry.hide_in_app))
                    .map(|entry| {
                        let mine = installed.get(&entry.id);
                        let Standing { state, reason, needs_gateway } =
                            standing(entry, mine, placement, signed, free_mb, turbo_apps);
                        let dir = self.preview_dir(entry);
                        let base = format!("/api/v1/packages/catalog/{}/preview", entry.id);
                        // The version in the address: a new version is a new address, the panel's cache can't
                        // show the old picture or phrases.
                        let version = format!("?v={}", entry.version);
                        let (title, description) = entry.texts_in(&languages);
                        let node =
                            (entry.runtime.as_deref() == Some("node") && node_missing && mine.is_none()).then(|| {
                                DownloadView {
                                    id: "node".into(),
                                    title: "Node".into(),
                                    mb: NODE_DOWNLOAD_MB,
                                    when: "install".into(),
                                }
                            });
                        let downloads = node
                            .into_iter()
                            .chain(entry.downloads.iter().map(|download| DownloadView {
                                id: download.id.clone(),
                                title: entry.download_title(download, &languages),
                                mb: download.mb,
                                when: download.when.clone(),
                            }))
                            .collect();
                        let image = self.preview_file(&dir, "image").map(|_| format!("{base}/image{version}"));
                        CatalogEntryView {
                            icon_url: image.clone().or_else(|| crate::icons::app_url(&entry.id)),
                            id: entry.id.clone(),
                            kind: entry.kind,
                            version: entry.version.to_string(),
                            title,
                            description,
                            languages: if entry.languages.is_empty() {
                                vec![crate::locale::SOURCE.to_string()]
                            } else {
                                entry.languages.clone()
                            },
                            // A feed built before kits: a character speaks its source only, whatever its card is
                            // translated into (an English home was offered Russian characters, 23.12).
                            speaks: (entry.kind == PackageKind::Character).then(|| match entry.speaks.as_slice() {
                                [] => vec![entry
                                    .languages
                                    .first()
                                    .cloned()
                                    .unwrap_or_else(|| crate::locale::SOURCE.to_string())],
                                speaks => speaks.to_vec(),
                            }),
                            word: entry.word_in(&languages),
                            character_words: entry.character_words,
                            license: entry.license.clone(),
                            author: entry.author.clone(),
                            verified: entry.verified,
                            runs: entry.runs.iter().map(|runs| runs.as_str()).collect(),
                            min_gateway: entry.min_gateway.as_ref().map(ToString::to_string),
                            needs: entry.needs.clone(),
                            preview: PreviewView {
                                image,
                                samples: (1..=entry.samples.len())
                                    .filter(|n| self.preview_file(&dir, &format!("sample-{n}")).is_some())
                                    .map(|n| format!("{base}/{n}{version}"))
                                    .collect(),
                            },
                            installed: mine.map(ToString::to_string),
                            state,
                            reason,
                            needs_gateway: needs_gateway.filter(|_| mine.is_none()).map(|min| min.to_string()),
                            publisher: entry.publisher.clone(),
                            source: entry.extra.as_ref().map(|extra| extra.title.clone()),
                            own: entry.extra.as_ref().is_some_and(|extra| extra.own),
                            runtime: entry.runtime.clone(),
                            permissions: entry.permissions.clone(),
                            signed: code_allowed(entry, signed)
                                && matches!(entry.kind, PackageKind::Plugin | PackageKind::App),
                            faces: entry.faces.clone(),
                            place: entry.place_at(placement),
                            prefer_home: entry.prefer_home,
                            personal: entry.personal,
                            connects: entry.connects.clone(),
                            recommended: entry.recommended,
                            added_at: entry.added_at.clone(),
                            texts: entry
                                .all_texts()
                                .into_iter()
                                .map(|(lang, title, description)| TextsView { lang, title, description })
                                .collect(),
                            phrases: entry.lines_in(&languages, &entry.phrases, |texts| &texts.phrases),
                            news: entry.lines_in(&languages, &entry.news, |texts| &texts.news),
                            downloads,
                            waits: waits_for(entry, mine, state),
                            on: (mine.is_some() && matches!(entry.kind, PackageKind::Plugin | PackageKind::App))
                                .then(|| self.host.is_switched_on(&entry.id)),
                            unlisted: entry.unlisted,
                            hide_in_app: entry.hide_in_app,
                            agent: entry.agent.clone(),
                            companions: entry.companions.clone(),
                            memory_mb: entry.memory_mb,
                            size_mb: Some(entry.unpacked.unwrap_or_else(|| entry.archive().size).div_ceil(1024 * 1024)),
                            asleep: mine.is_some() && sleeping.iter().any(|(id, _)| *id == entry.id),
                            set: entry.set.clone(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        // The own sources are listed even without a copy: the admin removes them here.
        let own = self.url().and_then(Result::ok).map(|url| self.own_feeds(&url)).unwrap_or_default();
        let status = lock(&self.status);
        let newest = feed.as_ref().map(|feed| feed.newest()).unwrap_or_default();
        let feeds = feed
            .as_ref()
            .map(|feed| feed.feeds.clone())
            .unwrap_or_default()
            .into_iter()
            .chain(own)
            .map(|extra| {
                let known = status.extras.get(extra.url.as_str());
                let fetched =
                    fetched_in(&self.extra_dir(&extra.url)).filter(|fetched| fetched.url == extra.url.as_str());
                FeedView {
                    url: extra.url.to_string(),
                    publisher: extra.publisher.clone(),
                    title: extra.title.clone(),
                    fetched_at: fetched.as_ref().map(|fetched| fetched.fetched_at.clone()),
                    offline: known.is_some_and(|known| known.offline),
                    problem: known.and_then(|known| known.problem.clone()),
                    count: newest
                        .iter()
                        .filter(|entry| entry.extra.as_ref().is_some_and(|from| from.url == extra.url))
                        .count(),
                    own: extra.own,
                    closed: extra.own && fetched.is_some_and(|fetched| fetched.closed),
                }
            })
            .collect();
        let problem = match &self.source {
            FeedSource::Off => Some(crate::tr!(plugins::catalog_is_turned)),
            FeedSource::Missing => Some(crate::tr!(plugins::catalog_is_not_configured)),
            FeedSource::Url(_) => status.problem.clone(),
        };
        CatalogView {
            signed,
            keyed: !self.keys.is_empty(),
            configured: matches!(self.source, FeedSource::Url(_)),
            enabled: self.enabled(),
            show_hidden,
            url: match &self.source {
                FeedSource::Url(url) => Some(url.clone()),
                _ => None,
            },
            fetched_at,
            offline: status.offline,
            problem,
            packages,
            feeds,
            previews_coming: self.previews_coming(),
        }
    }

    /// A preview of a package in the feed: `image` or the n-th phrase (from 1). Only from the copy here.
    pub async fn preview(&self, id: &str, which: &str) -> Result<(PathBuf, &'static str), ApiError> {
        let missing = || ApiError::not_found(crate::tr!(plugins::no_such_preview));
        let url = self.url().and_then(Result::ok).ok_or_else(missing)?;
        let feed = self.copy(&url).ok_or_else(missing)?;
        let entry = feed.find(id, None).ok_or_else(missing)?;
        let name = match which {
            "image" => "image".to_string(),
            n => match n.parse::<usize>() {
                Ok(n) if (1..=MAX_SAMPLES).contains(&n) => format!("sample-{n}"),
                _ => return Err(missing()),
            },
        };
        self.preview_file(&self.preview_dir(entry), &name).ok_or_else(missing)
    }

    /// The kind of a package as the feed lists it (its newest version), or as installed: who may install or remove
    /// it depends on it.
    pub async fn kind_of(&self, id: &str) -> Option<PackageKind> {
        if let Some(package) = self.host.installed(id) {
            return Some(package.manifest.kind);
        }
        let url = self.url().and_then(Result::ok)?;
        self.copy(&url).and_then(|feed| feed.find(id, None).map(|entry| entry.kind))
    }

    /// The package of the catalog's copy here these words name — its title in any language it has, or its id — for
    /// the voice (src/talk/store.rs): its id, and whether it is installed here. Every word said is a word of the title
    /// and every word of the title is said, alike as «ленту» and «Лента» are; the longest title wins. `character` —
    /// characters only («поставь персонажа …»). Reads the copy, never the network.
    pub fn named(&self, words: &str, character: bool) -> Option<(String, bool)> {
        use crate::skills::text::{alike, normalize};
        let url = self.url()?.ok()?;
        let (feed, _) = self.merged(&url)?;
        let normalized = normalize(words);
        let said: Vec<&str> = normalized.split(' ').filter(|word| !word.is_empty()).collect();
        if said.is_empty() {
            return None;
        }
        let mut best: Option<(usize, String)> = None;
        let show_hidden = self.show_hidden();
        for entry in feed.newest() {
            if character && entry.kind != PackageKind::Character || entry.kind == PackageKind::Content {
                continue;
            }
            // Unlisted: the voice does not find it either, unless it is installed or the developer option is on.
            if entry.unlisted && !show_hidden && self.host.installed(&entry.id).is_none() {
                continue;
            }
            let names = entry.all_texts().into_iter().map(|(_, title, _)| title).chain([entry.id.replace('-', " ")]);
            for name in names {
                let name = normalize(&name);
                let title: Vec<&str> = name.split(' ').filter(|word| word.chars().count() > 1).collect();
                if title.is_empty() {
                    continue;
                }
                let whole = title.iter().all(|word| said.iter().any(|said| alike(said, word)))
                    && said.iter().all(|said| title.iter().any(|word| alike(said, word)));
                if whole && best.as_ref().is_none_or(|(length, _)| title.len() > *length) {
                    best = Some((title.len(), entry.id.clone()));
                }
            }
        }
        let (_, id) = best?;
        let installed = self.host.installed(&id).is_some();
        Some((id, installed))
    }

    /// A Турбо of the home gives the apps (on the line or not): an app for a computer is installed here as its face.
    pub fn turbo_apps(&self) -> bool {
        self.apps.as_ref().is_some_and(|apps| apps.offered())
    }

    /// The Турбо that gives the apps, on the line: its address and the key to it.
    pub fn turbo_up(&self) -> Option<(String, String)> {
        self.apps.as_ref().and_then(|apps| apps.up())
    }

    /// The feed a package was installed from when it is not the main one — an own source, a store (the registry keeps
    /// where each came from): the Турбо is told it for a face's code (home/apps.rs).
    pub fn extra_feed_of(&self, id: &str) -> Option<String> {
        let from = registry::choices(&self.db).remove(id)?.feed?;
        let main = self.url().and_then(Result::ok);
        (main.as_ref().map(url::Url::as_str) != Some(from.as_str())).then_some(from)
    }

    /// What the newest version in the catalog asks for besides what the installed one does: the rights an update's page
    /// names before the press.
    pub async fn new_rights(&self, id: &str) -> Vec<Permission> {
        let Some(feed) = self.feed(false).await else { return Vec::new() };
        let Some(entry) = feed.find(id, None) else { return Vec::new() };
        let had = self.host.installed(id).map(|package| package.manifest.permissions.clone()).unwrap_or_default();
        let asked = entry.permissions.iter().filter_map(|right| Permission::parse(right));
        asked.filter(|right| !had.contains(right)).collect()
    }

    /// Whether a package's words are the catalog's own: it stands in the main feed, and our key signed that. Those of
    /// an extra feed or an own source, and of a feed nobody signed, a person sees before a character says them.
    pub async fn signs(&self, id: &str) -> bool {
        let Some(feed) = self.feed(false).await else { return false };
        feed.signed && feed.find(id, None).is_some_and(|entry| entry.verified && entry.extra.is_none())
    }

    /// The package from the feed: downloaded, checked against its size and hash, installed. `update` takes the newest
    /// version over the installed one and removes the older ones once the new one is in place.
    pub async fn install(
        &self,
        id: &str,
        version: Option<&str>,
        update: bool,
        actor: Option<Actor>,
    ) -> Result<PackageView, ApiError> {
        if !matches!(self.source, FeedSource::Url(_)) {
            return Err(ApiError::conflict(crate::tr!(plugins::catalog_is_not_configured_there)));
        }
        if !self.enabled() {
            return Err(ApiError::conflict(crate::tr!(plugins::catalog_is_turned_off)));
        }
        if self.feed(false).await.and_then(|feed| feed.find(id, None).map(|entry| entry.kind))
            == Some(PackageKind::Connection)
        {
            return Err(ApiError::bad_request(crate::tr!(plugins::connection_is_not)));
        }
        self.host.rescan();
        let installed = self.host.installed(id).map(|package| package.manifest.version.clone());
        if update && installed.is_none() {
            return Err(ApiError::not_found(crate::tr!(plugins::id_is_not, id = id)));
        }
        let _turn = self.installing.lock().await;
        // The texts of an app come with the app that reads them, and by themselves (`update_shelf`).
        if self.kind_of(id).await == Some(PackageKind::Content) && !super::content::named(&self.host, id) {
            return Err(ApiError::bad_request(crate::tr!(plugins::content_comes_with)));
        }
        // By the copy of the feed; read again, once, when the file it names is not on the site — or when the version
        // asked for is not in the copy: the home's centre read its feed since and asks the Турбо for its face's newer
        // version (before 20.11 «В каталоге нет …» until the copy here was six hours old).
        let mut again = false;
        let mut reread = false;
        let (feed, entry, bytes) = loop {
            let feed = self.feed(again || reread).await.ok_or_else(|| {
                ApiError::unavailable(
                    lock(&self.status).problem.clone().unwrap_or_else(|| crate::tr!(plugins::catalog_is_unavailable_2)),
                )
            })?;
            let not_found = || match version {
                Some(version) => ApiError::not_found(crate::tr!(plugins::catalog_has_no, id = id, version = version)),
                None => ApiError::not_found(crate::tr!(plugins::catalog_has_no_id, id = id)),
            };
            // Read again: the version asked for may have left the site with its file — the newest one then.
            let entry = match feed.find(id, version) {
                Some(entry) => entry.clone(),
                None if again => feed.find(id, None).cloned().ok_or_else(not_found)?,
                None if version.is_some() && !reread => {
                    reread = true;
                    continue;
                }
                None => return Err(not_found()),
            };
            let (state, reason) = entry_state_at(
                &entry,
                installed.as_ref(),
                (self.placement)(),
                feed.signed,
                self.host.free_memory_mb(),
                self.turbo_apps(),
            );
            match state {
                EntryState::NeedsSignature | EntryState::Incompatible => {
                    return Err(ApiError::conflict(reason.unwrap_or_default()));
                }
                EntryState::Installed if installed.as_ref() == Some(&entry.version) => {
                    return Err(ApiError::conflict(crate::tr!(
                        plugins::entry_version_is,
                        entry = entry.title,
                        version = entry.version
                    )));
                }
                EntryState::Installed if update => {
                    return Err(ApiError::conflict(crate::tr!(
                        plugins::there_is_nothing,
                        version = installed.unwrap_or(entry.version)
                    )));
                }
                _ => {}
            }
            // Room on the disk (on the station), before the download, for what is sure to be needed: a new package
            // at least its archive (its files are no smaller packed), an update only the reserve — most of it may be
            // the same as the version installed. What it needs in truth is counted once the archive is here.
            let least = if installed.is_some() { 0 } else { entry.archive().size / 1_048_576 };
            if let Err(why) = self.host.room_for(least) {
                return Err(ApiError::conflict(crate::tr!(plugins::cannot_install_why, why = why)));
            }
            match self.download(&entry.archive().url, MAX_ARCHIVE, ARCHIVE_TIMEOUT).await {
                Ok(bytes) => break (feed, entry, bytes),
                // The copy names a file the site no longer has: the catalog moved on (a newer version out, the old
                // archive gone) while the copy was still fresh enough to keep.
                Err(failed) if failed.missing && !again => {
                    tracing::info!(target: "plugins", "{id}: {} — the catalog is read again", failed.message);
                    again = true;
                }
                Err(failed) if failed.missing => {
                    return Err(ApiError::bad_gateway(crate::tr!(
                        plugins::download_failed_catalog,
                        entry = entry.title,
                        error = failed.message
                    )));
                }
                Err(failed) => {
                    return Err(ApiError::bad_gateway(crate::tr!(
                        plugins::download_failed_error,
                        error = failed.message
                    )));
                }
            }
        };
        self.place(feed.signed, entry, bytes, installed, actor).await
    }

    /// A feed's package whose archive is here, put in place: checked against its size and hash, its kind and its voice,
    /// noted as the catalog's (vouched for as `signed` and the entry say), in the history, and a plugin that is on
    /// moved to it. `installed` — the version that was here before. The caller holds `installing`.
    async fn place(
        &self,
        signed: bool,
        entry: Entry,
        bytes: Vec<u8>,
        installed: Option<semver::Version>,
        actor: Option<Actor>,
    ) -> Result<PackageView, ApiError> {
        let id = entry.id.as_str();
        let archive = entry.archive();
        let root = self.host.packages_dir().to_path_buf();
        let version = entry.version.to_string();
        // The room on the disk, counted from the archive in memory: the files that are not the same as the installed
        // version's (same path, size and bytes) — those it has are hard-linked, not written — and the reserve.
        // An update of an app whose program did not change takes next to nothing (the clean-path check, 18.11).
        let previous = installed.as_ref().map(|installed| root.join(id).join(installed.to_string()));
        let previous = previous.filter(|dir| dir.is_dir());
        let station = self.host.on_station();
        let (bytes, beside) = {
            let (sha256, size) = (archive.sha256.clone(), archive.size);
            tokio::task::spawn_blocking(move || {
                install::check_archive(&bytes, &sha256, size)?;
                let beside = install::beside(&bytes, previous.as_deref(), station)?;
                Ok::<_, String>((bytes, beside))
            })
            .await
            .map_err(ApiError::internal)?
            .map_err(|error| ApiError::bad_request(crate::tr!(plugins::not_installed_error, error = error)))?
        };
        if let Err(why) = self.host.room_for(beside.changed_mb()) {
            return Err(ApiError::conflict(crate::tr!(plugins::cannot_install_why, why = why)));
        }
        let placed = {
            let (root, id, version, sha256) = (root.clone(), entry.id.clone(), version.clone(), archive.sha256.clone());
            let size = archive.size;
            tokio::task::spawn_blocking(move || {
                let expected = Expected { id: &id, version: &version, sha256: &sha256, size };
                install::install_archive_beside(&root, &bytes, expected, Some(&beside))
            })
            .await
            .map_err(ApiError::internal)?
        };
        let placed =
            placed.map_err(|error| ApiError::bad_request(crate::tr!(plugins::not_installed_error, error = error)))?;
        // A voice of no known origin comes only from an own source the admin added, never from the catalog.
        let own = entry.extra.as_ref().is_some_and(|extra| extra.own);
        if !own && unknown_voice(&placed.dir) {
            let _ = std::fs::remove_dir_all(&placed.dir);
            self.host.rescan();
            return Err(ApiError::bad_request(crate::tr!(plugins::not_installed_voice, entry = entry.title)));
        }
        if placed.kind != entry.kind {
            let _ = std::fs::remove_dir_all(&placed.dir);
            self.host.rescan();
            return Err(ApiError::bad_request(crate::tr!(
                plugins::not_installed_catalog,
                kind = entry.kind.as_str(),
                kind2 = placed.kind.as_str()
            )));
        }
        // «Рецепты» are every builder's instructions: a version that is not whole is not put beside the build's.
        if placed.kind == PackageKind::Recipes {
            if let Err(why) = super::recipes::check(&placed.dir) {
                tracing::warn!(target: "plugins", "{id} {version} from the catalog: the recipes do not pass: {why}");
                let _ = std::fs::remove_dir_all(&placed.dir);
                self.host.rescan();
                return Err(ApiError::bad_request(crate::tr!(plugins::not_installed_recipes, why = why)));
            }
        }
        // A set: its skills whole, nothing but text (docs/plans/connections.md, §4).
        if placed.kind == PackageKind::Set {
            if let Err(why) = crate::sets::check(&placed.dir) {
                tracing::warn!(target: "plugins", "{id} {version} from the catalog: the set does not pass: {why}");
                let _ = std::fs::remove_dir_all(&placed.dir);
                self.host.rescan();
                return Err(ApiError::bad_request(crate::tr!(plugins::not_installed_set, why = why)));
            }
        }
        // A skill is read by every agent of the home as its instructions: one that is not whole is not kept.
        if placed.kind == PackageKind::Skill {
            if let Err(why) = crate::agent_skills::check_package(&placed.dir) {
                tracing::warn!(target: "plugins", "{id} {version} from the catalog: the skill does not pass: {why}");
                let _ = std::fs::remove_dir_all(&placed.dir);
                self.host.rescan();
                return Err(ApiError::bad_request(crate::tr!(plugins::not_installed_skill, why = why)));
            }
        }
        // The texts of an app are read by its program, and by a model through it: only whole ones are kept.
        if placed.kind == PackageKind::Content {
            if let Err(why) = super::content::check(&placed.dir) {
                tracing::warn!(target: "plugins", "{id} {version} from the catalog: the texts do not pass: {why}");
                let _ = std::fs::remove_dir_all(&placed.dir);
                self.host.rescan();
                return Err(ApiError::bad_request(crate::tr!(plugins::not_installed_content, why = why)));
            }
        }
        // Vouched for: the feed says so (an extra one's only when the main allows), and code only from a signed main.
        // Noted before the history: on the station a catalog's version is kept there without its big files.
        let signed = match entry.kind {
            PackageKind::Agent | PackageKind::Recipes | PackageKind::Skill | PackageKind::Content => {
                signed && entry.extra.is_none()
            }
            _ => code_allowed(&entry, signed),
        };
        let vouched = entry.verified
            && (signed
                || !matches!(
                    entry.kind,
                    PackageKind::Plugin
                        | PackageKind::App
                        | PackageKind::Agent
                        | PackageKind::Recipes
                        | PackageKind::Skill
                        | PackageKind::Content
                ));
        // A built-in keeps its source: a newer version of it from the catalog does not make it removable, and no feed
        // hides it.
        let built_in = registry::choices(&self.db)
            .get(id)
            .filter(|choice| choice.source == registry::SOURCE_SYSTEM || choice.source == registry::SOURCE_BUNDLED)
            .map(|choice| (choice.source.clone(), choice.verified));
        let (source, vouched) = match &built_in {
            Some((source, verified)) => (source.as_str(), vouched || *verified),
            None => (registry::SOURCE_CATALOG, vouched),
        };
        registry::set_installed(&self.db, id, source, vouched, actor.as_ref().map(|actor| actor.name.as_str()))?;
        if installed.is_none() {
            self.host.note_installer(id, actor.as_ref());
        }
        // The version in the app's history (docs/plans/package-history.md), with the plugin's data just before it;
        // on the station with the archive it came from, where its big files are taken from again.
        if let Some(history) = self.host.history() {
            let record = history.note_install(
                id,
                &placed.dir,
                &version,
                super::history::RecordKind::Catalog,
                super::history::Author {
                    who: super::history::Who::Catalog,
                    name: actor.as_ref().map(|actor| actor.name.clone()),
                    via: None,
                },
                false,
                false,
                None,
            );
            if let Some(record) = record.filter(|_| self.host.on_station()) {
                let archive = super::history::store::ArchiveRef {
                    url: archive.url.to_string(),
                    sha256: archive.sha256.clone(),
                    size: archive.size,
                };
                history.remember_archive(&record, &archive);
            }
        }
        // Only the feed it came from may hide it.
        let from = entry.extra.as_ref().map(|extra| extra.url.clone());
        if let Some(from) = from.or_else(|| self.url().and_then(Result::ok)).filter(|_| built_in.is_none()) {
            registry::set_feed(&self.db, id, from.as_str())?;
        }
        // A plugin that is on takes the new version: it starts beside the old one, which stays if it does not.
        let mut started = true;
        if installed.is_some() && self.host.is_active(id) {
            if let Err(error) = self.host.reload(id, actor.clone()).await {
                started = false;
                tracing::warn!(target: "plugins", "{id}: the update does not start, the version before runs: {}", error.message);
            }
        }
        // An update: on a computer the version before stays to fall back on (a rollback, a new one that does not
        // start); older ones leave — they are in the history. On the station only the version in force stays once the
        // new one has started (docs/plans/station-update-space.md, decision 5): the one before comes back from the
        // computer or the catalog when it is wanted (history/restore.rs); a new one that does not start keeps it.
        if installed.is_some() {
            let keep = if self.host.on_station() && started { 1 } else { 2 };
            if let Err(error) = install::keep_versions(&root, id, keep) {
                tracing::warn!(target: "plugins", "{id}: the older versions are not removed: {error}");
            }
        }
        self.host.rescan();
        let change = if installed.is_some() { "updated" } else { "installed" };
        tracing::info!(target: "plugins", "{id} {version}: {change} from the catalog");
        let from = installed.as_ref().map(ToString::to_string);
        self.host.note_update(id, from, &version, "catalog", actor.as_ref(), None, None);
        // A set's history (rule 4): its install or update, with its skills; what it brings comes as the panel adds it.
        if entry.kind == PackageKind::Set {
            let skills = entry.set.as_ref().and_then(|set| set.get("skills")).and_then(Value::as_array).map(Vec::len);
            let more = serde_json::json!({ "skills": skills, "source": "catalog" });
            crate::sets::note_change(&self.db, id, &version, change, actor.as_ref(), more);
        }
        self.host.announce(id, change, Some(version), actor);
        // A new version of an app may read other texts than the one before.
        if self.host.package(id).is_some_and(|package| package.manifest.content.is_some()) {
            self.host.ask_for_texts();
        }
        self.host.view_one(id).await
    }

    /// An app the home's centre runs as a face, from a feed this computer does not read (clean-path check 19.11: YouTube
    /// came to the station from a demo feed its admin added there; the Mac's catalog had no such entry, so its code was
    /// never installed and every call failed). The centre names the feed (`feed`); this computer reads it once, takes
    /// the entry of that version for its own platform, and installs it only when its own signed main feed pinned that
    /// very archive by its hash (`recommends`) — what we looked at, whatever the centre says. Nothing else is taken this
    /// way: an unpinned package of an own source stays the decision of this computer's administrator. A Турбо's
    /// (crates/duowave-pc, home_server/serve.rs): the catalog's own rule of what it takes.
    pub async fn install_pinned_from(
        &self,
        id: &str,
        version: Option<&str>,
        feed: &str,
        actor: Option<Actor>,
    ) -> Result<PackageView, ApiError> {
        if !matches!(self.source, FeedSource::Url(_)) {
            return Err(ApiError::conflict(crate::tr!(plugins::catalog_is_not_configured_there)));
        }
        if !self.enabled() {
            return Err(ApiError::conflict(crate::tr!(plugins::catalog_is_turned_off)));
        }
        let url = feed_url(feed.trim()).map_err(ApiError::bad_request)?;
        let main_feed = |refresh: bool| async move {
            self.feed(refresh).await.ok_or_else(|| {
                ApiError::unavailable(
                    lock(&self.status).problem.clone().unwrap_or_else(|| crate::tr!(plugins::catalog_is_unavailable_2)),
                )
            })
        };
        let mut main = main_feed(false).await?;
        let mut reread = false;
        let not_pinned = || ApiError::forbidden(crate::tr!(plugins::not_installed_this, id = id));
        let pins_in = |main: &Feed| -> Vec<Pin> {
            main.recommends
                .iter()
                .filter(|pin| pin.id == id && pin.feed.as_ref().is_none_or(|pinned| *pinned == url))
                .cloned()
                .collect()
        };
        // The copy of the main feed may be older than the pin of the version the centre asks for: read it again, once
        // (before 20.11 «не проверял» until the copy was six hours old).
        if !main.signed || pins_in(&main).is_empty() {
            main = main_feed(true).await?;
            reread = true;
        }
        let mut pins = pins_in(&main);
        if !main.signed || pins.is_empty() {
            return Err(not_pinned());
        }
        self.host.rescan();
        let installed = self.host.installed(id).map(|package| package.manifest.version.clone());
        let _turn = self.installing.lock().await;
        let text = install::download(url.as_str(), MAX_FEED, FEED_TIMEOUT)
            .await
            .map_err(|error| ApiError::bad_gateway(crate::tr!(plugins::hub_s_feed, error = error)))?;
        let text = String::from_utf8(text).map_err(|_| ApiError::bad_gateway(crate::tr!(plugins::hub_s_feed_did)))?;
        let other = parse_feed(&text, &url)
            .map_err(|problem| ApiError::bad_gateway(crate::tr!(plugins::hub_s_feed_did_not, problem = problem)))?;
        let mut entry = other.find(id, version).cloned().ok_or_else(|| match version {
            Some(version) => ApiError::not_found(crate::tr!(plugins::hub_s_feed_has, id = id, version = version)),
            None => ApiError::not_found(crate::tr!(plugins::hub_s_feed_has_no, id = id)),
        })?;
        // As an extra feed's package the main one pinned (`Feed::take`): that very archive — this machine's — or none.
        let archive = entry.archive();
        if !pins.iter().any(|pin| pin.is(&url, &entry.id, &archive.sha256)) && !reread {
            main = main_feed(true).await?;
            pins = pins_in(&main);
        }
        if !main.signed || !pins.iter().any(|pin| pin.is(&url, &entry.id, &archive.sha256)) {
            return Err(not_pinned());
        }
        let publisher = entry.publisher.clone().unwrap_or_else(|| "home".into());
        entry.extra = Some(ExtraFeed { url, title: publisher.clone(), publisher, verified: true, own: false });
        (entry.recommended, entry.verified, entry.pinned) = (true, true, true);
        let (state, reason) = entry_state_at(
            &entry,
            installed.as_ref(),
            (self.placement)(),
            main.signed,
            self.host.free_memory_mb(),
            self.turbo_apps(),
        );
        match state {
            EntryState::NeedsSignature | EntryState::Incompatible => {
                return Err(ApiError::conflict(reason.unwrap_or_default()));
            }
            EntryState::Installed if installed.as_ref() == Some(&entry.version) => {
                return self.host.view_one(id).await;
            }
            _ => {}
        }
        let least = if installed.is_some() { 0 } else { archive.size / 1_048_576 };
        if let Err(why) = self.host.room_for(least) {
            return Err(ApiError::conflict(crate::tr!(plugins::cannot_install_why, why = why)));
        }
        let bytes = self.download(&archive.url, MAX_ARCHIVE, ARCHIVE_TIMEOUT).await.map_err(|failed| {
            ApiError::bad_gateway(crate::tr!(plugins::download_failed_error, error = failed.message))
        })?;
        tracing::info!(target: "plugins", "{id} {}: from the centre's feed, pinned by this catalog", entry.version);
        self.place(main.signed, entry, bytes, installed, actor).await
    }

    /// A character's package as the home's centre has it (clean-path check 18.11, item 40): its archive at the address
    /// the centre's signed feed gives, with that feed's hash — not this computer's feed, which may lack that version.
    /// The hash must match, or nothing is installed. Only a character (data, no code) is taken this way. A voice of no
    /// known origin (`voiceOrigin: unknown`) only when `vouched` — the computer's own home asked (items 41, 41б: over
    /// its link, or the station's plain entry with the key made for it): the centre names only a character installed there, and it installs such a voice only from a source its
    /// administrator added (the rule of `install` above), so the decision is the home's, made already. Anyone else —
    /// a person at this computer, a script — gets the catalog's rule: refused.
    pub async fn install_from_centre(
        &self,
        id: &str,
        version: &str,
        url: &str,
        sha256: &str,
        vouched: bool,
        actor: Option<Actor>,
    ) -> Result<PackageView, ApiError> {
        let address = url::Url::parse(url)
            .ok()
            .filter(|address| matches!(address.scheme(), "http" | "https"))
            .ok_or_else(|| ApiError::bad_request(crate::tr!(plugins::archive_url_http)))?;
        if semver::Version::parse(version).is_err() || !valid_id(id) {
            return Err(ApiError::bad_request(format!("package: {id} {version}")));
        }
        self.host.rescan();
        let installed = self.host.installed(id).map(|package| package.manifest.version.clone());
        let _turn = self.installing.lock().await;
        let bytes = install::fetch(address.as_str(), MAX_ARCHIVE, ARCHIVE_TIMEOUT).await.map_err(|failed| {
            ApiError::bad_gateway(crate::tr!(plugins::download_failed_error, error = failed.message))
        })?;
        if !hex::encode(sha2::Sha256::digest(&bytes)).eq_ignore_ascii_case(sha256.trim()) {
            return Err(ApiError::bad_request(crate::tr!(plugins::not_installed_archive, id = id)));
        }
        let root = self.host.packages_dir().to_path_buf();
        let previous = installed.as_ref().map(|installed| root.join(id).join(installed.to_string()));
        let previous = previous.filter(|dir| dir.is_dir());
        let station = self.host.on_station();
        let placed = {
            let (root, id, version, sha256) = (root.clone(), id.to_string(), version.to_string(), sha256.to_string());
            tokio::task::spawn_blocking(move || {
                let beside = install::beside(&bytes, previous.as_deref(), station)?;
                let expected = Expected { id: &id, version: &version, sha256: &sha256, size: bytes.len() as u64 };
                install::install_archive_beside(&root, &bytes, expected, Some(&beside))
            })
            .await
            .map_err(ApiError::internal)?
            .map_err(|error| ApiError::bad_request(crate::tr!(plugins::not_installed_error, error = error)))?
        };
        let refused = if placed.kind != PackageKind::Character {
            Some(crate::tr!(plugins::not_installed_only))
        } else if !vouched && unknown_voice(&placed.dir) {
            Some(crate::tr!(plugins::not_installed_voice_of, id = id))
        } else {
            None
        };
        if let Some(refused) = refused {
            let _ = std::fs::remove_dir_all(&placed.dir);
            self.host.rescan();
            return Err(ApiError::bad_request(refused));
        }
        registry::set_installed(
            &self.db,
            id,
            registry::SOURCE_CATALOG,
            false,
            actor.as_ref().map(|a| a.name.as_str()),
        )?;
        if installed.is_some() {
            if let Err(error) = install::keep_versions(&root, id, 2) {
                tracing::warn!(target: "plugins", "{id}: the older versions are not removed: {error}");
            }
        }
        self.host.rescan();
        let change = if installed.is_some() { "updated" } else { "installed" };
        tracing::info!(target: "plugins", "{id} {version}: {change} from the centre's archive");
        let from = installed.as_ref().map(ToString::to_string);
        self.host.note_update(id, from, version, "catalog", actor.as_ref(), None, None);
        self.host.announce(id, change, Some(version.to_string()), actor);
        self.host.view_one(id).await
    }

    /// From the store (MagicPlace: its button, its first run, a «да» to «поставь …»): installed and, a plugin or an
    /// app, switched on at once — installing it there is wanting it to work, and its rights it asks for in its own
    /// window. One that does not start stays installed and off, and the answer says why.
    pub async fn install_and_switch_on(
        &self,
        id: &str,
        version: Option<&str>,
        actor: Option<Actor>,
    ) -> Result<PackageView, ApiError> {
        let view = self.install(id, version, false, actor.clone()).await?;
        self.switch_on(id, view, actor).await
    }

    /// A package just put in place switched on, when it is a plugin or an app that is not on yet: the second half of
    /// `install_and_switch_on`, for the install that does something in between (its rights approved before it runs).
    pub async fn switch_on(&self, id: &str, view: PackageView, actor: Option<Actor>) -> Result<PackageView, ApiError> {
        if view.enabled || !matches!(view.kind, Some(PackageKind::Plugin | PackageKind::App)) {
            return Ok(view);
        }
        self.host.enable(id, actor).await.map_err(|error| {
            tracing::warn!(target: "plugins", "{id}: installed, not switched on: {}", error.message);
            ApiError::conflict(crate::tr!(plugins::installed_why, why = error.message))
        })
    }

    /// An own source added by its link (docs/plans/custom-feeds.md): it must read as a feed first; then it is kept,
    /// its copy and previews taken, and its packages join the catalog after the others'.
    pub async fn add_source(&self, link: &str, actor: Option<Actor>) -> Result<CatalogView, ApiError> {
        let main = match self.url() {
            Some(Ok(url)) => url,
            _ => return Err(ApiError::conflict(crate::tr!(plugins::catalog_is_not_configured_own))),
        };
        if !self.enabled() {
            return Err(ApiError::conflict(crate::tr!(plugins::catalog_is_turned_off_in)));
        }
        let url = feed_url(link.trim()).map_err(ApiError::bad_request)?;
        if url == main || self.declared(&main).iter().any(|extra| extra.url == url) {
            return Err(ApiError::conflict(crate::tr!(plugins::this_feed_is)));
        }
        {
            let sources = self.sources();
            if sources.iter().any(|source| source.url == url.as_str()) {
                return Err(ApiError::conflict(crate::tr!(plugins::this_source_is)));
            }
            if sources.len() >= MAX_SOURCES {
                return Err(ApiError::conflict(crate::tr!(plugins::no_more_than, MAX_SOURCES = MAX_SOURCES)));
            }
        }
        // It must answer as a feed: a link with a typo is not kept.
        let problem = match ask(&url, None, None, MAX_FEED).await {
            Answer::Text(text, _) => {
                parse_feed(&text, &url).err().map(|problem| crate::tr!(plugins::this_is_not_package, problem = problem))
            }
            Answer::Same => None,
            Answer::Unreachable(error) | Answer::Broken(error) => {
                Some(crate::tr!(plugins::does_not_answer, error = error))
            }
            Answer::Status(code) => Some(crate::tr!(plugins::answered_http_code, code = code)),
            Answer::TooBig => Some(crate::tr!(plugins::feed_is_larger, max_feed = MAX_FEED / 1024)),
        };
        if let Some(problem) = problem {
            return Err(ApiError::bad_gateway(crate::tr!(plugins::source_was_not, url = url, problem = problem)));
        }
        {
            let _turn = self.reading.lock().await;
            let mut sources = self.sources();
            // Another add of the same link went first while this one checked the feed (two at once: a change from the
            // home's queue and the panel's own, test 19.11): it is there and read — not wiped and read again, which on
            // a station kept the catalog locked another minute.
            if sources.iter().any(|source| source.url == url.as_str()) {
                return Err(ApiError::conflict(crate::tr!(plugins::this_source_is)));
            }
            sources.push(OwnSource { url: url.to_string(), added_at: now_iso() });
            self.write_sources(&sources)?;
            let who = actor.as_ref().map_or("—", |actor| actor.name.as_str());
            tracing::info!(target: "plugins", "packages catalog: own source added — {url} (by {who})");
            let extra = own_feed(&url);
            let _ = std::fs::remove_dir_all(self.extra_dir(&url));
            self.read_extra(&extra).await;
            self.apply_hidden(&main);
            if let Some((feed, _)) = self.merged(&main) {
                self.announce(&feed);
            }
        }
        // Its packages are in the catalog now: every open panel reads it again (magicplace/state.ts) — a panel that read
        // the catalog while this add held it (a station's pass answers such a read with its last copy) is not left
        // with the old one until «Проверить сейчас» (test 19.11, remark 8).
        self.events.emit(GatewayEvent::PackagesCatalog { updates: Vec::new() });
        Ok(self.view(false).await)
    }

    /// An own source removed: its copy goes, and its packages from the catalog. What was installed from it stays — as
    /// it is, hidden or not.
    pub async fn remove_source(&self, link: &str, actor: Option<Actor>) -> Result<CatalogView, ApiError> {
        let url = feed_url(link.trim()).map_err(ApiError::bad_request)?;
        {
            let _turn = self.reading.lock().await;
            let mut sources = self.sources();
            let before = sources.len();
            sources.retain(|source| feed_url(&source.url).ok().as_ref() != Some(&url));
            if sources.len() == before {
                return Err(ApiError::not_found(crate::tr!(plugins::there_is_no_such_source)));
            }
            self.write_sources(&sources)?;
            let _ = std::fs::remove_dir_all(self.extra_dir(&url));
            lock(&self.status).extras.remove(url.as_str());
            let who = actor.as_ref().map_or("—", |actor| actor.name.as_str());
            tracing::info!(target: "plugins", "packages catalog: own source removed — {url} (by {who})");
        }
        Ok(self.view(false).await)
    }

    /// The shelf: what takes a newer version from the signed main feed by itself, vouched for there. A system package of
    /// a kind in `SHELF_KINDS` (docs/plans/widgets-apps.md, stage 6), which stays a system one, and the texts of the
    /// apps that are on (content.rs): brought with their app, kept up to date, gone with the last app that names them.
    /// Nothing while the catalog is not configured or is switched off. The ids brought to a newer version; what fails
    /// is logged, and the version there stays.
    pub async fn update_shelf(&self) -> Vec<String> {
        if !matches!(self.source, FeedSource::Url(_)) || !self.enabled() {
            return Vec::new();
        }
        let mut brought = self.update_system().await;
        brought.extend(self.update_texts().await);
        let _turn = self.installing.lock().await;
        self.drop_orphans().await;
        brought
    }

    /// The newest version of each app's texts that every app naming them can read, and this DuoWave too.
    async fn update_texts(&self) -> Vec<String> {
        self.host.rescan();
        let wanted = super::content::wanted(&self.host);
        if wanted.is_empty() {
            return Vec::new();
        }
        let Some(feed) = self.feed(false).await.filter(|feed| feed.signed) else { return Vec::new() };
        let mut brought = Vec::new();
        for (id, needs) in wanted {
            let reads = |version: &semver::Version| needs.iter().all(|need| need.version.matches(version));
            let newest = feed
                .packages
                .iter()
                .filter(|entry| entry.id == id && entry.kind == PackageKind::Content)
                .filter(|entry| entry.extra.is_none() && entry.verified)
                .filter(|entry| reads(&entry.version) && newer_needed(entry).is_none())
                .max_by(|one, other| one.version.cmp(&other.version));
            let Some(entry) = newest else { continue };
            let here = self.host.versions_of(&id);
            if here.iter().any(|package| reads(&package.manifest.version) && package.manifest.version >= entry.version)
            {
                continue;
            }
            // Never as an update of the newest one here: that one may be laid out for another app than these.
            let version = entry.version.to_string();
            if self.take_to_shelf(&id, &version, false).await {
                brought.push(id);
            }
        }
        brought
    }

    /// The texts whose apps are gone, removed whole. The caller holds `installing`.
    async fn drop_orphans(&self) {
        let root = self.host.packages_dir().to_path_buf();
        for id in super::content::orphans(&self.host) {
            let gone = match self.host.forget(&id).await {
                Ok(()) => install::remove_package(&root, &id).map_err(|error| error.to_string()),
                Err(error) => Err(error.message),
            };
            match gone {
                Ok(()) => tracing::info!(target: "plugins", "{id}: removed, no app reads these texts any more"),
                Err(error) => {
                    tracing::warn!(target: "plugins", "{id}: no app reads these texts, and they stay: {error}")
                }
            }
            self.host.rescan();
        }
    }

    /// One of the shelf's from the catalog; not taken, the log says why and the version here stays.
    async fn take_to_shelf(&self, id: &str, version: &str, update: bool) -> bool {
        match self.install(id, Some(version), update, None).await {
            Ok(_) => {
                tracing::info!(target: "plugins", "{id} {version}: the shelf took it from the catalog");
                true
            }
            Err(error) => {
                tracing::warn!(target: "plugins", "{id} {version} from the catalog: not taken, the version here stays: {}", error.message);
                false
            }
        }
    }

    /// The system packages of the shelf.
    async fn update_system(&self) -> Vec<String> {
        let shelf: Vec<String> = super::bundled::packages()
            .into_iter()
            .filter(|package| package.source == registry::SOURCE_SYSTEM)
            .filter(|package| {
                let manifest = package.files.iter().find(|(path, _)| path == "manifest.json");
                manifest
                    .and_then(|(_, bytes)| super::manifest::parse(&String::from_utf8_lossy(bytes)).ok())
                    .is_some_and(|manifest| SHELF_KINDS.contains(&manifest.kind))
            })
            .map(|package| package.id)
            .collect();
        if shelf.is_empty() {
            return Vec::new();
        }
        let Some(feed) = self.feed(false).await else { return Vec::new() };
        let mut brought = Vec::new();
        for id in shelf {
            self.host.rescan();
            let installed = self.host.installed(&id).map(|package| package.manifest.version.clone());
            let Some(entry) = feed.find(&id, None).filter(|entry| entry.extra.is_none()) else { continue };
            if !feed.signed
                || !entry.verified
                || installed.as_ref().is_some_and(|installed| *installed >= entry.version)
            {
                continue;
            }
            let version = entry.version.to_string();
            if self.take_to_shelf(&id, &version, installed.is_some()).await {
                brought.push(id);
            }
        }
        brought
    }

    /// `update_shelf` in the background: first a while after the start, then as often as the feed may be read again —
    /// and at once when an app that has texts of its own was switched on, or a person let them update again.
    pub fn spawn_shelf(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        let asked = self.host.texts_asked();
        tokio::spawn(async move {
            let mut wait = SHELF_FIRST;
            loop {
                let _ = tokio::time::timeout(wait, asked.notified()).await;
                let Some(catalog) = me.upgrade() else { return };
                // A move of the hub holds the home: the shelf is taken again a minute later, by whoever is the hub.
                if catalog.db.held() {
                    wait = Duration::from_secs(60);
                    continue;
                }
                catalog.update_shelf().await;
                wait = FRESH;
            }
        });
    }

    /// A package removed, every version of it and its row; a plugin's code stops first. The texts only it read go too.
    pub async fn remove(&self, id: &str, actor: Option<Actor>) -> Result<(), ApiError> {
        let _turn = self.installing.lock().await;
        self.host.rescan();
        let origin = self.host.origin_of(id);
        if !origin.removable() {
            return Err(ApiError::conflict(format!(
                "{}{}",
                crate::tr!(plugins::id_is_word, id = id, word = origin.word()),
                if origin.can_disable() { crate::tr!(plugins::it_can_be) } else { String::new() }
            )));
        }
        let root = self.host.packages_dir().to_path_buf();
        if !valid_id(id) || !root.join(id).is_dir() {
            return Err(ApiError::not_found(crate::tr!(plugins::no_app_id, id = id)));
        }
        self.host.forget(id).await?;
        install::remove_package(&root, id).map_err(ApiError::internal)?;
        self.host.rescan();
        self.drop_orphans().await;
        tracing::info!(target: "plugins", "{id}: removed");
        self.host.announce(id, "removed", None, actor);
        Ok(())
    }
}

/// The store of the talk (src/talk/store.rs, a floor below) reads and installs through this: its own words of the view.
impl crate::talk::store::StoreCatalog for PackageCatalog {
    fn named(&self, words: &str, character: bool) -> Option<(String, bool)> {
        PackageCatalog::named(self, words, character)
    }

    fn view(&self) -> futures::future::BoxFuture<'_, crate::talk::store::StoreView> {
        Box::pin(async move {
            use crate::talk::store::{StoreDownload, StoreEntry, StoreState, StoreView};
            let view = PackageCatalog::view(self, false).await;
            let packages = view
                .packages
                .iter()
                .map(|entry| StoreEntry {
                    id: entry.id.clone(),
                    title: entry.title.clone(),
                    version: entry.version.clone(),
                    description: entry.description.clone(),
                    state: match entry.state {
                        EntryState::Available => StoreState::Available,
                        EntryState::Installed => StoreState::Installed,
                        EntryState::Update => StoreState::Update,
                        EntryState::Incompatible => StoreState::Incompatible,
                        EntryState::NeedsSignature => StoreState::NeedsSignature,
                    },
                    reason: entry.reason.clone(),
                    waits: entry.waits.is_some(),
                    added_at: entry.added_at.clone(),
                    downloads: entry
                        .downloads
                        .iter()
                        .map(|download| StoreDownload {
                            title: download.title.clone(),
                            mb: download.mb,
                            when: download.when.clone(),
                        })
                        .collect(),
                    asks_rights: entry.place.is_some() && !entry.permissions.is_empty(),
                })
                .collect();
            StoreView { configured: view.configured, enabled: view.enabled, packages }
        })
    }

    fn install<'a>(&'a self, id: &'a str, actor: Actor) -> futures::future::BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            PackageCatalog::install(self, id, None, true, Some(actor)).await.map(|_| ()).map_err(|error| error.message)
        })
    }

    fn install_and_switch_on<'a>(
        &'a self,
        id: &'a str,
        version: &'a str,
        actor: Actor,
    ) -> futures::future::BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            PackageCatalog::install_and_switch_on(self, id, Some(version), Some(actor))
                .await
                .map(|_| ())
                .map_err(|error| error.message)
        })
    }
}

/// The tests, and the stand-ins the tests of the crates above take too (feature `testing`).
#[cfg(any(test, feature = "testing"))]
pub mod tests {
    // Without `test` only the stand-ins are built.
    #![cfg_attr(not(test), allow(dead_code, unused_imports))]
    use super::*;
    use crate::plugins::controller::PackagesView;
    use crate::plugins::install::tests::{character_manifest, vgp};
    use crate::plugins::quickjs::QuickJs;
    use crate::plugins::PluginsDeps;
    use crate::skills::media::sources::MediaSources;
    use axum::extract::State;
    use axum::http::{header, HeaderMap, StatusCode};
    use axum::response::IntoResponse;
    use axum::routing::get;
    use axum::Router;
    use serde_json::json;
    use sha2::Digest;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const WEBP: &[u8] = b"RIFF\x10\0\0\0WEBPVP8 \0\0\0\0";
    const OPUS: &[u8] = b"OggS\0\x02\0\0\0\0\0\0\0\0";

    /// The site: the feed and its files, the feed's text changeable and its reads counted.
    #[derive(Clone)]
    pub struct Site {
        pub feed: Arc<Mutex<String>>,
        pub files: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
        pub reads: Arc<AtomicUsize>,
        pub url: String,
        pub down: Arc<std::sync::atomic::AtomicBool>,
        /// Files to refuse, one request each: a station's own try, before the computer's.
        pub refuse: Arc<AtomicUsize>,
        /// Taken down: the feed answers 404.
        pub gone: Arc<std::sync::atomic::AtomicBool>,
        /// The feed's answers «the same» (304).
        pub same: Arc<AtomicUsize>,
        /// Each file's requests, by its path.
        pub asked: Arc<Mutex<BTreeMap<String, usize>>>,
        /// Every request for the feed, answered or not.
        pub knocks: Arc<AtomicUsize>,
        /// Closed where a mirror copies from: the feed answers 410.
        pub closed: Arc<std::sync::atomic::AtomicBool>,
        /// Files start and then stall: a kilobyte, and nothing more.
        pub stall: Arc<std::sync::atomic::AtomicBool>,
        /// The feed starts and then stalls, as files do with `stall`.
        pub feed_stall: Arc<std::sync::atomic::AtomicBool>,
    }

    async fn feed(State(site): State<Site>, headers: HeaderMap) -> axum::response::Response {
        site.knocks.fetch_add(1, Ordering::SeqCst);
        if site.closed.load(Ordering::SeqCst) {
            return StatusCode::GONE.into_response();
        }
        if site.down.load(Ordering::SeqCst) {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        if site.gone.load(Ordering::SeqCst) {
            return StatusCode::NOT_FOUND.into_response();
        }
        if site.feed_stall.load(Ordering::SeqCst) {
            return stalled();
        }
        site.reads.fetch_add(1, Ordering::SeqCst);
        let text = lock(&site.feed).clone();
        let etag = format!("\"{}\"", hex::encode(&sha2::Sha256::digest(text.as_bytes())[..8]));
        if headers.get(header::IF_NONE_MATCH).and_then(|value| value.to_str().ok()) == Some(etag.as_str()) {
            site.same.fetch_add(1, Ordering::SeqCst);
            return StatusCode::NOT_MODIFIED.into_response();
        }
        ([(header::ETAG, etag)], text).into_response()
    }

    async fn file(
        State(site): State<Site>,
        axum::extract::Path(path): axum::extract::Path<String>,
    ) -> axum::response::Response {
        *lock(&site.asked).entry(path.clone()).or_default() += 1;
        // A file that is not there answers so at once: the catalog's pages a site without them is asked for first.
        let Some(bytes) = lock(&site.files).get(&path).cloned() else { return StatusCode::NOT_FOUND.into_response() };
        if site.refuse.load(Ordering::SeqCst) > 0 {
            site.refuse.fetch_sub(1, Ordering::SeqCst);
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        if site.stall.load(Ordering::SeqCst) {
            return stalled();
        }
        bytes.into_response()
    }

    /// An answer that starts and stalls: a kilobyte, and nothing more.
    fn stalled() -> axum::response::Response {
        use futures::StreamExt;
        let start = futures::stream::once(async { Ok::<_, std::io::Error>(axum::body::Bytes::from(vec![b' '; 1024])) });
        axum::body::Body::from_stream(start.chain(futures::stream::pending())).into_response()
    }

    pub async fn site() -> Site {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://127.0.0.1:{}/catalog.json", listener.local_addr().unwrap().port());
        let site = Site {
            feed: Arc::new(Mutex::new(String::new())),
            files: Arc::new(Mutex::new(BTreeMap::new())),
            reads: Arc::new(AtomicUsize::new(0)),
            url,
            down: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            refuse: Arc::new(AtomicUsize::new(0)),
            gone: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            same: Arc::new(AtomicUsize::new(0)),
            asked: Arc::new(Mutex::new(BTreeMap::new())),
            knocks: Arc::new(AtomicUsize::new(0)),
            closed: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            stall: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            feed_stall: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        let router =
            Router::new().route("/catalog.json", get(feed)).route("/{*path}", get(file)).with_state(site.clone());
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        site
    }

    impl Site {
        /// A package on the site and in its feed.
        pub fn publish(&self, packages: &[(Value, Vec<u8>)]) {
            let mut entries = Vec::new();
            for (entry, archive) in packages {
                let (id, version) = (entry["id"].as_str().unwrap(), entry["version"].as_str().unwrap());
                let path = format!("packages/{id}-{version}.vgp");
                lock(&self.files).insert(path.clone(), archive.clone());
                let mut entry = entry.clone();
                entry["url"] = json!(path);
                entry["sha256"] = json!(hex::encode(sha2::Sha256::digest(archive)));
                entry["size"] = json!(archive.len());
                entries.push(entry);
            }
            lock(&self.files).insert("previews/arthur.webp".into(), WEBP.to_vec());
            lock(&self.files).insert("previews/arthur-1.opus".into(), OPUS.to_vec());
            *lock(&self.feed) =
                json!({ "format": 1, "updatedAt": "2026-11-07T12:00:00Z", "packages": entries }).to_string();
        }

        /// The extra feeds its feed names (`feeds`).
        pub fn name_feeds(&self, feeds: Value) {
            let mut feed: Value = serde_json::from_str(&lock(&self.feed)).unwrap();
            feed["feeds"] = feeds;
            *lock(&self.feed) = feed.to_string();
        }

        /// A package added to its feed as it is: its addresses are not rewritten.
        fn add(&self, entry: Value) {
            let mut feed: Value = serde_json::from_str(&lock(&self.feed)).unwrap();
            feed["packages"].as_array_mut().unwrap().push(entry);
            *lock(&self.feed) = feed.to_string();
        }

        /// How many times a file was asked for.
        fn asked(&self, path: &str) -> usize {
            lock(&self.asked).get(path).copied().unwrap_or(0)
        }

        /// Its scheme, host and port.
        fn origin(&self) -> &str {
            self.url.trim_end_matches("/catalog.json")
        }

        fn address(&self) -> url::Url {
            url::Url::parse(&self.url).unwrap()
        }
    }

    /// A character with its archive, as Arthur is.
    fn character(id: &str, version: &str) -> (Value, Vec<u8>) {
        let mut entry = arthur(version);
        entry["id"] = json!(id);
        (entry, vgp(&character_manifest(id, version)))
    }

    /// The ids in the view, in its order.
    fn ids(view: &CatalogView) -> Vec<&str> {
        view.packages.iter().map(|entry| entry.id.as_str()).collect()
    }

    pub fn arthur(version: &str) -> Value {
        json!({
            "id": "arthur", "kind": "character", "version": version, "title": "Артур",
            "description": "ИИ-дворецкий", "api": "^2", "runs": ["pc", "station", "stationServer"],
            "minGateway": "0.0.1", "license": "CC BY-NC 4.0, некоммерчески", "verified": true,
            "preview": { "image": "previews/arthur.webp", "samples": ["previews/arthur-1.opus"] },
            "needs": [{ "kind": "engine", "id": "omnivoice", "optional": true }]
        })
    }

    pub struct Fixture {
        pub catalog: Arc<PackageCatalog>,
        pub host: Arc<PluginHost>,
        pub events: EventBus,
        pub settings: Arc<SettingsService>,
        pub root: PathBuf,
        _dir: tempfile::TempDir,
    }

    pub fn fixture(source: FeedSource, placement: Placement) -> Fixture {
        fixture_keyed(source, placement, None)
    }

    /// The same with the catalog's key: code installs from a feed it signed.
    pub fn fixture_keyed(source: FeedSource, placement: Placement, key: Option<String>) -> Fixture {
        fixture_with(source, placement, key, None)
    }

    /// The same with a home server: the station's way to the catalog without its own internet.
    pub fn fixture_with(
        source: FeedSource,
        placement: Placement,
        key: Option<String>,
        home: Option<Arc<dyn crate::plugins::controller::HomeLink>>,
    ) -> Fixture {
        fixture_on(source, placement, key, home, crate::plugins::budget::fake::plenty())
    }

    /// The same on a machine of the test's own: its memory and the room on its disk as the test sets them.
    pub fn fixture_on(
        source: FeedSource,
        placement: Placement,
        key: Option<String>,
        home: Option<Arc<dyn crate::plugins::controller::HomeLink>>,
        memory: Arc<crate::plugins::budget::fake::FixedMemory>,
    ) -> Fixture {
        fixture_full(source, placement, key, home, memory, None, Vec::new())
    }

    /// The same with mirrors (MIRRORS, utils/mirrors.rs).
    pub fn fixture_mirrored(source: FeedSource, placement: Placement, mirrors: &str) -> Fixture {
        let memory = crate::plugins::budget::fake::plenty();
        fixture_full(source, placement, None, None, memory, Some(mirrors.to_string()), Vec::new())
    }

    /// The same with the catalog's key and the build's «Рецепты» laid out, as a gateway starts.
    fn fixture_shelf(source: FeedSource, key: Option<String>) -> Fixture {
        let recipes: Vec<_> = crate::plugins::bundled::packages()
            .into_iter()
            .filter(|package| package.id == crate::plugins::recipes::ID)
            .collect();
        assert_eq!(recipes.len(), 1);
        let memory = crate::plugins::budget::fake::plenty();
        fixture_full(source, Placement::Pc, key, None, memory, None, recipes)
    }

    fn fixture_full(
        source: FeedSource,
        placement: Placement,
        key: Option<String>,
        home: Option<Arc<dyn crate::plugins::controller::HomeLink>>,
        memory: Arc<crate::plugins::budget::fake::FixedMemory>,
        mirrors: Option<String>,
        bundled: Vec<crate::plugins::bundled::BundledPackage>,
    ) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::memory());
        let events = EventBus::new();
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        let config = PluginsConfig {
            packages_dir: dir.path().join("packages"),
            disabled: false,
            idle_unload_s: 600,
            feed_url: None,
            catalog_dir: dir.path().join("packages-catalog"),
            dev_dir: dir.path().join("packages-dev"),
            catalog_key: key,
            reserve_mb: Some(40),
            storage_reserve_mb: Some(15),
            pressure_action: crate::plugins::budget::PressureAction::Sleep,
            bundled: false,
            schedules: true,
            node_dir: std::path::PathBuf::from("node"),
            own_node: None,
            node_mirror: None,
            mirrors,
        };
        let host = PluginHost::new(PluginsDeps {
            config: config.clone(),
            db: db.clone(),
            settings: settings.clone(),
            events: events.clone(),
            media: MediaSources::new(Vec::new()),
            placement: Arc::new(move || placement),
            runtime: Arc::new(QuickJs),
            memory,
            gauge: Default::default(),
            bundled,
            player: None,
            watch: None,
            home: None,
            gateway_url: "http://127.0.0.1:9".into(),
            services: None,
            secrets: Arc::new(
                crate::secrets::SecretsService::new(Arc::new(crate::storage::Db::memory()), None).unwrap(),
            ),
        });
        let catalog = PackageCatalog::with_source(
            CatalogDeps {
                config: config.clone(),
                host: host.clone(),
                db,
                settings: settings.clone(),
                events: events.clone(),
                placement: Arc::new(move || placement),
                home: home.clone(),
                apps: home,
            },
            source,
        );
        Fixture { catalog, host, events, settings, root: config.packages_dir, _dir: dir }
    }

    #[test]
    fn reads_the_feed_by_its_schema_and_only_files_of_its_own_origin() {
        let base = url::Url::parse("https://duowave.app/packages/catalog.json").unwrap();
        let mut good = arthur("1.2.0");
        good["url"] = json!("packages/arthur-1.2.0.vgp");
        good["sha256"] = json!("A".repeat(64));
        good["size"] = json!(612_000);
        let mut elsewhere = good.clone();
        elsewhere["id"] = json!("palych");
        elsewhere["url"] = json!("https://evil.example/palych.vgp");
        let mut preview_elsewhere = good.clone();
        preview_elsewhere["id"] = json!("bublik");
        preview_elsewhere["preview"]["image"] = json!("//evil.example/x.webp");
        let mut port = good.clone();
        port["id"] = json!("kovcheg");
        port["url"] = json!("https://duowave.app:8443/packages/kovcheg.vgp");
        let mut big = good.clone();
        big["id"] = json!("big");
        big["size"] = json!(MAX_ARCHIVE + 1);
        let text = json!({"format": 1, "packages": [good, elsewhere, preview_elsewhere, port, big, {"id": "Bad"}]})
            .to_string();
        let feed = parse_feed(&text, &base).unwrap();
        assert_eq!(feed.packages.len(), 1);
        let entry = &feed.packages[0];
        assert_eq!(entry.url.as_str(), "https://duowave.app/packages/packages/arthur-1.2.0.vgp");
        assert_eq!(entry.sha256, "a".repeat(64));
        assert_eq!(entry.image.as_ref().unwrap().as_str(), "https://duowave.app/packages/previews/arthur.webp");
        assert_eq!(feed.skipped.len(), 5, "{:?}", feed.skipped);
        assert!(feed.skipped.iter().any(|why| why.starts_with("palych: url")));
        assert!(feed.skipped.iter().any(|why| why.starts_with("bublik: preview.image")));
        assert!(feed.skipped.iter().any(|why| why.starts_with("kovcheg: url")), "another port is another origin");
        assert!(parse_feed("{\"format\": 2, \"packages\": []}", &base).unwrap_err().contains("format 2"));
        assert!(parse_feed("<html>", &base).unwrap_err().starts_with("не JSON"));
        assert!(feed_url("http://duowave.app/catalog.json").is_err());
        assert!(feed_url("http://127.0.0.1:8080/catalog.json").is_ok() && feed_url("http://localhost/c.json").is_ok());
        assert!(feed_url("https://duowave.app/packages/catalog.json").is_ok());
        assert_eq!(FeedSource::of(Some("off"), Some("https://x")), FeedSource::Off);
        assert_eq!(FeedSource::of(None, None), FeedSource::Missing);
        assert_eq!(FeedSource::of(None, Some("https://x/c.json")), FeedSource::Url("https://x/c.json".into()));
    }

    /// An agent's card is listed with its card — what to install, how to sign in, its terms — and one without a whole
    /// card, or naming a shell, is skipped.
    #[test]
    fn an_agents_card_comes_with_its_card_or_not_at_all() {
        let base = url::Url::parse("https://duowave.app/catalog.json").unwrap();
        let mut value = json!({
            "id": "factory-droid", "kind": "agent", "version": "1.0.0", "title": "Factory Droid", "api": "^1",
            "runs": ["pc"], "url": "a.vgp", "sha256": "a".repeat(64), "size": 10,
            "agent": {
                "terms": "https://factory.com/legal/terms-individual",
                "program": { "name": "droid", "install": "curl -fsSL https://app.factory.ai/cli | sh", "check": ["--version"] },
                "acp": { "command": ["exec", "--output-format", "acp"] },
                "signin": { "hint": "Откройте droid в терминале и войдите." },
                "resume": "droid --resume {session}"
            }
        });
        let agent = entry(&value, &base).unwrap();
        let card = agent.agent.unwrap();
        assert_eq!(card.program.name, "droid");
        assert_eq!(card.acp.command, ["exec", "--output-format", "acp"]);
        assert_eq!((card.acp.protocol, card.asks, card.model.via.as_str()), (1, None, "agent"));
        value["agent"]["program"]["name"] = json!("bash");
        assert!(entry(&value, &base).is_err(), "a shell is no agent");
        value["agent"] = Value::Null;
        assert!(entry(&value, &base).is_err(), "no card");
    }

    #[test]
    fn tells_how_a_package_stands_here_and_never_installs_code_from_an_unsigned_catalog() {
        let base = url::Url::parse("https://duowave.app/catalog.json").unwrap();
        let mut value = arthur("1.2.0");
        value["url"] = json!("a.vgp");
        value["sha256"] = json!("a".repeat(64));
        value["size"] = json!(10);
        let character = entry(&value, &base).unwrap();
        assert_eq!(character.author, None, "ours name no author");
        // A package of the community names its author; a wrong one leaves the entry without the line.
        let mut authored = value.clone();
        authored["author"] = json!({"name": "Silikin", "url": "https://github.com/Silikin"});
        assert_eq!(
            entry(&authored, &base).unwrap().author,
            Some(Author { name: "Silikin".into(), url: Some("https://github.com/Silikin".into()) })
        );
        authored["author"] = json!({"name": "Silikin", "url": "javascript:alert(1)"});
        assert_eq!(entry(&authored, &base).unwrap().author, None);
        let installed = semver::Version::new(1, 1, 0);
        assert_eq!(entry_state(&character, None, Placement::Pc, false, None).0, EntryState::Available);
        assert_eq!(entry_state(&character, Some(&installed), Placement::Pc, false, None).0, EntryState::Update);
        assert_eq!(
            entry_state(&character, Some(&character.version), Placement::Pc, false, None).0,
            EntryState::Installed
        );
        let mut plugin = character.clone();
        plugin.kind = PackageKind::Plugin;
        assert_eq!(
            entry_state(&plugin, None, Placement::Pc, false, None),
            (EntryState::NeedsSignature, Some(needs_signature()))
        );
        let mut app = character.clone();
        app.kind = PackageKind::App;
        assert_eq!(entry_state(&app, None, Placement::Pc, false, None).0, EntryState::NeedsSignature);
        // An agent's card names a program to run: only from the signed main feed, like code.
        let mut agent = character.clone();
        agent.kind = PackageKind::Agent;
        assert_eq!(entry_state(&agent, None, Placement::Pc, false, None).0, EntryState::NeedsSignature);
        assert_eq!(entry_state(&agent, None, Placement::Pc, true, None).0, EntryState::Available);
        let mut newer = character.clone();
        newer.min_gateway = Some(semver::Version::new(99, 0, 0));
        let stands = standing(&newer, None, Placement::Pc, false, None, false);
        assert_eq!(stands.state, EntryState::Incompatible);
        assert_eq!(stands.reason, Some(format!("нужен DuoWave 99.0.0 или новее, а здесь {}", crate::VERSION)));
        assert_eq!(stands.needs_gateway, Some(semver::Version::new(99, 0, 0)));
        // An update of DuoWave opens it only when nothing else is in its way: not the place, not the signature.
        let mut elsewhere = newer.clone();
        elsewhere.runs = vec![Placement::Pc];
        let stands = standing(&elsewhere, None, Placement::Station, false, None, false);
        assert_eq!((stands.state, stands.needs_gateway), (EntryState::Incompatible, None));
        let mut unsigned = newer.clone();
        unsigned.kind = PackageKind::Plugin;
        let stands = standing(&unsigned, None, Placement::Pc, false, None, false);
        assert_eq!((stands.state, stands.needs_gateway), (EntryState::NeedsSignature, None));
        // Code for a newer Host API that names the DuoWave it comes with says that one.
        let mut newer_api = unsigned;
        newer_api.api = "^3".into();
        let stands = standing(&newer_api, None, Placement::Pc, true, None, false);
        assert_eq!(stands.needs_gateway, Some(semver::Version::new(99, 0, 0)));
        let mut pc_only = character.clone();
        pc_only.runs = vec![Placement::Pc];
        assert!(entry_state(&pc_only, None, Placement::Station, false, None).1.unwrap().contains("На колонке"));
        // A plugin for another Host API cannot run here; a character is data, any Host API reads.
        let mut api = plugin.clone();
        api.api = "^3".into();
        assert!(entry_state(&api, None, Placement::Pc, true, None).1.unwrap().contains("Host API ^3"));
        let mut old_character = character;
        old_character.api = "^1".into();
        assert_eq!(entry_state(&old_character, None, Placement::Pc, false, None).0, EntryState::Available);
    }

    /// An app for the station only (`runs: ["station"]`: AirPlay, VPN) on a station with its Турбо (`stationServer`):
    /// the station still — it installs there, with or without a Турбо that gives the apps, never as a face; the
    /// station's memory is still asked; a computer still refuses it.
    #[test]
    fn an_app_for_the_station_installs_on_a_station_with_its_turbo() {
        let base = url::Url::parse("https://duowave.app/catalog.json").unwrap();
        let airplay = entry(
            &json!({
                "id": "airplay", "kind": "app", "version": "0.3.0", "title": "AirPlay", "api": "^2", "runs": ["station"],
                "budget": { "memoryMb": 12 },
                "url": "packages/airplay-0.3.0.vgp", "sha256": "a".repeat(64), "size": 10
            }),
            &base,
        )
        .unwrap();
        assert_eq!(airplay.place(), Some("station"), "MagicPlace signs it «На колонке» whoever helps the station");
        for turbo_apps in [false, true] {
            assert!(!is_face(&airplay, Placement::StationServer, turbo_apps), "its code runs on the station itself");
            let state = entry_state_at(&airplay, None, Placement::StationServer, true, Some(40), turbo_apps);
            assert_eq!(state, (EntryState::Available, None), "turbo_apps: {turbo_apps}");
            let installed = semver::Version::new(0, 2, 0);
            let state =
                entry_state_at(&airplay, Some(&installed), Placement::StationServer, true, Some(40), turbo_apps);
            assert_eq!(state.0, EntryState::Update, "an installed one keeps its updates");
        }
        let (state, why) = entry_state(&airplay, None, Placement::StationServer, true, Some(8));
        assert_eq!(state, EntryState::Incompatible);
        assert!(why.unwrap().contains("не хватит ОЗУ"), "the station's memory is asked as on a plain station");
        let (state, why) = entry_state(&airplay, None, Placement::Pc, true, None);
        assert_eq!(state, EntryState::Incompatible);
        assert!(why.unwrap().contains("На компьютере"), "a computer is not a station");
    }

    #[tokio::test]
    async fn keeps_the_last_good_copy_with_its_previews_reads_it_again_only_when_stale_and_shows_it_offline() {
        let site = site().await;
        site.publish(&[(arthur("1.2.0"), vgp(&character_manifest("arthur", "1.2.0")))]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        let view = catalog.view(false).await;
        assert!(view.configured && view.enabled && !view.offline, "{view:?}");
        assert_eq!(view.problem, None);
        let entry = &view.packages[0];
        assert_eq!(
            (entry.id.as_str(), entry.state, entry.installed.as_deref()),
            ("arthur", EntryState::Available, None)
        );
        assert_eq!(entry.preview.image.as_deref(), Some("/api/v1/packages/catalog/arthur/preview/image?v=1.2.0"));
        assert_eq!(entry.preview.samples, ["/api/v1/packages/catalog/arthur/preview/1?v=1.2.0"]);
        assert_eq!(entry.needs[0]["id"], "omnivoice");
        let (file, kind) = catalog.preview("arthur", "image").await.unwrap();
        assert_eq!((std::fs::read(file).unwrap(), kind), (WEBP.to_vec(), "image/webp"));
        assert_eq!(catalog.preview("arthur", "1").await.unwrap().1, "audio/ogg");
        assert_eq!(catalog.preview("arthur", "2").await.unwrap_err().status, StatusCode::NOT_FOUND);
        assert_eq!(site.reads.load(Ordering::SeqCst), 1);

        // Fresh: no second read; asked to refresh — read with the ETag, unchanged.
        catalog.view(false).await;
        assert_eq!(site.reads.load(Ordering::SeqCst), 1);
        catalog.view(true).await;
        assert_eq!(site.reads.load(Ordering::SeqCst), 2);

        // A feed that does not parse: the copy before, and why.
        *lock(&site.feed) = "{ broken".into();
        let view = catalog.view(true).await;
        assert_eq!(view.packages.len(), 1, "the last good copy");
        assert!(view.problem.as_deref().unwrap().starts_with("Каталог не разобрался"), "{:?}", view.problem);
        assert!(!view.offline);

        // No network: the copy, offline.
        site.down.store(true, Ordering::SeqCst);
        let view = catalog.view(true).await;
        assert_eq!(view.packages.len(), 1);
        assert!(view.problem.is_some());
        // The owner's switch: no reading at all, the copy still shown.
        site.down.store(false, Ordering::SeqCst);
        catalog.set_enabled(false, None).unwrap();
        let before = site.reads.load(Ordering::SeqCst);
        let view = catalog.view(true).await;
        assert!(!view.enabled && view.packages.len() == 1);
        assert_eq!(site.reads.load(Ordering::SeqCst), before);
        let refused = catalog.install("arthur", None, false, None).await.unwrap_err();
        assert_eq!(refused.status, StatusCode::CONFLICT);
    }

    /// The previews that did not come, as if `PREVIEW_AGAIN` had passed.
    fn rested(catalog: &PackageCatalog) {
        let long_ago = std::time::Instant::now().checked_sub(PREVIEW_AGAIN).expect("a clock older than the wait");
        for miss in lock(&catalog.misses).values_mut() {
            miss.at = long_ago;
        }
    }

    #[tokio::test]
    async fn the_list_does_not_wait_for_previews_that_stall_they_come_behind_it() {
        // An own source whose files start and stall, as the demo feed's did through a cut connection (test 26.11).
        let (main, own) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        own.publish(&[character("jarvis-demo", "1.0.0")]);
        own.stall.store(true, Ordering::SeqCst);
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        let started = std::time::Instant::now();
        catalog.add_source(&own.url, None).await.unwrap();
        let view = catalog.view(false).await;
        assert!(started.elapsed() < PREVIEWS_WAIT * 2 + Duration::from_secs(2), "{:?}", started.elapsed());
        assert_eq!(ids(&view), ["arthur", "jarvis-demo"]);
        let demo = view.packages.iter().find(|entry| entry.id == "jarvis-demo").unwrap();
        assert!(demo.preview.image.is_none(), "{demo:?}");
        assert!(view.previews_coming);

        // A look again while they come: the files on their way are not asked twice, and the look does not wait.
        let started = std::time::Instant::now();
        let view = catalog.view(true).await;
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
        assert!(view.previews_coming);
        assert_eq!(own.asked("previews/arthur.webp"), 1);
    }

    #[tokio::test]
    async fn a_preview_that_did_not_come_comes_at_a_later_read_of_a_feed_that_did_not_change() {
        let (main, own) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        own.publish(&[unknown_voice_character("jarvis-demo", "1.0.0")]);
        // The first file each site is asked for — the picture — fails on the way.
        main.refuse.store(1, Ordering::SeqCst);
        own.refuse.store(1, Ordering::SeqCst);
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        catalog.view(false).await;
        let view = catalog.add_source(&own.url, None).await.unwrap();
        let image = |view: &CatalogView, id: &str| {
            view.packages.iter().find(|entry| entry.id == id).unwrap().preview.image.is_some()
        };
        assert!(!image(&view, "arthur") && !image(&view, "jarvis-demo"), "no pictures yet");
        assert_eq!(view.packages.iter().find(|entry| entry.id == "jarvis-demo").unwrap().preview.samples.len(), 1);

        // «Check now» at once: both feeds the same, the pictures not asked again so soon.
        let same = (main.same.load(Ordering::SeqCst), own.same.load(Ordering::SeqCst));
        let view = catalog.view(true).await;
        assert!(main.same.load(Ordering::SeqCst) > same.0 && own.same.load(Ordering::SeqCst) > same.1);
        assert!(!image(&view, "arthur") && !image(&view, "jarvis-demo"));
        assert_eq!((main.asked("previews/arthur.webp"), own.asked("previews/arthur.webp")), (1, 1));

        // A later read, both feeds still the same: the pictures come.
        rested(catalog);
        let view = catalog.view(true).await;
        assert!(main.same.load(Ordering::SeqCst) > same.0 + 1 && own.same.load(Ordering::SeqCst) > same.1 + 1);
        assert!(image(&view, "arthur") && image(&view, "jarvis-demo"), "{view:?}");
        catalog.preview("arthur", "image").await.expect("the main feed's picture");
        catalog.preview("jarvis-demo", "image").await.expect("the own source's picture");
        assert_eq!((main.asked("previews/arthur.webp"), own.asked("previews/arthur.webp")), (2, 2));
        assert_eq!(main.asked("previews/arthur-1.opus"), 1, "a phrase that came is not asked again");
        assert!(lock(&catalog.misses).is_empty());
    }

    #[tokio::test]
    async fn a_preview_that_cannot_come_is_not_asked_at_every_read_only_for_a_new_version() {
        let site = site().await;
        let mut bob = character("bob", "1.0.0");
        bob.0["preview"] = json!({ "image": "previews/bob.webp" });
        site.publish(&[character("arthur", "1.0.0"), bob.clone()]);
        let break_files = || {
            let mut files = lock(&site.files);
            files.remove("previews/arthur.webp"); // no file there: 404
            files.insert("previews/arthur-1.opus".into(), [OPUS, &vec![0; MAX_SAMPLE as usize]].concat()); // too big
            files.insert("previews/bob.webp".into(), b"not a picture".to_vec());
        };
        break_files();
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        let view = catalog.view(false).await;
        assert!(view.packages.iter().all(|entry| entry.preview.image.is_none() && entry.preview.samples.is_empty()));
        for _ in 0..3 {
            rested(catalog);
            catalog.view(true).await;
        }
        assert!(site.same.load(Ordering::SeqCst) >= 3);
        let asked = |site: &Site| {
            ["previews/arthur.webp", "previews/arthur-1.opus", "previews/bob.webp"].map(|path| site.asked(path))
        };
        assert_eq!(asked(&site), [1, 1, 1], "each asked once, not at every read");

        // A new version of arthur, its files fixed: asked at once; bob's stays as it was.
        let mut feed: Value = serde_json::from_str(&lock(&site.feed)).unwrap();
        feed["packages"][0]["version"] = json!("1.1.0");
        *lock(&site.feed) = feed.to_string();
        lock(&site.files).insert("previews/arthur.webp".into(), WEBP.to_vec());
        lock(&site.files).insert("previews/arthur-1.opus".into(), OPUS.to_vec());
        let view = catalog.view(true).await;
        let arthur = view.packages.iter().find(|entry| entry.id == "arthur").unwrap();
        assert_eq!(arthur.version, "1.1.0");
        assert!(arthur.preview.image.is_some() && arthur.preview.samples.len() == 1, "{arthur:?}");
        assert_eq!(asked(&site), [2, 2, 1]);
        assert_eq!(lock(&catalog.misses).len(), 1, "only bob's picture is remembered; arthur 1.0.0's are forgotten");
    }

    #[tokio::test]
    async fn says_offline_when_the_feed_cannot_be_reached() {
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let fixture = fixture(FeedSource::Url(format!("http://127.0.0.1:{closed}/catalog.json")), Placement::Pc);
        let view = fixture.catalog.view(false).await;
        assert!(view.offline && view.packages.is_empty());
        assert!(view.problem.unwrap().starts_with("Каталог недоступен"));
        let off = self::fixture(FeedSource::Off, Placement::Pc).catalog.view(false).await;
        assert!(!off.configured && off.problem.unwrap().contains("PACKAGES_FEED_URL=off"));
        let http = self::fixture(FeedSource::Url("http://duowave.app/c.json".into()), Placement::Pc);
        assert!(http.catalog.view(false).await.problem.unwrap().contains("только по HTTPS"));
    }

    #[tokio::test]
    async fn on_the_station_one_version_stays_and_the_one_before_comes_back_from_the_catalog() {
        use crate::plugins::history::{store, Author, History, RecordKind, What, Who};
        use crate::plugins::install::tests::{archive, Item};
        let site = site().await;
        // A program of its own is the big file of an app: 400 KB here, 10 MB for AirPlay.
        let big: Vec<u8> = (0..400_000u32).map(|n| (n % 251) as u8).collect();
        let package = |version: &str| {
            let text = character_manifest("arthur", version).to_string();
            archive(&[
                Item::File("manifest.json", text.as_bytes()),
                Item::Dir("assets/"),
                Item::File("assets/avatar.webp", b"RIFF\0\0\0\0WEBPVP8 "),
                Item::File("assets/big.bin", &big),
            ])
        };
        site.publish(&[(arthur("1.2.0"), package("1.2.0"))]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Station);
        let dir = tempfile::tempdir().unwrap();
        let history =
            History::open(dir.path().join("history"), dir.path().join("dev"), None, Arc::new(|| true)).unwrap();
        history.set_host(&fixture.host);
        fixture.host.set_history(history.clone());
        fixture.catalog.install("arthur", None, false, None).await.unwrap();
        site.publish(&[(arthur("1.2.0"), package("1.2.0")), (arthur("1.3.0"), package("1.3.0"))]);
        fixture.catalog.view(true).await;
        fixture.catalog.install("arthur", None, true, None).await.unwrap();
        // Only the version in force stays on the station.
        assert!(fixture.root.join("arthur/1.3.0").is_dir());
        assert!(!fixture.root.join("arthur/1.2.0").exists(), "the one before is not kept on the station");
        // Its history keeps the small files, not the big one: the catalog's archive has it.
        let big_id = store::id_of(store::Kind::File, &big);
        assert!(!history.store().has(&big_id));
        let before = history
            .line("arthur")
            .into_iter()
            .find(|(_, record)| record.kind == RecordKind::Catalog && record.version.as_deref() == Some("1.2.0"))
            .map(|(id, _)| id)
            .unwrap();
        let tree = history.record(&before).unwrap().tree;
        assert!(history.file_at(&tree, "manifest.json").is_some());

        // The app's own data beside its versions: no version, it outlives them all.
        std::fs::create_dir_all(fixture.root.join("arthur/.data")).unwrap();
        std::fs::write(fixture.root.join("arthur/.data/connections.json"), b"{}").unwrap();

        // A step back: the big file comes from the catalog's archive again, the version is put back, and only it stays.
        history.ensure_local(&before).await;
        assert!(history.store().has(&big_id));
        let report = history
            .restore_installed("arthur", &before, What::Code, false, Author::new(Who::Hand), None)
            .await
            .unwrap();
        assert!(report.restored, "{}", report.message);
        assert_eq!(std::fs::read(fixture.root.join("arthur/1.2.0/assets/big.bin")).unwrap(), big);
        assert!(!fixture.root.join("arthur/1.3.0").exists(), "only the version in force on the station");
        assert_eq!(
            std::fs::read(fixture.root.join("arthur/.data/connections.json")).unwrap(),
            b"{}",
            "the app's data is no version: the step back keeps it"
        );
    }

    /// An update whose program is the same as the installed one's (the VPN own-server 0.1.3 → 0.1.4 on a Lite 2,
    /// the clean-path check 18.11: only the manifest changed) needs room on the disk for what changed alone: the same
    /// file is a hard link to the installed version's, not written again. Packed twice over, as the check before the
    /// download counted it, it would not fit. One that changed its program is refused on the same disk with the true
    /// numbers, and nothing of it is left.
    #[tokio::test]
    async fn an_update_with_the_same_program_fits_on_a_tight_station_disk() {
        use crate::plugins::budget::fake::FixedMemory;
        use crate::plugins::install::tests::{archive, noise, Item};
        let site = site().await;
        let program = noise(2 * 1024 * 1024, 7);
        let package = |version: &str, program: &[u8]| {
            let text = character_manifest("arthur", version).to_string();
            archive(&[
                Item::File("manifest.json", text.as_bytes()),
                Item::Dir("assets/"),
                Item::File("assets/avatar.webp", b"RIFF\0\0\0\0WEBPVP8 "),
                Item::File("assets/program", program),
            ])
        };
        // 18 MB free, 15 of them the reserve: room for 3 MB, the first install's 2 MB and a little.
        let now = *crate::plugins::budget::fake::plenty().now.lock().unwrap();
        let memory = Arc::new(FixedMemory { now: Mutex::new(now), disk_mb: Some(18) });
        let fixture = fixture_on(FeedSource::Url(site.url.clone()), Placement::Station, None, None, memory);
        site.publish(&[(arthur("1.2.0"), package("1.2.0", &program[..]))]);
        fixture.catalog.install("arthur", None, false, None).await.unwrap();
        #[cfg(unix)]
        let inode = {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata(fixture.root.join("arthur/1.2.0/assets/program")).unwrap().ino()
        };

        let same = package("1.3.0", &program[..]);
        assert!(same.len() as u64 > 2 * 1024 * 1024, "packed twice over it is 6 MB: 21 with the reserve");
        site.publish(&[(arthur("1.3.0"), same)]);
        fixture.catalog.view(true).await;
        let view = fixture.catalog.install("arthur", None, true, None).await.unwrap();
        assert_eq!(view.version.as_deref(), Some("1.3.0"));
        let new = fixture.root.join("arthur/1.3.0/assets/program");
        assert_eq!(std::fs::read(&new).unwrap(), program);
        assert!(!fixture.root.join("arthur/1.2.0").exists(), "only the version in force on the station");
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(std::fs::metadata(&new).unwrap().ino(), inode, "the installed version's file, linked");
        }

        // A new program of 3 MB: 4 MB to write with the manifest, 19 with the reserve — refused after the download.
        let bigger = noise(3 * 1024 * 1024, 8);
        site.publish(&[(arthur("1.4.0"), package("1.4.0", &bigger[..]))]);
        fixture.catalog.view(true).await;
        let refused = fixture.catalog.install("arthur", None, true, None).await.unwrap_err();
        assert_eq!(refused.status, StatusCode::CONFLICT);
        assert!(refused.message.contains("нужно 4 МБ и ещё 15 МБ"), "{}", refused.message);
        assert!(refused.message.contains("свободно 18"), "{}", refused.message);
        assert!(!fixture.root.join("arthur/1.4.0").exists());
        assert_eq!(std::fs::read(&new).unwrap(), program, "the version in force stays as it was");
        let hidden: Vec<_> = std::fs::read_dir(&fixture.root)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(".partial-") || name.starts_with(".old-"))
            .collect();
        assert!(hidden.is_empty(), "nothing unpacked aside: {hidden:?}");
    }

    #[tokio::test]
    async fn installs_updates_and_removes_a_character_and_tells_the_bus() {
        let site = site().await;
        site.publish(&[(arthur("1.2.0"), vgp(&character_manifest("arthur", "1.2.0")))]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let (catalog, mut events) = (&fixture.catalog, fixture.events.subscribe());
        let actor = Actor { kind: crate::core::identity::PrincipalKind::User, id: "u1".into(), name: "Аня".into() };
        let view = catalog.install("arthur", None, false, Some(actor.clone())).await.unwrap();
        assert_eq!((view.kind, view.version.as_deref()), (Some(PackageKind::Character), Some("1.2.0")));
        assert_eq!((view.source.as_str(), view.verified), ("catalog", true));
        assert!(!catalog.signs("arthur").await, "nobody signed this feed: a person sees new words first");
        assert_eq!(view.license.as_deref(), Some("CC BY-NC 4.0, некоммерчески"));
        assert!(fixture.root.join("arthur/1.2.0/manifest.json").is_file());
        assert_eq!(catalog.view(false).await.packages[0].state, EntryState::Installed);
        assert_eq!(catalog.install("arthur", None, false, None).await.unwrap_err().status, StatusCode::CONFLICT);
        assert_eq!(catalog.install("arthur", None, true, None).await.unwrap_err().status, StatusCode::CONFLICT);
        assert!(fixture.host.media_assets("arthur").is_some(), "a character's files are served while installed");

        // A newer version: told once, installed by the button; the one before stays to fall back on.
        site.publish(&[
            (arthur("1.2.0"), vgp(&character_manifest("arthur", "1.2.0"))),
            (arthur("1.3.0"), vgp(&character_manifest("arthur", "1.3.0"))),
        ]);
        let view = catalog.view(true).await;
        assert_eq!(
            (view.packages[0].state, view.packages[0].installed.as_deref()),
            (EntryState::Update, Some("1.2.0"))
        );
        catalog.view(true).await;
        let view = catalog.install("arthur", None, true, Some(actor.clone())).await.unwrap();
        assert_eq!(view.version.as_deref(), Some("1.3.0"));
        assert!(fixture.root.join("arthur/1.2.0").exists(), "the version before stays for a rollback");
        let back = fixture.host.rollback("arthur", None).await.unwrap();
        assert_eq!(back.version.as_deref(), Some("1.2.0"));
        assert!(!fixture.root.join("arthur/1.3.0").exists());
        assert!(fixture.host.rollback("arthur", None).await.is_err(), "nothing before 1.2.0");

        catalog.remove("arthur", Some(actor)).await.unwrap();
        assert!(!fixture.root.join("arthur").exists());
        assert!(fixture.host.installed("arthur").is_none());
        assert_eq!(catalog.remove("arthur", None).await.unwrap_err().status, StatusCode::NOT_FOUND);
        let mut seen = Vec::new();
        while let Ok(event) = events.try_recv() {
            match event.as_ref() {
                GatewayEvent::PackagesChanged { change, .. } => seen.push(change.clone()),
                GatewayEvent::PackagesCatalog { updates } => seen.push(format!("catalog: {}", updates.join(","))),
                _ => {}
            }
        }
        assert_eq!(seen, ["installed", "catalog: arthur 1.3.0", "updated", "rolledBack", "removed"]);
    }

    /// The panel learns the languages of each package, its own first: one that names none speaks the source language
    /// (the panel offers characters in the interface's language).
    #[tokio::test]
    async fn tells_the_languages_of_each_package_and_russian_when_it_names_none() {
        let site = site().await;
        let mut butler = arthur("1.0.0");
        butler["languages"] = json!(["en", "ru"]);
        let mut granddad = arthur("1.0.0");
        granddad["id"] = json!("granddad");
        let mut both = arthur("1.0.0");
        both["id"] = json!("both");
        both["languages"] = json!(["ru", "en", "de"]);
        both["speaks"] = json!(["ru", "en"]);
        site.publish(&[
            (butler, vgp(&character_manifest("arthur", "1.0.0"))),
            (granddad, vgp(&character_manifest("granddad", "1.0.0"))),
            (both, vgp(&character_manifest("both", "1.0.0"))),
        ]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let view = fixture.catalog.view(false).await;
        // What a character speaks is not what its card is translated into: its own language, and those it has a kit in.
        let speaks =
            |id: &str| view.packages.iter().find(|entry| entry.id == id).and_then(|entry| entry.speaks.clone());
        assert_eq!(speaks("arthur"), Some(vec!["en".to_string()]), "a feed that does not say: its own language");
        assert_eq!(speaks("granddad"), Some(vec!["ru".to_string()]));
        assert_eq!(speaks("both"), Some(vec!["ru".to_string(), "en".to_string()]));
        let languages =
            |id: &str| view.packages.iter().find(|entry| entry.id == id).map(|entry| entry.languages.clone());
        assert_eq!(languages("arthur"), Some(vec!["en".to_string(), "ru".to_string()]));
        assert_eq!(languages("granddad"), Some(vec!["ru".to_string()]));
    }

    /// Its card says the word before the install, in the person's language; the home's word app is told from the others.
    #[tokio::test]
    async fn tells_the_word_a_package_wakes_the_home_by() {
        let site = site().await;
        let mut butler = arthur("1.0.0");
        butler["languages"] = json!(["ru", "en"]);
        butler["word"] = json!({ "ru": "Артур", "en": "Arthur", "de": " ", "fr": 5 });
        let mut granddad = arthur("1.0.0");
        granddad["id"] = json!("granddad");
        granddad["characterWords"] = json!(true);
        site.publish(&[
            (butler, vgp(&character_manifest("arthur", "1.0.0"))),
            (granddad, vgp(&character_manifest("granddad", "1.0.0"))),
        ]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let view = fixture.catalog.view(false).await;
        let entry = |id: &str| view.packages.iter().find(|entry| entry.id == id).unwrap();
        assert_eq!((entry("arthur").word.as_deref(), entry("arthur").character_words), (Some("Arthur"), false));
        assert_eq!((entry("granddad").word.as_deref(), entry("granddad").character_words), (None, true));
        let feed = fixture.catalog.feed(false).await.unwrap();
        let butler = feed.packages.iter().find(|entry| entry.id == "arthur").unwrap();
        let word = |codes: &[&str]| butler.word_in(&codes.iter().map(ToString::to_string).collect::<Vec<_>>());
        assert_eq!(word(&["uk", "en"]).as_deref(), Some("Arthur"));
        assert_eq!(word(&["de"]).as_deref(), Some("Артур"), "none in the person's language: its own");
    }

    /// The voice names a package of the catalog's copy (src/talk/store.rs): by its title in any of its languages, in
    /// another ending, or by its id — and learns whether it is installed here.
    #[tokio::test]
    async fn finds_a_package_by_the_name_said_in_any_of_its_languages() {
        let site = site().await;
        let mut butler = arthur("1.0.0");
        butler["languages"] = json!(["ru", "en"]);
        butler["locales"] = json!({ "en": { "title": "Arthur the Butler" } });
        site.publish(&[(butler, vgp(&character_manifest("arthur", "1.0.0")))]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        assert_eq!(catalog.named("артура", false), None, "no copy yet: nothing to name");
        catalog.view(false).await;
        assert_eq!(catalog.named("артура", false), Some(("arthur".into(), false)));
        assert_eq!(catalog.named("Arthur the Butler", true), Some(("arthur".into(), false)));
        assert_eq!(catalog.named("артур дворецкий", false), None, "every word said is of the title");
        assert_eq!(catalog.named("радио", false), None);
        catalog.install("arthur", None, false, None).await.unwrap();
        assert_eq!(catalog.named("Артур", false), Some(("arthur".into(), true)));
    }

    /// A package the feed keeps out of sight (`unlisted`) is not listed, nor found by voice, until the hidden developer
    /// option «Показывать скрытые пакеты» is on; it installs all the same, and once installed it is listed as the
    /// household's. Old gateways read the field as nothing and list it as before.
    #[tokio::test]
    async fn an_unlisted_package_shows_only_with_the_developer_option_or_once_installed() {
        let site = site().await;
        let mut freeman = arthur("1.0.0");
        freeman["id"] = json!("freeman");
        freeman["title"] = json!("Фримен");
        freeman["url"] = json!("freeman-1.0.0.vgp");
        freeman["unlisted"] = json!(true);
        site.publish(&[
            (arthur("1.0.0"), vgp(&character_manifest("arthur", "1.0.0"))),
            (freeman, vgp(&character_manifest("freeman", "1.0.0"))),
        ]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        let ids = |view: &CatalogView| view.packages.iter().map(|entry| entry.id.clone()).collect::<Vec<_>>();

        let view = catalog.view(false).await;
        assert_eq!(ids(&view), ["arthur"], "out of sight");
        assert!(!view.show_hidden);
        assert_eq!(catalog.named("фримен", false), None, "nor by voice");

        catalog.set_show_hidden(true, None).unwrap();
        let view = catalog.view(false).await;
        assert!(view.show_hidden);
        assert_eq!(ids(&view), ["arthur", "freeman"]);
        let freeman = view.packages.iter().find(|entry| entry.id == "freeman").unwrap();
        assert!(freeman.unlisted, "the panel marks it");
        assert_eq!(catalog.named("фримен", false), Some(("freeman".into(), false)));

        catalog.install("freeman", None, false, None).await.unwrap();
        catalog.set_show_hidden(false, None).unwrap();
        let view = catalog.view(false).await;
        assert_eq!(ids(&view), ["arthur", "freeman"], "installed: its card and updates are the household's");
        assert_eq!(catalog.named("фримен", false), Some(("freeman".into(), true)));
    }

    /// A package the feed keeps out of the phone app (`hideInApp`) is listed for the panel, marked, and not for the
    /// phone app; its icon is its picture, the same address as its preview.
    #[tokio::test]
    async fn a_package_kept_out_of_the_phone_app_is_listed_for_the_panel_only() {
        let site = site().await;
        let mut freeman = arthur("1.0.0");
        freeman["id"] = json!("freeman");
        freeman["title"] = json!("Фримен");
        freeman["url"] = json!("freeman-1.0.0.vgp");
        freeman["hideInApp"] = json!(true);
        site.publish(&[
            (arthur("1.0.0"), vgp(&character_manifest("arthur", "1.0.0"))),
            (freeman, vgp(&character_manifest("freeman", "1.0.0"))),
        ]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        let ids = |view: &CatalogView| view.packages.iter().map(|entry| entry.id.clone()).collect::<Vec<_>>();

        let panel = catalog.view(false).await;
        assert_eq!(ids(&panel), ["arthur", "freeman"]);
        let freeman = panel.packages.iter().find(|entry| entry.id == "freeman").unwrap();
        assert!(freeman.hide_in_app, "the panel may mark it");
        let arthur = panel.packages.iter().find(|entry| entry.id == "arthur").unwrap();
        assert!(!arthur.hide_in_app);
        assert_eq!(arthur.icon_url, arthur.preview.image, "its picture is its icon");
        assert_eq!(serde_json::to_value(arthur).unwrap().get("hideInApp"), None, "said only when kept out");

        let phone = catalog.view_for(false, true).await;
        assert_eq!(ids(&phone), ["arthur"], "the phone app does not get it");
        assert_eq!(catalog.hidden_in_app(), HashSet::from(["freeman".to_string()]));
        let icons = catalog.icon_urls(&["arthur", "nobody"]);
        assert_eq!(icons.get("arthur").cloned(), arthur.icon_url, "an installed one finds the same picture");
        assert_eq!(icons.get("nobody"), None);
        let pictures = catalog.pictures(&["arthur", "nobody"]);
        assert_eq!(pictures, HashMap::from([("arthur".to_string(), arthur.icon_url.clone().unwrap())]));
        assert!(catalog.pictures(&[]).is_empty());
    }

    #[tokio::test]
    async fn refuses_an_archive_the_site_changed_and_code_from_an_unsigned_catalog() {
        let site = site().await;
        let archive = vgp(&character_manifest("arthur", "1.2.0"));
        let mut plugin = arthur("1.0.0");
        plugin["id"] = json!("radio");
        plugin["kind"] = json!("plugin");
        site.publish(&[(arthur("1.2.0"), archive.clone()), (plugin, b"code".to_vec())]);
        // The archive replaced on the site after the feed was written.
        lock(&site.files)
            .insert("packages/arthur-1.2.0.vgp".into(), vgp(&character_manifest("arthur", "1.2.0")).repeat(2));
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let refused = fixture.catalog.install("arthur", None, false, None).await.unwrap_err();
        assert_eq!(refused.status, StatusCode::BAD_REQUEST);
        assert!(refused.message.contains("размер") || refused.message.contains("хеш"), "{}", refused.message);
        assert!(!fixture.root.join("arthur").exists());
        let unsigned = fixture.catalog.install("radio", None, false, None).await.unwrap_err();
        assert_eq!((unsigned.status, unsigned.message.as_str()), (StatusCode::CONFLICT, NEEDS_SIGNATURE));
        let view = fixture.catalog.view(false).await;
        let radio = view.packages.iter().find(|entry| entry.id == "radio").unwrap();
        assert_eq!(radio.state, EntryState::NeedsSignature);
        assert_eq!(
            fixture.catalog.install("nobody", None, false, None).await.unwrap_err().status,
            StatusCode::NOT_FOUND
        );
    }

    #[test]
    fn reads_an_apps_engine_and_rights_from_the_feed_for_its_card() {
        let base = url::Url::parse("https://packages.example.org/catalog.json").unwrap();
        let value = json!({
            "id": "feed", "kind": "app", "version": "0.1.0", "title": "Лента", "api": "^2", "runs": ["pc"],
            "url": "https://packages.example.org/packages/feed-0.1.0.vgp", "sha256": "a".repeat(64), "size": 1000,
            "runtime": "node", "permissions": ["call:system/brain", "net:api.elevenlabs.io"],
            "budget": { "memoryMb": 768 }
        });
        let parsed = entry(&value, &base).unwrap();
        assert_eq!(parsed.runtime.as_deref(), Some("node"));
        assert_eq!(parsed.permissions, ["call:system/brain", "net:api.elevenlabs.io"]);
        assert_eq!(parsed.memory_mb, Some(768));
        let bare = json!({ "id": "arthur", "kind": "character", "version": "1.0.0", "title": "Артур", "api": "^1",
            "runs": ["pc"], "url": "https://packages.example.org/packages/arthur.vgp", "sha256": "b".repeat(64), "size": 10 });
        let parsed = entry(&bare, &base).unwrap();
        assert!(parsed.runtime.is_none() && parsed.permissions.is_empty(), "a character has neither");
    }

    /// MagicPlace's fields (docs/plans/magicplace.md): optional — a feed without them reads as before, one that does
    /// not read is left out and never the package; texts in every language for the search; the place by kind and
    /// engine; what waits for a newer gateway.
    #[test]
    fn reads_magicplaces_fields_of_a_package_and_leaves_out_what_does_not_read() {
        let base = url::Url::parse("https://packages.example.org/catalog.json").unwrap();
        let value = json!({
            "id": "feed", "kind": "app", "version": "0.4.1", "title": "Лента", "description": "Мини-сериалы.",
            "api": "^2", "runs": ["pc"], "url": "packages/feed-0.4.1.vgp", "sha256": "a".repeat(64), "size": 1000,
            "runtime": "node", "languages": ["ru", "en"],
            "locales": {
                "en": {
                    "title": "Feed", "description": "Mini-series.", "phrases": ["play the feed"],
                    "downloads": { "render": "Remotion and a browser" }
                },
                "de": { "title": "Feed", "news": ["Neue Staffel."] }
            },
            "phrases": ["включи ленту", " ", 7, "следующая серия {name}"], "news": ["Серии стали короче."],
            "faces": ["window", "widget", "dance", "skill"], "recommended": true, "addedAt": "2026-11-13T20:42:34Z",
            "personal": true,
            "downloads": [
                { "id": "render", "title": "Remotion и браузер", "mb": 250, "when": "first-use" },
                { "id": "broken", "title": "", "mb": 0, "when": "sometime" }
            ]
        });
        let feed = entry(&value, &base).unwrap();
        assert_eq!(feed.faces, ["widget", "skill", "window"], "known faces in their order, an unknown one left out");
        assert!(feed.recommended);
        assert!(feed.personal, "the card says it knows who opened it before it is installed");
        assert_eq!(feed.added_at.as_deref(), Some("2026-11-13T20:42:34Z"));
        assert_eq!(feed.downloads.len(), 1, "a download that does not read is left out");
        assert_eq!(feed.download_title(&feed.downloads[0], &["en".into()]), "Remotion and a browser");
        assert_eq!(feed.download_title(&feed.downloads[0], &["ru".into(), "en".into()]), "Remotion и браузер");
        assert_eq!(feed.place(), Some("computer"));
        let station = Entry { runs: vec![Placement::Station, Placement::StationServer], ..feed.clone() };
        assert_eq!(station.place(), Some("station"), "an app for the station only works there, not on a computer");
        // An app for both works where it is installed: on a station's gateway it is the station's, not the Турбо's.
        let both = Entry { runs: vec![Placement::Station, Placement::Pc], ..feed.clone() };
        assert_eq!(both.place(), Some("computer"));
        assert_eq!(both.place_at(Placement::Pc), Some("computer"));
        assert_eq!(both.place_at(Placement::Station), Some("station"));
        assert_eq!(both.place_at(Placement::StationServer), Some("station"), "a station with a Турбо runs it itself");
        assert_eq!(feed.place_at(Placement::StationServer), Some("computer"), "an app for a computer stays one");
        let texts: Vec<(String, String)> = feed.all_texts().into_iter().map(|(lang, title, _)| (lang, title)).collect();
        assert_eq!(texts[0], ("ru".to_string(), "Лента".to_string()));
        assert_eq!(texts[2], ("en".to_string(), "Feed".to_string()));

        // What to say and what is new, in the person's language; a translation without them takes the next one's.
        let phrases = |codes: &[&str]| {
            let codes: Vec<String> = codes.iter().map(|code| code.to_string()).collect();
            feed.lines_in(&codes, &feed.phrases, |texts| &texts.phrases)
        };
        assert_eq!(
            phrases(&["ru", "en"]),
            ["включи ленту", "следующая серия {name}"],
            "what is not a line is left out"
        );
        assert_eq!(phrases(&["en"]), ["play the feed"]);
        assert_eq!(phrases(&["de", "en"]), ["play the feed"], "no phrases in German: the next language of the person");
        assert_eq!(phrases(&["fr"]), feed.phrases, "no translation: its own language");
        assert_eq!(feed.lines_in(&["de".into()], &feed.news, |texts| &texts.news), ["Neue Staffel."]);

        let mut odd = value.clone();
        odd["addedAt"] = json!("вчера");
        odd["faces"] = json!("widget");
        odd["downloads"] = json!({ "id": "render" });
        odd["personal"] = json!("yes");
        let odd = entry(&odd, &base).unwrap();
        assert!(!odd.personal);
        assert!(odd.added_at.is_none() && odd.faces.is_empty() && odd.downloads.is_empty(), "the package stays");

        let plain = json!({ "id": "arthur", "kind": "character", "version": "1.0.0", "title": "Артур", "api": "^1",
            "runs": ["pc"], "url": "arthur.vgp", "sha256": "b".repeat(64), "size": 10 });
        let plain = entry(&plain, &base).unwrap();
        assert!(!plain.recommended && plain.faces.is_empty() && plain.added_at.is_none() && plain.place().is_none());
        assert_eq!(plain.all_texts().len(), 1, "its own language only");
        let mut mcp = plain.clone();
        (mcp.kind, mcp.runtime) = (PackageKind::Plugin, Some("mcp".into()));
        assert_eq!(mcp.place(), Some("network"));
        mcp.runtime = Some("js".into());
        assert_eq!(mcp.place(), Some("gateway"));

        // A newer version that needs a newer gateway: what it waits for, only beside an installed one.
        let mut newer = plain;
        newer.min_gateway = Some(semver::Version::new(99, 0, 0));
        let installed = semver::Version::new(0, 9, 0);
        let (state, _) = entry_state(&newer, Some(&installed), Placement::Pc, false, None);
        assert_eq!(waits_for(&newer, Some(&installed), state).as_deref(), Some("99.0.0"));
        assert_eq!(waits_for(&newer, None, entry_state(&newer, None, Placement::Pc, false, None).0), None);
    }

    /// We recommend what we vouch for: an own source's word «recommended» does not count, nor an unvouched feed's.
    #[test]
    fn only_the_main_feed_and_a_vouched_one_recommend() {
        let base = url::Url::parse("https://packages.example.org/catalog.json").unwrap();
        let package = |id: &str| {
            json!({ "id": id, "kind": "character", "version": "1.0.0", "title": id, "api": "^1", "runs": ["pc"],
                "url": format!("{id}.vgp"), "sha256": "c".repeat(64), "size": 10, "recommended": true })
        };
        let mut main = parse_feed(&json!({"format": 1, "packages": [package("main")]}).to_string(), &base).unwrap();
        let extra_url = url::Url::parse("https://store.example.org/catalog.json").unwrap();
        let copy =
            |id: &str| parse_feed(&json!({"format": 1, "packages": [package(id)]}).to_string(), &extra_url).unwrap();
        let vouched = ExtraFeed {
            url: extra_url.clone(),
            publisher: "duowave".into(),
            title: "DuoWave Store".into(),
            verified: true,
            own: false,
        };
        main.take(&vouched, copy("store"));
        main.take(&ExtraFeed { verified: false, ..vouched.clone() }, copy("partner"));
        main.take(&own_feed(&url::Url::parse("https://friend.example.net/catalog.json").unwrap()), copy("friend"));
        let recommended: Vec<&str> =
            main.packages.iter().filter(|entry| entry.recommended).map(|entry| entry.id.as_str()).collect();
        assert_eq!(recommended, ["main", "store"]);
    }

    /// A package of another feed the main one looked at (`recommends`: that feed, the id, the archive's hash) is
    /// recommended and checked where its feed is read — that very archive only; another feed's `recommends` is nothing.
    #[test]
    fn the_main_feed_recommends_a_package_of_another_feed_by_its_archives_hash() {
        let base = url::Url::parse("https://packages.example.org/catalog.json").unwrap();
        let friend = url::Url::parse("https://friend.example.net/catalog.json").unwrap();
        let package = |id: &str, sha: char| {
            json!({ "id": id, "kind": "character", "version": "1.0.0", "title": id, "api": "^1", "runs": ["pc"],
                "url": format!("{id}.vgp"), "sha256": sha.to_string().repeat(64), "size": 10 })
        };
        let main_text = json!({
            "format": 1, "packages": [],
            "recommends": [
                { "feed": friend.as_str(), "id": "jarvis", "sha256": "A".repeat(64) },
                { "feed": friend.as_str(), "id": "changed", "sha256": "a".repeat(64) },
                { "feed": "http://evil.example.org/catalog.json", "id": "x", "sha256": "a".repeat(64) },
                { "feed": friend.as_str(), "id": "short", "sha256": "abc" }
            ]
        });
        let mut main = parse_feed(&main_text.to_string(), &base).unwrap();
        assert_eq!(main.recommends.len(), 2, "a feed not over HTTPS and a short hash are left out");
        assert_eq!(main.recommends[0].sha256, "a".repeat(64), "the hash in lower case");
        assert_eq!(main.skipped.len(), 2, "{:?}", main.skipped);
        // The friend's feed recommends itself and pins another feed's package: neither counts.
        let copy = json!({
            "format": 1,
            "packages": [package("jarvis", 'a'), package("changed", 'b'), package("other", 'c')],
            "recommends": [{ "feed": friend.as_str(), "id": "other", "sha256": "c".repeat(64) }]
        });
        let copy = parse_feed(&copy.to_string(), &friend).unwrap();
        main.take(&own_feed(&friend), copy);
        let marks: Vec<(&str, bool, bool)> =
            main.packages.iter().map(|entry| (entry.id.as_str(), entry.recommended, entry.verified)).collect();
        assert_eq!(
            marks,
            [("jarvis", true, true), ("changed", false, false), ("other", false, false)],
            "the pinned archive is recommended and checked; another archive under a pinned id is not"
        );
    }

    /// A pin without the feed's address (no `feed`) is the archive alone: the catalog recommends a package of a feed
    /// it does not name — a demo's, kept from people — at whatever feed added here brings that very archive; another
    /// archive under the id is not it. An empty address is no address: that item is left out.
    #[test]
    fn a_pin_without_the_feeds_address_is_that_archive_at_any_feed() {
        let base = url::Url::parse("https://packages.example.org/catalog.json").unwrap();
        let demo = url::Url::parse("https://demo.example.net/d-0123456789/catalog.json").unwrap();
        let package = |id: &str, sha: char| {
            json!({ "id": id, "kind": "character", "version": "1.0.0", "title": id, "api": "^1", "runs": ["pc"],
                "url": format!("{id}.vgp"), "sha256": sha.to_string().repeat(64), "size": 10 })
        };
        let main_text = json!({
            "format": 1, "packages": [],
            "recommends": [
                { "id": "jarvis-demo", "sha256": "A".repeat(64) },
                { "id": "rick-demo", "sha256": "c".repeat(64) },
                { "feed": "", "id": "blank", "sha256": "a".repeat(64) },
                { "id": "no-hash" }
            ]
        });
        let mut main = parse_feed(&main_text.to_string(), &base).unwrap();
        assert_eq!(
            main.recommends.first(),
            Some(&Pin { feed: None, id: "jarvis-demo".into(), sha256: "a".repeat(64) }),
            "no address, the hash in lower case"
        );
        assert_eq!(main.recommends.len(), 2);
        assert_eq!(main.skipped.len(), 2, "an empty address, no hash: {:?}", main.skipped);
        let copy = json!({
            "format": 1,
            "packages": [package("jarvis-demo", 'a'), package("rick-demo", 'b'), package("glados-demo", 'c')]
        });
        main.take(&own_feed(&demo), parse_feed(&copy.to_string(), &demo).unwrap());
        let marks: Vec<(&str, bool, bool)> =
            main.packages.iter().map(|entry| (entry.id.as_str(), entry.recommended, entry.verified)).collect();
        assert_eq!(
            marks,
            [("jarvis-demo", true, true), ("rick-demo", false, false), ("glados-demo", false, false)],
            "the very archive under its id: another archive, or that hash under another id, is not pinned"
        );
    }

    /// A plugin's `.vgp`: its manifest and its code.
    pub fn plugin_vgp(manifest: &Value, code: &str) -> Vec<u8> {
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default()));
        for (path, bytes) in
            [("manifest.json", manifest.to_string().into_bytes()), ("backend.js", code.as_bytes().to_vec())]
        {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, path, bytes.as_slice()).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }

    #[tokio::test]
    async fn installs_code_only_from_a_feed_the_catalogs_key_signed() {
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let site = site().await;
        let manifest = json!({
            "schema": 1, "kind": "plugin", "id": "clock", "version": "1.0.0", "title": "Часы", "api": "^2",
            "runs": ["pc", "station", "stationServer"], "permissions": [],
            "contributes": { "intents": [{ "phrases": ["который час на луне"], "handler": "moon" }] }
        });
        let mut entry = arthur("1.0.0");
        entry["id"] = json!("clock");
        entry["kind"] = json!("plugin");
        entry["budget"] = json!({ "memoryMb": 4 });
        site.publish(&[(entry, plugin_vgp(&manifest, "export function moon() { return 'Полночь'; }"))]);
        let sign = |text: &str| {
            minisign::sign(Some(&keys.pk), &keys.sk, std::io::Cursor::new(text.as_bytes()), None, None)
                .unwrap()
                .to_string()
        };
        let feed = lock(&site.feed).clone();
        lock(&site.files).insert("catalog.json.minisig".into(), sign(&feed).into_bytes());
        let keyed = fixture_keyed(FeedSource::Url(site.url.clone()), Placement::Pc, Some(keys.pk.to_base64()));

        let view = keyed.catalog.view(true).await;
        assert!(view.signed && view.keyed, "{view:?}");
        assert_eq!(view.packages[0].state, EntryState::Available);
        let installed = keyed.catalog.install("clock", None, false, None).await.unwrap();
        assert_eq!((installed.origin, installed.verified), (crate::plugins::registry::Origin::Catalog, true));
        assert!(keyed.catalog.signs("clock").await && !keyed.catalog.signs("nobody").await);

        // The feed changed without a new signature: no code from it.
        *lock(&site.feed) = format!("{feed} ");
        let view = keyed.catalog.view(true).await;
        assert!(!view.signed && !keyed.catalog.signs("clock").await);
        assert_eq!(view.problem.as_deref(), Some("Подпись каталога не сошлась: приложения из него не ставятся."));
        assert_eq!(view.packages[0].state, EntryState::Installed, "what is installed stays");
        // Without the key nothing of code installs at all.
        let unkeyed = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let refused = unkeyed.catalog.install("clock", None, false, None).await.unwrap_err();
        assert_eq!(refused.message, NEEDS_SIGNATURE);
    }

    /// The packages that go with one come from the feed as they are, another one's ids only; so does its room.
    #[test]
    fn a_feeds_pairs_and_room_are_read() {
        let base = url::Url::parse("https://own.example/catalog.json").unwrap();
        let mut character = arthur("1.0.0");
        character["url"] = json!("packages/arthur-1.0.0.vgp");
        character["sha256"] = json!("a".repeat(64));
        character["size"] = json!(3 * 1024 * 1024);
        character["unpacked"] = json!(5 * 1024 * 1024 + 1);
        character["connects"] = json!(["telegram", "../x", 1]);
        character["companions"] =
            json!([{ "id": "arthur-word", "why": "своё слово" }, { "id": "arthur" }, { "id": "Bad" }]);
        let feed = parse_feed(&json!({ "format": 1, "packages": [character] }).to_string(), &base).unwrap();
        let entry = &feed.packages[0];
        assert_eq!(
            entry.companions,
            [crate::plugins::manifest::Companion { id: "arthur-word".into(), why: Some("своё слово".into()) }]
        );
        assert_eq!(entry.unpacked, Some(5 * 1024 * 1024 + 1));
        assert_eq!(entry.connects, ["telegram"]);
    }

    /// An own source's app built per platform (src/activator's words on the station): code only by the pin of the
    /// archive this machine takes — the pin of the archive with every build, or another platform's, is not that.
    #[test]
    fn an_own_sources_app_built_per_platform_is_code_by_the_pin_of_this_machines_archive() {
        let base = url::Url::parse("https://own.example/catalog.json").unwrap();
        let here = super::super::manifest::platform();
        let (whole, mine, theirs) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
        let mut app = arthur("1.0.0");
        app["id"] = json!("words");
        app["kind"] = json!("app");
        app["budget"] = json!({ "memoryMb": 12 });
        app["url"] = json!("packages/words-1.0.0.vgp");
        app["sha256"] = json!(whole);
        app["size"] = json!(100);
        app["platforms"] = json!({
            here.clone(): { "url": format!("packages/words-1.0.0-{here}.vgp"), "sha256": mine, "size": 90 },
            "other-os": { "url": "packages/words-1.0.0-other-os.vgp", "sha256": theirs, "size": 90 }
        });
        let own = parse_feed(&json!({ "format": 1, "packages": [app] }).to_string(), &base).unwrap();
        let extra =
            ExtraFeed {
                url: base.clone(), publisher: "own".into(), title: "Своя".into(), verified: false, own: true
            };
        let pinned_by = |sha256: &str| {
            let main = json!({ "format": 1, "packages": [], "recommends": [{ "id": "words", "sha256": sha256 }] });
            let mut main =
                parse_feed(&main.to_string(), &url::Url::parse("https://main.example/catalog.json").unwrap()).unwrap();
            main.take(&extra, own.clone());
            main.packages.into_iter().find(|entry| entry.id == "words").unwrap()
        };
        for other in [&whole, &theirs] {
            let entry = pinned_by(other);
            assert!(!entry.pinned && !code_allowed(&entry, true), "{other}: not the archive this machine takes");
        }
        let entry = pinned_by(&mine);
        assert!(entry.pinned && code_allowed(&entry, true));
        assert!(!code_allowed(&entry, false), "only by a signed main feed's pin");
    }

    /// Code of an own source installs only when the signed main feed pinned that very archive by its hash (the
    /// YouTube app of a separate feed): an unpinned plugin of the same source does not, nor a new archive of the
    /// pinned one, nor the pinned one when the main feed's signature does not hold.
    #[tokio::test]
    async fn code_of_an_own_source_installs_only_when_the_signed_main_feed_pinned_that_archive() {
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let (main, own) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        let plugin = |id: &str, version: &str| {
            let manifest = json!({
                "schema": 1, "kind": "plugin", "id": id, "version": version, "title": id, "api": "^2",
                "runs": ["pc", "station", "stationServer"], "permissions": [],
                "contributes": { "intents": [{ "phrases": [format!("скажи {id}")], "handler": "say" }] }
            });
            let mut entry = arthur(version);
            entry["id"] = json!(id);
            entry["kind"] = json!("plugin");
            entry["budget"] = json!({ "memoryMb": 4 });
            (entry, plugin_vgp(&manifest, "export function say() { return 'да'; }"))
        };
        own.publish(&[plugin("tube", "1.0.0"), plugin("moon", "1.0.0")]);
        let looked_at = {
            let feed: Value = serde_json::from_str(&lock(&own.feed)).unwrap();
            feed["packages"][0]["sha256"].as_str().unwrap().to_string()
        };
        let sign_main = || {
            let mut feed: Value = serde_json::from_str(&lock(&main.feed)).unwrap();
            // Pinned without the feed's address: the demo feed's way.
            feed["recommends"] = json!([{ "id": "tube", "sha256": looked_at }]);
            let text = feed.to_string();
            let signature = minisign::sign(Some(&keys.pk), &keys.sk, std::io::Cursor::new(text.as_bytes()), None, None)
                .unwrap()
                .to_string();
            *lock(&main.feed) = text;
            lock(&main.files).insert("catalog.json.minisig".into(), signature.into_bytes());
        };
        sign_main();
        let keyed = fixture_keyed(FeedSource::Url(main.url.clone()), Placement::Pc, Some(keys.pk.to_base64()));
        let catalog = &keyed.catalog;
        let view = catalog.add_source(&own.url, None).await.unwrap();
        let of = |view: &CatalogView, id: &str| view.packages.iter().find(|entry| entry.id == id).cloned().unwrap();
        let tube = of(&view, "tube");
        assert_eq!(tube.state, EntryState::Available, "{tube:?}");
        assert!(tube.verified && tube.own && tube.signed, "{tube:?}");
        let moon = of(&view, "moon");
        assert_eq!(moon.state, EntryState::NeedsSignature, "not pinned: never code");
        assert!(moon.reason.as_deref().unwrap_or_default().contains("проверил именно этот архив"), "{moon:?}");
        let installed = catalog.install("tube", None, false, None).await.unwrap();
        assert_eq!((installed.origin, installed.verified), (crate::plugins::registry::Origin::Catalog, true));
        assert!(!catalog.signs("tube").await, "an own source's, though we looked at this archive");
        assert_eq!(catalog.install("moon", None, false, None).await.unwrap_err().status, StatusCode::CONFLICT);

        // A new archive under the pinned id is not what we looked at: the installed one stays, the new one waits.
        own.publish(&[plugin("tube", "1.1.0"), plugin("moon", "1.0.0")]);
        let tube = of(&catalog.view(true).await, "tube");
        assert_eq!((tube.state, tube.installed.as_deref()), (EntryState::NeedsSignature, Some("1.0.0")), "{tube:?}");
        assert_eq!(catalog.install("tube", None, true, None).await.unwrap_err().status, StatusCode::CONFLICT);

        // The main feed's signature does not hold: its pins vouch for nothing.
        own.publish(&[plugin("tube", "1.0.0"), plugin("moon", "1.0.0")]);
        sign_main();
        *lock(&main.feed) = format!("{} ", lock(&main.feed));
        let unsigned = fixture_keyed(FeedSource::Url(main.url.clone()), Placement::Pc, Some(keys.pk.to_base64()));
        let view = unsigned.catalog.add_source(&own.url, None).await.unwrap();
        assert_eq!(of(&view, "tube").state, EntryState::NeedsSignature);
    }

    /// docs/plans/app-windows.md, «Rights»: an update's press gives what its page named — the rights the new version asks
    /// for besides, not the ones the installed one had already.
    #[tokio::test]
    async fn an_updates_new_rights_are_what_its_version_adds() {
        let entry = |id: &str, version: &str, rights: &[&str]| json!({ "schema": 1, "id": id, "version": version, "title": id, "api": "^2", "runs": ["pc"], "permissions": rights });
        let site = site().await;
        let newer = ["call:system/voice", "call:system/mic", "net:a.example", "no such right"];
        site.publish(&[(entry("tube", "1.1.0", &newer), b"archive".to_vec())]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let here = entry("tube", "1.0.0", &["call:system/voice"]);
        crate::plugins::registry::tests::write_package(fixture.host.packages_dir(), &here, Some("export const a = 1;"));
        fixture.host.rescan();
        let rights =
            |names: &[&str]| -> Vec<Permission> { names.iter().filter_map(|name| Permission::parse(name)).collect() };
        assert_eq!(fixture.catalog.new_rights("tube").await, rights(&["call:system/mic", "net:a.example"]));
        assert!(fixture.catalog.new_rights("nobody").await.is_empty());
    }

    /// The clean-path check of 19.11: YouTube came to the station from a demo feed its admin added there; the Mac, its
    /// Турбо, does not read that feed, so «поставь его код» found nothing and the app never ran. The centre now names
    /// the feed; the Турбо reads it once and installs from it only what its own signed main feed pinned by hash — not
    /// an unpinned package of the same feed, not another archive under the pinned id, nothing when its main feed's
    /// signature does not hold.
    #[tokio::test]
    async fn the_turbo_installs_a_faces_code_from_the_centres_feed_only_as_its_own_catalog_pinned_it() {
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let (main, demo) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        let app = |id: &str, version: &str| {
            let manifest = json!({
                "schema": 1, "kind": "plugin", "id": id, "version": version, "title": id, "api": "^2",
                "runs": ["pc"], "permissions": [],
                "contributes": { "intents": [{ "phrases": [format!("скажи {id}")], "handler": "say" }] }
            });
            let mut entry = arthur(version);
            entry["id"] = json!(id);
            entry["kind"] = json!("plugin");
            entry["runs"] = json!(["pc"]);
            entry["budget"] = json!({ "memoryMb": 4 });
            (entry, plugin_vgp(&manifest, "export function say() { return 'да'; }"))
        };
        demo.publish(&[app("tube", "1.0.0"), app("moon", "1.0.0")]);
        let looked_at = {
            let feed: Value = serde_json::from_str(&lock(&demo.feed)).unwrap();
            feed["packages"][0]["sha256"].as_str().unwrap().to_string()
        };
        let sign_main = || {
            let mut feed: Value = serde_json::from_str(&lock(&main.feed)).unwrap();
            feed["recommends"] = json!([{ "id": "tube", "sha256": looked_at }]);
            let text = feed.to_string();
            let signature = minisign::sign(Some(&keys.pk), &keys.sk, std::io::Cursor::new(text.as_bytes()), None, None)
                .unwrap()
                .to_string();
            *lock(&main.feed) = text;
            lock(&main.files).insert("catalog.json.minisig".into(), signature.into_bytes());
        };
        sign_main();
        let turbo = fixture_keyed(FeedSource::Url(main.url.clone()), Placement::Pc, Some(keys.pk.to_base64()));
        let catalog = &turbo.catalog;
        // Its own catalog has no such package: what the Турбо answered the centre before.
        assert_eq!(
            catalog.install("tube", Some("1.0.0"), false, None).await.unwrap_err().status,
            StatusCode::NOT_FOUND
        );

        let installed = catalog.install_pinned_from("tube", Some("1.0.0"), &demo.url, None).await.unwrap();
        assert_eq!((installed.origin, installed.verified), (crate::plugins::registry::Origin::Catalog, true));
        assert_eq!(turbo.host.installed("tube").unwrap().manifest.version.to_string(), "1.0.0");
        // Asked again for the version it has: nothing to do, no error.
        assert!(catalog.install_pinned_from("tube", Some("1.0.0"), &demo.url, None).await.is_ok());

        // Not pinned: never code, whatever the centre says.
        let moon = catalog.install_pinned_from("moon", Some("1.0.0"), &demo.url, None).await.unwrap_err();
        assert_eq!(moon.status, StatusCode::FORBIDDEN, "{}", moon.message);
        assert!(moon.message.contains("не проверял «moon»"), "{}", moon.message);
        assert!(turbo.host.installed("moon").is_none());

        // Another archive under the pinned id is not what we looked at.
        demo.publish(&[app("tube", "1.1.0"), app("moon", "1.0.0")]);
        let newer = catalog.install_pinned_from("tube", Some("1.1.0"), &demo.url, None).await.unwrap_err();
        assert_eq!(newer.status, StatusCode::FORBIDDEN);
        assert_eq!(turbo.host.installed("tube").unwrap().manifest.version.to_string(), "1.0.0");

        // The main feed's signature does not hold: its pins vouch for nothing.
        demo.publish(&[app("tube", "1.0.0")]);
        sign_main();
        *lock(&main.feed) = format!("{} ", lock(&main.feed));
        let unsigned = fixture_keyed(FeedSource::Url(main.url.clone()), Placement::Pc, Some(keys.pk.to_base64()));
        let refused = unsigned.catalog.install_pinned_from("tube", Some("1.0.0"), &demo.url, None).await.unwrap_err();
        assert_eq!(refused.status, StatusCode::FORBIDDEN);
        assert!(unsigned.host.installed("tube").is_none());
    }

    /// The centre updated a face whose code comes from another feed, and the catalog pinned the new archive after this
    /// computer read its copy (20.11): the Турбо reads its main feed again, once, and installs the new version —
    /// before, «не проверял» until its copy was six hours old.
    #[tokio::test]
    async fn the_turbo_reads_its_catalog_again_for_a_pin_newer_than_its_copy() {
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let (main, demo) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        let app = |version: &str| {
            let manifest = json!({
                "schema": 1, "kind": "plugin", "id": "tube", "version": version, "title": "tube", "api": "^2",
                "runs": ["pc"], "permissions": [],
                "contributes": { "intents": [{ "phrases": ["скажи tube"], "handler": "say" }] }
            });
            let mut entry = arthur(version);
            (entry["id"], entry["kind"], entry["runs"]) = (json!("tube"), json!("plugin"), json!(["pc"]));
            entry["budget"] = json!({ "memoryMb": 4 });
            (entry, plugin_vgp(&manifest, "export function say() { return 'да'; }"))
        };
        let pin_demo = || {
            let demo_feed: Value = serde_json::from_str(&lock(&demo.feed)).unwrap();
            let mut feed: Value = serde_json::from_str(&lock(&main.feed)).unwrap();
            feed["recommends"] = json!([{ "id": "tube", "sha256": demo_feed["packages"][0]["sha256"] }]);
            let text = feed.to_string();
            let signature = minisign::sign(Some(&keys.pk), &keys.sk, std::io::Cursor::new(text.as_bytes()), None, None)
                .unwrap()
                .to_string();
            *lock(&main.feed) = text;
            lock(&main.files).insert("catalog.json.minisig".into(), signature.into_bytes());
        };
        demo.publish(&[app("1.0.0")]);
        pin_demo();
        let turbo = fixture_keyed(FeedSource::Url(main.url.clone()), Placement::Pc, Some(keys.pk.to_base64()));
        turbo.catalog.install_pinned_from("tube", Some("1.0.0"), &demo.url, None).await.unwrap();

        // The demo feed moves on, and the catalog pins its new archive.
        demo.publish(&[app("1.1.0")]);
        pin_demo();
        let reads = main.reads.load(Ordering::SeqCst);
        let updated = turbo.catalog.install_pinned_from("tube", Some("1.1.0"), &demo.url, None).await.unwrap();
        assert_eq!(updated.version.as_deref(), Some("1.1.0"));
        assert_eq!(main.reads.load(Ordering::SeqCst), reads + 1, "its main feed read again once");
    }

    #[tokio::test]
    async fn a_plugin_from_the_store_is_installed_switched_on_and_one_off_is_told_apart() {
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let site = site().await;
        let manifest = json!({
            "schema": 1, "kind": "plugin", "id": "clock", "version": "1.0.0", "title": "Часы", "api": "^2",
            "runs": ["pc", "station", "stationServer"], "permissions": [],
            "contributes": { "intents": [{ "phrases": ["который час на луне"], "handler": "moon" }] }
        });
        let mut entry = arthur("1.0.0");
        entry["id"] = json!("clock");
        entry["kind"] = json!("plugin");
        entry["budget"] = json!({ "memoryMb": 4 });
        site.publish(&[(entry, plugin_vgp(&manifest, "export function moon() { return 'Полночь'; }"))]);
        let feed = lock(&site.feed).clone();
        let signature = minisign::sign(Some(&keys.pk), &keys.sk, std::io::Cursor::new(feed.as_bytes()), None, None)
            .unwrap()
            .to_string();
        lock(&site.files).insert("catalog.json.minisig".into(), signature.into_bytes());
        let keyed = fixture_keyed(FeedSource::Url(site.url.clone()), Placement::Pc, Some(keys.pk.to_base64()));
        assert_eq!(keyed.catalog.view(true).await.packages[0].on, None, "not installed: neither on nor off");

        let view = keyed.catalog.install_and_switch_on("clock", None, None).await.unwrap();
        assert!(view.enabled, "{view:?}");
        assert_eq!(keyed.catalog.view(false).await.packages[0].on, Some(true));
        keyed.host.disable("clock", None).await.unwrap();
        assert_eq!(keyed.catalog.view(false).await.packages[0].on, Some(false), "off: «Включить» in the store");
    }

    #[tokio::test]
    async fn an_archive_gone_from_the_site_reads_the_catalog_again_and_takes_what_it_names_now() {
        let site = site().await;
        site.publish(&[character("arthur", "1.0.0")]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        assert_eq!(fixture.catalog.view(true).await.packages[0].version, "1.0.0");
        // The catalog moved on — 1.1.0 out, the old archive gone — while the copy here, fresh enough, names 1.0.0.
        site.publish(&[character("arthur", "1.1.0")]);
        lock(&site.files).remove("packages/arthur-1.0.0.vgp");
        let installed = fixture.catalog.install("arthur", Some("1.0.0"), false, None).await.unwrap();
        assert_eq!(installed.version.as_deref(), Some("1.1.0"), "what the feed names now");

        // Not on the site though the feed was just read again: said in words, and read again only once.
        site.publish(&[character("arthur", "1.1.0"), character("bublik", "1.0.0")]);
        fixture.catalog.view(true).await;
        lock(&site.files).remove("packages/bublik-1.0.0.vgp");
        let reads = site.reads.load(Ordering::SeqCst);
        let refused = fixture.catalog.install("bublik", None, false, None).await.unwrap_err();
        assert!(refused.message.contains("нет на сайте каталога"), "{}", refused.message);
        assert_eq!(site.reads.load(Ordering::SeqCst), reads + 1);
    }

    #[test]
    fn the_built_in_keys_are_the_release_one_and_the_reserve() {
        // A change here is a rotation, made on purpose (docs/plans/key-rotation.md, «Ключ каталога пакетов»).
        let keys = crate::utils::verify::public_keys(BUILT_IN_KEYS).expect("packages.pub reads");
        assert_eq!(keys.len(), 2, "the release key and the reserve");
        // Apart from the update keys: a leaked catalog key signs no gateway release, and the other way round.
        use base64::Engine as _;
        let updates: String = crate::utils::verify::BUILT_IN_KEY
            .lines()
            .filter_map(|line| base64::engine::general_purpose::STANDARD.decode(line.trim()).ok())
            .map(|text| String::from_utf8_lossy(&text).into_owned())
            .collect();
        assert!(updates.contains("minisign public key"), "updates.pub decodes: {updates}");
        for key in BUILT_IN_KEYS.lines().filter(|line| !line.is_empty() && !line.starts_with("untrusted comment:")) {
            assert!(!updates.contains(key.trim()), "{key} is an update key too");
        }
    }

    #[tokio::test]
    async fn a_feed_signed_by_any_key_of_the_list_is_signed_and_by_no_other() {
        let release = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let reserve = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let stranger = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let site = site().await;
        site.publish(&[(arthur("1.0.0"), vgp(&character_manifest("arthur", "1.0.0")))]);
        let feed = lock(&site.feed).clone();
        // packages.pub's form: minisign's .pub files one after another, each with its comment line.
        let list = format!("{}\n{}\n", release.pk.to_box().unwrap(), reserve.pk.to_box().unwrap());
        let view_signed_by = |signer: &minisign::KeyPair, keys: &str| {
            let signature = minisign::sign(Some(&signer.pk), &signer.sk, feed.as_bytes(), None, None).unwrap();
            lock(&site.files).insert("catalog.json.minisig".into(), signature.to_string().into_bytes());
            let fixture = fixture_keyed(FeedSource::Url(site.url.clone()), Placement::Pc, Some(keys.to_string()));
            async move { fixture.catalog.view(true).await }
        };

        let by_release = view_signed_by(&release, &list).await;
        assert!(by_release.keyed && by_release.signed, "{by_release:?}");
        let by_reserve = view_signed_by(&reserve, &list).await;
        assert!(by_reserve.signed, "the reserve signs without a gateway release: {by_reserve:?}");
        let by_stranger = view_signed_by(&stranger, &list).await;
        assert!(by_stranger.keyed && !by_stranger.signed, "{by_stranger:?}");
        assert_eq!(
            by_stranger.problem.as_deref(),
            Some("Подпись каталога не сошлась: приложения из него не ставятся.")
        );
        // PACKAGES_PUBKEY's bare lines do as well; a line that does not read leaves no key at all.
        let bare = format!("{}\n{}", release.pk.to_base64(), reserve.pk.to_base64());
        assert!(view_signed_by(&reserve, &bare).await.signed);
        let broken = view_signed_by(&release, &format!("{list}nonsense\n")).await;
        assert!(!broken.keyed && !broken.signed, "{broken:?}");
    }

    #[test]
    fn shows_a_plugin_that_does_not_fit_the_stations_memory_as_not_going_here() {
        let base = url::Url::parse("https://catalog.example/catalog.json").unwrap();
        let mut entry = arthur("1.0.0");
        entry["kind"] = json!("plugin");
        entry["budget"] = json!({ "memoryMb": 30 });
        entry["url"] = json!("packages/a.vgp");
        entry["sha256"] = json!("0".repeat(64));
        entry["size"] = json!(10);
        let feed = parse_feed(&json!({ "format": 1, "packages": [entry] }).to_string(), &base).unwrap();
        let entry = &feed.packages[0];
        let (state, why) = entry_state(entry, None, Placement::Station, true, Some(20));
        assert_eq!(state, EntryState::Incompatible);
        assert!(why.unwrap().contains("нужно 30 МБ, свободно 20"));
        assert_eq!(entry_state(entry, None, Placement::Pc, true, Some(20)).0, EntryState::Available);
    }

    #[tokio::test]
    async fn reads_the_catalog_and_its_archives_through_the_computer_when_the_station_has_no_internet() {
        struct Computer(String);
        impl crate::plugins::controller::HomeLink for Computer {
            fn up(&self) -> Option<(String, String)> {
                Some((self.0.clone(), "pair-key".into()))
            }
        }
        let site = site().await;
        site.publish(&[(arthur("1.0.0"), vgp(&character_manifest("arthur", "1.0.0")))]);
        let feed = lock(&site.feed).clone();
        let archive = lock(&site.files).get("packages/arthur-1.0.0.vgp").cloned().unwrap();
        // The computer: its copy of the feed, and the archive from the catalog's own origin.
        let catalog_url = site.url.clone();
        let computer = Router::new()
            .route(
                "/home/v1/catalog",
                get(move || {
                    let (url, feed) = (catalog_url.clone(), feed.clone());
                    async move { axum::Json(json!({ "url": url, "feed": feed, "signature": null })) }
                }),
            )
            .route(
                "/home/v1/catalog/file",
                get(move || {
                    let archive = archive.clone();
                    async move { archive }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let home = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, computer).await.unwrap() });
        // The station: the catalog's site is out of its reach.
        let fixture = fixture_with(
            FeedSource::Url(site.url.clone()),
            Placement::StationServer,
            None,
            Some(Arc::new(Computer(home))),
        );
        site.down.store(true, Ordering::SeqCst);
        let view = fixture.catalog.view(true).await;
        assert_eq!(view.packages.len(), 1, "{view:?}");
        assert!(!view.offline);
        // The archive too goes the computer's way; its hash is checked here against the feed.
        *lock(&site.files) = BTreeMap::new();
        let installed = fixture.catalog.install("arthur", None, false, None).await.unwrap();
        assert_eq!(installed.version.as_deref(), Some("1.0.0"));
    }

    /// A station without internet of its own (20.11): the copy through the computer is as old as the computer says —
    /// not «read just now», which hid an update for hours — «Проверить сейчас» asks the computer to read its feed first
    /// (`fresh`), and an old copy is not asked for again at every look.
    #[tokio::test]
    async fn a_copy_through_the_computer_keeps_its_age_and_a_check_now_asks_the_computer_to_read_again() {
        struct Computer(String);
        impl crate::plugins::controller::HomeLink for Computer {
            fn up(&self) -> Option<(String, String)> {
                Some((self.0.clone(), "pair-key".into()))
            }
        }
        let site = site().await;
        site.publish(&[(arthur("1.0.0"), vgp(&character_manifest("arthur", "1.0.0")))]);
        let feed = lock(&site.feed).clone();
        let read_at =
            (chrono::Utc::now() - chrono::Duration::hours(7)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let asked: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
        let (catalog_url, answer_at, noted) = (site.url.clone(), read_at.clone(), asked.clone());
        let computer = Router::new().route(
            "/home/v1/catalog",
            get(move |axum::extract::Query(query): axum::extract::Query<std::collections::HashMap<String, String>>| {
                lock(&noted).push(query.get("fresh").cloned());
                let (url, feed, at) = (catalog_url.clone(), feed.clone(), answer_at.clone());
                async move { axum::Json(json!({ "url": url, "feed": feed, "signature": null, "fetchedAt": at })) }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let home = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, computer).await.unwrap() });
        let fixture = fixture_with(
            FeedSource::Url(site.url.clone()),
            Placement::StationServer,
            None,
            Some(Arc::new(Computer(home))),
        );
        site.down.store(true, Ordering::SeqCst);

        let view = fixture.catalog.view(true).await;
        assert_eq!(view.packages.len(), 1, "{view:?}");
        assert_eq!(lock(&asked).clone(), [Some("1".to_string())], "«check now»: the computer reads its feed first");
        assert_eq!(view.fetched_at.as_deref(), Some(read_at.as_str()), "the copy as old as the computer read it");
        // Seven hours old: older than six, yet not asked for again at every look — the computer just said it is all
        // it has.
        fixture.catalog.view(false).await;
        assert_eq!(lock(&asked).len(), 1);
    }

    /// The Турбо is asked for a face's version its copy of the feed does not name yet — the centre read the feed since
    /// (20.11): it reads the feed again, once, and installs that version. Before, «В каталоге нет …» until its copy was
    /// six hours old. A version the feed does not have even now: «нет», read again only once.
    #[tokio::test]
    async fn a_version_newer_than_the_copy_reads_the_catalog_again_once() {
        let site = site().await;
        site.publish(&[character("arthur", "1.0.0")]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        assert_eq!(fixture.catalog.view(true).await.packages[0].version, "1.0.0");
        site.publish(&[character("arthur", "1.0.0"), character("arthur", "1.1.0")]);
        let reads = site.reads.load(Ordering::SeqCst);
        let installed = fixture.catalog.install("arthur", Some("1.1.0"), false, None).await.unwrap();
        assert_eq!(installed.version.as_deref(), Some("1.1.0"));
        assert_eq!(site.reads.load(Ordering::SeqCst), reads + 1, "read again once");

        let reads = site.reads.load(Ordering::SeqCst);
        let missing = fixture.catalog.install("arthur", Some("9.9.9"), true, None).await.unwrap_err();
        assert_eq!(missing.status, StatusCode::NOT_FOUND, "{}", missing.message);
        assert_eq!(site.reads.load(Ordering::SeqCst), reads + 1, "and only once");
    }

    #[test]
    fn reads_the_extra_feeds_the_main_one_names_by_their_rules() {
        let base = url::Url::parse("https://packages.duowave.app/catalog.json").unwrap();
        let feeds = json!([
            { "url": "https://store.duowave.app/catalog.json", "publisher": "duowave", "title": "DuoWave Store",
              "verified": true },
            { "url": "http://partner.example/catalog.json", "publisher": "partner" },
            { "url": "https://partner.example/catalog.json", "publisher": "Partner" },
            { "url": "https://partner.example/catalog.json", "publisher": "partner", "title": "П".repeat(60) },
            { "url": "https://store.duowave.app/catalog.json", "publisher": "again" },
            { "url": "https://packages.duowave.app/catalog.json", "publisher": "itself" },
            { "url": "https://a.example/catalog.json", "publisher": "a" },
            { "url": "http://127.0.0.1:8080/catalog.json", "publisher": "local" },
            { "url": "https://b.example/catalog.json", "publisher": "b" }
        ]);
        let feed = parse_feed(&json!({ "format": 1, "packages": [], "feeds": feeds }).to_string(), &base).unwrap();
        let urls: Vec<&str> = feed.feeds.iter().map(|extra| extra.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://store.duowave.app/catalog.json",
                "https://partner.example/catalog.json",
                "https://a.example/catalog.json",
                "http://127.0.0.1:8080/catalog.json"
            ]
        );
        let store = &feed.feeds[0];
        assert_eq!(
            (store.publisher.as_str(), store.title.as_str(), store.verified),
            ("duowave", "DuoWave Store", true)
        );
        assert_eq!((feed.feeds[1].title.chars().count(), feed.feeds[1].verified), (MAX_FEED_TITLE, false));
        assert_eq!(feed.feeds[2].title, "a", "without a title — its publisher");
        // HTTP elsewhere, a publisher that is no id, the store twice, the main itself, a fifth feed.
        assert_eq!(feed.skipped.len(), 5, "{:?}", feed.skipped);
        assert!(feed.skipped.iter().any(|why| why.contains("только по HTTPS")));
        assert!(feed.skipped.iter().any(|why| why.contains("больше 4 лент")));
        let odd = parse_feed(&json!({ "format": 1, "packages": [], "feeds": {} }).to_string(), &base).unwrap();
        assert_eq!(odd.skipped, ["feeds: список лент"]);
        let older = parse_feed(&json!({ "format": 1, "packages": [] }).to_string(), &base).unwrap();
        assert!(older.feeds.is_empty() && older.skipped.is_empty());
        // Each address its own folder, never one a package's version could take.
        let folder = feed_folder(&store.url);
        assert!(folder.starts_with("store.duowave.app-") && semver::Version::parse(&folder).is_err());
        let path = |path: &str| url::Url::parse(&format!("https://store.duowave.app/{path}")).unwrap();
        assert_ne!(feed_folder(&path("a/catalog.json")), feed_folder(&path("b/catalog.json")));
        // A package's own publisher, when it is an id.
        let mut value = arthur("1.0.0");
        value["url"] = json!("a.vgp");
        value["sha256"] = json!("a".repeat(64));
        value["size"] = json!(10);
        value["publisher"] = json!("duowave");
        assert_eq!(entry(&value, &base).unwrap().publisher.as_deref(), Some("duowave"));
        value["publisher"] = json!("Duo Wave");
        assert_eq!(entry(&value, &base).unwrap().publisher, None);
    }

    /// A connection card (docs/plans/connections.md, §1), kind `connection`, its body as given.
    fn connection_card(id: &str, title: &str, connection: Value) -> (Value, Vec<u8>) {
        let entry = json!({
            "id": id, "kind": "connection", "version": "1.0.0", "title": title, "description": "Задачи и проекты",
            "api": "^2", "languages": ["ru", "en"], "locales": { "en": { "title": title, "description": "Tasks" } },
            "connection": connection
        });
        (entry, b"card".to_vec())
    }

    #[test]
    fn a_connection_comes_with_its_card_and_a_set_with_its_list_or_not_at_all() {
        let base = url::Url::parse("https://duowave.app/catalog.json").unwrap();
        let (mut value, _) = connection_card("p-0123456789ab", "Linear", json!({ "transport": "http" }));
        value["url"] = json!("a.vgp");
        value["sha256"] = json!("a".repeat(64));
        value["size"] = json!(10);
        let card = entry(&value, &base).unwrap();
        assert_eq!((card.kind, card.connection), (PackageKind::Connection, Some(json!({ "transport": "http" }))));
        assert!(card.kind.is_data() && card.kind.not_a_plugin().is_some());
        value["connection"] = json!("https://mcp.linear.app/mcp");
        assert!(entry(&value, &base).is_err(), "a card is an object");
        value["kind"] = json!("set");
        value["set"] = json!({ "skills": ["call-prep"] });
        assert_eq!(entry(&value, &base).unwrap().set, Some(json!({ "skills": ["call-prep"] })));
        value["set"] = Value::Null;
        assert!(entry(&value, &base).is_err(), "no list");
        assert_eq!(PackageKind::parse("connection"), Some(PackageKind::Connection));
        assert_eq!(PackageKind::parse("set"), Some(PackageKind::Set));
    }

    #[tokio::test]
    async fn reads_the_connection_cards_in_place_leaves_out_what_a_store_may_not_bring_and_installs_none() {
        let (main, store) = (site().await, site().await);
        let linear =
            json!({ "transport": "http", "url": "https://mcp.linear.app/mcp", "auth": "oauth", "category": "tasks" });
        let mut hidden = connection_card("p-222222222222", "Hidden", linear.clone());
        hidden.0["unlisted"] = json!(true);
        let mut newer = connection_card("p-333333333333", "Later", linear.clone());
        newer.0["minGateway"] = json!("99.0.0");
        main.publish(&[connection_card("p-0123456789ab", "Linear", linear), hidden, newer]);
        // A store's card naming DuoWave's own app at a service is left out; its plain one is read.
        let crm = json!({ "transport": "http", "url": "https://crm.firm.example/mcp", "auth": "oauth" });
        let mut posing = crm.clone();
        posing["client"] = json!({ "id": "duowave-crm" });
        store.publish(&[
            connection_card("p-ba9876543210", "Posing", posing),
            connection_card("p-111111111111", "CRM", crm),
        ]);
        main.name_feeds(json!([{ "url": store.url, "publisher": "firm", "title": "Firm" }]));
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        catalog.view(false).await;

        let cards = catalog.connection_cards();
        let read: Vec<(&str, &str)> = cards.iter().map(|card| (card.id.as_str(), card.source.name())).collect();
        assert_eq!(read, [("p-0123456789ab", "catalog"), ("p-111111111111", "extra")]);
        assert_eq!(cards[0].body.url.as_deref(), Some("https://mcp.linear.app/mcp"));
        assert!(!cards[0].source.by_duowave(), "an unsigned main feed is not DuoWave's word");
        assert_eq!(cards[0].locales.get("en").and_then(|texts| texts.description.as_deref()), Some("Tasks"));
        fixture.settings.set(&PACKAGES_SHOW_HIDDEN, &true, None).unwrap();
        assert!(catalog.connection_cards().iter().any(|card| card.id == "p-222222222222"), "shown when asked");

        let refused = catalog.install("p-0123456789ab", None, false, None).await.unwrap_err();
        assert!(refused.message.contains("«Подключить»"), "{}", refused.message);
        assert_eq!(lock(&main.asked).get("packages/p-0123456789ab-1.0.0.vgp"), None, "nothing downloaded");
    }

    /// A card that needs a newer DuoWave is named with the version, even when this hub cannot read how it connects; it
    /// is never among the cards the hub adds. A hidden one waits for «Показывать скрытые пакеты».
    #[tokio::test]
    async fn names_the_cards_for_a_newer_duowave_apart_whether_or_not_they_read() {
        let (main, store) = (site().await, site().await);
        let plain = json!({ "transport": "http", "url": "https://mcp.linear.app/mcp", "auth": "oauth" });
        let newer = |id: &str, title: &str, connection: Value| {
            let mut card = connection_card(id, title, connection);
            card.0["minGateway"] = json!("99.0.0");
            card
        };
        // What a later DuoWave may bring: a field of another shape, an address with a word this one does not know.
        let unread = json!({ "transport": "http", "url": "{TENANT}/mcp", "auth": { "kind": "passkey" }, "brand": "n8n",
            "category": "code", "icon": { "path": "M0 0h24v24H0z" }, "replaces": "n8n" });
        let mut hidden = newer("p-222222222222", "Hidden", plain.clone());
        hidden.0["unlisted"] = json!(true);
        main.publish(&[
            connection_card("p-0123456789ab", "Linear", plain.clone()),
            newer("p-333333333333", "n8n", unread.clone()),
            hidden,
        ]);
        // Another's feed: a card by address is named, a program is not, no DuoWave would start it.
        let program = json!({ "transport": "stdio", "command": "npx", "args": ["-y", "crm"] });
        store.publish(&[newer("p-444444444444", "CRM", plain), newer("p-555555555555", "Program", program)]);
        main.name_feeds(json!([{ "url": store.url, "publisher": "firm", "title": "Firm" }]));
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        catalog.view(false).await;

        let value = json!({ "id": "p-333333333333", "version": "1.0.0", "title": "n8n", "connection": unread });
        assert!(Card::read(&value, Source::Main { signed: true }).is_err(), "this hub cannot read how it connects");
        let later: Vec<Value> = catalog.later_cards().iter().map(Later::view).collect();
        let ids: Vec<&str> = later.iter().filter_map(|card| card["id"].as_str()).collect();
        assert_eq!(ids, ["p-333333333333", "p-444444444444"]);
        let n8n = &later[0];
        assert_eq!((&n8n["title"], &n8n["needsGateway"]), (&json!("n8n"), &json!("99.0.0")));
        assert_eq!((&n8n["description"], &n8n["source"]), (&json!("Задачи и проекты"), &json!("catalog")));
        assert_eq!((&n8n["brand"], &n8n["category"]), (&json!("n8n"), &json!("code")));
        assert_eq!(n8n["icon"]["path"], json!("M0 0h24v24H0z"));
        let known: Vec<String> = catalog.connection_cards().into_iter().map(|card| card.id).collect();
        assert_eq!(known, ["p-0123456789ab"], "the hub adds none of them");

        fixture.settings.set(&PACKAGES_SHOW_HIDDEN, &true, None).unwrap();
        assert!(catalog.later_cards().iter().any(|card| card.is("p-222222222222")), "shown when asked");
        catalog.set_enabled(false, None).unwrap();
        assert!(catalog.later_cards().is_empty(), "the catalog is off");
    }

    #[tokio::test]
    async fn shows_the_extra_feeds_packages_after_the_main_ones_each_from_its_own_site() {
        let (main, store) = (site().await, site().await);
        let (mut butler, archive) = character("arthur", "1.2.0");
        butler["publisher"] = json!("duowave");
        main.publish(&[(butler, archive)]);
        let (mut bublik, archive) = character("bublik", "1.0.0");
        bublik["publisher"] = json!("impostor");
        store.publish(&[(bublik, archive), character("arthur", "9.0.0")]);
        // A package of the store whose archive is on the main site: only files of its own feed's origin.
        let mut stray = arthur("1.0.0");
        stray["id"] = json!("stray");
        stray["url"] = json!(format!("{}/packages/arthur-1.2.0.vgp", main.origin()));
        stray["sha256"] = json!("a".repeat(64));
        stray["size"] = json!(10);
        store.add(stray);
        let declared = json!({ "url": store.url, "publisher": "duowave", "title": "DuoWave Store" });
        main.name_feeds(json!([declared]));
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;

        let view = catalog.view(false).await;
        assert_eq!(ids(&view), ["arthur", "bublik"], "the main's first; its id is not the store's; no stray");
        let (arthur, bublik) = (&view.packages[0], &view.packages[1]);
        assert_eq!(
            (arthur.version.as_str(), arthur.publisher.as_deref(), arthur.source.as_deref()),
            ("1.2.0", Some("duowave"), None)
        );
        assert_eq!((bublik.publisher.as_deref(), bublik.source.as_deref()), (Some("duowave"), Some("DuoWave Store")));
        assert!(arthur.verified && !bublik.verified, "the store's `verified` stands only when the main allows it");
        assert_eq!(bublik.preview.image.as_deref(), Some("/api/v1/packages/catalog/bublik/preview/image?v=1.0.0"));
        let (image, _) = catalog.preview("bublik", "image").await.unwrap();
        assert!(image.starts_with(catalog.extra_dir(&store.address())), "{}", image.display());
        let feed = &view.feeds[0];
        assert_eq!(
            (feed.url.as_str(), feed.title.as_str(), feed.publisher.as_str()),
            (store.url.as_str(), "DuoWave Store", "duowave")
        );
        assert_eq!((feed.count, feed.offline, feed.problem.as_deref()), (1, false, None));
        assert!(feed.fetched_at.is_some());
        assert_eq!(catalog.install("stray", None, false, None).await.unwrap_err().status, StatusCode::NOT_FOUND);

        // Installed from its own site, and not vouched for.
        let installed = catalog.install("bublik", None, false, None).await.unwrap();
        assert_eq!((installed.source.as_str(), installed.verified), ("catalog", false));
        assert_eq!(catalog.kind_of("bublik").await, Some(PackageKind::Character));
        catalog.remove("bublik", None).await.unwrap();
        // The main allows its `verified`: so it is, and vouched for.
        let mut declared = declared;
        declared["verified"] = json!(true);
        main.name_feeds(json!([declared]));
        let view = catalog.view(true).await;
        assert!(view.packages[1].verified);
        let installed = catalog.install("bublik", None, false, None).await.unwrap();
        assert!(installed.verified);
        assert_eq!(catalog.view(false).await.packages[1].state, EntryState::Installed);
    }

    #[tokio::test]
    async fn never_installs_code_from_an_extra_feed_even_beside_a_signed_main_one() {
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let (main, store) = (site().await, site().await);
        let plugin = |id: &str, phrase: &str| {
            let manifest = json!({
                "schema": 1, "kind": "plugin", "id": id, "version": "1.0.0", "title": "Часы", "api": "^2",
                "runs": ["pc", "station", "stationServer"], "permissions": [],
                "contributes": { "intents": [{ "phrases": [phrase], "handler": "say" }] }
            });
            let mut entry = arthur("1.0.0");
            entry["id"] = json!(id);
            entry["kind"] = json!("plugin");
            (entry, plugin_vgp(&manifest, "export function say() { return 'Полночь'; }"))
        };
        main.publish(&[plugin("clock", "который час на луне")]);
        store.publish(&[plugin("moon", "какая сейчас луна")]);
        // The store vouched for, and the main feed signed: still no code from the store.
        main.name_feeds(json!([{ "url": store.url, "publisher": "duowave", "verified": true }]));
        let text = lock(&main.feed).clone();
        let signature = minisign::sign(Some(&keys.pk), &keys.sk, std::io::Cursor::new(text.as_bytes()), None, None);
        lock(&main.files).insert("catalog.json.minisig".into(), signature.unwrap().to_string().into_bytes());
        let keyed = fixture_keyed(FeedSource::Url(main.url.clone()), Placement::Pc, Some(keys.pk.to_base64()));

        let view = keyed.catalog.view(false).await;
        assert!(view.signed, "{view:?}");
        assert_eq!(view.packages[0].state, EntryState::Available);
        let moon = &view.packages[1];
        assert_eq!((moon.id.as_str(), moon.state), ("moon", EntryState::NeedsSignature));
        let why = moon.reason.clone().unwrap();
        assert!(why.contains("из ленты «duowave»"), "without a title — its publisher: {why}");
        let refused = keyed.catalog.install("moon", None, false, None).await.unwrap_err();
        assert_eq!((refused.status, refused.message), (StatusCode::CONFLICT, why));
        assert!(!keyed.root.join("moon").exists());
        let installed = keyed.catalog.install("clock", None, false, None).await.unwrap();
        assert!(installed.verified, "code from the signed main feed");
    }

    #[tokio::test]
    async fn an_extra_feed_that_fails_leaves_the_others_and_one_no_longer_named_goes_with_its_copy() {
        let (main, store, partner) = (site().await, site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        store.publish(&[character("bublik", "1.0.0")]);
        partner.publish(&[character("palych", "1.0.0")]);
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let named = |feeds: &[(&str, &str)]| {
            let feeds: Vec<Value> = feeds
                .iter()
                .map(|(url, title)| json!({ "url": url, "publisher": "someone", "title": title }))
                .collect();
            main.name_feeds(json!(feeds));
        };
        let nowhere = format!("http://127.0.0.1:{closed}/catalog.json");
        named(&[
            (store.url.as_str(), "DuoWave Store"),
            (nowhere.as_str(), "Nowhere"),
            (partner.url.as_str(), "Partner"),
        ]);
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;

        let view = catalog.view(false).await;
        assert_eq!(ids(&view), ["arthur", "bublik", "palych"]);
        assert!(!view.offline && view.problem.is_none(), "the main feed stands: {view:?}");
        let nowhere = &view.feeds[1];
        assert!(nowhere.offline && nowhere.count == 0 && nowhere.fetched_at.is_none(), "{nowhere:?}");
        assert!(nowhere.problem.as_deref().unwrap().starts_with("Лента «Nowhere» недоступна"));
        // Not read again at every look: with the main feed, in six hours or when asked.
        let reads = main.reads.load(Ordering::SeqCst);
        catalog.view(false).await;
        assert_eq!(main.reads.load(Ordering::SeqCst), reads);

        // The store fails now: its copy before stays, the others as they were.
        store.down.store(true, Ordering::SeqCst);
        let view = catalog.view(true).await;
        assert_eq!(ids(&view), ["arthur", "bublik", "palych"]);
        let failed = &view.feeds[0];
        assert_eq!(failed.problem.as_deref(), Some("Лента «DuoWave Store» ответила HTTP 503 Service Unavailable"));
        assert!(!failed.offline && failed.count == 1);
        assert!(view.feeds[2].problem.is_none() && view.feeds[2].count == 1);
        assert!(view.problem.is_none());

        // The main names the store no more: it goes, its copy too. The partner, down meanwhile, keeps its copy and
        // previews — a new copy of the main feed clears only its own folders.
        let gone = catalog.extra_dir(&store.address());
        assert!(gone.join("catalog.json").is_file() && gone.join("bublik/1.0.0").is_dir());
        named(&[(partner.url.as_str(), "Partner")]);
        partner.down.store(true, Ordering::SeqCst);
        let view = catalog.view(true).await;
        assert_eq!(ids(&view), ["arthur", "palych"]);
        assert_eq!(view.feeds.len(), 1);
        assert!(view.feeds[0].problem.as_deref().unwrap().starts_with("Лента «Partner» ответила HTTP 503"));
        assert!(!gone.exists(), "{}", gone.display());
        let kept = catalog.extra_dir(&partner.address());
        assert!(kept.join("catalog.json").is_file() && kept.join("palych/1.0.0/image.webp").is_file());
        assert!(catalog.dir.join("arthur/1.0.0/image.webp").is_file(), "the main feed's previews stay");
        partner.down.store(false, Ordering::SeqCst);
        // The owner's switch covers every feed.
        catalog.set_enabled(false, None).unwrap();
        let before = partner.reads.load(Ordering::SeqCst);
        assert_eq!(ids(&catalog.view(true).await), ["arthur", "palych"], "the copies still shown");
        assert_eq!(partner.reads.load(Ordering::SeqCst), before);
    }

    /// A character whose voice is of no known origin, with its archive.
    fn unknown_voice_character(id: &str, version: &str) -> (Value, Vec<u8>) {
        let mut manifest = character_manifest(id, version);
        manifest["contributes"]["characters"][0]["voiceOrigin"] = json!("unknown");
        let mut entry = arthur(version);
        entry["id"] = json!(id);
        (entry, vgp(&manifest))
    }

    /// The changes told on the bus so far.
    fn changes(events: &mut tokio::sync::broadcast::Receiver<Arc<GatewayEvent>>) -> Vec<String> {
        let mut seen = Vec::new();
        while let Ok(event) = events.try_recv() {
            if let GatewayEvent::PackagesChanged { package_id: id, change, .. } = event.as_ref() {
                seen.push(format!("{id} {change}"));
            }
        }
        seen
    }

    #[test]
    fn a_package_to_hide_needs_its_id_alone() {
        let base = url::Url::parse("https://demo.example/catalog.json").unwrap();
        let text = json!({ "format": 1, "packages": [
            { "id": "jarvis-demo", "hidden": true },
            { "hidden": true },
            { "id": "palych", "hidden": false }
        ]})
        .to_string();
        let feed = parse_feed(&text, &base).unwrap();
        assert_eq!(feed.hidden.iter().collect::<Vec<_>>(), ["jarvis-demo"]);
        assert!(feed.packages.is_empty());
        assert_eq!(feed.skipped.len(), 2, "no id, and an ordinary package without its archive: {:?}", feed.skipped);
        assert!(feed.skipped[0].starts_with("hidden: нет id"));
        // An own source: its host is its title and, in letters an id takes, its publisher; never vouched for.
        let own = own_feed(&url::Url::parse("https://Demo.Duowave.dev/d/x7/catalog.json").unwrap());
        assert_eq!(
            (own.title.as_str(), own.publisher.as_str(), own.verified, own.own),
            ("demo.duowave.dev", "demo-duowave-dev", false, true)
        );
        let local = own_feed(&url::Url::parse("http://127.0.0.1:8781/catalog.json").unwrap());
        assert_eq!((local.title.as_str(), local.publisher.as_str()), ("127.0.0.1:8781", "own"));
    }

    /// The main feed recommends a package of an own source the admin added (`recommends`, docs/plans/magicplace.md):
    /// the panel sees it recommended and checked, the install notes it vouched for — that very archive; a new archive
    /// under the same id loses both until the catalog looks at it again.
    #[tokio::test]
    async fn the_main_feed_recommends_an_own_sources_package_by_its_archives_hash() {
        let (main, own) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        own.publish(&[character("jarvis", "1.0.0"), character("friday", "1.0.0")]);
        let looked_at = {
            let feed: Value = serde_json::from_str(&lock(&own.feed)).unwrap();
            feed["packages"][0]["sha256"].as_str().unwrap().to_string()
        };
        {
            let mut feed: Value = serde_json::from_str(&lock(&main.feed)).unwrap();
            feed["recommends"] = json!([{ "feed": own.url, "id": "jarvis", "sha256": looked_at }]);
            *lock(&main.feed) = feed.to_string();
        }
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        let view = catalog.add_source(&own.url, None).await.unwrap();
        let of = |view: &CatalogView, id: &str| view.packages.iter().find(|entry| entry.id == id).cloned().unwrap();
        let jarvis = of(&view, "jarvis");
        assert!(jarvis.recommended && jarvis.verified && jarvis.own, "{jarvis:?}");
        let friday = of(&view, "friday");
        assert!(!friday.recommended && !friday.verified, "{friday:?}");
        let installed = catalog.install("jarvis", None, false, None).await.unwrap();
        assert!(installed.verified, "vouched for: we looked at this very archive");

        // A new archive under the same id is not what we looked at.
        own.publish(&[character("jarvis", "1.1.0"), character("friday", "1.0.0")]);
        let jarvis = of(&catalog.view(true).await, "jarvis");
        assert!(!jarvis.recommended && !jarvis.verified, "{jarvis:?}");
    }

    /// A character's catchphrases come from the feed its package was installed from, as its copy here has them now:
    /// that feed changes or drops them without a new version; another feed's phrases for the package are not its.
    #[tokio::test]
    async fn a_characters_catchphrases_come_from_the_feed_it_was_installed_from_as_it_has_them_now() {
        use crate::characters::catchphrases::PhraseAt;
        let (main, own) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        own.publish(&[character("jarvis", "1.0.0")]);
        let with_phrases = |site: &Site, phrases: Value| {
            let mut feed: Value = serde_json::from_str(&lock(&site.feed)).unwrap();
            feed["phrases"] = phrases;
            *lock(&site.feed) = feed.to_string();
        };
        with_phrases(&own, json!({ "jarvis": { "jarvis": { "every": 2, "lines": ["Как пожелаете, сэр."] } } }));
        with_phrases(
            &main,
            json!({
                "jarvis": { "jarvis": { "lines": ["Чужая фраза."] } },
                "arthur": { "arthur": { "lines": [{ "text": "Слушаю.", "at": "start" }] } }
            }),
        );
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        catalog.add_source(&own.url, None).await.unwrap();
        assert_eq!(catalog.catchphrases("jarvis", "jarvis"), None, "not installed");
        catalog.install("jarvis", None, false, None).await.unwrap();
        catalog.install("arthur", None, false, None).await.unwrap();
        let jarvis = catalog.catchphrases("jarvis", "jarvis").unwrap();
        assert_eq!(
            (jarvis.every, jarvis.lines),
            (2, vec![("Как пожелаете, сэр.".to_string(), PhraseAt::End)]),
            "its own source's, not the main feed's"
        );
        assert_eq!(catalog.catchphrases("arthur", "arthur").unwrap().lines, [("Слушаю.".to_string(), PhraseAt::Start)]);
        assert_eq!(catalog.catchphrases("jarvis", "friday"), None);

        // The feed drops them: gone once it is read again, the package's version the same.
        with_phrases(&own, json!({}));
        catalog.view(true).await;
        assert_eq!(catalog.catchphrases("jarvis", "jarvis"), None);
    }

    /// Item 44: an own source's character shows its face and its phrases — the view names them and the route
    /// serves them, at once after the source is added and on a later read.
    #[tokio::test]
    async fn an_own_sources_previews_are_listed_and_served() {
        let (main, own) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        own.publish(&[unknown_voice_character("jarvis-demo", "1.0.0")]);
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        catalog.view(false).await;
        let view = catalog.add_source(&own.url, None).await.unwrap();
        let demo = view.packages.iter().find(|entry| entry.id == "jarvis-demo").unwrap();
        assert_eq!(demo.preview.image.as_deref(), Some("/api/v1/packages/catalog/jarvis-demo/preview/image?v=1.0.0"));
        assert_eq!(demo.preview.samples.len(), 1);
        catalog.preview("jarvis-demo", "image").await.expect("its face");
        catalog.preview("jarvis-demo", "1").await.expect("its phrase");
        let again = catalog.view(true).await;
        assert!(again.packages.iter().any(|entry| entry.id == "jarvis-demo" && entry.preview.image.is_some()));
        catalog.preview("jarvis-demo", "image").await.expect("its face on a later read");
    }

    #[tokio::test]
    async fn the_demo_feed_joins_the_own_sources_once_and_a_removed_one_stays_removed() {
        let main = site().await;
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        let demo = "https://demo.example/catalog.json";
        catalog.seed_demo(None);
        catalog.seed_demo(Some("  "));
        assert!(catalog.sources().is_empty(), "a build without the secret puts nothing");

        catalog.seed_demo(Some(demo));
        assert_eq!(catalog.sources().iter().map(|source| source.url.as_str()).collect::<Vec<_>>(), [demo]);
        catalog.seed_demo(Some(demo));
        assert_eq!(catalog.sources().len(), 1, "once");

        catalog.remove_source(demo, None).await.unwrap();
        catalog.seed_demo(Some(demo));
        assert!(catalog.sources().is_empty(), "removed — not put again");
    }

    #[tokio::test]
    async fn an_own_source_added_by_its_link_brings_characters_never_code_and_never_an_id_taken() {
        let (main, own) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0"), unknown_voice_character("vague", "1.0.0")]);
        let plugin = {
            let manifest = json!({
                "schema": 1, "kind": "plugin", "id": "moon", "version": "1.0.0", "title": "Луна", "api": "^2",
                "runs": ["pc", "station", "stationServer"], "permissions": [],
                "contributes": { "intents": [{ "phrases": ["какая луна"], "handler": "say" }] }
            });
            let mut entry = arthur("1.0.0");
            entry["id"] = json!("moon");
            entry["kind"] = json!("plugin");
            (entry, plugin_vgp(&manifest, "export function say() { return 'Полная'; }"))
        };
        own.publish(&[unknown_voice_character("jarvis-demo", "1.0.0"), character("arthur", "9.0.0"), plugin]);
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        assert_eq!(ids(&catalog.view(false).await), ["arthur", "vague"]);

        // A link that is no feed is not kept.
        let nowhere = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let refused = catalog.add_source(&format!("http://127.0.0.1:{nowhere}/catalog.json"), None).await.unwrap_err();
        assert_eq!(refused.status, StatusCode::BAD_GATEWAY);
        assert!(refused.message.starts_with("Источник не добавлен"), "{}", refused.message);
        assert!(catalog.sources().is_empty());
        assert_eq!(catalog.add_source(&main.url, None).await.unwrap_err().status, StatusCode::CONFLICT);
        assert_eq!(catalog.add_source("ftp://x/catalog.json", None).await.unwrap_err().status, StatusCode::BAD_REQUEST);

        let view = catalog.add_source(&own.url, None).await.unwrap();
        assert_eq!(
            ids(&view),
            ["arthur", "vague", "jarvis-demo", "moon"],
            "the own source's after; its arthur is not taken"
        );
        let demo = &view.packages[2];
        assert!(demo.own && !demo.verified, "{demo:?}");
        assert_eq!(demo.source.as_deref(), Some(own_feed(&own.address()).title.as_str()));
        assert_eq!(view.packages[3].state, EntryState::NeedsSignature, "never code from an own source");
        let listed = view.feeds.last().unwrap();
        assert!(listed.own && !listed.closed && listed.count == 2, "{listed:?}");
        assert_eq!(catalog.add_source(&own.url, None).await.unwrap_err().status, StatusCode::CONFLICT, "once");
        assert!(catalog.dir.join(SOURCES_FILE).is_file());

        // A voice of no known origin: from the own source, yes; from the catalog, no.
        let installed = catalog.install("jarvis-demo", None, false, None).await.unwrap();
        assert_eq!((installed.source.as_str(), installed.verified), ("catalog", false));
        let noted = registry::choices(&catalog.db)["jarvis-demo"].clone();
        assert_eq!(noted.feed.as_deref(), Some(own.url.as_str()));
        let vague = catalog.install("vague", None, false, None).await.unwrap_err();
        assert_eq!(vague.status, StatusCode::BAD_REQUEST);
        assert!(vague.message.contains("voiceOrigin unknown"), "{}", vague.message);
        assert!(fixture.host.installed("vague").is_none() && !fixture.root.join("vague/1.0.0").exists());
        catalog.install("arthur", None, false, None).await.unwrap();
        assert_eq!(registry::choices(&catalog.db)["arthur"].feed.as_deref(), Some(main.url.as_str()));

        // Up to four.
        let mut sources = catalog.sources();
        for n in 0..3 {
            sources.push(OwnSource { url: format!("https://feed{n}.example/catalog.json"), added_at: now_iso() });
        }
        catalog.write_sources(&sources).unwrap();
        let full = catalog.add_source("https://feed9.example/catalog.json", None).await.unwrap_err();
        assert!(full.message.contains("не больше 4"), "{}", full.message);
    }

    /// A mirror of `site`: the same feed and files, on a site of its own.
    async fn mirror_of(site: &Site) -> Site {
        let mirror = super::tests::site().await;
        *lock(&mirror.feed) = lock(&site.feed).clone();
        *lock(&mirror.files) = lock(&site.files).clone();
        mirror
    }

    /// MIRRORS that sends `site`'s files to `mirror`.
    fn map(site: &Site, mirror: &Site) -> String {
        format!("{}/catalog.json {}/catalog.json", site.origin(), mirror.origin())
    }

    #[tokio::test]
    async fn an_own_source_whose_host_is_down_comes_from_its_mirror_which_is_then_asked_first() {
        let (main, own) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        own.publish(&[character("jarvis-demo", "1.0.0")]);
        let mirror = mirror_of(&own).await;
        let fixture = fixture_mirrored(FeedSource::Url(main.url.clone()), Placement::Pc, &map(&own, &mirror));
        let catalog = &fixture.catalog;
        catalog.add_source(&own.url, None).await.unwrap();
        catalog.view(true).await;
        assert_eq!(mirror.knocks.load(Ordering::SeqCst), 0, "the feed's own host answered: the mirror is not asked");

        // Its host down, for the feed and its files: both come from the mirror.
        own.down.store(true, Ordering::SeqCst);
        own.refuse.store(usize::MAX / 2, Ordering::SeqCst);
        let view = catalog.view(true).await;
        assert_eq!(ids(&view), ["arthur", "jarvis-demo"]);
        let feed = view.feeds.last().unwrap();
        assert!(feed.own && !feed.offline && !feed.closed && feed.problem.is_none(), "{feed:?}");
        assert_eq!(mirror.knocks.load(Ordering::SeqCst), 1);
        catalog.install("jarvis-demo", None, false, None).await.unwrap();
        assert_eq!(mirror.asked("packages/jarvis-demo-1.0.0.vgp"), 1);
        assert!(fixture.host.installed("jarvis-demo").is_some());
        // The address stays the feed's own: what was installed came from it.
        assert_eq!(catalog.extra_feed_of("jarvis-demo").as_deref(), Some(own.url.as_str()));

        // The mirror answered: it is asked first now, and the feed's own host is not asked at all.
        let knocks = own.knocks.load(Ordering::SeqCst);
        catalog.view(true).await;
        assert_eq!(own.knocks.load(Ordering::SeqCst), knocks, "the mirror first");
        assert_eq!(mirror.knocks.load(Ordering::SeqCst), 2);
        assert!(fixture.root.parent().unwrap().join("packages-catalog").join(mirrors::MEMORY).is_file());
    }

    #[tokio::test]
    async fn a_stalled_archive_comes_from_the_mirror_and_one_its_host_says_is_gone_does_not() {
        let (main, own) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        own.publish(&[character("jarvis-demo", "1.0.0"), character("palych", "1.0.0")]);
        let mirror = mirror_of(&own).await;
        let fixture = fixture_mirrored(FeedSource::Url(main.url.clone()), Placement::Pc, &map(&own, &mirror));
        let catalog = &fixture.catalog;
        catalog.add_source(&own.url, None).await.unwrap();
        catalog.view(true).await;

        // The feed's own host says the file is not there: that is the answer, the mirror is not asked.
        lock(&own.files).remove("packages/palych-1.0.0.vgp");
        catalog.install("palych", None, false, None).await.unwrap_err();
        assert_eq!(mirror.asked("packages/palych-1.0.0.vgp"), 0);

        // The archive starts and stalls: after the stall, not after the archive's two minutes, the mirror's.
        own.stall.store(true, Ordering::SeqCst);
        let started = std::time::Instant::now();
        catalog.install("jarvis-demo", None, false, None).await.unwrap();
        assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
        assert_eq!(
            (own.asked("packages/jarvis-demo-1.0.0.vgp"), mirror.asked("packages/jarvis-demo-1.0.0.vgp")),
            (1, 1)
        );
        assert!(fixture.host.installed("jarvis-demo").is_some());
    }

    #[tokio::test]
    async fn a_stalled_feed_list_comes_from_the_mirror_after_the_stall_not_after_its_whole_time() {
        let (main, own) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        own.publish(&[character("jarvis-demo", "1.0.0")]);
        let mirror = mirror_of(&own).await;
        let fixture = fixture_mirrored(FeedSource::Url(main.url.clone()), Placement::Pc, &map(&own, &mirror));
        let catalog = &fixture.catalog;
        catalog.add_source(&own.url, None).await.unwrap();
        catalog.view(true).await;
        assert_eq!(mirror.knocks.load(Ordering::SeqCst), 0);

        // The list starts and stalls, the way a cut connection does past its first kilobytes: the mirror's list after
        // the stall, not after the list's twenty seconds.
        own.feed_stall.store(true, Ordering::SeqCst);
        let started = std::time::Instant::now();
        let view = catalog.view(true).await;
        assert!(started.elapsed() < FEED_TIMEOUT / 2, "{:?}", started.elapsed());
        assert_eq!(ids(&view), ["arthur", "jarvis-demo"]);
        let feed = view.feeds.last().unwrap();
        assert!(!feed.offline && !feed.closed && feed.problem.is_none(), "{feed:?}");
        assert_eq!(mirror.knocks.load(Ordering::SeqCst), 1);

        // The mirror is asked first now: the next read does not wait for the stall, its own host is not asked.
        let knocks = own.knocks.load(Ordering::SeqCst);
        catalog.view(true).await;
        assert_eq!(own.knocks.load(Ordering::SeqCst), knocks);
        assert_eq!(mirror.knocks.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn only_the_feeds_own_host_or_the_mirrors_410_closes_an_own_source() {
        let (main, own) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        own.publish(&[character("jarvis-demo", "1.0.0")]);
        let mirror = mirror_of(&own).await;
        let fixture = fixture_mirrored(FeedSource::Url(main.url.clone()), Placement::Pc, &map(&own, &mirror));
        let catalog = &fixture.catalog;
        catalog.add_source(&own.url, None).await.unwrap();
        catalog.view(true).await;

        // Its host down and the mirror without the feed (404, a mirror behind): not closed, the copy before stays.
        own.down.store(true, Ordering::SeqCst);
        mirror.gone.store(true, Ordering::SeqCst);
        let view = catalog.view(true).await;
        let feed = view.feeds.last().unwrap();
        assert!(!feed.closed && feed.problem.is_some(), "{feed:?}");
        assert_eq!(ids(&view), ["arthur", "jarvis-demo"]);

        // Its own host's 404 closes it, and the mirror is not asked.
        own.down.store(false, Ordering::SeqCst);
        own.gone.store(true, Ordering::SeqCst);
        let knocks = mirror.knocks.load(Ordering::SeqCst);
        let view = catalog.view(true).await;
        assert!(view.feeds.last().unwrap().closed);
        assert_eq!(mirror.knocks.load(Ordering::SeqCst), knocks);

        // Open again; then its host down and the mirror saying 410: closed where the mirror copies from.
        own.gone.store(false, Ordering::SeqCst);
        assert_eq!(ids(&catalog.view(true).await), ["arthur", "jarvis-demo"]);
        own.down.store(true, Ordering::SeqCst);
        mirror.gone.store(false, Ordering::SeqCst);
        mirror.closed.store(true, Ordering::SeqCst);
        let view = catalog.view(true).await;
        assert!(view.feeds.last().unwrap().closed);
        assert_eq!(ids(&view), ["arthur"]);
    }

    #[tokio::test]
    async fn a_feed_hides_what_was_installed_from_it_and_a_closed_own_source_hides_all_it_gave() {
        let (main, own) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        own.publish(&[character("jarvis-demo", "1.0.0"), character("palych", "1.0.0")]);
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        let (catalog, host) = (&fixture.catalog, &fixture.host);
        catalog.add_source(&own.url, None).await.unwrap();
        for id in ["arthur", "jarvis-demo", "palych"] {
            catalog.install(id, None, false, None).await.unwrap();
        }
        let mut events = fixture.events.subscribe();
        let listed = |view: PackagesView| view.packages.into_iter().map(|package| package.id).collect::<Vec<_>>();

        // The own source hides one: not in the catalog, not listed here, its files kept.
        let mut entries: Value = serde_json::from_str(&lock(&own.feed)).unwrap();
        entries["packages"].as_array_mut().unwrap()[0] = json!({ "id": "jarvis-demo", "hidden": true });
        *lock(&own.feed) = entries.to_string();
        let view = catalog.view(true).await;
        assert_eq!(ids(&view), ["arthur", "palych"]);
        assert!(host.is_hidden("jarvis-demo") && !host.is_hidden("palych"));
        assert_eq!(listed(host.view().await), ["arthur", "palych"]);
        assert!(host.installed("jarvis-demo").is_some(), "its files stay");
        assert_eq!(host.visible_all().len(), 2);
        assert_eq!(changes(&mut events), ["jarvis-demo hidden"]);
        catalog.view(true).await;
        assert!(changes(&mut events).is_empty(), "told once");

        // The main feed cannot hide what came from the own source; it hides its own.
        main.name_feeds(json!([]));
        let mut feed: Value = serde_json::from_str(&lock(&main.feed)).unwrap();
        feed["packages"].as_array_mut().unwrap().push(json!({ "id": "palych", "hidden": true }));
        feed["packages"].as_array_mut().unwrap()[0] = json!({ "id": "arthur", "hidden": true });
        *lock(&main.feed) = feed.to_string();
        catalog.view(true).await;
        assert!(!host.is_hidden("palych"), "not its feed");
        assert!(host.is_hidden("arthur"));
        main.publish(&[character("arthur", "1.0.0")]);

        // The own source says so no more: shown again.
        own.publish(&[character("jarvis-demo", "1.0.0"), character("palych", "1.0.0")]);
        catalog.view(true).await;
        assert!(!host.is_hidden("jarvis-demo") && !host.is_hidden("arthur"));
        assert_eq!(listed(host.view().await), ["arthur", "jarvis-demo", "palych"]);
        changes(&mut events);

        // Taken down (404): closed — its copy gone, all it gave hidden; told once.
        own.gone.store(true, Ordering::SeqCst);
        let view = catalog.view(true).await;
        assert_eq!(ids(&view), ["arthur"]);
        let closed = view.feeds.last().unwrap();
        assert!(closed.own && closed.closed && closed.count == 0, "{closed:?}");
        assert!(closed.problem.as_deref().unwrap().contains("закрыт"), "{closed:?}");
        assert!(host.is_hidden("jarvis-demo") && host.is_hidden("palych"));
        assert!(!catalog.extra_dir(&own.address()).join("catalog.json").exists());
        let mut told = changes(&mut events);
        told.sort();
        assert_eq!(told, ["jarvis-demo hidden", "palych hidden"]);
        catalog.view(true).await;
        assert!(changes(&mut events).is_empty());
        // Down for a while (5xx, no network) is not closed: only 404 and 410.
        own.gone.store(false, Ordering::SeqCst);
        catalog.view(true).await;
        assert!(!host.is_hidden("palych"), "back up: shown again");
        own.down.store(true, Ordering::SeqCst);
        let view = catalog.view(true).await;
        assert!(!view.feeds.last().unwrap().closed && !host.is_hidden("palych"));
        assert_eq!(ids(&view), ["arthur", "jarvis-demo", "palych"], "the copy before stays");

        // Removed: its packages leave the catalog; what came from it stays as it was.
        own.gone.store(true, Ordering::SeqCst);
        own.down.store(false, Ordering::SeqCst);
        catalog.view(true).await;
        let view = catalog.remove_source(&own.url, None).await.unwrap();
        assert!(view.feeds.iter().all(|feed| !feed.own));
        assert!(host.is_hidden("palych"), "still hidden");
        assert!(!catalog.extra_dir(&own.address()).exists());
        assert_eq!(catalog.remove_source(&own.url, None).await.unwrap_err().status, StatusCode::NOT_FOUND);
        // A package put in anew is shown.
        catalog.remove("palych", None).await.unwrap();
        assert!(!host.is_hidden("palych"));
    }

    #[tokio::test]
    async fn a_package_called_feeds_keeps_its_previews_beside_the_extra_feeds_folders() {
        let (main, store) = (site().await, site().await);
        store.publish(&[character("bublik", "1.0.0")]);
        let named = json!([{ "url": store.url, "publisher": "duowave" }]);
        main.publish(&[character("feeds", "1.0.0")]);
        main.name_feeds(named.clone());
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        assert_eq!(ids(&fixture.catalog.view(false).await), ["feeds", "bublik"]);
        // Its newer version: the folder of the one before goes, the store's copy stays while the store is down.
        main.publish(&[character("feeds", "1.1.0")]);
        main.name_feeds(named);
        store.down.store(true, Ordering::SeqCst);
        let view = fixture.catalog.view(true).await;
        assert_eq!((ids(&view), view.packages[0].version.as_str()), (vec!["feeds", "bublik"], "1.1.0"));
        assert!(fixture.catalog.preview("feeds", "image").await.is_ok());
        assert!(fixture.catalog.preview("bublik", "image").await.is_ok());
        assert!(!fixture.catalog.dir.join("feeds/1.0.0").exists());
    }

    #[tokio::test]
    async fn reads_an_extra_feed_at_once_when_the_copy_of_the_main_one_is_fresh_but_older_than_it() {
        let (main, store) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        store.publish(&[character("bublik", "1.0.0")]);
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        assert_eq!(ids(&fixture.catalog.view(false).await), ["arthur"]);
        // A copy that names the store, written by a gateway that did not read extra feeds — still fresh.
        main.name_feeds(json!([{ "url": store.url, "publisher": "duowave" }]));
        std::fs::write(fixture.catalog.dir.join("catalog.json"), lock(&main.feed).as_bytes()).unwrap();
        assert_eq!(ids(&fixture.catalog.view(false).await), ["arthur", "bublik"]);
        let reads = (main.reads.load(Ordering::SeqCst), store.reads.load(Ordering::SeqCst));
        fixture.catalog.view(false).await;
        assert_eq!((main.reads.load(Ordering::SeqCst), store.reads.load(Ordering::SeqCst)), reads);
    }

    #[tokio::test]
    async fn the_station_sees_the_extra_feeds_through_the_computer() {
        struct Computer(String);
        impl crate::plugins::controller::HomeLink for Computer {
            fn up(&self) -> Option<(String, String)> {
                Some((self.0.clone(), "pair-key".into()))
            }
        }
        async fn serve(router: Router) -> String {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = format!("http://{}", listener.local_addr().unwrap());
            tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
            address
        }
        let (main, store) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        store.publish(&[character("bublik", "1.0.0")]);
        main.name_feeds(json!([{ "url": store.url, "publisher": "duowave", "title": "DuoWave Store" }]));
        // The computer reads both feeds, and hands them on as its home server does.
        let computer = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        assert_eq!(ids(&computer.catalog.view(false).await), ["arthur", "bublik"]);
        let copy = computer.catalog.export_for_station(None).await.unwrap();
        assert_eq!(
            (copy["feeds"][0]["url"].as_str(), copy["feeds"].as_array().map(Vec::len)),
            (Some(store.url.as_str()), Some(1))
        );
        let archive = format!("{}/packages/bublik-1.0.0.vgp", store.origin());
        assert!(computer.catalog.fetch_for_station(&archive).await.is_ok());
        let elsewhere = computer.catalog.fetch_for_station("http://127.0.0.1:9/packages/x.vgp").await.unwrap_err();
        assert_eq!(elsewhere.status, StatusCode::FORBIDDEN);
        let (export, files) = (computer.catalog.clone(), computer.catalog.clone());
        let home = serve(
            Router::new()
                .route(
                    "/home/v1/catalog",
                    get(move || {
                        let catalog = export.clone();
                        async move { axum::Json(catalog.export_for_station(None).await.unwrap()) }
                    }),
                )
                .route(
                    "/home/v1/catalog/file",
                    get(move |axum::extract::Query(query): axum::extract::Query<BTreeMap<String, String>>| {
                        let catalog = files.clone();
                        async move { catalog.fetch_for_station(&query["url"]).await }
                    }),
                ),
        )
        .await;

        // The station: neither site in its reach.
        let station = fixture_with(
            FeedSource::Url(main.url.clone()),
            Placement::StationServer,
            None,
            Some(Arc::new(Computer(home))),
        );
        main.down.store(true, Ordering::SeqCst);
        store.down.store(true, Ordering::SeqCst);
        let view = station.catalog.view(true).await;
        assert_eq!(ids(&view), ["arthur", "bublik"], "{view:?}");
        assert_eq!(view.packages[1].source.as_deref(), Some("DuoWave Store"));
        assert!(!view.offline && !view.feeds[0].offline && view.feeds[0].count == 1, "{view:?}");
        // The store's archive the computer's way: the station's own try is refused.
        store.refuse.store(1, Ordering::SeqCst);
        let installed = station.catalog.install("bublik", None, false, None).await.unwrap();
        assert_eq!(installed.version.as_deref(), Some("1.0.0"));

        // A computer older than extra feeds sends the main one alone: so the station sees it.
        let text = lock(&main.feed).clone();
        let url = main.url.clone();
        let older = serve(Router::new().route(
            "/home/v1/catalog",
            get(move || {
                let (url, text) = (url.clone(), text.clone());
                async move { axum::Json(json!({ "url": url, "feed": text, "signature": null })) }
            }),
        ))
        .await;
        let station = fixture_with(
            FeedSource::Url(main.url.clone()),
            Placement::StationServer,
            None,
            Some(Arc::new(Computer(older))),
        );
        let view = station.catalog.view(true).await;
        assert_eq!(ids(&view), ["arthur"]);
        assert!(view.feeds[0].count == 0 && !view.feeds[0].offline && view.feeds[0].problem.is_none());
    }

    /// A tester's Station Mini 2 (22.11): its main feed open to it, DuoWave Store and the demo feed (an own source)
    /// closed to it and open to the computer beside it. The station takes both feeds' copies from the computer, and the
    /// demo character's archive through it; a computer that does not read a feed has none to give, and says so.
    #[tokio::test]
    async fn the_station_takes_a_feed_closed_to_it_from_the_computer_its_own_sources_too() {
        struct Computer(String);
        impl crate::plugins::controller::HomeLink for Computer {
            fn up(&self) -> Option<(String, String)> {
                Some((self.0.clone(), "pair-key".into()))
            }
        }
        async fn serve(router: Router) -> String {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = format!("http://{}", listener.local_addr().unwrap());
            tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
            address
        }
        let (main, store, demo) = (site().await, site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        store.publish(&[character("bublik", "1.0.0")]);
        demo.publish(&[character("glados", "1.0.0")]);
        main.name_feeds(json!([{ "url": store.url, "publisher": "duowave", "title": "DuoWave Store" }]));
        let computer = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        computer.catalog.add_source(&demo.url, None).await.unwrap();
        assert_eq!(ids(&computer.catalog.view(true).await), ["arthur", "bublik", "glados"]);
        // Its copy of each feed it reads, the own source too; none of a feed it does not read.
        for site in [&store, &demo] {
            let copy = computer.catalog.feed_for_station(&site.url).expect("a feed it reads");
            assert_eq!(copy["url"].as_str(), Some(site.url.as_str()));
            assert!(copy["feed"].as_str().is_some() && copy["fetchedAt"].as_str().is_some(), "{copy}");
        }
        assert!(computer.catalog.feed_for_station("http://127.0.0.1:9/catalog.json").is_none());
        // The own source's archive is a file of a feed it reads: given.
        let glados = format!("{}/packages/glados-1.0.0.vgp", demo.origin());
        assert!(computer.catalog.fetch_for_station(&glados).await.is_ok());
        let (feeds, files) = (computer.catalog.clone(), computer.catalog.clone());
        let home = serve(
            Router::new()
                .route(
                    "/home/v1/catalog/feed",
                    get(move |axum::extract::Query(query): axum::extract::Query<BTreeMap<String, String>>| {
                        let catalog = feeds.clone();
                        async move {
                            match catalog.feed_for_station(&query["url"]) {
                                Some(copy) => axum::Json(copy).into_response(),
                                None => StatusCode::NOT_FOUND.into_response(),
                            }
                        }
                    }),
                )
                .route(
                    "/home/v1/catalog/file",
                    get(move |axum::extract::Query(query): axum::extract::Query<BTreeMap<String, String>>| {
                        let catalog = files.clone();
                        async move { catalog.fetch_for_station(&query["url"]).await }
                    }),
                ),
        )
        .await;

        // The station: the main feed in its reach, the demo feed added while it was, then both others closed to it.
        let station = fixture_with(
            FeedSource::Url(main.url.clone()),
            Placement::StationServer,
            None,
            Some(Arc::new(Computer(home.clone()))),
        );
        station.catalog.add_source(&demo.url, None).await.unwrap();
        store.down.store(true, Ordering::SeqCst);
        demo.down.store(true, Ordering::SeqCst);
        let view = station.catalog.view(true).await;
        assert_eq!(ids(&view), ["arthur", "bublik", "glados"], "{view:?}");
        assert!(view.feeds.iter().all(|feed| !feed.offline && feed.problem.is_none() && feed.count == 1), "{view:?}");
        // The demo character's archive the computer's way: the station's own try is refused.
        demo.refuse.store(1, Ordering::SeqCst);
        let installed = station.catalog.install("glados", None, false, None).await.unwrap();
        assert_eq!(installed.version.as_deref(), Some("1.0.0"));

        // A computer that does not read the demo feed has no copy of it: the station says so beside its own failure.
        let blind = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        main.down.store(false, Ordering::SeqCst);
        store.down.store(false, Ordering::SeqCst);
        blind.catalog.view(true).await;
        store.down.store(true, Ordering::SeqCst);
        let feeds = blind.catalog.clone();
        let blind_home = serve(Router::new().route(
            "/home/v1/catalog/feed",
            get(move |axum::extract::Query(query): axum::extract::Query<BTreeMap<String, String>>| {
                let catalog = feeds.clone();
                async move {
                    match catalog.feed_for_station(&query["url"]) {
                        Some(copy) => axum::Json(copy).into_response(),
                        None => StatusCode::NOT_FOUND.into_response(),
                    }
                }
            }),
        ))
        .await;
        let lonely = fixture_with(
            FeedSource::Url(main.url.clone()),
            Placement::StationServer,
            None,
            Some(Arc::new(Computer(blind_home))),
        );
        demo.down.store(false, Ordering::SeqCst);
        lonely.catalog.add_source(&demo.url, None).await.unwrap();
        demo.down.store(true, Ordering::SeqCst);
        let view = lonely.catalog.view(true).await;
        let of_demo = view.feeds.iter().find(|feed| feed.url == demo.url).unwrap();
        let said = of_demo.problem.clone().unwrap_or_default();
        assert!(of_demo.offline && said.contains("HTTP 503") && said.contains("Через компьютер тоже нет"), "{said}");
        // The store came from the blind computer, which reads it.
        assert!(view.feeds.iter().any(|feed| feed.url == store.url && !feed.offline && feed.count == 1), "{view:?}");
    }

    /// The helper's contract declares the catalog by this: it must say what `export_for_station` would give.
    #[tokio::test]
    async fn the_computer_has_a_copy_for_the_station_once_it_read_its_own_feed() {
        let main = site().await;
        main.publish(&[character("arthur", "1.0.0")]);
        let computer = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        assert!(!computer.catalog.has_copy_for_station(), "not read yet");
        assert_eq!(ids(&computer.catalog.view(false).await), ["arthur"]);
        assert!(computer.catalog.has_copy_for_station() && computer.catalog.export_for_station(None).await.is_some());

        // The folder still holds the copy of the feed it read before its address changed: none of the new one yet.
        let moved = fixture(FeedSource::Url("https://packages.example.org/catalog.json".into()), Placement::Pc);
        std::fs::create_dir_all(&moved.catalog.dir).unwrap();
        for file in ["catalog.json", "state.json"] {
            std::fs::copy(computer.catalog.dir.join(file), moved.catalog.dir.join(file)).unwrap();
        }
        assert!(!moved.catalog.has_copy_for_station() && moved.catalog.export_for_station(None).await.is_none());
        // No feed at all.
        assert!(!fixture(FeedSource::Missing, Placement::Pc).catalog.has_copy_for_station());
    }

    /// A version of «Рецепты» newer than the build's.
    const NEWER: &str = "90.0.0";

    /// The build's «Рецепты» version.
    fn build_recipes_version() -> String {
        crate::plugins::bundled::packages()
            .into_iter()
            .find(|package| package.id == crate::plugins::recipes::ID)
            .unwrap()
            .version
    }

    /// The build's «Рецепты» as a version for the catalog: their files, the manifest's version `version`, `more`
    /// files beside; its feed entry.
    fn recipes_release(version: &str, more: &[(&str, &str)]) -> (Value, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        crate::plugins::recipes::tests::lay_build(dir.path(), version);
        for (path, text) in more {
            std::fs::write(dir.path().join(path), text).unwrap();
        }
        let entry = json!({
            "id": crate::plugins::recipes::ID, "kind": "recipes", "version": version, "title": "Рецепты",
            "api": "^2", "runs": ["pc", "station", "stationServer"], "verified": true
        });
        (entry, packed(dir.path()))
    }

    /// A package's folder as its archive.
    fn packed(dir: &Path) -> Vec<u8> {
        let mut files = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(at) = stack.pop() {
            for entry in std::fs::read_dir(at).unwrap().flatten() {
                if entry.file_type().unwrap().is_dir() {
                    stack.push(entry.path());
                } else {
                    let inside = entry.path().strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
                    files.push((inside, std::fs::read(entry.path()).unwrap()));
                }
            }
        }
        files.sort();
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default()));
        for (path, bytes) in &files {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, path, bytes.as_slice()).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }

    /// The site's feed signed by `keys`.
    fn sign_feed(site: &Site, keys: &minisign::KeyPair) {
        let text = lock(&site.feed).clone();
        let signature = minisign::sign(Some(&keys.pk), &keys.sk, std::io::Cursor::new(text.as_bytes()), None, None);
        lock(&site.files).insert("catalog.json.minisig".into(), signature.unwrap().to_string().into_bytes());
    }

    /// The `app.update` events: their `from` and `by`.
    fn updates(host: &PluginHost) -> Vec<(Value, Value)> {
        let filter = crate::course::Filter {
            kinds: vec![crate::course::kinds::APP_UPDATE.into()],
            ..crate::course::Filter::default()
        };
        crate::course::read(host.db(), &filter)
            .unwrap()
            .into_iter()
            .map(|stored| {
                let data = stored.event.data.unwrap_or_default();
                (data["from"].clone(), data["by"].clone())
            })
            .collect()
    }

    /// The shelf (docs/plans/widgets-apps.md, stage 6): a newer «Рецепты» of the signed main feed installs by itself,
    /// beside the build's; it stays a system package (not removable, no feed hides it), its update is in the event log,
    /// and every builder reads its new recipe. The store lists no card for it.
    #[tokio::test]
    async fn a_signed_newer_recipes_replaces_the_built_in_and_stays_system() {
        use crate::plugins::recipes::{Recipes, ID};
        let build = build_recipes_version();
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let site = site().await;
        site.publish(&[recipes_release(NEWER, &[("recipes/kitchen.md", "# Recipe: kitchen\n")])]);
        sign_feed(&site, &keys);
        let shelf = fixture_shelf(FeedSource::Url(site.url.clone()), Some(keys.pk.to_base64()));
        assert_eq!(shelf.host.installed(ID).unwrap().manifest.version.to_string(), build);

        assert_eq!(shelf.catalog.update_shelf().await, [ID]);
        assert_eq!(shelf.host.installed(ID).unwrap().manifest.version.to_string(), NEWER);
        assert!(shelf.root.join(ID).join(&build).is_dir(), "the build's stays beside");
        let row = crate::plugins::registry::choices(shelf.host.db())[ID].clone();
        assert_eq!((row.source.as_str(), row.feed), (crate::plugins::registry::SOURCE_SYSTEM, None));
        assert_eq!(shelf.catalog.remove(ID, None).await.unwrap_err().status, StatusCode::CONFLICT);
        assert_eq!(updates(&shelf.host), [(json!(build), json!("catalog"))]);
        assert!(Recipes::of(&shelf.host).ids().contains(&"kitchen".to_string()));
        let workshop = crate::plugins::workshop::Workshop::new(shelf.root.join("../packages-dev"), shelf.host.clone());
        let doc = crate::plugins::workshop::agent::docs(&workshop, "recipes", "kitchen");
        assert_eq!(doc, "# Recipe: kitchen\n");
        assert!(!ids(&shelf.catalog.view(false).await).contains(&ID), "no card in the store");
        assert!(shelf.catalog.update_shelf().await.is_empty(), "once");
    }

    /// The shelf takes nothing that is not a signed, vouched, newer «Рецепты» of the main feed, and nothing while the
    /// catalog is off; a version whose content does not pass is removed, and the build's is read.
    #[tokio::test]
    async fn a_broken_or_unsigned_shelf_leaves_the_built_in() {
        use crate::plugins::recipes::{Recipes, ID};
        let build = build_recipes_version();
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let kitchen = [("recipes/kitchen.md", "# Recipe: kitchen\n")];
        let built_in = || Recipes::built_in().ids();
        // Unsigned: nothing installed.
        let unsigned = site().await;
        unsigned.publish(&[recipes_release(NEWER, &kitchen)]);
        let shelf = fixture_shelf(FeedSource::Url(unsigned.url.clone()), Some(keys.pk.to_base64()));
        assert!(shelf.catalog.update_shelf().await.is_empty());
        assert!(!shelf.root.join(ID).join(NEWER).exists());

        // Signed, but its content does not pass: refused, removed, the build's read.
        let broken = site().await;
        broken.publish(&[recipes_release(NEWER, &[("cards.json", "[{\"id\": \"no-such\", \"title\": \"Нет\"}]")])]);
        sign_feed(&broken, &keys);
        let shelf = fixture_shelf(FeedSource::Url(broken.url.clone()), Some(keys.pk.to_base64()));
        assert!(shelf.catalog.update_shelf().await.is_empty());
        let refused = shelf.catalog.install(ID, Some(NEWER), true, None).await.unwrap_err();
        assert_eq!(refused.status, StatusCode::BAD_REQUEST);
        assert!(refused.message.contains("«Рецепты» не прошли проверку"), "{}", refused.message);
        assert!(!shelf.root.join(ID).join(NEWER).exists());
        assert_eq!(Recipes::of(&shelf.host).ids(), built_in());

        // Signed, but its archive is not the one the feed names: refused.
        let changed = site().await;
        changed.publish(&[recipes_release(NEWER, &kitchen)]);
        let archive = format!("packages/{ID}-{NEWER}.vgp");
        lock(&changed.files).get_mut(&archive).unwrap().push(0);
        sign_feed(&changed, &keys);
        let shelf = fixture_shelf(FeedSource::Url(changed.url.clone()), Some(keys.pk.to_base64()));
        assert!(shelf.catalog.update_shelf().await.is_empty());
        assert!(!shelf.root.join(ID).join(NEWER).exists());

        // A newer one of an extra feed: never taken.
        let (main, store) = (site().await, site().await);
        main.publish(&[]);
        store.publish(&[recipes_release(NEWER, &kitchen)]);
        main.name_feeds(json!([{ "url": store.url, "publisher": "duowave", "verified": true }]));
        sign_feed(&main, &keys);
        let shelf = fixture_shelf(FeedSource::Url(main.url.clone()), Some(keys.pk.to_base64()));
        assert!(shelf.catalog.update_shelf().await.is_empty());
        assert!(!shelf.root.join(ID).join(NEWER).exists());

        // The catalog switched off, then the same version as the build's: nothing.
        let good = site().await;
        good.publish(&[recipes_release(NEWER, &kitchen)]);
        sign_feed(&good, &keys);
        let shelf = fixture_shelf(FeedSource::Url(good.url.clone()), Some(keys.pk.to_base64()));
        shelf.catalog.set_enabled(false, None).unwrap();
        assert!(shelf.catalog.update_shelf().await.is_empty());
        assert_eq!(good.reads.load(Ordering::SeqCst), 0, "not even read");
        let same = site().await;
        same.publish(&[recipes_release(&build, &kitchen)]);
        sign_feed(&same, &keys);
        let shelf = fixture_shelf(FeedSource::Url(same.url.clone()), Some(keys.pk.to_base64()));
        assert!(shelf.catalog.update_shelf().await.is_empty());
        assert_eq!(Recipes::of(&shelf.host).ids(), built_in());
        assert!(updates(&shelf.host).is_empty());
    }

    /// An app and its texts that come out apart from it (content.rs).
    const FEED: &str = "p-0a1b2c3d4e5f";
    const TEXTS: &str = "p-f5e4d3c2b1a0";

    /// A version of the texts for the catalog, and its feed entry.
    fn texts_release(version: &str, more: &[(&str, &str)]) -> (Value, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        let files = [&[("content/stories/ru.json", "[]"), ("content/rules.md", version)], more].concat();
        crate::plugins::content::lay(dir.path(), TEXTS, version, &files);
        let entry = json!({
            "id": TEXTS, "kind": "content", "version": version, "title": "Stories", "api": "^2",
            "runs": ["pc", "station", "stationServer"], "verified": true
        });
        (entry, packed(dir.path()))
    }

    /// An app on Node put in by hand and switched on, its program never asked for; `reads` — its texts and versions.
    fn lay_app(shelf: &Fixture, id: &str, version: &str, reads: Option<&str>) {
        let dir = shelf.root.join(id).join(version);
        std::fs::create_dir_all(&dir).unwrap();
        let mut manifest = json!({ "schema": 1, "kind": "app", "runtime": "node", "id": id, "version": version,
            "title": "Feed", "api": "^2", "runs": ["pc"] });
        if let Some(reads) = reads {
            manifest["content"] = json!({ "id": TEXTS, "version": reads });
        }
        std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
        std::fs::write(dir.join("index.js"), "").unwrap();
        registry::set_enabled(shelf.host.db(), id, true, None, None).unwrap();
        shelf.host.rescan();
        assert!(shelf.host.is_active(id));
    }

    /// The texts of the app here: the version in force, and the one before it.
    fn texts_here(shelf: &Fixture, app: &str) -> (Option<String>, Option<String>) {
        let texts = crate::plugins::content::of(&shelf.host, app).unwrap();
        assert_eq!(texts.id, TEXTS);
        for (version, dir) in
            texts.version.iter().zip(&texts.dir).chain(texts.before.iter().map(|before| (&before.version, &before.dir)))
        {
            assert_eq!(std::fs::read_to_string(dir.join("rules.md")).unwrap(), *version, "its own folder");
        }
        (texts.version, texts.before.map(|before| before.version))
    }

    fn versions(newest: &str, before: Option<&str>) -> (Option<String>, Option<String>) {
        (Some(newest.to_string()), before.map(str::to_string))
    }

    /// The texts of an app (content.rs) come with it and update without a question, two versions kept: a version laid
    /// out for a newer app is left alone, a person may hold them, and they go with their app. People see no app of that
    /// kind anywhere.
    #[tokio::test]
    async fn the_texts_of_an_app_come_and_update_by_themselves_and_go_with_it() {
        use crate::plugins::content;
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let site = site().await;
        let publish = |releases: &[(Value, Vec<u8>)]| {
            site.publish(releases);
            sign_feed(&site, &keys);
        };
        publish(&[texts_release("1.0.0", &[])]);
        let shelf = fixture_keyed(FeedSource::Url(site.url.clone()), Placement::Pc, Some(keys.pk.to_base64()));

        // Nobody reads them: neither brought nor installed by hand.
        assert!(shelf.catalog.update_shelf().await.is_empty());
        let refused = shelf.catalog.install(TEXTS, None, false, None).await.unwrap_err();
        assert_eq!(refused.status, StatusCode::BAD_REQUEST);
        assert!(refused.message.contains("вместе с приложением"), "{}", refused.message);

        lay_app(&shelf, FEED, "1.0.0", Some("^1"));
        assert_eq!(texts_here(&shelf, FEED), (None, None), "none came yet");
        assert_eq!(shelf.catalog.update_shelf().await, [TEXTS]);
        assert_eq!(texts_here(&shelf, FEED), versions("1.0.0", None));
        assert!(shelf.catalog.update_shelf().await.is_empty(), "once");
        let row = registry::choices(shelf.host.db())[TEXTS].clone();
        assert_eq!((row.source.as_str(), row.verified), (registry::SOURCE_CATALOG, true));
        assert_eq!(updates(&shelf.host), [(Value::Null, json!("catalog"))]);

        // A part of the app, no app of its own: not in the store, not in the list, not by voice, no news of updates.
        assert!(!ids(&shelf.catalog.view(false).await).contains(&TEXTS));
        let listed = shelf.host.view().await.packages;
        assert_eq!(listed.iter().map(|package| package.id.as_str()).collect::<Vec<_>>(), [FEED]);
        let line = listed[0].content.clone().unwrap();
        assert_eq!((line.version.as_deref(), line.auto), (Some("1.0.0"), true));
        assert!(shelf.host.visible_all().iter().all(|package| package.manifest.id != TEXTS));
        assert_eq!(shelf.catalog.named("stories", false), None);

        // The newest one the app reads; the one before stays, an older goes.
        publish(&[texts_release("1.1.0", &[]), texts_release("2.0.0", &[])]);
        let mut news = shelf.events.subscribe();
        shelf.catalog.feed(true).await.unwrap();
        while let Ok(event) = news.try_recv() {
            assert!(!matches!(event.as_ref(), GatewayEvent::PackagesCatalog { .. }), "nothing for a person to press");
        }
        assert_eq!(shelf.catalog.update_shelf().await, [TEXTS]);
        assert_eq!(texts_here(&shelf, FEED), versions("1.1.0", Some("1.0.0")));
        publish(&[texts_release("1.2.0", &[])]);
        shelf.catalog.feed(true).await.unwrap();
        assert_eq!(shelf.catalog.update_shelf().await, [TEXTS]);
        assert_eq!(texts_here(&shelf, FEED), versions("1.2.0", Some("1.1.0")));
        assert!(!shelf.root.join(TEXTS).join("1.0.0").exists());

        // Held by a person: the ones here stay. Let go: looked for at once.
        assert!(!content::set_auto(&shelf.host, FEED, false, None).unwrap().auto);
        publish(&[texts_release("1.3.0", &[])]);
        shelf.catalog.feed(true).await.unwrap();
        assert!(shelf.catalog.update_shelf().await.is_empty());
        assert_eq!(texts_here(&shelf, FEED), versions("1.2.0", Some("1.1.0")));
        let asked = shelf.host.texts_asked();
        let told = |wait: u64| tokio::time::timeout(Duration::from_millis(wait), asked.notified());
        assert!(told(20).await.is_err(), "nobody asked");
        assert!(content::set_auto(&shelf.host, FEED, true, None).unwrap().auto);
        assert!(told(1000).await.is_ok(), "the shelf is woken");
        assert_eq!(shelf.catalog.update_shelf().await, [TEXTS]);
        assert_eq!(texts_here(&shelf, FEED), versions("1.3.0", Some("1.2.0")));

        // Another app without texts has nothing to hold; the texts go with the app, and the word on them too.
        lay_app(&shelf, "p-111111111111", "1.0.0", None);
        assert_eq!(content::of(&shelf.host, "p-111111111111"), None);
        let refused = content::set_auto(&shelf.host, "p-111111111111", false, None).unwrap_err();
        assert_eq!(refused.status, StatusCode::NOT_FOUND);
        content::set_auto(&shelf.host, FEED, false, None).unwrap();
        shelf.catalog.remove(FEED, None).await.unwrap();
        assert!(!shelf.root.join(TEXTS).exists() && shelf.host.installed(TEXTS).is_none());
        assert!(!registry::choices(shelf.host.db()).contains_key(TEXTS));
        lay_app(&shelf, FEED, "1.0.0", Some("^1"));
        assert!(content::of(&shelf.host, FEED).unwrap().auto, "installed again, they update again");
    }

    /// Two apps that read the same texts get the newest version both can read; an app that is off is not asked, and
    /// the version it alone could read comes once it is on. The texts stay while one of the two is here.
    #[tokio::test]
    async fn the_texts_two_apps_read_suit_them_both() {
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let site = site().await;
        let releases: Vec<_> = ["1.4.0", "1.9.0", "2.1.0"].iter().map(|version| texts_release(version, &[])).collect();
        site.publish(&releases);
        sign_feed(&site, &keys);
        let shelf = fixture_keyed(FeedSource::Url(site.url.clone()), Placement::Pc, Some(keys.pk.to_base64()));
        let other = "p-222222222222";
        lay_app(&shelf, FEED, "1.0.0", Some("^1"));
        lay_app(&shelf, other, "1.0.0", Some(">=1.2, <1.5"));
        assert_eq!(shelf.catalog.update_shelf().await, [TEXTS]);
        assert_eq!(texts_here(&shelf, FEED), versions("1.4.0", None));
        assert_eq!(texts_here(&shelf, other), versions("1.4.0", None));

        // The other one is off: the newest of the first app's. The other still has its own beside.
        shelf.host.disable(other, None).await.unwrap();
        assert_eq!(shelf.catalog.update_shelf().await, [TEXTS]);
        assert_eq!(texts_here(&shelf, FEED), versions("1.9.0", Some("1.4.0")));
        assert_eq!(texts_here(&shelf, other), versions("1.4.0", None));
        shelf.catalog.remove(other, None).await.unwrap();
        assert_eq!(texts_here(&shelf, FEED), versions("1.9.0", Some("1.4.0")), "the first app reads them still");

        // The app's next version reads another layout. It lies beside and is not in force: nothing comes for it. Once it
        // is, its texts come beside, and the version before it, back in force, still has its own.
        lay_app(&shelf, FEED, "2.0.0", Some("^2"));
        assert!(shelf.catalog.update_shelf().await.is_empty());
        shelf.host.disable(FEED, None).await.unwrap();
        lay_app(&shelf, FEED, "2.0.0", Some("^2"));
        assert_eq!(shelf.catalog.update_shelf().await, [TEXTS]);
        assert_eq!(texts_here(&shelf, FEED), versions("2.1.0", None), "the one before is of another layout");
        std::fs::remove_dir_all(shelf.root.join(FEED).join("2.0.0")).unwrap();
        shelf.host.rescan();
        assert_eq!(texts_here(&shelf, FEED), versions("1.9.0", None));
    }

    /// The shelf takes no texts that are not whole, vouched for by the signed main feed and made for this DuoWave; the
    /// ones here stay. None while the catalog or the app is off, and none where only the app's face stands.
    #[tokio::test]
    async fn broken_or_foreign_texts_are_not_taken() {
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let shelf_of =
            |site: &Site| fixture_keyed(FeedSource::Url(site.url.clone()), Placement::Pc, Some(keys.pk.to_base64()));
        // Unsigned.
        let unsigned = site().await;
        unsigned.publish(&[texts_release("1.0.0", &[])]);
        let shelf = shelf_of(&unsigned);
        lay_app(&shelf, FEED, "1.0.0", Some("^1"));
        assert!(shelf.catalog.update_shelf().await.is_empty());
        assert_eq!(texts_here(&shelf, FEED), (None, None));

        // Good ones, then a version that does not read: refused and removed, the good ones stay.
        let main = site().await;
        main.publish(&[texts_release("1.0.0", &[])]);
        sign_feed(&main, &keys);
        let shelf = shelf_of(&main);
        lay_app(&shelf, FEED, "1.0.0", Some("^1"));
        assert_eq!(shelf.catalog.update_shelf().await, [TEXTS]);
        for broken in [("content/stories/en.json", "[{"), ("content/run.js", "1")] {
            main.publish(&[texts_release("1.1.0", &[broken])]);
            sign_feed(&main, &keys);
            shelf.catalog.feed(true).await.unwrap();
            assert!(shelf.catalog.update_shelf().await.is_empty());
            let refused = shelf.catalog.install(TEXTS, Some("1.1.0"), false, None).await.unwrap_err();
            assert_eq!(refused.status, StatusCode::BAD_REQUEST);
            assert!(refused.message.contains("не прошли проверку"), "{}", refused.message);
            assert!(!shelf.root.join(TEXTS).join("1.1.0").exists());
            assert_eq!(texts_here(&shelf, FEED), versions("1.0.0", None));
        }

        // Made for a newer DuoWave: the newest one this DuoWave may have is taken instead.
        let mut later = texts_release("1.9.0", &[]);
        later.0["minGateway"] = json!("90.0.0");
        main.publish(&[later, texts_release("1.2.0", &[])]);
        sign_feed(&main, &keys);
        shelf.catalog.feed(true).await.unwrap();
        assert_eq!(shelf.catalog.update_shelf().await, [TEXTS]);
        assert_eq!(texts_here(&shelf, FEED), versions("1.2.0", Some("1.0.0")));

        // Not vouched for, and of an extra feed.
        let mut unknown = texts_release("1.3.0", &[]);
        unknown.0["verified"] = json!(false);
        main.publish(&[unknown]);
        sign_feed(&main, &keys);
        shelf.catalog.feed(true).await.unwrap();
        assert!(shelf.catalog.update_shelf().await.is_empty());
        let store = site().await;
        store.publish(&[texts_release("1.4.0", &[])]);
        main.publish(&[]);
        main.name_feeds(json!([{ "url": store.url, "publisher": "duowave", "verified": true }]));
        sign_feed(&main, &keys);
        shelf.catalog.feed(true).await.unwrap();
        assert!(shelf.catalog.update_shelf().await.is_empty());
        assert_eq!(texts_here(&shelf, FEED), versions("1.2.0", Some("1.0.0")));

        // Put in by hand, they are not what the catalog vouched for: the app is not given them.
        registry::set_installed(shelf.host.db(), TEXTS, registry::SOURCE_LOCAL, false, None).unwrap();
        shelf.host.rescan();
        assert_eq!(texts_here(&shelf, FEED), (None, None));

        // The catalog off, the app off, and a station where only the app's face stands.
        main.publish(&[texts_release("1.5.0", &[])]);
        sign_feed(&main, &keys);
        let shelf = shelf_of(&main);
        lay_app(&shelf, FEED, "1.0.0", Some("^1"));
        shelf.catalog.set_enabled(false, None).unwrap();
        assert!(shelf.catalog.update_shelf().await.is_empty());
        shelf.catalog.set_enabled(true, None).unwrap();
        shelf.host.disable(FEED, None).await.unwrap();
        assert!(shelf.catalog.update_shelf().await.is_empty());
        let station =
            fixture_keyed(FeedSource::Url(main.url.clone()), Placement::StationServer, Some(keys.pk.to_base64()));
        lay_app(&station, FEED, "1.0.0", Some("^1"));
        assert!(station.catalog.update_shelf().await.is_empty());
        assert!(station.host.view().await.packages[0].content.is_none(), "its texts are where its program is");
    }

    impl Site {
        /// Its feed laid out in pages as the packages' build lays it out (docs/plans/catalog-pages.md): one page, each
        /// language's texts beside it, the index signed by `keys` when given. The feed itself stays, for gateways
        /// before pages. The page's path.
        fn paginate(&self, keys: Option<&minisign::KeyPair>) -> String {
            let feed: Value = serde_json::from_str(&lock(&self.feed)).unwrap();
            let mut packages = Vec::new();
            let mut texts: BTreeMap<String, Vec<Value>> = BTreeMap::new();
            for package in feed["packages"].as_array().unwrap() {
                let mut package = package.clone();
                let mut by: BTreeMap<String, Value> = BTreeMap::new();
                let (id, version) = (package["id"].clone(), package["version"].clone());
                let mut put = |code: String, field: &str, given: Value| {
                    by.entry(code).or_insert_with(|| json!({ "id": id, "version": version }))[field] = given;
                };
                if let Some(Value::Object(locales)) = package.as_object_mut().unwrap().remove("locales") {
                    for (code, given) in locales {
                        put(code, "texts", given);
                    }
                }
                let card = package.get_mut("connection").and_then(Value::as_object_mut);
                if let Some(Value::Object(locales)) = card.and_then(|card| card.remove("locales")) {
                    for (code, given) in locales {
                        put(code, "connection", given);
                    }
                }
                for (code, entry) in by {
                    texts.entry(code).or_default().push(entry);
                }
                packages.push(package);
            }
            let mut files = lock(&self.files);
            let mut put = |folder: &str, text: String| {
                let sha256 = hex::encode(sha2::Sha256::digest(text.as_bytes()));
                let path = format!("{folder}/{sha256}.json");
                files.insert(format!("catalog/{path}"), text.clone().into_bytes());
                json!({ "url": path, "sha256": sha256, "size": text.len() })
            };
            let count = packages.len();
            let mut page = put("pages", json!({ "format": 2, "packages": packages }).to_string());
            let mut by_language = serde_json::Map::new();
            for (code, list) in texts {
                let text = json!({ "format": 2, "language": code, "packages": list }).to_string();
                by_language.insert(code.clone(), put(&format!("texts/{code}"), text));
            }
            let path = format!("catalog/{}", page["url"].as_str().unwrap());
            page["count"] = json!(count);
            page["texts"] = Value::Object(by_language);
            let mut index = json!({ "format": 2, "updatedAt": feed["updatedAt"], "pages": [page] });
            for key in ["feeds", "recommends", "phrases"] {
                if let Some(value) = feed.get(key) {
                    index[key] = value.clone();
                }
            }
            let text = index.to_string();
            if let Some(keys) = keys {
                let signature =
                    minisign::sign(Some(&keys.pk), &keys.sk, std::io::Cursor::new(text.as_bytes()), None, None)
                        .unwrap();
                files.insert("catalog/index.json.minisig".into(), signature.to_string().into_bytes());
            }
            files.insert("catalog/index.json".into(), text.into_bytes());
            path
        }
    }

    /// The reasons of the `catalog.refused` events, in their order.
    fn refusals(fixture: &Fixture) -> Vec<Value> {
        let filter = crate::course::Filter {
            kinds: vec![crate::course::kinds::CATALOG_REFUSED.into()],
            ..crate::course::Filter::default()
        };
        crate::course::read(fixture.host.db(), &filter)
            .unwrap()
            .into_iter()
            .map(|stored| stored.event.data.unwrap_or_default()["why"].clone())
            .collect()
    }

    /// The languages of a package's texts in a feed.
    fn languages_of(feed: &Feed, id: &str) -> Vec<String> {
        feed.find(id, None).unwrap().locales.keys().cloned().collect()
    }

    /// The catalog in pages: the index signed, every page and the texts of the languages held come, and the feed itself
    /// is not read. A language held later brings its texts at the next look, not in six hours, and what is here
    /// already does not come again.
    #[tokio::test]
    async fn the_catalog_in_pages_comes_whole_with_the_languages_held() {
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let site = site().await;
        let (mut entry, archive) = character("arthur", "1.0.0");
        entry["locales"] = json!({ "en": { "title": "Arthur" }, "de": { "title": "Arthur (de)" } });
        site.publish(&[(entry, archive)]);
        let page = site.paginate(Some(&keys));
        let fixture = fixture_keyed(FeedSource::Url(site.url.clone()), Placement::Pc, Some(keys.pk.to_base64()));
        fixture.catalog.hold_languages(&["ru", "en"]);
        let feed = fixture.catalog.feed(true).await.unwrap();
        assert!(feed.signed, "the index is signed");
        assert_eq!(languages_of(&feed, "arthur"), ["en"]);
        assert_eq!(site.reads.load(Ordering::SeqCst), 0, "the feed itself is not read");
        assert_eq!(site.asked(&page), 1);
        assert!(!fixture.catalog.dir.join("catalog.json").exists());

        fixture.catalog.hold_languages(&["ru", "en", "de"]);
        let feed = fixture.catalog.feed(false).await.unwrap();
        assert_eq!(languages_of(&feed, "arthur"), ["de", "en"], "German comes now");
        assert_eq!(site.asked(&page), 1, "the page here does not come again");
        assert!(fixture.catalog.copy_here().is_some_and(|copy| copy.signed));
        assert!(refusals(&fixture).is_empty());
    }

    /// A page that is not the one its index names keeps the whole copy before: the panel says why, and the event log
    /// has it once.
    #[tokio::test]
    async fn a_page_that_is_not_the_one_its_index_names_keeps_the_copy_before() {
        let site = site().await;
        site.publish(&[character("arthur", "1.0.0")]);
        site.paginate(None);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        fixture.catalog.hold_languages(&["ru", "en"]);
        assert_eq!(ids(&fixture.catalog.view(true).await), ["arthur"]);

        site.publish(&[character("arthur", "1.0.0"), character("bublik", "1.0.0")]);
        let page = site.paginate(None);
        lock(&site.files).insert(page, br#"{"format":2,"packages":[]}"#.to_vec());
        let view = fixture.catalog.view(true).await;
        assert_eq!(ids(&view), ["arthur"], "the copy before");
        assert!(view.problem.is_some() && !view.offline, "{view:?}");
        assert_eq!(refusals(&fixture), [json!("hash")]);
        fixture.catalog.view(true).await;
        assert_eq!(refusals(&fixture).len(), 1, "once a day");
    }

    /// A site without pages: its index is asked once, and the feed itself is read as before.
    #[tokio::test]
    async fn a_feed_without_pages_is_not_asked_for_them_again_for_a_day() {
        let site = site().await;
        site.publish(&[character("arthur", "1.0.0")]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        assert_eq!(ids(&fixture.catalog.view(true).await), ["arthur"]);
        assert_eq!(ids(&fixture.catalog.view(true).await), ["arthur"]);
        assert_eq!(site.asked("catalog/index.json"), 1);
        assert_eq!(site.reads.load(Ordering::SeqCst), 2, "the feed itself, each time");
    }

    /// A hub updated to read pages, whose copy is still the feed itself, asks for the pages at its first look after a
    /// start, not when the copy is six hours old, and once a start only.
    #[tokio::test]
    async fn a_copy_of_the_feed_itself_takes_the_pages_at_the_first_look_after_a_start() {
        let site = site().await;
        site.publish(&[character("arthur", "1.0.0")]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        fixture.catalog.hold_languages(&["ru", "en"]);
        assert_eq!(ids(&fixture.catalog.view(false).await), ["arthur"]);
        assert_eq!(ids(&fixture.catalog.view(false).await), ["arthur"]);
        assert_eq!(site.asked("catalog/index.json"), 1, "once a start");
        assert!(!fixture.catalog.pages_dir().join(catalog_pages::INDEX).exists());

        // The site publishes pages, and the gateway starts again: what it remembered of its run is gone.
        let page = site.paginate(None);
        *lock(&fixture.catalog.status) = Status::default();
        assert_eq!(ids(&fixture.catalog.view(false).await), ["arthur"]);
        assert!(fixture.catalog.pages_dir().join(catalog_pages::INDEX).is_file(), "the pages came at the first look");
        assert_eq!(site.asked(&page), 1);
        fixture.catalog.view(false).await;
        assert_eq!(site.asked("catalog/index.json"), 2);
        assert_eq!(site.reads.load(Ordering::SeqCst), 1, "the feed itself was read before the pages only");
    }

    /// The copies are read once and kept while their files stay: the same feed again for every look, a new one when a
    /// file changes, and the memory given back when nobody asks for a while.
    #[tokio::test]
    async fn the_copies_are_read_once_while_their_files_stay_and_leave_the_memory_when_idle() {
        let site = site().await;
        site.publish(&[character("arthur", "1.0.0")]);
        site.paginate(None);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let catalog = &fixture.catalog;
        assert_eq!(ids(&catalog.view(true).await), ["arthur"]);
        let first = catalog.copy_here().unwrap();
        assert!(Arc::ptr_eq(&first, &catalog.copy_here().unwrap()), "not read again");

        site.publish(&[character("arthur", "1.0.0"), character("butler", "1.0.0")]);
        site.paginate(None);
        assert_eq!(ids(&catalog.view(true).await), ["arthur", "butler"]);
        let second = catalog.copy_here().unwrap();
        assert!(!Arc::ptr_eq(&first, &second), "its files changed: read again");

        // An own source by hand changes the catalog too: its list is one of the files.
        catalog.write_sources(&[]).unwrap();
        assert!(!Arc::ptr_eq(&second, &catalog.copy_here().unwrap()));

        tokio::time::pause();
        tokio::time::advance(KEPT_IDLE / 2).await;
        assert!(lock(&catalog.kept).is_some());
        lock(&catalog.kept).as_mut().unwrap().used -= KEPT_IDLE * 2;
        for _ in 0..3 {
            tokio::time::advance(KEPT_IDLE).await;
            tokio::task::yield_now().await;
        }
        assert!(lock(&catalog.kept).is_none(), "nobody asks: gone from memory");
        assert!(catalog.copy_here().is_some(), "and read again for whoever comes");
    }

    /// The copy in pages is checked at every read of it: a page changed here leaves no copy, and the next read brings
    /// that page again, the rest staying.
    #[tokio::test]
    async fn a_copy_in_pages_is_checked_at_every_read_and_a_changed_page_comes_again() {
        let site = site().await;
        site.publish(&[character("arthur", "1.0.0")]);
        let page = site.paginate(None);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        fixture.catalog.hold_languages(&["ru", "en"]);
        assert_eq!(ids(&fixture.catalog.view(true).await), ["arthur"]);
        let name = page.rsplit('/').next().unwrap();
        std::fs::write(fixture.catalog.pages_dir().join("pages").join(name), b"{}").unwrap();
        assert!(fixture.catalog.copy_here().is_none(), "a page changed here: no copy");
        assert_eq!(ids(&fixture.catalog.view(true).await), ["arthur"]);
        assert_eq!(site.asked(&page), 2, "the page came again");
    }

    /// The pages' index that does not answer, while the copy here is in pages, keeps that copy: the feed itself, which
    /// lacks the packages only pages carry, is not read in its place.
    #[tokio::test]
    async fn an_index_that_does_not_answer_keeps_the_copy_in_pages() {
        let site = site().await;
        site.publish(&[character("arthur", "1.0.0")]);
        site.paginate(None);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        fixture.catalog.hold_languages(&["ru", "en"]);
        assert_eq!(ids(&fixture.catalog.view(true).await), ["arthur"]);
        site.refuse.store(1, Ordering::SeqCst);
        let view = fixture.catalog.view(true).await;
        assert_eq!(ids(&view), ["arthur"]);
        assert!(view.problem.is_some(), "{view:?}");
        assert_eq!(site.reads.load(Ordering::SeqCst), 0, "the feed itself is not read");
        assert!(fixture.catalog.pages_dir().join(catalog_pages::INDEX).is_file());
    }

    /// An extra feed in pages: read as the main feed names it, its feed itself not read.
    #[tokio::test]
    async fn an_extra_feed_in_pages_is_read_as_the_main_one_names_it() {
        let (main, store) = (site().await, site().await);
        main.publish(&[character("arthur", "1.0.0")]);
        store.publish(&[character("bublik", "1.0.0")]);
        store.paginate(None);
        main.name_feeds(json!([{ "url": store.url, "publisher": "duowave", "title": "DuoWave Store" }]));
        let fixture = fixture(FeedSource::Url(main.url.clone()), Placement::Pc);
        fixture.catalog.hold_languages(&["ru", "en"]);
        let view = fixture.catalog.view(true).await;
        assert_eq!(ids(&view), ["arthur", "bublik"], "{view:?}");
        assert_eq!(store.reads.load(Ordering::SeqCst), 0, "the store's feed itself is not read");
        assert!(!view.feeds[0].offline && view.feeds[0].count == 1, "{view:?}");
    }

    /// A station without the site in its reach takes the computer's pages and checks them itself: the index's signature
    /// with its own key, each file by its hash. A station before pages asks without them and gets the feed itself,
    /// read for it with its signature.
    #[tokio::test]
    async fn the_station_takes_the_pages_through_the_computer_and_checks_them_itself() {
        struct Computer(String);
        impl crate::plugins::controller::HomeLink for Computer {
            fn up(&self) -> Option<(String, String)> {
                Some((self.0.clone(), "pair-key".into()))
            }
        }
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let main = site().await;
        let (mut entry, archive) = character("arthur", "1.0.0");
        entry["locales"] = json!({ "en": { "title": "Arthur" } });
        main.publish(&[(entry, archive)]);
        sign_feed(&main, &keys);
        main.paginate(Some(&keys));
        let key = Some(keys.pk.to_base64());
        let computer = fixture_keyed(FeedSource::Url(main.url.clone()), Placement::Pc, key.clone());
        computer.catalog.hold_languages(&["ru", "en"]);
        assert_eq!(ids(&computer.catalog.view(true).await), ["arthur"]);
        let export = computer.catalog.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let home = format!("http://{}", listener.local_addr().unwrap());
        let router =
            Router::new().route(
                "/home/v1/catalog",
                get(move |axum::extract::Query(query): axum::extract::Query<BTreeMap<String, String>>| {
                    let catalog = export.clone();
                    async move {
                        axum::Json(catalog.export_for_station(query.get("pages").map(String::as_str)).await.unwrap())
                    }
                }),
            );
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

        let station = fixture_with(
            FeedSource::Url(main.url.clone()),
            Placement::StationServer,
            key,
            Some(Arc::new(Computer(home))),
        );
        station.catalog.hold_languages(&["ru", "en"]);
        main.down.store(true, Ordering::SeqCst);
        main.refuse.store(usize::MAX / 2, Ordering::SeqCst);
        let feed = station.catalog.feed(true).await.unwrap();
        assert!(feed.signed, "the index's signature holds with the station's own key");
        assert_eq!(languages_of(&feed, "arthur"), ["en"]);
        assert!(station.catalog.pages_dir().join(catalog_pages::INDEX).is_file());

        main.down.store(false, Ordering::SeqCst);
        main.refuse.store(0, Ordering::SeqCst);
        let older = computer.catalog.export_for_station(None).await.unwrap();
        assert!(older.get("pages").is_none() && older["feed"].is_string() && older["signature"].is_string(), "{older}");
    }

    /// A feed past the limit a gateway reads (17.12: the fourth wave of cards) keeps the copy before, and the event log
    /// has it once.
    #[tokio::test]
    async fn a_feed_past_the_limit_keeps_the_copy_before_and_is_in_the_event_log() {
        let site = site().await;
        site.publish(&[character("arthur", "1.0.0")]);
        let fixture = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        assert_eq!(ids(&fixture.catalog.view(true).await), ["arthur"]);
        let (mut big, archive) = character("bublik", "1.0.0");
        big["description"] = json!("x".repeat(MAX_FEED as usize));
        site.publish(&[character("arthur", "1.0.0"), (big, archive)]);
        let view = fixture.catalog.view(true).await;
        assert_eq!(ids(&view), ["arthur"]);
        assert!(view.problem.is_some(), "{view:?}");
        fixture.catalog.view(true).await;
        assert_eq!(refusals(&fixture), [json!("too_big")], "once a day");
    }
}
