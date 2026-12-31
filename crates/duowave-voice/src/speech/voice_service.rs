//! Whose voice answers, decided in one place and read on every answer.

use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{bail, Result};
use serde::Serialize;
use serde_json::{Map, Value};

use super::tts::own_speech::{OwnSpeech, SpeechRoute};
use crate::config::{GatewayConfig, TtsConfig, TtsProvider};
use crate::core::events::{EventBus, GatewayEvent};
use crate::core::helpers::Reach;
use crate::operations::networks::is_local_url;
use crate::settings::definitions::{VOICE_CHOICE, VOICE_PROVIDER};
use crate::settings::SettingsService;
use crate::speech::services::cards::Service;

/// An own voice's card id: `own:<voice id>` (src/models).
const OWN_PREFIX: &str = "own:";

/// The pair our engine is asked for: (model, voice) as the voice server names them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VoicePair {
    pub model: String,
    pub voice: String,
}

/// Whose voice the panel shows: Alice's or ours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Whose {
    Yandex,
    Own,
}

/// A voice of the catalog, as a stored choice resolves to it: its catalog ids, the pair the voice server names, and
/// for an own voice its server's route.
#[derive(Clone)]
pub struct VoiceChoice {
    pub model_id: String,
    pub voice_id: String,
    /// The engine as the voice server names it: silero, piper, an own voice's engine.
    pub engine: String,
    pub voice: String,
    pub route: Option<Arc<SpeechRoute>>,
}

/// The model catalog and the voice lab (src/models, src/voice_lab — not ported yet): what a stored voice choice
/// names. The models module implements it.
pub trait VoiceCatalog: Send + Sync {
    /// A stored choice (`{modelId, voiceId}` by catalog ids, or the older `{model, voice}` pair) at the start: what
    /// it names, an own voice with its route (its server starts in the background, the gateway does not wait for
    /// it). None: the catalog has no such voice.
    fn resolve_stored(&self, stored: &Map<String, Value>) -> Option<VoiceChoice>;
}

struct Chosen {
    provider: TtsProvider,
    own_voice: Option<VoicePair>,
}

/// A voice asked for one phrase apart from the household's choice: «Послушать» at every voice
/// (docs/plans/one-interface.md, stage 10, item 4). By the ids the panel lists: a card of the computer's catalog
/// (`/api/v1/models` → `tts[].id` and its `voices[].id`, as `/api/v1/models/tts/activate` takes them), or a voice of
/// the cloud (`/api/v1/speech/cloud/voices`): of the service the person set up, else of the one named, by its key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskedVoice {
    Catalog { model_id: String, voice_id: Option<String> },
    Cloud { voice: String, service: Option<Service> },
}

/// Why the asked voice says nothing here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotHere {
    /// Alice's voice speaks only through the speaker.
    Alice,
    /// No such voice in the catalog.
    Unknown,
    /// An own voice that is not the chosen one: its server would start for one phrase. Its sample plays instead.
    OwnNotChosen,
    /// No voice server of ours on this computer.
    NoServer,
    /// No voice in the cloud is set up.
    NoCloud,
    /// The regulator «Что может уходить из дома» keeps the clouds in.
    Shut,
}

/// Who says the phrase in the asked voice.
pub enum Sampler {
    /// Our engine as it speaks for the household: the asked voice is the own voice chosen now.
    Chosen(Arc<OwnSpeech>),
    /// The computer's voice server in another of its voices (Silero, Piper).
    Server { speech: Arc<OwnSpeech>, model: String, voice: String },
    /// The cloud in another of its voices.
    Cloud(Arc<OwnSpeech>),
}

impl Sampler {
    /// The phrase as a WAV for the computer's speakers.
    pub async fn wav(&self, text: &str, cancel: &tokio_util::sync::CancellationToken) -> Result<bytes::Bytes> {
        match self {
            Sampler::Chosen(speech) | Sampler::Cloud(speech) => speech.synthesize_wav(text, cancel).await,
            Sampler::Server { speech, model, voice } => speech.synthesize_wav_as(model, voice, text, cancel).await,
        }
    }
}

/// The provider a computer's gateway speaks with, as its start settles it (`restore_from_settings`): the stored choice
/// when it can speak — «ours» needs a voice server of ours (TTS_OWN_URL) — the env's `own` kept over a stored `mixed`;
/// else the env's. A move to the station reads the computer's so (src/placement/moves.rs).
pub fn provider_at_start(env: &TtsConfig, stored: Option<TtsProvider>) -> TtsProvider {
    let usable =
        stored.filter(|provider| matches!(provider, TtsProvider::Yandex | TtsProvider::None) || env.own.is_some());
    match usable {
        Some(TtsProvider::Mixed) if env.provider == TtsProvider::Own => TtsProvider::Own,
        Some(provider) => provider,
        None => env.provider,
    }
}

/// Our voice through the station's helpers while one gives it (src/helpers): the computer speaks with the voice it has
/// chosen, the voice lab's too.
pub trait HomeVoice: Send + Sync {
    fn speech(&self) -> Option<Arc<OwnSpeech>>;
    /// Whether a road of this reach may be taken now (the regulator «Что может уходить из дома»): our own voice at a
    /// cloud address is a foreign road.
    fn allows(&self, _reach: Reach) -> bool {
        true
    }
    /// This gateway leans on its helpers for its voice: a station. A computer never does — its «Голос» window and its
    /// stored choice keep their own meaning.
    fn leans(&self) -> bool {
        true
    }
    /// The person chose the cloud's voice for a home whose hub is a speaker («Голос»: docs/plans/hub-and-devices.md,
    /// stage 5): it speaks before a computer that could. A computer keeps this choice itself (`ComputerSpeech`).
    fn cloud_first(&self) -> bool {
        false
    }
    /// The helper that gives `speech` now says its own voice is at home, not a cloud's: private words may go to it
    /// (`VoiceService::at_home`). One that does not say so (from before it) is not taken for a home voice.
    fn speaks_at_home(&self) -> bool {
        false
    }
}

/// The word a voice of the home is tried with, and how long it may take (`VoiceService::private_reader`).
const TRIED_WITH: &str = "да";
const TRIED_FOR: std::time::Duration = std::time::Duration::from_secs(5);

/// Whose voice answers, decided in one place and read on every answer. The env (TTS_PROVIDER, TTS_OWN_*) gives the
/// start; the panel's choice (the model shop) overrides it at runtime — nothing writes into the config. Without
/// Yandex («Свой») Alice's voice cannot speak: our engine stands in when there is one.
pub struct VoiceService {
    config: TtsConfig,
    yandex_url: String,
    events: EventBus,
    /// Our engine, when TTS_OWN_URL is set; its voice pair changes at runtime.
    own_speech: Option<Arc<OwnSpeech>>,
    chosen: Mutex<Chosen>,
    /// The station's home server: our voice from the computer first, then the cloud's (TTS_OWN_URL), then Alice's.
    home: OnceLock<Arc<dyn HomeVoice>>,
    /// The station's cloud voice as its panel sets it (src/speech/cloud_speech.rs): after the computer's and the
    /// env's own.
    cloud: OnceLock<Arc<super::cloud_speech::CloudSpeech>>,
    /// A computer's settings: whether its person chose the cloud for the voice (`computer_speech`).
    computer: OnceLock<Arc<SettingsService>>,
    /// The computer's catalog of voices (its model shop): a phrase in another voice than the chosen one.
    catalog: OnceLock<Arc<dyn VoiceCatalog>>,
}

impl VoiceService {
    pub fn new(config: &GatewayConfig, events: EventBus) -> VoiceService {
        let tts = config.tts.clone();
        let own_speech = tts.own.clone().map(|own| Arc::new(OwnSpeech::new(own)));
        let own_voice = tts.own.as_ref().map(|own| VoicePair { model: own.model.clone(), voice: own.voice.clone() });
        VoiceService {
            chosen: Mutex::new(Chosen { provider: tts.provider, own_voice }),
            config: tts,
            yandex_url: config.yandex_url.clone(),
            events,
            own_speech,
            home: OnceLock::new(),
            cloud: OnceLock::new(),
            computer: OnceLock::new(),
            catalog: OnceLock::new(),
        }
    }

    /// The computer's catalog of voices (its model shop, set when it is made).
    pub fn set_catalog(&self, catalog: Arc<dyn VoiceCatalog>) {
        let _ = self.catalog.set(catalog);
    }

    /// Whether a road of this reach may be taken now (the regulator «Что может уходить из дома»).
    fn lets(&self, reach: Reach) -> bool {
        self.home.get().is_none_or(|home| home.allows(reach))
    }

    /// Who says one phrase in the asked voice now, apart from the household's choice («Послушать»). An own voice speaks
    /// only while it is the chosen one: another one's server would start for one phrase, and its sample plays instead.
    /// A catalog's voice is never resolved through an own voice's id: that would start its server.
    pub fn sampler(&self, asked: &AskedVoice) -> std::result::Result<Sampler, NotHere> {
        match asked {
            AskedVoice::Catalog { model_id, .. } if model_id == "yandex" => Err(NotHere::Alice),
            AskedVoice::Catalog { model_id, .. } if model_id.starts_with(OWN_PREFIX) => {
                let own = &model_id[OWN_PREFIX.len()..];
                let ours = matches!(self.chosen_provider(), TtsProvider::Own | TtsProvider::Mixed);
                let chosen = self.own_choice().is_some_and(|pair| pair.voice == own);
                match &self.own_speech {
                    Some(speech) if ours && chosen && !own.is_empty() => Ok(Sampler::Chosen(speech.clone())),
                    _ => Err(NotHere::OwnNotChosen),
                }
            }
            AskedVoice::Catalog { model_id, voice_id } => {
                let catalog = self.catalog.get().ok_or(NotHere::Unknown)?;
                let mut stored = Map::new();
                stored.insert("modelId".into(), Value::String(model_id.clone()));
                if let Some(voice_id) = voice_id {
                    stored.insert("voiceId".into(), Value::String(voice_id.clone()));
                }
                let choice = catalog.resolve_stored(&stored).ok_or(NotHere::Unknown)?;
                if choice.route.is_some() {
                    return Err(NotHere::OwnNotChosen);
                }
                let speech = self.own_speech.clone().ok_or(NotHere::NoServer)?;
                let reach = if is_local_url(Some(speech.env_base_url())) { Reach::Home } else { Reach::Foreign };
                if !self.lets(reach) {
                    return Err(NotHere::Shut);
                }
                Ok(Sampler::Server { speech, model: choice.engine, voice: choice.voice })
            }
            AskedVoice::Cloud { voice, service } => {
                let cloud = self.cloud.get().ok_or(NotHere::NoCloud)?;
                if !self.lets(Reach::Foreign) {
                    return Err(NotHere::Shut);
                }
                let speech = cloud.speech_in(voice, service.as_ref()).ok_or(NotHere::NoCloud)?;
                Ok(Sampler::Cloud(Arc::new(speech)))
            }
        }
    }

    /// A computer: its voice follows its person's choice of where it speaks (docs/plans/onboarding-computer.md, part
    /// E) — the cloud first when chosen, else its own voice as before.
    pub fn set_computer(&self, settings: Arc<SettingsService>) {
        let _ = self.computer.set(settings);
    }

    /// Where this computer hears and speaks, as its person chose; None on a speaker.
    pub fn computer_speech(&self) -> Option<super::cloud_speech::ComputerSpeech> {
        self.computer.get().map(|settings| super::cloud_speech::ComputerSpeech::read(settings))
    }

    /// The person chose the cloud's voice, whether it speaks at this moment or not: on a computer its side
    /// (`computer_speech`), on a speaker the choice of who speaks (`HomeVoice::cloud_first`).
    pub fn cloud_first(&self) -> bool {
        match self.computer_speech() {
            Some(sides) => sides.voice == super::cloud_speech::Side::Cloud,
            None => self.home.get().is_some_and(|home| home.cloud_first()),
        }
    }

    /// The cloud voice the person chose, while it speaks and the regulator lets the clouds out.
    fn chosen_cloud(&self) -> Option<Arc<OwnSpeech>> {
        if !self.cloud_first() {
            return None;
        }
        let lets = self.home.get().is_none_or(|home| home.allows(Reach::Foreign));
        self.cloud_speech().filter(|_| lets)
    }

    /// The cloud speaks now by the person's choice, and it is set up.
    pub fn cloud_speaks(&self) -> bool {
        self.chosen_cloud().is_some()
    }

    /// The station with a home server: its voice comes first while it is up.
    pub fn set_home(&self, home: Arc<dyn HomeVoice>) {
        let _ = self.home.set(home);
    }

    /// The station's cloud voice (src/speech/cloud_speech.rs).
    pub fn set_cloud(&self, cloud: Arc<super::cloud_speech::CloudSpeech>) {
        let _ = self.cloud.set(cloud);
    }

    /// The clouds of hearing and voice as this gateway's panel sets them up.
    pub fn cloud(&self) -> Option<&Arc<super::cloud_speech::CloudSpeech>> {
        self.cloud.get()
    }

    /// The engine that speaks our voice now: the cloud's when the person chose it, else the first helper's that gives
    /// it, else ours (TTS_OWN_URL), else the station's cloud voice — at a cloud address only while the regulator lets
    /// the clouds out.
    pub fn speaker(&self) -> Option<Arc<OwnSpeech>> {
        if let Some(cloud) = self.chosen_cloud() {
            return Some(cloud);
        }
        let home = self.home.get();
        let lets = |reach: Reach| home.is_none_or(|home| home.allows(reach));
        home.and_then(|home| home.speech())
            .or_else(|| {
                let own = self.own_speech.clone()?;
                let reach = if is_local_url(Some(&own.base_url())) { Reach::Home } else { Reach::Foreign };
                lets(reach).then_some(own)
            })
            .or_else(|| self.cloud_speech().filter(|_| lets(Reach::Foreign)))
    }

    /// The home's own voice, which hands no text to a cloud: the first helper's that says its voice is at home, else
    /// ours at a home address. It speaks private words (core/private.rs) whatever voice is chosen for the rest; it may
    /// be asked for with nothing listening there, and then refuses at once.
    pub fn at_home(&self) -> Option<Arc<OwnSpeech>> {
        let home = self.home.get();
        home.filter(|home| home.speaks_at_home())
            .and_then(|home| home.speech())
            .or_else(|| self.own_speech.clone().filter(|own| is_local_url(Some(&own.base_url()))))
    }

    /// Who would say private words now: a voice of the home, tried with one short word (its server may be set up and
    /// not run, or have no voice chosen), else the voice as set, a cloud's; None — nobody.
    pub async fn private_reader(&self, yandex_allowed: bool) -> Option<Reach> {
        if let Some(home) = self.at_home() {
            let cancel = tokio_util::sync::CancellationToken::new();
            let _guard = cancel.clone().drop_guard();
            let tried = tokio::time::timeout(TRIED_FOR, home.synthesize_wav(TRIED_WITH, &cancel)).await;
            if matches!(tried, Ok(Ok(_))) {
                return Some(Reach::Home);
            }
        }
        let clouds = match self.provider(yandex_allowed) {
            TtsProvider::Yandex => true,
            TtsProvider::Own | TtsProvider::Mixed => {
                yandex_allowed || self.speaker().is_some_and(|speaker| !is_local_url(Some(&speaker.base_url())))
            }
            TtsProvider::None => false,
        };
        clouds.then_some(Reach::Foreign)
    }

    /// The station's cloud voice now, when its panel set one up.
    pub fn cloud_speech(&self) -> Option<Arc<OwnSpeech>> {
        self.cloud.get().and_then(|cloud| cloud.speech())
    }

    /// DuoWave's voice, set up for this home, does not serve now (its budget is spent, its plan is over): why, in a
    /// person's words. None while it serves, or the cloud's voice is another service's.
    pub fn duowave_closed(&self) -> Option<String> {
        self.cloud.get()?.closed_why(super::cloud_speech::Part::Voice)
    }

    /// A phrase in DuoWave's voice kept ahead of its budget's end (`CloudSpeech::keep_last_words`), as a computer plays
    /// it: what is left to say when that voice is closed and the home has no other.
    pub fn last_word(&self, text: &str) -> Option<bytes::Bytes> {
        self.duowave_closed()?;
        self.cloud.get()?.kept_word(text)
    }

    /// The same, while that voice is the one this gateway would answer with: a computer whose person chose the
    /// cloud's voice, or a station with ours chosen and nothing else of ours to speak. Alice's by choice is no loss.
    pub fn cloud_closed_why(&self) -> Option<String> {
        let why = self.duowave_closed()?;
        let computers = self.computer.get().is_some() && self.cloud_first();
        let stations = self.chosen_provider() != TtsProvider::Yandex && self.speaker().is_none();
        (computers || stations).then_some(why)
    }

    /// A cloud voice is set up, whether it speaks at this moment or not (DuoWave's is silent while its budget is
    /// spent, and is the home's choice all the same).
    pub fn cloud_set_up(&self) -> bool {
        self.cloud.get().is_some_and(|cloud| cloud.voice_set_up())
    }

    /// The engine a computer speaks with (the talk without a station, src/talk): our voice as chosen — `mixed` is ours
    /// too. Alice's voice comes through the station's session with Yandex and cannot speak there, so with hers chosen,
    /// or none, there is no engine: the caller says so in words.
    pub fn for_computer(&self) -> Option<Arc<OwnSpeech>> {
        // The cloud the person chose for this computer speaks first, whatever voice of ours is chosen besides.
        if let Some(cloud) = self.computer.get().and_then(|_| self.chosen_cloud()) {
            return Some(cloud);
        }
        match self.chosen_provider() {
            TtsProvider::Own | TtsProvider::Mixed => self.speaker(),
            TtsProvider::Yandex | TtsProvider::None => None,
        }
    }

    /// The engine a phone of the home hears: the computer's, and with Alice's voice chosen, as a speaker's hub has it from
    /// the start, the voice the home could speak with all the same. Alice's sounds only from the speaker itself, and an
    /// answer without a sound is no talk. With no voice chosen at all there is none here either.
    pub fn for_phone(&self) -> Option<Arc<OwnSpeech>> {
        self.for_computer()
            .or_else(|| (self.chosen_provider() == TtsProvider::Yandex).then(|| self.speaker()).flatten())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Chosen> {
        self.chosen.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Our engine, when TTS_OWN_URL is set.
    pub fn own_speech(&self) -> Option<&Arc<OwnSpeech>> {
        self.own_speech.as_ref()
    }

    /// The provider as chosen (the env's, or the panel's).
    pub fn chosen_provider(&self) -> TtsProvider {
        self.lock().provider
    }

    /// The provider in force: Alice's voice needs Yandex, and «Свой» has none. On the station with a home server our
    /// voice goes down the way the plan says — the computer, the cloud, Alice's voice.
    pub fn provider(&self, yandex_allowed: bool) -> TtsProvider {
        let chosen = self.lock().provider;
        let ours = self.speaker().is_some();
        if self.home.get().is_some() && matches!(chosen, TtsProvider::Own | TtsProvider::Mixed) && !ours {
            return if yandex_allowed { TtsProvider::Yandex } else { TtsProvider::None };
        }
        if chosen == TtsProvider::Yandex && !yandex_allowed {
            return if ours { TtsProvider::Mixed } else { TtsProvider::None };
        }
        chosen
    }

    pub fn whose(&self, yandex_allowed: bool) -> Whose {
        if self.provider(yandex_allowed) == TtsProvider::Yandex {
            Whose::Yandex
        } else {
            Whose::Own
        }
    }

    /// The pair our engine is asked for.
    pub fn own_choice(&self) -> Option<VoicePair> {
        self.lock().own_voice.clone()
    }

    /// The env's own pair, before any panel choice.
    pub fn env_own_choice(&self) -> Option<VoicePair> {
        self.config.own.as_ref().map(|own| VoicePair { model: own.model.clone(), voice: own.voice.clone() })
    }

    /// The station leans on its helpers for our voice (`set_home`, and the helpers say it leans: a station).
    pub fn has_home(&self) -> bool {
        self.home.get().is_some_and(|home| home.leans())
    }

    /// The home server's voice from the next answer on — the computer's choice, its voice lab's too — while it is up;
    /// Alice's while it is not (`provider`). `own` stays `own`; otherwise ours speak in the computer's voice and
    /// Yandex's in its own (`mixed`). Only a station with a home server (src/home_server).
    pub fn use_home(&self) -> Result<TtsProvider> {
        if !self.has_home() {
            bail!("no home server: the computer does not give this gateway its voice");
        }
        Ok(self.use_ours())
    }

    /// Our voice from the next answer on, whoever of ours speaks it: this computer, another one — once it is on the line
    /// again, if it sleeps now —, the cloud. `own` stays `own`; otherwise ours speak in it and Yandex's in its own
    /// (`mixed`).
    pub fn use_ours(&self) -> TtsProvider {
        let provider = {
            let mut chosen = self.lock();
            if chosen.provider != TtsProvider::Own {
                chosen.provider = TtsProvider::Mixed;
            }
            chosen.provider
        };
        self.events.emit(GatewayEvent::VoiceChanged {
            provider: provider.as_str().into(),
            model_id: None,
            voice_id: None,
            actor: None,
        });
        provider
    }

    /// The station's cloud voice from the next answer on (its «Голос»): ours speak in it, Yandex's in Alice's unless
    /// `own` was chosen. Without Yandex («Свой») the cloud voice speaks all.
    pub fn use_cloud(&self) -> Result<TtsProvider> {
        if !self.cloud_set_up() {
            bail!("no cloud voice is set up");
        }
        Ok(self.use_ours())
    }

    /// Alice's voice from the next answer on.
    pub fn use_yandex(&self) {
        self.lock().provider = TtsProvider::Yandex;
        self.events.emit(GatewayEvent::VoiceChanged {
            provider: TtsProvider::Yandex.as_str().into(),
            model_id: None,
            voice_id: None,
            actor: None,
        });
    }

    /// The voice of the .env from the next answer on, as with nothing chosen in the panel.
    pub fn use_env(&self) {
        let provider = self.config.provider;
        self.lock().provider = provider;
        self.events.emit(GatewayEvent::VoiceChanged {
            provider: provider.as_str().into(),
            model_id: None,
            voice_id: None,
            actor: None,
        });
    }

    /// Our voice from the next answer on. `own` (ours for Yandex's answers too) stays `own`; otherwise ours speak in
    /// ours and Yandex's in its own (`mixed`). A cloned voice brings the route to its own server; without one the
    /// env's server (Silero, Piper) speaks. `ids`: the catalog's model and voice ids, for the event.
    pub fn use_own(
        &self,
        model: &str,
        voice: &str,
        ids: Option<(String, String)>,
        route: Option<Arc<SpeechRoute>>,
    ) -> Result<()> {
        let Some(own_speech) = &self.own_speech else {
            bail!("TTS_OWN_URL is not set: there is no voice server of ours");
        };
        let provider = {
            let mut chosen = self.lock();
            chosen.own_voice = Some(VoicePair { model: model.into(), voice: voice.into() });
            own_speech.choose(model, voice, route);
            if chosen.provider != TtsProvider::Own {
                chosen.provider = TtsProvider::Mixed;
            }
            chosen.provider
        };
        let (model_id, voice_id) = ids.map_or((None, None), |(model_id, voice_id)| (Some(model_id), Some(voice_id)));
        self.events.emit(GatewayEvent::VoiceChanged {
            provider: provider.as_str().into(),
            model_id,
            voice_id,
            actor: None,
        });
        Ok(())
    }

    /// At start: what the settings say, without an event (nothing changed).
    pub fn restore(&self, provider: Option<TtsProvider>, own: Option<(VoicePair, Option<Arc<SpeechRoute>>)>) {
        let mut chosen = self.lock();
        if let (Some((pair, route)), Some(own_speech)) = (own, &self.own_speech) {
            own_speech.choose(&pair.model, &pair.voice, route);
            chosen.own_voice = Some(pair);
        }
        if let Some(provider) = provider.filter(|provider| *provider != chosen.provider) {
            // The env's `own` is kept over a stored `mixed`: the panel only ever wrote yandex or mixed.
            chosen.provider = if provider == TtsProvider::Mixed && self.config.provider == TtsProvider::Own {
                TtsProvider::Own
            } else {
                provider
            };
            tracing::info!(target: "voice", "speaks {} (from the settings)", chosen.provider.as_str());
        }
    }

    /// At start: the voice the settings keep (VOICE_PROVIDER, VOICE_CHOICE), as the models module restored it in
    /// the TS. The stored choice resolves through the catalog; without one (it is not ported yet, or not in this
    /// build) the env's pair speaks. Returns the stored choice it resolved.
    pub fn restore_from_settings(
        &self,
        settings: &SettingsService,
        catalog: Option<&dyn VoiceCatalog>,
    ) -> Option<VoiceChoice> {
        let stored_value = settings.get(&VOICE_CHOICE, None);
        let stored = stored_value.as_ref().zip(catalog).and_then(|(value, catalog)| catalog.resolve_stored(value));
        let lost_own = stored_value
            .as_ref()
            .and_then(|value| value.get("modelId"))
            .and_then(Value::as_str)
            .and_then(|id| id.strip_prefix(OWN_PREFIX));
        if let (Some(own), None) = (lost_own, &stored) {
            tracing::error!(
                target: "voice",
                "own voice {own} is chosen but gone from the voice lab: the env's voice speaks until another is chosen"
            );
        }
        let provider = settings.get(&VOICE_PROVIDER, None).and_then(|provider| TtsProvider::parse(&provider));
        // A stored «ours» without a voice server of ours cannot speak: the env's provider stays. A gateway with helpers
        // speaks it with a computer's voice (a move with the computer as its server brings the computer's choice,
        // transfer::MOVE_SETS), and any with the cloud its panel set up.
        let usable = provider.filter(|provider| {
            matches!(provider, TtsProvider::Yandex | TtsProvider::None)
                || self.own_speech.is_some()
                || self.home.get().is_some()
                || self.cloud_set_up()
        });
        if let (Some(provider), None) = (provider, usable) {
            tracing::warn!(
                target: "voice",
                "stored tts provider {} needs TTS_OWN_URL; the env's {} stays",
                provider.as_str(),
                self.chosen_provider().as_str()
            );
        }
        let own = stored.as_ref().map(|choice| {
            (VoicePair { model: choice.engine.clone(), voice: choice.voice.clone() }, choice.route.clone())
        });
        self.restore(usable, own);
        if let Some(choice) = &stored {
            tracing::info!(target: "voice", "tts: {}/{} speaks (from the settings)", choice.model_id, choice.voice_id);
        }
        stored
    }

    /// For /health: who speaks and through what.
    pub fn describe(&self, yandex_allowed: bool) -> String {
        let provider = self.provider(yandex_allowed);
        let home = self.home.get().and_then(|home| home.speech());
        let own = match (self.own_choice(), &self.own_speech, home) {
            _ if self.cloud_speaks() => {
                self.speaker().map(|cloud| format!("the cloud's voice via {}", cloud.base_url()))
            }
            (_, _, Some(home)) => Some(format!("the home server's voice via {}", home.base_url())),
            (Some(pair), Some(own_speech), None) => {
                Some(format!("{}/{} via {}", pair.model, pair.voice, own_speech.base_url()))
            }
            _ => None,
        };
        match provider {
            TtsProvider::Yandex => match &self.config.voice {
                Some(voice) => format!("yandex via {}, voice {voice}", self.yandex_url),
                None => format!("yandex via {}", self.yandex_url),
            },
            TtsProvider::None => "off".into(),
            TtsProvider::Own | TtsProvider::Mixed => {
                let whose = if provider == TtsProvider::Own {
                    "own, Yandex's answers too"
                } else {
                    "mixed: ours own, Yandex's its own"
                };
                format!("{whose}: {}", own.as_deref().unwrap_or("TTS_OWN_URL not set"))
            }
        }
    }

    /// Yandex's synthesis markup is for Yandex's engine only.
    pub fn markup(&self, yandex_allowed: bool) -> bool {
        self.config.markup && self.provider(yandex_allowed) == TtsProvider::Yandex
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Env};
    use crate::storage::Db;

    fn gateway(pairs: &[(&str, &str)]) -> GatewayConfig {
        Config::load(&Env::from_pairs(pairs.iter().copied())).unwrap().gateway
    }

    fn settings() -> SettingsService {
        SettingsService::new(Arc::new(Db::memory()), EventBus::new())
    }

    struct Catalog;

    impl VoiceCatalog for Catalog {
        fn resolve_stored(&self, stored: &Map<String, Value>) -> Option<VoiceChoice> {
            (stored.get("modelId")?.as_str()? == "piper-ru_RU-irina-medium").then(|| VoiceChoice {
                model_id: "piper-ru_RU-irina-medium".into(),
                voice_id: "piper-ru_RU-irina-medium/irina".into(),
                engine: "piper".into(),
                voice: "irina".into(),
                route: None,
            })
        }
    }

    #[test]
    fn stands_in_for_alices_voice_without_yandex() {
        let own = VoiceService::new(&gateway(&[("TTS_OWN_URL", "http://127.0.0.1:8091/v1")]), EventBus::new());
        assert_eq!(own.provider(true), TtsProvider::Yandex);
        assert_eq!(own.provider(false), TtsProvider::Mixed);
        assert_eq!(own.whose(false), Whose::Own);
        assert_eq!(own.describe(false), "mixed: ours own, Yandex's its own: silero/xenia via http://127.0.0.1:8091/v1");
        let none = VoiceService::new(&gateway(&[("TTS_VOICE", "alice")]), EventBus::new());
        assert_eq!(none.provider(false), TtsProvider::None);
        assert_eq!(none.describe(false), "off");
        assert_eq!(none.describe(true), "yandex via wss://uniproxy.alice.yandex.net/uni.ws, voice alice");
        assert!(none.use_own("piper", "irina", None, None).is_err());
    }

    #[tokio::test]
    async fn chooses_our_voice_and_tells_whose_it_is() {
        let events = EventBus::new();
        let mut heard = events.subscribe();
        let voice = VoiceService::new(&gateway(&[("TTS_OWN_URL", "http://127.0.0.1:8091/v1")]), events);
        voice.use_own("piper", "irina", Some(("piper-x".into(), "piper-x/irina".into())), None).unwrap();
        assert_eq!(voice.chosen_provider(), TtsProvider::Mixed);
        assert_eq!(voice.own_choice(), Some(VoicePair { model: "piper".into(), voice: "irina".into() }));
        assert_eq!(voice.own_speech().unwrap().description(), "piper/irina via http://127.0.0.1:8091/v1/audio/speech");
        let event = heard.recv().await.unwrap();
        assert_eq!(
            *event,
            GatewayEvent::VoiceChanged {
                provider: "mixed".into(),
                model_id: Some("piper-x".into()),
                voice_id: Some("piper-x/irina".into()),
                actor: None
            }
        );
        voice.use_yandex();
        assert_eq!(voice.whose(true), Whose::Yandex);
    }

    #[test]
    fn restores_the_stored_voice_keeping_the_envs_own_over_a_stored_mixed() {
        let settings = settings();
        settings.set(&VOICE_PROVIDER, &"mixed".to_string(), None).unwrap();
        let choice: Map<String, Value> = serde_json::from_value(
            serde_json::json!({"modelId": "piper-ru_RU-irina-medium", "voiceId": "piper-ru_RU-irina-medium/irina"}),
        )
        .unwrap();
        settings.set(&VOICE_CHOICE, &choice, None).unwrap();
        let config = gateway(&[("TTS_OWN_URL", "http://127.0.0.1:8091/v1"), ("TTS_PROVIDER", "own")]);
        let voice = VoiceService::new(&config, EventBus::new());
        let restored = voice.restore_from_settings(&settings, Some(&Catalog)).unwrap();
        assert_eq!(restored.voice, "irina");
        assert_eq!(voice.chosen_provider(), TtsProvider::Own);
        assert_eq!(voice.own_choice(), Some(VoicePair { model: "piper".into(), voice: "irina".into() }));
        // Markup is for Yandex's engine only.
        assert!(!voice.markup(true));

        // Without the catalog only the provider comes back; without a voice server of ours, not even that.
        let plain = VoiceService::new(&gateway(&[("TTS_OWN_URL", "http://127.0.0.1:8091/v1")]), EventBus::new());
        assert!(plain.restore_from_settings(&settings, None).is_none());
        assert_eq!(plain.chosen_provider(), TtsProvider::Mixed);
        assert_eq!(plain.own_choice(), plain.env_own_choice());
        let alone = VoiceService::new(&gateway(&[]), EventBus::new());
        alone.restore_from_settings(&settings, None);
        assert_eq!(alone.chosen_provider(), TtsProvider::Yandex);
    }

    /// The computer's voice as the station has it: the station's own voice server is not set (its .env has no
    /// TTS_OWN_URL), its home server is.
    struct Home(Option<Arc<OwnSpeech>>);

    impl HomeVoice for Home {
        fn speech(&self) -> Option<Arc<OwnSpeech>> {
            self.0.clone()
        }
    }

    fn home_speech() -> Arc<OwnSpeech> {
        let config = gateway(&[("TTS_OWN_URL", "http://192.0.2.10:7780/home/v1/tts")]);
        Arc::new(OwnSpeech::new(config.tts.own.unwrap()))
    }

    /// Live, 10.11: the computer speaks «mixed» and moved the gateway to the station with itself as its server; the
    /// station answered in Alice's voice in «Шлюз» — its own provider was «yandex» and a stored «mixed» needed a voice
    /// server of its own. A stored «mixed» (the move brings it) speaks the computer's voice while it is up, Alice's when
    /// it is away; the station's «Голос» window switches it either way.
    #[tokio::test]
    async fn a_station_with_a_home_server_speaks_the_computers_voice_in_gateway_mode_as_the_move_set_it() {
        let settings = settings();
        settings.set(&VOICE_PROVIDER, &"mixed".to_string(), None).unwrap();
        let station = VoiceService::new(&gateway(&[]), EventBus::new());
        assert!(station.use_home().is_err(), "no home server: nothing to speak with");
        station.set_home(Arc::new(Home(Some(home_speech()))));
        station.restore_from_settings(&settings, None);
        assert_eq!(station.chosen_provider(), TtsProvider::Mixed);
        assert_eq!(station.provider(true), TtsProvider::Mixed, "«Шлюз»: our answers in the computer's voice");
        assert!(station.describe(true).contains("the home server's voice"), "{}", station.describe(true));

        let away = VoiceService::new(&gateway(&[]), EventBus::new());
        away.set_home(Arc::new(Home(None)));
        away.restore_from_settings(&settings, None);
        assert_eq!((away.chosen_provider(), away.provider(true)), (TtsProvider::Mixed, TtsProvider::Yandex));

        // «Алиса» and back in the station's «Голос» window.
        station.use_yandex();
        assert_eq!(station.provider(true), TtsProvider::Yandex);
        assert_eq!(station.use_home().unwrap(), TtsProvider::Mixed);
        assert_eq!(station.provider(true), TtsProvider::Mixed);
    }

    /// Finding 75 (29.12.2026): a speaker's hub has Alice's voice from the start, and a phone there got its answers without
    /// a sound though a Турбо or the cloud could have said them.
    #[test]
    fn a_phone_hears_the_homes_own_voice_where_the_speaker_answers_in_alices() {
        let base = |voice: Option<Arc<OwnSpeech>>| voice.map(|voice| voice.base_url());
        let alice = VoiceService::new(&gateway(&[]), EventBus::new());
        assert_eq!((alice.chosen_provider(), base(alice.for_phone())), (TtsProvider::Yandex, None), "nobody to speak");
        alice.set_home(Arc::new(Helpers { speech: Some(home_speech()), allows: false, leans: true }));
        assert_eq!(base(alice.for_computer()), None);
        assert_eq!(base(alice.for_phone()).as_deref(), Some("http://192.0.2.10:7780/home/v1/tts"));

        // The regulator keeps the clouds in for a phone as well.
        let cloud = VoiceService::new(&gateway(&[("TTS_OWN_URL", "https://tts.example.invalid/v1")]), EventBus::new());
        cloud.set_home(Arc::new(Helpers { speech: None, allows: false, leans: true }));
        assert_eq!(base(cloud.for_phone()), None);

        // No voice, by the person's choice: none on the phone.
        let none = gateway(&[("TTS_OWN_URL", "http://127.0.0.1:8091/v1"), ("TTS_PROVIDER", "none")]);
        assert_eq!(base(VoiceService::new(&none, EventBus::new()).for_phone()), None);
        let own = gateway(&[("TTS_OWN_URL", "http://127.0.0.1:8091/v1"), ("TTS_PROVIDER", "own")]);
        let own = VoiceService::new(&own, EventBus::new());
        assert_eq!(base(own.for_phone()), base(own.for_computer()));
    }

    /// The helpers as the voice sees them: what the first gives (none here), and the regulator.
    struct Helpers {
        speech: Option<Arc<OwnSpeech>>,
        allows: bool,
        leans: bool,
    }

    impl HomeVoice for Helpers {
        fn speech(&self) -> Option<Arc<OwnSpeech>> {
            self.speech.clone()
        }
        fn allows(&self, reach: Reach) -> bool {
            self.allows || reach == Reach::Home
        }
        fn leans(&self) -> bool {
            self.leans
        }
    }

    /// Default 5 under the regulator: the helper's voice first, then our own — a cloud one only while the regulator
    /// lets the clouds out —, then Alice's while the mode lets Yandex, else none.
    #[test]
    fn the_voice_comes_from_the_first_helper_then_our_own_and_a_cloud_one_only_when_the_regulator_lets_it() {
        let cloud = gateway(&[("TTS_OWN_URL", "https://tts.example.invalid/v1"), ("TTS_PROVIDER", "mixed")]);
        let denied = VoiceService::new(&cloud, EventBus::new());
        denied.set_home(Arc::new(Helpers { speech: None, allows: false, leans: true }));
        assert!(denied.speaker().is_none(), "the cloud voice is kept in");
        assert_eq!((denied.provider(true), denied.provider(false)), (TtsProvider::Yandex, TtsProvider::None));

        let allowed = VoiceService::new(&cloud, EventBus::new());
        allowed.set_home(Arc::new(Helpers { speech: None, allows: true, leans: true }));
        assert_eq!(
            allowed.speaker().unwrap().base_url(),
            "https://tts.example.invalid/v1",
            "let out: the cloud speaks"
        );
        assert_eq!(allowed.provider(true), TtsProvider::Mixed);

        let helped = VoiceService::new(&cloud, EventBus::new());
        helped.set_home(Arc::new(Helpers { speech: Some(home_speech()), allows: false, leans: true }));
        assert_eq!(helped.speaker().unwrap().base_url(), "http://192.0.2.10:7780/home/v1/tts", "the helper's first");

        // Our own at home is never kept in.
        let local = gateway(&[("TTS_OWN_URL", "http://127.0.0.1:8091/v1")]);
        let home = VoiceService::new(&local, EventBus::new());
        home.set_home(Arc::new(Helpers { speech: None, allows: false, leans: true }));
        assert!(home.speaker().is_some());
        // A computer never leans on its helpers for its voice window, whatever is set.
        let computer = VoiceService::new(&local, EventBus::new());
        computer.set_home(Arc::new(Helpers { speech: None, allows: true, leans: false }));
        assert!(!computer.has_home() && home.has_home());
    }

    /// A helper that says where its voice speaks.
    struct Says(bool);

    impl HomeVoice for Says {
        fn speech(&self) -> Option<Arc<OwnSpeech>> {
            Some(home_speech())
        }
        fn speaks_at_home(&self) -> bool {
            self.0
        }
    }

    /// Private words (core/private.rs) are for a voice of the home: ours at a home address, a helper's that says it
    /// speaks at home — whatever voice is chosen for the rest. A helper that does not say so is not taken for one.
    #[tokio::test]
    async fn private_words_are_for_a_voice_of_the_home_whatever_voice_is_chosen() {
        // Nothing listens on the port: set up, not run.
        let alice = VoiceService::new(&gateway(&[("TTS_OWN_URL", "http://127.0.0.1:9/v1")]), EventBus::new());
        assert_eq!(alice.provider(true), TtsProvider::Yandex);
        assert_eq!(alice.at_home().unwrap().base_url(), "http://127.0.0.1:9/v1");
        assert_eq!(alice.private_reader(true).await, Some(Reach::Foreign), "it does not run: Alice would read");
        assert_eq!(alice.private_reader(false).await, None, "and without her nobody");

        let cloud = VoiceService::new(
            &gateway(&[("TTS_OWN_URL", "https://tts.example.invalid/v1"), ("TTS_PROVIDER", "mixed")]),
            EventBus::new(),
        );
        assert!(cloud.at_home().is_none());
        assert_eq!(cloud.private_reader(false).await, Some(Reach::Foreign));

        for (says, at_home) in [(true, true), (false, false)] {
            let station = VoiceService::new(&gateway(&[]), EventBus::new());
            station.set_home(Arc::new(Says(says)));
            assert_eq!(station.at_home().is_some(), at_home);
        }
    }

    /// A computer's voice through its helpers (stage 6): its built-in helper gives it its own engine, and its «Голос»
    /// window, its stored choice and `use_home` keep the computer's meaning — the seam does not lean.
    #[test]
    fn on_a_computer_the_voice_window_still_refuses() {
        let settings = settings();
        settings.set(&VOICE_PROVIDER, &"mixed".to_string(), None).unwrap();
        let bare = VoiceService::new(&gateway(&[]), EventBus::new());
        bare.set_home(Arc::new(Helpers { speech: None, allows: true, leans: false }));
        assert!(!bare.has_home());
        assert!(bare.use_home().is_err(), "the computer chooses its voice in its shop");
        bare.restore_from_settings(&settings, None);
        let speaks = (bare.chosen_provider(), bare.provider(true));
        assert_eq!(
            speaks,
            (TtsProvider::Mixed, TtsProvider::Yandex),
            "ours once a computer gives it, Alice's till then"
        );

        let own = VoiceService::new(&gateway(&[("TTS_OWN_URL", "http://127.0.0.1:8091/v1")]), EventBus::new());
        own.set_home(Arc::new(Helpers { speech: None, allows: false, leans: false }));
        own.restore_from_settings(&settings, None);
        assert_eq!(own.chosen_provider(), TtsProvider::Mixed, "its own engine speaks the stored choice");
        assert!(Arc::ptr_eq(&own.speaker().unwrap(), own.own_speech().unwrap()), "the own engine itself");
        assert_eq!((own.provider(true), own.provider(false)), (TtsProvider::Mixed, TtsProvider::Mixed));
        assert_eq!(own.describe(true), "mixed: ours own, Yandex's its own: silero/xenia via http://127.0.0.1:8091/v1");
    }

    /// A speaker's hub whose computer speaks, and what its person chose besides it.
    struct Chose {
        cloud: bool,
        clouds_out: bool,
    }

    impl HomeVoice for Chose {
        fn speech(&self) -> Option<Arc<OwnSpeech>> {
            Some(home_speech())
        }
        fn allows(&self, reach: Reach) -> bool {
            self.clouds_out || reach == Reach::Home
        }
        fn leans(&self) -> bool {
            true
        }
        fn cloud_first(&self) -> bool {
            self.cloud
        }
        fn speaks_at_home(&self) -> bool {
            true
        }
    }

    const HOME: &str = "http://192.0.2.10:7780/home/v1/tts";
    const OPENAI: &str = "https://api.openai.com/v1";

    /// OpenAI's voice set up in the panel.
    fn openai() -> Arc<crate::speech::cloud_speech::CloudSpeech> {
        use crate::speech::cloud_speech::{Change, CloudSpeech, Part};
        let config = crate::config::Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]));
        let db = Arc::new(Db::memory());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        let secrets = Arc::new(crate::secrets::SecretsService::new(db, None).unwrap());
        let cloud = CloudSpeech::new(settings, secrets, config.speech.asr, config.gateway.tts.own, true);
        let service = crate::speech::services::cards::at(OPENAI).unwrap().service();
        let key = Some("sk-test".into());
        let voice = Change { part: Part::Voice, service, model: None, voice: None, url: None, key, check: false };
        cloud.set(&voice, None).unwrap();
        Arc::new(cloud)
    }

    fn said_at(voice: Option<Arc<OwnSpeech>>) -> Option<String> {
        voice.map(|voice| voice.base_url())
    }

    /// docs/plans/hub-and-devices.md, stage 5: the cloud chosen in «Голос» of a speaker's hub changed nothing while a
    /// computer of the home could speak.
    #[test]
    fn the_cloud_a_person_chose_speaks_before_a_computer_that_could() {
        let station = |cloud: bool, clouds_out: bool| {
            let voice = VoiceService::new(&gateway(&[]), EventBus::new());
            voice.set_home(Arc::new(Chose { cloud, clouds_out }));
            voice.set_cloud(openai());
            assert_eq!(voice.use_ours(), TtsProvider::Mixed);
            voice
        };
        assert_eq!(said_at(station(false, true).speaker()).as_deref(), Some(HOME), "nobody chose: at home first");
        let chosen = station(true, true);
        assert!(chosen.cloud_first() && chosen.cloud_speaks());
        assert_eq!(said_at(chosen.speaker()).as_deref(), Some(OPENAI));
        assert_eq!(said_at(chosen.for_computer()).as_deref(), Some(OPENAI));
        assert!(chosen.describe(true).contains("the cloud's voice via"), "{}", chosen.describe(true));
        assert_eq!(said_at(chosen.at_home()).as_deref(), Some(HOME), "private words stay at home");
        // The regulator keeps the clouds in: the computer speaks, whatever is chosen.
        assert_eq!(said_at(station(true, false).speaker()).as_deref(), Some(HOME));
        // Alice chosen after it: hers on the speaker, and a phone, where she cannot speak, hears the cloud.
        chosen.use_yandex();
        assert_eq!((chosen.provider(true), said_at(chosen.for_computer())), (TtsProvider::Yandex, None));
        assert_eq!(said_at(chosen.for_phone()).as_deref(), Some(OPENAI));
    }

    /// The same for a hub on a computer: its cloud spoke in the talk there, and a speaker went on in the computer's own
    /// voice.
    #[test]
    fn the_cloud_chosen_on_a_computer_speaks_on_its_speakers_too() {
        use crate::speech::cloud_speech::{ComputerSpeech, Side};
        let own = "http://127.0.0.1:8091/v1";
        let kept = Arc::new(settings());
        let computer = VoiceService::new(&gateway(&[("TTS_OWN_URL", own), ("TTS_PROVIDER", "mixed")]), EventBus::new());
        computer.set_computer(kept.clone());
        computer.set_cloud(openai());
        assert_eq!(said_at(computer.speaker()).as_deref(), Some(own));
        ComputerSpeech { voice: Side::Cloud, ..ComputerSpeech::default() }.write(&kept, None).unwrap();
        assert_eq!(said_at(computer.speaker()).as_deref(), Some(OPENAI));
        assert_eq!(said_at(computer.for_computer()).as_deref(), Some(OPENAI));
        ComputerSpeech::default().write(&kept, None).unwrap();
        assert_eq!(said_at(computer.speaker()).as_deref(), Some(own));
    }

    /// «Послушать» at every voice (docs/plans/one-interface.md, stage 10): who says one phrase in the asked voice, and
    /// why nobody does.
    #[test]
    fn a_phrase_in_another_voice_comes_from_the_catalogs_server_and_an_own_voice_only_when_chosen() {
        let catalog = |id: &str| AskedVoice::Catalog { model_id: id.into(), voice_id: None };
        let local = VoiceService::new(&gateway(&[("TTS_OWN_URL", "http://127.0.0.1:8091/v1")]), EventBus::new());
        assert!(matches!(local.sampler(&catalog("yandex")), Err(NotHere::Alice)));
        assert!(matches!(local.sampler(&catalog("piper-ru_RU-irina-medium")), Err(NotHere::Unknown)), "no catalog");
        local.set_catalog(Arc::new(Catalog));
        match local.sampler(&catalog("piper-ru_RU-irina-medium")) {
            Ok(Sampler::Server { model, voice, .. }) => {
                assert_eq!((model.as_str(), voice.as_str()), ("piper", "irina"))
            }
            _ => panic!("the computer's server says it"),
        }
        assert!(matches!(local.sampler(&catalog("piper-nobody")), Err(NotHere::Unknown)));
        // An own voice: only the chosen one, never another one's server started for a phrase.
        assert!(matches!(local.sampler(&catalog("own:v1")), Err(NotHere::OwnNotChosen)));
        local.use_own("f5", "v1", None, None).unwrap();
        assert!(matches!(local.sampler(&catalog("own:v1")), Ok(Sampler::Chosen(_))));
        assert!(matches!(local.sampler(&catalog("own:v2")), Err(NotHere::OwnNotChosen)));
        // No voice server of ours; a server in the cloud while the regulator keeps the clouds in; no cloud voice.
        let bare = VoiceService::new(&gateway(&[]), EventBus::new());
        bare.set_catalog(Arc::new(Catalog));
        assert!(matches!(bare.sampler(&catalog("piper-ru_RU-irina-medium")), Err(NotHere::NoServer)));
        assert!(matches!(
            bare.sampler(&AskedVoice::Cloud { voice: "coral".into(), service: None }),
            Err(NotHere::NoCloud)
        ));
        let far = VoiceService::new(&gateway(&[("TTS_OWN_URL", "https://tts.example.invalid/v1")]), EventBus::new());
        far.set_catalog(Arc::new(Catalog));
        far.set_home(Arc::new(Helpers { speech: None, allows: false, leans: true }));
        assert!(matches!(far.sampler(&catalog("piper-ru_RU-irina-medium")), Err(NotHere::Shut)));
    }

    #[test]
    fn the_provider_a_computer_speaks_with_is_its_stored_choice_when_it_can_speak_it() {
        let own = gateway(&[("TTS_OWN_URL", "http://127.0.0.1:8091/v1")]).tts;
        let env_own = gateway(&[("TTS_OWN_URL", "http://127.0.0.1:8091/v1"), ("TTS_PROVIDER", "own")]).tts;
        let none = gateway(&[]).tts;
        assert_eq!(provider_at_start(&own, Some(TtsProvider::Mixed)), TtsProvider::Mixed);
        assert_eq!(provider_at_start(&own, None), TtsProvider::Yandex, "the env's");
        assert_eq!(provider_at_start(&env_own, Some(TtsProvider::Mixed)), TtsProvider::Own, "the env's own kept");
        assert_eq!(provider_at_start(&env_own, Some(TtsProvider::Yandex)), TtsProvider::Yandex);
        assert_eq!(provider_at_start(&none, Some(TtsProvider::Mixed)), TtsProvider::Yandex, "no voice server of ours");
    }
}
