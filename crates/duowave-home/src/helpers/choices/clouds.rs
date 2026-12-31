//! Those of the list who are not at home: the services with a card, DuoWave by subscription, an address of one's own
//! while the home goes by it, and Yandex where there is a speaker. With them their keys and the live talk.

use axum::body::Bytes;
use futures::future::join_all;
use serde_json::json;

use super::items::{Item, State};
use super::{also, needs_key, Doer, Group, GroupState, Home, KeyPage, Kind, Live, Part, Talk};
use crate::config::TtsProvider;
use crate::core::events::Actor;
use crate::dialog::brain::ProviderInput;
use crate::helpers::{Reach, BY_YANDEX, SELF};
use crate::operations::networks::is_local_url;
use crate::placement::service::Role;
use crate::platform::http::ApiError;
use crate::settings::definitions::PanelMode;
use crate::speech::cloud_speech::{
    Change, CloudSpeech, CloudSpeechView, DuowavePart, NamedVoice, Part as CloudPart, PartView, Service,
};
use crate::speech::services::cards::{self, Card, CARDS};
use crate::speech::voice_service::{AskedVoice, NotHere};
use crate::talk::routes::not_here;

/// How a voice of the clouds is asked for one phrase.
pub(super) enum Said {
    /// It gave its own sample: the kind of the sound, and the sound.
    Sample(String, Bytes),
    By(AskedVoice),
}

fn card_of(group: &str) -> Option<&'static Card> {
    CARDS.iter().find(|card| card.id == group)
}

/// A service gives its voices by one word for all: «marin» is read «Marin».
fn called(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn talk_of(live: &cards::Live, title: &str, voice: Option<&str>) -> Talk {
    let goes = crate::tr!(services::goes_in_a_call, service = title);
    Talk { hour: live.hour, voice: called(voice.unwrap_or(live.voice)), goes }
}

impl Home<'_> {
    pub(super) fn is_cloud(&self, group: &str) -> bool {
        [Service::DUOWAVE.id(), Service::CUSTOM.id()].contains(&group) || card_of(group).is_some()
    }

    fn cloud_speech(&self) -> Option<&std::sync::Arc<CloudSpeech>> {
        self.voice.voice.cloud().filter(|cloud| cloud.active())
    }

    /// The group of the cloud that is set up for the part, whether it does it now or not.
    pub(super) fn chosen_cloud(&self, part: Part) -> Option<String> {
        let set_up = set_up(&self.cloud_speech()?.view(), part).service.clone();
        (set_up != Service::OFF).then(|| set_up.id().to_string())
    }

    pub(super) async fn clouds(&self, part: Part) -> Vec<Doer> {
        let Some(cloud) = self.cloud_speech() else { return Vec::new() };
        let view = cloud.view();
        let ids = [Service::DUOWAVE.id()].into_iter().chain(CARDS.iter().map(|card| card.id));
        let asked = ids.chain([Service::CUSTOM.id()]).map(|id| self.of_cloud(cloud, &view, part, id));
        join_all(asked).await.into_iter().flatten().collect()
    }

    pub(super) async fn cloud(&self, part: Part, group: &str) -> Option<Doer> {
        let cloud = self.cloud_speech()?;
        self.of_cloud(cloud, &cloud.view(), part, group).await
    }

    async fn of_cloud(&self, cloud: &CloudSpeech, view: &CloudSpeechView, part: Part, id: &str) -> Option<Doer> {
        let mut doer = match card_of(id) {
            Some(card) => self.of_card(cloud, view, part, card).await?,
            None if id == Service::DUOWAVE.id() => of_duowave(view, part)?,
            None => self.of_ones_own(view, part)?,
        };
        if !self.parts.helpers.lets(Reach::Foreign) {
            doer.group.closed(crate::tr!(placement::regulator_keeps_cloud));
        }
        for item in &mut doer.items {
            item.listen = part == Part::Voice && doer.group.state == GroupState::Ready;
        }
        Some(doer)
    }

    async fn of_card(
        &self,
        cloud: &CloudSpeech,
        view: &CloudSpeechView,
        part: Part,
        card: &'static Card,
    ) -> Option<Doer> {
        let (hour, goes) = match part {
            Part::Hearing => {
                let hearing = card.hearing.as_ref()?;
                (
                    hearing.hour,
                    match hearing.live {
                        true => crate::tr!(services::goes_while_said, service = card.title),
                        false => crate::tr!(services::goes_what_is_said, service = card.title),
                    },
                )
            }
            Part::Voice => {
                (card.voice.as_ref()?.hour, crate::tr!(services::goes_what_is_answered, service = card.title))
            }
        };
        let key_set = view.services.iter().any(|service| service.id == card.id && service.key_set);
        let live = card.live.as_ref();
        let talks = |live| talk_of(live, card.title, self.live_voice(view, card).as_deref());
        let mut group = Group {
            id: card.id.into(),
            kind: Kind::Cloud,
            title: card.title.into(),
            icon_url: crate::icons::connection_url(Some(card.id), None),
            both: card.hearing.is_some() && card.voice.is_some(),
            live: live.is_some(),
            talk: live.map(talks),
            forget: key_set,
            hour,
            goes: Some(goes),
            ..Group::default()
        };
        if !key_set {
            group.state = GroupState::Key;
            group.note = card.note.map(|note| note());
            group.key = Some(KeyPage { page: card.key.page, begins: card.key.begins });
            return Some(Doer { group, items: Vec::new() });
        }
        let mine = Some(set_up(view, part)).filter(|mine| mine.service.id() == card.id);
        let items = match part {
            Part::Hearing => models_of(card, mine),
            // The regulator keeps the clouds out: the service hears nothing of this home, its list too.
            Part::Voice if !self.parts.helpers.lets(Reach::Foreign) => Vec::new(),
            Part::Voice => {
                let model = mine.and_then(|mine| mine.model.as_deref());
                match cloud.voices_of(&card.service(), model).await {
                    Ok(voices) => voices_of(card, &voices, mine),
                    Err(error) => {
                        group.closed(error.message);
                        Vec::new()
                    }
                }
            }
        };
        Some(Doer { group, items })
    }

    /// An address of one's own, the .env's too: there while the home goes by it, and set up on its own page.
    fn of_ones_own(&self, view: &CloudSpeechView, part: Part) -> Option<Doer> {
        let mine = Some(set_up(view, part)).filter(|mine| mine.service == Service::CUSTOM)?;
        let title = crate::helpers::now::cloud_called(&self.voice.voice, part.ability()).or(mine.url.clone())?;
        let works = match part {
            Part::Hearing => mine.model.clone(),
            Part::Voice => mine.voice.clone().or(mine.model.clone()),
        };
        let name = works.unwrap_or_else(|| title.clone());
        let goes = (!is_local_url(mine.url.as_deref())).then(|| match part {
            Part::Hearing => crate::tr!(services::goes_what_is_said, service = title),
            Part::Voice => crate::tr!(services::goes_what_is_answered, service = title),
        });
        let id = Service::CUSTOM.id();
        let group = Group { id: id.into(), kind: Kind::Cloud, title, goes, ..Group::default() };
        let item =
            Item { id: format!("{id}:{name}"), group: id.into(), title: called(&name), works: true, ..Item::default() };
        Some(Doer { group, items: vec![item] })
    }

    /// Yandex recognizes what is said to a speaker, and her voice sounds on it alone.
    pub(super) fn yandex(&self, part: Part) -> Option<Doer> {
        let modes = &self.parts.modes;
        let on_speaker = self.parts.placement.role() == Role::Station;
        if !on_speaker && !self.parts.stations.any_approved() {
            return None;
        }
        let hearing = part == Part::Hearing;
        let on = match part {
            Part::Hearing => modes.yandex_hears(),
            Part::Voice => self.voice.voice.chosen_provider() == TtsProvider::Yandex,
        };
        // His hearing is a way of the mode where he and ours live side by side; in any other there is nothing to choose.
        if hearing && !on && modes.current() != PanelMode::Gateway {
            return None;
        }
        let (title, name, about) = match part {
            Part::Hearing => (
                crate::tr!(services::yandex),
                crate::tr!(services::yandex),
                crate::tr!(services::yandex_hears_yours_answers),
            ),
            Part::Voice => {
                (crate::tr!(services::yandex), crate::tr!(services::alice), crate::tr!(services::voice_of_yandex))
            }
        };
        let mut group = Group { id: BY_YANDEX.into(), kind: Kind::Yandex, title, ..Group::default() };
        if !modes.yandex_allowed() {
            group.closed(crate::core::tx("в режиме «Ваш ИИ» Яндекс выключен"));
        }
        let item = Item {
            id: format!("{BY_YANDEX}:{}", part.name()),
            group: BY_YANDEX.into(),
            title: name,
            about: Some(about),
            works: true,
            ..Item::default()
        };
        Some(Doer { group, items: vec![item] })
    }

    /// The model or the voice of a cloud becomes the home's. One's own address is chosen already.
    pub(super) fn set_cloud(&self, part: Part, item: &Item, actor: Option<Actor>) -> Result<(), ApiError> {
        let cloud = self.cloud_speech().ok_or_else(|| not_here(NotHere::NoCloud))?;
        if item.group == Service::CUSTOM.id() {
            return Ok(());
        }
        let view = cloud.view();
        let mine = Some(set_up(&view, part)).filter(|mine| mine.service.id() == item.group);
        let model = match part {
            Part::Hearing => Some(item.card.clone()),
            // Another voice of the same service: its model stays.
            Part::Voice => mine.and_then(|mine| mine.model.clone()),
        };
        let service = service_of(&item.group).ok_or_else(|| not_here(NotHere::NoCloud))?;
        cloud.set(&Change { model, voice: item.voice.clone(), ..change(part.of_cloud(), service) }, actor)
    }

    /// Who says a phrase in this voice.
    pub(super) async fn said_by_cloud(&self, group: &str, voice: &str) -> Result<Said, ApiError> {
        let cloud = self.cloud_speech().ok_or_else(|| not_here(NotHere::NoCloud))?;
        if !self.parts.helpers.lets(Reach::Foreign) {
            return Err(not_here(NotHere::Shut));
        }
        let view = cloud.view();
        if group == Service::DUOWAVE.id() {
            let listed = view.duowave.iter().flat_map(|duowave| &duowave.voices).find(|one| one.id == voice);
            // Free, and there before the voice is chosen: without a sample only the home's own service can say it.
            if listed.is_some_and(|voice| voice.sample_url.is_some()) {
                return cloud.sample(voice).await.map(|(kind, sound)| Said::Sample(kind, sound));
            }
        }
        let card = card_of(group);
        if card.is_none() && set_up(&view, Part::Voice).service.id() != group {
            return Err(not_here(NotHere::NoCloud));
        }
        if let Some(card) = card.filter(|card| !view.services.iter().any(|one| one.id == card.id && one.key_set)) {
            return Err(needs_key(card.id, card.title));
        }
        Ok(Said::By(AskedVoice::Cloud { voice: voice.into(), service: card.map(Card::service) }))
    }

    /// What the cloud that is set up for the part says is wrong with it.
    pub(super) fn cloud_problem(&self, part: Part) -> Option<String> {
        set_up(&self.cloud_speech()?.view(), part).problem.clone()
    }

    /// The live talk as it is, or as it would be with the one it would be turned on with: whoever speaks now if it can,
    /// else the first with a key, else the first that would want one.
    pub(super) fn live(&self, voice: Option<&str>) -> Option<Live> {
        let cloud = self.cloud_speech()?;
        let view = cloud.view();
        let on = view.live.service != Service::OFF;
        let with = match card_of(view.live.service.id()) {
            Some(card) if on => card,
            _ => able(&view, voice)?,
        };
        let key_set = has_key(&view, with);
        let state = match (self.parts.helpers.lets(Reach::Foreign), key_set) {
            (false, _) => GroupState::Closed,
            (true, false) => GroupState::Key,
            (true, true) => GroupState::Ready,
        };
        let problem = match state {
            GroupState::Closed => Some(crate::tr!(placement::regulator_keeps_cloud)),
            GroupState::Key if on => Some(crate::tr!(services::no_service_key, service = with.title)),
            _ => view.live.problem.clone().filter(|_| on),
        };
        Some(Live {
            on,
            group: with.id.into(),
            title: with.title.into(),
            state,
            problem,
            talk: talk_of(with.live.as_ref()?, with.title, self.live_voice(&view, with).as_deref()),
        })
    }

    /// The voice the live talk would have with a service: the home's own at the same one, else what the setting names.
    fn live_voice(&self, view: &CloudSpeechView, card: &Card) -> Option<String> {
        let live = card.live.as_ref()?;
        let known = |voice: &&String| live.voices.contains(&voice.as_str());
        if view.live.service.id() == card.id {
            return view.live.voice.clone();
        }
        (view.voice.service.id() == card.id).then(|| view.voice.voice.as_ref().filter(known).cloned()).flatten()
    }

    pub(super) fn turn_live(&self, on: bool, group: Option<&str>, actor: Option<Actor>) -> Result<(), ApiError> {
        let cloud = self.cloud_speech().ok_or_else(|| not_here(NotHere::NoCloud))?;
        if !on {
            return cloud.set(&change(CloudPart::Live, Service::OFF), actor);
        }
        let view = cloud.view();
        let speaks = || self.chosen_cloud(Part::Voice).filter(|_| self.voice.voice.cloud_first());
        let with = match group {
            Some(group) => card_of(group).filter(|card| card.live.is_some()),
            None => able(&view, speaks().as_deref()),
        };
        let with = with.ok_or_else(|| ApiError::bad_request(crate::tr!(services::live_by_service)))?;
        if !has_key(&view, with) {
            return Err(needs_key(with.id, with.title));
        }
        let voice = Some(&view.live).filter(|live| live.service.id() == with.id).and_then(|live| live.voice.clone());
        cloud.set(&Change { voice, ..change(CloudPart::Live, with.service()) }, actor)
    }

    /// The service is asked first: a key it does not take is kept nowhere.
    pub(super) async fn take_key(&self, group: &str, key: &str) -> Result<(), ApiError> {
        let cloud = self.cloud_speech().ok_or_else(|| not_here(NotHere::NoCloud))?;
        let service = service_of(group).filter(|service| service.card().is_some());
        let unknown = || ApiError::not_found(crate::tr!(services::service_unknown, service = group));
        cloud.keep_key(&service.ok_or_else(unknown)?, key).await
    }

    pub(super) fn forget_key(&self, group: &str, anyway: bool, actor: Option<Actor>) -> Result<(), ApiError> {
        let cloud = self.cloud_speech().ok_or_else(|| not_here(NotHere::NoCloud))?;
        let unknown = || ApiError::not_found(crate::tr!(services::service_unknown, service = group));
        let card = card_of(group).ok_or_else(unknown)?;
        let brain = &self.parts.brain;
        let thinks = brain.thinks_by(card.key.at);
        if !anyway {
            if let Some((_, title)) = &thinks {
                return Err(also(crate::tr!(services::key_thinks_too, service = title)));
            }
            if card.key.at == APPS_VOICES && self.parts.own_models.is_some() {
                return Err(also(crate::tr!(services::key_speaks_in_apps, service = card.title)));
            }
        }
        if let Some((id, _)) = thinks {
            brain.update(&id, &ProviderInput::from_value(json!({ "key": "" })), actor.clone())?;
        }
        let by_cloud = |part: &Part| {
            self.parts.helpers.in_charge(self.voice, part.ability()).as_deref() == Some(crate::helpers::BY_CLOUD)
        };
        let did: Vec<Part> = [Part::Hearing, Part::Voice].into_iter().filter(by_cloud).collect();
        let given = cloud.forget_service(&card.service(), actor.clone())?;
        for part in did.into_iter().filter(|part| given.contains(&part.of_cloud())) {
            self.back_home(part, actor.clone());
        }
        Ok(())
    }

    /// The home's own do the part again: the hub's computer, on a speaker those that help it in their order.
    fn back_home(&self, part: Part, actor: Option<Actor>) {
        let (helpers, ability) = (&self.parts.helpers, part.ability());
        let back = match self.on_computer() {
            true => helpers.put_in_charge(self.voice, ability, SELF, actor),
            false => helpers.choose_device(ability, None, actor),
        };
        if let Err(error) = back {
            // No voice server here: nothing of the cloud is left, and the home goes on without a voice of its own.
            tracing::info!("helpers: the {} has nobody at home: {}", part.name(), error.message);
        }
    }
}

/// The key the voices of the apps' lines go by (crates/duowave-pc, capabilities/voices.rs).
const APPS_VOICES: &str = "voice:elevenlabs:key";

fn service_of(group: &str) -> Option<Service> {
    [Service::DUOWAVE, Service::CUSTOM].into_iter().chain(CARDS.iter().map(Card::service)).find(|one| one.id() == group)
}

fn change(part: CloudPart, service: Service) -> Change {
    Change { part, service, model: None, voice: None, url: None, key: None, check: false }
}

fn set_up(view: &CloudSpeechView, part: Part) -> &PartView {
    match part {
        Part::Hearing => &view.hearing,
        Part::Voice => &view.voice,
    }
}

fn has_key(view: &CloudSpeechView, card: &Card) -> bool {
    view.services.iter().any(|service| service.id == card.id && service.key_set)
}

/// With whom the live talk would be turned on.
fn able(view: &CloudSpeechView, voice: Option<&str>) -> Option<&'static Card> {
    let can = || CARDS.iter().filter(|card| card.live.is_some());
    let speaks = can().find(|card| Some(card.id) == voice);
    speaks.or_else(|| can().find(|card| has_key(view, card))).or_else(|| can().next())
}

/// What a service hears with. One the home named by hand stands in the list too, till another is chosen.
fn models_of(card: &'static Card, mine: Option<&PartView>) -> Vec<Item> {
    let Some(hearing) = &card.hearing else { return Vec::new() };
    let named = mine.and_then(|mine| mine.model.as_deref());
    let first = hearing.models.first().copied();
    let works = mine.and(named.or(first));
    let extra = named.filter(|named| !hearing.models.contains(named));
    let model = |model: &str| Item {
        id: format!("{}:{model}", card.id),
        group: card.id.into(),
        title: model.into(),
        words: hearing.live,
        works: works == Some(model),
        usual: first == Some(model),
        card: model.into(),
        ..Item::default()
    };
    hearing.models.iter().copied().chain(extra).map(model).collect()
}

fn voices_of(card: &'static Card, voices: &[NamedVoice], mine: Option<&PartView>) -> Vec<Item> {
    let usual = card.voice.as_ref().map(|voice| voice.voice).unwrap_or_default();
    let named = mine.and_then(|mine| mine.voice.as_deref());
    let works = mine.map(|_| named.unwrap_or(usual));
    let title = |id: &str| mine.and_then(|mine| mine.voice_title.clone()).unwrap_or_else(|| id.into());
    let extra = named.filter(|named| voices.iter().all(|voice| voice.id != *named));
    let extra = extra.map(|id| NamedVoice { title: title(id), ..NamedVoice::of(id) });
    let live = card.live.as_ref().map(|live| live.voices).unwrap_or_default();
    let voice = |voice: &NamedVoice| Item {
        id: format!("{}:{}", card.id, voice.id),
        group: card.id.into(),
        title: called(&voice.title),
        sex: voice.sex,
        about: voice.about.clone(),
        live: live.contains(&voice.id.as_str()),
        works: works == Some(voice.id.as_str()),
        usual: voice.id == usual,
        voice: Some(voice.id.clone()),
        ..Item::default()
    };
    voices.iter().chain(&extra).map(voice).collect()
}

/// DuoWave by subscription: there while its plan holds the part, or while the home goes by it and is told why not.
fn of_duowave(view: &CloudSpeechView, part: Part) -> Option<Doer> {
    let duowave = view.duowave.as_ref();
    let id = Service::DUOWAVE.id();
    let mine = Some(set_up(view, part)).filter(|mine| mine.service == Service::DUOWAVE);
    let offered = |of: &DuowavePart| of.offered;
    let holds = duowave.map(|duowave| match part {
        Part::Hearing => &duowave.hearing,
        Part::Voice => &duowave.voice,
    });
    if mine.is_none() && !holds.is_some_and(offered) {
        return None;
    }
    let mut group = Group {
        id: id.into(),
        kind: Kind::Cloud,
        title: Service::DUOWAVE.title().into(),
        icon_url: crate::icons::connection_url(Some(id), None),
        both: duowave.is_some_and(|duowave| offered(&duowave.hearing) && offered(&duowave.voice)),
        goes: Some(match part {
            Part::Hearing => crate::tr!(services::duowave_hearing_goes),
            Part::Voice => crate::tr!(services::duowave_voice_goes),
        }),
        ..Group::default()
    };
    let problem = holds.and_then(|holds| holds.problem.clone()).or_else(|| mine?.problem.clone());
    if let Some(problem) = problem {
        group.closed(problem);
    }
    let of =
        |rest: &str, title: String| Item { id: format!("{id}:{rest}"), group: id.into(), title, ..Item::default() };
    let items = match part {
        // Its account names the model itself.
        Part::Hearing => vec![Item { works: true, state: State::Ready, ..of("auto", group.title.clone()) }],
        Part::Voice => {
            let usual = duowave.and_then(|duowave| duowave.default_voice.as_deref());
            let works = mine.and_then(|mine| mine.voice.as_deref().or(usual));
            let voices = duowave.map(|duowave| duowave.voices.as_slice()).unwrap_or_default();
            let voice = |voice: &crate::speech::cloud_speech::CloudVoice| Item {
                languages: voice.languages.clone(),
                works: works == Some(voice.id.as_str()),
                usual: usual == Some(voice.id.as_str()),
                voice: Some(voice.id.clone()),
                ..of(&voice.id, voice.title.clone())
            };
            voices.iter().filter(|voice| voice.included).map(voice).collect()
        }
    };
    Some(Doer { group, items })
}
