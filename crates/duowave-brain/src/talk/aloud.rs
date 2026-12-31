//! A question its program shows in a place of its own (docs/plans/agent-sessions.md, decision 1): the person may sit at
//! that terminal, so the panel and the phones show it at once, and it is said aloud only when no answer came for a
//! while. It is said where the person was heard last: the computer's own voice, or a speaker. A phone they talked on
//! lately shows it already, and an empty room is told nothing.

use std::sync::Arc;
use std::time::Duration;

use super::layer::TalkLayer;
use super::origin::COMPUTER;
use super::works::Work;
use crate::core::origin::is_phone;
use crate::utils::time::now_ms;

/// How long the place the person spoke at is where they are.
const LATELY: u64 = 60 * 60_000;

/// Where a question is said aloud.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Where {
    /// The computer's own voice.
    Computer,
    /// A speaker: the one named, else whichever is there.
    Speaker(Option<String>),
    /// Nowhere: the person is with their phone, and it shows it.
    Shown,
}

fn place(heard: Option<&str>, ear_here: bool) -> Where {
    match heard {
        Some(device) if is_phone(device) => Where::Shown,
        Some(device) if device != COMPUTER => Where::Speaker(Some(device.to_string())),
        _ if ear_here => Where::Computer,
        _ => Where::Speaker(None),
    }
}

/// Whether the work still asks this and nobody answered nor heard it aloud.
fn waits(work: &Work, question: &str) -> bool {
    work.question.as_ref().is_some_and(|asked| asked.id == question) && unsaid(work)
}

/// The work asks something nobody answered nor heard aloud yet.
fn unsaid(work: &Work) -> bool {
    work.going()
        && work
            .question
            .as_ref()
            .is_some_and(|asked| asked.kind.is_some() && asked.outcome.is_none() && asked.asked_at.is_none())
}

impl TalkLayer {
    /// The person spoke on this device now.
    pub(super) fn spoke_on(&self, device: &str) {
        *self.spoke_last.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((device.to_string(), now_ms()));
    }

    pub(super) fn spoke_lately(&self) -> Option<String> {
        let last = self.spoke_last.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        last.filter(|(_, at)| now_ms().saturating_sub(*at) < LATELY).map(|(device, _)| device)
    }

    /// This computer has a voice of its own (the app gave its sound).
    pub fn set_ear_here(&self) {
        self.ear_here.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// A work begun on this device asks something that is about to be said there, or is being said now: it becomes the
    /// device's question once it was.
    pub(super) fn question_comes(&self, device: &str) -> bool {
        self.works.all(None, None).iter().any(|work| work.device() == device && unsaid(work))
    }

    /// Says the question of a work aloud in `after`, when it still waits then. `terminal`: its program shows it too, and
    /// the person may have turned such questions off («Вопросы программ вслух»).
    pub(super) fn aloud_later(&self, work: &str, question: &str, after: Duration, terminal: bool) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        let (me, work, question) = (self.me.clone(), work.to_string(), question.to_string());
        runtime.spawn(async move {
            tokio::time::sleep(after).await;
            let Some(layer) = me.upgrade() else { return };
            if !terminal || layer.programs_aloud() {
                layer.say_question(&work, &question);
            }
        });
    }

    /// «Вопросы программ вслух»: on unless the person turned it off.
    fn programs_aloud(&self) -> bool {
        let voice = self.settings().map(|settings| settings.get(&crate::settings::definitions::TALK_VOICE, None));
        voice.flatten().unwrap_or_default().program_questions
    }

    pub(super) fn say_question(&self, id: &str, question: &str) {
        let Some(work) = self.works.get(id).filter(|work| waits(work, question)) else { return };
        let ear_here = self.ear_here.load(std::sync::atomic::Ordering::Relaxed);
        let place = match place(self.spoke_lately().as_deref(), ear_here) {
            // The computer's person is in a call on their phone now: it shows the question.
            Where::Computer if self.ear_for(COMPUTER) != COMPUTER => Where::Shown,
            place => place,
        };
        tracing::info!(target: "talk", "work {id}: its question is not answered in its program, said aloud: {place:?}");
        match place {
            Where::Shown => {}
            // The window of the computer's voice says it, when the outbox's rules let it: not at night, not under «Не
            // беспокоить», unless the person waits for the work's words there (`waits_until`).
            Where::Computer => {
                let Some(asked) = &work.question else { return };
                let waits = self.waits_until(&work, COMPUTER);
                if self.door_says(&work, COMPUTER, asked.voice(), true, asked.aloud_at.unwrap_or_else(now_ms), waits) {
                    self.redrawn(&work, ALOUD);
                }
            }
            Where::Speaker(device) => self.question_to_speaker(&work, question, device.as_deref()),
        }
    }

    /// The computer's window was to say a question and it did not sound to its end: shown, cut or let go. «Журнал» says
    /// so (docs/plans/voiced-results.md, rule 4). It is not said again: the screens show it.
    pub fn question_unsaid(&self, id: &str) {
        let at = self.works.get(id).and_then(|work| work.question?.aloud_at);
        if let (Some(at), Some(outbox)) = (at, self.outbox()) {
            outbox.not_heard(&crate::outbox::sources::work(id), &super::ready::door_idem(at));
        }
    }

    /// The question through the outbox to a speaker: its rules decide, as of a work's line.
    fn question_to_speaker(&self, work: &Work, question: &str, device: Option<&str>) {
        use crate::outbox::{sources, NewItem, Why};
        let Some(outbox) = self.outbox() else { return };
        let text = work.question.as_ref().map(|asked| asked.voice().to_string()).unwrap_or_default();
        let answerer = self.answerer(work);
        let key = crate::inbox::keys::work(&work.id);
        let item = NewItem::new(&key, &sources::work(&work.id), Why::Question, crate::door::Urgency::Now, &text)
            .device(device)
            .person(answerer.person())
            .card(serde_json::json!({ "work": work.id, "ask": question }))
            .waits(device.and_then(|device| self.waits_until(work, device)))
            .idem(&format!("ask:{question}"))
            .no_chat();
        if let Err(outcome) = outbox.put(item) {
            tracing::info!(target: "talk", "work {}: its question not put in the outbox ({outcome:?})", work.id);
        }
    }

    /// A speaker says the question of a going work, and hears the answer. False: it is not waited for any more, or no
    /// speaker could.
    pub async fn ask_on_speaker(self: &Arc<Self>, id: &str, question: &str, device: &str) -> bool {
        let turns = self.turns.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        let Some(turns) = turns else { return false };
        let still = {
            let (layer, id, question) = (self.clone(), id.to_string(), question.to_string());
            Arc::new(move || layer.works.get(&id).is_some_and(|work| waits(&work, &question)))
                as Arc<dyn Fn() -> bool + Send + Sync>
        };
        if !still() {
            return false;
        }
        let ready = super::rules::Heard::Ready { work: id.to_string() };
        let Some(intent) = super::rules::TalkRules::intent_of(&ready) else { return false };
        turns.ask(device, intent.intent, format!("вопрос · работа {id}"), still).await
    }

    /// A question answered in the program that asked it, or no more: nobody is asked any longer.
    pub(super) fn answered_elsewhere(&self, executor: &str, target: &str) {
        let Some(work) = self.works.of_target(executor, target).filter(|work| work.question.is_some()) else { return };
        self.asked.forget(&work.id);
        if let Some(changed) = self.works.update(&work.id, |work| work.question = None) {
            self.told(&changed, ELSEWHERE);
        }
    }
}

/// The change of a work whose question is to be said aloud now: the ears' followers say it (thinking.rs).
pub const ALOUD: &str = "aloud";
/// The change of a work whose question was answered in its program.
pub const ELSEWHERE: &str = "elsewhere";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_is_said_where_the_person_spoke_last() {
        assert_eq!(place(None, true), Where::Computer, "nobody spoke: the computer they work at");
        assert_eq!(place(Some(COMPUTER), true), Where::Computer);
        assert_eq!(place(Some("kitchen"), true), Where::Speaker(Some("kitchen".into())));
        assert_eq!(place(None, false), Where::Speaker(None), "a hub with no voice of its own");
        let phone = format!("{}1", crate::core::origin::PHONE_PREFIX);
        assert_eq!(place(Some(&phone), true), Where::Shown, "the phone shows it");
    }

    /// The person's calls on a phone, as a test says them.
    #[derive(Default)]
    struct Call(std::sync::atomic::AtomicBool);

    impl crate::talk::PhoneEars for Call {
        fn open(&self, _device: &str) -> bool {
            false
        }

        fn computer_moved(&self) -> Option<String> {
            self.0.load(std::sync::atomic::Ordering::Relaxed).then(|| format!("{}1", crate::core::origin::PHONE_PREFIX))
        }
    }

    /// The rules of docs/plans/voiced-results.md, of a program's question: at night it is on the screens alone, unless
    /// the person spoke to the work by voice just now; it is not said over a call on their phone; and «Журнал» says
    /// that it was heard only when it was.
    #[tokio::test]
    async fn a_question_at_night_is_said_to_who_waits_and_kept_as_heard_only_when_it_was() {
        use super::super::asked::Kind;
        use super::super::origin::{Activator, Origin};
        use super::super::works::{NewWork, Question};
        use crate::door::Delivery;
        let db = Arc::new(crate::storage::Db::memory());
        let bus = crate::core::events::EventBus::new();
        let layer = TalkLayer::new(Some(db.clone()), bus.clone());
        let settings = Arc::new(crate::settings::service::SettingsService::new(db.clone(), bus));
        let hours = crate::settings::definitions::QuietHours { from: 0, to: 24 * 60 - 1 };
        settings.set(&crate::settings::definitions::QUIET_HOURS, &hours, None).unwrap();
        let outbox = crate::outbox::Outbox::new(db, settings, false, Arc::new(|| chrono_tz::UTC), Arc::new(|| None));
        layer.set_outbox(&outbox);
        layer.set_ear_here();
        let call = Arc::new(Call::default());
        layer.set_phones(call.clone());
        let mut events = layer.events.subscribe();
        let mut said = || {
            std::iter::from_fn(|| events.try_recv().ok())
                .filter(|event| {
                    matches!(event.as_ref(), crate::core::events::GatewayEvent::WorkChanged { change, .. } if change == ALOUD)
                })
                .count()
        };
        let asks = |by: Activator| {
            let work = layer.works.create(NewWork {
                kind: super::super::works::SYSTEM,
                face: None,
                executor: super::super::systems::SYSTEM_EXECUTOR.into(),
                target: None,
                title: "Опечатка в README".into(),
                brief: "Опечатка в README".into(),
                origin: Origin::computer(by),
                again: false,
            });
            let mut question = Question::new("Bash: npm test. Разрешить?".into(), now_ms() + LATELY, Kind::Permission);
            question.aloud_at = Some(now_ms());
            let id = question.id.clone();
            layer.works.update(&work.id, |work| work.question = Some(question));
            layer.say_question(&work.id, &id);
            work.id
        };
        let kept = |work: &str| outbox.journal(Some(&crate::outbox::sources::work(work)), 10);

        asks(Activator::Text);
        assert_eq!(said(), 0, "a session by hand at night: the screens show it");
        let waited = asks(Activator::Word);
        assert_eq!(said(), 1, "they spoke to it just now");
        assert_eq!(
            (kept(&waited)[0].via.as_deref(), kept(&waited)[0].reason.as_deref()),
            (Some("door:computer"), None)
        );
        layer.question_told(&waited, COMPUTER, Delivery::Shown);
        assert_eq!(kept(&waited)[0].reason.as_deref(), Some("unsaid"), "it did not sound");
        call.0.store(true, std::sync::atomic::Ordering::Relaxed);
        asks(Activator::Word);
        assert_eq!(said(), 0, "their phone, in a call, shows it");
    }
}
