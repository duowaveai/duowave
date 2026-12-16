//! «Управление экраном»'s door in the talk (docs/plans/touch.md, «Как части связаны»; docs/plans/touch-voice.md). In
//! the code it is `touch`. A phrase said by its own key (`to.part = "touch"`), or one that begins with «На компьютере …»
//! (`called`), goes past the agents and the face to the computer's floor, which makes it a work on the screen. The floor
//! gives its socket; the switch of Thinking (thinking/switch.rs) hands such phrases here. What the work does next — its
//! steps, its questions, its «готово» — goes through the talk layer like any work's.
//!
//! - **Who may.** This computer always. A station of the home (or a box) only when the admin chose «Вы и колонки дома»
//!   (`TouchSocket::stations`). Any other place never.
//! - **«Стоп».** A phrase that closes a window («стоп», «хватит», «отмена») stops the work that acts and begins none.
//! - **Words.** The call words and what it says are the talk pack's `screen` (`ScreenWords`), in every language of the
//!   packs: a phrase is called by the words of every pack the home holds, and answered in its own language.

use std::sync::{Arc, Weak};
use std::time::Instant;

use futures::future::BoxFuture;
use futures::StreamExt;

use super::layer::TalkLayer;
use super::origin::Origin;
use super::pack;
use crate::door::{self, Event, Events, Failure, Kind, News, Notices, Outcome, Phrase, What};

/// The part's name in `to.part`.
pub const PART: &str = "touch";

/// A letter of a call as recognition may write it: one apostrophe for its kinds («комп’ютері», «l’ordinateur»).
fn plain(c: char) -> char {
    match c {
        '\u{2019}' | '\u{2018}' | '\u{02BC}' | '`' | '\u{00B4}' => '\'',
        c => c,
    }
}

/// What follows `call` at the start of `text`, word by word, its case, its apostrophes and the spaces between its words
/// aside. None — the text does not begin with it, or a word of it only begins one of the text («на маке», not «на
/// макете»).
fn after_call<'a>(text: &'a str, call: &str) -> Option<&'a str> {
    let mut rest = text;
    for word in call.split(' ') {
        rest = rest.trim_start();
        let mut end = 0;
        for want in word.chars() {
            let got = rest[end..].chars().next()?;
            if !plain(got).to_lowercase().eq(plain(want).to_lowercase()) {
                return None;
            }
            end += got.len_utf8();
        }
        rest = &rest[end..];
        if rest.chars().next().is_some_and(char::is_alphanumeric) {
            return None;
        }
    }
    Some(rest)
}

/// The command a phrase gives the screen by its words: what follows «На компьютере», without the comma or dash after
/// it. None — the phrase does not begin with them, or nothing follows. The words of every pack the home holds are
/// heard at once, the longest first («sa computer ko» before «sa computer»).
pub fn called(text: &str) -> Option<&str> {
    called_by(text, pack::words_of_all(|pack| pack.screen.calls))
}

/// `called` by these call words.
fn called_by<'a>(text: &'a str, mut calls: Vec<&str>) -> Option<&'a str> {
    calls.sort_by_key(|call| std::cmp::Reverse(call.chars().count()));
    let rest = calls.iter().find_map(|call| after_call(text.trim_start(), call))?;
    let rest = rest.trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, ',' | ':' | ';' | '.' | '—' | '–' | '-' | '،' | '।' | '۔')
    });
    (!rest.trim().is_empty()).then(|| rest.trim_end())
}

/// What the computer's floor gives: a command for its screen becomes a work.
pub trait TouchSocket: Send + Sync {
    /// The command as a work: what DuoWave says now, and the work's id; an instant command is done before it returns,
    /// with nothing said and no work (both empty). Err: why not, in words.
    fn begin<'a>(&'a self, origin: Origin, text: &'a str) -> BoxFuture<'a, Result<(String, String), String>>;
    /// «Стоп»: the work that acts stops. False — none acted.
    fn stop(&self) -> bool;
    /// The home's stations may call it: the admin chose «Вы и колонки дома» in «Кто может вызывать голосом».
    fn stations(&self) -> bool;
}

/// The part behind the door: one phrase, one work.
#[derive(Clone)]
pub struct TouchThinking {
    socket: Arc<dyn TouchSocket>,
    talk: Weak<TalkLayer>,
}

impl TouchThinking {
    pub fn new(socket: Arc<dyn TouchSocket>, talk: &Arc<TalkLayer>) -> TouchThinking {
        TouchThinking { socket, talk: Arc::downgrade(talk) }
    }

    /// The door's events of one phrase, said in its language.
    async fn answer(&self, phrase: &Phrase) -> Vec<What> {
        let words = pack::of(&crate::locale::of_phrase(None, phrase.lang.as_deref(), &phrase.text)).screen;
        let started = Instant::now();
        let ms = || started.elapsed().as_millis() as u64;
        let failed = |why: String| {
            vec![
                What::Say { text: why.clone() },
                What::End {
                    outcome: Outcome::Failed,
                    reason: Some(Failure::Error),
                    said: why.clone(),
                    ms: ms(),
                    error: Some(why),
                },
            ]
        };
        let dropped =
            || vec![What::End { outcome: Outcome::Dropped, reason: None, said: String::new(), ms: ms(), error: None }];
        // The screen is this computer's: its own voice and chat command it, a station of the home only by the admin's
        // choice.
        match phrase.place.kind {
            Kind::Computer => {}
            Kind::Station | Kind::Box if self.socket.stations() => {}
            Kind::Station | Kind::Box => return failed(words.from_station.to_string()),
            Kind::Phone | Kind::Other => return failed(words.elsewhere.to_string()),
        }
        let text = called(&phrase.text).unwrap_or_else(|| phrase.text.trim());
        if text.is_empty() {
            return dropped();
        }
        // «Стоп», «хватит»: the work that acts stops, and nothing new begins.
        if crate::sense::home().window(text, phrase.lang.as_deref()) == crate::sense::Window::Close {
            if !self.socket.stop() {
                return dropped();
            }
            let said = words.stopped.to_string();
            return vec![
                What::Say { text: said.clone() },
                What::End { outcome: Outcome::Answered, reason: None, said, ms: ms(), error: None },
            ];
        }
        let origin = super::thinking::turn_of(phrase).origin;
        match self.socket.begin(origin, text).await {
            // An instant command: done, and the screen shows it; nothing to say.
            Ok((said, id)) if id.is_empty() => {
                vec![What::End { outcome: Outcome::Answered, reason: None, said, ms: ms(), error: None }]
            }
            Ok((said, id)) => {
                let work = self.talk.upgrade().and_then(|talk| talk.works.get(&id));
                vec![
                    What::Say { text: said.clone() },
                    What::Work {
                        work: id,
                        title: work.as_ref().map(|work| work.title.clone()),
                        state: work.as_ref().map(|work| work.state.as_str().to_string()),
                    },
                    What::End { outcome: Outcome::Answered, reason: None, said, ms: ms(), error: None },
                ]
            }
            Err(why) => failed(why),
        }
    }
}

impl door::Thinking for TouchThinking {
    fn phrase(&self, phrase: Phrase) -> Events {
        let thinking = self.clone();
        futures::stream::once(async move {
            let events: Vec<Event> =
                thinking.answer(&phrase).await.into_iter().map(|what| Event::new(&phrase.turn, None, what)).collect();
            futures::stream::iter(events)
        })
        .flatten()
        .boxed()
    }

    /// A stop of the turn changes nothing: the turn is over at once, and the work is stopped as a work («стоп», Esc).
    fn tell(&self, _news: News) {}

    fn notices(&self) -> Notices {
        futures::stream::pending().boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::door::{Context, Opened, Place, To, Who};

    /// The floor as a test sees it: its answer, whether a work acts, whether stations may call, and the commands it got.
    struct Socket {
        answer: Result<(String, String), String>,
        acting: std::sync::atomic::AtomicBool,
        stations: bool,
        got: std::sync::Mutex<Vec<String>>,
    }

    impl TouchSocket for Socket {
        fn begin<'a>(&'a self, _origin: Origin, text: &'a str) -> BoxFuture<'a, Result<(String, String), String>> {
            self.got.lock().unwrap().push(text.to_string());
            Box::pin(std::future::ready(self.answer.clone()))
        }

        fn stop(&self) -> bool {
            self.acting.swap(false, std::sync::atomic::Ordering::SeqCst)
        }

        fn stations(&self) -> bool {
            self.stations
        }
    }

    impl TouchThinking {
        /// The answer, waited for.
        fn said(&self, phrase: &Phrase) -> Vec<What> {
            futures::executor::block_on(self.answer(phrase))
        }
    }

    fn socket(answer: Result<(String, String), String>) -> Socket {
        Socket { answer, acting: false.into(), stations: false, got: Default::default() }
    }

    fn phrase(kind: Kind, text: &str) -> Phrase {
        Phrase {
            v: door::V,
            turn: "t-1".into(),
            text: text.into(),
            lang: Some("ru".into()),
            alts: Vec::new(),
            who: Who::default(),
            to: To { part: Some(PART.into()), ..To::default() },
            place: Place { device: super::super::COMPUTER.into(), room: None, kind, screen: true, speaker: true },
            hands: Vec::new(),
            opened: Opened::Button,
            context: Context::default(),
            budget: Default::default(),
            heard: None,
            at: None,
        }
    }

    fn thinking(answer: Result<(String, String), String>) -> TouchThinking {
        with(socket(answer)).0
    }

    fn with(socket: Socket) -> (TouchThinking, Arc<Socket>) {
        let socket = Arc::new(socket);
        (TouchThinking { socket: socket.clone(), talk: Weak::new() }, socket)
    }

    #[test]
    fn a_command_becomes_a_work_and_its_line_is_the_answer() {
        let whats = thinking(Ok(("Начато: создать заметку.".into(), "w1".into())))
            .said(&phrase(Kind::Computer, "создай заметку Hello"));
        assert!(matches!(&whats[0], What::Say { text } if text == "Начато: создать заметку."));
        assert!(matches!(&whats[1], What::Work { work, .. } if work == "w1"));
        assert!(matches!(&whats[2], What::End { outcome: Outcome::Answered, .. }));
    }

    #[test]
    fn an_instant_command_is_done_with_nothing_said_and_no_work() {
        let whats = thinking(Ok((String::new(), String::new()))).said(&phrase(Kind::Computer, "прокрути вниз"));
        assert_eq!(whats.len(), 1);
        assert!(matches!(&whats[0], What::End { outcome: Outcome::Answered, .. }));
    }

    #[test]
    fn a_refusal_is_said_and_the_turn_fails() {
        let whats = thinking(Err("Модель Dexter-1 не скачана.".into())).said(&phrase(Kind::Computer, "открой почту"));
        assert!(matches!(&whats[0], What::Say { text } if text.contains("не скачана")));
        assert!(matches!(&whats[1], What::End { outcome: Outcome::Failed, .. }));
    }

    #[test]
    fn only_this_computer_commands_its_screen_unless_the_admin_lets_the_stations() {
        let whats = thinking(Ok(("x".into(), "w".into()))).said(&phrase(Kind::Station, "открой почту"));
        assert!(matches!(&whats[0], What::Say { text } if text.contains("Кто может вызывать голосом")));
        assert!(matches!(&whats[1], What::End { outcome: Outcome::Failed, .. }));
        let (allowed, floor) = with(Socket { stations: true, ..socket(Ok(("Начато.".into(), "w".into()))) });
        let whats = allowed.said(&phrase(Kind::Station, "на компьютере открой почту"));
        assert!(matches!(&whats[1], What::Work { work, .. } if work == "w"));
        assert_eq!(*floor.got.lock().unwrap(), ["открой почту"]);
        let phone = with(Socket { stations: true, ..socket(Ok(("x".into(), "w".into()))) }).0;
        assert!(matches!(
            &phone.said(&phrase(Kind::Phone, "открой почту"))[1],
            What::End { outcome: Outcome::Failed, .. }
        ));
        let quiet = thinking(Ok(("x".into(), "w".into()))).said(&phrase(Kind::Computer, "  "));
        assert!(matches!(&quiet[0], What::End { outcome: Outcome::Dropped, .. }));
    }

    #[test]
    fn on_the_computer_calls_the_screen_and_its_words_are_cut() {
        assert_eq!(called("На компьютере, открой Заметки"), Some("открой Заметки"));
        assert_eq!(called("  на   компьютере открой почту."), Some("открой почту."));
        assert_eq!(called("На маке — напиши в Claude привет"), Some("напиши в Claude привет"));
        assert_eq!(called("on my Mac: open Notes"), Some("open Notes"));
        assert_eq!(called("на макете поправь шрифт"), None, "a word only begins with the call");
        assert_eq!(called("открой на компьютере заметки"), None, "only at the start");
        assert_eq!(called("На компьютере"), None, "nothing to do");
        let (thinking, floor) = with(socket(Ok(("Начато.".into(), "w".into()))));
        thinking.said(&phrase(Kind::Computer, "На компьютере открой Заметки"));
        thinking.said(&phrase(Kind::Computer, "создай заметку"));
        assert_eq!(*floor.got.lock().unwrap(), ["открой Заметки", "создай заметку"], "by the key, as said");
    }

    #[test]
    fn stop_stops_the_work_that_acts_and_begins_none() {
        let (thinking, floor) = with(Socket { acting: true.into(), ..socket(Ok(("x".into(), "w".into()))) });
        let whats = thinking.said(&phrase(Kind::Computer, "Стоп"));
        assert!(matches!(&whats[0], What::Say { text } if text == pack::of("ru").screen.stopped));
        assert!(matches!(&whats[1], What::End { outcome: Outcome::Answered, .. }));
        let again = thinking.said(&phrase(Kind::Computer, "на компьютере хватит"));
        assert!(matches!(&again[0], What::End { outcome: Outcome::Dropped, .. }), "nothing acts now");
        assert!(floor.got.lock().unwrap().is_empty(), "no work began");
    }

    /// The call words of a pack file.
    fn calls_of(text: &str) -> Vec<String> {
        let pack: serde_json::Value = serde_json::from_str(text).expect("a pack is JSON");
        let calls = pack["screen"]["calls"].as_array().expect("its calls");
        calls.iter().map(|call| call.as_str().expect("a call").to_string()).collect()
    }

    /// A home that holds German, Ukrainian and Tagalog is called in them too: by the packs' words, whatever apostrophe
    /// recognition wrote, the longest call first. Its answers are in the phrase's language.
    #[test]
    fn every_language_the_home_holds_calls_the_screen_by_its_pack() {
        let held: Vec<String> = [
            include_str!("../../../../gateway/locales/talk/de.json"),
            include_str!("../../../../gateway/locales/talk/uk.json"),
            include_str!("../../../../gateway/locales/talk/tl.json"),
        ]
        .into_iter()
        .flat_map(calls_of)
        .collect();
        let calls = || held.iter().map(String::as_str).collect::<Vec<_>>();
        assert_eq!(called_by("Am Computer, öffne Notizen", calls()), Some("öffne Notizen"));
        assert_eq!(called_by("auf meinem Mac: schreib Anna", calls()), Some("schreib Anna"));
        assert_eq!(called_by("am Computerspiel weiterspielen", calls()), None, "a word only begins with the call");
        assert_eq!(called_by("На комп’ютері відкрий нотатки", calls()), Some("відкрий нотатки"), "’ is '");
        assert_eq!(
            called_by("sa computer ko, buksan ang Notes", calls()),
            Some("buksan ang Notes"),
            "the longest first"
        );
        assert_eq!(called_by("на компьютере открой почту", calls()), None, "only the languages held");

        let mut english = phrase(Kind::Station, "on my Mac open Notes");
        english.lang = Some("en".into());
        let whats = thinking(Ok(("x".into(), "w".into()))).said(&english);
        assert!(matches!(&whats[0], What::Say { text } if text == pack::of("en").screen.from_station));
    }
}
