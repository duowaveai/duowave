//! A person's «да» to a dangerous question (docs/plans/dangerous-yes.md): whether it is about this question, whether it
//! counts from where it came, and what words mean one. A tap, a typed «да» and a said one all come here, and nothing
//! else decides it. The rule itself is `core::danger::counts`.
//!
//! - **The question:** a tap names it by its id; words answer the one that was open at their device when they came in
//!   (`phrase_came`): a model may think over a phrase while another question takes its place.
//! - **At the computer** a voice counts while its question is on the screen whole and nothing sounds: the screens say
//!   what they show (`asks_shown`), the desktop says whether another program plays (`set_quiet`).
//! - **Words** are read by the language pack first (`read`): a refusal, a bare yes, or a yes that names the act. What
//!   the pack does not know goes to «Чутьё» (thinking/allow.rs), which makes a yes but never out of a refusal.
//! - **Nobody else makes a yes:** the reader's and the face's word for one is not taken (reader.rs).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{json, Value};

use super::asked::{self, Kind};
use super::origin::{Origin, Via};
use super::pack::{self, fill, ActWords, Pack};
use super::ready::Answer;
use super::works::{Question, Work};
use super::TalkLayer;
use crate::core::danger::{counts, counts_said, Counts, Danger, Place, Quiet, Why, YesFrom};
use crate::platform::http::ApiError;

/// A screen's word about the question it shows is good this long: it says it again while it stands there, and a page
/// that is gone stops saying it.
const SHOWN_FOR: Duration = Duration::from_secs(5);
/// What a phrase came to is kept this long: longer than any turn.
const CAME_KEPT: Duration = Duration::from_secs(600);

/// What a dangerous question asks for: a kind of danger, or one of the two money questions with words of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Of(Danger),
    /// «Запуск платный: … Запускать?»
    Run,
    /// «Бюджет кончился: добавить ещё или остановить?»
    Raise,
}

impl Act {
    pub fn danger(self) -> Danger {
        match self {
            Act::Of(danger) => danger,
            Act::Run | Act::Raise => Danger::Money,
        }
    }

    /// The act as «Чутьё» is told it, and as its check set names it.
    pub fn as_str(self) -> &'static str {
        match self {
            Act::Of(danger) => danger.as_str(),
            Act::Run => "run",
            Act::Raise => "raise",
        }
    }

    pub fn words(self, pack: &Pack) -> &ActWords {
        let allow = &pack.work.allow;
        match self {
            Act::Of(Danger::Money) => &allow.money,
            Act::Of(Danger::Delete) => &allow.delete,
            Act::Of(Danger::Outside) => &allow.outside,
            Act::Of(Danger::Locks) => &allow.locks,
            Act::Of(Danger::Camera) => &allow.camera,
            Act::Of(Danger::Access) => &allow.access,
            Act::Of(Danger::Command) => &allow.command,
            Act::Of(Danger::Computer) => &allow.computer,
            Act::Run => &allow.run,
            Act::Raise => &allow.raise,
        }
    }

    /// An act by its name; None: nobody's.
    pub fn parse(name: &str) -> Option<Act> {
        Act::all().find(|act| act.as_str() == name)
    }

    /// The act as a model that reads the yes is told it: ours, and the same for every question of the kind.
    pub fn told(self) -> &'static str {
        match self {
            Act::Of(Danger::Money) => "a payment: money is paid for something",
            Act::Of(Danger::Delete) => "a deletion: something is deleted for good",
            Act::Of(Danger::Outside) => "a sending: a message, a letter or a post goes out to other people",
            Act::Of(Danger::Locks) => "a lock: a door, a gate, a lock or an alarm is opened, closed or switched",
            Act::Of(Danger::Camera) => "a camera or a microphone: it is switched on, or something is recorded",
            Act::Of(Danger::Access) => "an access: somebody or something is given access, a key or rights",
            Act::Of(Danger::Command) => "a command: an agent runs a command in its own place",
            Act::Of(Danger::Computer) => "a command on this very computer: a program is run or controlled on it",
            Act::Run => "a paid run: a service that costs money is started",
            Act::Raise => "more money for a task: its budget is spent, and more is added so that it goes on",
        }
    }

    /// Every act there is.
    pub fn all() -> impl Iterator<Item = Act> {
        crate::core::danger::ALL_DANGERS.iter().copied().map(Act::Of).chain([Act::Run, Act::Raise])
    }
}

/// What a phrase does to the open dangerous question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read {
    /// A yes that names the act: «да, оплати».
    Allow,
    /// A yes that names nothing: «ну давай».
    Bare,
    Refuse,
    /// The pack does not know it.
    Unsure,
}

fn tokens(text: &str) -> Vec<String> {
    let plain = super::rules::words_of(&crate::skills::text::normalize(text));
    plain.split_whitespace().map(str::to_string).collect()
}

/// A list of the pack as words, entry by entry.
type Entries = Arc<Vec<Vec<String>>>;

/// A pack's list with its entries in words, made once: a pack's words never leave the memory.
fn entries(list: &'static [&'static str]) -> Entries {
    static MADE: LazyLock<Mutex<HashMap<(usize, usize), Entries>>> = LazyLock::new(Mutex::default);
    locked(&MADE)
        .entry((list.as_ptr() as usize, list.len()))
        .or_insert_with(|| Arc::new(list.iter().map(|entry| tokens(entry)).filter(|entry| !entry.is_empty()).collect()))
        .clone()
}

/// The same for a pack's pattern; None: it is no pattern.
fn pattern(text: &'static str) -> Option<Regex> {
    static MADE: LazyLock<Mutex<HashMap<&'static str, Option<Regex>>>> = LazyLock::new(Mutex::default);
    locked(&MADE).entry(text).or_insert_with(|| Regex::new(text).ok()).clone()
}

/// How many words of `said` from `at` on an entry of the list takes; the longest one.
fn taken(said: &[String], at: usize, list: &[Vec<String>]) -> usize {
    list.iter().filter(|entry| said[at..].starts_with(entry)).map(Vec::len).max().unwrap_or(0)
}

/// The pack reads a phrase said to a question about `act`: only one made of the pack's words whole. A refusal goes
/// first and is final: a «не» anywhere in such a phrase, or a word of stopping anywhere in any.
pub fn read(pack: &Pack, act: Act, text: &str) -> Read {
    let said = tokens(text);
    let plain = said.join(" ");
    let answers = &pack.work.rules.answers;
    let any =
        |patterns: &[&'static str]| patterns.iter().any(|text| pattern(text).is_some_and(|rule| rule.is_match(&plain)));
    if said.is_empty() {
        return Read::Unsure;
    }
    if any(answers.no) || any(answers.stop) || any(answers.halt) {
        return Read::Refuse;
    }
    let allow = &pack.work.allow;
    // The longest wins, and of two as long the refusal: «не надо» is one, whatever «надо» is.
    let lists = [allow.no, act.words(pack).words, allow.yes, allow.beside].map(entries);
    let (mut yes, mut no, mut named, mut at) = (false, false, false, 0);
    while at < said.len() {
        let found = lists.each_ref().map(|list| taken(&said, at, list));
        let longest = found.into_iter().max().unwrap_or(0);
        if longest == 0 {
            return if any(answers.drop) && !named { Read::Refuse } else { Read::Unsure };
        }
        match found.iter().position(|length| *length == longest) {
            Some(0) => no = true,
            Some(1) => named = true,
            Some(2) => yes = true,
            _ => {}
        }
        at += longest;
    }
    match (no, named, yes) {
        (true, _, _) => Read::Refuse,
        (_, true, _) => Read::Allow,
        (_, _, true) => Read::Bare,
        _ => Read::Unsure,
    }
}

/// Whether a phrase the pack does not know may still be a yes: it has a word of one, or it is short.
pub fn near(pack: &Pack, act: Act, text: &str) -> bool {
    let said = tokens(text).len();
    said > 0 && (said <= SHORT || agrees_somewhere(pack, act, text))
}

/// Whether a word of agreeing, or of this act, is anywhere in it.
pub fn agrees_somewhere(pack: &Pack, act: Act, text: &str) -> bool {
    let said = tokens(text);
    let lists = [act.words(pack).words, pack.work.allow.yes].map(entries);
    (0..said.len()).any(|at| lists.iter().any(|list| taken(&said, at, list) > 0))
}

/// Whether the words a model says it read stand in the phrase, one after another: else it made them up.
pub fn stands_in(piece: &str, text: &str) -> bool {
    let (piece, said) = (tokens(piece), tokens(text));
    !piece.is_empty() && said.windows(piece.len()).any(|words| words == piece)
}

/// Whether words only agree and name nothing: «ну давай».
pub fn only_agrees(pack: &Pack, words: &str) -> bool {
    let said = tokens(words);
    let lists = [pack.work.allow.yes, pack.work.allow.beside].map(entries);
    let mut at = 0;
    while at < said.len() {
        match lists.iter().map(|list| taken(&said, at, list)).max() {
            Some(words) if words > 0 => at += words,
            _ => return false,
        }
    }
    true
}

/// A digit of the home's languages as an ordinary one: «৫» is 5.
fn digit(sign: char) -> Option<char> {
    let zeros = ['0', '\u{660}', '\u{6f0}', '\u{966}', '\u{9e6}'];
    let value = zeros.iter().find_map(|zero| (sign as u32).checked_sub(*zero as u32).filter(|value| *value < 10))?;
    char::from_digit(value, 10)
}

/// The numbers of a text, each as its digits: «3 490,00 ₽» is one, 3490, and «12,90» is 12.90. What stands between
/// two digits is inside one number when three digits follow it (thousands), or, for a point or a comma, one or two
/// (a fraction, which ends it). «1,49,000» is counted as India writes it.
fn numbers(text: &str) -> Vec<String> {
    let signs: Vec<char> = text.chars().collect();
    let digits_at = |at: usize| signs[at.min(signs.len())..].iter().map_while(|sign| digit(*sign)).collect::<String>();
    let mut found = Vec::new();
    let mut at = 0;
    while at < signs.len() {
        let mut number = digits_at(at);
        if number.is_empty() {
            at += 1;
            continue;
        }
        at += number.len();
        while let Some(sign) = signs.get(at) {
            let next = digits_at(at + 1);
            let point = matches!(sign, '.' | ',');
            let lakh =
                *sign == ',' && next.len() == 2 && signs.get(at + 3) == Some(&',') && digits_at(at + 4).len() > 1;
            if lakh {
                number.push_str(&next);
                at += 3;
            } else if (point || matches!(sign, ' ' | '\u{a0}' | '\u{202f}' | '’' | '\'')) && next.len() == 3 {
                number.push_str(&next);
                at += 1 + next.len();
            } else if point && matches!(next.len(), 1 | 2) {
                at += 1 + next.len();
                if next.chars().any(|digit| digit != '0') {
                    number.push('.');
                    number.push_str(next.trim_end_matches('0'));
                }
                break;
            } else {
                break;
            }
        }
        found.push(number);
    }
    found
}

/// Whether the person said a number that is not the question's sum: «да, оплати тысячу» to 3 490 ₽ is no yes to it. A
/// number said to a question that has no sum is another one too.
pub fn other_sum(text: &str, sum: Option<&str>) -> bool {
    let its = sum.map(numbers).unwrap_or_default();
    numbers(text).iter().any(|said| !its.contains(said))
}

/// The sum of a payment as the card shows it: only a number and the name of its money, so no sentence of the one who
/// asks goes with it.
pub fn sum_of(question: &Question) -> Option<&str> {
    let sum = question.sheet.as_ref()?.get("total")?.get("sum")?.as_str()?.trim();
    is_sum(sum).then_some(sum)
}

fn is_sum(sum: &str) -> bool {
    let word = |word: &str| word.chars().filter(|sign| sign.is_alphabetic()).count() <= 4;
    sum.chars().count() <= 24
        && sum.chars().any(|sign| sign.is_numeric())
        && sum.split_whitespace().all(word)
        && sum.split_whitespace().filter(|piece| piece.chars().any(char::is_alphabetic)).count() <= 1
}

/// A phrase of so many words may be a yes in words the pack has not.
const SHORT: usize = 4;

/// The pack's own words are read as they are meant: what it tells the person to say for each act names that act, its
/// first yes names nothing, its first no refuses, and a no before the act's word refuses it.
pub(super) fn checked(pack: &Pack) -> Result<(), String> {
    let allow = &pack.work.allow;
    let first = |list: &[&'static str], path: &str| list.first().copied().ok_or(format!("work.allow.{path}: empty"));
    let (yes, no) = (first(allow.yes, "yes")?, first(allow.no, "no")?);
    for act in Act::all() {
        let words = act.words(pack);
        let word = first(words.words, act.as_str())?;
        for (said, meant) in [
            (words.say.to_string(), Read::Allow),
            (word.to_string(), Read::Allow),
            (yes.to_string(), Read::Bare),
            (no.to_string(), Read::Refuse),
            (format!("{yes} {no} {word}"), Read::Refuse),
        ] {
            let read = read(pack, act, &said);
            if read != meant {
                return Err(format!("work.allow.{}: «{said}» is read as {read:?}, not {meant:?}", act.as_str()));
            }
        }
    }
    Ok(())
}

/// Who read a yes that names the act.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// The language pack's words.
    Words,
    /// A decision model.
    Small,
    /// The fast model on the seat «Чутьё».
    Model,
}

impl By {
    /// For the event log.
    pub fn as_str(self) -> &'static str {
        match self {
            By::Words => "words",
            By::Small => "small",
            By::Model => "model",
        }
    }
}

/// A yes as it was given.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Yes {
    /// It named the act, and who read it so.
    pub named: Option<By>,
    /// «Всегда можно»: more than this one act.
    pub always: bool,
}

/// Why a yes did not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotCounted {
    /// It answers another question than the one that stands there.
    Closed,
    /// The rule: what is missing.
    Rule(Counts),
    /// «Всегда можно» from anywhere but the window.
    Always,
}

impl NotCounted {
    /// For the event log.
    fn why(self) -> &'static str {
        match self {
            NotCounted::Closed => "closed",
            NotCounted::Always => "always",
            NotCounted::Rule(Counts::AfterUnlock) => "not_unlocked",
            NotCounted::Rule(Counts::NameTheAct) => "not_named",
            NotCounted::Rule(Counts::No(why)) => why.as_str(),
            NotCounted::Rule(Counts::Counts) => "",
        }
    }

    /// Whether the same person may still give it there: by naming the act, or once the question is seen and heard.
    fn again(self) -> bool {
        matches!(self, NotCounted::Rule(Counts::NameTheAct | Counts::No(Why::NotSeen | Why::Noise)))
    }

    /// The words to somebody who said or typed it.
    fn said(self, pack: &Pack, act: Act, place: Place) -> String {
        let words = &pack.work.allow;
        match self {
            NotCounted::Closed => pack.work.system.gone.to_string(),
            NotCounted::Rule(Counts::NameTheAct) => how_to_say(pack, act),
            NotCounted::Rule(Counts::AfterUnlock) => words.press.to_string(),
            NotCounted::Rule(Counts::No(Why::NotSeen)) => words.look.to_string(),
            NotCounted::Rule(Counts::No(Why::Noise)) => words.noise.to_string(),
            NotCounted::Rule(Counts::No(Why::MustRead)) => words.must_read.to_string(),
            NotCounted::Rule(Counts::No(Why::Payment)) => words.payment.to_string(),
            _ if place.voice() => words.on_screen.to_string(),
            _ => words.elsewhere.to_string(),
        }
    }

    /// The answer to a tap.
    fn error(self) -> ApiError {
        match self {
            NotCounted::Closed => ApiError::conflict(crate::tr!(works::question_is_closed)),
            NotCounted::Rule(Counts::AfterUnlock) => ApiError::forbidden(crate::tr!(works::phone_has_to_ask)),
            NotCounted::Always => ApiError::forbidden(crate::tr!(works::always_only_in_window)),
            _ => ApiError::forbidden(crate::tr!(works::not_allowed_from_here)),
        }
    }
}

/// Whether a screen gives the yes to a question, by the one rule: both what draws the buttons and what takes a tap ask
/// it (`gives`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Gives {
    /// It does.
    Here,
    /// The phone's app does, once the phone has asked for the face, the finger or its code.
    Unlock,
    /// A page inside the phone's app: that app has to give it, on its own screen.
    App,
    /// It does not: at the computer.
    Elsewhere,
}

/// A command too long even for its sheet: the end of it is nowhere on the screens.
fn cut_short(question: &Question) -> bool {
    question.sheet.as_ref().and_then(|sheet| sheet.get("cut")).and_then(Value::as_bool) == Some(true)
}

/// Whether a screen at `place` gives the yes to this question. Any gives it to one that is not dangerous.
pub fn gives(question: &Question, place: Place, allows: &YesFrom) -> Gives {
    let Some(act) = act_of(question) else { return Gives::Here };
    if cut_short(question) && place != Place::Window {
        return Gives::Elsewhere;
    }
    let phone = matches!(place, Place::Phone { .. });
    match counts(act.danger(), if phone { Place::Phone { unlocked: false } } else { place }, allows) {
        Counts::Counts => Gives::Here,
        Counts::AfterUnlock if phone => Gives::Unlock,
        Counts::AfterUnlock => Gives::App,
        _ => Gives::Elsewhere,
    }
}

/// A dangerous question a phrase may answer.
pub struct Awaited {
    pub question: asked::Question,
    pub act: Act,
    /// What it costs, when it says so.
    pub sum: Option<String>,
    /// Whether a yes that names the act may count there: if not, no model is asked what the phrase means.
    pub may: bool,
}

/// A yes that was not taken: what to tell the person, and whether one more try there may do.
pub(super) struct Refused {
    pub said: String,
    pub again: bool,
}

/// What stood at a phrase's device as it came in.
#[derive(Debug, Clone)]
struct Came {
    q: Option<String>,
    seen: bool,
    quiet: Quiet,
    at: Instant,
}

/// The question a screen shows now.
#[derive(Debug, Clone)]
struct Shown {
    q: String,
    whole: bool,
    at: Instant,
}

type AskQuiet = Arc<dyn Fn() -> Quiet + Send + Sync>;

/// What the rule needs to know of the moment: kept by the talk layer.
#[derive(Default)]
pub struct Moment {
    came: Mutex<HashMap<String, Came>>,
    shown: Mutex<HashMap<String, Shown>>,
    quiet: std::sync::OnceLock<AskQuiet>,
    /// The devices where the person was just told how to give the yes: they listen on for it.
    tries: Mutex<std::collections::HashSet<String>>,
    /// How each work's dangerous question was answered, until the course's `work.answer` takes it.
    given: Mutex<HashMap<String, Value>>,
}

fn locked<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Moment {
    /// Whether some screen of this computer shows the question whole now.
    fn sees(&self, q: &str) -> bool {
        let shown = locked(&self.shown);
        shown.values().any(|shown| shown.whole && shown.q == q && shown.at.elapsed() < SHOWN_FOR)
    }

    fn is_quiet(&self) -> Quiet {
        self.quiet.get().map(|ask| ask()).unwrap_or_default()
    }

    /// What `work.answer` says of the answer beside the reply itself.
    pub(super) fn take_given(&self, work: &str) -> Option<Value> {
        locked(&self.given).remove(work)
    }
}

/// How an answer came: `tap`, `voice`, `typed`.
fn way_of(origin: &Origin) -> &'static str {
    match (&origin.q, origin.via) {
        (Some(_), _) => "tap",
        (None, Via::Voice) => "voice",
        (None, Via::Text) => "typed",
    }
}

impl TalkLayer {
    /// «Кто может разрешать» (`yes.from`). One that cannot be read is as it comes with a new home.
    pub fn yes_from(&self) -> YesFrom {
        let read = self.settings.get().map(|settings| settings.try_entry(&crate::settings::definitions::YES_FROM));
        match read {
            Some(Ok(entry)) => entry.map(|entry| entry.value).unwrap_or_default(),
            Some(Err(error)) => {
                tracing::warn!(target: "talk", "«Кто может разрешать» not read, as it comes: {error}");
                YesFrom::default()
            }
            None => YesFrom::default(),
        }
    }

    /// A screen of this computer says which question it shows now, and whether the whole of it is there; None — none.
    pub fn asks_shown(&self, screen: &str, asks: Option<(&str, bool)>) {
        let mut shown = locked(&self.moment_of_yes.shown);
        shown.retain(|_, shown| shown.at.elapsed() < SHOWN_FOR);
        match asks {
            Some((q, whole)) => {
                shown.insert(screen.to_string(), Shown { q: q.to_string(), whole, at: Instant::now() });
            }
            None => {
                shown.remove(screen);
            }
        }
    }

    /// Who tells whether another program of this computer, or our own voice, sounds now.
    pub fn set_quiet(&self, ask: AskQuiet) {
        let _ = self.moment_of_yes.quiet.set(ask);
    }

    /// How the yes to a work's question can be said where it is asked aloud: how the spoken question ends.
    pub(super) fn said_how(&self, work: &Work, danger: Option<Danger>) -> super::sheet::Aloud {
        use super::sheet::Aloud;
        let Some(danger) = danger else { return Aloud::Yes };
        // The person will look at it and answer once it is quiet; a computer that cannot tell never can.
        let quiet = if self.moment_of_yes.is_quiet() == Quiet::Unknown { Quiet::Unknown } else { Quiet::Yes };
        let place = match work.device() {
            super::origin::COMPUTER => Place::ComputerVoice { seen: true, quiet },
            _ => Place::SpeakerVoice,
        };
        match counts(danger, place, &self.yes_from()) {
            Counts::Counts => Aloud::Yes,
            Counts::NameTheAct => {
                let pack = pack::of(self.lang_of_work(work));
                Aloud::Named(how_to_say(pack, Act::Of(danger)))
            }
            _ => Aloud::OnScreen,
        }
    }

    /// The dangerous question open on a device: what it asks for, and its id.
    pub fn risky_question(&self, question: &asked::Question) -> Option<(Act, String)> {
        if question.kind == Kind::Run {
            return Some((Act::Run, question.work.clone()));
        }
        let work = self.works.get(&question.work)?;
        let asks = work.question.as_ref().filter(|asks| asks.waits() || asks.kept())?;
        (asks.kind == Some(question.kind)).then_some(())?;
        Some((act_of(asks)?, asks.id.clone()))
    }

    /// A yes to the device's question did not count, and one more may: the question waits as if it was asked now, and
    /// the device listens on after the words that tell how.
    pub fn one_more_try(&self, device: &str, work: &str) {
        self.asked.renew(device, work);
        locked(&self.moment_of_yes.tries).insert(device.to_string());
    }

    /// Whether the device has to listen on for one more try (`one_more_try`), told once.
    pub fn tries_again(&self, device: &str) -> bool {
        locked(&self.moment_of_yes.tries).remove(device) && self.risky_on(device).is_some()
    }

    /// The same on this device now.
    pub fn risky_on(&self, device: &str) -> Option<(Act, String)> {
        self.risky_question(&self.asked.open(device)?)
    }

    /// The dangerous question this phrase answers, if it is an answer: the one open on its device as it came in. Words
    /// typed in a chat answer the question of that chat only. None for words nobody said or typed, and where nothing
    /// dangerous is asked.
    pub fn awaited(&self, origin: &Origin) -> Option<Awaited> {
        // Another's voice, heard by the open microphone: whether it is said to the home at all is read first, as of any
        // other words of theirs (talk/window.rs), and a yes of theirs does not count (`weighed`).
        if origin.place == Place::Nobody || origin.voice == Some(super::origin::Voice::Other) {
            return None;
        }
        let question = self.asked.open(&origin.device)?;
        let (act, q) = self.risky_question(&question)?;
        let work = self.works.get(&question.work);
        if origin.via == Via::Text && work.as_ref().is_some_and(|work| !self.same_chat(&work.origin, origin)) {
            return None;
        }
        let (its, place) = self.given_as(origin, act, &q);
        its.then_some(())?;
        // Not seen or not quiet: the person hears that, once the words are read as a yes.
        let may = !matches!(
            counts(act.danger(), place, &self.yes_from()),
            Counts::AfterUnlock | Counts::No(Why::Setting | Why::MustRead | Why::Payment | Why::Nobody)
        );
        let sum = work.and_then(|work| work.question).and_then(|asks| sum_of(&asks).map(str::to_string));
        Some(Awaited { question, act, sum, may })
    }

    /// Two origins of one chat, as the chat knows them; a layer with no chat has one.
    fn same_chat(&self, one: &Origin, other: &Origin) -> bool {
        self.chat().is_none_or(|chat| chat.one_chat(one, other))
    }

    /// A phrase came in: the question it may answer is the one open on its device now, and what the person sees and
    /// hears is what is there now. Before anything reads it. Over our own voice (`over`) it was not quiet.
    pub fn phrase_came(&self, origin: &Origin, over: bool) {
        let Some(turn) = origin.turn.clone() else { return };
        let q = self.risky_on(&origin.device).map(|(_, q)| q);
        let voice = matches!(origin.place, Place::ComputerVoice { .. });
        let seen = voice && q.as_deref().is_some_and(|q| self.moment_of_yes.sees(q));
        let quiet = match (voice && q.is_some(), over) {
            (true, true) => Quiet::No,
            (true, false) => self.moment_of_yes.is_quiet(),
            _ => Quiet::Unknown,
        };
        let mut came = locked(&self.moment_of_yes.came);
        came.retain(|_, came| came.at.elapsed() < CAME_KEPT);
        came.insert(turn, Came { q, seen, quiet, at: Instant::now() });
    }

    /// Which question a yes answers, and from where: as the phrase came in, or as the tap says.
    fn given_as(&self, origin: &Origin, act: Act, q: &str) -> (bool, Place) {
        let came = origin.turn.as_ref().and_then(|turn| locked(&self.moment_of_yes.came).get(turn).cloned());
        let its = match (&origin.q, &came) {
            (Some(named), _) => named == q,
            (None, Some(came)) => came.q.as_deref() == Some(q),
            // Words read the moment they came: the question open is the one they answer.
            (None, None) => true,
        };
        let place = match (origin.place, came) {
            (Place::ComputerVoice { .. }, came) => {
                let (seen, quiet) = match came {
                    Some(came) => (came.seen, came.quiet),
                    None => (self.moment_of_yes.sees(q), self.moment_of_yes.is_quiet()),
                };
                // A paid run is asked in the talk itself, in the hub's own words: no card of a screen shows it.
                Place::ComputerVoice { seen: seen || act == Act::Run, quiet }
            }
            (place, _) => place,
        };
        (its, place)
    }

    /// Whether this yes to a dangerous question may be taken; why not. A question that is not dangerous takes any.
    fn weighed(&self, origin: &Origin, act: Act, q: &str, yes: Yes) -> Result<Place, (NotCounted, Place)> {
        let (its, place) = self.given_as(origin, act, q);
        let refused = |why| Err((why, place));
        if !its {
            return refused(NotCounted::Closed);
        }
        if yes.always && place != Place::Window {
            return refused(NotCounted::Always);
        }
        match counts_said(act.danger(), place, &self.yes_from(), origin.voice) {
            Counts::Counts => Ok(place),
            Counts::NameTheAct if yes.named.is_some() => Ok(place),
            missing => refused(NotCounted::Rule(missing)),
        }
    }

    /// The same for a work's question: one cut short in its sheet is allowed only where the person is told so.
    fn weighed_on(
        &self,
        origin: &Origin,
        act: Act,
        question: &Question,
        yes: Yes,
    ) -> Result<Place, (NotCounted, Place)> {
        let place = self.weighed(origin, act, &question.id, yes)?;
        if cut_short(question) && place != Place::Window {
            return Err((NotCounted::Rule(Counts::No(Why::MustRead)), place));
        }
        Ok(place)
    }

    /// A yes to a work's question that does not count, in the words for whoever said it. None: it counts, or the
    /// question is not dangerous. What came of it is written down either way.
    pub(super) fn yes_refused(&self, origin: &Origin, work: &Work, yes: Yes) -> Option<Refused> {
        let question = work.question.as_ref()?;
        let act = act_of(question)?;
        match self.weighed_on(origin, act, question, yes) {
            Ok(place) => {
                self.answered_so(origin, &work.id, act, place, yes);
                None
            }
            Err((why, place)) => {
                self.not_counted(origin, Some(work), act, place, why);
                if why == NotCounted::Rule(Counts::No(Why::NotSeen)) {
                    self.redrawn(work, "look");
                }
                Some(self.refused(origin, why, act, place))
            }
        }
    }

    /// The same for «Запуск платный: … Запускать?», which no work holds. `key` is the run's.
    pub(super) fn run_refused(&self, origin: &Origin, key: &str, yes: Yes) -> Option<Refused> {
        let (why, place) = self.weighed(origin, Act::Run, key, yes).err()?;
        self.not_counted(origin, None, Act::Run, place, why);
        Some(self.refused(origin, why, Act::Run, place))
    }

    fn refused(&self, origin: &Origin, why: NotCounted, act: Act, place: Place) -> Refused {
        Refused { said: why.said(pack::of(self.lang(&origin.device)), act, place), again: why.again() }
    }

    /// A button's answer to a work's question, before it is taken (`tap_counts`).
    pub fn answer_counts(&self, origin: &Origin, work: &Work, answer: &Answer) -> Result<(), ApiError> {
        self.tap_counts(origin, work, matches!(answer, Answer::Yes | Answer::Fit | Answer::Raise), false)
    }

    /// An option or words given on a screen to a work's question, before they are taken (`tap_counts`).
    pub fn reply_counts(&self, origin: &Origin, work: &Work, reply: &super::system::Reply) -> Result<(), ApiError> {
        let of = |ask: fn(&Question, &super::system::Reply) -> bool| {
            work.question.as_ref().is_some_and(|question| ask(question, reply))
        };
        self.tap_counts(origin, work, of(Question::agrees), of(Question::for_good))
    }

    /// A tap on a work's question, before it is taken: whether it is about the question that stands there, and whether
    /// its yes counts from here. The routes ask it, so a person sees why and the card is drawn anew.
    fn tap_counts(&self, origin: &Origin, work: &Work, agrees: bool, always: bool) -> Result<(), ApiError> {
        let Some(question) = work.question.as_ref() else { return Ok(()) };
        // A button that names another question is an old one, whatever it says.
        let old = origin.q.as_deref().is_some_and(|q| !q.is_empty() && q != question.id);
        let refused = match act_of(question) {
            act if old => Some((NotCounted::Closed, origin.place, act.filter(|_| agrees))),
            Some(act) if agrees => self
                .weighed_on(origin, act, question, Yes { named: None, always })
                .err()
                .map(|(why, place)| (why, place, Some(act))),
            _ => None,
        };
        let Some((why, place, act)) = refused else { return Ok(()) };
        if let Some(act) = act {
            self.not_counted(origin, Some(work), act, place, why);
        }
        Err(why.error())
    }

    /// How a dangerous question was answered: `work.answer` carries it.
    fn answered_so(&self, origin: &Origin, work: &str, act: Act, place: Place, yes: Yes) {
        let mut data = json!({ "danger": act.danger().as_str(), "place": place.as_str(), "way": way_of(origin) });
        if let Some(by) = yes.named {
            data["by"] = by.as_str().into();
        }
        if let Place::Phone { unlocked } = place {
            data["unlocked"] = unlocked.into();
        }
        locked(&self.moment_of_yes.given).insert(work.to_string(), data);
    }

    /// A yes that did not count (rule 4): `work.answer_refused`, an event of its own, so nobody reads it as an answer.
    fn not_counted(&self, origin: &Origin, work: Option<&Work>, act: Act, place: Place, why: NotCounted) {
        tracing::info!(target: "talk", "a yes to {} did not count: {} from {}", act.as_str(), why.why(), place.as_str());
        let Some(db) = self.works.db() else { return };
        let who = origin.who.as_deref().map(crate::course::person);
        let who = who.unwrap_or_else(|| crate::course::HOUSEHOLD.into());
        let mut event = crate::course::Event::new(
            work.and_then(|work| work.course.clone()).unwrap_or_else(|| crate::course::NONE.into()),
            crate::course::kinds::WORK_ANSWER_REFUSED,
            who,
            crate::course::How::Said,
        )
        .data(json!({
            "danger": act.danger().as_str(),
            "place": place.as_str(),
            "way": way_of(origin),
            "why": why.why(),
        }));
        if let Some(work) = work {
            event = event.work(work.id.clone());
        }
        db.course().write(event);
    }
}

/// How to say a yes to this act: «Скажите «да, оплати» или нажмите «Разрешить».»
pub fn how_to_say(pack: &Pack, act: Act) -> String {
    fill(pack.work.allow.name_it, &[("say", act.words(pack).say)])
}

/// What a work's question asks for, when a yes to it is dangerous.
pub fn act_of(question: &Question) -> Option<Act> {
    match (question.danger_of()?, question.kind) {
        (Danger::Money, Some(Kind::Budget)) => Some(Act::Raise),
        (danger, _) => Some(Act::Of(danger)),
    }
}

/// The answer the pack reads in a phrase said to a dangerous question. None: it is not the pack's to say, and nothing
/// but «Чутьё» may take it for a yes.
pub fn answer_in(pack: &Pack, act: Act, text: &str) -> Option<Answer> {
    match read(pack, act, text) {
        Read::Allow => Some(Answer::Allow { by: By::Words }),
        Read::Bare => Some(Answer::Yes),
        Read::Refuse if act == Act::Raise => Some(Answer::Stop),
        Read::Refuse => Some(Answer::No),
        // «Возьми модель подешевле», «отдай bb» are answers of the budget's question too, and spend nothing.
        Read::Unsure => super::ready::answer_of(pack, &tokens(text).join(" "))
            .filter(|answer| act == Act::Raise && matches!(answer, Answer::Switch | Answer::HandTo { .. })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::danger::{Allows, ALL_DANGERS};
    use crate::core::identity::Role;
    use crate::talk::origin::Activator;

    fn packs() -> Vec<&'static Pack> {
        let dir = format!("{}/../../gateway/locales/talk", env!("CARGO_MANIFEST_DIR"));
        let mut packs = Vec::new();
        for file in std::fs::read_dir(dir).unwrap() {
            let path = file.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let pack = Pack::read(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            packs.push(&*Box::leak(Box::new(pack)));
        }
        packs
    }

    /// Every word of every pack is read as the list it stands in, alone and beside a yes; a no before it refuses. A
    /// word that one act names and another has not never allows that other act.
    #[test]
    fn each_packs_words_are_read_as_their_list_says() {
        let packs = packs();
        assert_eq!(packs.len(), 14);
        let mut wrong = Vec::new();
        for pack in packs {
            let allow = &pack.work.allow;
            let mut check = |act: Act, said: String, meant: &[Read]| {
                let read = read(pack, act, &said);
                if !meant.contains(&read) {
                    wrong.push(format!("{} {}: «{said}» is {read:?}, not {meant:?}", pack.language, act.as_str()));
                }
            };
            for act in Act::all() {
                for word in act.words(pack).words {
                    check(act, word.to_string(), &[Read::Allow]);
                    check(act, format!("{}, {word}", allow.yes[0]), &[Read::Allow]);
                    check(act, format!("{} {word}", allow.no[0]), &[Read::Refuse]);
                    check(act, format!("{word}, {}", allow.no[0]), &[Read::Refuse]);
                }
                for yes in allow.yes {
                    check(act, yes.to_string(), &[Read::Bare, Read::Allow]);
                }
                for no in allow.no {
                    check(act, no.to_string(), &[Read::Refuse]);
                    check(act, format!("{} {no}", allow.yes[0]), &[Read::Refuse]);
                }
                for beside in allow.beside {
                    check(act, beside.to_string(), &[Read::Unsure, Read::Bare]);
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }

    #[test]
    fn people_say_it_in_their_own_way() {
        let (ru, en) = (pack::of(crate::memory::text::Lang::Ru), pack::of(crate::memory::text::Lang::En));
        let money = Act::Of(Danger::Money);
        for (pack, act, said, meant) in [
            (ru, money, "Да, оплати!", Read::Allow),
            (ru, money, "ну давай, оплачивай уже", Read::Allow),
            (ru, money, "плати", Read::Allow),
            (ru, money, "ну давай", Read::Bare),
            (ru, money, "да", Read::Bare),
            (ru, money, "не плати", Read::Refuse),
            (ru, money, "нет, оплати потом", Read::Unsure),
            (ru, money, "да, но не оплачивай", Read::Unsure),
            (ru, money, "стоп", Read::Refuse),
            (ru, money, "оплати другой картой", Read::Unsure),
            (ru, money, "сколько это стоит", Read::Unsure),
            (ru, money, "да, отправь", Read::Unsure),
            (ru, Act::Of(Danger::Outside), "да, отправь", Read::Allow),
            (ru, Act::Of(Danger::Locks), "открывай", Read::Allow),
            (ru, Act::Raise, "да, добавь", Read::Allow),
            (ru, Act::Run, "да, запускай", Read::Allow),
            (en, money, "Yes, pay for it", Read::Allow),
            (en, money, "yes", Read::Bare),
            (en, money, "don't pay", Read::Refuse),
            (en, money, "what does it cost", Read::Unsure),
        ] {
            let read = read(pack, act, said);
            // A phrase the pack does not know whole may be read as a refusal by its words of stopping.
            let refused = meant == Read::Unsure && read == Read::Refuse;
            assert!(read == meant || refused, "«{said}» is {read:?}, not {meant:?}");
        }
        assert!(near(ru, money, "оплати другой картой") && near(ru, money, "ну валяй"));
        assert!(!near(ru, money, "расскажи какая завтра будет погода в Москве"));
        assert!(agrees_somewhere(ru, money, "оплати другой картой") && !agrees_somewhere(ru, money, "сколько там"));
        assert_eq!(answer_in(ru, Act::Raise, "стоп"), Some(Answer::Stop));
        assert_eq!(answer_in(ru, money, "нет"), Some(Answer::No));
        assert_eq!(answer_in(ru, money, "оплати другой картой"), None);
    }

    /// What holds a model that reads a yes: its words stand in the phrase, they name more than an agreement, and no
    /// other sum was said.
    #[test]
    fn a_models_yes_is_held_to_the_words_said() {
        let ru = pack::of(crate::memory::text::Lang::Ru);
        assert!(stands_in("проводи платёж", "Ну валяй, проводи платеж!"));
        assert!(!stands_in("оплати", "Ну валяй") && !stands_in("", "Ну валяй") && !stands_in("плат", "проводи платеж"));
        assert!(only_agrees(ru, "ну давай") && !only_agrees(ru, "давай, проводи"));
        assert_eq!(numbers("3 490 ₽, 2 билета и 12,90"), ["3490", "2", "12.9"]);
        assert_eq!(numbers("₹1,49,000 5 10 1.490,50"), ["149000", "5", "10", "1490.5"]);
        assert_eq!(numbers("৳৫০০, ۱۴۹۰ और ५"), ["500", "1490", "5"]);
        for (said, sum, other) in [
            ("да, оплати", Some("3 490 ₽"), false),
            ("да, оплати 3490", Some("3 490 ₽"), false),
            ("да, оплати 3490 рублей", Some("3 490,00 ₽"), false),
            ("да, оплати 1000", Some("3 490 ₽"), true),
            ("да, оплати 34900", Some("3 490 ₽"), true),
            ("да, оплати 349", Some("3 490 ₽"), true),
            ("да, оплати 1000", None, true),
        ] {
            assert_eq!(other_sum(said, sum), other, "«{said}» to {sum:?}");
        }
        for act in Act::all() {
            assert_eq!(Act::parse(act.as_str()), Some(act));
        }
    }

    /// The buttons a screen draws are the ones its tap counts for, for every kind, place and row of the setting.
    #[test]
    fn a_screen_gives_what_its_tap_would_count_for() {
        let mut plain = Question::new("…".into(), 0, Kind::Permission);
        assert_eq!(gives(&plain, Place::Nobody, &YesFrom::default()), Gives::Here, "nothing dangerous in it");
        plain.dangerous = true;
        assert_eq!(act_of(&plain), Some(Act::Of(Danger::Computer)), "a mark with no kind is held as the worst");
        for danger in ALL_DANGERS.iter().copied() {
            let mut question = Question::new("…".into(), 0, Kind::Permission).risky(Some(danger));
            for allows in [Allows::None, Allows::ButMost, Allows::All] {
                let set = YesFrom { phone: allows, outside: allows, ..YesFrom::default() };
                let phone = Place::Phone { unlocked: false };
                for place in [Place::Window, phone, Place::PhonePage, Place::Outside, Place::Nobody] {
                    let counted = match gives(&question, place, &set) {
                        Gives::Here => counts(danger, place, &set) == Counts::Counts,
                        Gives::Unlock => {
                            place == phone && counts(danger, Place::Phone { unlocked: true }, &set) == Counts::Counts
                        }
                        Gives::App => place == Place::PhonePage,
                        Gives::Elsewhere => matches!(counts(danger, place, &set), Counts::No(_)),
                    };
                    assert!(counted, "{danger:?} at {place:?}, {allows:?}");
                }
            }
            question.sheet = Some(json!({ "cut": true }));
            let all = YesFrom { phone: Allows::All, outside: Allows::All, ..YesFrom::default() };
            assert_eq!(gives(&question, Place::Window, &all), Gives::Here);
            for place in [Place::Phone { unlocked: true }, Place::PhonePage, Place::Outside] {
                assert_eq!(gives(&question, place, &all), Gives::Elsewhere, "the end of it is nowhere on that screen");
            }
        }
    }

    /// A phrase answers the question that was open as it came in: while a model thought it over, another took its
    /// place, and the yes is not that one's.
    #[test]
    fn a_yes_is_the_question_it_was_said_to() {
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let asking = |danger| {
            let work = layer.works().create(super::super::works::NewWork {
                kind: super::super::works::SYSTEM,
                face: None,
                executor: super::super::systems::SYSTEM_EXECUTOR.into(),
                target: None,
                title: "Сборка".into(),
                brief: "собери".into(),
                origin: Origin::computer(Activator::Text),
                again: false,
            });
            let asks = Question::new("…".into(), u64::MAX, Kind::Permission).risky(Some(danger));
            layer.works().update(&work.id, |work| work.question = Some(asks)).unwrap()
        };
        let mut origin = Origin::computer(Activator::Text).from_place(Place::Window);
        origin.role = Some(Role::Admin);
        origin.turn = Some("t-1".into());
        let first = asking(Danger::Outside);
        layer.asked.ask(&origin.device, &first.id, Kind::Permission, false);
        layer.phrase_came(&origin, false);
        assert!(layer.yes_refused(&origin, &first, Yes::default()).is_none(), "its own question");
        let second = asking(Danger::Outside);
        layer.asked.ask(&origin.device, &second.id, Kind::Permission, false);
        let refused = layer.yes_refused(&origin, &second, Yes::default()).expect("not the question it was said to");
        assert!(!refused.again);
        origin.turn = Some("t-2".into());
        layer.phrase_came(&origin, false);
        assert!(layer.yes_refused(&origin, &second, Yes::default()).is_none(), "said to it");
    }

    /// The most dangerous by the voice at the computer, switched on: the question on the screen whole, quiet, and the
    /// act named. A bare yes is told how to say it.
    #[test]
    fn the_most_dangerous_by_voice_names_the_act_in_quiet_with_the_question_seen() {
        use crate::settings::definitions::YES_FROM;
        let db = Arc::new(crate::storage::Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), crate::core::events::EventBus::new());
        let events = crate::core::events::EventBus::new();
        let settings = Arc::new(crate::settings::SettingsService::new(db, events));
        settings.set(&YES_FROM, &YesFrom { computer_voice: Allows::All, ..YesFrom::default() }, None).unwrap();
        layer.keep_words_in(settings);
        let quiet = Arc::new(Mutex::new(Quiet::Yes));
        let told = quiet.clone();
        layer.set_quiet(Arc::new(move || *locked(&told)));
        let work = layer.works().create(super::super::works::NewWork {
            kind: super::super::works::SYSTEM,
            face: None,
            executor: super::super::systems::SYSTEM_EXECUTOR.into(),
            target: None,
            title: "Билеты".into(),
            brief: "купи билеты".into(),
            origin: Origin::computer(Activator::Button),
            again: false,
        });
        let asks = Question::new("…".into(), u64::MAX, Kind::Permission).risky(Some(Danger::Money));
        let q = asks.id.clone();
        let work = layer.works().update(&work.id, |work| work.question = Some(asks)).unwrap();
        let mut origin = Origin::computer(Activator::Button).from_place(Place::COMPUTER_VOICE);
        origin.role = Some(Role::Admin);
        origin.via = Via::Voice;
        let said = |yes: Yes| layer.yes_refused(&origin, &work, yes).map(|refused| (refused.said, refused.again));
        let named = Yes { named: Some(By::Words), always: false };
        assert_eq!(said(named), Some(("Вот вопрос. Скажите ещё раз.".into(), true)));
        layer.asks_shown("strip", Some((&q, true)));
        assert_eq!(said(Yes::default()), Some(("Скажите «да, оплати» или нажмите «Разрешить».".into(), true)));
        *locked(&quiet) = Quiet::No;
        assert!(said(named).is_some_and(|(words, again)| words.starts_with("Рядом что-то звучит") && again));
        *locked(&quiet) = Quiet::Unknown;
        assert!(said(named).is_some(), "a computer that cannot tell never takes it by voice");
        *locked(&quiet) = Quiet::Yes;
        assert!(said(Yes { always: true, ..named }).is_some(), "«всегда» only in the window");
        let another = Origin { voice: Some(super::super::origin::Voice::Other), ..origin.clone() };
        layer.asked.ask(&origin.device, &work.id, Kind::Permission, false);
        assert!(
            layer.awaited(&origin).is_some() && layer.awaited(&another).is_none(),
            "read first if it is said to us"
        );
        let refused = layer.yes_refused(&another, &work, named).expect("another's voice allows nothing");
        assert!(!refused.again, "no other word of theirs would do either");
        assert_eq!(said(named), None);
        let given = layer.moment_of_yes.take_given(&work.id).unwrap();
        assert_eq!(
            given,
            json!({ "danger": "money", "place": "computer_voice", "way": "voice", "by": "words" }),
            "the course says how"
        );
        layer.asks_shown("strip", None);
        assert!(said(named).is_some(), "it left the screen");
    }
}
