//! Характер, которым отвечает помощник. Карточки живут в базе — сеются из встроенных при старте, upsert по id, без
//! дублей — и выбор ссылается на них по id. Текст хранится рядом: применяется то, что сказано, а не что в карточке
//! сейчас (карточку могли обновить). Читается на каждый вопрос — смена без рестарта. Приоритет: характер из пульта,
//! затем DIALOG_SYSTEM_PROMPT_FILE (полный промт, прежний механизм из env), затем стандартный. Правила речи шлюз
//! добавляет к любому характеру сам.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use rusqlite::params;
use serde::Serialize;
use serde_json::{Map, Value};

use super::system_prompt::{
    alice_positions, alice_text, alice_text_before, alice_tones, build_character_prompt, build_computer_prompt,
    build_system_prompt, computer_lang, computer_preset, computer_text, computer_tones, is_legacy_text,
    is_package_character, legacy, load_system_prompt, persona_presets, Channel, Legacy, PersonaPreset, SystemPrompt,
    ALICE, DEFAULT_PERSONA,
};
use crate::config::DialogConfig;
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::memory::text::Lang;
use crate::platform::http::ApiError;
use crate::settings::definitions::{Persona, PERSONA, ROOMS};
use crate::settings::SettingsService;
use crate::storage::Db;
use crate::utils::time::now_iso;

/// A card's text edited by its owner: a character's prompt with its tones runs to some 5000 characters.
const MAX_EDITED: usize = 6000;

/// Откуда характер: из пульта, из файла DIALOG_SYSTEM_PROMPT_FILE или стандартный.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PersonaSource {
    Panel,
    File,
    Default,
}

/// Характер, как его показывает пульт: говорящий текст и карточки на выбор.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonaView {
    /// Текст, которым помощник отвечает сейчас (стандартный, если пульт ничего не выбирал).
    pub persona: String,
    /// id карточки, чей текст говорит; null — свой характер.
    pub active_preset: Option<String>,
    pub source: PersonaSource,
    pub presets: Vec<PersonaPreset>,
}

pub struct PersonaService {
    system_prompt_file: Option<PathBuf>,
    db: Arc<Db>,
    settings: Arc<SettingsService>,
    events: EventBus,
    /// A package's character as it is chosen today, with these tones (src/characters).
    packages: std::sync::OnceLock<PackagePersona>,
}

/// A package's character by its id as the house's persona, with these tones; None — not installed here.
pub type PackagePersona = Box<dyn Fn(&str, Option<&BTreeMap<String, usize>>) -> Option<Persona> + Send + Sync>;

impl PersonaService {
    /// The service, with the built-in cards seeded: a repeated seed updates them, never duplicates.
    pub fn new(
        config: &DialogConfig,
        db: Arc<Db>,
        settings: Arc<SettingsService>,
        events: EventBus,
    ) -> rusqlite::Result<PersonaService> {
        let service = PersonaService {
            system_prompt_file: config.system_prompt_file.clone(),
            db,
            settings,
            events,
            packages: std::sync::OnceLock::new(),
        };
        service.seed()?;
        Ok(service)
    }

    /// Where a package's character is read whole, with its other languages: the cards' table has one text of it.
    pub fn link_packages(&self, packages: PackagePersona) {
        let _ = self.packages.set(packages);
    }

    /// At each start. A card's row is written only when this build changed the card: written anew with its time at
    /// every start, it moved the settings revision, and the computer of the pair took a copy for nothing
    /// (characters/mod.rs, `store`).
    fn seed(&self) -> rusqlite::Result<()> {
        let at = now_iso();
        self.db.transaction(|t| {
            for preset in persona_presets() {
                t.execute(
                    "INSERT INTO characters (id, title, description, badge, text, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT (id) DO UPDATE SET title = excluded.title, description = excluded.description,
                     badge = excluded.badge, text = excluded.text, updated_at = excluded.updated_at
                     WHERE characters.title IS NOT excluded.title OR characters.description IS NOT excluded.description
                     OR characters.badge IS NOT excluded.badge OR characters.text IS NOT excluded.text",
                    params![preset.id, preset.title, preset.description, preset.badge, preset.text, at],
                )?;
            }
            // The cards of before (Стандартная, Ироничная, …) are ДиВи's positions now: their rows go; a package's stay.
            let ids: Vec<String> = persona_presets().into_iter().map(|preset| preset.id).collect();
            let mut statement = t.prepare("SELECT id FROM characters WHERE package IS NULL")?;
            let stale: Vec<String> = statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?
                .into_iter()
                .filter(|id| !ids.contains(id))
                .collect();
            drop(statement);
            for id in stale {
                t.execute("DELETE FROM characters WHERE id = ?1", params![id])?;
            }
            Ok(())
        })
    }

    /// Системный промт для модели: характер человека (свой, если он задан), затем характер пульта с правилами речи,
    /// а без него — файл из env или встроенный.
    pub fn system_prompt(&self, user_id: Option<&str>) -> SystemPrompt {
        match self.stored(user_id) {
            Some(persona) => SystemPrompt { text: station_prompt(&self.spoken(persona, None)), problem: None },
            None => load_system_prompt(self.system_prompt_file.as_deref()),
        }
    }

    /// The same for a channel. On a computer (a talk without a station, src/talk) no word of a station goes in: the
    /// built-in character is put together anew from its regulators under the name of that talk, a package's character
    /// gets no line about the station's wake word, and the rules of speech are the computer's. The owner's own text —
    /// an edited card, one's own character, the prompt file — is said as written.
    pub fn system_prompt_for(&self, user_id: Option<&str>, channel: Channel) -> SystemPrompt {
        if channel == Channel::Station {
            return self.system_prompt(user_id);
        }
        match self.on_a_computer(user_id) {
            Ok(text) => SystemPrompt { text: build_computer_prompt(&text), problem: None },
            Err(whole) => whole,
        }
    }

    /// Who speaks on a computer, for a live model: it has rules of speech of its own, and what this computer can do is
    /// not its business (docs/plans/audio-providers.md, stage 4).
    pub fn character_on_computer(&self) -> String {
        self.on_a_computer(None).unwrap_or_else(|whole| whole.text)
    }

    /// The character's text on a computer, before the rules of speech. `Err`: a whole prompt of the owner's, said as
    /// written on any channel.
    fn on_a_computer(&self, user_id: Option<&str>) -> Result<String, SystemPrompt> {
        match self.stored(user_id) {
            Some(persona) if built_in_as_given(&persona) => Ok(computer_text(self.lang(), persona.tones.as_ref())),
            Some(persona) => Ok(self.spoken(persona, None).text),
            None => match &self.system_prompt_file {
                Some(file) => {
                    let own = load_system_prompt(Some(file));
                    if own.problem.is_none() {
                        return Err(own);
                    }
                    Ok(computer_text(self.lang(), None))
                }
                None => Ok(computer_text(self.lang(), None)),
            },
        }
    }

    /// The prompt in a device's room (docs/plans/home-and-devices.md, «Комнаты»): its room's character when it has one
    /// — «Бублик» in the nursery —, else the home's. The memory and the people stay the home's either way. A character
    /// of several languages answers a phrase in `language` with its text in it (`spoken`).
    pub fn system_prompt_in(&self, device: Option<&str>, channel: Channel, language: Option<&str>) -> SystemPrompt {
        let room = device.and_then(|device| self.settings.get(&ROOMS, None)?.remove(device)?.persona);
        let several = || self.stored(None).filter(|persona| persona.kits.is_some());
        let Some(persona) = room.map(upgrade).or_else(several) else { return self.system_prompt_for(None, channel) };
        let persona = self.spoken(persona, language);
        let text = match channel {
            Channel::Station => station_prompt(&persona),
            Channel::Computer if built_in_as_given(&persona) => {
                build_computer_prompt(&computer_text(self.lang(), persona.tones.as_ref()))
            }
            Channel::Computer => build_computer_prompt(&persona.text),
        };
        SystemPrompt { text, problem: None }
    }

    /// A choice as it speaks to a phrase in `language`: a character of several languages with its text in that one,
    /// else in the household's (a home without one set is Russian, as `computer_lang` reads it), else in English, else
    /// its own. Every other choice as it is.
    fn spoken(&self, persona: Persona, language: Option<&str>) -> Persona {
        if persona.kits.is_none() {
            return persona;
        }
        let languages: Vec<String> = [
            language.and_then(crate::locale::normalize),
            crate::locale::household(&self.settings).or_else(|| Some(crate::locale::SOURCE.to_string())),
            Some(crate::locale::FALLBACK.to_string()),
        ]
        .into_iter()
        .flatten()
        .collect();
        Persona { text: persona.text_in(&languages).to_string(), ..persona }
    }

    /// Whether the household talks by the computer's microphone: the panel then shows the built-in character's text of
    /// that talk.
    fn on_computer(&self) -> bool {
        crate::talk::input::on_computer(&self.settings)
    }

    /// Whether the built-in character is shown as the talk without a station gives it, in the household's language: on
    /// a computer, and in every home whose language is not Russian (a server hub, a home that talks by text). Only a
    /// Russian home on a station has the station's text.
    fn ours(&self) -> bool {
        self.on_computer() || self.lang() != Lang::Ru
    }

    /// The built-in character's language on a computer: the household's (`system_prompt::computer_lang`).
    fn lang(&self) -> Lang {
        computer_lang(&self.settings)
    }

    /// The language the home speaks (`locale::current`): a character's voice and word are picked by it.
    pub fn home_language(&self) -> String {
        crate::locale::current(&self.settings)
    }

    /// The built-in character's regulators as the panel shows them: in the household's language on a computer.
    pub fn builtin_tones(&self) -> Vec<crate::characters::Tone> {
        if self.ours() {
            computer_tones(self.lang())
        } else {
            alice_tones()
        }
    }

    /// A card as the panel shows it now: the built-in one with the text of the talk without a station while the
    /// microphone is chosen.
    pub fn shown(&self, preset: PersonaPreset) -> PersonaPreset {
        if preset.id == ALICE && self.ours() {
            computer_preset(self.lang())
        } else {
            preset
        }
    }

    /// Выбор пульта: карточка по id, или свой текст (пустой — вернуться к стандартному). Карточка с текстом — её текст,
    /// поправленный владельцем («Тонкая настройка»): карточка остаётся выбранной, правка хранится в выборе и не
    /// пропадает, когда пакет персонажа обновится.
    pub fn set(&self, body: &Map<String, Value>, actor: Option<Actor>) -> Result<(), ApiError> {
        if let Some(preset_id) = body.get("presetId").and_then(Value::as_str) {
            // A card of before (an older panel, the dashboard's list): the built-in character in its positions.
            if let Some(Legacy::Alice(tones)) = legacy(Some(preset_id), "") {
                if !body.contains_key("text") {
                    return self.save(alice(Some(&tones)), actor);
                }
            }
            if preset_id == ALICE && !body.contains_key("text") {
                // ДиВи again: in the positions she had, the default ones the first time.
                let before = self.stored(None).filter(|stored| stored.preset_id.as_deref() == Some(ALICE));
                return self.save(alice(before.as_ref().and_then(|before| before.tones.as_ref())), actor);
            }
            let preset = self
                .characters()?
                .into_iter()
                .find(|character| character.id == preset_id)
                .ok_or_else(|| ApiError::bad_request(crate::tr!(services::no_such_character, id = preset_id)))?;
            let edited = body.get("text").and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
            // The built-in character's text as the panel shows it while the microphone is chosen is no edit of it.
            let stored_tones = self.stored(None).filter(|stored| stored.preset_id.as_deref() == Some(ALICE));
            let stored_tones = stored_tones.as_ref().and_then(|stored| stored.tones.as_ref());
            if preset_id == ALICE && edited.is_some_and(|edited| edited == computer_text(self.lang(), stored_tones)) {
                return self.save(alice(stored_tones), actor);
            }
            let given = |tones: Option<&BTreeMap<String, usize>>| {
                self.packages.get().and_then(|packages| packages(preset_id, tones))
            };
            let Some(edited) = edited else {
                let base = Some(preset.text.clone());
                let card = Persona { preset_id: Some(preset.id), text: preset.text, base, ..Persona::default() };
                return self.save(given(None).unwrap_or(card), actor);
            };
            if edited.encode_utf16().count() > MAX_EDITED {
                return Err(ApiError::bad_request(crate::tr!(services::too_long_up, max = MAX_EDITED)));
            }
            // The same card as before keeps the text it gave then and its tones: what an edit is measured against.
            let before = self.stored(None).filter(|stored| stored.preset_id.as_deref() == Some(preset_id));
            // A character of several languages: its text in one of them, saved as the panel shows it, is no edit.
            let as_before = before.clone().filter(|before| before.kits.is_some() && before.gives(edited));
            let tones = before.as_ref().and_then(|before| before.tones.as_ref());
            let anew = || given(tones).filter(|given| given.kits.is_some() && given.gives(edited));
            if let Some(same) = as_before.or_else(anew) {
                return self.save(same, actor);
            }
            let (base, tones) = match before {
                Some(before) => (before.base.or(Some(preset.text)), before.tones),
                None => (Some(preset.text), None),
            };
            // An edited text speaks word for word in every language: the character's others go.
            let edit =
                Persona { preset_id: Some(preset.id), text: edited.to_string(), base, tones, ..Persona::default() };
            return self.save(edit, actor);
        }
        let text = body.get("text").and_then(Value::as_str).map(str::trim).unwrap_or("");
        let length = text.encode_utf16().count();
        if length > 2000 {
            return Err(ApiError::bad_request(crate::tr!(services::too_long_up_to)));
        }
        if !text.is_empty() && length < 10 {
            return Err(ApiError::bad_request(crate::tr!(services::describe_character_in)));
        }
        self.save(Persona::plain(None, text.to_string()), actor)
    }

    /// Характер для карточек: что говорит сейчас и какая из них горит.
    pub fn view(&self) -> Result<PersonaView, ApiError> {
        let stored = self.stored(None);
        let presets: Vec<PersonaPreset> = self.characters()?.into_iter().map(|preset| self.shown(preset)).collect();
        let on_computer = self.ours();
        let file = match (&stored, &self.system_prompt_file) {
            (None, Some(file)) => Some(load_system_prompt(Some(file))).filter(|prompt| prompt.problem.is_none()),
            _ => None,
        };
        Ok(match stored {
            Some(stored) => PersonaView {
                persona: if on_computer && built_in_as_given(&stored) {
                    computer_text(self.lang(), stored.tones.as_ref())
                } else {
                    // In the language its card is shown in (`Character::shown`).
                    stored.text_in(&crate::locale::preferences(&self.settings)).to_string()
                },
                active_preset: stored.preset_id,
                source: PersonaSource::Panel,
                presets,
            },
            None => match file {
                Some(file) => {
                    PersonaView { persona: file.text, active_preset: None, source: PersonaSource::File, presets }
                }
                None => PersonaView {
                    persona: if on_computer { computer_text(self.lang(), None) } else { DEFAULT_PERSONA.to_string() },
                    active_preset: Some(ALICE.into()),
                    source: PersonaSource::Default,
                    presets,
                },
            },
        })
    }

    /// The cards in the database, in the order they were seeded.
    fn characters(&self) -> rusqlite::Result<Vec<PersonaPreset>> {
        self.db.with(|c| {
            let mut statement =
                c.prepare("SELECT id, title, description, badge, text FROM characters ORDER BY rowid")?;
            let rows = statement.query_map([], |row| {
                let badge: Option<String> = row.get(3)?;
                Ok(PersonaPreset {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    description: row.get(2)?,
                    badge: badge.filter(|badge| !badge.is_empty()),
                    text: row.get(4)?,
                })
            })?;
            rows.collect()
        })
    }

    /// A character chosen as a whole (src/characters): its text with the tones chosen, the text it gave kept as the
    /// measure of later edits.
    pub fn choose(&self, choice: Persona, actor: Option<Actor>) -> Result<(), ApiError> {
        self.save(choice, actor)
    }

    /// The choices that have newer words, by `newer`, take them: the home's and the rooms'.
    pub fn renew(&self, newer: impl Fn(&Persona) -> Option<Persona>, actor: Option<Actor>) -> Result<(), ApiError> {
        if let Some(choice) = self.chosen() {
            if let Some(now) = newer(&choice).filter(|now| *now != choice) {
                self.save(now, actor.clone())?;
            }
        }
        let mut rooms = self.settings.get(&ROOMS, None).unwrap_or_default();
        let mut renewed = false;
        for room in rooms.values_mut() {
            let now = room.persona.as_ref().and_then(|persona| newer(persona).filter(|now| now != persona));
            if now.is_some() {
                room.persona = now;
                renewed = true;
            }
        }
        if renewed {
            self.settings.set(&ROOMS, &rooms, actor)?;
        }
        Ok(())
    }

    /// The character a device's room has as its own; None — the home's answers there.
    pub fn character_of_room(&self, device: &str) -> Option<String> {
        self.settings.get(&ROOMS, None)?.remove(device)?.persona?.preset_id
    }

    /// The devices whose rooms have a character of their own.
    pub fn rooms_with_characters(&self) -> Vec<String> {
        let rooms = self.settings.get(&ROOMS, None).unwrap_or_default();
        rooms
            .into_iter()
            .filter(|(_, room)| room.persona.as_ref().is_some_and(|persona| persona.preset_id.is_some()))
            .map(|(device, _)| device)
            .collect()
    }

    /// The choice stored for the household (not a person's own).
    pub fn chosen(&self) -> Option<Persona> {
        self.stored(None)
    }

    fn save(&self, choice: Persona, actor: Option<Actor>) -> Result<(), ApiError> {
        self.settings.set(&PERSONA, &choice, actor.clone())?;
        self.events.emit(GatewayEvent::PersonaChanged { preset_id: choice.preset_id, actor });
        Ok(())
    }

    /// Что сохранено (для человека — его собственный, если есть); карточку без id узнаём по точному совпадению
    /// текста. Пустой текст — стандартный характер.
    fn stored(&self, user_id: Option<&str>) -> Option<Persona> {
        self.settings.get(&PERSONA, user_id).map(upgrade)
    }
}

/// A choice's prompt on a station. A character is told the word that wakes the station is not its name — a package's,
/// and the built-in one; not where its owner's edit calls it by that very word («Ты — Алиса, но строже»), nor in a text
/// of the owner's own: those are said as written.
fn station_prompt(persona: &Persona) -> String {
    let named = match persona.preset_id.as_deref() {
        Some(ALICE) => !persona.text.contains(crate::talk::origin::STATION_WORD),
        Some(id) => is_package_character(id),
        None => false,
    };
    if named {
        build_character_prompt(&persona.text)
    } else {
        build_system_prompt(&persona.text)
    }
}

/// Whether a choice is the built-in character as its regulators give it — not a text its owner edited.
fn built_in_as_given(persona: &Persona) -> bool {
    persona.preset_id.as_deref() == Some(ALICE) && persona.text == alice_text(persona.tones.as_ref())
}

/// ДиВи in these positions: her text, kept as the measure of later edits, and the positions.
fn alice(tones: Option<&BTreeMap<String, usize>>) -> Persona {
    let positions = alice_positions(tones);
    let text = alice_text(Some(&positions));
    Persona {
        preset_id: Some(ALICE.into()),
        text: text.clone(),
        base: Some(text),
        tones: Some(positions),
        ..Persona::default()
    }
}

/// The built-in character as chosen while she was «Алиса» on a station (till 23.12.2026): her text as the regulators
/// gave it is ДиВи's in the same positions; an owner's edit stays word for word, measured against today's text.
fn renamed(stored: Persona) -> Persona {
    let before = alice_text_before(stored.tones.as_ref());
    if stored.text == before {
        return alice(stored.tones.as_ref());
    }
    if stored.base.as_ref() == Some(&before) {
        return Persona { base: Some(alice_text(stored.tones.as_ref())), ..stored };
    }
    stored
}

/// A choice as it reads now. The cards of before (till 07.11.2026) are ДиВи in some positions — an unedited text of
/// theirs speaks as her text in them, an edited one stays as it was, edited; the butler's text stays one's own. A
/// choice without an id is a card when its text is the card's word for word.
fn upgrade(stored: Persona) -> Persona {
    let id = stored.preset_id.as_deref().filter(|id| !id.is_empty());
    if id == Some(ALICE) {
        return renamed(stored);
    }
    if id.is_some_and(is_package_character) {
        return stored;
    }
    match legacy(id, &stored.text) {
        Some(Legacy::Alice(tones)) => {
            let mut chosen = alice(Some(&tones));
            if !is_legacy_text(&stored.text) && stored.text != alice_text(None) {
                chosen.text = stored.text;
            }
            chosen
        }
        Some(Legacy::Own) => Persona::plain(None, stored.text),
        None if id.is_none() && stored.text == alice_text(None) => alice(None),
        None => stored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Env};
    use crate::dialog::system_prompt::default_system_prompt;
    use serde_json::json;

    fn service(file: Option<PathBuf>) -> PersonaService {
        let mut config = Config::for_tests(&Env::default()).dialog;
        config.system_prompt_file = file;
        let db = Arc::new(Db::memory());
        let events = EventBus::new();
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        PersonaService::new(&config, db, settings, events).unwrap()
    }

    #[test]
    fn a_room_with_its_own_character_answers_as_it_and_the_others_as_the_home() {
        let personas = service(None);
        personas.set(&body(json!({"text": "Ты — Артур, дворецкий."})), None).unwrap();
        let mut rooms = std::collections::BTreeMap::new();
        rooms.insert(
            "nursery".to_string(),
            crate::settings::definitions::RoomSetting {
                character: Some("bublik".into()),
                persona: Some(Persona::plain(Some("bublik".into()), "Ты — Бублик, весёлый пёс.".into())),
                ..Default::default()
            },
        );
        personas.settings.set(&ROOMS, &rooms, None).unwrap();
        assert!(personas.system_prompt_in(Some("nursery"), Channel::Station, None).text.contains("Бублик"));
        let kitchen = personas.system_prompt_in(Some("kitchen"), Channel::Station, None).text;
        assert!(kitchen.contains("Артур") && !kitchen.contains("Бублик"), "the home's elsewhere");
        assert!(personas.system_prompt_in(None, Channel::Computer, None).text.contains("Артур"));
    }

    fn body(value: serde_json::Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    /// «Как говорить с DuoWave»: the computer's microphone, or back to the station.
    fn talk_by(personas: &PersonaService, input: crate::settings::definitions::TalkInput) {
        use crate::settings::definitions::{VoiceInput, VOICE_INPUT};
        personas.settings.set(&VOICE_INPUT, &VoiceInput { input, before: None }, None).unwrap();
    }

    #[test]
    fn a_computers_prompt_has_no_word_of_a_station_and_the_stations_is_what_it_was() {
        use crate::settings::definitions::TalkInput;
        let personas = service(None);
        let no_station = |prompt: &str| {
            for word in ["Алис", "колонк", "Яндекс"] {
                assert!(!prompt.contains(word), "{word} in {prompt}");
            }
        };
        // Nothing chosen: the built-in character, under the name of the talk without a station.
        let station = personas.system_prompt(None).text;
        let computer = personas.system_prompt_for(None, Channel::Computer).text;
        assert!(computer.starts_with("Ты — ДиВи, голосовой помощник на компьютере"), "{computer}");
        assert!(computer.contains("микрофон несколько секунд слушает сам") && computer.contains("Ты на компьютере:"));
        no_station(&computer);
        // A live model is told who it is, and neither the rules of a said answer nor what this computer can do.
        let live = personas.character_on_computer();
        assert!(live.starts_with("Ты — ДиВи, голосовой помощник на компьютере"), "{live}");
        assert!(computer.starts_with(live.trim()) && !live.contains("микрофон") && !live.contains("Ты на компьютере:"));
        assert_eq!(station, default_system_prompt(), "the station's prompt, word for word");
        assert_eq!(personas.system_prompt_for(None, Channel::Station).text, station);

        // Her regulators say the same on both channels.
        personas.set(&body(json!({"presetId": "irony"})), None).unwrap();
        let ironic = personas.system_prompt_for(None, Channel::Computer).text;
        assert!(ironic.starts_with("Ты — ДиВи") && ironic.contains("лёгкая ирония"));
        no_station(&ironic);
        assert!(personas.system_prompt(None).text.starts_with(DEFAULT_PERSONA));

        // A package's character: no line about the station's wake word on a computer.
        personas
            .choose(
                Persona {
                    preset_id: Some("arthur:arthur".into()),
                    text: "Ты — Артур, дворецкий.".into(),
                    base: Some("Ты — Артур, дворецкий.".into()),
                    tones: None,
                    ..Persona::default()
                },
                None,
            )
            .unwrap();
        let arthur = personas.system_prompt_for(None, Channel::Computer).text;
        assert!(arthur.starts_with("Ты — Артур, дворецкий.\nКаждый ответ будет озвучен"), "{arthur}");
        no_station(&arthur);
        assert!(personas.system_prompt(None).text.contains("Колонку будят словом «Алиса»"));

        // The owner's own words are said as written, whatever they name.
        personas.set(&body(json!({"text": "Ты — Алиса, пиратка с колонки."})), None).unwrap();
        let own = personas.system_prompt_for(None, Channel::Computer).text;
        assert!(own.starts_with("Ты — Алиса, пиратка с колонки.\nКаждый ответ будет озвучен"));
        assert!(own.contains("Ты на компьютере:") && !own.contains("Алиса, стоп"));
        personas.set(&body(json!({"presetId": "alice", "text": "Ты — Алиса, но строже."})), None).unwrap();
        assert!(personas.system_prompt_for(None, Channel::Computer).text.starts_with("Ты — Алиса, но строже."));

        // One name on both; the panel shows the text of the talk while the microphone is chosen.
        personas.set(&body(json!({"presetId": "alice"})), None).unwrap();
        assert_eq!(personas.view().unwrap().presets[0].title, "ДиВи");
        talk_by(&personas, TalkInput::Computer);
        let view = personas.view().unwrap();
        assert_eq!((view.presets[0].id.as_str(), view.presets[0].title.as_str()), ("alice", "ДиВи"));
        no_station(&format!("{} {} {}", view.persona, view.presets[0].description, view.presets[0].text));
        // Her text as shown there, sent back, is no edit of hers.
        personas.set(&body(json!({"presetId": "alice", "text": view.persona})), None).unwrap();
        assert_eq!(personas.chosen().unwrap().text, alice_text(personas.chosen().unwrap().tones.as_ref()));
        talk_by(&personas, TalkInput::Station);
        let back = personas.view().unwrap();
        assert_eq!((back.presets[0].title.as_str(), back.persona.as_str()), ("ДиВи", DEFAULT_PERSONA));
    }

    /// Till 23.12.2026 the built-in character was «Алиса» on a station: her choices were stored with that text.
    #[test]
    fn a_choice_made_while_she_was_alisa_is_divi_now_and_an_edit_of_it_stays() {
        let personas = service(None);
        let warm = std::collections::BTreeMap::from([("warmth".to_string(), 2)]);
        let positions = alice_positions(Some(&warm));
        let before = alice_text_before(Some(&warm));
        assert!(before.starts_with("Ты — Алиса, голосовой помощник") && before.contains("близкая подруга"));
        let stored = |text: &str| Persona {
            preset_id: Some(ALICE.into()),
            text: text.into(),
            base: Some(before.clone()),
            tones: Some(positions.clone()),
            ..Persona::default()
        };
        personas.settings.set(&PERSONA, &stored(&before), None).unwrap();
        let chosen = personas.chosen().unwrap();
        assert_eq!(chosen.text, alice_text(Some(&warm)), "ДиВи in the same positions");
        assert_eq!(chosen.base.as_ref(), Some(&chosen.text), "no edit of hers");
        let station = personas.system_prompt(None).text;
        assert!(station.starts_with(DEFAULT_PERSONA) && station.contains("Колонку будят словом «Алиса»"), "{station}");
        assert!(personas.system_prompt_for(None, Channel::Computer).text.starts_with("Ты — ДиВи"));

        // An owner's edit is said word for word: called «Алиса» there, she is not told it is no name of hers.
        personas.settings.set(&PERSONA, &stored("Ты — Алиса, и говоришь стихами."), None).unwrap();
        let chosen = personas.chosen().unwrap();
        assert_eq!(chosen.text, "Ты — Алиса, и говоришь стихами.");
        assert_eq!(chosen.base, Some(alice_text(Some(&warm))), "measured against today's text: nothing newer to offer");
        assert!(personas.system_prompt(None).text.starts_with("Ты — Алиса, и говоришь стихами.\nКаждый ответ"));
        personas.settings.set(&PERSONA, &stored("Ты — ДиВи, и говоришь стихами."), None).unwrap();
        assert!(personas.system_prompt(None).text.starts_with("Ты — ДиВи, и говоришь стихами.\nКолонку будят словом"));

        // A room that chose her before, by a station and by a computer.
        personas.set(&body(json!({"text": "Ты — Артур, дворецкий."})), None).unwrap();
        let room = crate::settings::definitions::RoomSetting {
            character: Some(ALICE.into()),
            persona: Some(stored(&before)),
            ..Default::default()
        };
        personas
            .settings
            .set(&ROOMS, &std::collections::BTreeMap::from([("kitchen".to_string(), room)]), None)
            .unwrap();
        let kitchen = personas.system_prompt_in(Some("kitchen"), Channel::Station, None).text;
        assert!(kitchen.starts_with(&alice_text(Some(&warm))), "{kitchen}");
        let computer = personas.system_prompt_in(Some("kitchen"), Channel::Computer, None).text;
        assert!(computer.starts_with("Ты — ДиВи, голосовой помощник на компьютере"), "{computer}");
    }

    #[test]
    fn the_prompt_file_is_the_owners_whole_prompt_on_a_computer_too() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prompt.txt");
        std::fs::write(&file, "Ты — Боб.").unwrap();
        let personas = service(Some(file.clone()));
        assert_eq!(personas.system_prompt_for(None, Channel::Computer).text, "Ты — Боб.");
        std::fs::remove_file(&file).unwrap();
        assert!(personas.system_prompt_for(None, Channel::Computer).text.starts_with("Ты — ДиВи"));
    }

    #[test]
    fn seeds_divi_once_drops_the_cards_of_before_and_speaks_her_until_one_is_chosen() {
        let personas = service(None);
        // A table from before she had regulators: its cards go at the next seed, a package's character stays.
        personas
            .db
            .with(|c| {
                c.execute_batch(
                    "INSERT INTO characters (id, title, description, text, updated_at) VALUES ('irony', 'Ироничная', '', 'x', 'now');
                     INSERT INTO characters (id, title, description, text, updated_at, package) VALUES ('arthur:arthur', 'Артур', '', 'y', 'now', 'arthur');",
                )
            })
            .unwrap();
        personas.seed().unwrap();
        let view = personas.view().unwrap();
        let ids: Vec<&str> = view.presets.iter().map(|preset| preset.id.as_str()).collect();
        assert_eq!(ids, ["alice", "arthur:arthur"], "a second seed updates, never duplicates");
        assert_eq!(view.presets[0].badge.as_deref(), Some("встроенная"));
        assert_eq!(view.persona, DEFAULT_PERSONA);
        assert_eq!(view.active_preset.as_deref(), Some("alice"));
        assert_eq!(view.source, PersonaSource::Default);
        assert_eq!(personas.system_prompt(None), SystemPrompt { text: default_system_prompt(), problem: None });
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["activePreset"], json!("alice"));
    }

    /// A start seeds the cards again: a card this build did not change keeps its row, its time with it, and the
    /// settings revision stays; a card that differs is written as the build has it.
    #[test]
    fn a_start_rewrites_no_card_the_build_did_not_change() {
        let personas = service(None);
        let alice = || -> (String, String) {
            personas
                .db
                .with(|c| {
                    c.query_row("SELECT text, updated_at FROM characters WHERE id = 'alice'", [], |row| {
                        Ok((row.get(0)?, row.get(1)?))
                    })
                })
                .unwrap()
        };
        let before = alice();
        // The times are to the millisecond: a row written anew would show it.
        std::thread::sleep(std::time::Duration::from_millis(5));
        personas.seed().unwrap();
        assert_eq!(alice(), before);

        personas.db.with(|c| c.execute("UPDATE characters SET text = 'older' WHERE id = 'alice'", [])).unwrap();
        personas.seed().unwrap();
        let after = alice();
        assert_eq!(after.0, before.0, "the build's card again");
        assert_ne!(after.1, before.1);
    }

    #[test]
    fn takes_divi_or_ones_own_text_and_says_what_it_cannot_take() {
        let personas = service(None);
        let mut events = personas.events.subscribe();
        personas.set(&body(json!({"presetId": "alice"})), None).unwrap();
        let view = personas.view().unwrap();
        assert_eq!(view.active_preset.as_deref(), Some("alice"));
        assert_eq!(view.source, PersonaSource::Panel);
        assert_eq!(personas.system_prompt(None).text, default_system_prompt());
        let mut names = Vec::new();
        while let Ok(event) = events.try_recv() {
            names.push(event.name());
        }
        assert_eq!(names, vec!["settings.changed", "persona.changed"]);

        personas.set(&body(json!({"text": "  Ты — Алиса, пиратка на покое.  "})), None).unwrap();
        let view = personas.view().unwrap();
        assert_eq!(view.persona, "Ты — Алиса, пиратка на покое.");
        assert_eq!(view.active_preset, None, "one's own character lights no card");
        assert!(personas.system_prompt(None).text.starts_with("Ты — Алиса, пиратка на покое.\nКаждый ответ"));

        // The text of a card without its id is that card.
        personas.set(&body(json!({"text": DEFAULT_PERSONA})), None).unwrap();
        assert_eq!(personas.view().unwrap().active_preset.as_deref(), Some("alice"));

        let missing = personas.set(&body(json!({"presetId": "pirate"})), None).unwrap_err();
        assert_eq!(missing.message, "нет такой карточки характера: pirate");
        let butler = personas.set(&body(json!({"presetId": "butler"})), None).unwrap_err();
        assert_eq!(butler.message, "нет такой карточки характера: butler", "no card any more");
        assert_eq!(
            personas.set(&body(json!({"text": "Коротко"})), None).unwrap_err().message,
            "Опишите характер хотя бы в паре слов."
        );
        let long = "а".repeat(2001);
        assert_eq!(
            personas.set(&body(json!({"text": long})), None).unwrap_err().message,
            "Слишком длинно — до 2000 символов."
        );

        personas.set(&body(json!({"text": ""})), None).unwrap();
        assert_eq!(personas.view().unwrap().source, PersonaSource::Default, "empty goes back to the standard one");

        // ДиВи with the owner's edit: she stays chosen, the edit is what is said, her text with the tones its measure.
        personas.set(&body(json!({"presetId": "irony"})), None).unwrap();
        personas.set(&body(json!({"presetId": "alice", "text": "Ты — Алиса, и говоришь стихами."})), None).unwrap();
        let chosen = personas.chosen().unwrap();
        assert_eq!(chosen.preset_id.as_deref(), Some("alice"));
        assert_eq!(chosen.text, "Ты — Алиса, и говоришь стихами.");
        assert!(chosen.base.unwrap().contains("лёгкая ирония"));
        assert_eq!(chosen.tones.unwrap()["irony"], 2, "the positions stay with the edit");
        assert!(personas.system_prompt(None).text.starts_with("Ты — Алиса, и говоришь стихами.\nКаждый ответ"));
        // Chosen again, she keeps her positions.
        personas.set(&body(json!({"presetId": "alice"})), None).unwrap();
        assert!(personas.chosen().unwrap().text.contains("лёгкая ирония"));
    }

    #[test]
    fn reads_a_choice_of_before_as_divi_and_the_butlers_as_ones_own_text() {
        let personas = service(None);
        let keep = |preset_id: Option<&str>, text: &str| {
            let stored = Persona::plain(preset_id.map(str::to_string), text.to_string());
            personas.settings.set(&PERSONA, &stored, None).unwrap();
        };
        let warm = crate::dialog::system_prompt::tests::legacy_text("warm");
        keep(Some("warm"), &warm);
        let chosen = personas.chosen().unwrap();
        assert_eq!(
            (chosen.preset_id.as_deref(), chosen.tones.as_ref().map(|tones| tones["warmth"])),
            (Some("alice"), Some(2))
        );
        assert_eq!(chosen.base.as_ref(), Some(&chosen.text), "an unedited card of before is not an edit");
        assert!(chosen.text.starts_with(DEFAULT_PERSONA) && chosen.text.contains("близкая подруга"));

        keep(Some("business"), "Ты — Алиса, деловая, но со своими словами.");
        let chosen = personas.chosen().unwrap();
        assert_eq!(chosen.preset_id.as_deref(), Some("alice"));
        assert_eq!(chosen.text, "Ты — Алиса, деловая, но со своими словами.", "an edit of before stays");
        assert_ne!(chosen.base.as_ref(), Some(&chosen.text));

        let butler = crate::dialog::system_prompt::tests::legacy_text("butler");
        keep(Some("butler"), &butler);
        let chosen = personas.chosen().unwrap();
        assert_eq!((chosen.preset_id, chosen.text.as_str()), (None, butler.as_str()), "the butler's text speaks on");
        assert!(personas.system_prompt(None).text.starts_with("Ты — Артур, мажордом"));
    }

    #[test]
    fn reads_the_prompt_file_while_the_panel_has_chosen_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("system-prompt.txt");
        std::fs::write(&file, "Ты — Боб из файла.").unwrap();
        let personas = service(Some(file.clone()));
        let view = personas.view().unwrap();
        assert_eq!(
            (view.persona.as_str(), view.active_preset, view.source),
            ("Ты — Боб из файла.", None, PersonaSource::File)
        );
        assert_eq!(personas.system_prompt(None).text, "Ты — Боб из файла.");
        std::fs::remove_file(&file).unwrap();
        let view = personas.view().unwrap();
        assert_eq!(view.source, PersonaSource::Default, "a file that is gone is the standard character");
        assert!(personas.system_prompt(None).problem.is_some());
    }
}
