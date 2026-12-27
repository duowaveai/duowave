//! The panel's talk through the door (docs/plans/thinking.md, M4, D1): a phrase typed in the panel's chat, or said
//! after its «Сказать», goes to `OurThinking` as a phrase of the computer — `opened: text` for a typed one,
//! `budget.voice` when the computer will say the answer — and its events come back as the talk's (`TalkEvent`), so the
//! panel's stream stays as it is. Typed phrases go first: a round there costs no silence.

use futures::StreamExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::core::identity::Principal;
use crate::core::requests::{Place as Where, RequestHandle, RequestKind, RequestStart, RequestStatus};
use crate::door::{
    self, Budget, By, Context, Heard, Kind, News, Opened, Outcome, Phrase, Place, StopWhy, To, Told, WaitWhy, What, Who,
};
use crate::talk::{Activator, Talk, TalkEvent, Turn, COMPUTER};

use super::OurThinking;

/// The panel's phrase in the door's words.
pub fn phrase_of(principal: &Principal, turn: &Turn) -> Phrase {
    let opened = match turn.origin.activator {
        Activator::Text => Opened::Text,
        Activator::Answer => Opened::Window,
        Activator::Word => Opened::Word,
        _ => Opened::Button,
    };
    let answer_to = (turn.origin.activator == Activator::Answer)
        .then(|| turn.origin.why.map(|why| why.as_str().to_string()))
        .flatten();
    // A typed phrase's language, decided once here by its text (layer 6 of docs/plans/continuous-talk-b9-fixes.md: a
    // Russian phrase typed in an English home was English to «Чутьё»).
    let language = crate::locale::phrase::decide(None, None, None, &turn.text);
    Phrase {
        v: door::V,
        turn: format!("panel-{}", crate::utils::ids::uuid()),
        text: turn.text.clone(),
        lang: Some(language.code),
        lang_from: Some(language.source.as_str().to_string()),
        alts: Vec::new(),
        who: Who {
            person: Some(principal.id.clone()),
            name: Some(principal.name.clone()),
            sure: door::Sure::Known,
            voice: None,
        },
        to: To { agent: turn.origin.character.clone(), by: By::Chat, name: turn.origin.name.clone(), part: None },
        place: Place { device: COMPUTER.to_string(), room: None, kind: Kind::Computer, screen: true, speaker: true },
        hands: Vec::new(),
        opened,
        context: Context {
            answer_to,
            fresh: turn.fresh,
            thread: turn.origin.thread.clone(),
            task: turn.origin.task.clone(),
            about: turn.origin.about.as_ref().map(|about| serde_json::json!(about)),
            timed: turn.origin.timed.clone(),
            home: turn.origin.home,
            from: Some(turn.origin.place.as_str()),
            ..Context::default()
        },
        budget: Budget { voice: turn.voice, first_word_ms: None, limit_ms: None },
        heard: turn.heard.as_ref().map(|heard| Heard {
            by: if heard.by == Where::Cloud { "cloud" } else { "home" }.to_string(),
            ms: heard.ms,
            model: heard.what.clone(),
        }),
        at: Some(crate::utils::time::now_ms()),
    }
}

/// The panel's phrase through ours: its events as the talk's. Cancelling the talk (the panel went away) stops the turn.
pub fn talk(thinking: &std::sync::Arc<OurThinking>, principal: &Principal, turn: &Turn) -> Talk {
    let mut phrase = phrase_of(principal, turn);
    // The chat is said to the computer: its hands (its timers) as its voice has them.
    phrase.hands = thinking.hands_of(COMPUTER);
    // A typed phrase passes no switch, so it is planned here, as a said one is at the door (stage Б2 of
    // docs/plans/sense-decision-models.md): its questions go to the decision model in one request.
    thinking.plan(&phrase, true, None);
    through(thinking.clone(), phrase, None)
}

/// The panel's phrase to one of the computer's own parts (`to.part`): «На компьютере …» typed on this computer goes to
/// «Управление экраном» as it would by voice (docs/plans/touch-voice.md). It goes through the same door as every phrase
/// (fix 12 of docs/plans/continuous-talk-b9-fixes.md, recheck 83: «On screen, open Notes» left no line): its request
/// in the journal, opened here as the talk's own are, so the chat keeps the person's line with the part's answer and
/// the event log its `phrase` — an instant command too, which begins no work.
pub fn to_part(
    part: &str,
    thinking: std::sync::Arc<dyn door::Thinking>,
    principal: &Principal,
    turn: &Turn,
    journal: &crate::talk::Journal,
) -> Talk {
    let mut phrase = phrase_of(principal, turn);
    phrase.to.part = Some(part.to_string());
    let kind = if turn.origin.via == crate::talk::Via::Voice { RequestKind::Voice } else { RequestKind::Text };
    let trip = journal(RequestStart {
        device: turn.origin.device.clone(),
        session: None,
        kind,
        text: Some(turn.text.clone()),
        parent: None,
    });
    let mut origin = turn.origin.clone();
    origin.language = origin.language.or_else(|| phrase.lang.clone());
    trip.set_origin(origin.of(principal));
    trip.routed(Some(part), part);
    through(thinking, phrase, Some(trip))
}

/// A phrase through a door: its events as the talk's. `trip`: the request the panel opened for it, when the door's
/// Thinking opens none (a part): begun first, answered and ended with the turn.
fn through<T: door::Thinking + ?Sized + 'static>(
    thinking: std::sync::Arc<T>,
    phrase: Phrase,
    trip: Option<std::sync::Arc<RequestHandle>>,
) -> Talk {
    let id = phrase.turn.clone();
    let mut events = door::Thinking::phrase(&*thinking, phrase);
    let (sender, receiver) = mpsc::unbounded_channel();
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    if let Some(trip) = &trip {
        let _ = sender.send(TalkEvent::Start { request: trip.id(), by: "home" });
    }
    let journalled = trip.clone();
    let ends = move |status: RequestStatus, said: &str, error: Option<&str>| {
        if let Some(trip) = &trip {
            trip.answered(said);
            trip.finish_unclaimed(status, error);
        }
    };
    tokio::spawn(async move {
        let (mut by, mut work, mut asks) = ("home", None::<String>, false);
        // The answer as written, when its pieces carry their text (`What::Say::written`): the screen shows it.
        let mut writing = crate::dialog::Writing::new(None);
        let mut written_any = false;
        // The words are only said (`What::Private`): what stands for them is written down in their place.
        let (mut private, mut shown) = (false, false);
        loop {
            let event = tokio::select! {
                _ = stop.cancelled() => {
                    door::Thinking::tell(&*thinking, News::new(Told::Stop { turn: id.clone(), why: StopWhy::Gone, heard: None }));
                    ends(RequestStatus::Cancelled, writing.text(), None);
                    return;
                }
                event = events.next() => event,
            };
            let Some(event) = event else {
                ends(RequestStatus::Answered, writing.text(), None);
                return;
            };
            let talk = match event.what {
                What::Begun { request, by: place } => {
                    by = if place == "cloud" { "cloud" } else { "home" };
                    TalkEvent::Start { request, by }
                }
                What::Private { instead, home, shown: here } => {
                    if let Some(trip) = &journalled {
                        trip.private(&instead);
                    }
                    (writing, written_any, private, shown) = (crate::dialog::Writing::new(None), false, true, here);
                    writing.piece(&instead);
                    TalkEvent::Private { instead, home, shown }
                }
                What::Given { things, until } => TalkEvent::Given { things, until },
                // Read on the screen they were typed on, they come as written, and nothing here keeps them.
                What::Say { aloud: false, written: Some(written), .. } if shown => TalkEvent::Details { written },
                What::Say { text, written, .. } if private => {
                    TalkEvent::Phrase { text, written: written.filter(|_| shown) }
                }
                // A piece only shown, with its text (a screen's details): the panel shows it and does not say it.
                What::Say { aloud: false, written: Some(written), .. } => {
                    written_any = true;
                    writing.add(&written, None);
                    TalkEvent::Details { written }
                }
                What::Say { text, written, .. } => {
                    written_any |= written.is_some();
                    match &written {
                        Some(piece) => writing.add(piece, Some(&text)),
                        None => {
                            writing.piece(&text);
                        }
                    }
                    TalkEvent::Phrase { text, written }
                }
                // A tool at work, by its name for people or none: the panel says «Смотрю: …» or a plain «Смотрю…».
                What::Wait { why: WaitWhy::Tool, name, .. } => TalkEvent::Tool { name },
                What::Doing(doing) => TalkEvent::Doing(doing),
                What::Work { work: id, .. } => {
                    work = Some(id);
                    continue;
                }
                What::Ask { .. } => {
                    asks = true;
                    continue;
                }
                // The computer's own player: the chat's «включи радио», «пауза», «громче» sound here.
                What::Hands { call, device, args, .. } => {
                    if let Some(done) = crate::skills::media::here::hand(&device, &args) {
                        let (ok, error) = match done {
                            Ok(()) => (true, None),
                            Err(error) => (false, Some(error)),
                        };
                        door::Thinking::tell(&*thinking, News::new(Told::HandsDone { call, ok, note: None, error }));
                    }
                    continue;
                }
                What::End { outcome: Outcome::Failed, error, said, .. } => {
                    let message = error.unwrap_or(said);
                    ends(RequestStatus::Failed, &message, Some(&message));
                    let _ = sender.send(TalkEvent::Error { message, spoken: None });
                    return;
                }
                What::End { outcome, said, ms, .. } => {
                    let dropped = outcome == Outcome::Dropped;
                    let status = if dropped { RequestStatus::Silent } else { RequestStatus::Answered };
                    ends(status, &said, None);
                    let written = Some(writing.text().to_string()).filter(|text| written_any && !text.is_empty());
                    let _ = sender.send(TalkEvent::Done { said, written, by, ms, work, asks, remind: None, dropped });
                    return;
                }
                _ => continue,
            };
            if sender.send(talk).is_err() {
                stop.cancel();
            }
        }
    });
    Talk { events: receiver, cancel }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::{Activator, Origin, Via};

    fn typed(text: &str) -> Turn {
        let mut origin = Origin::computer(Activator::Text);
        origin.via = Via::Text;
        Turn {
            text: text.into(),
            origin,
            heard: None,
            voice: false,
            screen: true,
            fresh: false,
            named: false,
            tools: crate::skills::tools::ToolsKind::Conversation,
            files: Vec::new(),
        }
    }

    /// The test's journal: what was begun, and each request as it ended.
    #[derive(Default)]
    struct Ended(std::sync::Mutex<Vec<crate::core::requests::RequestView>>);

    impl crate::core::requests::RequestHooks for Ended {
        fn changed(&self, _handle: &RequestHandle) {}
        fn ended(&self, handle: &RequestHandle) {
            self.0.lock().unwrap().push(handle.snapshot());
        }
    }

    fn journal(ended: std::sync::Arc<Ended>) -> crate::talk::Journal {
        std::sync::Arc::new(move |start: RequestStart| {
            let view = crate::core::requests::RequestView {
                id: "r1".into(),
                device: start.device,
                session: start.session,
                kind: start.kind,
                mode: "own".into(),
                status: RequestStatus::Active,
                phase: None,
                started_at: "2026-12-21T21:01:00.000Z".into(),
                ms: None,
                text: start.text,
                partial: None,
                answer: None,
                voice: None,
                private: false,
                capability: None,
                executor: None,
                steps: vec![],
                error: None,
                parent: start.parent,
                tokens: None,
                origin: None,
                thinking: None,
                thought_in: None,
                course: None,
            };
            let clock = crate::core::requests::monotonic_clock();
            std::sync::Arc::new(RequestHandle::new(view, ended.clone(), clock))
        })
    }

    /// A part that answers an instant command: its short line, and the end.
    struct Instant;

    impl door::Thinking for Instant {
        fn phrase(&self, phrase: Phrase) -> door::Events {
            let said = "Открыто: «Заметки».";
            futures::stream::iter([
                door::Event::new(&phrase.turn, None, What::say(said.to_string())),
                door::Event::new(
                    &phrase.turn,
                    None,
                    What::End { outcome: Outcome::Answered, reason: None, said: said.into(), ms: 70, error: None },
                ),
            ])
            .boxed()
        }

        fn tell(&self, _news: News) {}

        fn notices(&self) -> door::Notices {
            futures::stream::pending().boxed()
        }
    }

    /// Fix 12 of docs/plans/continuous-talk-b9-fixes.md (recheck 83 of 21.12: «On screen, open Notes» typed in the
    /// chat opened Notes and left no line): a typed phrase to a part goes through the same door as every phrase — its
    /// request opened first, so the chat keeps the person's line and the event log its `phrase`, answered with the
    /// part's words and ended with the turn.
    #[tokio::test]
    async fn a_typed_phrase_to_a_part_opens_its_request_and_ends_it_answered() {
        let ended = std::sync::Arc::new(Ended::default());
        let principal = crate::core::identity::principal::system();
        let turn = typed("На компьютере открой заметки");
        let mut talk = to_part("touch", std::sync::Arc::new(Instant), &principal, &turn, &journal(ended.clone()));
        let mut events = Vec::new();
        while let Some(event) = talk.events.recv().await {
            events.push(event);
        }
        assert!(matches!(&events[0], TalkEvent::Start { request, by: "home" } if request == "r1"), "{events:?}");
        assert!(matches!(&events[1], TalkEvent::Phrase { text, .. } if text == "Открыто: «Заметки»."));
        assert!(matches!(&events[2], TalkEvent::Done { said, dropped: false, .. } if said == "Открыто: «Заметки»."));
        let ended = ended.0.lock().unwrap();
        assert_eq!(ended.len(), 1, "ended once");
        let request = &ended[0];
        assert_eq!(
            (request.status, request.text.as_deref(), request.answer.as_deref()),
            (RequestStatus::Answered, Some("На компьютере открой заметки"), Some("Открыто: «Заметки»."))
        );
        assert_eq!((request.kind, request.executor.as_deref()), (RequestKind::Text, Some("touch")));
        let origin = request.origin.as_ref().expect("where it came from");
        assert_eq!((origin.device.as_str(), origin.language.as_deref()), (COMPUTER, Some("ru")));
    }

    /// Layer 6 of docs/plans/continuous-talk-b9-fixes.md (the owner's check 84 of 20.12: «Чутьё»'s events carried `en`
    /// for Russian phrases typed under an English interface): a typed phrase carries the language of its text, decided
    /// once, and «Чутьё»'s first step and the talk layer's turn read that one, not the home's.
    #[test]
    fn a_typed_phrase_carries_the_language_of_its_text_to_every_step() {
        let principal = crate::core::identity::principal::system();
        for (text, code) in
            [("Stop the music on this computer, please, and tell me the news.", "en"), ("продолжай", "ru")]
        {
            let phrase = phrase_of(&principal, &typed(text));
            assert_eq!(phrase.lang.as_deref(), Some(code), "{text}");
            assert!(phrase.lang_from.is_some(), "where it came from is said");
            let task = crate::first::Task::of_phrase(&phrase, &principal, CancellationToken::new());
            assert_eq!(task.lang.as_deref(), Some(code), "«Чутьё»'s question: {text}");
            let turn = crate::talk::thinking::turn_of(&phrase);
            assert_eq!(turn.origin.language.as_deref(), Some(code), "the turn and the works begun from it: {text}");
        }
    }
}
