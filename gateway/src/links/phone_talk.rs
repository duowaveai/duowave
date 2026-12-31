//! The hub's talk through a phone (docs/plans/phone-ear.md, stage 2; the phone's contract:
//! docs/plans/phone-ear-talk-note.md). The route and the channel are the ear crate's (`channel::phone`); here the hub
//! gives a phone's channel what the computer's has: the talk layer behind the door (with the computer's own parts, the
//! screen among them), «Слух», the home's voice, the trips, the event log. Every hub has it: a server and a speaker too,
//! with no audio port of their own. What only a computer gives a channel comes from its floor (src/computer).

use std::sync::{Arc, Weak};

use crate::app::App;
use crate::channel::phone::{PhoneAt, PhoneTalks};
use crate::channel::{Deps, HomeHearing, HomeVoice};
use crate::core::requests::{RequestHandle, RequestKind, RequestStart};
use crate::door::{Kind, Place};
use crate::platform::http::Provides;
use crate::talk::thinking::TalkThinking;
use crate::talk::PhoneEars;

/// The hub takes phone talks from now on (`welcome.takes`: `talk`).
pub fn attach(app: &Arc<App>) {
    let talks = app.phone_talks.clone();
    let weak = Arc::downgrade(app);
    talks.set_computer(Arc::new(move || crate::computer::own_channel(&*weak.upgrade()?)));
    let db = app.db.clone();
    talks.set_course(Arc::new(move |event| db.course().write(event)));
    let weak = Arc::downgrade(app);
    talks.set_build(Arc::new(move |at: PhoneAt| {
        let app = weak.upgrade().ok_or_else(|| crate::tr!(services::live_talk_is_off))?;
        Ok(deps(&app, at))
    }));
    app.talk.set_phones(Arc::new(Calls(Arc::downgrade(&app.phone_talks))));
}

/// The phones' calls as the talk layer asks of them: where a work's «Готово» is said (docs/plans/voiced-results.md).
struct Calls(Weak<PhoneTalks>);

impl PhoneEars for Calls {
    fn open(&self, device: &str) -> bool {
        self.0.upgrade().is_some_and(|talks| talks.on(device))
    }

    fn computer_moved(&self) -> Option<String> {
        self.0.upgrade()?.computer_notices_to()
    }
}

/// A phone's channel's needs.
fn deps(app: &Arc<App>, at: PhoneAt) -> Deps {
    let parts: crate::talk::Parts = Provides::provide(app.as_ref());
    // The «Готово» this phone says: of the works it began, and of the computer's own while the computer's person talks
    // on this phone (decision 1: «Готово» goes where the person talks; `TalkLayer::ear_for`).
    let talk = TalkThinking::on(parts, app.personas.clone(), crate::links::thinking::people(&app.access), &at.device);
    // The switch of Thinking with the computer's own parts: «На компьютере …» said into the phone reaches the screen,
    // and the screen decides whether a phone may command it (its switch «Телефоны»).
    let thinking = crate::links::thinking::door(app, Arc::new(talk));
    let live = crate::links::live_talk::of(app, &at.device);
    Deps {
        port: at.port,
        thinking,
        hear: Arc::new(HomeHearing(app.speech.clone())),
        speak: Arc::new(HomeVoice::of_phone(app.voice.clone())),
        settings: app.settings.clone(),
        events: app.events.clone(),
        // A station's word is the room's: a phone is not in the room with it.
        others: Arc::new(Vec::new),
        names: names(app),
        trips: Arc::new(PhoneTrips { app: Arc::downgrade(app), device: at.device.clone() }),
        course: {
            let db = app.db.clone();
            Arc::new(move |event| db.course().write(event))
        },
        says_work: crate::computer::says_work(app),
        place: Place { device: at.device, room: None, kind: Kind::Phone, screen: true, speaker: true },
        player: Arc::new(crate::skills::media::here::Installed),
        home_minute: Arc::new(crate::outbox::home_minute),
        own: Some(at.own),
        // The talk moved here when it opened (`PhoneTalks::open`).
        took: Arc::new(|_| {}),
        turn_model: crate::computer::turn_model(app),
        voice_model: crate::computer::voice_model(),
        live: Some(live),
    }
}

/// A phone's trips in the hub's journal, as the computer's ear writes its own: Thinking goes on in them.
struct PhoneTrips {
    app: Weak<App>,
    device: String,
}

impl crate::channel::Trips for PhoneTrips {
    fn begin(&self) -> Option<Arc<RequestHandle>> {
        let app = self.app.upgrade()?;
        let start = RequestStart {
            device: self.device.clone(),
            session: None,
            kind: RequestKind::Voice,
            text: None,
            parent: None,
        };
        Some(app.requests.begin_in(start, "own"))
    }

    fn offer(&self, trip: Arc<RequestHandle>) {
        let Some(app) = self.app.upgrade() else { return };
        app.request_offers.offer(&self.device, trip);
    }
}

/// What the assistant is called: the character that answers, by its name in each language the home holds when it is the
/// built-in one, and the words it is called by. A stop said over the answer may have it beside («ДиВи, хватит»).
pub fn names(app: &Arc<App>) -> Arc<dyn Fn() -> Vec<String> + Send + Sync> {
    let weak: Weak<App> = Arc::downgrade(app);
    Arc::new(move || {
        let Some(app) = weak.upgrade() else { return Vec::new() };
        let answering = app.memory.answering();
        let mut names = vec![answering.title];
        if answering.id == crate::dialog::system_prompt::ALICE {
            names.extend(crate::talk::pack::held().iter().map(|pack| pack.name.to_string()));
        }
        for package in app.plugins.installed_all() {
            for activator in &package.manifest.contributes.activators {
                names.push(activator.title.clone());
                names.extend(activator.heard.iter().cloned());
            }
        }
        if let Some(brought) = app.plugins.character_word() {
            names.push(brought.word.title);
            names.extend(brought.word.heard);
        }
        names
    })
}
