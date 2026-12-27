//! «Управление экраном»'s door in the talk (docs/plans/touch.md, «Как части связаны»; docs/plans/touch-voice.md). In
//! the code it is `touch`. A phrase said by its own key (`to.part = "touch"`), or one that begins with «На компьютере …»
//! (`called`), goes past the agents and the face to the computer's floor, which makes it a work on the screen. The floor
//! gives its socket; the switch of Thinking (thinking/switch.rs) hands such phrases here. What the work does next — its
//! steps, its questions, its «готово» — goes through the talk layer like any work's.
//!
//! - **Who may.** This computer always. A station of the home (or a box) only when the admin chose «Вы и колонки дома»
//!   (`TouchSocket::stations`). Any other place never.
//! - **While a work acts** (docs/plans/continuous-talk.md, А3), «Чутьё»'s `act` (docs/plans/continuous-talk-b9.md, step
//!   2) says what a phrase does, against the screen's moment: «стоп», «хватит» hold the work and «отмени» ends it
//!   (rule 2 of Б9); «что делаешь?», «долго ещё?» are told its line; «потом …» is the next command, queued; a sound or
//!   a nod is let go. Words the reflexes leave open are read by the act model (the reader, М1 of
//!   docs/plans/continuous-talk-b9-fixes.md): noise, thanks, a curse never go into the work — with its question waiting
//!   the question is asked again —; words for it («нет, второе письмо») go in with «Хорошо.». Its journal row says
//!   what was done. With none acting and one held, the phrase acts on the held one (rule 3), and a stop ends it; with
//!   none, a phrase that closes a window («стоп», «спасибо») or has no task in it («да», «угу») begins nothing.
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
use super::modes;
use super::origin::{Origin, Via, Voice};
use super::pack::{self, fill, ScreenWords};
use super::reader::Act as ReadAct;
use super::works::WorkState;
use crate::door::{self, Event, Events, Failure, Kind, News, Notices, Outcome, Phrase, What};
use crate::sense::{self, Act, Choice, Intent, Moment, Now, Sense, WorkNow};

/// How long `act` may take in the screen's session: the words answer at once; a small model that decides waits this
/// long at most (one in shadow waits for nobody).
const ACT_MS: u64 = 2_000;

/// How long the act model (the reader, М1) may read a phrase of the screen's session the words left open; past it the
/// phrase goes as it did before the model.
const READ_MS: u64 = 4_000;

/// The part's name in `to.part`.
pub const PART: &str = "touch";

/// Its name for people, the same in every language.
pub const NAME: &str = "ScreenWave";

/// What the act model is told of a phrase for the screen (М1 and М2 of docs/plans/continuous-talk-b9-fixes.md, fixes
/// 25, 28, 9 and 6 of the recheck of 21.12): its work, the question it asked, that nothing but words for that work goes
/// into it, and — said in the session — the session's acts as a mode (talk/modes.rs).
fn screen_told(work: Option<&super::works::Work>, session: bool) -> String {
    let mut told = String::from(
        "\nThis phrase was said to ScreenWave, which acts on the computer's screen. Words for the screen's work — a \
         correction, more of its task, the answer to its question — are add (or answer). A nod, thanks, a curse, a \
         sound, a scrap, words to someone in the room are noise: they never go into a work. stop holds the work, \
         cancel ends it, resume goes on with it. A new task for the screen is talk, a video, a sound or a download on \
         the screen to stop or go on with too.",
    );
    if session {
        told.push_str(modes::READER_END);
        told.push_str(&modes::told(&[&modes::SCREEN]));
    }
    if let Some(work) = work {
        told.push_str(&format!("\nThe work: «{}».", work.title));
        if let Some(question) = &work.question {
            told.push_str(&format!(
                "\nIt asked the person: «{}». A reply that does not answer it is noise, never its answer.",
                question.text
            ));
        }
    }
    told
}

/// A letter of a call as recognition may write it: one apostrophe for its kinds («комп’ютері», «l’ordinateur»).
fn plain(c: char) -> char {
    match c {
        '\u{2019}' | '\u{2018}' | '\u{02BC}' | '`' | '\u{00B4}' => '\'',
        c => c,
    }
}

/// What follows `call` at the start of `text`, word by word, its case, its apostrophes and the spaces between its words
/// aside. A word of the call among `optional` (its pack's articles and possessives) may be left out: «on screen» and
/// «on my screen» are «on the screen» (layer 6 of docs/plans/continuous-talk-b9-fixes.md). None — the text does not
/// begin with it, or a word of it only begins one of the text («на маке», not «на макете»).
fn after_call<'a>(text: &'a str, call: &str, optional: &[&str]) -> Option<&'a str> {
    let mut rest = text;
    for word in call.split(' ') {
        match word_at(rest, word) {
            Some(after) => rest = after,
            None if optional.iter().any(|left| same_word(left, word)) => continue,
            None => return None,
        }
    }
    Some(rest)
}

/// What follows `word` at the start of `text`, the spaces before it aside, when it is a whole word there.
fn word_at<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = text.trim_start();
    let mut end = 0;
    for want in word.chars() {
        let got = rest[end..].chars().next()?;
        if !plain(got).to_lowercase().eq(plain(want).to_lowercase()) {
            return None;
        }
        end += got.len_utf8();
    }
    let rest = &rest[end..];
    (!rest.chars().next().is_some_and(char::is_alphanumeric)).then_some(rest)
}

/// Two words alike but for their case and apostrophes.
fn same_word(one: &str, other: &str) -> bool {
    one.chars().flat_map(|c| plain(c).to_lowercase()).eq(other.chars().flat_map(|c| plain(c).to_lowercase()))
}

/// The command a phrase gives the screen by its words: what follows «На компьютере», without the comma or dash after
/// it. None — the phrase does not begin with them, or nothing follows. The words of every pack the home holds are
/// heard at once, the longest first («sa computer ko» before «sa computer»), each with its pack's optional words.
pub fn called(text: &str) -> Option<&str> {
    let calls = pack::held().into_iter().flat_map(|pack| {
        let optional = pack.screen.optional.unwrap_or_default();
        pack.screen.calls.iter().map(move |call| (*call, optional))
    });
    called_among(text, calls.collect())
}

/// `called` by these call words, with no optional words.
#[cfg(test)]
fn called_by<'a>(text: &'a str, calls: Vec<&str>) -> Option<&'a str> {
    called_among(text, calls.into_iter().map(|call| (call, &[][..])).collect())
}

/// `called` by these calls, each with the words that may be left out of it.
fn called_among<'a>(text: &'a str, mut calls: Vec<(&str, &[&str])>) -> Option<&'a str> {
    calls.sort_by_key(|(call, _)| std::cmp::Reverse(call.chars().count()));
    let rest = calls.iter().find_map(|(call, optional)| after_call(text.trim_start(), call, optional))?;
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
    /// «Стоп»: the work that acts stops, its end written by `by` (fix 27 of docs/plans/continuous-talk-b9-fixes.md).
    /// False — none acted.
    fn stop(&self, by: super::acts::ActBy) -> bool;
    /// The home's stations may call it: the admin chose «Вы и колонки дома» in «Кто может вызывать голосом».
    fn stations(&self) -> bool;
    /// The home's phones may command it: the admin turned «Телефоны» on (docs/plans/phone-ear.md, decision 4).
    fn phones(&self) -> bool {
        false
    }
    /// The work that acts now (docs/plans/continuous-talk.md, А3); None — none acts.
    fn acting(&self) -> Option<Acting>;
    /// The screen work held last (docs/plans/continuous-talk-b9.md, step 1): phrases in the session go to it, never
    /// to a new work. None — none is held.
    fn held(&self) -> Option<Acting> {
        None
    }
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

/// «Чутьё»'s question `act` for a phrase of the screen's session (docs/plans/continuous-talk-b9.md, step 2), kept until
/// it is known what was done with it.
struct Steering {
    sense: Arc<Sense>,
    turn: String,
    answer: sense::Answer,
    /// The screen's work as the moment showed it.
    label: String,
}

impl Steering {
    /// The question asked through the whole cascade: the words, and the small model in shadow or deciding.
    async fn ask(
        sense: Arc<Sense>,
        phrase: &Phrase,
        text: &str,
        lang: &str,
        moment: &Moment,
        typed: bool,
    ) -> (Choice, Steering) {
        let mut question = sense::act::question(text, Some(lang), moment, typed);
        question.device = Some(phrase.place.device.clone());
        question.about = Some(phrase.turn.clone());
        question.deadline_ms = Some(ACT_MS);
        let answer = sense.ask_async(&question).await;
        let label = moment.works.first().map(|work| work.label.clone()).unwrap_or_default();
        (sense::act::read(&answer, moment), Steering { sense, turn: phrase.turn.clone(), answer, label })
    }

    /// What was done, on its row in «Чутьё»'s journal, named as the acts are: `pause:р1`, `status:р1`, `add:р1`, `new`,
    /// `empty`; `new` too when the work ended meanwhile and the words became a command of their own.
    fn done(&self, act: Act) {
        let acted = if act.on_work() { format!("{}:{}", act.as_str(), self.label) } else { act.as_str().to_string() };
        tracing::info!(target: "talk", "the screen's phrase: {:?} → {acted}", self.answer.pick);
        if let Some(journal) = self.sense.journal() {
            journal.acted(sense::Kind::Act, &self.turn, &acted);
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

/// What the act model read of a phrase for the screen: its act, and whether the session ends with it («отпусти экран»
/// holds the work and ends the session; fix 37 of docs/plans/continuous-talk-b9-fixes.md).
#[derive(Debug, Clone, Copy)]
struct Read {
    act: ReadAct,
    leave: bool,
}

/// What a phrase did to a held screen work (`TouchThinking::to_held`).
enum HeldTurn {
    /// Nothing for it: let go, nothing said.
    Dropped,
    /// A line, and where the phrase went.
    Said(String, Option<&'static str>),
    /// It goes on: its line, and the work, which the session waits for again.
    Went(String, String),
    /// The session itself ends (its act `end`, talk/modes.rs): the work stays as it is.
    Ended,
    /// The work was cancelled and the session ends, in one phrase: the act's line.
    Left(String),
}

/// A phrase of the screen's session, its first after the key's tap too (the owner's choice А2 of 21.12): the tap opens
/// a mode. Called by its words or by the key's hold, no.
fn in_session(phrase: &Phrase) -> bool {
    (phrase.opened == door::Opened::Window || phrase.context.session) && called(&phrase.text).is_none()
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

    /// The gateway's «Чутьё», as the talk layer has it.
    fn sense(&self) -> Arc<Sense> {
        self.talk.upgrade().map_or_else(sense::home, |talk| talk.sense())
    }

    /// An act on a screen work through «записи работ» (docs/plans/continuous-talk-b9.md, step 1): checked against
    /// its state, logged as `work.acted` with who decided it. None — the talk layer or the work is gone.
    async fn act_on(
        &self,
        origin: &Origin,
        id: Option<&str>,
        act: Act,
        text: &str,
        by: super::acts::ActBy,
    ) -> Option<String> {
        let talk = self.talk.upgrade()?;
        let work = talk.works.get(id?)?;
        let done = talk.apply(origin, act, &work, text, by).await;
        Some(done.unwrap_or_else(|refusal| refusal.for_person(pack::of(talk.lang_of_work(&work)))))
    }

    /// The words into the screen work that acts: the layer's one way in, and what it says of it (`said_taken`). None:
    /// it ended meanwhile.
    fn words_into(&self, acting: &Acting, origin: &Origin, text: &str) -> Option<String> {
        let talk = self.talk.upgrade()?;
        let work = talk.works.get(acting.work.as_deref()?)?;
        let taken = talk.words_into(&work, origin, text, text)?;
        Some(talk.said_taken(&taken, origin, text, None))
    }

    /// The screen's moment (step 2 of Б9): its work as the talk layer shows it — going while it acts, the session's
    /// own, talked about now whatever its age; held while it waits for «продолжай», near only when the focus says so
    /// (talk/focus.rs) —, and a held screen work beside the one that acts (`beside`), so «продолжай» finds it and hears
    /// the one-mouse line (layer 2 of docs/plans/continuous-talk-b9-fixes.md). With no talk layer, a work that cannot be
    /// held: a stop ends it as the socket can.
    fn moment_of(
        &self,
        device: &str,
        channel: super::windows::Channel,
        work: &Acting,
        acts: bool,
        beside: Option<&Acting>,
    ) -> Moment {
        let talk = self.talk.upgrade();
        let shown = |work: &Acting, acts: bool| {
            let talk = talk.as_ref()?;
            let found = talk.works.get(work.work.as_deref()?)?;
            let now = talk.work_now(device, channel, &found);
            Some(if acts { WorkNow { near: true, ..now } } else { now })
        };
        let first = shown(work, acts).unwrap_or_else(|| WorkNow {
            id: work.work.clone().unwrap_or_default(),
            label: "1".into(),
            title: String::new(),
            now: Now::Going,
            holds: false,
            takes: true,
            line: work.line.clone(),
            step: None,
            steps: Vec::new(),
            near: acts,
            ago: None,
        });
        let held = beside.and_then(|held| shown(held, false)).filter(|held| held.id != first.id);
        // Its question waits: a nod may be its answer, never let go as one (М2, fix 9).
        let asked = acts && self.question_of(work).is_some();
        Moment { works: std::iter::once(first).chain(held).collect(), asked, ..Moment::default() }
    }

    /// The question a screen work asked the person, while it waits.
    fn question_of(&self, work: &Acting) -> Option<String> {
        let talk = self.talk.upgrade()?;
        talk.works.get(work.work.as_deref()?)?.question.map(|question| question.text)
    }

    /// The act model on a phrase for the screen the words left open (М1 of docs/plans/continuous-talk-b9-fixes.md): the
    /// reader, told it is the screen's and what its work asked; in the session, with the session's acts (М2). None — no
    /// model that reads, it failed, or it took too long: the phrase goes as before.
    async fn read_act(&self, phrase: &Phrase, origin: &Origin, text: &str, work: &Acting) -> Option<Read> {
        let talk = self.talk.upgrade()?;
        let reader = talk.reader()?;
        let session = in_session(phrase);
        let told = screen_told(work.work.as_deref().and_then(|id| talk.works.get(id)).as_ref(), session);
        let modes: &[&modes::Mode] = if session { &[&modes::SCREEN] } else { &[] };
        let context = crate::dialog::DialogContext {
            spoken: true,
            profile: Some(crate::config::ModelProfile::Fast),
            channel: crate::dialog::Channel::Computer,
            language: origin.language.clone(),
            max_tokens: Some(crate::dialog::SPEECH_MAX_TOKENS),
            timezone: crate::dialog::llm::limits::home_timezone(),
            ..crate::dialog::DialogContext::default()
        };
        let key = crate::dialog::TalkKey::from(format!("touch:{}", phrase.place.device));
        let cancel = tokio_util::sync::CancellationToken::new();
        let aside = super::reader::Aside { told: &told, modes };
        let reading = reader.reading(&key, origin, text, context, cancel.clone(), aside);
        let Ok(reading) = tokio::time::timeout(std::time::Duration::from_millis(READ_MS), reading).await else {
            cancel.cancel();
            tracing::info!(target: "talk", "the screen's phrase «{text}»: the act model took too long");
            return None;
        };
        let reading = reading?;
        let act = reading.act;
        // Only a stop or a cancel, in the session, ends it too.
        let leave = reading.leave && session && matches!(act, ReadAct::Stop | ReadAct::Cancel);
        let and = if leave { " and the session's end" } else { "" };
        tracing::info!(target: "talk", "the screen's phrase «{text}»: the act model read {act:?}{and}");
        Some(Read { act, leave })
    }

    /// A phrase while a screen work is held and none acts (docs/plans/continuous-talk-b9.md, rule 3): what it does to
    /// the held work, by «Чутьё»'s `act`. None — it is not for the held work: a new command, as before. Said in the
    /// session, other words never begin a new work: two words or more correct it and it goes on, one unknown word is
    /// let go. By the key's hold, the call words or typed, only a resume, a cancel or a status act on it; the first
    /// phrase after the key's tap is the session's.
    async fn to_held(
        &self,
        phrase: &Phrase,
        origin: &Origin,
        text: &str,
        lang: &str,
        held: &Acting,
    ) -> Option<HeldTurn> {
        let in_session = in_session(phrase);
        let channel = super::windows::Channel::of(origin);
        let moment = self.moment_of(&phrase.place.device, channel, held, false, None);
        // The focus means it (talk/focus.rs): the hold words fit, near or the only one, and no other work was talked
        // about here just now — one that ended a moment ago too (the owner's checks 96 and 97 of 20.12: words said as a
        // screen work ended corrected one held 2.5 hours before).
        let meant = self.talk.upgrade().is_some_and(|talk| {
            let id = held.work.as_deref();
            let device = phrase.place.device.as_str();
            // The screen's phrases are about the screen's work, whichever task the panel has open.
            let at = super::focus::Spot::at(device, channel);
            let other = matches!(talk.meant(at, None), sense::Pick::Near(work) if Some(work.id.as_str()) != id);
            let fits = talk.meant(at, Some(Act::Correct)).one();
            !other && fits.is_some_and(|work| Some(work.id.as_str()) == id)
        });
        let typed = origin.via == Via::Text;
        let (choice, steering) = Steering::ask(self.sense(), phrase, text, lang, &moment, typed).await;
        let by =
            if steering.answer.by == sense::By::Words { super::acts::ActBy::Words } else { super::acts::ActBy::Small };
        // The words and the small model left it open: the act model reads it (М1 of
        // docs/plans/continuous-talk-b9-fixes.md). A stop of the held work ends it, never corrects it and goes on (fix 8
        // of the recheck of 21.12: «Останови работу» resumed the work with its words); noise is let go.
        let read = match choice {
            Choice::None => self.read_act(phrase, origin, text, held).await,
            _ => None,
        };
        let reader = super::acts::ActBy::Reader;
        let leave = read.is_some_and(|read| read.leave);
        let read = read.map(|read| read.act);
        let (choice, by) = match read {
            // The session's own end (М2): the held work stays held. Letting go of the screen holds it, and it is held.
            Some(ReadAct::End) => return Some(HeldTurn::Ended),
            Some(ReadAct::Stop) if leave => return Some(HeldTurn::Ended),
            Some(ReadAct::Stop | ReadAct::Cancel) => (Choice::Do(Act::Cancel, held.work.clone()), reader),
            Some(ReadAct::Resume) => (Choice::Do(Act::Resume, held.work.clone()), reader),
            Some(ReadAct::Status) => (Choice::Do(Act::Status, held.work.clone()), reader),
            Some(ReadAct::Noise) => (Choice::Do(Act::NotUs, None), reader),
            Some(ReadAct::Add | ReadAct::Answer) => (Choice::Do(Act::Correct, held.work.clone()), reader),
            // Anything else is no act on the held work: a command of its own.
            Some(_) => (Choice::Do(Act::New, None), reader),
            None => (choice, by),
        };
        let stop = || self.sense().intent(text, Some(lang)) == Some(Intent::Stop);
        let act = match choice {
            Choice::Do(act @ (Act::Resume | Act::Cancel | Act::Status), _) => act,
            // It holds already: a stop ends it, as «отмени» (fix 8 of the recheck of 21.12).
            Choice::Do(Act::Pause, _) => Act::Cancel,
            Choice::Do(act @ (Act::Empty | Act::Nod | Act::Quiet | Act::NotUs), _) => {
                steering.done(act);
                return Some(HeldTurn::Dropped);
            }
            Choice::Do(Act::Correct | Act::Add | Act::Insert, _) if in_session && meant => Act::Correct,
            // A stop of the work the session holds ends it; of one held out of the device's context it is told its state.
            _ if stop() && in_session && meant => Act::Cancel,
            _ if stop() => Act::Status,
            _ if !in_session || read.is_some() => return None,
            // No model read it (none chosen, or it failed): as before it, by the words' count (rule 3 of Б9). Words for
            // another work, or a hold out of the device's context: a command of their own (layer 2 of
            // docs/plans/continuous-talk-b9-fixes.md).
            _ if text.split_whitespace().count() >= 2 && !meant => return None,
            _ if text.split_whitespace().count() >= 2 => Act::Correct,
            _ => {
                steering.done(Act::Empty);
                return Some(HeldTurn::Dropped);
            }
        };
        steering.done(act);
        let said = self.act_on(origin, held.work.as_deref(), act, text, by).await?;
        let going = matches!(act, Act::Resume | Act::Correct)
            && held.work.as_deref().and_then(|id| self.talk.upgrade()?.works.get(id)).is_some_and(|work| work.going());
        Some(match act {
            Act::Cancel if leave => HeldTurn::Left(said),
            Act::Cancel => HeldTurn::Said(said, Some("stopped")),
            _ if going => HeldTurn::Went(said, held.work.clone().unwrap_or_default()),
            _ => HeldTurn::Said(said, None),
        })
    }

    /// The door's events of one phrase, said in its language.
    async fn answer(&self, phrase: &Phrase) -> Vec<What> {
        let lang = super::thinking::language_of(phrase);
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
        // The session's act `end` (М2 of docs/plans/continuous-talk-b9-fixes.md, fix 6 of the recheck of 21.12): the door's
        // `talk` off ends the ear's session; a work on the screen goes on or stays held as it is. The course's `pick`
        // says the act model read it.
        let left = |origin: &Origin, text: &str, said: String| {
            if let Some(talk) = self.talk.upgrade() {
                talk.picked(origin, text, super::address::Pick::nowhere("reader", "mode_end"));
            }
            tracing::info!(target: "talk", "the screen's phrase «{text}» ends the session");
            vec![
                line(said.clone()),
                What::Talk { on: false },
                What::End { outcome: Outcome::Answered, reason: None, said, ms: ms(), error: None },
            ]
        };
        let ended = |origin: &Origin, text: &str| left(origin, text, pack::of(&lang).talk.off.to_string());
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
        // Another's voice in the session (docs/plans/voices-apart.md) moves nothing on the screen: a TV's words began a
        // command, and went into the one that acts. Its «стоп» still stops.
        if origin.voice == Some(Voice::Other)
            && !matches!(self.sense().intent(text, Some(&lang)), Some(Intent::Stop | Intent::Cancel))
        {
            tracing::info!(target: "talk", "a phrase for the screen in another's voice: let go");
            return dropped();
        }
        let mut command = text.to_string();
        let mut next = false;
        if let Some(acting) = self.socket.acting() {
            // While a work acts, «Чутьё»'s `act` says what the phrase does to it (А3, Б9); a held screen work stands
            // beside it, for «продолжай».
            let held = self.socket.held();
            let channel = super::windows::Channel::of(&origin);
            let moment = self.moment_of(&phrase.place.device, channel, &acting, true, held.as_ref());
            let typed = origin.via == Via::Text;
            let (choice, steering) = Steering::ask(self.sense(), phrase, text, &lang, &moment, typed).await;
            let by = if steering.answer.by == sense::By::Words {
                super::acts::ActBy::Words
            } else {
                super::acts::ActBy::Small
            };
            // The words and the small model left it open: the act model reads it (М1 of
            // docs/plans/continuous-talk-b9-fixes.md), so noise never goes into the work (fix 28 of the recheck of 21.12:
            // «Ну это.» became a step of its plan), and a reply that does not answer the work's question asks it again
            // (fix 9: «Сука.» was taken for the answer).
            let read = match choice {
                Choice::None => self.read_act(phrase, &origin, text, &acting).await,
                _ => None,
            };
            let reader = super::acts::ActBy::Reader;
            let leave = read.is_some_and(|read| read.leave);
            let (choice, by) = match read.map(|read| read.act) {
                Some(ReadAct::End) => {
                    steering.done(Act::Quiet);
                    return ended(&origin, text);
                }
                Some(ReadAct::Noise) => {
                    steering.done(Act::NotUs);
                    return match self.question_of(&acting) {
                        Some(question) => {
                            tracing::info!(target: "talk", "the screen's phrase «{text}» does not answer the work's question: asked again");
                            answered(question, None)
                        }
                        None => dropped(),
                    };
                }
                Some(ReadAct::Stop) => (Choice::Do(Act::Pause, acting.work.clone()), reader),
                Some(ReadAct::Cancel) => (Choice::Do(Act::Cancel, acting.work.clone()), reader),
                Some(ReadAct::Status) => (Choice::Do(Act::Status, acting.work.clone()), reader),
                Some(ReadAct::Resume) => match held.as_ref().and_then(|held| held.work.clone()) {
                    Some(id) => (Choice::Do(Act::Resume, Some(id)), reader),
                    None => (choice, by),
                },
                _ => (choice, by),
            };
            match choice {
                // A sound, «э-э», a nod, our voice stopped while it acts: nothing goes into the work, nothing is said.
                Choice::Do(act @ (Act::Empty | Act::Nod | Act::Quiet | Act::NotUs), _) => {
                    steering.done(act);
                    return dropped();
                }
                // A stop by meaning holds the work where it is, to go on later; a cancel ends it (Б9, rule 2).
                Choice::Do(act @ (Act::Pause | Act::Cancel), _) => {
                    steering.done(act);
                    if let Some(said) = self.act_on(&origin, acting.work.as_deref(), act, "", by).await {
                        return if leave { left(&origin, text, said) } else { answered(said, Some("stopped")) };
                    }
                    let stopped = self.socket.stop(by);
                    if leave {
                        return ended(&origin, text);
                    }
                    if !stopped {
                        return dropped();
                    }
                    return answered(words.stopped.to_string(), Some("stopped"));
                }
                Choice::Do(Act::Status, _) => {
                    steering.done(Act::Status);
                    return answered(doing_line(words, &acting), None);
                }
                // «Продолжай» of a held screen work while another acts: one mouse, the one path says so (the owner's
                // check 80 of 20.12: it went into the acting command as words).
                Choice::Do(Act::Resume, Some(id)) if acting.work.as_deref() != Some(id.as_str()) => {
                    steering.done(Act::Resume);
                    return match self.act_on(&origin, Some(&id), Act::Resume, "", by).await {
                        Some(said) => answered(said, None),
                        None => dropped(),
                    };
                }
                // «Потом …»: the next command, queued after the one that acts.
                Choice::Do(Act::New, _) => {
                    steering.done(Act::New);
                    command = sense::act::rest(&steering.answer).unwrap_or_else(|| text.to_string());
                    next = true;
                }
                // Any other words are for the work, through the one way in for a person's words: the work's note and
                // `work.answer` in the course, as for every executor (layer 3 of docs/plans/continuous-talk-b9-fixes.md).
                _ => match self.words_into(&acting, &origin, text) {
                    Some(said) => {
                        steering.done(Act::Add);
                        return answered(said, Some("added"));
                    }
                    // It ended meanwhile: the words are a command of their own.
                    None => steering.done(Act::New),
                },
            }
        } else if let Some(held) = self.socket.held() {
            // A screen work is held: the phrase acts on it, and in the session it never begins a new one (rule 3).
            match self.to_held(phrase, &origin, text, &lang, &held).await {
                Some(HeldTurn::Dropped) => return dropped(),
                Some(HeldTurn::Ended) => return ended(&origin, text),
                Some(HeldTurn::Left(said)) => return left(&origin, text, said),
                Some(HeldTurn::Said(said, went)) => return answered(said, went),
                Some(HeldTurn::Went(said, id)) => {
                    let work = self.talk.upgrade().and_then(|talk| talk.works.get(&id));
                    return vec![
                        line(said.clone()),
                        What::Work {
                            work: id,
                            title: work.as_ref().map(|work| work.title.clone()),
                            state: work.as_ref().map(|work| work.state.as_str().to_string()),
                        },
                        What::End { outcome: Outcome::Answered, reason: None, said, ms: ms(), error: None },
                    ];
                }
                None => {}
            }
        } else if self.sense().window(text, Some(&lang)) == sense::Window::Close {
            // «Стоп», «спасибо» with nothing acting: nothing begins.
            if !self.socket.stop(super::acts::ActBy::Words) {
                return dropped();
            }
            return answered(words.stopped.to_string(), Some("stopped"));
        } else {
            // With nothing acting or held, a phrase with no task in it — a yes, a nod, a sound — begins nothing: «Чутьё»'s
            // act question, as everywhere (М1; fixes 7 and 25 of the recheck of 21.12: «Да.» after the key's tap and
            // «Угу.» in the session became screen works). The next phrase begins the work.
            let (typed, nothing) = (origin.via == Via::Text, Moment::default());
            let (choice, steering) = Steering::ask(self.sense(), phrase, text, &lang, &nothing, typed).await;
            if let Choice::Do(act @ (Act::Empty | Act::Nod | Act::Quiet | Act::NotUs), _) = choice {
                steering.done(act);
                return dropped();
            }
            // In the session, words the reflexes left open are read by the act model with the session's acts (М2, fix 6):
            // «отпусти экран» ends the session, noise begins nothing; a task for the screen begins its work.
            if matches!(choice, Choice::None) && in_session(phrase) {
                match self.read_act(phrase, &origin, text, &Acting::default()).await {
                    Some(Read { act: ReadAct::End, .. } | Read { leave: true, .. }) => {
                        steering.done(Act::Quiet);
                        return ended(&origin, text);
                    }
                    Some(Read { act: ReadAct::Noise, .. }) => {
                        steering.done(Act::NotUs);
                        return dropped();
                    }
                    // A stop, a cancel, «продолжай» with no work to act on: said so, and never a work of its own
                    // (finding 51 of docs/plans/continuous-talk-b9-fixes.md: «Останови работу» began one).
                    Some(Read { act: act @ (ReadAct::Stop | ReadAct::Cancel | ReadAct::Resume), .. }) => {
                        steering.done(if act == ReadAct::Resume { Act::Resume } else { Act::Cancel });
                        return answered(pack::of(&lang).work.say.nothing.to_string(), None);
                    }
                    _ => {}
                }
            }
        }
        // Said here by voice: the channel listens on after it (А2). Typed, from a station: no.
        let spoken_here =
            phrase.place.kind == Kind::Computer && phrase.place.device == super::COMPUTER && origin.via == Via::Voice;
        match self.socket.begin(origin, &command).await {
            // An instant command: done at once, and the screen shows it; its short answer (fix 12 of
            // docs/plans/continuous-talk-b9-fixes.md: «Открыто: «Заметки».»), none from a floor that gives none.
            Ok((said, id)) if id.is_empty() => {
                if said.trim().is_empty() {
                    return vec![What::End { outcome: Outcome::Answered, reason: None, said, ms: ms(), error: None }];
                }
                answered(said, None)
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
    use serde_json::json;

    use super::*;
    use crate::door::{Context, Opened, Place, To, Who};
    use crate::utils::time::now_ms;

    /// The floor as a test sees it: its answer, whether a work acts and what it does, whether stations may call and
    /// its lines are said, the commands it got, how often it was asked to listen on. Words added go through the layer.
    struct Socket {
        answer: Result<(String, String), String>,
        acting: std::sync::atomic::AtomicBool,
        doing: Acting,
        stations: bool,
        phones: bool,
        aloud: bool,
        got: std::sync::Mutex<Vec<String>>,
        listened: std::sync::atomic::AtomicUsize,
        /// A screen work held (docs/plans/continuous-talk-b9.md, step 1).
        held: std::sync::Mutex<Option<Acting>>,
    }

    impl TouchSocket for Socket {
        fn begin<'a>(&'a self, _origin: Origin, text: &'a str) -> BoxFuture<'a, Result<(String, String), String>> {
            self.got.lock().unwrap().push(text.to_string());
            Box::pin(std::future::ready(self.answer.clone()))
        }

        fn stop(&self, _by: super::super::acts::ActBy) -> bool {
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

        fn held(&self) -> Option<Acting> {
            self.held.lock().unwrap().clone()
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
            listened: Default::default(),
            held: Default::default(),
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
            lang_from: None,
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
        assert!(matches!(&whats[0], What::Say { text, .. } if text == "Начато: создать заметку."));
        assert!(matches!(&whats[1], What::Work { work, .. } if work == "w1"));
        assert!(matches!(&whats[2], What::End { outcome: Outcome::Answered, .. }));
    }

    /// Fix 12 of docs/plans/continuous-talk-b9-fixes.md (recheck 83): an instant command begins no work and says its
    /// short answer; a floor that gives none says nothing.
    #[test]
    fn an_instant_command_says_its_short_answer_and_begins_no_work() {
        let whats =
            thinking(Ok(("Открыто: «Заметки».".into(), String::new()))).said(&phrase(Kind::Computer, "открой заметки"));
        assert_eq!(whats.len(), 2, "{whats:?}");
        assert!(matches!(&whats[0], What::Say { text, .. } if text == "Открыто: «Заметки»."));
        assert!(
            matches!(&whats[1], What::End { outcome: Outcome::Answered, said, .. } if said == "Открыто: «Заметки».")
        );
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
        // Its name, the owner's word of 21.12: ScreenWave, as recognition writes it, in Latin or Cyrillic letters.
        assert_eq!(called("ScreenWave, открой почту"), Some("открой почту"));
        assert_eq!(called("Скринвейв, открой почту"), Some("открой почту"));
        assert_eq!(called("скрин вейв открой почту"), Some("открой почту"));
        assert_eq!(called("Screen wave: open Notes"), Some("open Notes"));
        assert_eq!(called("скрин сделай"), None, "«скрин» alone is a screenshot");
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

    /// While a work acts (docs/plans/continuous-talk.md, А3): «что делаешь?» is told its line and step; words go into
    /// it with «Хорошо.» — «спасибо» too — through the layer's one way in, as the work's notes and to its executor (layer
    /// 3 of docs/plans/continuous-talk-b9-fixes.md); «потом …» queues the rest as a command; «стоп» holds it.
    #[test]
    fn a_phrase_said_while_a_work_acts_steers_it() {
        let queued = "Сделаю на экране после текущей команды.";
        let (thinking, floor, layer, keeper, id) = with_layer_answer(false, Ok((queued.into(), "w2".into())));

        let status = thinking.said(&phrase(Kind::Computer, "что делаешь"));
        assert!(
            matches!(&status[0], What::Say { text, .. } if text == "Сейчас: Открываю письмо, шаг 3."),
            "{status:?}"
        );
        assert!(matches!(&status[1], What::End { outcome: Outcome::Answered, .. }));

        // One of the pack's words, never the same twice in a row (the owner's word of 18.12).
        let agreed = |text: &str| pack::of("ru").work.ack.contains(&text);
        let mut last = String::new();
        for words in ["нет, второе письмо", "спасибо"] {
            let added = thinking.said(&phrase(Kind::Computer, words));
            assert!(matches!(&added[0], What::Say { text, .. } if agreed(text) && *text != last), "{added:?}");
            assert!(matches!(&added[1], What::Went { to } if to == "added"));
            if let What::Say { text, .. } = &added[0] {
                last = text.clone();
            }
        }
        assert_eq!(*keeper.added.lock().unwrap(), ["нет, второе письмо", "спасибо"]);
        let notes: Vec<String> = layer.works.get(&id).unwrap().notes.iter().map(|note| note.text.clone()).collect();
        assert_eq!(notes, ["нет, второе письмо", "спасибо"], "the work keeps them for its plan");
        // A sound or «э-э» while it acts: nothing goes in, nothing is said.
        for nothing in ["…", "Э-э.", "ну вот"] {
            let let_go = thinking.said(&phrase(Kind::Computer, nothing));
            assert!(matches!(&let_go[..], [What::End { outcome: Outcome::Dropped, .. }]), "{nothing:?}: {let_go:?}");
        }
        assert_eq!(keeper.added.lock().unwrap().len(), 2, "nothing more went into the work");

        let next = thinking.said(&phrase(Kind::Computer, "потом открой почту"));
        assert!(matches!(&next[0], What::Say { text, .. } if text == queued));
        assert!(matches!(&next[1], What::Work { work, .. } if work == "w2"));
        assert!(matches!(&next[2], What::Went { to } if to == "queued"));
        assert_eq!(*floor.got.lock().unwrap(), ["открой почту"], "the words of «потом» are cut");

        let stop = thinking.said(&phrase(Kind::Computer, "стоп"));
        assert!(says(&stop, "На паузе: Письмо Ане."), "{stop:?}");
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Paused);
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
        assert!(matches!(&whats[0], What::Say { text, aloud: false, .. } if text == "Делаю на экране."), "{whats:?}");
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

    /// Layer 6 (the owner's check 83 of 20.12: «On screen, reply to the last mail in Mail.» went to the agent): a
    /// pack's optional words (articles, possessives) may be left out of its calls, and only of its own.
    #[test]
    fn a_call_matches_with_its_pack_s_optional_words_left_out() {
        let english = pack::of("en").screen;
        let optional = english.optional.expect("English names its optional words");
        let calls = || english.calls.iter().map(|call| (*call, optional)).collect::<Vec<_>>();
        let reply = Some("reply to the last mail in Mail.");
        assert_eq!(called_among("On screen, reply to the last mail in Mail.", calls()), reply);
        assert_eq!(called_among("on the screen reply to the last mail in Mail.", calls()), reply);
        assert_eq!(called_among("On my screen: reply to the last mail in Mail.", calls()), reply);
        assert_eq!(called_among("On computer open Notes", calls()), Some("open Notes"));
        assert_eq!(called_among("On my Mac open Notes", calls()), Some("open Notes"));
        assert_eq!(called_among("On screens open Notes", calls()), None, "a whole word only");
        assert_eq!(called_among("Onscreen keyboard", calls()), None);
        assert_eq!(called_by("On screen, reply", english.calls.to_vec()), None, "no optional words, none left out");
        assert_eq!(pack::of("ru").screen.optional, None, "Russian has none to leave out");
        assert_eq!(called_among("на экране открой почту", vec![("на экране", optional)]), Some("открой почту"));
    }

    /// A floor and the talk layer with one of its works going: the screen's work as the layer keeps it.
    fn with_layer(
        held: bool,
    ) -> (TouchThinking, Arc<Socket>, Arc<TalkLayer>, Arc<super::super::acts::tests::Keeper>, String) {
        with_layer_answer(held, Ok(("Начато.".into(), "w9".into())))
    }

    /// The same, the floor answering a new command with `answer`.
    fn with_layer_answer(
        held: bool,
        answer: Result<(String, String), String>,
    ) -> (TouchThinking, Arc<Socket>, Arc<TalkLayer>, Arc<super::super::acts::tests::Keeper>, String) {
        let (layer, keeper) = super::super::acts::tests::layer();
        let work = super::super::acts::tests::going(&layer, "Письмо Ане");
        // A work of the screen, as the hand on the screen makes it: its lines are the short ones (`said_taken`).
        layer.works.update(&work.id, |work| work.kind = super::super::works::TOUCH.to_string()).unwrap();
        let doing =
            Acting { work: Some(work.id.clone()), line: Some("Открываю письмо…".into()), steps: 2 };
        let socket = Socket { acting: (!held).into(), doing: doing.clone(), ..socket(answer) };
        if held {
            layer.pause_work(&work.id, "t", false).unwrap();
            *socket.held.lock().unwrap() = Some(doing);
        }
        let socket = Arc::new(socket);
        let thinking = TouchThinking { socket: socket.clone(), talk: Arc::downgrade(&layer) };
        (thinking, socket, layer, keeper, work.id)
    }

    fn in_session(text: &str) -> Phrase {
        Phrase { opened: Opened::Window, ..phrase(Kind::Computer, text) }
    }

    fn says(whats: &[What], line: &str) -> bool {
        matches!(&whats[0], What::Say { text, .. } if text == line)
    }

    /// Б9, rule 2: a stop by meaning holds the screen work where it is; a cancel ends it.
    #[test]
    fn a_stop_holds_the_screen_work_and_a_cancel_ends_it() {
        let (thinking, _floor, layer, keeper, id) = with_layer(false);
        let whats = thinking.said(&phrase(Kind::Computer, "стоп"));
        assert!(says(&whats, "На паузе: Письмо Ане."), "{whats:?}");
        assert!(matches!(&whats[1], What::Went { to } if to == "stopped"));
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Paused, "held, not ended");
        assert_eq!(*keeper.paused.lock().unwrap(), std::slice::from_ref(&id));

        let (thinking, _floor, layer, keeper, id) = with_layer(false);
        let whats = thinking.said(&phrase(Kind::Computer, "отмени"));
        assert!(says(&whats, "Отменено: Письмо Ане."), "{whats:?}");
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Stopped);
        assert!(keeper.paused.lock().unwrap().is_empty());
    }

    /// Б9, rule 3: while a screen work is held, a phrase in the session acts on it and never begins a new work.
    #[test]
    fn in_the_session_a_held_screen_work_takes_the_phrases() {
        let (thinking, floor, layer, keeper, id) = with_layer(true);
        // «Как там?»: it is held.
        assert!(says(&thinking.said(&in_session("как там")), "На паузе: Письмо Ане."));
        // A nod, a sound, one unknown word: let go.
        for text in ["угу", "э-э", "абракадабра"] {
            let whats = thinking.said(&in_session(text));
            assert!(matches!(&whats[0], What::End { outcome: Outcome::Dropped, .. }), "{text}: {whats:?}");
        }
        // Words that change it: it goes on with them, and the session waits for it again.
        let whats = thinking.said(&in_session("нет, на последнее письмо"));
        assert!(says(&whats, "Продолжаю: Письмо Ане."), "{whats:?}");
        assert!(matches!(&whats[1], What::Work { work, .. } if *work == id));
        assert_eq!(*keeper.went_on.lock().unwrap(), [(id.clone(), Some("нет, на последнее письмо".to_string()))]);
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Working);
        assert!(floor.got.lock().unwrap().is_empty(), "no new work began");
    }

    /// Fix 8 of the recheck of 21.12: «Стоп» held the screen work, «Останови» said its state again, and «Останови
    /// работу», read by no reflex, corrected it and it went on. A stop said to a held work ends it: by the words, and by
    /// the act model when the words leave it open.
    #[tokio::test]
    async fn a_stop_said_to_a_held_screen_work_ends_it() {
        let (thinking, floor, layer, keeper, id) = with_layer(true);
        let whats = thinking.answer(&in_session("стоп")).await;
        assert!(says(&whats, "Отменено: Письмо Ане."), "{whats:?}");
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Stopped);
        assert!(keeper.went_on.lock().unwrap().is_empty() && floor.got.lock().unwrap().is_empty());

        let (thinking, floor, layer, keeper, id) = with_layer(true);
        let _model = with_reader(&layer, json!({ "act": "stop" }));
        let whats = thinking.answer(&in_session("останови работу")).await;
        assert!(says(&whats, "Отменено: Письмо Ане."), "{whats:?}");
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Stopped, "ended, never resumed");
        assert!(keeper.went_on.lock().unwrap().is_empty(), "no words went on with it");
        assert!(floor.got.lock().unwrap().is_empty(), "no new work");
    }

    /// Finding 51 of docs/plans/continuous-talk-b9-fixes.md: «Останови работу» with its work cancelled already began a
    /// screen work of that name. With nothing to act on a stop, a cancel and a resume say so and begin nothing.
    #[tokio::test]
    async fn a_stop_with_no_screen_work_says_so_and_begins_none() {
        for act in ["stop", "cancel", "resume"] {
            let (thinking, floor, layer, _keeper, _id) = with_layer(true);
            *floor.held.lock().unwrap() = None;
            let _model = with_reader(&layer, json!({ "act": act }));
            let whats = thinking.answer(&in_session("останови работу")).await;
            assert!(says(&whats, "Сейчас в работе ничего нет."), "{act}: {whats:?}");
            assert!(floor.got.lock().unwrap().is_empty(), "{act}: no new work");
        }
    }

    /// The act model on the seat «Чутьё» reading every phrase as `reading`; the dialog is kept with the test (the
    /// reader holds it weakly).
    fn with_reader(layer: &Arc<TalkLayer>, reading: serde_json::Value) -> Arc<crate::dialog::DialogService> {
        use crate::dialog::dialog_service::tests::{scripted, words};
        let answer = reading.to_string();
        let (_model, dialog) = scripted(Box::new(move |_, _| words(&answer)));
        layer.set_reader(super::super::reader::Reader::new(layer, &dialog));
        dialog
    }

    /// Fixes 7 and 25 of the recheck of 21.12: «Да.» after the key's tap and «Угу.» in the session began screen works
    /// titled so. With nothing on the screen a phrase with no task in it begins nothing; the next phrase does.
    #[test]
    fn a_yes_or_a_nod_with_nothing_on_the_screen_begins_nothing() {
        let (thinking, floor) = with(socket(Ok(("Начато.".into(), "w9".into()))));
        for text in ["Да.", "Угу.", "э-э"] {
            let whats = thinking.said(&in_session(text));
            assert!(matches!(&whats[0], What::End { outcome: Outcome::Dropped, .. }), "{text}: {whats:?}");
        }
        assert!(floor.got.lock().unwrap().is_empty(), "no work began");
        let whats = thinking.said(&in_session("Открой заметки и напиши список покупок"));
        assert!(matches!(&whats[1], What::Work { work, .. } if work == "w9"), "{whats:?}");
        assert_eq!(*floor.got.lock().unwrap(), ["Открой заметки и напиши список покупок"]);
    }

    /// Fix 28 of the recheck of 21.12: «Ну это.» said while a screen work acted got «Добавлю» and became a step of its
    /// plan. What the act model reads as noise never goes into the work.
    #[tokio::test]
    async fn noise_while_a_screen_work_acts_never_goes_into_it() {
        let (thinking, floor, layer, keeper, _id) = with_layer(false);
        let _model = with_reader(&layer, json!({ "act": "noise" }));
        let whats = thinking.answer(&in_session("Ну это.")).await;
        assert!(matches!(&whats[0], What::End { outcome: Outcome::Dropped, .. }), "{whats:?}");
        assert!(keeper.added.lock().unwrap().is_empty(), "nothing went into the work");
        assert!(floor.got.lock().unwrap().is_empty());

        // Words for it go in, with a word at once.
        let (thinking, _floor, layer, keeper, _id) = with_layer(false);
        let _model = with_reader(&layer, json!({ "act": "add" }));
        let whats = thinking.answer(&in_session("нет, на второе письмо")).await;
        assert!(matches!(&whats[1], What::Went { to } if to == "added"), "{whats:?}");
        assert_eq!(*keeper.added.lock().unwrap(), ["нет, на второе письмо"]);
    }

    /// «Различать голоса» (docs/plans/voices-apart.md): a TV's words in the session neither go into the work on the
    /// screen nor begin one, whatever they say; a stop in any voice stops.
    #[test]
    fn another_s_voice_moves_nothing_on_the_screen_but_stops_it() {
        let other = |text: &str| {
            let mut phrase = in_session(text);
            phrase.who.voice = Some(door::Voice::Other);
            phrase
        };
        let (thinking, _floor, layer, keeper, id) = with_layer(false);
        let whats = thinking.said(&other("нет, на второе письмо"));
        assert!(matches!(&whats[0], What::End { outcome: Outcome::Dropped, .. }), "{whats:?}");
        assert!(keeper.added.lock().unwrap().is_empty());
        thinking.said(&other("стоп"));
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Paused);

        let (thinking, floor) = with(socket(Ok(("Начато.".into(), "w9".into()))));
        thinking.said(&other("Открой заметки и напиши список покупок"));
        assert!(floor.got.lock().unwrap().is_empty(), "no work began");
    }

    /// Fix 9 of the recheck of 21.12: while the screen work asked «Что записать в список покупок?», «Сука.» was taken
    /// for the answer («Ясно»). A reply that does not answer the work's question asks it again, and nothing goes in.
    #[tokio::test]
    async fn a_reply_that_does_not_answer_the_screen_work_s_question_asks_it_again() {
        let (thinking, _floor, layer, keeper, id) = with_layer(false);
        let asked = "Что записать в список покупок?";
        let question = serde_json::from_value(json!({ "text": asked, "until": now_ms() + 60_000 })).unwrap();
        layer.works.rewrite(&id, |work| work.question = Some(question));
        let _model = with_reader(&layer, json!({ "act": "noise" }));
        let whats = thinking.answer(&in_session("Сука.")).await;
        assert!(says(&whats, asked), "{whats:?}");
        assert!(keeper.added.lock().unwrap().is_empty(), "no answer went in");
    }

    /// Fix 6 of the recheck of 21.12 (М2): ScreenWave's session is a mode with its acts; «Отпусти экран» is read by the
    /// act model as the session's act, in any words: the door's `talk` off ends the ear's session, and the work on
    /// the screen goes on, or stays held, as it is. Said by the key's hold, not in the session, `end` is not offered.
    #[tokio::test]
    async fn words_that_end_the_screen_s_session_end_it_and_leave_the_work() {
        let ends = |whats: &[What]| whats.iter().any(|what| matches!(what, What::Talk { on: false }));
        for held in [false, true] {
            let (thinking, floor, layer, keeper, id) = with_layer(held);
            let _model = with_reader(&layer, json!({ "act": "end" }));
            let whats = thinking.answer(&in_session("Можешь больше не слушать")).await;
            assert!(ends(&whats), "{whats:?}");
            assert!(says(&whats, pack::of("ru").talk.off), "{whats:?}");
            assert!(keeper.added.lock().unwrap().is_empty(), "nothing went into the work");
            assert!(floor.got.lock().unwrap().is_empty(), "no new command");
            let state = layer.works.get(&id).unwrap().state;
            assert_eq!(state, if held { WorkState::Paused } else { WorkState::Working }, "the work as it was");
        }
        // With nothing on the screen.
        let empty = |reading: serde_json::Value| {
            let (layer, _keeper) = super::super::acts::tests::layer();
            let socket = Arc::new(socket(Ok(("Начато.".into(), "w9".into()))));
            let model = with_reader(&layer, reading);
            let thinking = TouchThinking { socket: socket.clone(), talk: Arc::downgrade(&layer) };
            (thinking, socket, layer, model)
        };
        let (thinking, socket, _layer, _model) = empty(json!({ "act": "end" }));
        let whats = thinking.answer(&in_session("Можешь больше не слушать")).await;
        assert!(ends(&whats), "{whats:?}");
        assert!(socket.got.lock().unwrap().is_empty(), "no work began");
        // A task for the screen begins its work.
        let (thinking, _socket, _layer, _model) = empty(json!({ "act": "talk" }));
        let whats = thinking.answer(&in_session("Открой календарь")).await;
        assert!(!ends(&whats) && matches!(&whats[1], What::Work { work, .. } if work == "w9"), "{whats:?}");
        assert!(screen_told(None, true).contains("A mode is on here: ScreenWave's session"));
        assert!(!screen_told(None, false).contains("A mode is on here"));
    }

    /// Fix 37 of docs/plans/continuous-talk-b9-fixes.md: «Отпусти, отмени, отпусти экран» ended only the listening, and
    /// the work went on clicking. Letting go of the screen holds the work and ends the session; with a cancel the work
    /// ends too. By the key's hold there is no session to end.
    #[tokio::test]
    async fn letting_go_of_the_screen_holds_or_cancels_the_work_and_ends_the_session() {
        let ends = |whats: &[What]| whats.iter().any(|what| matches!(what, What::Talk { on: false }));
        let off = pack::of("ru").talk.off;
        for (held, act, state, said) in [
            (false, "stop", WorkState::Paused, "На паузе: Письмо Ане."),
            (false, "cancel", WorkState::Stopped, "Отменено: Письмо Ане."),
            (true, "stop", WorkState::Paused, off),
            (true, "cancel", WorkState::Stopped, "Отменено: Письмо Ане."),
        ] {
            let (thinking, floor, layer, _keeper, id) = with_layer(held);
            let _model = with_reader(&layer, json!({ "act": act, "leave": true }));
            let whats = thinking.answer(&in_session("Всё, отпусти экран")).await;
            assert!(ends(&whats) && says(&whats, said), "{held} {act}: {whats:?}");
            assert_eq!(layer.works.get(&id).unwrap().state, state, "{held} {act}");
            assert!(floor.got.lock().unwrap().is_empty(), "no new command");
        }
        // Only the work: the session stands.
        let (thinking, _floor, layer, _keeper, id) = with_layer(false);
        let _model = with_reader(&layer, json!({ "act": "stop" }));
        assert!(!ends(&thinking.answer(&in_session("Подержи пока это")).await));
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Paused);

        let leave = |modes: &[&modes::Mode]| {
            super::super::reader::read_tool_in(modes).parameters["properties"]["leave"].is_object()
        };
        assert!(leave(&[&modes::SCREEN]) && !leave(&[&modes::TALK]) && !leave(&[]));
    }

    /// Layer 2 of docs/plans/continuous-talk-b9-fixes.md: «продолжай» of a held screen work while another acts is the
    /// one-mouse line, never words for the one that acts (the owner's check 80 of 20.12).
    #[test]
    fn a_resume_of_a_held_screen_work_while_another_acts_says_one_mouse() {
        let busy = pack::of("ru").screen.busy.to_string();
        let keeper = super::super::acts::tests::Keeper { busy: Some(busy.clone()), ..Default::default() };
        let (layer, keeper) = super::super::acts::tests::layer_with(keeper);
        let acting = super::super::acts::tests::going(&layer, "Письмо Ане");
        let held = super::super::acts::tests::going(&layer, "Отчёт за неделю");
        layer.pause_work(&held.id, "t", false).unwrap();
        let doing =
            Acting { work: Some(acting.id.clone()), line: Some("Открываю письмо…".into()), steps: 2 };
        let socket = Socket { acting: true.into(), doing, ..socket(Ok(("Начато.".into(), "w9".into()))) };
        *socket.held.lock().unwrap() = Some(Acting { work: Some(held.id.clone()), line: None, steps: 1 });
        let socket = Arc::new(socket);
        let thinking = TouchThinking { socket: socket.clone(), talk: Arc::downgrade(&layer) };
        let whats = thinking.said(&phrase(Kind::Computer, "продолжай"));
        assert!(says(&whats, &busy), "{whats:?}");
        assert!(keeper.added.lock().unwrap().is_empty(), "no words for the one that acts");
        assert_eq!(layer.works.get(&held.id).unwrap().state, WorkState::Paused, "still held");
        assert!(socket.got.lock().unwrap().is_empty(), "no new command");
    }

    /// Layer 2: words in the session correct the hold the focus means. A hold out of the device's context, or one
    /// beside a work that ended a moment ago, is not woken: the words are a command of their own (the owner's checks
    /// 96 and 97 of 20.12: words said as a screen work ended corrected one held 2.5 hours before).
    #[test]
    fn words_in_the_session_correct_only_the_hold_the_focus_means() {
        let long_ago = now_ms() - 40 * 60_000;
        let (thinking, floor, layer, keeper, id) = with_layer(true);
        layer.works.rewrite(&id, |work| {
            work.started_at = long_ago;
            work.updated_at = long_ago;
        });
        layer.talked_about.lock().unwrap().clear();
        let whats = thinking.said(&in_session("открой лучше календарь"));
        assert!(matches!(&whats[1], What::Work { work, .. } if work == "w9"), "a command of its own: {whats:?}");
        assert_eq!(*floor.got.lock().unwrap(), ["открой лучше календарь"]);
        assert!(keeper.went_on.lock().unwrap().is_empty(), "the old hold is not woken");
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Paused);

        // Held five minutes ago, the only hold: the session's words are for it (Б9, rule 3) ...
        let before = now_ms() - 5 * 60_000;
        let (thinking, floor, layer, keeper, id) = with_layer(true);
        layer.works.rewrite(&id, |work| {
            work.started_at = before;
            work.updated_at = before;
        });
        layer.talked_about.lock().unwrap().clear();
        let whats = thinking.said(&in_session("нет, на последнее письмо"));
        assert!(says(&whats, "Продолжаю: Письмо Ане."), "{whats:?}");
        assert!(floor.got.lock().unwrap().is_empty());
        let _ = keeper;
        // ... but not when another screen work ended a moment ago: the words were for that one.
        let (thinking, floor, layer, keeper, id) = with_layer(true);
        layer.works.rewrite(&id, |work| {
            work.started_at = before;
            work.updated_at = before;
        });
        layer.talked_about.lock().unwrap().clear();
        let ended = super::super::acts::tests::going(&layer, "Заметка о встрече");
        layer.works.update(&ended.id, |work| work.state = WorkState::Done);
        let whats = thinking.said(&in_session("и добавь время встречи"));
        assert!(matches!(&whats[1], What::Work { work, .. } if work == "w9"), "a command of its own: {whats:?}");
        assert_eq!(*floor.got.lock().unwrap(), ["и добавь время встречи"]);
        assert!(keeper.went_on.lock().unwrap().is_empty());
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Paused);
    }

    #[test]
    fn a_held_screen_work_goes_on_or_is_cancelled_by_any_opening_and_the_key_begins_a_new_command() {
        let (thinking, floor, layer, keeper, id) = with_layer(true);
        let whats = thinking.said(&phrase(Kind::Computer, "продолжай"));
        assert!(says(&whats, "Продолжаю: Письмо Ане."), "{whats:?}");
        assert_eq!(*keeper.went_on.lock().unwrap(), [(id.clone(), None)]);
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Working);

        let (thinking, floor_two, layer, _keeper, id) = with_layer(true);
        let whats = thinking.said(&phrase(Kind::Computer, "отмени"));
        assert!(says(&whats, "Отменено: Письмо Ане."), "{whats:?}");
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Stopped);
        // By the key, other words are a new command: the held one waits.
        let (thinking, floor_three, layer, _keeper, id) = with_layer(true);
        let whats = thinking.said(&phrase(Kind::Computer, "открой почту"));
        assert!(matches!(&whats[1], What::Work { work, .. } if work == "w9"), "{whats:?}");
        assert_eq!(*floor_three.got.lock().unwrap(), ["открой почту"]);
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Paused);
        assert!(floor.got.lock().unwrap().is_empty() && floor_two.got.lock().unwrap().is_empty());
    }

    /// The owner's choice А2 of 21.12: the key's tap opens ScreenWave's session, a mode, so its first phrase corrects
    /// the held work the focus means, as the session's later ones do; the key's hold is one command, a new work.
    #[test]
    fn the_first_phrase_after_the_keys_tap_corrects_the_held_work() {
        let tapped = |text: &str| Phrase {
            context: Context { session: true, ..Context::default() },
            ..phrase(Kind::Computer, text)
        };
        let (thinking, floor, layer, keeper, id) = with_layer(true);
        let whats = thinking.said(&tapped("нет, на второе письмо"));
        assert!(says(&whats, "Продолжаю: Письмо Ане."), "{whats:?}");
        assert_eq!(*keeper.went_on.lock().unwrap(), [(id.clone(), Some("нет, на второе письмо".to_string()))]);
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Working);
        assert!(floor.got.lock().unwrap().is_empty(), "no new work began");

        // The hold: a new command, the held work waits.
        let (thinking, floor, layer, keeper, id) = with_layer(true);
        let whats = thinking.said(&phrase(Kind::Computer, "нет, на второе письмо"));
        assert!(matches!(&whats[1], What::Work { work, .. } if work == "w9"), "{whats:?}");
        assert_eq!(*floor.got.lock().unwrap(), ["нет, на второе письмо"]);
        assert!(keeper.went_on.lock().unwrap().is_empty());
        assert_eq!(layer.works.get(&id).unwrap().state, WorkState::Paused);
    }
}
