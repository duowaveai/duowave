//! What a turn says through the door (the contract's «Messages»): every event carries the turn and the agent speaking
//! (`as`), in the order it is to be said, the last one `end`. `Out` sends them, and keeps what the turn's line needs:
//! when the first word was ready, what was said, the `wait`s sent.
//!
//! Today's pieces of the talk layer (the closed window, the layer's rules) answer in the talk's events: `forward`
//! turns them into the door's, as `TalkThinking` does (talk/thinking.rs), so both give the same events for the same
//! talk.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use futures::channel::mpsc;
use tokio_util::sync::CancellationToken;

use crate::core::private::Private;
use crate::door::{Doing, DoingKind, Event, Expects, Failure, Outcome, WaitWhy, What};
use crate::skills::capabilities::CapabilityName;
use crate::talk::{Parts, Talk, TalkEvent, Why};

/// How a turn ended, for its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    pub outcome: Outcome,
    pub said: String,
    /// The work the turn began or touched.
    pub work: Option<String>,
    pub error: Option<String>,
}

#[derive(Default)]
struct Kept {
    /// The journal's request of the turn, once `begun` named it.
    request: Option<String>,
    first_word_ms: Option<u64>,
    said: Vec<String>,
    waits: Vec<(WaitWhy, Option<u64>, u64)>,
    /// The turn answered other than in words: a device was told to act, the phrase went to the device's own
    /// assistant, a question was asked, or a work was named.
    acted: bool,
    /// The phrase went to the device's own assistant: the turn has no words of its own.
    handed: bool,
    ended: bool,
    /// The name for people of the tool told last (`tool`): a late round's `wait` says it again.
    tool: Option<String>,
    /// What is being done, as told last (`doing`).
    doing: Option<Doing>,
    /// The words from here on are only said (`private`): `said` has the line kept for them.
    private: bool,
}

/// What a turn sends right before its `end`, asked at that moment.
pub type BeforeEnd = Arc<dyn Fn() -> Vec<What> + Send + Sync>;

/// The door's side of one turn.
#[derive(Clone)]
pub struct Out {
    sender: mpsc::UnboundedSender<Event>,
    turn: String,
    speaker: Option<String>,
    started: Instant,
    kept: Arc<Mutex<Kept>>,
    /// Cancelled when the audio side drops the answer: nobody listens any more.
    gone: CancellationToken,
    /// Sent before `end`: «Разговор» asked for during the turn (`talk_asked`).
    before_end: Option<BeforeEnd>,
}

impl Out {
    pub fn new(
        sender: mpsc::UnboundedSender<Event>,
        turn: &str,
        speaker: Option<String>,
        gone: CancellationToken,
    ) -> Out {
        Out {
            sender,
            turn: turn.to_string(),
            speaker,
            started: Instant::now(),
            kept: Arc::new(Mutex::new(Kept::default())),
            gone,
            before_end: None,
        }
    }

    /// The same, sending what `before` gives right before its `end`.
    pub fn before_end(mut self, before: BeforeEnd) -> Out {
        self.before_end = Some(before);
        self
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn speaker(&self) -> Option<&str> {
        self.speaker.as_deref()
    }

    pub fn turn(&self) -> &str {
        &self.turn
    }

    /// Milliseconds since the phrase came.
    pub fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// One event; false when the audio side dropped the answer (the turn is cancelled then).
    pub fn send(&self, what: What) -> bool {
        if self.kept().ended {
            return false;
        }
        if let (What::End { .. }, Some(before)) = (&what, self.before_end.as_ref()) {
            for what in before() {
                self.send(what);
            }
        }
        match what {
            What::End { .. } => self.kept().ended = true,
            What::Hands { .. } | What::Handoff { .. } | What::Ask { .. } | What::Work { .. } => {
                self.kept().acted = true
            }
            _ => {}
        }
        let event = Event::new(&self.turn, self.speaker.as_deref(), what);
        if self.sender.unbounded_send(event).is_err() {
            self.gone.cancel();
            return false;
        }
        true
    }

    pub fn begun(&self, request: &str, by: &str) {
        self.kept().request = Some(request.to_string());
        self.send(What::Begun { request: request.to_string(), by: by.to_string() });
    }

    /// The journal's request of the turn.
    pub fn request(&self) -> Option<String> {
        self.kept().request.clone()
    }

    pub fn say(&self, text: &str) {
        self.say_written(text, None);
    }

    /// A phrase said, with the model's text it was cut from (`What::Say::written`).
    pub fn say_written(&self, text: &str, written: Option<String>) {
        {
            let mut kept = self.kept();
            if kept.first_word_ms.is_none() {
                kept.first_word_ms = Some(self.started.elapsed().as_millis() as u64);
            }
            if !kept.private {
                kept.said.push(text.to_string());
            }
        }
        self.send(What::say_written(text.to_string(), written));
        // The words took the place of the screen's one line. A tool still at work («Сейчас посмотрю.») is told again.
        let works =
            self.kept().doing.clone().filter(|doing| !matches!(doing.kind, DoingKind::Think | DoingKind::Write));
        if let Some(doing) = works {
            self.send(What::Doing(doing));
        }
    }

    /// The turn's words from here on are only said, kept nowhere: `said` gets their line, and whoever hears the door
    /// is told before them. `shown`: nobody hears them, the screen the phrase was typed on shows them.
    pub fn private(&self, private: &Private, shown: bool) {
        {
            let mut kept = self.kept();
            kept.said.push(private.instead.clone());
            kept.private = true;
        }
        self.send(What::Private { instead: private.instead.clone(), home: private.home, shown });
        self.given(private, shown);
    }

    /// The pictures beside private words: to the screen that shows the words (`shown`), and to nobody else.
    pub fn given(&self, private: &Private, shown: bool) {
        let Some(until) = private.things.iter().map(|thing| thing.until).min().filter(|_| shown) else { return };
        let view = |thing| serde_json::to_value(crate::talk::result_view::private(thing)).ok();
        self.send(What::Given { things: private.things.iter().filter_map(view).collect(), until });
    }

    /// A piece of the answer only shown, not said (a screen's details): `text` cleaned for a peer that shows only
    /// that, `written` as the model wrote it. Not among the turn's said words.
    pub fn show_written(&self, text: &str, written: String) {
        self.send(What::Say { text: text.to_string(), aloud: false, written: Some(written) });
    }

    /// A line shown and not said.
    pub fn show(&self, text: &str) {
        self.send(What::show(text.to_string()));
    }

    pub fn wait(&self, why: WaitWhy, expect_ms: Option<u64>, name: Option<String>) {
        let at = self.elapsed_ms();
        self.kept().waits.push((why, expect_ms, at));
        self.send(What::Wait { why, expect_ms, name });
    }

    /// A tool works: its short name for people, or none (the hand check of 11.12, finding 20). The screen says what
    /// it is told here, and a late round says the same again (`tools_late`).
    pub fn tool(&self, name: Option<String>) {
        self.kept().tool = name.clone();
        self.wait(WaitWhy::Tool, None, name);
    }

    /// What is being done now, for the screen's one line; the same again is not said twice.
    pub fn doing(&self, doing: Doing) {
        if self.kept().doing.replace(doing.clone()).as_ref() != Some(&doing) {
            self.send(What::Doing(doing));
        }
    }

    /// The tools of a round still work after a while: the `wait` names the tool told last, as the screen says it.
    pub fn tools_late(&self) {
        let name = self.kept().tool.clone();
        self.wait(WaitWhy::Tool, None, name);
    }

    /// The phrase handed to the device's own assistant, which answers it: whose it is, the words it gets instead of
    /// the phrase's. `words` are ours for a device that could not hand it over after all (the assistant went off the
    /// line meanwhile): it reads on only then, so they are not among the turn's said words.
    pub fn hand_off(&self, capability: CapabilityName, text: Option<String>, words: &str) {
        self.kept().handed = true;
        self.send(What::Handoff { capability: Some(capability.as_str().to_string()), text });
        for text in crate::dialog::split_phrases(words) {
            self.send(What::say_written(text, None));
        }
    }

    pub fn handed_off(&self) -> bool {
        self.kept().handed
    }

    pub fn ask(&self, question: &str, text: Option<String>, expects: Expects) {
        self.send(What::Ask { question: question.to_string(), text, expects });
    }

    pub fn end(&self, outcome: Outcome, reason: Option<Failure>, error: Option<String>) {
        self.end_said(outcome, reason, self.said(), error);
    }

    /// The end, with what the turn's own words were (a reminder said after them is not among them).
    pub fn end_said(&self, outcome: Outcome, reason: Option<Failure>, said: String, error: Option<String>) {
        let ms = self.elapsed_ms();
        self.send(What::End { outcome, reason, said, ms, error });
    }

    /// Whether the turn answered other than in words: a device acted (a command without words is an answer, not
    /// silence), the device's own assistant took the phrase, a question was asked, a work was named.
    pub fn acted(&self) -> bool {
        self.kept().acted
    }

    /// Whether anything has been said yet.
    pub fn has_said(&self) -> bool {
        !self.kept().said.is_empty()
    }

    pub fn said(&self) -> String {
        self.kept().said.join(" ")
    }

    pub fn first_word_ms(&self) -> Option<u64> {
        self.kept().first_word_ms
    }

    /// The `wait`s sent: why, the time expected, when.
    pub fn waits(&self) -> Vec<(WaitWhy, Option<u64>, u64)> {
        self.kept().waits.clone()
    }

    pub fn ended(&self) -> bool {
        self.kept().ended
    }

    /// The audio side dropped the answer.
    pub fn gone(&self) -> &CancellationToken {
        &self.gone
    }
}

/// A question's id says why the window opens: the audio side gives it back as the reply's `answer_to`.
pub fn ask_and_end(out: &Out, why: Option<Why>, expects: Expects, said: String) -> Outcome {
    match why {
        Some(why) => {
            out.ask(why.as_str(), None, expects);
            out.end_said(Outcome::Asked, None, said, None);
            Outcome::Asked
        }
        None => {
            out.end_said(Outcome::Answered, None, said, None);
            Outcome::Answered
        }
    }
}

/// «Разговор» asked for on the device during the turn — the face's `talk_mode`, the words `talk.begin`
/// (docs/plans/continuous-talk-b.md, Б2): the door's `talk`, before the turn's end.
pub fn talk_asked(parts: &Parts, device: &str) -> BeforeEnd {
    let (layer, device) = (parts.talk.clone(), device.to_string());
    Arc::new(move || layer.take_talk(&device).map(|on| What::Talk { on }).into_iter().collect())
}

/// The work's title and state, for the door's `work`.
pub fn work_of(parts: &Parts, id: &str) -> What {
    let work = parts.talk.works.get(id);
    What::Work {
        work: id.to_string(),
        title: work.as_ref().map(|work| work.title.clone()),
        state: work.as_ref().map(|work| work.state.as_str().to_string()),
    }
}

/// A talk of today's pieces, said through the door: its events in the door's words, to the end. `cancel` stops it.
pub async fn forward(parts: &Parts, device: &str, mut talk: Talk, out: &Out, cancel: &CancellationToken) -> Ended {
    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => {
                talk.cancel.cancel();
                return Ended { outcome: Outcome::Other, said: out.said(), work: None, error: None };
            }
            _ = out.gone().cancelled() => {
                talk.cancel.cancel();
                return Ended { outcome: Outcome::Other, said: out.said(), work: None, error: None };
            }
            next = talk.events.recv() => next,
        };
        let Some(next) = next else {
            out.end(Outcome::Answered, None, None);
            return Ended { outcome: Outcome::Answered, said: out.said(), work: None, error: None };
        };
        match next {
            TalkEvent::Start { request, by } => out.begun(&request, by),
            TalkEvent::Phrase { text, written } => out.say_written(&text, written),
            TalkEvent::Details { written } => {
                out.show_written(&crate::dialog::phrase_splitter::clean_for_speech(&written), written)
            }
            TalkEvent::Private { instead, home, shown } => {
                out.private(&Private { instead, home, ..Private::default() }, shown)
            }
            TalkEvent::Given { things, until } => {
                out.send(What::Given { things, until });
            }
            TalkEvent::Tool { name } => out.tool(name),
            TalkEvent::Doing(doing) => out.doing(doing),
            TalkEvent::Action { .. } => {}
            TalkEvent::Done { said, work, asks, remind, dropped, .. } => {
                if let Some(id) = &work {
                    out.send(work_of(parts, id));
                }
                if dropped {
                    out.end_said(Outcome::Dropped, None, said.clone(), None);
                    return Ended { outcome: Outcome::Dropped, said, work, error: None };
                }
                let why = if remind.is_some() {
                    Some(Why::Ready)
                } else if asks {
                    Some(Why::Question)
                } else {
                    None
                };
                if let Some(remind) = remind {
                    out.say(&remind);
                }
                let outcome = ask_and_end(out, why, Expects::Free, said.clone());
                return Ended { outcome, said, work, error: None };
            }
            TalkEvent::Error { message, spoken } => {
                tracing::info!(target: "thinking", "an answer on {device} broke off: {message}");
                let pack = crate::talk::pack::of(parts.talk.lang(device));
                out.say(&crate::talk::pack::failed_words(pack, spoken.as_deref()));
                out.end_said(Outcome::Failed, Some(Failure::Error), String::new(), Some(message.clone()));
                return Ended { outcome: Outcome::Failed, said: String::new(), work: None, error: Some(message) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;

    /// The hand check of 11.12, finding 20: a tool at work is told by its name for people or none, and a late round's
    /// `wait` says the same again — never the tool's id.
    #[tokio::test]
    async fn a_late_round_names_the_tool_as_its_call_told_it() {
        let (sender, mut events) = mpsc::unbounded();
        let out = Out::new(sender, "t1", None, CancellationToken::new());
        out.tool(Some("погода".into()));
        out.tools_late();
        out.tool(None);
        out.tools_late();
        drop(out);
        let names: Vec<Option<String>> = events
            .by_ref()
            .filter_map(|event| async move {
                match event.what {
                    What::Wait { why: WaitWhy::Tool, name, .. } => Some(name),
                    _ => None,
                }
            })
            .collect()
            .await;
        assert_eq!(names, [Some("погода".into()), Some("погода".into()), None, None]);
    }

    /// The screen's one line gives its place to a phrase: a tool still at work is told again after it, a thought is not.
    #[tokio::test]
    async fn a_phrase_said_while_a_tool_works_leaves_what_is_done_in_sight() {
        let (sender, events) = mpsc::unbounded();
        let out = Out::new(sender, "t1", None, CancellationToken::new());
        out.doing(Doing::of(DoingKind::Think));
        out.say("Смотрю.");
        out.doing(Doing::of(DoingKind::Search));
        out.say("Сейчас посмотрю.");
        out.doing(Doing::of(DoingKind::Think));
        out.say("Вот.");
        drop(out);
        let told: Vec<String> = events
            .filter_map(|event| async move {
                match event.what {
                    What::Say { text, .. } => Some(text),
                    What::Doing(doing) => Some(format!("{:?}", doing.kind)),
                    _ => None,
                }
            })
            .collect()
            .await;
        assert_eq!(told, ["Think", "Смотрю.", "Search", "Сейчас посмотрю.", "Search", "Think", "Вот."]);
    }

    fn thing() -> crate::core::private::Thing {
        crate::core::private::Thing {
            id: "g-1a2b3c4d5e6f".into(),
            name: "photo.jpg".into(),
            size: 9,
            wide: 4,
            high: 3,
            from: None,
            at: 1,
            until: 7,
        }
    }

    /// The pictures come after the mark, to the screen that shows the words; by voice (the test below) there are none.
    #[tokio::test]
    async fn pictures_beside_private_words_go_to_the_screen_that_asked() {
        let (sender, events) = mpsc::unbounded();
        let out = Out::new(sender, "t1", None, CancellationToken::new());
        out.private(&Private { instead: "Ответ личный.".into(), home: false, things: vec![thing()] }, true);
        drop(out);
        let events: Vec<What> = events.map(|event| event.what).collect().await;
        assert!(matches!(&events[0], What::Private { shown: true, .. }));
        let What::Given { things, until: 7 } = &events[1] else { panic!("{:?}", events[1]) };
        assert_eq!((&things[0]["id"], &things[0]["private"]), (&"g-1a2b3c4d5e6f".into(), &true.into()));
    }

    /// Private words are said and not kept: the door tells so before them, and what the turn said is their line.
    #[tokio::test]
    async fn private_words_are_said_and_the_turn_keeps_their_line() {
        let (sender, events) = mpsc::unbounded();
        let out = Out::new(sender, "t1", None, CancellationToken::new());
        out.private(&Private { instead: "Ответ личный.".into(), home: true, things: vec![thing()] }, false);
        out.say("Анна пишет: ключ под ковриком.");
        out.say("Это всё.");
        assert!(out.has_said() && out.first_word_ms().is_some());
        assert_eq!(out.said(), "Ответ личный.");
        out.end(Outcome::Answered, None, None);
        drop(out);
        let events: Vec<What> = events.map(|event| event.what).collect().await;
        assert_eq!(events[0], What::Private { instead: "Ответ личный.".into(), home: true, shown: false });
        assert_eq!(events[1], What::say("Анна пишет: ключ под ковриком."), "the ear says them as they are");
        assert!(matches!(&events[3], What::End { said, .. } if said == "Ответ личный."), "{:?}", events[3]);
    }
}
