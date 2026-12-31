//! Who recognises the speech and who speaks for all devices of the home, chosen by a person in «Кто распознаёт речь» and
//! «Голос» (docs/plans/hub-and-devices.md, stage 5): the hub's own computer, a computer that helps it, the cloud set up
//! in the panel, Yandex. One function for every panel and for both homes, with the hub on a speaker and on a computer,
//! so one press means the same everywhere: what another choice left behind gives way to it.
//!
//! Where each choice is kept:
//!
//! - a computer of the home: `helpers_chosen`, by its entry's id, or `self` for the hub's own;
//! - the cloud: `helpers_chosen` on a speaker, the side in `computer_speech` on a computer (its own model server gives
//!   its memory back by it);
//! - Yandex: `helpers_chosen` for the hearing, together with «Слух Яндекса»; for the voice Alice's is the provider.

use serde_json::json;

use super::contract::Ability;
use super::home_voice::{self, HomeVoice};
use super::{no_such_helper, Change, Helpers, BY_CLOUD, BY_YANDEX, SELF};
use crate::config::TtsProvider;
use crate::core::events::{Actor, GatewayEvent};
use crate::course::{kinds, person, Event, How, NONE};
use crate::platform::http::ApiError;
use crate::settings::definitions::{VOICE_PENDING, VOICE_PROVIDER};
use crate::speech::cloud_speech::{ComputerSpeech, Side};

impl Helpers {
    /// Gives the hearing or the voice to `who`: `self`, an entry's id, `BY_CLOUD` or `BY_YANDEX`. It works from the next
    /// phrase on. Refused before anything changes: a computer that does not do it, a cloud that is not set up.
    pub fn put_in_charge(
        &self,
        home: &HomeVoice,
        ability: Ability,
        who: &str,
        actor: Option<Actor>,
    ) -> Result<(), ApiError> {
        if !matches!(ability, Ability::Hearing | Ability::Voice) {
            return self.choose_device(ability, Some(who), actor);
        }
        let before = self.in_charge(home, ability);
        match who {
            BY_CLOUD => self.cloud_in_charge(home, ability, actor.clone())?,
            BY_YANDEX => self.yandex_in_charge(home, ability, actor.clone())?,
            id => self.computer_in_charge(home, ability, id, actor.clone())?,
        }
        if ability == Ability::Voice {
            // Chosen by hand: the hub switches the voice for the character by itself no more.
            home_voice::chosen_by_hand(home);
            if who != SELF {
                self.forget_coming_voice(actor.clone());
            }
        }
        if let (Some(actor), true) = (&actor, before.as_deref() != Some(who)) {
            let service = (who == BY_CLOUD).then(|| super::now::cloud_called(&home.voice, ability)).flatten();
            self.settings.course().write(
                Event::new(NONE, kinds::SETTINGS_DOER, person(&actor.id), How::Said)
                    .data(json!({ "what": ability.as_str(), "from": before, "to": who, "service": service })),
            );
        }
        Ok(())
    }

    /// Who the work is given to now by a person's choice; None — nobody chose, the list's order decides.
    pub(super) fn in_charge(&self, home: &HomeVoice, ability: Ability) -> Option<String> {
        let yandex = ability == Ability::Voice && home.voice.chosen_provider() == TtsProvider::Yandex;
        if yandex || self.chosen(ability).as_deref() == Some(BY_YANDEX) {
            return Some(BY_YANDEX.to_string());
        }
        let cloud = home.voice.computer_speech().is_some_and(|sides| match ability {
            Ability::Hearing => sides.cloud_hears_first(),
            _ => sides.voice == Side::Cloud,
        });
        if cloud {
            return Some(BY_CLOUD.to_string());
        }
        self.chosen(ability)
    }

    fn computer_in_charge(
        &self,
        home: &HomeVoice,
        ability: Ability,
        id: &str,
        actor: Option<Actor>,
    ) -> Result<(), ApiError> {
        if id != SELF {
            let entry = self.entry(id).ok_or_else(no_such_helper)?;
            if entry.without.contains(&ability) {
                let without = entry.without.iter().copied().filter(|other| *other != ability).collect();
                self.update(id, Change { without: Some(without), ..Change::default() }, actor.clone())?;
            }
        } else if ability == Ability::Voice && home.voice.own_speech().is_none() {
            return Err(ApiError::conflict(crate::tr!(services::own_voice_server_is)));
        } else if ability == Ability::Voice && self.own_voice_comes(actor.clone())? {
            return Ok(());
        }
        self.choose_device(ability, Some(id), actor.clone())?;
        self.side(home, ability, Side::Here, actor.clone())?;
        match ability {
            Ability::Voice => self.ours_speaks(home, actor),
            _ => Ok(()),
        }
    }

    /// The voice chosen here is not here yet: whoever speaks now goes on till it is, and it takes the work then
    /// (`ModelsService::choose`). A home could be left without a voice meanwhile. The same while it waits for a word of
    /// the person's, and when it did not come down: without the internet that is known before the work is given.
    fn own_voice_comes(&self, actor: Option<Actor>) -> Result<bool, ApiError> {
        if self.settings.get(&VOICE_PENDING, None).is_none() {
            return Ok(false);
        }
        let mut sides = ComputerSpeech::read(&self.settings);
        if sides.voice == Side::Cloud && !std::mem::replace(&mut sides.voice_comes, true) {
            sides.write(&self.settings, actor)?;
        }
        Ok(true)
    }

    /// The home speaks in a voice of ours from the next answer on, by whoever was put in charge of it.
    fn ours_speaks(&self, home: &HomeVoice, actor: Option<Actor>) -> Result<(), ApiError> {
        let provider = home.voice.use_ours();
        home.settings.set(&VOICE_PROVIDER, &provider.as_str().to_string(), actor)
    }

    /// A voice still on its way to this computer would switch itself on over the later choice.
    fn forget_coming_voice(&self, actor: Option<Actor>) {
        if self.settings.get(&VOICE_PENDING, None).is_none() {
            return;
        }
        let forgotten =
            self.settings.forget(&VOICE_PENDING).and_then(|_| ComputerSpeech::no_voice_comes(&self.settings));
        match forgotten {
            Ok(()) => {
                self.events.emit(GatewayEvent::SettingsChanged { key: VOICE_PENDING.key.into(), user_id: None, actor })
            }
            Err(error) => tracing::warn!("helpers: the voice on its way is not forgotten: {}", error.message),
        }
    }

    fn cloud_in_charge(&self, home: &HomeVoice, ability: Ability, actor: Option<Actor>) -> Result<(), ApiError> {
        let hearing = ability == Ability::Hearing;
        let set_up = home.voice.cloud().is_some_and(|cloud| match hearing {
            true => cloud.hearing_set_up(),
            false => cloud.voice_set_up(),
        });
        if !set_up {
            return Err(ApiError::conflict(match hearing {
                true => crate::tr!(services::hearing_through_internet),
                false => crate::tr!(services::voice_through_internet),
            }));
        }
        if self.profile.station {
            self.choose_device(ability, Some(BY_CLOUD), actor.clone())?;
        } else {
            self.side(home, ability, Side::Cloud, actor.clone())?;
            if self.chosen(ability).as_deref() == Some(BY_YANDEX) {
                self.choose_device(ability, None, actor.clone())?;
            }
        }
        match ability {
            Ability::Voice => self.ours_speaks(home, actor),
            _ => Ok(()),
        }
    }

    /// Yandex recognises what is said to a speaker, and our router answers it («Слух Яндекса»); her voice speaks the
    /// answers there.
    fn yandex_in_charge(&self, home: &HomeVoice, ability: Ability, actor: Option<Actor>) -> Result<(), ApiError> {
        if ability == Ability::Voice {
            home.voice.use_yandex();
            return home.settings.set(&VOICE_PROVIDER, &TtsProvider::Yandex.as_str().to_string(), actor);
        }
        self.choose_device(ability, Some(BY_YANDEX), actor.clone())?;
        if let Some(modes) = self.modes.get() {
            modes.set_yandex_ear(true, actor)?;
        }
        Ok(())
    }

    /// Where a computer's own part runs: on it or in the cloud. A speaker keeps no such side. Back from the cloud, the
    /// cloud goes on hearing till the model of this computer is ready, and then ends by itself (`ComputerSpeech::bridge`).
    fn side(&self, home: &HomeVoice, ability: Ability, side: Side, actor: Option<Actor>) -> Result<(), ApiError> {
        let Some(mut sides) = home.voice.computer_speech() else { return Ok(()) };
        let hearing = ability == Ability::Hearing;
        let now = if hearing { &mut sides.hearing } else { &mut sides.voice };
        if std::mem::replace(now, side) == side {
            return Ok(());
        }
        if hearing {
            let ready = self.own.get().is_some_and(|own| own.contract().ready(Ability::Hearing));
            sides.bridge = side == Side::Here && !ready;
        }
        sides.variant = None;
        sides.write(&self.settings, actor)
    }

    /// A voice of this computer was switched on, chosen by a person or come for the home's character: it speaks for the
    /// home, not the computer that did before.
    pub(super) fn own_voice_on(&self) {
        let other = self.chosen(Ability::Voice).is_some_and(|id| id != SELF);
        if self.profile.station || !other {
            return;
        }
        if let Err(error) = self.choose_device(Ability::Voice, None, None) {
            tracing::warn!("helpers: the voice stays with another computer: {}", error.message);
        }
    }
}
