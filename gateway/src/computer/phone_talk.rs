//! The hub's talk through a phone (docs/plans/phone-ear.md, stage 2; the phone's contract:
//! docs/plans/phone-ear-talk-note.md). The route and the channel are the ear crate's (`channel::phone`); here the hub
//! gives a phone's channel what the computer's has: the talk layer behind the door (with the computer's own parts, the
//! screen among them), «Слух», the home's voice, the trips, the event log. Every hub but the station has it: a server
//! too, with no audio port of its own.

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
    let talks = app.pc.phone_talks.clone();
    let weak = Arc::downgrade(app);
    talks.set_computer(Arc::new(move || weak.upgrade()?.pc.voice.get().cloned()));
    let db = app.db.clone();
    talks.set_course(Arc::new(move |event| db.course().write(event)));
    let weak = Arc::downgrade(app);
    talks.set_build(Arc::new(move |at: PhoneAt| {
        let app = weak.upgrade().ok_or_else(|| crate::tr!(services::live_talk_is_off))?;
        Ok(deps(&app, at))
    }));
    app.talk.set_phones(Arc::new(Calls(Arc::downgrade(&app.pc.phone_talks))));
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
    let talk = TalkThinking::on(parts, app.personas.clone(), super::voice::people_of(app), &at.device);
    // The switch of Thinking with the computer's own parts: «На компьютере …» said into the phone reaches the screen,
    // and the screen decides whether a phone may command it (its switch «Телефоны»).
    let thinking = crate::links::thinking::door(app, Arc::new(talk));
    Deps {
        port: at.port,
        thinking,
        hear: Arc::new(HomeHearing(app.speech.clone())),
        speak: Arc::new(HomeVoice(app.voice.clone())),
        settings: app.settings.clone(),
        events: app.events.clone(),
        // A station's word is the room's: a phone is not in the room with it.
        others: Arc::new(Vec::new),
        names: super::voice::names(app),
        trips: Arc::new(PhoneTrips { app: Arc::downgrade(app), device: at.device.clone() }),
        course: {
            let db = app.db.clone();
            Arc::new(move |event| db.course().write(event))
        },
        says_work: super::voice::says_work(app),
        place: Place { device: at.device, room: None, kind: Kind::Phone, screen: true, speaker: true },
        own: Some(at.own),
        // The talk moved here when it opened (`PhoneTalks::open`).
        took: Arc::new(|_| {}),
        turn_model: super::voice::turn_model(app),
        voice_model: super::voice::voice_model(),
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
