//! The gateway's configuration: the environment (and `.env` files) read once at start into typed sections. The
//! variable names, defaults and meanings are the Node gateway's (`.env.example` documents them); a value that is
//! not one of the allowed ones stops the start with every problem listed, as Joi did.

pub mod data_dir;
mod env;

use std::path::PathBuf;

pub use env::Env;

use crate::core::capabilities::{is_capability, CapabilityName};
use data_dir::data_path;

/// The keys the catalog is signed with, built into the program the way the updates' are, apart from them (a leaked
/// catalog key gives no gateway release): minisign's `.pub` files one after another — the release key, then a reserve
/// kept offline for the day the release key is lost or leaks (docs/plans/key-rotation.md, «Ключ каталога»). A feed
/// signed by any of them is signed. PACKAGES_PUBKEY replaces them. Empty: no key — no code from the catalog.
pub const BUILT_IN_KEYS: &str = include_str!("../../../../gateway/packages.pub");

/// What to do at «critical» on the station.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PressureAction {
    /// The one switched on last falls asleep: unloaded, still on, and it wakes by itself once the memory is back
    /// (the owner's choice, 16.11.2026: «засыпает и само просыпается»). `disable`, the word before, means it too.
    Sleep,
    /// Only say so: the log and the panel.
    Warn,
}

impl PressureAction {
    pub fn parse(text: &str) -> Option<PressureAction> {
        match text.trim() {
            "sleep" | "disable" => Some(PressureAction::Sleep),
            "warn" => Some(PressureAction::Warn),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub app: AppConfig,
    pub gateway: GatewayConfig,
    pub speech: SpeechConfig,
    pub dialog: DialogConfig,
    pub skills: SkillsConfig,
    pub calls: CallsConfig,
    pub operations: OperationsConfig,
    pub voice_lab: VoiceLabConfig,
    pub updates: UpdatesConfig,
    pub models: ModelsConfig,
    /// Where the gateway runs (src/placement): the station's build, the home server, the pair's key.
    pub placement: PlacementConfig,
    /// The connectors the panel configures, as the environment gave them: their first values only.
    pub connectors: ConnectorsSeed,
    /// The plugins' packages and their limits (src/plugins).
    pub plugins: PluginsConfig,
    /// A MIDI keyboard for apps (src/midi).
    pub midi: MidiConfig,
    /// The home folder and what a person attaches to it (src/bus/providers/files, docs/plans/shared-folders.md).
    pub files: FilesConfig,
    /// DATA_DIR, when set: the one folder for everything written.
    pub data_dir: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct PluginsConfig {
    /// PACKAGES_DIR: the packages of every kind — plugins, apps, characters, themes — as `<id>/<version>/` with a
    /// manifest.json ($DATA_DIR/packages; data/packages without it).
    pub packages_dir: PathBuf,
    /// PLUGINS_DISABLED=1: the safe mode — the gateway runs without any plugin, whatever is switched on.
    pub disabled: bool,
    /// PLUGINS_IDLE_UNLOAD_S: a plugin's code leaves memory after this long without a call; the next call loads it
    /// again. Ten minutes on a computer, two on the station.
    pub idle_unload_s: u64,
    /// PACKAGES_FEED_URL: the packages' catalog (`catalog.json`) — our own built in at release
    /// (DUOWAVE_PACKAGES_FEED), another one here; `off`: the gateway never asks the network for it.
    pub feed_url: Option<String>,
    /// The catalog's last good copy and its previews ($DATA_DIR/packages-catalog; data/packages-catalog without it).
    pub catalog_dir: PathBuf,
    /// The workshop's drafts ($DATA_DIR/packages-dev; data/packages-dev without it): a plugin or a theme being written,
    /// one folder per id, installed into PACKAGES_DIR as a new version by the workshop's «Поставить».
    pub dev_dir: PathBuf,
    /// PACKAGES_PUBKEY: the catalog's signing keys (minisign, one per line), else those built in (`packages.pub`: the
    /// release key and the reserve, docs/plans/key-rotation.md). With them and a `catalog.json.minisig` that any of
    /// them signed, plugins and apps install from the catalog (docs/plans/plugins.md, stage 8); without, only packages
    /// without code do.
    pub catalog_key: Option<String>,
    /// PLUGINS_RESERVE_MB: the memory kept for the system and Alice, out of the plugins' budget (docs/plans/plugins.md,
    /// «Бюджет»). Not set — a sixth of the station's memory between 24 and 40 MB (`plugins::budget::reserve_mb`).
    pub reserve_mb: Option<u64>,
    /// PLUGINS_STORAGE_RESERVE_MB: the room on the disk kept for the gateway's own update. Not set — counted from the
    /// gateway's program (`PluginHost::storage_reserve_mb`: its growth and a floor, some 8 MB; the new version is tried
    /// from memory and takes the old one's place, docs/plans/station-update-space.md).
    pub storage_reserve_mb: Option<u64>,
    /// PLUGINS_PRESSURE_ACTION: `sleep` (default; `disable` is the word before: at «critical» on the station the app,
    /// else the plugin, switched on last falls asleep and wakes by itself once the memory is back) or `warn` (only the
    /// log and the panel) — the owner's decision 16.11.2026.
    pub pressure_action: PressureAction,
    /// PLUGINS_BUNDLED: the packages built into the gateway (packages/bundled.json) are laid out into PACKAGES_DIR at
    /// the start, on the first time switched on; `0` leaves them out and the built-in skills answer alone. Off in tests
    /// without a data folder of their own (`Config::for_tests`), which would lay them out into the working copy.
    pub bundled: bool,
    /// PLUGINS_SCHEDULES: plugins act by themselves in time (plugins/schedule.rs); `0` stops every rhythm and task,
    /// the jobs kept — the panel's switch «Расписания плагинов» does the same at runtime.
    pub schedules: bool,
    /// The gateway's own Node for the apps of `runtime: node` (src/apps/node.rs): NODE_DIR, where ours is kept
    /// ($DATA_DIR/node; data/node without it); DUOWAVE_NODE, a `node` of one's own that serves instead (the Docker
    /// image on Alpine carries its own); DUOWAVE_NODE_MIRROR, where Node's builds come from (nodejs.org).
    pub node_dir: PathBuf,
    pub own_node: Option<PathBuf>,
    pub node_mirror: Option<String>,
    /// MIRRORS: where else the extra feeds and the own sources may be asked (utils/mirrors.rs) — pairs «feed's address
    /// mirror's address», separated by `;`; `off`: none. Unset: the map a release carries (DUOWAVE_MIRRORS), if any.
    pub mirrors: Option<String>,
}

/// A MIDI keyboard for apps (docs/plans/midi.md).
#[derive(Debug, Clone)]
pub struct MidiConfig {
    /// MIDI: `0` — the gateway does not open keyboards at all, though its build can.
    pub enabled: bool,
    /// MIDI_REMOTE: `1` — a panel from outside home (through the tunnel) hears the keyboard too; the owner's decision 2
    /// (12.11.2026): no by default, the keyboard is heard only at home.
    pub remote: bool,
}

/// The home folder (docs/plans/shared-folders.md).
#[derive(Debug, Clone)]
pub struct FilesConfig {
    /// HOME_FILES: the home folder — a person's own folder, `~/DuoWave` in the desktop app; DATA_DIR/files/home
    /// without it, and always on the station.
    pub home: Option<PathBuf>,
    /// FOLDERS: `0` — nothing is attached and no drive is watched; the home folder itself stays.
    pub attach: bool,
}

impl PluginsConfig {
    /// The apps' history (docs/plans/package-history.md): beside the drafts — `$DATA_DIR/package-history`,
    /// `data/package-history` without it.
    pub fn history_dir(&self) -> PathBuf {
        self.dev_dir.with_file_name("package-history")
    }
}

/// The gateway's port when PORT is not set: an uncommon one, so it is free on most computers (80, 3000, 8080 rarely
/// are). The station dials whatever port its uniProxyUrl names, so nothing needs 80.
pub const DEFAULT_PORT: u16 = 7780;

/// Which machine runs the built-in agent, as AGENT_MACHINE names it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AgentMachineKind {
    /// Unset or `vm`: the one this system has by default.
    #[default]
    System,
    /// `container`: a sibling container on an internal network (deploy/server/agent.yaml).
    Container,
    /// `krun`: a machine of our own through libkrun, whichever the system's default is.
    Krun,
    /// `wslc`: a WSL container session, on Windows.
    Wslc,
}

impl AgentMachineKind {
    fn parse(text: &str) -> Option<AgentMachineKind> {
        match text {
            "" | "vm" => Some(AgentMachineKind::System),
            "container" => Some(AgentMachineKind::Container),
            "krun" => Some(AgentMachineKind::Krun),
            "wslc" => Some(AgentMachineKind::Wslc),
            _ => None,
        }
    }
}

/// Where the built-in agent's machine runs (crates/duowave-pc/src/own_agent; docs/plans/self-host.md, stage 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMachineConfig {
    /// AGENT_MACHINE. Every kind keeps the same contract (agent-box/README.md, «The machine's line»).
    pub kind: AgentMachineKind,
    /// AGENT_ADDRESS: the agent container's host name on that network; `agent` by default.
    pub address: String,
    /// AGENT_LISTEN: the one address the gateway takes the agent's door and proxy on. Unset: every address, and only
    /// the agent container's own addresses are let in.
    pub listen: Option<std::net::IpAddr>,
}

impl Default for AgentMachineConfig {
    fn default() -> Self {
        AgentMachineConfig { kind: AgentMachineKind::System, address: "agent".into(), listen: None }
    }
}

impl AgentMachineConfig {
    fn of(env: &Env) -> AgentMachineConfig {
        let address = env.get("AGENT_ADDRESS").map(str::trim).filter(|name| !name.is_empty());
        AgentMachineConfig {
            kind: env.get("AGENT_MACHINE").and_then(|kind| AgentMachineKind::parse(kind.trim())).unwrap_or_default(),
            address: address.unwrap_or("agent").to_string(),
            listen: env.get("AGENT_LISTEN").and_then(|address| address.trim().parse().ok()),
        }
    }

    /// What is wrong in its variables: a typo must not leave the agent off without a word.
    fn problems(env: &Env) -> Vec<String> {
        let mut problems = Vec::new();
        if env.get("AGENT_MACHINE").is_some_and(|kind| AgentMachineKind::parse(kind.trim()).is_none()) {
            problems.push("AGENT_MACHINE must be vm, container, krun or wslc".into());
        }
        let listen = env.get("AGENT_LISTEN").map(str::trim).filter(|address| !address.is_empty());
        if listen.is_some_and(|address| address.parse::<std::net::IpAddr>().is_err()) {
            problems.push("AGENT_LISTEN must be an IP address".into());
        }
        problems
    }
}

#[cfg(test)]
mod agent_machine_tests {
    use super::*;

    #[test]
    fn the_agents_machine_is_the_computers_own_unless_a_container_is_named() {
        let of =
            |pairs: &[(&str, &str)]| Config::load(&Env::from_pairs(pairs.iter().copied())).map(|c| c.app.agent_machine);
        assert_eq!(of(&[]).unwrap(), AgentMachineConfig::default());
        assert_eq!(of(&[("AGENT_MACHINE", "vm")]).unwrap(), AgentMachineConfig::default());
        let container = of(&[("AGENT_MACHINE", "container")]).unwrap();
        assert_eq!(container, AgentMachineConfig { kind: AgentMachineKind::Container, ..Default::default() });
        for (word, kind) in [("krun", AgentMachineKind::Krun), (" wslc ", AgentMachineKind::Wslc)] {
            assert_eq!(of(&[("AGENT_MACHINE", word)]).unwrap().kind, kind);
        }
        let named = of(&[("AGENT_MACHINE", "container"), ("AGENT_ADDRESS", " box "), ("AGENT_LISTEN", "172.30.0.2")]);
        assert_eq!(
            named.unwrap(),
            AgentMachineConfig {
                kind: AgentMachineKind::Container,
                address: "box".into(),
                listen: Some("172.30.0.2".parse().unwrap())
            }
        );
        let wrong = of(&[("AGENT_MACHINE", "contianer"), ("AGENT_LISTEN", "gateway")]).unwrap_err();
        assert!(wrong.problems.iter().any(|problem| problem.contains("AGENT_MACHINE")), "{:?}", wrong.problems);
        assert!(wrong.problems.iter().any(|problem| problem.contains("AGENT_LISTEN")), "{:?}", wrong.problems);
    }
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    /// BIND_ADDRESS: the one address the gateway listens on (its link's port too); unset — every address, as always.
    /// A pretend station listens on its own (docs/plans/pretend-stations.md).
    pub bind_address: Option<std::net::IpAddr>,
    /// DUOWAVE_WINDOW_KEY: the key the desktop app made at its start and gave its own window
    /// (docs/plans/onboarding-computer.md, part K): that window gets a session for this computer's owner without a
    /// password. Unset — no such window (a server, Docker, the speaker): the first setup asks for its password.
    pub window_key: Option<String>,
    /// Where the secrets' key is kept (src/secrets/keychain.rs): this Mac's Keychain in the desktop app on a Mac
    /// (DUOWAVE_MANAGED=desktop), a file beside the database elsewhere. SECRETS_KEY_PLACE=file brings the key back
    /// into its file, for a build that knows no Keychain; `keychain` asks for the Keychain on any Mac.
    pub secrets_in_keychain: bool,
    /// SECRETS_KEY_FILE: the secrets' key in a file of its own, apart from the database (docs/plans/self-host.md,
    /// stage 1): a server's disk outside the data volume, or a secret given to the container. Only read: missing,
    /// the gateway does not start, never a new key. Unset — beside the database, or in the Keychain.
    pub secrets_key_file: Option<PathBuf>,
    /// AGENT_BOX_FILE: the built-in agent's boxes from files built here (agent-box/build.sh), instead of the
    /// releases': for a hand check before a release. Several files with `:` between them; each says its box.
    /// DATA_DIR/.env may name it.
    pub agent_box_file: Option<PathBuf>,
    /// AGENT_MACHINE, AGENT_ADDRESS, AGENT_LISTEN: where the built-in agent's machine runs.
    pub agent_machine: AgentMachineConfig,
    /// NODE_ENV (kept for the name): development, production.
    pub env: String,
    pub port: u16,
    /// The port the station dials, when it is not PORT: Docker publishes the container's PORT on another port of the
    /// host (compose.yaml's GATEWAY_PORT), and the gateway cannot see that from inside (PUBLIC_PORT).
    pub public_port: Option<u16>,
    /// A second listener with TLS (HTTPS_PORT, TLS_CERT_FILE, TLS_KEY_FILE): the call page from a phone needs it.
    pub tls: Option<TlsConfig>,
    /// The hosts a request may name besides IPs and local names: ALLOWED_HOSTS and the public URLs' hosts.
    pub allowed_hosts: Vec<String>,
    /// The link's own TLS port on a computer that helps (LINK_PORT, src/helpers/link_serve.rs): PORT + 1 when unset
    /// (none when PORT is the last port), `0` an ephemeral one (tests), `off` none.
    pub link_port: Option<u16>,
    /// Proxies at another address than this computer that may hand the link on in plain HTTP (LINK_PROXY_FROM,
    /// CIDRs): only a proxy container's address on this machine, or a small compose network, as the link's requests and
    /// answers cross that hop unencrypted and any address in it may say whom a link came for (anything wider than a /24,
    /// an IPv6 /64, is warned of at the start). A proxy on this computer itself needs nothing.
    pub link_proxy_from: Vec<String>,
    /// WORK_SYSTEMS_POLL: the work systems that list their works (Claude Code run by hand, bb) are asked every minute
    /// for those begun by hand (docs/plans/work-systems.md). On by default; tests turn it off, so that a test never
    /// lists this computer's own sessions.
    pub poll_systems: bool,
    /// WORK_SYSTEMS_FIND: the programs of the systems that come with DuoWave (bb, T3 Code) are looked for on the
    /// search path, as an agent's are. On by default; tests turn it off, so that a test never runs or offers a
    /// program this computer happens to have: only a path set in the settings counts there.
    pub find_systems: bool,
    /// A new home takes its first language at the start (`locale::seed_first`). Off only in tests: they read the
    /// source's Russian texts, and the language is one for the whole process.
    pub first_language: bool,
}

#[derive(Debug, Clone)]
pub struct TlsConfig {
    pub port: u16,
    pub cert_file: PathBuf,
    pub key_file: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UniproxyMode {
    /// We answer the station: recognition, dialog, speech.
    Gateway,
    /// The station's session goes to Yandex; every frame is journaled.
    Relay,
}

impl UniproxyMode {
    pub fn as_str(self) -> &'static str {
        match self {
            UniproxyMode::Gateway => "gateway",
            UniproxyMode::Relay => "relay",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StationPairing {
    /// The first station is trusted, later ones wait for the admin.
    Tofu,
    Closed,
    Open,
}

#[derive(Debug, Clone)]
pub struct GatewayConfig {
    pub uniproxy_path: String,
    pub mode: UniproxyMode,
    /// Yandex's uniproxy: our speech session in gateway mode, the station's whole session in relay mode.
    pub yandex_url: String,
    /// Relay mode: ping Yandex this often and cut a connection that has not answered by the next ping; 0 = off.
    pub relay_ping_ms: u64,
    /// Our own session with Yandex: ping it this often and reopen it when silent until the next ping; 0 = off.
    pub yandex_ping_ms: u64,
    /// The station's own socket, in both modes: ping it this often, and cut it once the station has sent nothing at
    /// all (its own pings and the pongs to ours count) for three of these in a row — a connection left half-open by
    /// a reboot or a lost network, which otherwise stays «connected» until we happen to write into it; 0 = off.
    pub station_ping_ms: u64,
    /// Yandex's pushes go to the station (pass) or are only journaled (drop).
    pub yandex_pushes_pass: bool,
    /// For Yandex's response on the Yandex route, then between the frames of its speech.
    pub yandex_timeout_ms: u64,
    /// Wall-clock safety net per voice request; VAD normally ends it much earlier.
    pub max_utterance_ms: u64,
    /// How long, from its start, an answer may keep the station waiting for its speech (silence keeps the station
    /// from giving up); then its stream closes and its words follow later, through our push.
    pub answer_wait_max_ms: u64,
    /// How long after its start the words of such a deferred answer are still said; later they are dropped.
    pub deferred_max_ms: u64,
    /// Interim AsrResult while the station records; 0 turns them off.
    pub partial_interval_ms: u64,
    /// Recognise the command so far at most once per this much new audio; 0 turns it off.
    pub interim_interval_ms: u64,
    /// Speech VAD does not hear: recognise all audio after the wake word, on the fly and once more at the end.
    pub quiet_speech: bool,
    /// Quiet speech ends when its recognised text has not changed for this much audio.
    pub quiet_end_ms: u64,
    /// Speech VAD hears ends when its recognised text has not changed for this much audio (room noise VAD takes for
    /// speech); 0 leaves the end to VAD.
    pub unchanged_end_ms: u64,
    /// A stop and nothing else ends once the next interim result says it again, this much audio later; 0 waits for the
    /// end of speech.
    pub stop_end_ms: u64,
    pub recorder: RecorderConfig,
    pub debug_api: bool,
    /// The home networks (CIDR, "private"): HOME_NETWORKS, or its older name DEBUG_API_ALLOW. Their devices count as
    /// home: the panel without PANEL_REMOTE, the debug API, the station's HTTP, the first-run setup. «Сети дома» in the
    /// panel adds to them (operations/networks.rs, `HomeNetworks`; docs/plans/self-host.md, decision 6).
    pub debug_api_allow: Vec<String>,
    /// PANEL_REMOTE: the panel's sign-in and API answer from outside the home too.
    pub panel_remote: bool,
    pub station_pairing: StationPairing,
    /// How the gateway reaches a station's shell to connect it from the panel.
    pub station_ssh: StationSsh,
    pub session_events_limit: usize,
    pub tts: TtsConfig,
}

#[derive(Debug, Clone)]
pub struct StationSsh {
    pub port: u16,
    pub user: String,
    pub password: String,
}

#[derive(Debug, Clone)]
pub struct RecorderConfig {
    pub enabled: bool,
    pub dir: PathBuf,
    pub audio: bool,
    pub redact: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TtsProvider {
    Yandex,
    Mixed,
    Own,
    None,
}

impl TtsProvider {
    pub fn parse(value: &str) -> Option<TtsProvider> {
        match value {
            "yandex" => Some(TtsProvider::Yandex),
            "mixed" => Some(TtsProvider::Mixed),
            "own" => Some(TtsProvider::Own),
            "none" => Some(TtsProvider::None),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TtsProvider::Yandex => "yandex",
            TtsProvider::Mixed => "mixed",
            TtsProvider::Own => "own",
            TtsProvider::None => "none",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TtsConfig {
    /// Whose voice speaks in gateway mode (relay mode: Yandex's, always).
    pub provider: TtsProvider,
    /// Our engine, when configured (TTS_OWN_URL and the rest).
    pub own: Option<OwnSpeechConfig>,
    /// Empty: the session's default voice, which is Alice.
    pub voice: Option<String>,
    pub lang: String,
    /// For the connection and for each phrase: until audio starts, and between audio frames.
    pub timeout_ms: u64,
    /// Synthesis markup in our speech: on, it goes to Yandex's synthesis; off, it is taken out.
    pub markup: bool,
}

/// An OpenAI-compatible /audio/speech: tts-server/, OpenAI, …
#[derive(Debug, Clone)]
pub struct OwnSpeechConfig {
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub voice: String,
    /// wav or opus.
    pub format: String,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone)]
pub struct SpeechConfig {
    pub vad: VadConfig,
    pub endpoint: EndpointConfig,
    pub gain: GainConfig,
    pub asr: AsrConfig,
}

// The VAD's and the end of speech's settings are the hearing core's (crates/duowave-hearing).
pub use duowave_hearing::endpoint::EndpointConfig;
pub use duowave_hearing::vad::config::{VadConfig, VadEngine};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GainMode {
    Auto,
    Fixed,
}

#[derive(Debug, Clone)]
pub struct GainConfig {
    pub mode: GainMode,
    pub fixed_db: f64,
    pub max_db: f64,
    /// Auto mode: level of the loudest 32 ms window of the wake word after gain, dBFS RMS.
    pub target_dbfs: f64,
    /// Auto mode, a request without the wake word whose station has no wake word gain yet (its first since the
    /// database began, a wake word of our own only): this, not the maximum — at +40 dB room noise is speech for VAD.
    pub no_wake_word_db: f64,
}

#[derive(Debug, Clone)]
pub struct AsrConfig {
    /// openai (any OpenAI-compatible /audio/transcriptions), local (this computer's own engine) or none.
    pub enabled: bool,
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    /// ASR_LANGUAGE as the .env sets it: unset (None) — the household's language; blank — none, the model hears
    /// which for itself; a code — always that one (`speech::asr::wanted_language`).
    pub language: Option<String>,
    pub prompt: Option<String>,
    pub timeout_ms: u64,
    pub wake_words: Vec<String>,
    /// Recognition on this computer itself (src/speech/asr/local); None: the server at `base_url` recognises.
    pub local: Option<LocalAsrConfig>,
}

/// ASR_PROVIDER=local: GigaAM, Parakeet or Whisper as GGUF in a worker of this program (a build with local-asr).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAsrConfig {
    /// ASR_LOCAL_DIR, else DATA_DIR/speech: the models and the worker's log.
    pub dir: PathBuf,
    /// ASR_MODELS_MIRROR: a folder of the model files by name, asked before Hugging Face.
    pub mirror: Option<String>,
    /// ASR_LOCAL_GPU=0 keeps recognition on the processor.
    pub gpu: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogProvider {
    Anthropic,
    OpenAi,
    Echo,
    None,
}

impl DialogProvider {
    pub fn parse(value: &str) -> Option<DialogProvider> {
        match value {
            "anthropic" => Some(DialogProvider::Anthropic),
            "openai" => Some(DialogProvider::OpenAi),
            "echo" => Some(DialogProvider::Echo),
            "none" => Some(DialogProvider::None),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            DialogProvider::Anthropic => "anthropic",
            DialogProvider::OpenAi => "openai",
            DialogProvider::Echo => "echo",
            DialogProvider::None => "none",
        }
    }
}

pub const LLM_EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];

/// fast: short replies; smart: hard questions and the choice of a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelProfile {
    Fast,
    Smart,
}

/// When the station keeps listening without the wake word after an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenMode {
    Question,
    Always,
    Never,
}

#[derive(Debug, Clone)]
pub struct ModelPair {
    pub fast: String,
    pub smart: String,
}

#[derive(Debug, Clone)]
pub struct DialogConfig {
    pub provider: DialogProvider,
    /// LLM_MODEL: the model of both profiles unless they name their own.
    pub model: String,
    pub models: ModelPair,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    /// What Claude's SDK read from the environment itself, for the .env model only (never a panel provider):
    /// ANTHROPIC_API_KEY, else ANTHROPIC_AUTH_TOKEN (both go as the bearer token), and ANTHROPIC_BASE_URL.
    pub anthropic_key: Option<String>,
    pub anthropic_base_url: Option<String>,
    pub max_tokens: u32,
    /// WORKSHOP_MAX_TOKENS: the output limit of the workshop agent's turns, which write files; LLM_MAX_TOKENS is for
    /// spoken answers. A service that says its model's limit (DuoWave's list of models) is asked that instead.
    pub workshop_max_tokens: u32,
    /// Claude only: thinking depth (low, medium, high, xhigh, max).
    pub effort: String,
    /// Until the first phrase of the answer; the station gives up on a response after ~15 s.
    pub timeout_ms: u64,
    /// Read on every question, so edits apply without a restart. Empty: the built-in prompt.
    pub system_prompt_file: Option<PathBuf>,
    pub history_turns: usize,
    pub history_ttl_ms: u64,
    pub listen: ListenMode,
    pub early_response: bool,
    pub jingle: bool,
    pub hold_response_ms: u64,
    pub whisper_reply: bool,
}

#[derive(Debug, Clone)]
pub struct SkillsConfig {
    /// ROUTE_DEFAULT: own, yandex, off or a list (own,yandex).
    pub route_default: String,
    /// ROUTES: exceptions per capability, `radio=yandex;timers=own`.
    pub routes: String,
    pub unsupported_phrase: String,
    /// A Yandex dialog or our game takes follow-ups for this long after its last answer.
    pub continuation_ms: u64,
    /// Capabilities whose requests go to Yandex as the station's voice, not as our text.
    pub yandex_voice: Vec<CapabilityName>,
    /// The database, its key and the stored state; None keeps everything in memory (STATE_DIR set empty).
    pub state_dir: Option<PathBuf>,
    /// Our content, served at /media: radio.json, music/, tales/.
    pub content_dir: PathBuf,
    /// How the station reaches /media; None: the host it connects to for /uni.ws.
    pub media_base_url: Option<String>,
    /// MEDIA_TRANSCODE_ON_STATION=1: the gateway on the station may itself turn an AAC stream into MP3 for the
    /// station's player — the gateway's fallback for streams the station keeps silent on (docs/plans/plugins.md,
    /// decision 9, stage 5а; the station plays MP3 and HLS, not AAC, checked by voice 07.11.2026).
    ///
    /// Off by default, and only a guess so far: decoding AAC and encoding MP3 in real time may load the station's weak
    /// processor and compete with Alice's own voice processing (echo cancelling, the spotter). Off, the station's
    /// gateway leaves transcoding to the computer (its home server) or skips the AAC station. Passing a stream through
    /// unchanged is cheap (tens of KB/s) and needs no flag. On a computer the flag means nothing: it may always
    /// transcode.
    ///
    /// For the panel: when transcoding exists, a `media.transcode` row in core/availability.rs reads this flag, and
    /// «Что доступно» says «на колонке: нет — большая нагрузка» while it is off.
    /// To decide: measure the station's processor and memory while it plays an AAC stream through its gateway.
    pub transcode_on_station: bool,
    /// The forecast's services; the usual place is the panel's (src/connectors).
    pub weather: WeatherConfig,
}

#[derive(Debug, Clone)]
pub struct WeatherConfig {
    pub forecast_url: String,
    pub geocode_url: String,
}

/// Home Assistant as the skills and the checks use it: set up in the panel (src/connectors).
#[derive(Clone, PartialEq, Eq)]
pub struct HomeAssistantConfig {
    pub url: String,
    pub token: String,
}

impl std::fmt::Debug for HomeAssistantConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HomeAssistantConfig").field("url", &self.url).field("token", &Hidden).finish()
    }
}

/// What a secret prints as: a log line or a panic never carries one.
struct Hidden;

impl std::fmt::Debug for Hidden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("•••")
    }
}

#[derive(Debug, Clone)]
pub struct CallsConfig {
    pub station_name: String,
    /// CALLS_STATION_MIC_PORT: where station clients bridge the station's audio service; None: none.
    pub station_mic_port: Option<u16>,
    /// Where the bot keeps the voice messages it receives (content/messages). The bot and the bridges themselves are
    /// set up in the panel (src/connectors).
    pub telegram_inbox: PathBuf,
}

/// The SIP bridge (Asterisk ARI) as the calls use it: set up in the panel (src/connectors).
#[derive(Clone, PartialEq, Eq)]
pub struct SipConfig {
    pub url: String,
    pub user: String,
    pub password: String,
    pub app: String,
    pub rtp_host: String,
    pub rtp_port: u16,
    /// Names (lowercase) to numbers.
    pub contacts: Contacts,
}

impl std::fmt::Debug for SipConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SipConfig")
            .field("url", &self.url)
            .field("user", &self.user)
            .field("password", &Hidden)
            .field("app", &self.app)
            .field("rtp_host", &self.rtp_host)
            .field("rtp_port", &self.rtp_port)
            .field("contacts", &self.contacts.len())
            .finish()
    }
}

/// Names (lowercase) to numbers or chat ids, in the order the variable lists them, as the TS Record kept them:
/// lookups take the first that fits.
pub type Contacts = Vec<(String, String)>;

/// Telegram's Bot API: the calls' bot (src/calls/telegram.rs) and the panel's «Проверить» of it (src/connectors).
pub const TELEGRAM_API: &str = "https://api.telegram.org";

/// The Telegram bot as the calls and the alerts use it: set up in the panel (src/connectors).
#[derive(Clone, PartialEq, Eq)]
pub struct TelegramConfig {
    pub token: String,
    /// Names (lowercase) to chat ids.
    pub contacts: Contacts,
    pub inbox_dir: PathBuf,
    /// Where the station watch sends its alerts: a contact's chat or any other.
    pub alert_chat: Option<String>,
}

impl std::fmt::Debug for TelegramConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TelegramConfig")
            .field("token", &Hidden)
            .field("contacts", &self.contacts.len())
            .field("inbox_dir", &self.inbox_dir)
            .field("alert_chat", &self.alert_chat.as_ref().map(|_| Hidden))
            .finish()
    }
}

/// The LiveKit room as the calls use it: set up in the panel (src/connectors).
#[derive(Clone, PartialEq, Eq)]
pub struct LiveKitConfig {
    pub url: String,
    pub public_url: Option<String>,
    pub page_url: Option<String>,
    pub api_key: String,
    pub api_secret: String,
    pub room: String,
}

impl std::fmt::Debug for LiveKitConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveKitConfig")
            .field("url", &self.url)
            .field("public_url", &self.public_url)
            .field("page_url", &self.page_url)
            .field("api_key", &Hidden)
            .field("api_secret", &Hidden)
            .field("room", &self.room)
            .finish()
    }
}

/// The connectors the panel configures (src/connectors), as the environment gave them. Only their first values: at
/// a start the database has no row for one (a fresh install, the first start of this version), its values here move
/// in once; after that the panel's win and these are not read. Nothing else reads this.
#[derive(Debug, Clone, Default)]
pub struct ConnectorsSeed {
    pub home_assistant: Option<HomeAssistantConfig>,
    /// TELEGRAM_BOT_TOKEN and TELEGRAM_CONTACTS; ALERT_TELEGRAM_CHAT as its alert chat.
    pub telegram: Option<TelegramConfig>,
    pub livekit: Option<LiveKitConfig>,
    pub sip: Option<SipConfig>,
    /// WEATHER_LOCATION.
    pub weather_location: Option<String>,
    /// NEWS_FEEDS: RSS or Atom feeds.
    pub news_feeds: Vec<String>,
    /// The connectors' variables set in the environment: the log and the panel say which lines are left to remove.
    pub set: Vec<&'static str>,
}

/// The variables of the connectors the panel configures: the seed reads them, the panel names those left.
pub const CONNECTOR_VARIABLES: &[&str] = &[
    "HA_URL",
    "HA_TOKEN",
    "TELEGRAM_BOT_TOKEN",
    "TELEGRAM_CONTACTS",
    "ALERT_TELEGRAM_CHAT",
    "LIVEKIT_URL",
    "LIVEKIT_PUBLIC_URL",
    "LIVEKIT_PAGE_URL",
    "LIVEKIT_API_KEY",
    "LIVEKIT_API_SECRET",
    "LIVEKIT_ROOM",
    "ARI_URL",
    "ARI_USER",
    "ARI_PASSWORD",
    "ARI_APP",
    "SIP_RTP_HOST",
    "SIP_RTP_PORT",
    "SIP_CONTACTS",
    "WEATHER_LOCATION",
    "NEWS_FEEDS",
];

#[derive(Debug, Clone)]
pub struct OperationsConfig {
    /// STATION_OFFLINE_ALERT_MIN: tell when no station has been connected this long; 0 turns it off.
    pub offline_alert_ms: u64,
    /// A macOS notification on this Mac.
    pub notify: bool,
    pub webhook_url: Option<String>,
    /// RECORDER_RETENTION_DAYS: days of journals and audio kept; 0 keeps everything. Two on the station.
    pub retention_days: u64,
    /// RECORDER_MAX_MB: the whole journal at most this big, in bytes; 0 is no cap. 10 MB on the station, whose
    /// /data has some 60 MB (src/operations/retention.rs).
    pub journal_cap: u64,
}

#[derive(Debug, Clone)]
pub struct VoiceLabConfig {
    /// VOICE_LAB_DIR: the takes and the voices — people's voices, never in git.
    pub dir: PathBuf,
    /// VOICE_LAB_RUNTIME_DIR: the engines' environments and weights.
    pub runtime_dir: PathBuf,
    /// clone-server: the voice server and the imprint job.
    pub server_dir: PathBuf,
    pub bench_dir: Option<PathBuf>,
    pub timeout_ms: u64,
    pub reserve_mb: Option<u64>,
    pub servers: CloneServers,
}

#[derive(Debug, Clone)]
pub struct CloneServers {
    pub omnivoice: String,
    pub cosyvoice3: String,
    pub voxcpm: String,
    pub voxtream3: String,
}

/// New in the Rust gateway: where it learns of a new version (src/updates).
#[derive(Debug, Clone)]
pub struct UpdatesConfig {
    /// UPDATE_FEED_URL: the release's latest.json; None: no checks (the build's own feed when it has one).
    pub feed_url: Option<String>,
    /// UPDATE_CHECK_HOURS: how often to look (hourly by default: releases come several a day); 0 checks only when asked.
    pub check_hours: u64,
    /// UPDATE_PUBKEY: the minisign keys updates are signed with (one per line), when not those built in.
    pub public_key: Option<String>,
    /// UPDATE_AUTO_CRITICAL: an urgent release (the feed's critical_below) installs by itself, without «Обновить»,
    /// where the gateway installs its own updates; false leaves it to a click like any other. On by default.
    pub auto_critical: bool,
    /// LANGUAGE_PACKS_URL: where the language packs of every kind come from beside the built-in `ru` and `en`
    /// (docs/plans/multilingual-speech.md); `off`: never. Not set: ours in a release build (one with the packages'
    /// feed built in), none in a local build or a test.
    pub language_packs_url: Option<String>,
}

/// Where the gateway runs (src/placement, docs/plans/station-placement.md).
#[derive(Debug, Clone, Default)]
pub struct PlacementConfig {
    /// STATION_PAYLOAD_FILE: the station's build (duowave-station-aarch64.tar.gz, its .sig beside it) when this
    /// computer's build does not carry one.
    pub station_payload_file: Option<PathBuf>,
    /// HOME_SERVER_URL, HOME_SERVER_KEY: the station's gateway leans on the computer at this address with this key
    /// (the first values of the «Домашний сервер» connector; the panel changes them).
    pub home_server_url: Option<String>,
    pub home_server_key: Option<String>,
    /// PEER_KEY: the key the computer reaches the station's gateway with (the station's .env, written at install).
    pub peer_key: Option<String>,
    /// DUOWAVE_MANAGED: who installs this gateway's updates — desktop, docker, home-assistant, pc, yam, yse.
    pub managed_by: Option<String>,
    /// DUOWAVE_ROLE=station: a computer's build plays the station's gateway (its role, its placement) — to try the
    /// pair on one computer and in the tests. Unset: the build's own.
    pub role: Option<String>,
    /// DUOWAVE_PRETEND: a pretend station or the Turbo that tries it, on one Mac (docs/plans/pretend-stations.md).
    pub pretend: Option<PretendConfig>,
    /// HUB_PLACE: where this gateway runs as the hub — home, own (the server recipes), cloud —; unset: `cloud` in
    /// DuoWave's cloud (DUOWAVE_MANAGED=cloud), else home (docs/plans/self-host.md, 2.4). The setting `hub_place`
    /// says it once set.
    pub hub_place: crate::core::helpers::HubPlace,
}

/// What a pretend station is, or the test Turbo beside the pretend stations (docs/plans/pretend-stations.md). Unset —
/// none of it: the gateway is what it always was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PretendConfig {
    /// DUOWAVE_PRETEND: `station` (with DUOWAVE_ROLE=station) or `turbo`.
    pub kind: PretendKind,
    /// DUOWAVE_PRETEND_ADDRESS: its own address on the Mac's loopback (10.77.0.x). A station listens on it; both leave
    /// from it for the other pretend addresses (its /24), so each sees the other at its own address.
    pub address: std::net::Ipv4Addr,
    /// DUOWAVE_PRETEND_NAME: the name its mDNS answer gives («Кухня»).
    pub name: String,
    /// DUOWAVE_PRETEND_STATIONS: the only addresses the station search asks (mDNS, unicast) — never the home network.
    pub stations: Vec<std::net::Ipv4Addr>,
    /// DUOWAVE_PRETEND_SAY=1: a pretend station says its join codes with the Mac's voice (`say`) too.
    pub say: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PretendKind {
    Station,
    Turbo,
}

impl PretendConfig {
    fn of(env: &Env) -> Option<PretendConfig> {
        let kind = match env.get("DUOWAVE_PRETEND")? {
            "station" => PretendKind::Station,
            "turbo" => PretendKind::Turbo,
            _ => return None,
        };
        let address = env.get("DUOWAVE_PRETEND_ADDRESS")?.trim().parse().ok()?;
        let stations = env.list("DUOWAVE_PRETEND_STATIONS", &[]).iter().filter_map(|one| one.parse().ok()).collect();
        Some(PretendConfig {
            kind,
            address,
            name: env.optional("DUOWAVE_PRETEND_NAME").unwrap_or_else(|| "Колонка".to_string()),
            stations,
            say: env.flag("DUOWAVE_PRETEND_SAY", false),
        })
    }

    /// Whether a pretend station's.
    pub fn is_station(&self) -> bool {
        self.kind == PretendKind::Station
    }

    /// Whether `ip` is another pretend address: its /24, not itself.
    pub fn near(&self, ip: std::net::Ipv4Addr) -> bool {
        ip != self.address && ip.octets()[..3] == self.address.octets()[..3]
    }
}

/// The local models (src/models): where the voices the gateway downloads go.
#[derive(Debug, Clone)]
pub struct ModelsConfig {
    /// TTS_MODELS_DIR: the voices' folder, the one the voice server reads ($DATA_DIR/voices; beside the working copy
    /// tts-server/models).
    pub tts_dir: PathBuf,
    /// MAC_DEPLOY_DIR: the macOS run scripts' folder (deploy/macos), for restarting the model servers when the
    /// gateway itself runs from elsewhere than the working copy — the desktop app's bundle. None: the working
    /// folder's own deploy/macos.
    pub mac_deploy_dir: Option<PathBuf>,
    /// The open Piper registry the voice catalog fills from: every voice of rhasspy/piper-voices on HuggingFace, a
    /// page of the tree at a time (no variable: tests give their own).
    pub piper_registry: String,
    /// The own voice's server set up and kept by the app itself (src/speech/tts/managed.rs): in the desktop app
    /// when TTS_OWN_URL names no other server. None: a server of one's own, or none.
    pub tts_managed: Option<ManagedTtsConfig>,
}

/// Where the app keeps the own voice's server: its environments and logs (TTS_MANAGED_DIR, else DATA_DIR/speech/tts),
/// Piper's environment on a short path (TTS_PIPER_DIR, else ~/.duowave, in Windows %LOCALAPPDATA%\duowave: espeak-ng
/// in Piper keeps its data's path in 160 bytes), and the port it listens on, on this computer only (8091).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedTtsConfig {
    pub dir: PathBuf,
    pub piper_root: PathBuf,
    pub port: u16,
}

#[derive(Debug, thiserror::Error)]
#[error("configuration: {}", .problems.join("; "))]
pub struct ConfigError {
    pub problems: Vec<String>,
}

impl Config {
    /// The process environment and the .env files.
    pub fn from_process() -> Result<Config, ConfigError> {
        Config::load(&Env::from_process())
    }

    /// The configuration from these variables, or every value that is not allowed.
    pub fn load(env: &Env) -> Result<Config, ConfigError> {
        let problems = validate(env);
        if !problems.is_empty() {
            return Err(ConfigError { problems });
        }
        Ok(build(env))
    }

    /// The defaults with these variables on top: tests. Never fails; invalid values fall back. A test without a data
    /// folder of its own (no DATA_DIR, no PACKAGES_DIR) gets no built-in packages unless it asks (PLUGINS_BUNDLED=1):
    /// they would go into the working copy's data/packages, shared by every test running beside it.
    pub fn for_tests(env: &Env) -> Config {
        let mut config = build(env);
        if env.get("DATA_DIR").is_none() && env.get("PACKAGES_DIR").is_none() {
            config.plugins.bundled = env.flag("PLUGINS_BUNDLED", false);
        }
        // A served test computer binds its link port beside its main one: a free one, never PORT + 1 — the port of
        // the gateway that runs on this machine.
        if env.get("LINK_PORT").is_none() {
            config.app.link_port = Some(0);
        }
        // A test lists none of this computer's own sessions (Claude Code run by hand).
        if env.get("WORK_SYSTEMS_POLL").is_none() {
            config.app.poll_systems = false;
        }
        if env.get("WORK_SYSTEMS_FIND").is_none() {
            config.app.find_systems = false;
        }
        config.app.first_language = false;
        // A test's session journals stay in memory unless it names where they go: the default `data/sessions` is
        // relative to the working folder, and the test runs from gateway/ wrote them into the repository (six of them
        // reached the 0.18.0 tree, 22.11; 12d9c10a).
        if ["RECORDER_ENABLED", "RECORDER_DIR", "DATA_DIR"].iter().all(|name| env.get(name).is_none()) {
            config.gateway.recorder.enabled = false;
        }
        config
    }
}

fn build(env: &Env) -> Config {
    let content_dir = env.get("CONTENT_DIR").map(PathBuf::from).unwrap_or_else(|| data_path(env, "content", "content"));
    let mac_deploy = env.get("MAC_DEPLOY_DIR").map(str::trim).filter(|dir| !dir.is_empty()).map(PathBuf::from);
    // The own voice's server is the app's own in the desktop app, unless the .env names another (TTS_OWN_URL).
    let tts_managed = (env.get("DUOWAVE_MANAGED") == Some("desktop") && env.get("TTS_OWN_URL").is_none()).then(|| {
        let dir = env
            .get("TTS_MANAGED_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| data_path(env, "speech/tts", "data/speech/tts"));
        let short = if cfg!(windows) {
            env.get("LOCALAPPDATA").map(|local| PathBuf::from(local).join("duowave"))
        } else {
            env.get("HOME").map(|home| PathBuf::from(home).join(".duowave"))
        };
        let piper_root = env.get("TTS_PIPER_DIR").map(PathBuf::from).or(short).unwrap_or_else(|| dir.clone());
        ManagedTtsConfig { dir, piper_root, port: 8091 }
    });
    let threshold = env.number("VAD_THRESHOLD", 0.5);
    let media_base_url =
        env.get("MEDIA_BASE_URL").map(|url| url.trim_end_matches('/').to_string()).filter(|url| !url.is_empty());
    let port =
        env.get("PORT").and_then(|port| port.trim().parse().ok()).filter(|port| *port > 0).unwrap_or(DEFAULT_PORT);
    let mut allowed_hosts: Vec<String> =
        env.list("ALLOWED_HOSTS", &[]).into_iter().map(|name| name.to_ascii_lowercase()).collect();
    // LiveKit's public and page hosts are the panel's (src/connectors): the Host check takes them as they change.
    if let Some(host) = env.get("MEDIA_BASE_URL").and_then(host_of_url) {
        allowed_hosts.push(host);
    }
    Config {
        data_dir: env.get("DATA_DIR").map(str::trim).filter(|root| !root.is_empty()).map(PathBuf::from),
        app: AppConfig {
            bind_address: env.get("BIND_ADDRESS").and_then(|address| address.trim().parse().ok()).or_else(|| {
                // A pretend station listens on its own address alone: several of them share the Mac.
                PretendConfig::of(env).filter(PretendConfig::is_station).map(|pretend| pretend.address.into())
            }),
            window_key: env.get("DUOWAVE_WINDOW_KEY").map(str::trim).filter(|key| key.len() >= 32).map(str::to_string),
            secrets_in_keychain: cfg!(target_os = "macos")
                && match env.get("SECRETS_KEY_PLACE").map(str::trim) {
                    Some("file") => false,
                    Some("keychain") => true,
                    _ => env.get("DUOWAVE_MANAGED") == Some("desktop"),
                },
            secrets_key_file: env
                .get("SECRETS_KEY_FILE")
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from),
            agent_box_file: env.get("AGENT_BOX_FILE").map(str::trim).filter(|path| !path.is_empty()).map(PathBuf::from),
            agent_machine: AgentMachineConfig::of(env),
            env: env.string("NODE_ENV", "development"),
            port,
            public_port: env.get("PUBLIC_PORT").and_then(|port| port.trim().parse().ok()).filter(|port| *port > 0),
            tls: match (env.get("TLS_CERT_FILE"), env.get("TLS_KEY_FILE")) {
                (Some(cert), Some(key)) => Some(TlsConfig {
                    port: env.integer("HTTPS_PORT", 443) as u16,
                    cert_file: PathBuf::from(cert),
                    key_file: PathBuf::from(key),
                }),
                _ => None,
            },
            allowed_hosts,
            link_port: match env.get("LINK_PORT").map(str::trim) {
                None | Some("") => port.checked_add(1),
                Some("off") => None,
                Some(given) => given.parse().ok(),
            },
            link_proxy_from: env.list("LINK_PROXY_FROM", &[]),
            poll_systems: env.flag("WORK_SYSTEMS_POLL", true),
            find_systems: env.flag("WORK_SYSTEMS_FIND", true),
            first_language: true,
        },
        gateway: GatewayConfig {
            uniproxy_path: socket_path(&env.string("UNIPROXY_PATH", "/uni.ws")),
            mode: if env.get("UNIPROXY_MODE") == Some("gateway") { UniproxyMode::Gateway } else { UniproxyMode::Relay },
            yandex_url: env.string("YANDEX_UNIPROXY_URL", "wss://uniproxy.alice.yandex.net/uni.ws"),
            relay_ping_ms: env.integer("RELAY_PING_MS", 15_000),
            yandex_ping_ms: env.integer("YANDEX_PING_MS", 15_000),
            station_ping_ms: env.integer("STATION_PING_MS", 15_000),
            yandex_pushes_pass: env.get("YANDEX_PUSHES") != Some("drop"),
            yandex_timeout_ms: env.integer("YANDEX_TIMEOUT_MS", 10_000),
            max_utterance_ms: env.integer("VOICE_MAX_UTTERANCE_MS", 20_000),
            answer_wait_max_ms: env.integer("ANSWER_WAIT_MAX_MS", 45_000),
            deferred_max_ms: env.integer("DEFERRED_MAX_MS", 300_000),
            partial_interval_ms: env.integer("ASR_PARTIAL_INTERVAL_MS", 300),
            interim_interval_ms: env.integer("ASR_INTERIM_INTERVAL_MS", 500),
            quiet_speech: env.flag("ASR_QUIET_SPEECH", true),
            quiet_end_ms: env.integer("ASR_QUIET_END_MS", 2000),
            unchanged_end_ms: env.integer("ASR_UNCHANGED_END_MS", 2000),
            stop_end_ms: env.integer("ASR_STOP_END_MS", 400),
            recorder: RecorderConfig {
                enabled: env.flag("RECORDER_ENABLED", true),
                dir: env
                    .get("RECORDER_DIR")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| data_path(env, "sessions", "data/sessions")),
                audio: env.flag("RECORDER_AUDIO", false),
                redact: env.flag("RECORDER_REDACT", true),
            },
            debug_api: env.flag("DEBUG_API_ENABLED", false),
            debug_api_allow: match env.get("HOME_NETWORKS") {
                Some(_) => env.list("HOME_NETWORKS", &["private"]),
                None => env.list("DEBUG_API_ALLOW", &["private"]),
            },
            panel_remote: env.flag("PANEL_REMOTE", false),
            station_pairing: match env.get("STATION_PAIRING") {
                Some("open") => StationPairing::Open,
                Some("closed") => StationPairing::Closed,
                _ => StationPairing::Tofu,
            },
            station_ssh: StationSsh {
                port: env.integer("STATION_SSH_PORT", 2222) as u16,
                user: env.string("STATION_SSH_USER", "root"),
                password: env.raw("STATION_SSH_PASSWORD").unwrap_or("").to_string(),
            },
            session_events_limit: env
                .get("SESSION_EVENTS_LIMIT")
                .and_then(|n| n.parse().ok())
                .filter(|n| *n > 0)
                .unwrap_or(500),
            tts: TtsConfig {
                provider: env.get("TTS_PROVIDER").and_then(TtsProvider::parse).unwrap_or(TtsProvider::Yandex),
                // Без TTS_OWN_URL свой голос «не настроен» — но там, где лежат mac-скрипты запуска
                // (MAC_DEPLOY_DIR), сервер стартует из пульта, и он считается настроенным на их
                // фиксированный порт: у новой установки флоу не упирается в непрописанную переменную.
                // In the desktop app the server is the app's own (src/speech/tts/managed.rs): set up by itself, on
                // the same fixed port.
                own: env
                    .get("TTS_OWN_URL")
                    .or_else(|| tts_managed.as_ref().map(|_| "http://127.0.0.1:8091/v1"))
                    .or_else(|| mac_deploy.as_ref().map(|_| "http://127.0.0.1:8091/v1"))
                    .map(|url| OwnSpeechConfig {
                        base_url: url.to_string(),
                        api_key: env.optional("TTS_OWN_API_KEY"),
                        model: env.string("TTS_OWN_MODEL", "silero"),
                        voice: env.string("TTS_OWN_VOICE", "xenia"),
                        format: if env.get("TTS_OWN_FORMAT") == Some("opus") { "opus".into() } else { "wav".into() },
                        timeout_ms: env.integer("TTS_OWN_TIMEOUT_MS", 8000),
                    }),
                voice: env.optional("TTS_VOICE"),
                lang: env.string("TTS_LANG", "ru-RU"),
                timeout_ms: env.integer("TTS_TIMEOUT_MS", 5000),
                markup: env.flag("TTS_MARKUP", false),
            },
        },
        dialog: dialog(env),
        skills: SkillsConfig {
            route_default: env.string("ROUTE_DEFAULT", "own,yandex"),
            routes: env.raw("ROUTES").unwrap_or("").to_string(),
            unsupported_phrase: env.string("UNSUPPORTED_PHRASE", "Этого я пока не умею."),
            continuation_ms: env.integer("DIALOG_CONTINUATION_S", 120) * 1000,
            yandex_voice: env.list("YANDEX_VOICE", &[]).iter().filter_map(|name| is_capability(name)).collect(),
            state_dir: match env.raw("STATE_DIR") {
                None => Some(data_path(env, "state", "data/state")),
                Some("") => None,
                Some(dir) => Some(PathBuf::from(dir)),
            },
            content_dir: content_dir.clone(),
            media_base_url,
            transcode_on_station: env.flag("MEDIA_TRANSCODE_ON_STATION", false),
            weather: WeatherConfig {
                forecast_url: env.string("WEATHER_FORECAST_URL", "https://api.open-meteo.com/v1/forecast"),
                geocode_url: env.string("WEATHER_GEOCODE_URL", "https://geocoding-api.open-meteo.com/v1/search"),
            },
        },
        connectors: connectors_seed(env, &content_dir),
        plugins: PluginsConfig {
            packages_dir: env
                .get("PACKAGES_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| data_path(env, "packages", "data/packages")),
            disabled: env.flag("PLUGINS_DISABLED", false),
            idle_unload_s: env.integer("PLUGINS_IDLE_UNLOAD_S", if cfg!(feature = "station") { 120 } else { 600 }),
            feed_url: env.optional("PACKAGES_FEED_URL").map(|url| url.trim().to_string()),
            catalog_dir: data_path(env, "packages-catalog", "data/packages-catalog"),
            dev_dir: data_path(env, "packages-dev", "data/packages-dev"),
            catalog_key: env
                .optional("PACKAGES_PUBKEY")
                .filter(|keys| !keys.trim().is_empty())
                .or_else(|| Some(BUILT_IN_KEYS.to_string()))
                .filter(|keys| !keys.trim().is_empty()),
            reserve_mb: env.get("PLUGINS_RESERVE_MB").and_then(|value| value.trim().parse::<u64>().ok()),
            storage_reserve_mb: env
                .get("PLUGINS_STORAGE_RESERVE_MB")
                .and_then(|value| value.trim().parse::<u64>().ok()),
            pressure_action: env
                .optional("PLUGINS_PRESSURE_ACTION")
                .and_then(|action| PressureAction::parse(&action))
                .unwrap_or(PressureAction::Sleep),
            bundled: env.flag("PLUGINS_BUNDLED", true),
            schedules: env.flag("PLUGINS_SCHEDULES", true),
            node_dir: env.get("NODE_DIR").map(PathBuf::from).unwrap_or_else(|| data_path(env, "node", "data/node")),
            own_node: env.optional("DUOWAVE_NODE").filter(|path| !path.trim().is_empty()).map(PathBuf::from),
            node_mirror: env.optional("DUOWAVE_NODE_MIRROR").filter(|url| !url.trim().is_empty()),
            mirrors: env.optional("MIRRORS").filter(|map| !map.trim().is_empty()),
        },
        midi: MidiConfig { enabled: env.flag("MIDI", true), remote: env.flag("MIDI_REMOTE", false) },
        files: FilesConfig {
            home: env.get("HOME_FILES").map(str::trim).filter(|home| !home.is_empty()).map(PathBuf::from),
            attach: env.flag("FOLDERS", true),
        },
        voice_lab: VoiceLabConfig {
            dir: env
                .get("VOICE_LAB_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| data_path(env, "voice-lab", "data/voice-lab")),
            runtime_dir: env
                .get("VOICE_LAB_RUNTIME_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| data_path(env, "clone-runtime", "clone-server/runtime")),
            server_dir: PathBuf::from("clone-server"),
            bench_dir: match env.raw("VOICE_LAB_BENCH_DIR") {
                Some("") => None,
                Some(dir) => Some(PathBuf::from(dir)),
                None => Some(PathBuf::from("../self-voice-tests")),
            },
            timeout_ms: env.integer("CLONE_TIMEOUT_MS", 30_000),
            reserve_mb: env.get("VOICE_LAB_RESERVE_MB").map(|_| env.integer("VOICE_LAB_RESERVE_MB", 0)),
            servers: clone_servers(env.raw("VOICE_LAB_SERVER_URLS").unwrap_or("")),
        },
        operations: OperationsConfig {
            offline_alert_ms: env.integer("STATION_OFFLINE_ALERT_MIN", 5) * 60_000,
            notify: env.flag("ALERT_MACOS_NOTIFY", cfg!(target_os = "macos")),
            webhook_url: env.optional("ALERT_WEBHOOK_URL"),
            retention_days: env.integer("RECORDER_RETENTION_DAYS", if cfg!(feature = "station") { 2 } else { 7 }),
            journal_cap: env.integer("RECORDER_MAX_MB", if cfg!(feature = "station") { 10 } else { 0 }) * 1_048_576,
        },
        calls: CallsConfig {
            station_name: env.string("CALLS_STATION_NAME", "Колонка"),
            station_mic_port: match env.raw("CALLS_STATION_MIC_PORT") {
                Some("") => None,
                _ => Some(env.integer("CALLS_STATION_MIC_PORT", 9851) as u16),
            },
            telegram_inbox: content_dir.join("messages"),
        },
        speech: SpeechConfig {
            vad: VadConfig {
                engine: if env.get("VAD_ENGINE") == Some("energy") { VadEngine::Energy } else { VadEngine::Silero },
                model_path: PathBuf::from(env.string("VAD_MODEL_PATH", "assets/silero_vad.onnx")),
                energy_threshold_dbfs: env.number("VAD_ENERGY_THRESHOLD_DBFS", -40.0),
                turn_model_path: PathBuf::from(env.string("TURN_MODEL_PATH", "assets/smart-turn-v3.2-cpu.onnx")),
            },
            endpoint: EndpointConfig {
                threshold,
                neg_threshold: (threshold - 0.15).max(0.01),
                guard_ms: env.integer("VAD_GUARD_MS", 320),
                speech_start_ms: env.integer("VAD_SPEECH_START_MS", 96),
                end_silence_ms: env.integer("VAD_END_SILENCE_MS", 700),
                no_speech_ms: env.integer("VAD_NO_SPEECH_MS", 5000),
                max_speech_ms: env.integer("VAD_MAX_SPEECH_MS", 15_000),
            },
            gain: gain(env),
            asr: AsrConfig {
                enabled: env.get("ASR_PROVIDER") != Some("none"),
                base_url: env.string("ASR_BASE_URL", "http://127.0.0.1:8090/v1"),
                api_key: env.optional("ASR_API_KEY"),
                model: env.string("ASR_MODEL", "gigaam-v3"),
                language: env.raw("ASR_LANGUAGE").map(|language| language.trim().to_string()),
                prompt: env.optional("ASR_PROMPT"),
                timeout_ms: env.integer("ASR_TIMEOUT_MS", 8000),
                wake_words: env.list("WAKE_WORDS", &["алиса", "яндекс"]),
                local: local_asr(env),
            },
        },
        updates: UpdatesConfig {
            feed_url: env.optional("UPDATE_FEED_URL"),
            check_hours: env.integer("UPDATE_CHECK_HOURS", 1),
            public_key: env.optional("UPDATE_PUBKEY"),
            auto_critical: env.flag("UPDATE_AUTO_CRITICAL", true),
            language_packs_url: env.optional("LANGUAGE_PACKS_URL").map(|url| url.trim().to_string()),
        },
        placement: PlacementConfig {
            station_payload_file: env.get("STATION_PAYLOAD_FILE").map(PathBuf::from),
            home_server_url: env.optional("HOME_SERVER_URL").map(|url| url.trim_end_matches('/').to_string()),
            home_server_key: env.optional("HOME_SERVER_KEY"),
            peer_key: env.optional("PEER_KEY"),
            managed_by: env.optional("DUOWAVE_MANAGED"),
            role: env.optional("DUOWAVE_ROLE"),
            pretend: PretendConfig::of(env),
            hub_place: hub_place(env),
        },
        models: ModelsConfig {
            tts_dir: env
                .get("TTS_MODELS_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| data_path(env, "voices", "tts-server/models")),
            mac_deploy_dir: mac_deploy,
            piper_registry:
                "https://huggingface.co/api/models/rhasspy/piper-voices/tree/main?recursive=true&limit=1000".into(),
            tts_managed,
        },
    }
}

fn dialog(env: &Env) -> DialogConfig {
    let provider = env.get("DIALOG_PROVIDER").and_then(DialogProvider::parse).unwrap_or(DialogProvider::None);
    // Haiku while we test (the owner's decision of 01.11): quicker to the first words than Opus.
    let model = env.optional("LLM_MODEL").unwrap_or_else(|| {
        if provider == DialogProvider::Anthropic {
            "claude-haiku-5-5".into()
        } else {
            String::new()
        }
    });
    let listen = match env.get("DIALOG_LISTEN").map(str::trim) {
        Some("question") => ListenMode::Question,
        Some("always") => ListenMode::Always,
        Some("never") => ListenMode::Never,
        // Before DIALOG_LISTEN there was DIALOG_LISTEN_AFTER_QUESTION; false meant never.
        _ => {
            if env.flag("DIALOG_LISTEN_AFTER_QUESTION", true) {
                ListenMode::Question
            } else {
                ListenMode::Never
            }
        }
    };
    DialogConfig {
        provider,
        models: ModelPair {
            fast: env.optional("LLM_MODEL_FAST").unwrap_or_else(|| model.clone()),
            smart: env.optional("LLM_MODEL_SMART").unwrap_or_else(|| model.clone()),
        },
        model,
        base_url: env.optional("LLM_BASE_URL"),
        api_key: env.optional("LLM_API_KEY"),
        anthropic_key: env.optional("ANTHROPIC_API_KEY").or_else(|| env.optional("ANTHROPIC_AUTH_TOKEN")),
        anthropic_base_url: env.optional("ANTHROPIC_BASE_URL"),
        max_tokens: env.integer("LLM_MAX_TOKENS", 4096) as u32,
        workshop_max_tokens: env.integer("WORKSHOP_MAX_TOKENS", 16_000) as u32,
        effort: env.get("LLM_EFFORT").filter(|e| LLM_EFFORTS.contains(e)).unwrap_or("low").to_string(),
        timeout_ms: env.integer("LLM_TIMEOUT_MS", 10_000),
        system_prompt_file: env.get("DIALOG_SYSTEM_PROMPT_FILE").map(PathBuf::from),
        history_turns: env.integer("DIALOG_HISTORY_TURNS", 8) as usize,
        history_ttl_ms: env.integer("DIALOG_HISTORY_TTL_S", 300) * 1000,
        listen,
        early_response: env.flag("DIALOG_EARLY_RESPONSE", true),
        jingle: env.flag("DIALOG_JINGLE", true),
        hold_response_ms: env.integer("DIALOG_HOLD_RESPONSE_MS", 400),
        whisper_reply: env.flag("WHISPER_REPLY", true),
    }
}

/// The connectors' first values, as the variables give them: only complete ones, as before.
fn connectors_seed(env: &Env, content_dir: &std::path::Path) -> ConnectorsSeed {
    ConnectorsSeed {
        home_assistant: match (env.get("HA_URL"), env.get("HA_TOKEN")) {
            (Some(url), Some(token)) => Some(HomeAssistantConfig { url: url.to_string(), token: token.to_string() }),
            _ => None,
        },
        telegram: env.get("TELEGRAM_BOT_TOKEN").map(|token| TelegramConfig {
            token: token.to_string(),
            contacts: contacts(env.raw("TELEGRAM_CONTACTS")),
            inbox_dir: content_dir.join("messages"),
            alert_chat: env.optional("ALERT_TELEGRAM_CHAT"),
        }),
        livekit: match (env.get("LIVEKIT_URL"), env.get("LIVEKIT_API_KEY"), env.get("LIVEKIT_API_SECRET")) {
            (Some(url), Some(key), Some(secret)) => Some(LiveKitConfig {
                url: url.to_string(),
                public_url: env.optional("LIVEKIT_PUBLIC_URL"),
                page_url: env.optional("LIVEKIT_PAGE_URL"),
                api_key: key.to_string(),
                api_secret: secret.to_string(),
                room: env.string("LIVEKIT_ROOM", "home"),
            }),
            _ => None,
        },
        sip: match (env.get("ARI_URL"), env.get("ARI_USER"), env.get("ARI_PASSWORD")) {
            (Some(url), Some(user), Some(password)) => Some(SipConfig {
                url: url.to_string(),
                user: user.to_string(),
                password: password.to_string(),
                app: env.string("ARI_APP", "duowave"),
                rtp_host: env.string("SIP_RTP_HOST", "127.0.0.1"),
                rtp_port: env.integer("SIP_RTP_PORT", 40_000) as u16,
                contacts: contacts(env.raw("SIP_CONTACTS")),
            }),
            _ => None,
        },
        weather_location: env.optional("WEATHER_LOCATION"),
        news_feeds: env.list("NEWS_FEEDS", &[]),
        set: CONNECTOR_VARIABLES.iter().copied().filter(|name| env.get(name).is_some()).collect(),
    }
}

/// Recognition on this computer itself: ASR_PROVIDER=local, and by default in the desktop app (DUOWAVE_MANAGED=desktop)
/// unless the .env names a recognition server (ASR_BASE_URL). Only a build with local-asr has the engine; elsewhere
/// the server at ASR_BASE_URL recognises.
fn local_asr(env: &Env) -> Option<LocalAsrConfig> {
    if !cfg!(feature = "local-asr") {
        if env.get("ASR_PROVIDER") == Some("local") {
            tracing::warn!("ASR_PROVIDER=local: this build has no local recognition; ASR_BASE_URL recognises");
        }
        return None;
    }
    let local = match env.get("ASR_PROVIDER") {
        Some("local") => true,
        Some(_) => false,
        None => env.get("DUOWAVE_MANAGED") == Some("desktop") && env.get("ASR_BASE_URL").is_none(),
    };
    local.then(|| LocalAsrConfig {
        dir: env.get("ASR_LOCAL_DIR").map(PathBuf::from).unwrap_or_else(|| data_path(env, "speech", "data/speech")),
        mirror: env.optional("ASR_MODELS_MIRROR"),
        gpu: env.flag("ASR_LOCAL_GPU", true),
    })
}

fn gain(env: &Env) -> GainConfig {
    let value = env.raw("AUDIO_GAIN").unwrap_or("auto").trim();
    let fixed =
        if value.is_empty() || value == "auto" { None } else { value.parse::<f64>().ok().filter(|n| n.is_finite()) };
    GainConfig {
        mode: if fixed.is_some() { GainMode::Fixed } else { GainMode::Auto },
        fixed_db: fixed.unwrap_or(0.0),
        max_db: env.number("AUDIO_GAIN_MAX_DB", 40.0),
        target_dbfs: env.number("AUDIO_GAIN_TARGET_DBFS", -20.0),
        no_wake_word_db: env.number("AUDIO_GAIN_NO_WAKE_WORD_DB", 30.0),
    }
}

/// `мама=101;папа=+79990000000`: names (lowercase) to numbers or chat ids, in this order. A name given again takes
/// the new value in its first place, as a key of the TS object did.
fn contacts(value: Option<&str>) -> Contacts {
    let mut result: Contacts = Vec::new();
    for entry in value.unwrap_or("").split([';', '\n']) {
        let mut parts = entry.splitn(2, '=').map(str::trim);
        if let (Some(name), Some(target)) = (parts.next(), parts.next()) {
            if !name.is_empty() && !target.is_empty() {
                let name = name.to_lowercase();
                match result.iter_mut().find(|(known, _)| *known == name) {
                    Some((_, known)) => *known = target.to_string(),
                    None => result.push((name, target.to_string())),
                }
            }
        }
    }
    result
}

/// VOICE_LAB_SERVER_URLS: `omnivoice=http://…/v1;cosyvoice3=http://…/v1`; each engine has its own port by default.
fn clone_servers(value: &str) -> CloneServers {
    let mut servers = CloneServers {
        omnivoice: "http://127.0.0.1:8093/v1".into(),
        cosyvoice3: "http://127.0.0.1:8094/v1".into(),
        voxcpm: "http://127.0.0.1:8095/v1".into(),
        voxtream3: "http://127.0.0.1:8096/v1".into(),
    };
    for entry in value.split(';') {
        let mut parts = entry.splitn(2, '=').map(str::trim);
        match (parts.next(), parts.next()) {
            (Some("omnivoice"), Some(url)) if !url.is_empty() => servers.omnivoice = url.into(),
            (Some("cosyvoice3"), Some(url)) if !url.is_empty() => servers.cosyvoice3 = url.into(),
            (Some("voxcpm"), Some(url)) if !url.is_empty() => servers.voxcpm = url.into(),
            (Some("voxtream3"), Some(url)) if !url.is_empty() => servers.voxtream3 = url.into(),
            _ => {}
        }
    }
    servers
}

/// UNIPROXY_PATH with its leading '/': the station's quasar.cfg is written with one too (station connect adds it),
/// and a route without one would stop the gateway at its start instead of refusing only the station's socket.
fn socket_path(path: &str) -> String {
    if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    }
}

/// The host of a configured URL, lowercase, for the allowlist.
pub fn host_of_url(url: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(|host| host.trim_matches(['[', ']']).to_ascii_lowercase()))
}

/// Every value the gateway would not take, as Joi listed them.
/// DUOWAVE_PRETEND and its company, whole or not at all (docs/plans/pretend-stations.md).
fn pretend_problems(env: &Env) -> Vec<String> {
    let mut problems = Vec::new();
    if let Some(address) = env.get("BIND_ADDRESS") {
        if address.trim().parse::<std::net::IpAddr>().is_err() {
            problems.push("BIND_ADDRESS must be an IP address".to_string());
        }
    }
    let Some(kind) = env.get("DUOWAVE_PRETEND") else { return problems };
    match kind {
        "station" if env.get("DUOWAVE_ROLE") != Some("station") => {
            problems.push("DUOWAVE_PRETEND=station needs DUOWAVE_ROLE=station".to_string())
        }
        "station" | "turbo" => {}
        _ => problems.push("DUOWAVE_PRETEND must be one of station, turbo".to_string()),
    }
    match env.get("DUOWAVE_PRETEND_ADDRESS").map(|address| address.trim().parse::<std::net::Ipv4Addr>()) {
        Some(Ok(address)) if address.is_private() => {}
        Some(Ok(_)) => problems.push(
            "DUOWAVE_PRETEND_ADDRESS must be a private address (10.77.0.x), never 127.x: the gateway takes those for itself"
                .to_string(),
        ),
        _ => problems.push("DUOWAVE_PRETEND needs DUOWAVE_PRETEND_ADDRESS, an IPv4 address".to_string()),
    }
    for one in env.list("DUOWAVE_PRETEND_STATIONS", &[]) {
        if one.parse::<std::net::Ipv4Addr>().is_err() {
            problems.push(format!("DUOWAVE_PRETEND_STATIONS: {one} is not an IPv4 address"));
        }
    }
    problems
}

/// Where this gateway runs as the hub when the setting `hub_place` says nothing: HUB_PLACE (the server recipes say
/// `own`), else `cloud` in DuoWave's cloud (DUOWAVE_MANAGED=cloud), else home.
fn hub_place(env: &Env) -> crate::core::helpers::HubPlace {
    use crate::core::helpers::HubPlace;
    if let Some(place) = env.get("HUB_PLACE").and_then(HubPlace::parse) {
        return place;
    }
    match env.get("DUOWAVE_MANAGED").map(str::trim) {
        Some("cloud") => HubPlace::Cloud,
        _ => HubPlace::Home,
    }
}

fn validate(env: &Env) -> Vec<String> {
    let mut problems = Vec::new();
    let mut one_of = |key: &str, allowed: &[&str]| {
        if let Some(value) = env.get(key) {
            if !allowed.contains(&value) {
                problems.push(format!("{key} must be one of {}", allowed.join(", ")));
            }
        }
    };
    one_of("UNIPROXY_MODE", &["gateway", "relay"]);
    one_of("YANDEX_PUSHES", &["pass", "drop"]);
    one_of("STATION_PAIRING", &["tofu", "closed", "open"]);
    one_of("VAD_ENGINE", &["silero", "energy"]);
    one_of("ASR_PROVIDER", &["openai", "local", "none"]);
    one_of("DIALOG_PROVIDER", &["anthropic", "openai", "echo", "none"]);
    one_of("LLM_EFFORT", LLM_EFFORTS);
    one_of("DIALOG_LISTEN", &["question", "always", "never"]);
    one_of("TTS_PROVIDER", &["yandex", "mixed", "own", "none"]);
    one_of("TTS_OWN_FORMAT", &["wav", "opus"]);
    one_of("HUB_PLACE", &["home", "own", "cloud"]);
    problems.extend(pretend_problems(env));

    let mut number = |key: &str, min: Option<f64>, max: Option<f64>| {
        if let Some(value) = env.get(key) {
            match value.trim().parse::<f64>() {
                Ok(n) if n.is_finite() => {
                    if min.is_some_and(|min| n < min) || max.is_some_and(|max| n > max) {
                        let range = match (min, max) {
                            (Some(min), Some(max)) => format!("from {min} to {max}"),
                            (Some(min), None) => format!("at least {min}"),
                            (None, Some(max)) => format!("at most {max}"),
                            (None, None) => String::new(),
                        };
                        problems.push(format!("{key} must be {range}"));
                    }
                }
                _ => problems.push(format!("{key} must be a number")),
            }
        }
    };
    for key in [
        "PORT",
        "HTTPS_PORT",
        "RELAY_PING_MS",
        "YANDEX_PING_MS",
        "VOICE_MAX_UTTERANCE_MS",
        "SESSION_EVENTS_LIMIT",
        "TTS_OWN_TIMEOUT_MS",
        "SIP_RTP_PORT",
    ] {
        number(key, None, None);
    }
    number("YANDEX_TIMEOUT_MS", Some(1000.0), None);
    number("ANSWER_WAIT_MAX_MS", Some(1000.0), None);
    number("DEFERRED_MAX_MS", Some(0.0), None);
    number("STATION_SSH_PORT", Some(0.0), Some(65535.0));
    // An hour at most: three of them still fit the clock.
    number("STATION_PING_MS", Some(0.0), Some(3_600_000.0));
    number("RECORDER_RETENTION_DAYS", Some(0.0), None);
    number("RECORDER_MAX_MB", Some(0.0), None);
    number("STATION_OFFLINE_ALERT_MIN", Some(0.0), None);
    number("VAD_THRESHOLD", Some(0.05), Some(0.95));
    number("VAD_GUARD_MS", Some(0.0), None);
    number("VAD_SPEECH_START_MS", Some(32.0), None);
    number("VAD_END_SILENCE_MS", Some(100.0), None);
    number("VAD_NO_SPEECH_MS", Some(500.0), None);
    number("VAD_MAX_SPEECH_MS", Some(1000.0), None);
    number("VAD_ENERGY_THRESHOLD_DBFS", None, Some(0.0));
    number("AUDIO_GAIN_MAX_DB", Some(0.0), Some(60.0));
    number("AUDIO_GAIN_TARGET_DBFS", None, Some(0.0));
    number("AUDIO_GAIN_NO_WAKE_WORD_DB", Some(0.0), Some(60.0));
    number("ASR_TIMEOUT_MS", Some(500.0), None);
    number("ASR_PARTIAL_INTERVAL_MS", Some(0.0), None);
    number("ASR_INTERIM_INTERVAL_MS", Some(0.0), None);
    number("ASR_QUIET_END_MS", Some(500.0), None);
    number("ASR_UNCHANGED_END_MS", Some(0.0), None);
    number("ASR_STOP_END_MS", Some(0.0), None);
    number("LLM_MAX_TOKENS", Some(256.0), None);
    number("WORKSHOP_MAX_TOKENS", Some(1024.0), None);
    number("LLM_TIMEOUT_MS", Some(1000.0), None);
    number("DIALOG_HISTORY_TURNS", Some(0.0), None);
    number("DIALOG_HISTORY_TTL_S", Some(0.0), None);
    number("DIALOG_HOLD_RESPONSE_MS", Some(0.0), None);
    number("DIALOG_CONTINUATION_S", Some(0.0), None);
    number("TTS_TIMEOUT_MS", Some(500.0), None);
    number("VOICE_LAB_RESERVE_MB", Some(0.0), None);
    number("CLONE_TIMEOUT_MS", Some(1000.0), None);
    number("UPDATE_CHECK_HOURS", Some(0.0), None);
    number("PLUGINS_IDLE_UNLOAD_S", Some(10.0), None);

    if let Some(gain) = env.get("AUDIO_GAIN") {
        if gain.trim() != "auto" && gain.trim().parse::<f64>().is_err() {
            problems.push("AUDIO_GAIN must be auto or a number of dB".into());
        }
    }
    if let Some(port) = env.get("CALLS_STATION_MIC_PORT") {
        if !port.trim().parse::<u16>().is_ok_and(|port| port > 0) {
            problems.push("CALLS_STATION_MIC_PORT must be a port or empty".into());
        }
    }
    if let Some(port) = env.get("LINK_PORT").map(str::trim).filter(|port| !port.is_empty() && *port != "off") {
        if port.parse::<u16>().is_err() {
            problems.push("LINK_PORT must be a port, 0 or off".into());
        }
    }
    problems.extend(AgentMachineConfig::problems(env));

    for key in [
        "RECORDER_ENABLED",
        "RECORDER_AUDIO",
        "RECORDER_REDACT",
        "DEBUG_API_ENABLED",
        "PANEL_REMOTE",
        "ALERT_MACOS_NOTIFY",
        "ASR_QUIET_SPEECH",
        "DIALOG_LISTEN_AFTER_QUESTION",
        "DIALOG_EARLY_RESPONSE",
        "DIALOG_JINGLE",
        "TTS_MARKUP",
        "WHISPER_REPLY",
    ] {
        if let Some(value) = env.get(key) {
            let value = value.trim().to_ascii_lowercase();
            if !["1", "0", "true", "false", "yes", "no", "on", "off"].contains(&value.as_str()) {
                problems.push(format!("{key} must be true or false"));
            }
        }
    }

    if let Some(map) =
        env.get("MIRRORS").map(str::trim).filter(|map| !map.is_empty() && !map.eq_ignore_ascii_case("off"))
    {
        if let Err(problem) = crate::utils::mirrors::parse(map) {
            problems.push(format!("MIRRORS: {problem}"));
        }
    }
    if let Some(feed) = env.get("PACKAGES_FEED_URL").map(str::trim).filter(|feed| !feed.eq_ignore_ascii_case("off")) {
        if !matches!(url::Url::parse(feed), Ok(url) if url.scheme() == "https" || url.scheme() == "http") {
            problems.push("PACKAGES_FEED_URL must be an https URL or off".into());
        }
    }
    let mut uri = |key: &str, schemes: &[&str]| {
        if let Some(value) = env.get(key) {
            match url::Url::parse(value) {
                Ok(url) if schemes.is_empty() || schemes.contains(&url.scheme()) => {}
                _ if schemes.is_empty() => problems.push(format!("{key} must be a URL")),
                _ => problems.push(format!("{key} must be a {} URL", schemes.join(" or "))),
            }
        }
    };
    uri("YANDEX_UNIPROXY_URL", &["ws", "wss"]);
    uri("LIVEKIT_URL", &["ws", "wss"]);
    uri("LIVEKIT_PUBLIC_URL", &["ws", "wss"]);
    uri("LIVEKIT_PAGE_URL", &["http", "https"]);
    for key in [
        "ALERT_WEBHOOK_URL",
        "ASR_BASE_URL",
        "ASR_MODELS_MIRROR",
        "LLM_BASE_URL",
        "MEDIA_BASE_URL",
        "WEATHER_FORECAST_URL",
        "WEATHER_GEOCODE_URL",
        "HA_URL",
        "TTS_OWN_URL",
        "ARI_URL",
        "UPDATE_FEED_URL",
    ] {
        uri(key, &[]);
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2.4: HUB_PLACE says where the hub runs; unset, DuoWave's cloud says cloud and every other gateway home; a
    /// word that is no place stops the start.
    #[test]
    fn the_hubs_place_comes_from_hub_place_then_the_cloud_then_home() {
        use crate::core::helpers::HubPlace;
        let place = |pairs: &[(&str, &str)]| {
            Config::load(&Env::from_pairs(pairs.iter().copied())).map(|config| config.placement.hub_place)
        };
        assert_eq!(place(&[]).unwrap(), HubPlace::Home);
        assert_eq!(place(&[("HUB_PLACE", "own")]).unwrap(), HubPlace::Own);
        assert_eq!(place(&[("DUOWAVE_MANAGED", "cloud")]).unwrap(), HubPlace::Cloud);
        assert_eq!(place(&[("DUOWAVE_MANAGED", "cloud"), ("HUB_PLACE", "home")]).unwrap(), HubPlace::Home);
        assert_eq!(place(&[("DUOWAVE_MANAGED", "docker")]).unwrap(), HubPlace::Home);
        assert!(place(&[("HUB_PLACE", "server")]).is_err());
    }

    #[test]
    fn defaults_are_the_node_gateways() {
        let config = Config::load(&Env::default()).unwrap();
        assert_eq!(config.app.port, 7780, "an uncommon port, not 80: the station dials whatever its address names");
        assert_eq!(config.app.public_port, None);
        assert_eq!(config.gateway.mode, UniproxyMode::Relay);
        assert!(!config.gateway.recorder.audio);
        assert!(!config.gateway.debug_api);
        assert_eq!(config.gateway.debug_api_allow, vec!["private"]);
        if !cfg!(feature = "station") {
            // The station keeps less (the_station_keeps_a_small_journal).
            assert_eq!(config.operations.retention_days, 7);
            assert_eq!(config.operations.journal_cap, 0, "no cap on a PC");
        }
        assert_eq!(config.dialog.provider, DialogProvider::None);
        assert_eq!(config.gateway.station_ssh.port, 2222);
        assert_eq!(config.gateway.station_ssh.user, "root");
        assert_eq!(config.skills.state_dir, Some(PathBuf::from("data/state")));
        assert_eq!(config.speech.asr.wake_words, vec!["алиса", "яндекс"]);
        assert_eq!(config.speech.asr.language, None, "unset: the household's language");
        assert_eq!(config.speech.endpoint.neg_threshold, 0.35);
        assert_eq!(config.dialog.listen, ListenMode::Question);
        assert_eq!(config.gateway.station_ping_ms, 15_000, "a cut after 45 s of silence; the station pings every 5 s");
    }

    #[test]
    fn asr_language_set_in_the_env_comes_as_it_is_and_a_blank_one_stays_blank() {
        let language =
            |value: &str| Config::load(&Env::from_pairs([("ASR_LANGUAGE", value)])).unwrap().speech.asr.language;
        assert_eq!(language("ru").as_deref(), Some("ru"));
        assert_eq!(language(" en ").as_deref(), Some("en"));
        assert_eq!(language("").as_deref(), Some(""), "blank: the model hears which for itself");
    }

    #[cfg(feature = "station")]
    #[test]
    fn the_station_keeps_a_small_journal() {
        // /data on the station has some 60 MB: two days and 10 MB at most, unless its .env says otherwise.
        let config = Config::for_tests(&Env::default());
        assert_eq!(config.operations.retention_days, 2);
        assert_eq!(config.operations.journal_cap, 10 * 1_048_576);
        let set = Config::for_tests(&Env::from_pairs([("RECORDER_MAX_MB", "0")]));
        assert_eq!(set.operations.journal_cap, 0, "the .env turns the cap off");
    }

    #[test]
    fn gives_the_station_socket_path_its_leading_slash() {
        let bare = Config::load(&Env::from_pairs([("UNIPROXY_PATH", "uni.ws")])).unwrap();
        assert_eq!(bare.gateway.uniproxy_path, "/uni.ws");
        let given = Config::load(&Env::from_pairs([("UNIPROXY_PATH", "/station/uni.ws")])).unwrap();
        assert_eq!(given.gateway.uniproxy_path, "/station/uni.ws");
    }

    #[test]
    fn the_catalogs_keys_are_the_built_in_ones_unless_the_env_names_its_own() {
        let built_in = Some(BUILT_IN_KEYS.to_string()).filter(|keys| !keys.trim().is_empty());
        assert_eq!(Config::load(&Env::default()).unwrap().plugins.catalog_key, built_in);
        assert_eq!(Config::load(&Env::from_pairs([("PACKAGES_PUBKEY", " ")])).unwrap().plugins.catalog_key, built_in);
        let own = Config::load(&Env::from_pairs([("PACKAGES_PUBKEY", "RWQone\nRWQtwo")])).unwrap();
        assert_eq!(own.plugins.catalog_key.as_deref(), Some("RWQone\nRWQtwo"), "a list, in place of the built-in one");
    }

    /// Test runs from gateway/ wrote session journals into the repository (22.11): a test's journals stay in memory
    /// unless it names where they go.
    #[test]
    fn a_tests_session_journals_go_to_no_folder_it_did_not_name() {
        assert!(!Config::for_tests(&Env::from_pairs([("STATE_DIR", "")])).gateway.recorder.enabled);
        let named = Config::for_tests(&Env::from_pairs([("RECORDER_DIR", "/tmp/journals")]));
        assert!(named.gateway.recorder.enabled);
        assert!(Config::for_tests(&Env::from_pairs([("DATA_DIR", "/tmp/d")])).gateway.recorder.enabled);
        assert!(
            Config::load(&Env::from_pairs([("STATE_DIR", "")])).unwrap().gateway.recorder.enabled,
            "a gateway's own"
        );
    }

    #[test]
    fn data_dir_moves_every_writable_path() {
        let config = Config::load(&Env::from_pairs([("DATA_DIR", "/data/duowave")])).unwrap();
        assert_eq!(config.skills.state_dir, Some(PathBuf::from("/data/duowave/state")));
        assert_eq!(config.gateway.recorder.dir, PathBuf::from("/data/duowave/sessions"));
        assert_eq!(config.skills.content_dir, PathBuf::from("/data/duowave/content"));
        assert_eq!(config.voice_lab.dir, PathBuf::from("/data/duowave/voice-lab"));
        assert_eq!(config.plugins.packages_dir, PathBuf::from("/data/duowave/packages"));
        assert_eq!(config.plugins.catalog_dir, PathBuf::from("/data/duowave/packages-catalog"));
        let memory = Config::load(&Env::from_pairs([("DATA_DIR", "/d"), ("STATE_DIR", "")])).unwrap();
        assert_eq!(memory.skills.state_dir, None);
    }

    #[test]
    fn the_app_keeps_its_own_voice_server_unless_the_env_names_one() {
        let app = Config::load(&Env::from_pairs([("DUOWAVE_MANAGED", "desktop"), ("DATA_DIR", "/data")])).unwrap();
        let managed = app.models.tts_managed.expect("the app's own voice server");
        assert_eq!(managed.dir, PathBuf::from("/data/speech/tts"));
        assert_eq!(managed.port, 8091);
        // No home known: Piper beside the rest; with one, on its short path.
        assert_eq!(managed.piper_root, PathBuf::from("/data/speech/tts"));
        let home = Config::load(&Env::from_pairs([
            ("DUOWAVE_MANAGED", "desktop"),
            ("HOME", "/Users/owner"),
            ("LOCALAPPDATA", "C:\\L"),
        ]))
        .unwrap();
        let short =
            if cfg!(windows) { PathBuf::from("C:\\L").join("duowave") } else { PathBuf::from("/Users/owner/.duowave") };
        assert_eq!(home.models.tts_managed.unwrap().piper_root, short);
        assert_eq!(app.gateway.tts.own.map(|own| own.base_url).as_deref(), Some("http://127.0.0.1:8091/v1"));
        let named = Config::load(&Env::from_pairs([
            ("DUOWAVE_MANAGED", "desktop"),
            ("TTS_OWN_URL", "http://192.168.1.10:8091/v1"),
        ]))
        .unwrap();
        assert!(named.models.tts_managed.is_none());
        assert_eq!(named.gateway.tts.own.map(|own| own.base_url).as_deref(), Some("http://192.168.1.10:8091/v1"));
        let shell = Config::load(&Env::from_pairs([("PORT", "7780")])).unwrap();
        assert!(shell.models.tts_managed.is_none());
        assert!(shell.gateway.tts.own.is_none());
    }

    #[cfg(feature = "local-asr")]
    #[test]
    fn the_app_hears_by_itself_unless_the_env_names_a_server_or_another_provider() {
        let app = Config::load(&Env::from_pairs([("DUOWAVE_MANAGED", "desktop"), ("DATA_DIR", "/data")])).unwrap();
        let local = app.speech.asr.local.expect("the app's own recognition");
        assert_eq!(local.dir, PathBuf::from("/data/speech"));
        assert!(local.gpu);
        assert_eq!(local.mirror, None);
        // A recognition server named in the .env keeps serving, as before.
        let named = Config::load(&Env::from_pairs([
            ("DUOWAVE_MANAGED", "desktop"),
            ("ASR_BASE_URL", "http://127.0.0.1:8090/v1"),
        ]))
        .unwrap();
        assert!(named.speech.asr.local.is_none());
        let openai =
            Config::load(&Env::from_pairs([("DUOWAVE_MANAGED", "desktop"), ("ASR_PROVIDER", "openai")])).unwrap();
        assert!(openai.speech.asr.local.is_none());
        // Outside the app only when asked, with its own folder, mirror and processor-only switch.
        assert!(Config::load(&Env::from_pairs([("PORT", "7780")])).unwrap().speech.asr.local.is_none());
        let asked = Config::load(&Env::from_pairs([
            ("ASR_PROVIDER", "local"),
            ("ASR_LOCAL_DIR", "/models"),
            ("ASR_MODELS_MIRROR", "https://mirror.example.org/asr"),
            ("ASR_LOCAL_GPU", "0"),
        ]))
        .unwrap();
        let local = asked.speech.asr.local.expect("asked for");
        assert_eq!(local.dir, PathBuf::from("/models"));
        assert_eq!(local.mirror.as_deref(), Some("https://mirror.example.org/asr"));
        assert!(!local.gpu);
        assert!(asked.speech.asr.enabled);
    }

    #[test]
    fn mac_deploy_dir_names_the_run_scripts_for_a_gateway_from_elsewhere() {
        let config = Config::load(&Env::from_pairs([("MAC_DEPLOY_DIR", "/opt/duowave/deploy/macos")])).unwrap();
        assert_eq!(config.models.mac_deploy_dir, Some(PathBuf::from("/opt/duowave/deploy/macos")));
        // Blank: as not given — the working folder's deploy/macos is the default then.
        let blank = Config::load(&Env::from_pairs([("MAC_DEPLOY_DIR", "  ")])).unwrap();
        assert_eq!(blank.models.mac_deploy_dir, None);
    }

    #[test]
    fn own_voice_counts_as_configured_where_the_run_scripts_are() {
        // With the Mac's run scripts at hand the own voice server is «configured» on their fixed port: a new
        // install's flow does not stop at TTS_OWN_URL, the panel starts the server by those scripts.
        let with_scripts = Config::load(&Env::from_pairs([("MAC_DEPLOY_DIR", "/opt/duowave/deploy/macos")])).unwrap();
        assert_eq!(
            with_scripts.gateway.tts.own.as_ref().map(|own| own.base_url.as_str()),
            Some("http://127.0.0.1:8091/v1")
        );
        // An explicit URL wins; without the scripts nothing is assumed.
        let explicit = Config::load(&Env::from_pairs([
            ("MAC_DEPLOY_DIR", "/opt/duowave/deploy/macos"),
            ("TTS_OWN_URL", "https://tts.example/v1"),
        ]))
        .unwrap();
        assert_eq!(explicit.gateway.tts.own.as_ref().map(|own| own.base_url.as_str()), Some("https://tts.example/v1"));
        let bare = Config::load(&Env::from_pairs([("UNRELATED", "1")])).unwrap();
        assert!(bare.gateway.tts.own.is_none());
    }

    /// docs/plans/pretend-stations.md: nothing of it without DUOWAVE_PRETEND; a pretend station listens on its own
    /// address alone; the variables come whole or the gateway does not start.
    #[test]
    fn a_pretend_station_is_read_whole_or_refused() {
        let plain = Config::load(&Env::from_pairs([("PORT", "7780")])).unwrap();
        assert_eq!((plain.app.bind_address, plain.placement.pretend), (None, None));

        let kitchen = Config::load(&Env::from_pairs([
            ("DUOWAVE_ROLE", "station"),
            ("DUOWAVE_PRETEND", "station"),
            ("DUOWAVE_PRETEND_ADDRESS", "10.77.0.2"),
            ("DUOWAVE_PRETEND_NAME", "Кухня"),
            ("DUOWAVE_PRETEND_STATIONS", "10.77.0.2, 10.77.0.3"),
        ]))
        .unwrap();
        let pretend = kitchen.placement.pretend.clone().unwrap();
        assert_eq!(kitchen.app.bind_address, Some("10.77.0.2".parse().unwrap()));
        assert_eq!(
            (pretend.kind, pretend.name.as_str(), pretend.stations.len(), pretend.say),
            (PretendKind::Station, "Кухня", 2, false)
        );
        assert!(pretend.near("10.77.0.3".parse().unwrap()) && !pretend.near("10.77.0.2".parse().unwrap()));
        assert!(!pretend.near("192.168.0.20".parse().unwrap()));

        let turbo =
            Config::load(&Env::from_pairs([("DUOWAVE_PRETEND", "turbo"), ("DUOWAVE_PRETEND_ADDRESS", "10.77.0.1")]))
                .unwrap();
        assert_eq!(turbo.app.bind_address, None, "the test Turbo listens on every address: its panel on 127.0.0.1");

        let refused = |pairs: &[(&str, &str)]| Config::load(&Env::from_pairs(pairs.iter().copied())).is_err();
        assert!(refused(&[("DUOWAVE_PRETEND", "station"), ("DUOWAVE_PRETEND_ADDRESS", "10.77.0.2")]), "no role");
        assert!(refused(&[("DUOWAVE_PRETEND", "turbo")]), "no address");
        assert!(
            refused(&[("DUOWAVE_PRETEND", "turbo"), ("DUOWAVE_PRETEND_ADDRESS", "127.0.0.2")]),
            "loopback: no code asked"
        );
        assert!(refused(&[("DUOWAVE_PRETEND", "ear"), ("DUOWAVE_PRETEND_ADDRESS", "10.77.0.2")]));
        assert!(refused(&[("BIND_ADDRESS", "kitchen")]));
    }

    #[test]
    fn lists_every_value_it_would_not_take() {
        let error = Config::load(&Env::from_pairs([
            ("UNIPROXY_MODE", "proxy"),
            ("PORT", "eighty"),
            ("VAD_THRESHOLD", "2"),
            ("YANDEX_UNIPROXY_URL", "https://x"),
            ("PANEL_REMOTE", "maybe"),
            // A day between pings: three of them would not fit the clock.
            ("STATION_PING_MS", "86400000"),
        ]))
        .unwrap_err();
        assert_eq!(error.problems.len(), 6, "{:?}", error.problems);
        assert!(
            error.problems.contains(&"STATION_PING_MS must be from 0 to 3600000".to_string()),
            "{:?}",
            error.problems
        );
    }

    #[test]
    fn the_model_follows_the_provider_and_the_profiles_follow_the_model() {
        let claude = Config::load(&Env::from_pairs([("DIALOG_PROVIDER", "anthropic")])).unwrap();
        assert_eq!(claude.dialog.model, "claude-haiku-5-5");
        assert_eq!(claude.dialog.models.smart, "claude-haiku-5-5");
        let split = Config::load(&Env::from_pairs([
            ("DIALOG_PROVIDER", "openai"),
            ("LLM_MODEL", "llama"),
            ("LLM_MODEL_SMART", "qwen"),
        ]))
        .unwrap();
        assert_eq!(split.dialog.models.fast, "llama");
        assert_eq!(split.dialog.models.smart, "qwen");
        let old = Config::load(&Env::from_pairs([("DIALOG_LISTEN_AFTER_QUESTION", "false")])).unwrap();
        assert_eq!(old.dialog.listen, ListenMode::Never);
    }

    #[test]
    fn the_link_port_is_the_next_one_unless_named_or_switched_off() {
        let port =
            |pairs: &[(&str, &str)]| Config::load(&Env::from_pairs(pairs.iter().copied())).unwrap().app.link_port;
        assert_eq!(port(&[]), Some(7781), "beside the panel's 7780");
        assert_eq!(port(&[("PORT", "8080")]), Some(8081));
        assert_eq!(port(&[("PORT", "65535")]), None, "no port after the last one");
        assert_eq!(port(&[("LINK_PORT", "9443")]), Some(9443));
        assert_eq!(port(&[("LINK_PORT", "0")]), Some(0), "an ephemeral one, for tests");
        assert_eq!(port(&[("LINK_PORT", "off")]), None);
        let wrong = Config::load(&Env::from_pairs([("LINK_PORT", "seventy")])).unwrap_err();
        assert!(wrong.problems.iter().any(|problem| problem.contains("LINK_PORT")), "{:?}", wrong.problems);
        let proxies = Config::load(&Env::from_pairs([("LINK_PROXY_FROM", "172.17.0.0/16, 10.0.0.2")])).unwrap();
        assert_eq!(proxies.app.link_proxy_from, vec!["172.17.0.0/16", "10.0.0.2"]);
        assert!(Config::load(&Env::default()).unwrap().app.link_proxy_from.is_empty());
    }

    #[test]
    fn contacts_and_allowed_hosts() {
        let config = Config::load(&Env::from_pairs([
            ("TELEGRAM_BOT_TOKEN", "t"),
            ("TELEGRAM_CONTACTS", "Мама=1; папа = 2\nбад"),
            ("ALLOWED_HOSTS", "Gw.Example.com, other.example"),
            ("MEDIA_BASE_URL", "https://media.example.com/media/"),
        ]))
        .unwrap();
        let telegram = config.connectors.telegram.unwrap();
        let pair = |name: &str, target: &str| (name.to_string(), target.to_string());
        assert_eq!(telegram.contacts, vec![pair("мама", "1"), pair("папа", "2")]);
        assert_eq!(config.connectors.set, vec!["TELEGRAM_BOT_TOKEN", "TELEGRAM_CONTACTS"]);
        assert_eq!(config.app.allowed_hosts, vec!["gw.example.com", "other.example", "media.example.com"]);
        assert_eq!(config.skills.media_base_url.as_deref(), Some("https://media.example.com/media"));

        // In the order given, not sorted: lookups take the first that fits.
        let ordered = Config::load(&Env::from_pairs([
            ("TELEGRAM_BOT_TOKEN", "t"),
            ("TELEGRAM_CONTACTS", "мама света=1;мама=2;Мама света=3"),
        ]))
        .unwrap();
        assert_eq!(ordered.connectors.telegram.unwrap().contacts, vec![pair("мама света", "3"), pair("мама", "2")]);
    }

    #[test]
    fn secrets_never_print() {
        let config = Config::load(&Env::from_pairs([
            ("TELEGRAM_BOT_TOKEN", "123:secret-bot-token"),
            ("ALERT_TELEGRAM_CHAT", "4242"),
            ("HA_URL", "http://ha.local:8123"),
            ("HA_TOKEN", "secret-ha-token"),
            ("LIVEKIT_URL", "ws://127.0.0.1:7880"),
            ("LIVEKIT_API_KEY", "APIsecretkey"),
            ("LIVEKIT_API_SECRET", "secret-livekit"),
            ("ARI_URL", "http://127.0.0.1:8088/ari"),
            ("ARI_USER", "duowave"),
            ("ARI_PASSWORD", "secret-ari"),
        ]))
        .unwrap();
        let printed = format!("{config:?}");
        for secret in ["secret-bot-token", "4242", "secret-ha-token", "APIsecretkey", "secret-livekit", "secret-ari"] {
            assert!(!printed.contains(secret), "{secret} printed");
        }
        assert!(printed.contains("ha.local:8123"));
    }
}
