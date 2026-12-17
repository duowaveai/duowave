//! «Управление экраном»'s door in the talk (docs/plans/touch.md, «Как части связаны»; docs/plans/touch-voice.md). In
//! the code it is `touch`. A phrase said by its own key (`to.part = "touch"`), or one that begins with «На компьютере …»
//! (`called`), goes past the agents and the face to the computer's floor, which makes it a work on the screen. The floor
//! gives its socket; the switch of Thinking (thinking/switch.rs) hands such phrases here. What the work does next — its
//! steps, its questions, its «готово» — goes through the talk layer like any work's.
//!
//! - **Who may.** This computer always. A station of the home (or a box) only when the admin chose «Вы и колонки дома»
//!   (`TouchSocket::stations`). Any other place never.
//! - **While a work acts** (docs/plans/continuous-talk.md, А3), «Чутьё» `steer` says where a phrase goes: «стоп»,
//!   «хватит» stop the work; «что делаешь?», «долго ещё?» are told its line; «потом …» is the next command, queued;
//!   any other words go into the work («нет, второе письмо», «спасибо») with «Хорошо.». Its journal row says what was
//!   done. With none acting, a phrase that closes a window («стоп», «спасибо») begins nothing.
//! - **Listening on** (А2). A command this computer's voice said, that began a work or queued one, asks the voice
//!   channel to keep listening (`TouchSocket::listen_on`): typed, from a station, an instant command — no.
//! - **«Отвечать голосом»** (А5): off, the lines are shown and not said (`What::show`).
//! - **Words.** The call words and what it says are the talk pack's `screen` (`ScreenWords`), in every language of the
//!   packs: a phrase is called by the words of every pack the home holds, and answered in its own language.

use std::sync::{Arc, Weak};
use std::time::Instant;

use futures::future::BoxFuture;
use futures::StreamExt;

use super::layer::TalkLayer;
use super::origin::{Origin, Via};
use super::pack::{self, fill, ScreenWords};
use super::works::WorkState;
use crate::door::{self, Event, Events, Failure, Kind, News, Notices, Outcome, Phrase, What};
use crate::sense::{self, Steer};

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
    /// The home's phones may command it: the admin turned «Телефоны» on (docs/plans/phone-ear.md, decision 4).
    fn phones(&self) -> bool {
        false
    }
    /// The work that acts now (docs/plans/continuous-talk.md, А3); None — none acts.
    fn acting(&self) -> Option<Acting>;
    /// Words for the work that acts: it reads them before its next round, and a round the planner thinks now is
    /// thought again with them. False — none acts.
    fn add(&self, origin: &Origin, text: &str) -> bool;
    /// A command this computer's voice said to the screen: the voice channel listens on (А2), when the screen can act
    /// and «Слушать дальше после команды» is on.
    fn listen_on(&self);
    /// «Отвечать голосом» (А5): the screen's lines are said; off — shown and not said.
    fn aloud(&self) -> bool;
}

/// The work that acts on the screen now (`TouchSocket::acting`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Acting {
    /// Its id in the works; none when the talk layer is gone.
    pub work: Option<String>,
    /// What it does now, in the work's language; none before its first line.
    pub line: Option<String>,
    /// The steps it took.
    pub steps: u32,
}

/// «Чутьё»'s question `steer` for a phrase said while a work acts, kept until it is known what was done with it.
struct Steering {
    question: sense::Question,
    answer: sense::Answer,
}

impl Steering {
    fn ask(phrase: &Phrase, text: &str, lang: &str, acting: &Acting) -> (Steer, Steering) {
        let mut question = sense::Question::new(sense::Kind::Steer, text);
        question.lang = Some(lang.to_string());
        question.device = Some(phrase.place.device.clone());
        question.about = acting.work.clone();
        let answer = sense::home().ask(&question);
        (Steer::of(&answer, text, Some(lang)), Steering { question, answer })
    }

    /// Its row in «Чутьё»'s journal, with what was done: `stopped`, `status`, `added`, `queued`, or `began` (the work
    /// ended meanwhile: the words became a command of their own).
    fn done(&self, acted: &str) {
        tracing::info!(target: "talk", "the screen's phrase during a work: {:?} → {acted}", self.answer.pick);
        if let Some(journal) = sense::home().journal() {
            let lang = self.question.lang.as_deref().unwrap_or(crate::locale::SOURCE);
            journal.write(&self.question, lang, &self.answer, false, Some(acted));
        }
    }
}

/// «Сейчас: {line}.» for the work that acts: its line and step, in the phrase's words (the line is the work's own).
fn doing_line(words: &ScreenWords, acting: &Acting) -> String {
    let line = acting.line.as_deref().unwrap_or(words.thinking);
    let line = line.trim_end_matches(|c: char| matches!(c, '.' | '…' | '!' | '।' | '۔') || c.is_whitespace());
    let line = if acting.steps > 0 {
        fill(words.step, &[("line", line), ("step", &(acting.steps + 1).to_string())])
    } else {
        line.to_string()
    };
    fill(words.doing, &[("line", &line)])
}

/// The part behind the door: one phrase, one work.
#[derive(Clone)]
pub struct TouchThinking {
    socket: Arc<dyn TouchSocket>,
    talk: Weak<TalkLayer>,
    /// The word said last when a phrase went into the work: the next one is another.
    agreed: Arc<std::sync::Mutex<Option<&'static str>>>,
}

impl TouchThinking {
    pub fn new(socket: Arc<dyn TouchSocket>, talk: &Arc<TalkLayer>) -> TouchThinking {
        TouchThinking { socket, talk: Arc::downgrade(talk), agreed: Default::default() }
    }

    /// What is said when a phrase went into the work: one of the pack's words at random, never the one said last
    /// (the owner's word of 18.12: «Хорошо» every time grates).
    fn agree(&self, words: &pack::ScreenWords) -> &'static str {
        use rand::seq::IndexedRandom;
        let all: Vec<&'static str> = std::iter::once(words.added).chain(words.added_more.iter().copied()).collect();
        let mut last = self.agreed.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let fresh: Vec<&'static str> = all.iter().copied().filter(|word| Some(*word) != *last).collect();
        let word = fresh.choose(&mut rand::rng()).copied().unwrap_or(words.added);
        *last = Some(word);
        word
    }

    /// The door's events of one phrase, said in its language.
    async fn answer(&self, phrase: &Phrase) -> Vec<What> {
        let lang = crate::locale::of_phrase(None, phrase.lang.as_deref(), &phrase.text);
        let words = pack::of(&lang).screen;
        let started = Instant::now();
        let ms = || started.elapsed().as_millis() as u64;
        // «Отвечать голосом» off (docs/plans/continuous-talk.md, А5): the lines are shown, not said.
        let aloud = self.socket.aloud();
        let line = |text: String| if aloud { What::say(text) } else { What::show(text) };
        let failed = |why: String| {
            vec![
                line(why.clone()),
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
        // A line, where the phrase went (the island shows it, А4), the end.
        let answered = |said: String, went: Option<&str>| {
            let mut whats = vec![line(said.clone())];
            whats.extend(went.map(|to| What::Went { to: to.to_string() }));
            whats.push(What::End { outcome: Outcome::Answered, reason: None, said, ms: ms(), error: None });
            whats
        };
        // The screen is this computer's: its own voice and chat command it, a station of the home only by the admin's
        // choice.
        match phrase.place.kind {
            Kind::Computer => {}
            Kind::Station | Kind::Box if self.socket.stations() => {}
            Kind::Station | Kind::Box => return failed(words.from_station.to_string()),
            Kind::Phone if self.socket.phones() => {}
            Kind::Phone => return failed(words.from_phone.to_string()),
            Kind::Other => return failed(words.elsewhere.to_string()),
        }
        let text = called(&phrase.text).unwrap_or_else(|| phrase.text.trim());
        if text.is_empty() {
            return dropped();
        }
        let origin = super::thinking::turn_of(phrase).origin;
        let mut command = text.to_string();
        let mut next = false;
        if let Some(acting) = self.socket.acting() {
            // While a work acts, «Чутьё» says where the phrase goes (А3).
            let (steer, steering) = Steering::ask(phrase, text, &lang, &acting);
            match steer {
                // A sound or «э-э» while it acts: nothing goes into the work, nothing is said.
                Steer::Empty => {
                    steering.done("empty");
                    return dropped();
                }
                Steer::Stop => {
                    steering.done("stopped");
                    if !self.socket.stop() {
                        return dropped();
                    }
                    return answered(words.stopped.to_string(), Some("stopped"));
                }
                Steer::Status => {
                    steering.done("status");
                    return answered(doing_line(words, &acting), None);
                }
                Steer::Add if self.socket.add(&origin, text) => {
                    steering.done("added");
                    return answered(self.agree(words).to_string(), Some("added"));
                }
                // It ended meanwhile: the words are a command of their own.
                Steer::Add => steering.done("began"),
                Steer::Next(rest) => {
                    steering.done("queued");
                    command = rest;
                    next = true;
                }
            }
        } else if sense::home().window(text, Some(&lang)) == sense::Window::Close {
            // «Стоп», «спасибо» with nothing acting: nothing begins.
            if !self.socket.stop() {
                return dropped();
            }
            return answered(words.stopped.to_string(), Some("stopped"));
        }
        // Said here by voice: the channel listens on after it (А2). Typed, from a station: no.
        let spoken_here =
            phrase.place.kind == Kind::Computer && phrase.place.device == super::COMPUTER && origin.via == Via::Voice;
        match self.socket.begin(origin, &command).await {
            // An instant command: done, and the screen shows it; nothing to say.
            Ok((said, id)) if id.is_empty() => {
                vec![What::End { outcome: Outcome::Answered, reason: None, said, ms: ms(), error: None }]
            }
            Ok((said, id)) => {
                if spoken_here {
                    self.socket.listen_on();
                }
                let work = self.talk.upgrade().and_then(|talk| talk.works.get(&id));
                let queued = work.as_ref().map_or(next, |work| work.state == WorkState::Queued);
                let mut whats = vec![
                    line(said.clone()),
                    What::Work {
                        work: id,
                        title: work.as_ref().map(|work| work.title.clone()),
                        state: work.as_ref().map(|work| work.state.as_str().to_string()),
                    },
                ];
                if queued {
                    whats.push(What::Went { to: "queued".into() });
                }
                whats.push(What::End { outcome: Outcome::Answered, reason: None, said, ms: ms(), error: None });
                whats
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

    /// The floor as a test sees it: its answer, whether a work acts and what it does, whether stations may call and
    /// its lines are said, the commands it got, the words added, how often it was asked to listen on.
    struct Socket {
        answer: Result<(String, String), String>,
        acting: std::sync::atomic::AtomicBool,
        doing: Acting,
        stations: bool,
        phones: bool,
        aloud: bool,
        got: std::sync::Mutex<Vec<String>>,
        added: std::sync::Mutex<Vec<String>>,
        listened: std::sync::atomic::AtomicUsize,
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

        fn phones(&self) -> bool {
            self.phones
        }

        fn acting(&self) -> Option<Acting> {
            self.acting.load(std::sync::atomic::Ordering::SeqCst).then(|| self.doing.clone())
        }

        fn add(&self, _origin: &Origin, text: &str) -> bool {
            let acting = self.acting.load(std::sync::atomic::Ordering::SeqCst);
            if acting {
                self.added.lock().unwrap().push(text.to_string());
            }
            acting
        }

        fn listen_on(&self) {
            self.listened.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }

        fn aloud(&self) -> bool {
            self.aloud
        }
    }

    impl TouchThinking {
        /// The answer, waited for.
        fn said(&self, phrase: &Phrase) -> Vec<What> {
            futures::executor::block_on(self.answer(phrase))
        }
    }

    fn socket(answer: Result<(String, String), String>) -> Socket {
        Socket {
            answer,
            acting: false.into(),
            doing: Acting::default(),
            stations: false,
            phones: false,
            aloud: true,
            got: Default::default(),
            added: Default::default(),
            listened: Default::default(),
        }
    }

    /// A floor with a work that acts: «Открываю письмо», two steps taken.
    fn acting(answer: Result<(String, String), String>) -> Socket {
        let doing = Acting { work: Some("w1".into()), line: Some("Открываю письмо…".into()), steps: 2 };
        Socket { acting: true.into(), doing, ..socket(answer) }
    }

    fn listened(socket: &Socket) -> usize {
        socket.listened.load(std::sync::atomic::Ordering::SeqCst)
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
        (TouchThinking { socket: socket.clone(), talk: Weak::new(), agreed: Default::default() }, socket)
    }

    #[test]
    fn a_command_becomes_a_work_and_its_line_is_the_answer() {
        let whats = thinking(Ok(("Начато: создать заметку.".into(), "w1".into())))
            .said(&phrase(Kind::Computer, "создай заметку Hello"));
        assert!(matches!(&whats[0], What::Say { text, .. } if text == "Начато: создать заметку."));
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
        assert!(matches!(&whats[0], What::Say { text, .. } if text.contains("не скачана")));
        assert!(matches!(&whats[1], What::End { outcome: Outcome::Failed, .. }));
    }

    #[test]
    fn only_this_computer_commands_its_screen_unless_the_admin_lets_the_stations() {
        let whats = thinking(Ok(("x".into(), "w".into()))).said(&phrase(Kind::Station, "открой почту"));
        assert!(matches!(&whats[0], What::Say { text, .. } if text.contains("Кто может вызывать голосом")));
        assert!(matches!(&whats[1], What::End { outcome: Outcome::Failed, .. }));
        let (allowed, floor) = with(Socket { stations: true, ..socket(Ok(("Начато.".into(), "w".into()))) });
        let whats = allowed.said(&phrase(Kind::Station, "на компьютере открой почту"));
        assert!(matches!(&whats[1], What::Work { work, .. } if work == "w"));
        assert_eq!(*floor.got.lock().unwrap(), ["открой почту"]);
        let phone = with(Socket { stations: true, ..socket(Ok(("x".into(), "w".into()))) }).0;
        let refused = phone.said(&phrase(Kind::Phone, "открой почту"));
        assert!(matches!(&refused[0], What::Say { text, .. } if text.contains("«Телефоны»")));
        assert!(matches!(&refused[1], What::End { outcome: Outcome::Failed, .. }));
        // The admin let the phones (docs/plans/phone-ear.md, decision 4): a phone's phrase begins a work.
        let (phones, floor) = with(Socket { phones: true, ..socket(Ok(("Начато.".into(), "w".into()))) });
        let whats = phones.said(&phrase(Kind::Phone, "на компьютере открой почту"));
        assert!(matches!(&whats[1], What::Work { work, .. } if work == "w"));
        assert_eq!(*floor.got.lock().unwrap(), ["открой почту"]);
        let quiet = thinking(Ok(("x".into(), "w".into()))).said(&phrase(Kind::Computer, "  "));
        assert!(matches!(&quiet[0], What::End { outcome: Outcome::Dropped, .. }));
    }

    #[test]
    fn on_the_computer_calls_the_screen_and_its_words_are_cut() {
        assert_eq!(called("На компьютере, открой Заметки"), Some("открой Заметки"));
        assert_eq!(called("  на   компьютере открой почту."), Some("открой почту."));
        assert_eq!(called("На маке — напиши в Claude привет"), Some("напиши в Claude привет"));
        assert_eq!(called("on my Mac: open Notes"), Some("open Notes"));
        // The owner's words of 18.12: the screen, the PC, and «в» as well as «на».
        assert_eq!(called("На экране открой почту"), Some("открой почту"));
        assert_eq!(called("На ПК открой почту"), Some("открой почту"));
        assert_eq!(called("В компьютере открой почту"), Some("открой почту"));
        assert_eq!(called("в маке открой почту"), Some("открой почту"));
        assert_eq!(called("on the screen, open Notes"), Some("open Notes"));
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
        let (thinking, floor) = with(acting(Ok(("x".into(), "w".into()))));
        let whats = thinking.said(&phrase(Kind::Computer, "Стоп"));
        assert!(matches!(&whats[0], What::Say { text, .. } if text == pack::of("ru").screen.stopped));
        assert!(matches!(&whats[1], What::Went { to } if to == "stopped"), "the island shows it");
        assert!(matches!(&whats[2], What::End { outcome: Outcome::Answered, .. }));
        let again = thinking.said(&phrase(Kind::Computer, "на компьютере хватит"));
        assert!(matches!(&again[0], What::End { outcome: Outcome::Dropped, .. }), "nothing acts now");
        let thanks = thinking.said(&phrase(Kind::Computer, "спасибо"));
        assert!(matches!(&thanks[0], What::End { outcome: Outcome::Dropped, .. }), "a thanks begins no work");
        assert!(floor.got.lock().unwrap().is_empty(), "no work began");
    }

    /// While a work acts (docs/plans/continuous-talk.md, А3): «что делаешь?» is told its line and step, words go into
    /// it with «Хорошо.» — «спасибо» too —, «потом …» queues the rest as a command, «стоп» stops it.
    #[test]
    fn a_phrase_said_while_a_work_acts_steers_it() {
        let queued = "Сделаю на экране после текущей команды.";
        let (thinking, floor) = with(acting(Ok((queued.into(), "w2".into()))));
        let ru = pack::of("ru").screen;

        let status = thinking.said(&phrase(Kind::Computer, "что делаешь"));
        assert!(
            matches!(&status[0], What::Say { text, .. } if text == "Сейчас: Открываю письмо, шаг 3."),
            "{status:?}"
        );
        assert!(matches!(&status[1], What::End { outcome: Outcome::Answered, .. }));

        // One of the pack's words, never the same twice in a row (the owner's word of 18.12).
        let agreed = |text: &str| text == ru.added || ru.added_more.contains(&text);
        let mut last = String::new();
        for words in ["нет, второе письмо", "спасибо"] {
            let added = thinking.said(&phrase(Kind::Computer, words));
            assert!(matches!(&added[0], What::Say { text, .. } if agreed(text) && *text != last), "{added:?}");
            assert!(matches!(&added[1], What::Went { to } if to == "added"));
            if let What::Say { text, .. } = &added[0] {
                last = text.clone();
            }
        }
        assert_eq!(*floor.added.lock().unwrap(), ["нет, второе письмо", "спасибо"]);
        // A sound or «э-э» while it acts: nothing goes in, nothing is said.
        for nothing in ["…", "Э-э.", "ну вот"] {
            let let_go = thinking.said(&phrase(Kind::Computer, nothing));
            assert!(matches!(&let_go[..], [What::End { outcome: Outcome::Dropped, .. }]), "{nothing:?}: {let_go:?}");
        }
        assert_eq!(floor.added.lock().unwrap().len(), 2, "nothing more went into the work");

        let next = thinking.said(&phrase(Kind::Computer, "потом открой почту"));
        assert!(matches!(&next[0], What::Say { text, .. } if text == queued));
        assert!(matches!(&next[1], What::Work { work, .. } if work == "w2"));
        assert!(matches!(&next[2], What::Went { to } if to == "queued"));
        assert_eq!(*floor.got.lock().unwrap(), ["открой почту"], "the words of «потом» are cut");

        let stop = thinking.said(&phrase(Kind::Computer, "стоп"));
        assert!(matches!(&stop[0], What::Say { text, .. } if text == ru.stopped));
        assert!(floor.acting().is_none(), "the work stopped");
        assert_eq!(listened(&floor), 1, "only the queued command listens on");
    }

    /// A command said by this computer's voice keeps the channel listening (А2); typed, from a station or instant, no.
    #[test]
    fn a_command_said_here_listens_on() {
        let (thinking, floor) =
            with(Socket { stations: true, ..socket(Ok(("Делаю на экране.".into(), "w".into()))) });
        thinking.said(&phrase(Kind::Computer, "создай заметку"));
        assert_eq!(listened(&floor), 1);
        let mut typed = phrase(Kind::Computer, "создай заметку");
        typed.opened = Opened::Text;
        thinking.said(&typed);
        thinking.said(&phrase(Kind::Station, "на компьютере создай заметку"));
        assert_eq!(listened(&floor), 1, "typed and a station's: no");
        let (instant, floor) = with(socket(Ok((String::new(), String::new()))));
        instant.said(&phrase(Kind::Computer, "прокрути вниз"));
        assert_eq!(listened(&floor), 0, "an instant command: no");
    }

    /// «Отвечать голосом» off (А5): the screen's lines are shown, not said.
    #[test]
    fn with_answers_aloud_off_the_lines_are_shown_and_not_said() {
        let quiet = with(Socket { aloud: false, ..socket(Ok(("Делаю на экране.".into(), "w".into()))) }).0;
        let whats = quiet.said(&phrase(Kind::Computer, "создай заметку"));
        assert!(matches!(&whats[0], What::Say { text, aloud: false } if text == "Делаю на экране."), "{whats:?}");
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
        assert!(matches!(&whats[0], What::Say { text, .. } if text == pack::of("en").screen.from_station));
    }
}
