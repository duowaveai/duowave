//! The characters' voices (a PC's build): what their packages bring, laid out in the voice lab as voices of its own —
//! `voices/c-<package>-<character>-<engine>/` with `meta.json` saying `origin: "package"` — for every engine the
//! package has a snapshot for, installed or not (they are 13–200 KB). A snapshot taken with other weights than the
//! engine's here is not laid out: that voice is taken again from the package's reference when it is chosen. A package
//! removed takes its voices with it.
//!
//! A character of several languages has a voice for each: the source's is the one chosen, a kit's lies beside it
//! (`…-<engine>-<language>`, meta.json `kitOf`), and a phrase is said in the voice of its language
//! (`VoiceStore::said_by`). A kit whose snapshot does not fit the engine here has no voice of its own: the source's
//! says its phrases.
//!
//! Choosing a character's voice goes through the models (src/models): its card `own:c-…`, with what it needs when
//! its engine is not here, and the pending choice that switches it on when the engine is installed.

use std::collections::HashSet;
use std::sync::Arc;

use serde_json::{json, Value};

use super::contributes::{Character, Reference, Snapshot, KNOWN_ENGINES};
use super::{drop_package, fallback_elsewhere};
use super::{ChosenVoice, FallbackView, Gender, VoiceState, VoiceView};
use crate::core::events::Actor;
use crate::models::models_service::{engine_needs, Chosen, EngineState, VoiceRequest, OWN_PREFIX};
use crate::models::{ModelsService, OwnVoices};
use crate::platform::http::ApiError;
use crate::settings::definitions::{VoiceRecipe, HOME_VOICE_ENGINES, TURBO_VOICE_ENGINES};
use crate::settings::SettingsService;
use crate::utils::time::now_iso;
use crate::voice_lab::clone_engines::{same_revision, spec, EngineId};
use crate::voice_lab::VoiceLabService;

/// A character's voice in the voice lab, for one engine.
pub fn voice_id(character: &Character, engine: &str) -> String {
    format!("c-{}-{}-{}", character.package, character.local, engine)
}

/// The same voice in another of its languages, beside the one chosen.
pub fn kit_voice_id(character: &Character, engine: &str, language: &str) -> String {
    format!("{}-{language}", voice_id(character, engine))
}

/// A voice to lay out: a character's in its source language, or in another one (`kit_of` — the source's).
struct Piece<'a> {
    id: String,
    engine: &'a str,
    snapshot: &'a Snapshot,
    reference: Option<&'a Reference>,
    kit_of: Option<String>,
}

/// The model named for a character (`<package>:<local>`); by a package's id — the one named for a character of it.
pub fn named_in(mut named: std::collections::BTreeMap<String, String>, character: &str) -> Option<String> {
    if let Some(engine) = named.remove(character) {
        return Some(engine);
    }
    if character.contains(':') {
        return None;
    }
    let theirs = format!("{character}:");
    named.into_iter().find(|(id, _)| id.starts_with(&theirs)).map(|(_, engine)| engine)
}

/// The built-in Piper voices, any of which may stand in for a hidden character's voice.
const ANY_PIPER: [&str; 4] = ["piper-denis", "piper-dmitri", "piper-ruslan", "piper-irina"];

/// Every voice a character's package has a snapshot for: its own by engine, then its other languages'.
fn pieces(character: &Character) -> Vec<Piece<'_>> {
    let own = character.voices.iter().map(|(engine, snapshot)| Piece {
        id: voice_id(character, engine),
        engine,
        snapshot,
        reference: character.reference.as_ref(),
        kit_of: None,
    });
    let kits = character.kits.iter().flat_map(|(language, kit)| {
        kit.voices.iter().map(move |(engine, snapshot)| Piece {
            id: kit_voice_id(character, engine, language),
            engine,
            snapshot,
            reference: kit.reference.as_ref(),
            kit_of: Some(voice_id(character, engine)),
        })
    });
    own.chain(kits).collect()
}

pub struct CharacterVoices {
    lab: Arc<VoiceLabService>,
    models: Arc<ModelsService>,
    /// The voice lab as the models see it: the engines' states in one language.
    own: Arc<dyn OwnVoices>,
    /// Where the model a Турбо's centre named for a character is kept (`TURBO_VOICE_ENGINES`).
    settings: Arc<SettingsService>,
}

impl CharacterVoices {
    pub fn new(
        lab: Arc<VoiceLabService>,
        models: Arc<ModelsService>,
        own: Arc<dyn OwnVoices>,
        settings: Arc<SettingsService>,
    ) -> Arc<CharacterVoices> {
        Arc::new(CharacterVoices { lab, models, own, settings })
    }

    /// The model the centre named for this character's voice here (clean-path check 18.11, item 40), if any.
    /// Asked by a package's id (a plan before its character is here), the one named for a character of it.
    pub fn named_engine(&self, character: &str) -> Option<String> {
        let named = |setting| named_in(self.settings.get(setting, None)?, character);
        // A computer that is the home's centre itself: the owner's choice is kept there, by the package too while the
        // character is not here yet.
        named(&TURBO_VOICE_ENGINES).or_else(|| named(&HOME_VOICE_ENGINES)).or_else(|| {
            let (package, _) = character.split_once(':')?;
            self.settings.get(&HOME_VOICE_ENGINES, None)?.remove(package)
        })
    }

    /// A package removed: the models its centre named for its characters' voices go with it.
    pub fn forget_engines(&self, package: &str) {
        let Some(mut named) = self.settings.get(&TURBO_VOICE_ENGINES, None) else { return };
        if drop_package(&mut named, package) {
            if let Err(error) = self.settings.set(&TURBO_VOICE_ENGINES, &named, None) {
                tracing::warn!(target: "characters", "{package}: the models named for it not forgotten: {}", error.message);
            }
        }
    }

    /// Keeps the model the centre named for a character's voice: its voice goes with it from now on.
    pub fn name_engine(&self, character: &str, engine: &str) -> Result<(), ApiError> {
        let mut named = self.settings.get(&TURBO_VOICE_ENGINES, None).unwrap_or_default();
        if named.get(character).map(String::as_str) == Some(engine) {
            return Ok(());
        }
        named.insert(character.to_string(), engine.to_string());
        self.settings.set(&TURBO_VOICE_ENGINES, &named, None)
    }

    /// For a Турбо's plan: the model its voice would go with here (`wanted` first — the centre's word —, then the one
    /// the centre named before, then its own pick) and its fallback voice.
    pub async fn turbo_choice(
        &self,
        character: &Character,
        wanted: Option<&str>,
    ) -> (Option<String>, Option<FallbackView>) {
        let engines = self.own.engines().await;
        let engine = wanted
            .and_then(|wanted| self.usable(character, &engines, wanted))
            .or_else(|| self.pick(character, &engines))
            .map(|(engine, _)| engine.id.clone());
        (engine, self.fallback(character).await)
    }

    /// An engine by its id when the character's voice can go with it here: it runs here, and the package has a
    /// snapshot for it, or a reference to take one, or the voice is made already. Whether the voice is made.
    fn usable<'a>(
        &self,
        character: &Character,
        engines: &'a [EngineState],
        id: &str,
    ) -> Option<(&'a EngineState, bool)> {
        let engine = engines.iter().find(|engine| engine.id == id && engine.status != "unsupported")?;
        if !self.fits(engine) {
            return None;
        }
        let made = self.lab.store.voice(&voice_id(character, &engine.id)).is_some();
        let possible = made || character.voices.contains_key(&engine.id) || character.reference.is_some();
        possible.then_some((engine, made))
    }

    /// The revision of an engine's weights here: the installed one's, else the one this gateway installs.
    fn revision(&self, engine: EngineId) -> String {
        self.lab.installed_revision(engine).unwrap_or_else(|| spec(engine).revision.to_string())
    }

    /// The packages' snapshots laid out as voices; the voices of characters gone removed (not the one speaking).
    pub fn lay_out(&self, characters: &[Character]) {
        let store = &self.lab.store;
        let existing: std::collections::HashMap<String, serde_json::Map<String, Value>> =
            store.package_voices().into_iter().collect();
        let mut wanted = HashSet::new();
        for character in characters {
            for engine in KNOWN_ENGINES {
                wanted.insert(voice_id(character, engine));
            }
            for (language, kit) in &character.kits {
                wanted.extend(kit.voices.keys().map(|engine| kit_voice_id(character, engine, language)));
            }
            for Piece { id, engine, snapshot, reference, kit_of } in pieces(character) {
                let Some(engine_id) = EngineId::parse(engine) else { continue };
                let fits =
                    snapshot.model.as_deref().is_some_and(|model| same_revision(model, &self.revision(engine_id)));
                if !fits {
                    // Taken again from its reference when chosen; a voice already taken for it stays.
                    continue;
                }
                let current = existing.get(&id).is_some_and(|meta| {
                    meta.get("taken").and_then(Value::as_str) == Some("snapshot")
                        && meta.get("packageVersion").and_then(Value::as_str) == Some(character.version.as_str())
                        && store.voice(&id).is_some()
                });
                if current {
                    continue;
                }
                let snapshot_file = character.asset(&snapshot.file);
                let recording = reference.map(|reference| character.asset(&reference.file));
                let mut files: Vec<(&str, &std::path::Path)> = vec![("voice.pt", snapshot_file.as_path())];
                if let Some(recording) = recording.as_deref().filter(|recording| recording.is_file()) {
                    files.push(("ref.wav", recording));
                }
                let mut meta = json!({
                    "id": id,
                    "name": character.title,
                    "engine": engine,
                    "origin": "package",
                    "package": character.package,
                    "packageVersion": character.version,
                    "character": character.local,
                    "model": snapshot.model,
                    "taken": "snapshot",
                    "createdAt": now_iso(),
                    "samples": [],
                });
                if let Some(reference) = reference {
                    meta["reference"] = json!({ "words": reference.text });
                }
                if let Some(source) = kit_of {
                    meta["kitOf"] = json!(source);
                }
                match store.place_voice(&id, &files, &meta) {
                    Ok(()) => tracing::info!(target: "characters", "{}: voice {id} laid out", character.id),
                    Err(error) => {
                        tracing::warn!(target: "characters", "{}: voice {id} not laid out: {error}", character.id)
                    }
                }
            }
            for engine in KNOWN_ENGINES {
                self.name_languages(character, engine);
            }
        }
        let speaking = self.speaking();
        for id in existing.keys().filter(|id| !wanted.contains(*id)) {
            if speaking.as_deref() == Some(id.as_str()) {
                tracing::warn!(target: "characters", "voice {id}: its character is gone, but it speaks — kept until another is chosen");
                continue;
            }
            match store.remove(id) {
                Ok(()) => tracing::info!(target: "characters", "voice {id} removed with its package"),
                Err(error) => tracing::warn!(target: "characters", "voice {id} not removed: {error}"),
            }
        }
    }

    /// The chosen voice's meta.json names the language it speaks and the voices beside it in the others: a phrase
    /// finds its voice there. Written only when it says something else.
    fn name_languages(&self, character: &Character, engine: &str) {
        let store = &self.lab.store;
        let id = voice_id(character, engine);
        if store.voice(&id).is_none() {
            return;
        }
        let Some(meta) = store.meta(&id) else { return };
        let kits: serde_json::Map<String, Value> = character
            .kits
            .keys()
            .map(|language| (language, kit_voice_id(character, engine, language)))
            .filter(|(_, kit)| store.voice(kit).is_some())
            .map(|(language, kit)| (language.clone(), json!(kit)))
            .collect();
        let known = meta.get("kits").and_then(Value::as_object).cloned().unwrap_or_default();
        if meta.get("language").and_then(Value::as_str) == Some(character.source.as_str()) && known == kits {
            return;
        }
        let fields =
            serde_json::Map::from_iter([("language".into(), json!(character.source)), ("kits".into(), kits.into())]);
        if let Err(error) = store.patch_meta(&id, fields) {
            tracing::warn!(target: "characters", "{}: voice {id}: its languages not kept: {error}", character.id);
        }
    }

    /// A voice card by its id, when this gateway knows it: its title and whether its file is here.
    fn card(&self, id: &str) -> Option<FallbackView> {
        let (title, installed) = self.models.voice_card(id)?;
        Some(FallbackView { card_id: id.to_string(), title, installed })
    }

    /// The own voice speaking now, by its id in the voice lab.
    fn speaking(&self) -> Option<String> {
        self.models.chosen_voice()?.model_id.strip_prefix(OWN_PREFIX).map(str::to_string)
    }

    /// The voices of characters their feeds hide (docs/plans/custom-feeds.md): one waiting for its engine is
    /// forgotten; one that speaks gives the place to a fallback here — the character's own, a like one by its gender,
    /// else any of the home's language that is here. With none here it keeps speaking, and the log says so.
    pub fn step_aside(&self, hidden: &[Character]) {
        let theirs = |card: &str| {
            let id = card.strip_prefix(OWN_PREFIX).unwrap_or(card);
            hidden.iter().find(|character| id.starts_with(&format!("c-{}-{}-", character.package, character.local)))
        };
        if self.models.pending_card().as_deref().and_then(theirs).is_some() {
            self.models.clear_pending(None);
        }
        let Some(speaking) = self.speaking() else { return };
        let Some(character) = theirs(&speaking) else { return };
        let Some(card) = self.stand_in(Some(character), None) else {
            tracing::warn!(target: "characters", "{}: hidden, but no fallback voice is here — its voice keeps speaking", character.id);
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        let (models, id) = (self.models.clone(), character.id.clone());
        runtime.spawn(async move {
            match models.choose(VoiceRequest::card(&card), None).await {
                Ok(_) => tracing::info!(target: "characters", "{id}: hidden — {card} speaks now"),
                Err(error) => {
                    tracing::warn!(target: "characters", "{id}: hidden, but {card} is not on: {}", error.message)
                }
            }
        });
    }

    /// The card of a simple voice that is here and may speak for a cloned one: the character's own fallback, a like one
    /// by its gender, the home language's usual one, else any of the home's language. For a text of other letters than
    /// the home's (a Russian character in an English home) one of the text's language comes first.
    pub fn stand_in(&self, character: Option<&Character>, text: Option<&str>) -> Option<String> {
        let home = crate::locale::current(&self.settings);
        let cyrillic = |language: &str| matches!(language, "ru" | "uk");
        let read = text
            .and_then(crate::locale::letters_to_read)
            .filter(|letters| cyrillic(letters) != cyrillic(&home))
            .map(str::to_string);
        let of = |language: &str| {
            let usual = self.models.default_cards(language);
            let mut wanted = character.map(|character| character.fallbacks(language)).unwrap_or_default();
            wanted.extend(usual.iter().map(String::as_str));
            if language == crate::locale::SOURCE {
                wanted.extend(ANY_PIPER);
            }
            wanted.into_iter().filter_map(|card| self.card(card)).find(|card| card.installed).map(|card| card.card_id)
        };
        read.and_then(|language| of(&language)).or_else(|| of(&home))
    }

    /// A package may go only when none of its characters' voices speaks.
    pub fn before_removal(&self, package: &str) -> Result<(), ApiError> {
        let prefix = format!("c-{package}-");
        match self.speaking() {
            Some(id) if id.starts_with(&prefix) => Err(ApiError::conflict(crate::tr!(services::this_character_s))),
            _ => Ok(()),
        }
    }

    /// The fallback voice in the home's language: the character's own choice when this gateway has it, else a like
    /// voice by its gender, one that is downloaded first. Where the named one has no build, Piper's of that gender. With none for this language — a kit that names no voice, or
    /// a language its package has nothing in — the language's own default voice: never one of another language.
    async fn fallback(&self, character: &Character) -> Option<FallbackView> {
        let home = crate::locale::current(&self.settings);
        let mut known: Vec<FallbackView> =
            character.fallbacks(&home).into_iter().filter_map(|card| self.card(card)).collect();
        if let Some(index) = known.iter().position(|card| card.installed) {
            return Some(known.swap_remove(index));
        }
        // One of any gender that names no voice at all leaves the home's as it is.
        let sounds =
            character.fallback_voice.is_some() || matches!(character.gender, Some(Gender::Male | Gender::Female));
        let elsewhere = || fallback_elsewhere(&home, character.gender).and_then(|card| self.card(card));
        known.into_iter().next().or_else(|| elsewhere().or_else(|| self.usual_card(&home)).filter(|_| sounds))
    }

    /// The home's usual voice: one already here first, else the first to download.
    fn usual_card(&self, home: &str) -> Option<FallbackView> {
        let mut cards: Vec<FallbackView> =
            self.models.default_cards(home).iter().filter_map(|card| self.card(card)).collect();
        let index = cards.iter().position(|card| card.installed).unwrap_or(0);
        (index < cards.len()).then(|| cards.swap_remove(index))
    }

    /// The engine a character's voice goes with here, and how it stands: one with a voice ready first, then one
    /// installed that can take it from the reference, then one being installed, then one to install.
    /// Whether an engine has room here: installed or coming already, or its install fits on the disk — one that does
    /// not is never downloaded (clean-path check 18.11, item 40).
    fn fits(&self, engine: &EngineState) -> bool {
        engine.status != "missing" || engine.disk_mb <= self.lab.free_disk_mb()
    }

    /// The model the centre named for it goes first, when it can (clean-path check 18.11, item 40). A model to install
    /// that does not fit on the disk is not picked.
    fn pick<'a>(&self, character: &Character, engines: &'a [EngineState]) -> Option<(&'a EngineState, bool)> {
        if let Some(named) = self.named_engine(&character.id).and_then(|named| self.usable(character, engines, &named))
        {
            return Some(named);
        }
        let usable = |engine: &EngineState| {
            let made = self.lab.store.voice(&voice_id(character, &engine.id)).is_some();
            let snapshot = character.voices.contains_key(&engine.id);
            (made, made || snapshot || character.reference.is_some())
        };
        let order = |status: &str, made_only: bool| {
            engines.iter().find(|engine| {
                let (made, possible) = usable(engine);
                engine.status == status && self.fits(engine) && if made_only { made } else { possible }
            })
        };
        order("ready", true)
            .map(|engine| (engine, true))
            .or_else(|| order("ready", false).map(|engine| (engine, false)))
            .or_else(|| order("installing", false).map(|engine| (engine, usable(engine).0)))
            .or_else(|| {
                // To install: one the package has a snapshot for first.
                engines
                    .iter()
                    .find(|engine| {
                        engine.status == "missing" && self.fits(engine) && character.voices.contains_key(&engine.id)
                    })
                    .or_else(|| order("missing", false))
                    .map(|engine| (engine, usable(engine).0))
            })
    }

    /// How a character's voice stands here, and whether it is the one that speaks.
    pub async fn plan(&self, character: &Character) -> VoiceView {
        let (speaks, instead) = self.now(character);
        VoiceView { speaks: Some(speaks), instead, ..self.standing(character).await }
    }

    /// Whether the home speaks with this character's own voice, with whichever engine; if with another voice of ours,
    /// which one.
    fn now(&self, character: &Character) -> (bool, Option<String>) {
        let Some(voice) = self.models.speaking_voice() else { return (false, None) };
        match voice.model_id.strip_prefix(OWN_PREFIX) {
            Some(own) if own.starts_with(&format!("c-{}-{}-", character.package, character.local)) => (true, None),
            Some(own) => (false, self.lab.store.voice(own).map(|voice| voice.name)),
            None => (false, self.models.voice_card(&voice.model_id).map(|(title, _)| title)),
        }
    }

    /// With no voice server of ours (a hub on a home server) neither its own voice nor the fallback one sounds here:
    /// the character answers in the voice there is.
    async fn standing(&self, character: &Character) -> VoiceView {
        if !self.models.has_own_speech() {
            let state = if character.speaks() { VoiceState::Unsupported } else { VoiceState::None };
            return VoiceView { state, ..VoiceView::none() };
        }
        let fallback = self.fallback(character).await;
        if !character.speaks() {
            return match fallback {
                Some(fallback) => {
                    VoiceView { state: VoiceState::Fallback, fallback: Some(fallback), ..VoiceView::none() }
                }
                None => VoiceView::none(),
            };
        }
        let engines = self.own.engines().await;
        let Some((engine, _made)) = self.pick(character, &engines) else {
            let no_room = engines.iter().any(|engine| engine.status == "missing" && !self.fits(engine));
            let room = no_room.then(|| crate::tr!(placement::this_character_s));
            let reason = room
                .or_else(|| engines.iter().find_map(|engine| engine.reason.clone()))
                .unwrap_or_else(|| crate::tr!(services::this_character_s_voice));
            let state = if fallback.is_some() { VoiceState::Fallback } else { VoiceState::Unsupported };
            return VoiceView { state, fallback, reason: Some(reason), ..VoiceView::none() };
        };
        let id = voice_id(character, &engine.id);
        let job = self.own.job();
        let (state, needs, progress) = match engine.status.as_str() {
            "ready" => {
                // Being taken from its reference now.
                let imprinting =
                    job.as_ref().is_some_and(|job| job.running && job.kind == "imprint" && job.engine == engine.id);
                let made = self.lab.store.voice(&id).is_some();
                if !made && imprinting {
                    (VoiceState::Installing, None, job.map(|job| job.percent))
                } else {
                    (VoiceState::Ready, None, None)
                }
            }
            "installing" => {
                let progress = job.filter(|job| job.running && job.kind == "install").map(|job| job.percent);
                (VoiceState::Installing, serde_json::to_value(engine_needs(engine, Vec::new())).ok(), progress)
            }
            _ => (VoiceState::Needs, serde_json::to_value(engine_needs(engine, Vec::new())).ok(), None),
        };
        VoiceView {
            state,
            engine: Some(engine.id.clone()),
            card_id: Some(format!("{OWN_PREFIX}{id}")),
            fallback,
            needs,
            progress,
            ..VoiceView::none()
        }
    }

    /// What its voice is imprinted from when its package has no snapshot that fits this engine.
    fn recipe(&self, character: &Character, engine: &str) -> Option<VoiceRecipe> {
        let reference = character.reference.as_ref()?;
        Some(VoiceRecipe {
            voice: voice_id(character, engine),
            engine: engine.to_string(),
            reference: character.asset(&reference.file).to_string_lossy().into_owned(),
            text: reference.text.clone(),
            name: character.title.clone(),
            package: character.package.clone(),
            version: character.version.clone(),
            character: character.local.clone(),
        })
    }

    /// The character's voice chosen: its own when its engine is here (taken from its reference first when needed);
    /// its engine downloaded with `install` — the fallback speaking meanwhile — and switched on when it is there;
    /// the fallback where its own cannot be.
    pub async fn choose(
        &self,
        character: &Character,
        install: bool,
        anyway: bool,
        actor: Option<Actor>,
    ) -> Result<ChosenVoice, ApiError> {
        let plan = self.plan(character).await;
        let own = |card: &str, install: bool| {
            let id = card.strip_prefix(OWN_PREFIX).unwrap_or(card);
            let engine = plan.engine.clone().unwrap_or_default();
            let made = self.lab.store.voice(id).is_some();
            VoiceRequest {
                install,
                anyway,
                recipe: if made { None } else { self.recipe(character, &engine) },
                ..VoiceRequest::card(card)
            }
        };
        let answer = |chosen: Chosen, state: VoiceState| match chosen {
            Chosen::Active(_) => ChosenVoice { state, needs: None, pending: None },
            Chosen::Pending(pending) => {
                ChosenVoice { state: VoiceState::Installing, needs: None, pending: serde_json::to_value(pending).ok() }
            }
        };
        match plan.state {
            VoiceState::Ready => {
                let card = plan.card_id.clone().unwrap_or_default();
                // A voice to take from its reference is local work: no download to agree to.
                let chosen = self.models.choose(own(&card, true), actor).await?;
                Ok(answer(chosen, VoiceState::Ready))
            }
            VoiceState::Installing | VoiceState::Needs if !install => {
                Ok(ChosenVoice { state: plan.state, needs: plan.needs, pending: None })
            }
            VoiceState::Installing | VoiceState::Needs => {
                // The fallback speaks while the engine comes.
                if let Some(fallback) = plan.fallback.as_ref().filter(|fallback| fallback.installed) {
                    if let Err(error) = self.models.choose(VoiceRequest::card(&fallback.card_id), actor.clone()).await {
                        tracing::warn!(target: "characters", "{}: the fallback voice is not on: {}", character.id, error.message);
                    }
                }
                let card = plan.card_id.clone().unwrap_or_default();
                let chosen = self.models.choose(own(&card, true), actor).await?;
                Ok(answer(chosen, VoiceState::Ready))
            }
            VoiceState::Fallback => match plan.fallback {
                Some(fallback) if fallback.installed => {
                    self.models.choose(VoiceRequest::card(&fallback.card_id), actor).await?;
                    Ok(ChosenVoice { state: VoiceState::Fallback, needs: None, pending: None })
                }
                Some(fallback) => {
                    let request = VoiceRequest { install, ..VoiceRequest::card(&fallback.card_id) };
                    match self.models.choose(request, actor).await {
                        Ok(chosen) => Ok(answer(chosen, VoiceState::Fallback)),
                        // Its file is not here and it was not asked for: what it needs.
                        Err(error) if error.status == axum::http::StatusCode::CONFLICT => Ok(ChosenVoice {
                            state: VoiceState::Fallback,
                            needs: error.errors.and_then(|errors| errors.get("needs").cloned()),
                            pending: None,
                        }),
                        Err(error) => Err(error),
                    }
                }
                None => Ok(ChosenVoice { state: VoiceState::Fallback, needs: None, pending: None }),
            },
            VoiceState::Unsupported | VoiceState::None => {
                Ok(ChosenVoice { state: plan.state, needs: None, pending: None })
            }
        }
    }
}

/// What the characters ask of their voices (characters/mod.rs, «Мозг»): the computer's answer.
impl crate::characters::CharacterVoicing for CharacterVoices {
    fn turbo_choice<'a>(
        &'a self,
        character: &'a Character,
        wanted: Option<&'a str>,
    ) -> futures::future::BoxFuture<'a, (Option<String>, Option<FallbackView>)> {
        Box::pin(CharacterVoices::turbo_choice(self, character, wanted))
    }

    fn plan<'a>(&'a self, character: &'a Character) -> futures::future::BoxFuture<'a, VoiceView> {
        Box::pin(CharacterVoices::plan(self, character))
    }

    fn name_engine(&self, character: &str, engine: &str) -> Result<(), ApiError> {
        CharacterVoices::name_engine(self, character, engine)
    }

    fn forget_engines(&self, package: &str) {
        CharacterVoices::forget_engines(self, package)
    }

    fn lay_out(&self, characters: &[Character]) {
        CharacterVoices::lay_out(self, characters)
    }

    fn step_aside(&self, hidden: &[Character]) {
        CharacterVoices::step_aside(self, hidden)
    }

    fn choose<'a>(
        &'a self,
        character: &'a Character,
        install: bool,
        anyway: bool,
        actor: Option<Actor>,
    ) -> futures::future::BoxFuture<'a, Result<ChosenVoice, ApiError>> {
        Box::pin(CharacterVoices::choose(self, character, install, anyway, actor))
    }

    fn before_removal(&self, package: &str) -> Result<(), ApiError> {
        CharacterVoices::before_removal(self, package)
    }
}
