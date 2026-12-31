//! The computers of the list: the hub's own, and those that help it, each asked for its models itself. One that sleeps
//! is listed with what it said last, and what is chosen waits for it.

use std::time::Duration;

use futures::future::join_all;

use super::items::{self, before_dot, plain_title, Item};
use super::{Doer, Group, GroupState, Home, Part, SELF};
use crate::helpers::computer::Reach;
use crate::helpers::contract::{Ability, COMPUTER_SINCE};
use crate::helpers::{phone, HelperKind, HelperState, HelperView};
use crate::settings::definitions::PERSONA;

/// A list is read while a person waits for it: a computer that says nothing this long is away.
const ASK: Duration = Duration::from_secs(8);

/// A computer the home takes the part from. A phone, a relay and the second record of the same computer are none. One
/// that has not been on the line since the hub started says nothing of what it can do, and is listed too (the panel's
/// rule: panel/src/screens/speech-who.ts).
fn helps(view: &HelperView, part: Part) -> bool {
    let other = view.builtin
        || view.relay
        || view.kind == HelperKind::Cloud
        || view.state == HelperState::Twin
        || view.dial.as_ref().is_some_and(phone);
    let able = view.contract.is_none_or(|version| version >= COMPUTER_SINCE) || declares(view, part.ability());
    !other && view.enabled && view.allowed && able
}

fn declares(view: &HelperView, ability: Ability) -> bool {
    view.abilities.iter().any(|one| one.id == ability)
}

impl Home<'_> {
    pub(super) async fn computers(&self, part: Part) -> Vec<Doer> {
        let views = self.parts.helpers.views();
        let far = views.iter().filter(|view| helps(view, part)).map(|view| self.far(part, view));
        let (own, far) = tokio::join!(self.own(part), join_all(far));
        // Two entries may lead to one computer (at home, and from elsewhere): it stands once, by the road that works.
        let mut listed: Vec<(String, Doer)> = Vec::new();
        for (key, doer) in far.into_iter().flatten() {
            match listed.iter_mut().find(|(known, _)| *known == key) {
                Some((_, known)) if known.group.state != GroupState::Ready => *known = doer,
                Some(_) => {}
                None => listed.push((key, doer)),
            }
        }
        own.into_iter().chain(listed.into_iter().map(|(_, doer)| doer)).collect()
    }

    pub(super) async fn computer(&self, part: Part, id: &str) -> Option<Doer> {
        if id == SELF {
            return self.own(part).await;
        }
        let views = self.parts.helpers.views();
        let view = views.iter().find(|view| view.id == id && helps(view, part))?;
        self.far(part, view).await.map(|(_, doer)| doer)
    }

    /// The hub's own computer. None on a speaker.
    async fn own(&self, part: Part) -> Option<Doer> {
        let own = self.parts.own_models.as_ref().filter(|_| self.on_computer())?;
        let me = self.parts.identity.gateway();
        let speaks = self.voice.voice.own_speech().is_some();
        let title = me.map_or_else(|| crate::tr!(services::this_computer), |me| me.name);
        let group = Group { id: SELF.into(), title, both: speaks, ..Group::default() };
        let mut doer = Doer { group, items: Vec::new() };
        if part == Part::Voice && !speaks {
            doer.group.closed(crate::tr!(services::own_voice_server_is));
            return Some(doer);
        }
        let character = self.character();
        match own.view().await {
            Ok(models) => {
                let character = character.as_deref();
                let computer = items::Computer { group: SELF, models: &models, character, waits: None, up: true };
                doer.items = items::of_computer(part, &computer);
            }
            Err(error) => doer.group.closed(error.message),
        }
        Some(doer)
    }

    /// A computer that helps, with its own id: what two entries of one have in common.
    async fn far(&self, part: Part, view: &HelperView) -> Option<(String, Doer)> {
        let mut has = self.parts.helpers.models_of(&view.id, ASK).await.ok()?;
        let mut group = Group { id: view.id.clone(), title: view.name.clone(), both: true, ..Group::default() };
        let items = match has.reach {
            Reach::Up | Reach::Away => {
                if has.reach == Reach::Away {
                    group.state = GroupState::Away;
                    group.why = Some(crate::tr!(services::computer_away, name = view.name));
                }
                let (models, character) = (has.models.take().unwrap_or_default(), self.character());
                let computer = items::Computer {
                    group: &view.id,
                    models: &models,
                    character: character.as_deref(),
                    waits: part.of(&mut has.waits).as_ref(),
                    up: has.reach == Reach::Up,
                };
                items::of_computer(part, &computer)
            }
            // It does the work with what was chosen on itself, and only there another is chosen.
            Reach::Older => {
                group.both = declares(view, Ability::Hearing) && declares(view, Ability::Voice);
                group.why = has.why;
                vec![self.as_it_is(part, view)]
            }
            Reach::Off | Reach::Refused => {
                group.closed(has.why.unwrap_or_default());
                Vec::new()
            }
        };
        Some((has.key, Doer { group, items }))
    }

    /// An older computer's only row: the one it works with.
    fn as_it_is(&self, part: Part, view: &HelperView) -> Item {
        let mac = view.os.as_deref() == Some("mac");
        let unnamed = || match (part, mac) {
            (Part::Hearing, false) => crate::tr!(services::model_chosen_there),
            (Part::Hearing, true) => crate::tr!(services::model_chosen_on_that_mac),
            (Part::Voice, false) => crate::tr!(services::voice_chosen_there),
            (Part::Voice, true) => crate::tr!(services::voice_chosen_on_that_mac),
        };
        Item {
            id: format!("{}:", view.id),
            group: view.id.clone(),
            title: self.told(part, &view.id).unwrap_or_else(unnamed),
            works: true,
            ..Item::default()
        }
    }

    /// What a computer says of itself that it does the part with, where its models are not at hand.
    pub(super) fn told(&self, part: Part, id: &str) -> Option<String> {
        let views = self.parts.helpers.views();
        let ability = views.iter().find(|view| view.id == id)?.abilities.iter().find(|one| one.id == part.ability())?;
        let said = |name: &str| ability.details.get(name).and_then(|value| value.as_str());
        let title = |title: &str| before_dot(plain_title(title)).to_string();
        match part {
            Part::Hearing => said("title").or(said("model")).map(title),
            Part::Voice => match said("title") {
                Some(model) => {
                    Some(items::voice_title(said("voice").unwrap_or_default(), &title(model), said("name")).0)
                }
                None => crate::helpers::home_voice::voice_name(said("voice")?),
            },
        }
    }

    /// The package of the character who answers now, when it brought a voice of its own.
    fn character(&self) -> Option<String> {
        let who = self.voice.settings.get(&PERSONA, None).and_then(|persona| persona.preset_id)?;
        (self.voice.package_of)(&who).filter(|package| !package.is_empty())
    }
}
