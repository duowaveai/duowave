//! The words that wake the home (docs/plans/app-windows.md, «Characters»; docs/plugins/AUTHORING.md,
//! «Слово-активатор»). One word listens in a home at a time — the owner chose so, and each holds memory of its own on a
//! speaker. A word comes in two ways:
//!
//! - an app's own (`contributes.activators`): its program hears it, and the app is switched on for that;
//! - a character's, in the character's own package (`contributes.characters[].word`, a kit's in its language): data
//!   only. The home's word app — one whose manifest says `contributes.characterWords` — hears it in place of its own.
//!   Whose word it hears is the setting `packages.word`; it asks once, at its start (`system/activator` → `words`), so
//!   another word starts it anew.
//!
//! A character without a word is called by the home's own. On a speaker that is «Алиса», which the speaker hears by
//! itself: there the word app rests once no character's word is left for it to hear.

use std::sync::PoisonError;

use serde::Serialize;
use serde_json::{json, Value};

use super::controller::{character_package, PackageView, PluginHost};
use super::manifest::{ActivatorSpec, Manifest, PackageKind};
use super::registry::Package;
use crate::characters::contributes::{self, Word};
use crate::characters::media_url;
use crate::core::events::Actor;
use crate::platform::http::ApiError;
use crate::settings::definitions::{PACKAGES_OFF_FOR, PACKAGES_WORD, PACKAGES_WORDS_OFF};

/// A character's own word in the home's language, as its package brings it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterWord {
    /// `<package>:<character>`: the word app names the word by it.
    pub character: String,
    pub package: String,
    /// A newer version may bring another model under the same name.
    pub version: String,
    pub word: Word,
}

/// The word a package brings, as the panel shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WordView {
    /// The word as people say it.
    pub title: String,
    /// The home is called by it now.
    pub listens: bool,
    /// For a character's word: the app that hears it; none here — nothing can hear it yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// For a character's word: a person switched it off, so the choice of the character does not bring it.
    #[serde(rename = "leftOff", skip_serializing_if = "std::ops::Not::not")]
    pub left_off: bool,
}

fn words_in(package: &Package, home: &str) -> Vec<CharacterWord> {
    let characters = package.manifest.contributes.characters.as_ref().and_then(Value::as_array);
    // Most bring none: their characters are not read for it.
    let brought = characters.is_some_and(|characters| characters.iter().any(|one| one.get("word").is_some()));
    let translated = package.manifest.locales.values().flat_map(|texts| texts.characters.values());
    if package.manifest.kind != PackageKind::Character
        || !(brought || translated.into_iter().any(|one| one.get("word").is_some()))
    {
        return Vec::new();
    }
    let characters = contributes::read(&character_package(package)).into_iter().filter_map(Result::ok);
    characters
        .filter_map(|character| {
            let word = character.word_in(home)?.clone();
            Some(CharacterWord {
                character: character.id,
                package: character.package,
                version: character.version,
                word,
            })
        })
        .collect()
}

impl PluginHost {
    /// The words an installed package's characters bring, in the home's language. One whose character has an app of its
    /// own for its word (a package apart, as they came at first) is left out: that app hears it.
    fn words_brought(&self, package: &Package) -> Vec<CharacterWord> {
        let mut words = words_in(package, &crate::locale::current(self.settings()));
        if !words.is_empty() {
            let packages = self.visible_all();
            let by_apps = packages.iter().flat_map(|package| &package.manifest.contributes.activators);
            let by_apps: Vec<&str> = by_apps.filter_map(|word| word.character.as_deref()).collect();
            words.retain(|word| !by_apps.contains(&word.character.as_str()));
        }
        words
    }

    fn character_words(&self) -> Vec<CharacterWord> {
        self.visible_all().iter().flat_map(|package| self.words_brought(package)).collect()
    }

    /// The word this package's character brings, if it does.
    pub(super) fn word_brought_by(&self, id: &str) -> Option<CharacterWord> {
        let package = self.visible_all().into_iter().find(|package| package.manifest.id == id)?;
        self.words_brought(&package).into_iter().next()
    }

    /// The app that hears the home's own word and, in its place, a character's: the one that is on, else the first one
    /// here.
    pub fn word_app(&self) -> Option<String> {
        let here: Vec<String> = self
            .visible_all()
            .iter()
            .filter(|package| package.manifest.contributes.character_words)
            .map(|package| package.manifest.id.clone())
            .collect();
        here.iter().find(|id| self.is_switched_on(id)).or(here.first()).cloned()
    }

    /// The character's word the home's word app hears in place of its own; None — its own.
    pub fn character_word(&self) -> Option<CharacterWord> {
        let chosen = self.settings().get(&PACKAGES_WORD, None)?;
        let (package, _) = chosen.split_once(':')?;
        let package = self.visible_all().into_iter().find(|one| one.manifest.id == package)?;
        self.words_brought(&package).into_iter().find(|word| word.character == chosen)
    }

    /// The words an app's `wake` letter may name: its own, and for the home's word app the characters' too.
    pub fn words_of(&self, app: &str) -> Vec<ActivatorSpec> {
        let Some(package) = self.installed(app) else { return Vec::new() };
        let mut words = package.manifest.contributes.activators.clone();
        if package.manifest.contributes.character_words {
            words.extend(self.character_words().into_iter().map(|word| ActivatorSpec {
                id: word.character.clone(),
                title: word.word.title,
                heard: word.word.heard,
                character: Some(word.character),
                check: false,
            }));
        }
        words
    }

    /// The home's word app asks what to hear, at its start (`system/activator` → `words`): `{own, words: [{id, title,
    /// model}]}` — `own`: the words of its own; `model`: where the gateway serves a character's.
    pub fn words_told(&self, app: &str) -> Value {
        let hears = self.installed(app).is_some_and(|package| package.manifest.contributes.character_words);
        let word = self.character_word().filter(|_| hears);
        if hears {
            *self.told_word.lock().unwrap_or_else(PoisonError::into_inner) = Some(word.clone());
        }
        let words: Vec<Value> = word
            .iter()
            .map(|told| {
                let model = media_url(&told.package, &told.word.model);
                json!({ "id": told.character, "title": told.word.title, "model": model })
            })
            .collect();
        json!({ "own": word.is_none(), "words": words })
    }

    /// The word a package brings, for its card; None — it brings none.
    pub(super) fn word_view(&self, manifest: &Manifest, preferences: &[String]) -> Option<WordView> {
        if manifest.kind == PackageKind::Character {
            let word = self.word_brought_by(&manifest.id)?;
            let by = self.word_app();
            let listens = by.as_deref().is_some_and(|app| self.is_switched_on(app));
            let listens = listens && self.character_word().is_some_and(|now| now.package == word.package);
            let left_off = self.word_left_off(&word.character);
            return Some(WordView { title: word.word.title, listens, by, left_off });
        }
        let title = manifest.word_in(preferences)?;
        let gave_place = manifest.contributes.character_words && self.character_word().is_some();
        Some(WordView { title, listens: self.is_switched_on(&manifest.id) && !gave_place, by: None, left_off: false })
    }

    /// The home is called by a character's word from now on, as a person asked in the list of words.
    pub(super) async fn call_by(&self, word: CharacterWord, actor: Option<Actor>) -> Result<PackageView, ApiError> {
        let Some(app) = self.word_app() else {
            return Err(ApiError::conflict(crate::tr!(plugins::no_word_app, word = word.word.title)));
        };
        let _turn = self.wording.lock().await;
        self.hear(&app, Some(&word), actor).await?;
        self.leave_word(&word.character, false);
        self.view_one(&word.package).await
    }

    /// The home is called by an app's own word from now on.
    pub(super) async fn call_by_app(&self, id: &str, actor: Option<Actor>) -> Result<PackageView, ApiError> {
        let _turn = self.wording.lock().await;
        let before = self.settings().get(&PACKAGES_WORD, None);
        self.keep_word(None);
        let view = self.wake(id, &self.word_of(id).unwrap_or_default(), actor).await;
        if view.is_err() {
            self.keep_word(before.as_deref());
        }
        view
    }

    /// A person switched a character's word off: the home's own one listens again, if this one did, and the choice of the
    /// character does not bring the word back.
    pub(super) async fn call_by_own(&self, word: CharacterWord) -> Result<PackageView, ApiError> {
        let _turn = self.wording.lock().await;
        self.leave_word(&word.character, true);
        if self.character_word().is_some_and(|now| now.character == word.character) {
            self.give_back().await;
        }
        self.view_one(&word.package).await
    }

    /// The word app hears this character's word, or its own: it starts anew when that is another one than now.
    async fn hear(&self, app: &str, word: Option<&CharacterWord>, actor: Option<Actor>) -> Result<(), ApiError> {
        let before = self.character_word();
        // What it was told at its start: the package may have gone since.
        let hears = self.told_word.lock().unwrap_or_else(PoisonError::into_inner).clone();
        self.keep_word(word.map(|word| word.character.as_str()));
        if self.is_switched_on(app) && hears.unwrap_or_else(|| before.clone()).as_ref() == word {
            return Ok(());
        }
        let own = self.word_of(app).unwrap_or_default();
        let title = |word: Option<&CharacterWord>| word.map_or_else(|| own.clone(), |word| word.word.title.clone());
        if let Err(error) = self.wake(app, &title(word), actor.clone()).await {
            self.keep_word(before.as_ref().map(|word| word.character.as_str()));
            return Err(error);
        }
        if let Some(word) = word {
            self.note_off_for(&word.package, "back", Some("word"), &title(before.as_ref()), actor.as_ref());
        }
        if let Some(before) = &before {
            self.note_off_for(&before.package, "off", Some("word"), &title(word), actor.as_ref());
        }
        Ok(())
    }

    /// No character's word any more: the home's own one listens. On a speaker that is «Алиса», and the word app rests.
    async fn give_back(&self) {
        let Some(app) = self.word_app().filter(|app| self.is_switched_on(app)) else {
            self.keep_word(None);
            return;
        };
        if self.placement_now().on_station() {
            self.keep_word(None);
            self.rest(std::slice::from_ref(&app), crate::core::origin::STATION_WORD).await;
        } else if let Err(error) = self.hear(&app, None, None).await {
            tracing::warn!(target: "plugins", "{app}: does not hear its own word again: {}", error.message);
        }
    }

    /// An app of words switched on, or started anew, for the word `by`. The other apps of words rest first, so their
    /// memory is free, and listen again when this one does not start.
    async fn wake(&self, id: &str, by: &str, actor: Option<Actor>) -> Result<PackageView, ApiError> {
        let others: Vec<String> = self
            .visible_all()
            .iter()
            .filter(|package| !package.manifest.contributes.activators.is_empty())
            .map(|package| package.manifest.id.clone())
            .filter(|other| other != id && self.is_switched_on(other))
            .collect();
        let rested = self.rest(&others, by).await;
        let view = self.start_to_hear(id, actor).await;
        if view.is_err() {
            for other in rested {
                if let Err(error) = self.switch_on(&other, None).await {
                    tracing::warn!(target: "plugins", "{other}: does not listen again: {}", error.message);
                }
            }
        }
        view
    }

    /// Starts, it asks what to hear: what the home's word app was told before no longer holds.
    async fn start_to_hear(&self, id: &str, actor: Option<Actor>) -> Result<PackageView, ApiError> {
        *self.told_word.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.switch_on(id, actor).await
    }

    /// These apps of words rest, each with a note naming the word that took its place: it comes back with its character
    /// (`word_follows`) or by hand. Which of them rested now.
    async fn rest(&self, apps: &[String], by: &str) -> Vec<String> {
        let mut rested = Vec::new();
        for app in apps {
            if let Err(error) = self.switch_off(app, None).await {
                tracing::warn!(target: "plugins", "{app}: listens on beside «{by}»: {}", error.message);
                continue;
            }
            rested.push(app.clone());
        }
        if rested.is_empty() {
            return rested;
        }
        let mut notes = self.settings().get(&PACKAGES_OFF_FOR, None).unwrap_or_default();
        for app in &rested {
            tracing::info!(target: "plugins", "{app}: rests, «{by}» listens");
            notes.insert(app.clone(), json!({ "by": by, "word": true }));
            self.note_off_for(app, "off", Some("word"), by, None);
        }
        if let Err(error) = self.settings().set(&PACKAGES_OFF_FOR, &notes, None) {
            tracing::warn!(target: "plugins", "the words at rest are not kept: {}", error.message);
        }
        rested
    }

    /// The word an installed app wakes the home by, as people say it (`contributes.activators`); None for other apps.
    pub(super) fn word_of(&self, id: &str) -> Option<String> {
        self.installed(id)?.manifest.word_in(&crate::locale::preferences(self.settings()))
    }

    /// Whether this word was put to rest for another one, not switched off by the person.
    fn rests(&self, id: &str) -> bool {
        let notes = self.settings().get(&PACKAGES_OFF_FOR, None).unwrap_or_default();
        notes.get(id).is_some_and(|note| note.get("word").is_some())
    }

    fn word_left_off(&self, character: &str) -> bool {
        self.settings().get(&PACKAGES_WORDS_OFF, None).unwrap_or_default().iter().any(|one| one == character)
    }

    fn leave_word(&self, character: &str, off: bool) {
        if self.word_left_off(character) == off {
            return;
        }
        let mut left = self.settings().get(&PACKAGES_WORDS_OFF, None).unwrap_or_default();
        left.retain(|one| one != character);
        if off {
            left.push(character.to_string());
        }
        if let Err(error) = self.settings().set(&PACKAGES_WORDS_OFF, &left, None) {
            tracing::warn!(target: "plugins", "{character}: the switch of its word is not kept: {}", error.message);
        }
    }

    /// A package is removed: what is kept of its characters' words goes with it.
    pub(super) fn forget_words(&self, package: &str) {
        let of_it = |character: &str| character.split_once(':').is_some_and(|(id, _)| id == package);
        for character in self.settings().get(&PACKAGES_WORDS_OFF, None).unwrap_or_default() {
            if of_it(&character) {
                self.leave_word(&character, false);
            }
        }
        if self.settings().get(&PACKAGES_WORD, None).is_some_and(|character| of_it(&character)) {
            self.keep_word(None);
        }
    }

    fn keep_word(&self, character: Option<&str>) {
        let character = character.unwrap_or_default();
        if self.settings().get(&PACKAGES_WORD, None).unwrap_or_default() == character {
            return;
        }
        if let Err(error) = self.settings().set(&PACKAGES_WORD, &character.to_string(), None) {
            tracing::warn!(target: "plugins", "the word the home is called by is not kept: {}", error.message);
        }
    }

    /// `character` (`<package>:<character>`, or a built-in one) answers from now on, and the word follows: its own one
    /// — an app's, at rest while another one listened, or the one in its package — else the home's. A word a person
    /// switched off stays off. The word the character is called by now, when one of ours listens for it.
    pub async fn word_follows(&self, character: &str) -> Option<String> {
        let preferences = crate::locale::preferences(self.settings());
        let apps: Vec<(String, String)> = self
            .visible_all()
            .iter()
            .filter(|package| {
                let words = &package.manifest.contributes.activators;
                words.iter().any(|word| word.character.as_deref() == Some(character))
            })
            .filter_map(|package| Some((package.manifest.id.clone(), package.manifest.word_in(&preferences)?)))
            .collect();
        if let Some((_, word)) = apps.iter().find(|(id, _)| self.is_switched_on(id)) {
            return Some(word.clone());
        }
        if let Some((id, word)) = apps.iter().find(|(id, _)| self.rests(id)) {
            if let Err(error) = self.call_by_app(id, None).await {
                tracing::warn!(target: "plugins", "{id}: «{word}» does not listen with its character: {}", error.message);
                return None;
            }
            return Some(word.clone());
        }
        let app = self.word_app().filter(|app| apps.is_empty() && (self.is_switched_on(app) || self.rests(app)))?;
        let word = self.character_words().into_iter().find(|word| word.character == character);
        let word = word.filter(|_| !self.word_left_off(character));
        let _turn = self.wording.lock().await;
        if word.is_none() && self.placement_now().on_station() {
            // «Алиса» is heard anyway: the word app has nothing to do once no character's word is left.
            if self.character_word().is_some() {
                self.give_back().await;
            }
            return None;
        }
        if let Err(error) = self.hear(&app, word.as_ref(), None).await {
            tracing::warn!(target: "plugins", "{app}: does not follow {character}: {}", error.message);
            return None;
        }
        word.map(|word| word.word.title).or_else(|| self.word_of(&app))
    }

    /// The word app hears what it should: after the character's package came, went or changed, or the home began to
    /// speak another language, it starts anew when it was told another word.
    pub(super) async fn word_kept_right(&self) {
        let _turn = self.wording.lock().await;
        let Some(app) = self.word_app().filter(|app| self.is_switched_on(app)) else { return };
        let told = self.told_word.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let now = self.character_word();
        let Some(told) = told.filter(|told| *told != now) else { return };
        if now.is_none() && told.is_some() {
            return self.give_back().await;
        }
        if let Err(error) = self.start_to_hear(&app, None).await {
            tracing::warn!(target: "plugins", "{app}: does not start with another word: {}", error.message);
        }
    }
}
