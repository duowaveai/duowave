//! A live model: it hears a person and speaks with them by itself, sound for sound, and gives every request to DuoWave,
//! which thinks (docs/plans/audio-thinking-contract.md, «Live voice»).
//!
//! - `Talk` is our end of a talk and `Engine` the model's, as a line that hears has two (duowave-hearing, line.rs). The
//!   microphone's sound goes in. The model's voice, the words of both and its requests come out.
//! - `Talks` is what a service tells of itself: its address and the form of its messages. The order of things is here.
//!   The line opens by itself, and what is said meanwhile waits for it. A request gets the person's own words. An answer
//!   goes back the way the service takes it. A line whose time is over is opened anew while nobody speaks.
//! - What the two said to each other without DuoWave is told as well (`Event::Aside`), for the home's history.
//! - A line that broke is told (`Event::Over`) and not opened again: what to do then is the caller's. A request given
//!   before that stays given, nobody makes it twice.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use futures::{SinkExt, StreamExt};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;

use super::line::{connect, read, Socket, CLOSES_IN, OPENS_IN, RATE};

/// The model's voice: 16-bit mono at this rate.
pub const VOICE_RATE: u32 = 24_000;
/// How much of the microphone's sound goes in one message: a tenth of a second.
const AT_ONCE: usize = RATE as usize / 10;
/// A line that takes nothing for this long is dead.
const SENDS_IN: Duration = Duration::from_secs(10);
/// Nothing came for this long: the service is asked whether it is there…
const ASKED_AFTER: Duration = Duration::from_millis(if cfg!(test) { 300 } else { 3_000 });
/// …and a line with nothing at all for this long is dead. A lost network does not tell of itself.
const GONE_IN: Duration = Duration::from_millis(if cfg!(test) { 1_200 } else { 8_000 });
/// A request comes before the last of its words. No word for this long: these are all…
const WORDS_SETTLE: Duration = Duration::from_millis(300);
/// …and no longer than this in any case.
const WORDS_MOST: Duration = Duration::from_secs(1);
/// A person's word this soon after the model began to speak is of the phrase it answers: the words come late.
const WORDS_LATE: Duration = Duration::from_secs(1);
/// Words that got neither an answer nor a request were not for the model, when others follow them so late.
const STALE: Duration = Duration::from_secs(5);
/// Nobody has said a word for this long: what was said is over.
const STILL: Duration = Duration::from_secs(2);
/// A request with no new words this soon after another is of the same phrase.
const TOGETHER: Duration = Duration::from_secs(3);
/// Sound this long after the model was hushed is of its next reply. Between two sentences OpenAI's is silent for 0.7 s.
const HUSHED: Duration = Duration::from_millis(900);
/// Words this soon after the last sound of a reply that was cut are of that reply. Later ones may be the next one's: a
/// word may be written down before it sounds.
const WORDS_TRAIL: Duration = Duration::from_millis(300);
/// A line is opened anew this long before the service would hang up.
const BEFORE_THE_END: Duration = Duration::from_secs(90);
/// What a line opened anew is told of the talk so far.
const KEPT: usize = 10;

/// A live model as it is set up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub voice: String,
}

/// What the model is told before a talk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Start {
    /// Whom it speaks as: the character's name and words. Empty: nobody in particular.
    pub character: String,
    /// The language it begins in, `ru`.
    pub language: String,
    /// What was said just before, the oldest first.
    pub before: Vec<Exchange>,
}

/// What a person said and what they were answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exchange {
    pub person: String,
    pub answer: String,
}

/// What comes of a talk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The line is open: what is said from now on is heard at once.
    Ready,
    /// The model's voice at `VOICE_RATE`, right after what came before it.
    Sound(Vec<i16>),
    /// The person's words, as they are written after the ones before.
    Heard(String),
    /// The model's own, in the same way.
    Says(String),
    /// A request to DuoWave. Its answer goes back by `Talk::answer`, and `Talk::answered` or `Talk::stopped` ends it.
    Asks(Request),
    /// They are saying this to each other without DuoWave, as far as it went: a talk often ends before it is over.
    /// `Aside` or `Asks` comes in its place.
    SoFar(Exchange),
    /// They said this to each other without DuoWave.
    Aside(Exchange),
    /// The person speaks over it: what has not sounded yet is not to sound.
    Interrupted,
    /// The line is over, and why.
    Over(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: String,
    /// What the person said, in their own words.
    pub words: String,
    /// The same as the model understood it, where it tells.
    pub reading: Option<String>,
}

/// What the model is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    /// The microphone's sound at 16 kHz, without a gap: silence too.
    Sound(Vec<i16>),
    /// A piece of the answer to a request. `aloud` false: the model is to know it and not to say it.
    Answer { ask: String, words: String, aloud: bool },
    /// The answer to a request is over.
    Answered(String),
    /// A request is over without the rest of its answer. `why` is for a model that has heard nothing of it yet.
    Stopped { ask: String, why: String },
    /// What it is to know, of no request.
    Knows(String),
    /// The person stopped it: it is to be silent until they speak.
    Hush,
}

/// Our end of a talk. Dropped, the talk is over.
pub struct Talk {
    orders: mpsc::UnboundedSender<Order>,
    events: mpsc::UnboundedReceiver<Event>,
}

/// The model's end.
pub struct Engine {
    orders: mpsc::UnboundedReceiver<Order>,
    events: mpsc::UnboundedSender<Event>,
}

impl Talk {
    /// Both ends of a talk.
    pub fn open() -> (Talk, Engine) {
        let (orders, taken) = mpsc::unbounded_channel();
        let (told, events) = mpsc::unbounded_channel();
        (Talk { orders, events }, Engine { orders: taken, events: told })
    }

    /// A talk with a service begins.
    pub fn with(service: Arc<dyn Talks>, http: reqwest::Client, start: Start) -> Talk {
        let (talk, engine) = Talk::open();
        let told = engine.events.clone();
        tokio::spawn(async move {
            if let Err(why) = Driver::new(service, http, start, engine).run().await {
                let _ = told.send(Event::Over(format!("{why:#}")));
            }
        });
        talk
    }

    pub fn hear(&self, pcm: Vec<i16>) {
        self.order(Order::Sound(pcm));
    }

    pub fn answer(&self, ask: &str, words: &str, aloud: bool) {
        self.order(Order::Answer { ask: ask.to_string(), words: words.to_string(), aloud });
    }

    pub fn answered(&self, ask: &str) {
        self.order(Order::Answered(ask.to_string()));
    }

    pub fn stopped(&self, ask: &str, why: &str) {
        self.order(Order::Stopped { ask: ask.to_string(), why: why.to_string() });
    }

    pub fn knows(&self, words: &str) {
        self.order(Order::Knows(words.to_string()));
    }

    pub fn hush(&self) {
        self.order(Order::Hush);
    }

    fn order(&self, order: Order) {
        // An engine that is gone has told why.
        let _ = self.orders.send(order);
    }

    /// The next event. None: the model's end is gone.
    pub async fn next(&mut self) -> Option<Event> {
        self.events.recv().await
    }
}

impl Engine {
    /// The next order. None: the talk is over.
    pub async fn next(&mut self) -> Option<Order> {
        self.orders.recv().await
    }

    pub fn tell(&self, event: Event) {
        let _ = self.events.send(event);
    }
}

/// A service with a live model: its address and the form of its messages.
pub trait Talks: Send + Sync + 'static {
    /// Its name, for errors.
    fn who(&self) -> &'static str;
    /// The request that opens a line, with the key.
    fn opens(&self, http: &reqwest::Client) -> reqwest::RequestBuilder;
    /// The first message: whom the model speaks as, how it gives a request, what was said before.
    fn begins(&self, start: &Start) -> Message;
    /// How long one line may be used, when the service does not say it.
    fn lasts(&self) -> Duration;
    /// The rate it takes the sound at.
    fn hears_at(&self) -> u32 {
        RATE
    }
    /// Whether the pieces of its transcripts have their spaces in them. A service that does not say so is watched.
    fn writes_spaces(&self) -> bool {
        false
    }
    /// How long the phrases of an answer are gathered: the service takes one answer to a request. None: each goes as it
    /// comes.
    fn gathers(&self) -> Option<Duration> {
        None
    }
    /// What it is given to know, while it speaks, would stop it.
    fn learns_in_silence(&self) -> bool {
        false
    }
    fn sound(&self, pcm: &[i16]) -> Message;
    /// An answer to a request: what it is to say and what it is only to know, either may be empty. `first`: the request
    /// has had no answer yet.
    fn answer(&self, ask: &str, say: &str, know: &str, first: bool) -> Vec<Message>;
    fn knows(&self, words: &str) -> Vec<Message>;
    fn hushes(&self) -> Vec<Message>;
    /// The last message of a talk.
    fn closes(&self) -> Option<Message> {
        None
    }
    /// What a message of its means.
    fn tells(&self, message: &Value) -> Vec<Told>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// It hears. With the time it will hang up at, in seconds since the epoch, where it tells that.
    Ready(Option<u64>),
    /// Its voice at `VOICE_RATE`.
    Sound(Vec<i16>),
    /// The person's words, and where they end on the service's clock, in ms.
    Heard(String, Option<u64>),
    Says(String),
    /// A request, with the model's own words of it, and where it was made on the service's clock.
    Asks {
        id: String,
        reading: Option<String>,
        at: Option<u64>,
    },
    /// It waits for the answers to these requests no more.
    Forgets(Vec<String>),
    Interrupted,
    /// It has said all it wanted to.
    Silent,
    /// It will hang up soon.
    Leaves,
    /// It did not take something of ours. Before `Ready`: it takes no talk.
    Refused(String),
    /// The talk is over, and why.
    Over(String),
}

/// The words a live model gets with a request that has none of the person's.
const NO_WORDS: &str =
    "No new words of the person came with this request. If they want something more, ask them to say it again.";
/// The answer to a request DuoWave had nothing to say to.
const DONE: &str = "Done. There is nothing to say about it.";

/// What every live model is told. `hands` says how this one gives a request to DuoWave.
///
/// The parts are the ones OpenAI's guide to its live model has, with their names (developers.openai.com, «Live
/// prompting», read on 29.12.2026). Another model reads them as plain words.
pub(super) fn instructions(start: &Start, hands: &str) -> String {
    let language = match start.language.as_str() {
        "" => "the language the person speaks".to_string(),
        code => crate::languages::english_name(code),
    };
    let mut told =
        String::from("You are the voice of DuoWave, the assistant of this home. You talk with a person live.\n");
    if !start.character.trim().is_empty() {
        told += &format!("\nWhom you speak as:\n{}\n", start.character.trim());
    }
    told += &format!(
        "
Language: speak {language} unless the person speaks another language or asks for one.
Length: one or two short sentences, as people talk. No lists, no markup, no addresses of pages.

Delegation policy:
You know nothing about this home and can do nothing in it by yourself. DuoWave does it all: it runs the devices, music, \
timers, reminders, the calendar, messages, files, games and other apps, it searches, counts and remembers. {hands}
Hand over when the person:
- asks for something to be done, changed, found out, counted, remembered or stopped;
- asks about facts, the time, the weather, the news, the home, their plans or their things;
- answers a question that DuoWave asked, or adds something to a request;
- asks to end this call or to hang up.
Do not hand over when:
- they greet you, say goodbye or just chat;
- they ask you to repeat or explain what was said in this talk;
- you did not catch what they said. Ask them about it.
Hand over before you give an answer that depends on DuoWave. Do not guess it while you wait. Never say that something is \
done, found or on its way before DuoWave tells you so.

DuoWave's answers:
Say an answer right when it comes, in your own voice: everything that is in it, with the same names, numbers and order, \
and nothing of your own. Say lines of a story, a poem, a message or a quote word for word. If there is a question in it, \
ask it and wait. An answer that says there is nothing to say gets no words from you.

Interruption policy: stop when the person speaks over you, and listen. Do not go back to what you were saying unless \
they ask.
Backchannel policy: stay silent while the person speaks or thinks.
Silence and other sounds: a television, music and people talking to each other are not for you. Say nothing to them. Do \
not fill a silence and do not ask whether the person is still here."
    );
    told
}

/// What was said before a talk, for a service that takes it as text.
pub(super) fn before(start: &Start) -> String {
    let lines = start.before.iter().map(|one| format!("The person: {}\nYou: {}", one.person, one.answer));
    lines.collect::<Vec<_>>().join("\n")
}

/// The sound of a microphone at another rate, piece after piece with no seam between them.
struct Raised {
    to: u32,
    last: i16,
}

impl Raised {
    fn piece(&mut self, pcm: &[i16]) -> Vec<i16> {
        if self.to == RATE || pcm.is_empty() {
            return pcm.to_vec();
        }
        let step = f64::from(RATE) / f64::from(self.to);
        let count = pcm.len() * self.to as usize / RATE as usize;
        let sample = |at: usize| f64::from(if at == 0 { self.last } else { pcm[at - 1] });
        let raised = (1..=count).map(|n| {
            // Between the last sample of the piece before and the last one of this.
            let place = n as f64 * step;
            let low = (place as usize).min(pcm.len() - 1);
            (sample(low) + (sample(low + 1) - sample(low)) * (place - low as f64)) as i16
        });
        let raised = raised.collect();
        self.last = pcm[pcm.len() - 1];
        raised
    }
}

/// The pieces of one transcript, each as it is to be written after the ones before.
struct Pieces {
    /// The pieces have their spaces in them.
    spaced: bool,
    any: bool,
    /// The last one ended with a space: Gemini puts one at the end of a piece and at the beginning of the next.
    space: bool,
    /// A sign stands apart from the word before it, as French writes it. OpenAI writes it so in every language.
    apart: bool,
}

impl Pieces {
    fn next(&mut self, piece: String) -> String {
        let begins = piece.chars().next();
        self.spaced |= self.any && begins.is_some_and(char::is_whitespace);
        let joins = self.any && !self.spaced && !self.space && begins.is_some_and(char::is_alphanumeric);
        let sign = self.any && !self.apart && piece.trim_start().starts_with(['.', ',', '!', '?', '…', ':', ';']);
        let piece = match joins {
            true => format!(" {piece}"),
            false if sign || self.space => piece.trim_start().to_string(),
            false => piece,
        };
        if let Some(ends) = piece.chars().last() {
            (self.any, self.space) = (true, ends.is_whitespace());
        }
        piece
    }
}

/// No word is in this piece of a model's voice: a model may send its pauses and its silence as sound too. By OpenAI's
/// live voice on 29.12.2026: 437 at most in a pause, 1407 at least in a tenth of a second with a word in it.
pub fn is_pause(pcm: &[i16]) -> bool {
    pcm.iter().all(|sample| sample.unsigned_abs() < 800)
}

/// A reply that was cut. The rest of it still comes for a while, and nobody is to hear it or to read it.
#[derive(Debug)]
pub struct Cut {
    /// When the last of its sound came.
    last: Instant,
    /// Words that came some time after that.
    ahead: String,
}

impl Cut {
    pub fn now() -> Cut {
        Cut { last: Instant::now(), ahead: String::new() }
    }

    /// This piece of the model's voice is still of it. A pause is not, but the next reply does not begin so soon.
    pub fn sounds(&mut self, pcm: &[i16]) -> bool {
        let sounds = self.last.elapsed() < HUSHED;
        if sounds && !is_pause(pcm) {
            *self = Cut::now();
        }
        sounds
    }

    /// Words that come before the next reply sounds: the rest of this one, or the next one's first.
    pub fn says(&mut self, words: &str) {
        if self.last.elapsed() >= WORDS_TRAIL {
            self.ahead.push_str(words);
        }
    }

    /// The next reply begins to sound: its words that came ahead of it.
    pub fn over(self) -> String {
        self.ahead
    }
}

/// What is being said now, by both: the words of the next request are found here, and what the two said without DuoWave.
#[derive(Default)]
struct Dialogue {
    person: String,
    model: String,
    heard_at: Option<Instant>,
    /// When the model began to answer these words, and when it said its last ones.
    answers_from: Option<Instant>,
    said_at: Option<Instant>,
    /// The person's last words were a request: what the model says now is of DuoWave's answer. Where the request was made
    /// on the service's clock.
    asked: bool,
    asked_at: Option<u64>,
}

/// «Угу», «да-да»: the model shows that it listens, and answers nothing.
fn is_nod(words: &str) -> bool {
    !words.contains('?') && words.split_whitespace().count() <= 2
}

impl Dialogue {
    /// The person's words. What the two said before them, when that is over now.
    fn heard(&mut self, words: &str, until: Option<u64>) -> Option<Exchange> {
        let now = Instant::now();
        let mut before = None;
        if self.asked {
            if until.zip(self.asked_at).is_some_and(|(until, asked)| until <= asked) {
                return None;
            }
            self.clear();
        } else if self.answers_from.is_some_and(|from| now - from >= WORDS_LATE) {
            match is_nod(&self.model) {
                // The phrase goes on over it.
                true => (self.model, self.answers_from, self.said_at) = Default::default(),
                false => before = self.over(),
            }
        }
        if self.answers_from.is_none() && self.heard_at.is_some_and(|at| now - at >= STALE) {
            self.clear();
        }
        self.person.push_str(words);
        self.heard_at = Some(now);
        before
    }

    fn says(&mut self, words: &str) {
        if self.asked {
            return;
        }
        let now = Instant::now();
        self.answers_from.get_or_insert(now);
        self.said_at = Some(now);
        self.model.push_str(words);
    }

    /// The model made a request: its words.
    fn asks(&mut self, at: Option<u64>) -> String {
        let words = self.person.trim().to_string();
        self.clear();
        (self.asked, self.asked_at) = (true, at);
        words
    }

    fn said(&self) -> Option<Exchange> {
        let said = Exchange { person: self.person.trim().to_string(), answer: self.model.trim().to_string() };
        (!said.person.is_empty() && !said.answer.is_empty()).then_some(said)
    }

    /// Both are silent, and this is what they said.
    fn over(&mut self) -> Option<Exchange> {
        let said = self.said();
        self.clear();
        said
    }

    /// The same while it goes on.
    fn so_far(&self) -> Option<Exchange> {
        self.rests().and_then(|_| self.said())
    }

    /// How long both are silent once it is over. None: the model has said nothing. That a word or two of it are the
    /// answer and no nod («Спасибо» — «Пожалуйста!») is known later: the phrase may go on over them, or a request come.
    fn rests(&self) -> Option<Duration> {
        let said = !self.model.trim().is_empty();
        said.then(|| if is_nod(&self.model) { STALE } else { STILL })
    }

    /// When what was said will be over, if nobody says more.
    fn over_at(&self) -> Option<Instant> {
        let rests = self.rests().filter(|_| !self.asked)?;
        Some(self.said_at.max(self.heard_at)? + rests)
    }

    fn clear(&mut self) {
        *self = Dialogue::default();
    }
}

/// A request whose words are awaited.
struct Coming {
    id: String,
    reading: Option<String>,
    at: Option<u64>,
    settles: Instant,
    most: Instant,
}

/// A request DuoWave answers.
struct Ask {
    id: String,
    words: String,
    /// All that was to be said of it.
    said: String,
    /// What the service has not got yet.
    say: String,
    know: String,
    goes: Option<Instant>,
    /// The service has the first of its answer.
    begun: bool,
}

/// The line as it stands.
struct Opened {
    socket: Socket,
    /// It is to be opened anew after this.
    ends: Instant,
    /// When anything came by it last, and whether the service was asked since if it is there.
    came: Instant,
    asked: bool,
}

enum Then {
    /// The talk is over.
    Close,
    /// The line is to be opened anew.
    Anew,
}

struct Driver {
    service: Arc<dyn Talks>,
    http: reqwest::Client,
    start: Start,
    engine: Engine,
    held: Vec<i16>,
    raised: Raised,
    heard: Pieces,
    says: Pieces,
    dialogue: Dialogue,
    coming: Vec<Coming>,
    asks: Vec<Ask>,
    /// When the last request with words was made.
    asked: Option<Instant>,
    /// The model speaks, by what the service tells.
    speaks: bool,
    /// What it is to know once it is silent.
    to_know: Vec<String>,
    /// The person hushed the model: what it was saying is not to be heard.
    hushed: Option<Cut>,
    /// Since when nobody has said a word.
    still: Instant,
}

impl Driver {
    fn new(service: Arc<dyn Talks>, http: reqwest::Client, start: Start, engine: Engine) -> Driver {
        let apart = start.language == "fr";
        let pieces = || Pieces { spaced: service.writes_spaces(), any: false, space: false, apart };
        Driver {
            raised: Raised { to: service.hears_at(), last: 0 },
            heard: pieces(),
            says: pieces(),
            service,
            http,
            start,
            engine,
            held: Vec::new(),
            dialogue: Dialogue::default(),
            coming: Vec::new(),
            asks: Vec::new(),
            asked: None,
            speaks: false,
            to_know: Vec::new(),
            hushed: None,
            still: Instant::now(),
        }
    }

    async fn run(mut self) -> Result<()> {
        let gone = self.engine.events.clone();
        let mut first = true;
        loop {
            let mut line = tokio::select! {
                line = self.open() => line?,
                _ = gone.closed() => return Ok(()),
            };
            if std::mem::take(&mut first) {
                self.engine.tell(Event::Ready);
            }
            let then = self.serve(&mut line).await?;
            let closed = async {
                if let Some(last) = self.service.closes() {
                    line.socket.send(last).await?;
                }
                line.socket.close(None).await
            };
            let _ = tokio::time::timeout(CLOSES_IN, closed).await;
            if matches!(then, Then::Close) {
                return Ok(());
            }
            tracing::debug!(target: "speech", "{}: the talk's line is opened anew", self.service.who());
        }
    }

    async fn open(&self) -> Result<Opened> {
        let (service, who) = (&self.service, self.service.who());
        let opened = async {
            let mut socket = connect(service.opens(&self.http), who).await?;
            socket.send(service.begins(&self.start)).await.map_err(|why| anyhow!("{who}: {why}"))?;
            loop {
                let Some(message) = read(who, socket.next().await)? else { continue };
                for told in service.tells(&message) {
                    match told {
                        Told::Ready(until) => {
                            let lasts = until.map(|until| {
                                Duration::from_secs(until.saturating_sub(chrono::Utc::now().timestamp().max(0) as u64))
                            });
                            let lasts = lasts.unwrap_or(service.lasts()).saturating_sub(BEFORE_THE_END);
                            let now = Instant::now();
                            return Ok(Opened { socket, ends: now + lasts, came: now, asked: false });
                        }
                        Told::Refused(why) | Told::Over(why) => bail!("{who}: {}", short(&why)),
                        _ => {}
                    }
                }
            }
        };
        let opened = tokio::time::timeout(OPENS_IN, opened).await;
        opened.map_err(|_| anyhow!("{who}: the talk has not begun in {} s", OPENS_IN.as_secs()))?
    }

    async fn serve(&mut self, line: &mut Opened) -> Result<Then> {
        (self.speaks, self.still) = (false, Instant::now());
        loop {
            let anew = self.anew_at(line);
            if anew.is_some_and(|at| at <= Instant::now()) {
                return Ok(Then::Anew);
            }
            let looks = line.came + if line.asked { GONE_IN } else { ASKED_AFTER };
            let due = self.due_at().into_iter().chain(anew).fold(looks, Instant::min);
            tokio::select! {
                order = self.engine.next() => match order {
                    Some(order) => self.order(line, order).await?,
                    None => return Ok(Then::Close),
                },
                message = line.socket.next() => {
                    (line.came, line.asked) = (Instant::now(), false);
                    if let Some(message) = read(self.service.who(), message)? {
                        for told in self.service.tells(&message) {
                            self.told(line, told).await?;
                        }
                    }
                }
                _ = tokio::time::sleep_until(due) => {
                    self.is_there(line).await?;
                    self.due(line).await?;
                }
            }
        }
    }

    /// Nothing comes by the line: a service that is there answers a ping.
    async fn is_there(&self, line: &mut Opened) -> Result<()> {
        let silent = line.came.elapsed();
        if silent >= GONE_IN {
            bail!("{} is gone: nothing came for {} s", self.service.who(), GONE_IN.as_secs());
        }
        if silent >= ASKED_AFTER && !line.asked {
            line.asked = true;
            self.send(line, [Message::Ping(Default::default())]).await?;
        }
        Ok(())
    }

    /// When the line may be opened anew: its time is over, nobody speaks and nobody waits for an answer.
    fn anew_at(&self, line: &Opened) -> Option<Instant> {
        (self.asks.is_empty() && self.coming.is_empty()).then(|| line.ends.max(self.still + STILL))
    }

    fn due_at(&self) -> Option<Instant> {
        let coming = self.coming.iter().map(|one| one.settles);
        coming.chain(self.asks.iter().filter_map(|ask| ask.goes)).chain(self.dialogue.over_at()).min()
    }

    async fn due(&mut self, line: &mut Opened) -> Result<()> {
        let now = Instant::now();
        while let Some(at) = self.coming.iter().position(|one| one.settles <= now) {
            let one = self.coming.remove(at);
            self.asks(line, one).await?;
        }
        for at in 0..self.asks.len() {
            if self.asks[at].goes.is_some_and(|goes| goes <= now) {
                self.give(line, at).await?;
            }
        }
        if self.dialogue.over_at().is_some_and(|at| at <= now) {
            let said = self.dialogue.over();
            self.aside(said);
        }
        Ok(())
    }

    async fn order(&mut self, line: &mut Opened, order: Order) -> Result<()> {
        match order {
            Order::Sound(pcm) => {
                self.held.extend(pcm);
                while self.held.len() >= AT_ONCE {
                    let rest = self.held.split_off(AT_ONCE);
                    let piece = std::mem::replace(&mut self.held, rest);
                    let sound = self.service.sound(&self.raised.piece(&piece));
                    self.send(line, [sound]).await?;
                }
            }
            Order::Answer { ask, words, aloud } => {
                self.still = Instant::now();
                let Some(at) = self.asks.iter().position(|one| one.id == ask) else { return Ok(()) };
                let one = &mut self.asks[at];
                if aloud {
                    add(&mut one.said, &words);
                }
                add(if aloud { &mut one.say } else { &mut one.know }, &words);
                match self.service.gathers().filter(|_| !one.begun) {
                    Some(most) => one.goes = Some(one.goes.unwrap_or(Instant::now() + most)),
                    None => self.give(line, at).await?,
                }
            }
            Order::Answered(ask) => {
                self.still = Instant::now();
                let Some(at) = self.asks.iter().position(|one| one.id == ask) else { return Ok(()) };
                self.give(line, at).await?;
                let one = self.asks.remove(at);
                self.remember(Exchange { person: one.words, answer: one.said });
            }
            Order::Stopped { ask, why } => {
                self.still = Instant::now();
                let Some(at) = self.asks.iter().position(|one| one.id == ask) else { return Ok(()) };
                let one = self.asks.remove(at);
                if !one.begun {
                    self.send(line, self.service.answer(&one.id, "", &why, true)).await?;
                } else if !one.said.is_empty() {
                    self.remember(Exchange { person: one.words, answer: one.said });
                }
            }
            Order::Knows(words) => {
                self.to_know.push(words);
                self.teach(line).await?;
            }
            Order::Hush => {
                self.hushed = Some(Cut::now());
                self.send(line, self.service.hushes()).await?;
            }
        }
        Ok(())
    }

    async fn told(&mut self, line: &mut Opened, told: Told) -> Result<()> {
        let now = Instant::now();
        match told {
            Told::Ready(_) => {}
            Told::Sound(pcm) => {
                (self.speaks, self.still) = (true, now);
                if self.hushed.as_mut().is_some_and(|cut| cut.sounds(&pcm)) {
                    return Ok(());
                }
                if let Some(words) = self.hushed.take().map(Cut::over).filter(|words| !words.is_empty()) {
                    self.model_says(words);
                }
                self.engine.tell(Event::Sound(pcm));
            }
            Told::Heard(words, until) => {
                self.still = now;
                for one in &mut self.coming {
                    one.settles = (now + WORDS_SETTLE).min(one.most);
                }
                let words = self.heard.next(words);
                let before = self.dialogue.heard(&words, until);
                self.aside(before);
                self.engine.tell(Event::Heard(words));
                self.so_far();
            }
            Told::Says(words) => {
                self.still = now;
                let words = self.says.next(words);
                match self.hushed.as_mut() {
                    Some(cut) => cut.says(&words),
                    None => self.model_says(words),
                }
            }
            Told::Asks { id, reading, at } => {
                let (settles, most) = (now + WORDS_SETTLE, now + WORDS_MOST);
                self.coming.push(Coming { id, reading, at, settles, most });
            }
            Told::Forgets(ids) => {
                // The person's request stands, only the service takes its answer as something new.
                self.asks.iter_mut().filter(|ask| ids.contains(&ask.id)).for_each(|ask| ask.begun = true);
            }
            Told::Interrupted => {
                (self.speaks, self.hushed) = (false, None);
                self.engine.tell(Event::Interrupted);
                self.teach(line).await?;
            }
            Told::Silent => {
                (self.speaks, self.hushed) = (false, None);
                self.teach(line).await?;
            }
            Told::Leaves => line.ends = now,
            Told::Refused(why) => {
                tracing::warn!(target: "speech", "{} did not take a message: {}", self.service.who(), short(&why));
            }
            Told::Over(why) => bail!("{}: {}", self.service.who(), short(&why)),
        }
        Ok(())
    }

    /// A request and its words go to DuoWave.
    async fn asks(&mut self, line: &mut Opened, one: Coming) -> Result<()> {
        let words = self.dialogue.asks(one.at);
        let together = self.asked.is_some_and(|at| at.elapsed() < TOGETHER);
        let (words, reading) = match (words.is_empty(), one.reading.filter(|reading| !reading.trim().is_empty())) {
            (false, reading) => (words, reading),
            // The transcript is behind, or lost: the model's own words are all there is.
            (true, Some(reading)) if !together => (reading, None),
            (true, _) => return self.send(line, self.service.answer(&one.id, "", NO_WORDS, true)).await,
        };
        self.asked = Some(Instant::now());
        self.asks.push(Ask {
            id: one.id.clone(),
            words: words.clone(),
            said: String::new(),
            say: String::new(),
            know: String::new(),
            goes: None,
            begun: false,
        });
        self.engine.tell(Event::Asks(Request { id: one.id, words, reading }));
        Ok(())
    }

    /// What there is of an answer goes to the service.
    async fn give(&mut self, line: &mut Opened, at: usize) -> Result<()> {
        let one = &mut self.asks[at];
        let (say, know, first) = (std::mem::take(&mut one.say), std::mem::take(&mut one.know), !one.begun);
        (one.goes, one.begun) = (None, true);
        let messages = match say.is_empty() && know.is_empty() {
            true if first => self.service.answer(&one.id, "", DONE, true),
            true => return Ok(()),
            false => self.service.answer(&one.id, &say, &know, first),
        };
        self.send(line, messages).await
    }

    async fn teach(&mut self, line: &mut Opened) -> Result<()> {
        if self.speaks && self.service.learns_in_silence() {
            return Ok(());
        }
        for words in std::mem::take(&mut self.to_know) {
            self.send(line, self.service.knows(&words)).await?;
        }
        Ok(())
    }

    fn model_says(&mut self, words: String) {
        self.dialogue.says(&words);
        self.engine.tell(Event::Says(words));
        self.so_far();
    }

    fn so_far(&self) {
        if let Some(said) = self.dialogue.so_far() {
            self.engine.tell(Event::SoFar(said));
        }
    }

    fn aside(&mut self, said: Option<Exchange>) {
        if let Some(said) = said {
            self.remember(said.clone());
            self.engine.tell(Event::Aside(said));
        }
    }

    fn remember(&mut self, said: Exchange) {
        let mut kept = VecDeque::from(std::mem::take(&mut self.start.before));
        kept.push_back(said);
        while kept.len() > KEPT {
            kept.pop_front();
        }
        self.start.before = kept.into();
    }

    async fn send(&self, line: &mut Opened, messages: impl IntoIterator<Item = Message>) -> Result<()> {
        let who = self.service.who();
        for message in messages {
            let sent = tokio::time::timeout(SENDS_IN, line.socket.send(message)).await;
            sent.map_err(|_| anyhow!("{who} takes nothing"))?.map_err(|why| anyhow!("{who}: {why}"))?;
        }
        Ok(())
    }
}

fn add(to: &mut String, words: &str) {
    if !to.is_empty() {
        to.push(' ');
    }
    to.push_str(words.trim());
}

fn short(why: &str) -> String {
    why.chars().take(200).collect()
}

/// 16-bit samples as a service writes them.
pub(super) fn samples_of(sound: &Value) -> Vec<i16> {
    use base64::Engine as _;
    let bytes = sound.as_str().and_then(|text| base64::engine::general_purpose::STANDARD.decode(text).ok());
    bytes.unwrap_or_default().as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair)).collect()
}

/// The same the other way.
pub(super) fn written(pcm: &[i16]) -> String {
    use base64::Engine as _;
    let bytes: Vec<u8> = pcm.iter().flat_map(|sample| sample.to_le_bytes()).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::pretend::{line_service, Got, LineService};
    use super::*;

    /// A service with the plainest messages there can be: what it tells is written as it is.
    struct Plain {
        url: String,
        lasts: Duration,
        gathers: Option<Duration>,
    }

    impl Talks for Plain {
        fn who(&self) -> &'static str {
            "Plain"
        }
        fn opens(&self, http: &reqwest::Client) -> reqwest::RequestBuilder {
            http.get(&self.url)
        }
        fn begins(&self, start: &Start) -> Message {
            Message::text(format!("begin {}", start.before.len()))
        }
        fn lasts(&self) -> Duration {
            self.lasts
        }
        fn writes_spaces(&self) -> bool {
            true
        }
        fn gathers(&self) -> Option<Duration> {
            self.gathers
        }
        fn learns_in_silence(&self) -> bool {
            true
        }
        fn sound(&self, pcm: &[i16]) -> Message {
            Message::binary(pcm.iter().flat_map(|sample| sample.to_le_bytes()).collect::<Vec<u8>>())
        }
        fn answer(&self, ask: &str, say: &str, know: &str, first: bool) -> Vec<Message> {
            vec![Message::text(format!("{ask} {} say:{say} know:{know}", if first { "first" } else { "more" }))]
        }
        fn knows(&self, words: &str) -> Vec<Message> {
            vec![Message::text(format!("knows {words}"))]
        }
        fn hushes(&self) -> Vec<Message> {
            vec![Message::text("hush")]
        }
        fn tells(&self, message: &Value) -> Vec<Told> {
            let words = |name: &str| message[name].as_str().map(str::to_string);
            let told = [
                (message["ready"] == true).then_some(Told::Ready(None)),
                words("heard").map(|words| Told::Heard(words, message["until"].as_u64())),
                words("says").map(Told::Says),
                (message["sound"] == true)
                    .then(|| Told::Sound(vec![if message["pause"] == true { 400 } else { 5_000 }; 240])),
                (message["silent"] == true).then_some(Told::Silent),
                words("asks").map(|id| Told::Asks { id, reading: words("reading"), at: message["at"].as_u64() }),
                words("over").map(Told::Over),
            ];
            told.into_iter().flatten().collect()
        }
    }

    fn talk(service: &LineService) -> Talk {
        talk_as(service, Duration::from_secs(3_600), None)
    }

    fn talk_as(service: &LineService, lasts: Duration, gathers: Option<Duration>) -> Talk {
        let plain = Plain { url: service.url.clone(), lasts, gathers };
        Talk::with(Arc::new(plain), crate::test_http(), Start::default())
    }

    /// A service that is ready at once and tells all this at the first sound.
    async fn tells_all(told: Vec<Value>) -> LineService {
        let once = std::sync::atomic::AtomicBool::new(false);
        line_service(move |message| match message {
            Got::Text(text) if text.starts_with("begin") => vec![Got::Text(json!({ "ready": true }).to_string())],
            Got::Binary(_) if !once.swap(true, std::sync::atomic::Ordering::SeqCst) => {
                told.iter().map(|one| Got::Text(one.to_string())).collect()
            }
            _ => Vec::new(),
        })
        .await
    }

    /// The first `count` events of a talk that are not words or sound.
    async fn asks_and_asides(talk: &mut Talk, count: usize) -> Vec<Event> {
        let mut events = Vec::new();
        while events.len() < count {
            let event = tokio::time::timeout(Duration::from_secs(5), talk.next()).await.expect("an event in time");
            match event.expect("the talk goes on") {
                Event::Ready | Event::Sound(_) | Event::Heard(_) | Event::Says(_) | Event::SoFar(_) => {}
                event => events.push(event),
            }
        }
        events
    }

    fn asks(id: &str, words: &str) -> Event {
        Event::Asks(Request { id: id.into(), words: words.into(), reading: None })
    }

    fn exchange(person: &str, answer: &str) -> Exchange {
        Exchange { person: person.into(), answer: answer.into() }
    }

    #[tokio::test]
    async fn a_request_has_the_words_that_came_after_it_and_one_phrase_makes_one_request() {
        let service = tells_all(vec![
            json!({ "heard": "Включи свет", "until": 700 }),
            json!({ "asks": "a", "at": 1_000 }),
            json!({ "asks": "b", "at": 1_010 }),
            json!({ "heard": " и скажи погоду.", "until": 950 }),
        ])
        .await;
        let mut talk = talk(&service);
        talk.hear(vec![1; AT_ONCE]);
        assert_eq!(asks_and_asides(&mut talk, 1).await, [asks("a", "Включи свет и скажи погоду.")]);
        // The second one is told that it has no words of its own.
        service
            .until(|lines| lines[0].texts().iter().any(|text| *text == format!("b first say: know:{NO_WORDS}")))
            .await;
        talk.answer("a", "Свет горит.", true);
        talk.answer("a", " Там +5.", true);
        talk.answered("a");
        talk.answer("nobody", "Это никуда.", true);
        service.until(|lines| lines[0].texts().iter().any(|text| text == "a more say:Там +5. know:")).await;
        assert!(service.lines()[0].texts().contains(&"a first say:Свет горит. know:".to_string()));
        assert!(!service.lines()[0].texts().iter().any(|text| text.contains("nobody") || text.contains(DONE)));
    }

    #[tokio::test]
    async fn an_answer_goes_at_once_where_the_service_takes_only_one() {
        let service =
            tells_all(vec![json!({ "heard": "Что по делам?" }), json!({ "asks": "a" }), json!({ "sound": true })])
                .await;
        let mut talk = talk_as(&service, Duration::from_secs(3_600), Some(Duration::from_millis(200)));
        talk.hear(vec![1; AT_ONCE]);
        asks_and_asides(&mut talk, 1).await;
        talk.answer("a", "Первое.", true);
        talk.answer("a", "Второе.", true);
        // It speaks now: what it is only to know waits.
        talk.knows("чайник");
        service.until(|lines| lines[0].texts().iter().any(|text| text == "a first say:Первое. Второе. know:")).await;
        talk.answer("a", "Третье.", true);
        talk.answered("a");
        service.until(|lines| lines[0].texts().iter().any(|text| text == "a more say:Третье. know:")).await;
        assert!(!service.lines()[0].texts().iter().any(|text| text.starts_with("knows")));
        // Nothing to say at all: the service hears that too, once.
        drop(talk);
        let service = tells_all(vec![json!({ "heard": "Свет" }), json!({ "asks": "a" })]).await;
        let mut talk = talk_as(&service, Duration::from_secs(3_600), Some(Duration::from_millis(200)));
        talk.hear(vec![1; AT_ONCE]);
        asks_and_asides(&mut talk, 1).await;
        talk.answered("a");
        talk.knows("чайник");
        service.until(|lines| lines[0].texts().iter().any(|text| text == "knows чайник")).await;
        assert!(service.lines()[0].texts().contains(&format!("a first say: know:{DONE}")));
    }

    #[tokio::test]
    async fn a_stopped_answer_is_not_said_to_its_end_and_the_service_is_told_once() {
        let service = tells_all(vec![json!({ "heard": "Найди билеты" }), json!({ "asks": "a" })]).await;
        let mut talk = talk_as(&service, Duration::from_secs(3_600), Some(Duration::from_secs(5)));
        talk.hear(vec![1; AT_ONCE]);
        asks_and_asides(&mut talk, 1).await;
        talk.answer("a", "Ищу билеты в Бангкок.", true);
        talk.stopped("a", "The person has said more.");
        talk.answer("a", "Нашла три.", true);
        talk.answered("a");
        talk.knows("чайник");
        service.until(|lines| lines[0].texts().iter().any(|text| text == "knows чайник")).await;
        let of_it: Vec<String> = service.lines()[0].texts().into_iter().filter(|text| text.starts_with("a ")).collect();
        assert_eq!(of_it, ["a first say: know:The person has said more."]);
        // An answer it has begun is only over.
        let service = tells_all(vec![json!({ "heard": "Как погода?" }), json!({ "asks": "a" })]).await;
        let mut talk = talk_as(&service, Duration::from_secs(3_600), None);
        talk.hear(vec![1; AT_ONCE]);
        asks_and_asides(&mut talk, 1).await;
        talk.answer("a", "Там +5.", true);
        talk.stopped("a", "The person stopped it.");
        talk.knows("чайник");
        service.until(|lines| lines[0].texts().iter().any(|text| text == "knows чайник")).await;
        let of_it: Vec<String> = service.lines()[0].texts().into_iter().filter(|text| text.starts_with("a ")).collect();
        assert_eq!(of_it, ["a first say:Там +5. know:"]);
    }

    #[tokio::test]
    async fn a_line_whose_time_is_over_is_opened_anew_in_silence_and_knows_what_was_said() {
        let service = tells_all(vec![json!({ "heard": "Как дела?" }), json!({ "says": "Всё хорошо, а у вас?" })]).await;
        let mut talk = talk_as(&service, BEFORE_THE_END, None);
        talk.hear(vec![1; AT_ONCE]);
        assert_eq!(asks_and_asides(&mut talk, 1).await, [Event::Aside(exchange("Как дела?", "Всё хорошо, а у вас?"))]);
        service.until(|lines| lines.len() == 2 && lines[0].closed && !lines[1].messages.is_empty()).await;
        assert_eq!(service.lines()[1].texts()[0], "begin 1");
        assert!(tokio::time::timeout(Duration::from_millis(100), talk.next()).await.is_err(), "nobody is told of it");
    }

    #[tokio::test]
    async fn what_the_two_are_saying_is_told_before_it_is_over() {
        let service = tells_all(vec![
            json!({ "says": "Солнечный свет" }),
            json!({ "heard": "Почему небо голубое?" }),
            json!({ "says": " рассеивается в воздухе." }),
        ])
        .await;
        let mut talk = talk(&service);
        talk.hear(vec![1; AT_ONCE]);
        let mut told = Vec::new();
        while told.len() < 3 {
            match talk.next().await.expect("the talk goes on") {
                Event::SoFar(said) => told.push((said, false)),
                Event::Aside(said) => told.push((said, true)),
                _ => {}
            }
        }
        let whole = exchange("Почему небо голубое?", "Солнечный свет рассеивается в воздухе.");
        let begun = exchange("Почему небо голубое?", "Солнечный свет");
        assert_eq!(told, [(begun, false), (whole.clone(), false), (whole, true)]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_word_or_two_are_an_answer_when_nothing_follows_them() {
        let said = |person: &str, model: &str| {
            let mut dialogue = Dialogue::default();
            assert_eq!(dialogue.heard(person, None), None);
            dialogue.says(model);
            (dialogue.over_at().map(|at| at - Instant::now()), dialogue.so_far())
        };
        let answered = |person: &str, model: &str| Some(exchange(person, model));
        assert_eq!(
            said("Какая столица у Австралии?", "Канберра."),
            (Some(STALE), answered("Какая столица у Австралии?", "Канберра."))
        );
        assert_eq!(said("Спасибо", "Пожалуйста!"), (Some(STALE), answered("Спасибо", "Пожалуйста!")));
        assert_eq!(said("Как дела?", ""), (None, None), "it has not answered yet");
        assert_eq!(said("Привет.", "Привет, всё хорошо."), (Some(STILL), answered("Привет.", "Привет, всё хорошо.")));
    }

    #[tokio::test]
    async fn a_service_that_is_silent_is_there_while_it_answers_and_gone_when_nothing_comes() {
        let service = line_service(|message| match message {
            Got::Text(text) if text.starts_with("begin") => vec![Got::Text(json!({ "ready": true }).to_string())],
            Got::Binary(_) => vec![Got::Deaf],
            _ => Vec::new(),
        })
        .await;
        let mut talk = talk(&service);
        assert_eq!(talk.next().await, Some(Event::Ready));
        assert!(tokio::time::timeout(GONE_IN * 2, talk.next()).await.is_err(), "silent, and there");
        talk.hear(vec![1; AT_ONCE]);
        let over = tokio::time::timeout(GONE_IN * 2, talk.next()).await.expect("told that it is gone");
        assert!(matches!(&over, Some(Event::Over(why)) if why.contains("gone")), "{over:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn the_words_of_a_cut_reply_go_with_its_sound() {
        let (loud, pause) = (vec![5_000; 240], vec![400; 240]);
        let mut cut = Cut::now();
        cut.says("река ");
        assert!(cut.sounds(&loud));
        tokio::time::advance(HUSHED / 2).await;
        // A word of its next sentence, and the sentence after it.
        cut.says("За рекой");
        assert!(cut.sounds(&loud));
        cut.says(" лес ");
        tokio::time::advance(HUSHED / 2).await;
        cut.says("Хорошо, ");
        assert!(cut.sounds(&pause));
        tokio::time::advance(HUSHED / 2).await;
        cut.says("молчу. ");
        assert!(!cut.sounds(&loud));
        assert_eq!(cut.over(), "Хорошо, молчу. ");
    }

    #[tokio::test]
    async fn sound_after_a_hush_is_not_heard_until_the_next_reply() {
        let service = line_service(|message| match message {
            Got::Text(text) if text.starts_with("begin") => vec![Got::Text(json!({ "ready": true }).to_string())],
            Got::Binary(pcm) => {
                let pause = pcm.iter().all(|byte| *byte == 0);
                let mut told = json!({ "sound": true, "pause": pause });
                if !pause {
                    told["says"] = json!("раз");
                }
                vec![Got::Text(told.to_string())]
            }
            _ => Vec::new(),
        })
        .await;
        let mut talk = talk(&service);
        assert_eq!(talk.next().await, Some(Event::Ready));
        talk.hear(vec![1; AT_ONCE]);
        assert!(matches!(talk.next().await, Some(Event::Says(words)) if words.trim() == "раз"));
        assert_eq!(talk.next().await, Some(Event::Sound(vec![5_000; 240])));
        talk.hush();
        talk.hear(vec![1; AT_ONCE * 2]);
        assert!(tokio::time::timeout(Duration::from_millis(300), talk.next()).await.is_err());
        // It sends its silence as sound: the next reply is heard after it all the same.
        for _ in 0..8 {
            tokio::time::sleep(HUSHED / 8).await;
            talk.hear(vec![0; AT_ONCE]);
        }
        talk.hear(vec![1; AT_ONCE]);
        let reply = async {
            loop {
                match talk.next().await {
                    Some(Event::Sound(pcm)) if is_pause(&pcm) => {}
                    other => return other,
                }
            }
        };
        let reply = tokio::time::timeout(Duration::from_secs(2), reply).await;
        assert!(matches!(&reply, Ok(Some(Event::Says(words))) if words.trim() == "раз"), "its own words: {reply:?}");
        assert_eq!(talk.next().await, Some(Event::Sound(vec![5_000; 240])));
    }

    #[tokio::test(start_paused = true)]
    async fn what_they_say_without_duowave_is_told_and_a_nod_is_no_answer() {
        let after = |ms| tokio::time::advance(Duration::from_millis(ms));
        let mut said = Dialogue::default();
        assert_eq!(said.heard("Включи", None), None);
        said.says("Угу.");
        after(1_500).await;
        assert_eq!(said.heard(" свет", None), None, "the phrase goes on");
        said.says("В какой комнате?");
        after(200).await;
        assert_eq!(said.heard(" пожалуйста.", None), None, "a word that came late");
        after(1_500).await;
        assert_eq!(said.heard("На кухне.", None), Some(exchange("Включи свет пожалуйста.", "В какой комнате?")));
        assert_eq!(said.asks(Some(5_000)), "На кухне.");
        said.says("Сейчас включу, одну секунду.");
        assert_eq!(said.over_at(), None, "it speaks of the request");
        assert_eq!(said.heard(" Да.", Some(4_900)), None, "said before the request was made");
        assert_eq!(said.heard("Спасибо", Some(9_000)), None);
        said.says("Не за что, обращайтесь!");
        after(2_000).await;
        assert!(said.over_at().is_some_and(|at| at <= Instant::now()));
        assert_eq!(said.over(), Some(exchange("Спасибо", "Не за что, обращайтесь!")));
        // A television the model did not answer is no part of what the person says a while later.
        said.heard("…и к другим новостям.", None);
        after(6_000).await;
        said.heard("Который час?", None);
        assert_eq!(said.asks(None), "Который час?");
    }

    #[test]
    fn a_transcript_without_spaces_gets_them_and_one_with_them_does_not() {
        let joined = |pieces: &[&str]| {
            let mut next = Pieces { spaced: false, any: false, space: false, apart: false };
            pieces.iter().map(|piece| next.next(piece.to_string())).collect::<String>()
        };
        assert_eq!(joined(&["Включи", "свет", ", пожалуйста"]), "Включи свет, пожалуйста");
        assert_eq!(joined(&["Включи", " св", "ет", " на кухне"]), "Включи свет на кухне");
        // One space of the two Gemini puts between its pieces.
        assert_eq!(joined(&["Всё отлично, ", " я готова ", "помочь."]), "Всё отлично, я готова помочь.");
        // OpenAI's words of the person.
        assert_eq!(joined(&["Привет", " !", " Как", " дела", " ?"]), "Привет! Как дела?");
    }

    #[test]
    fn a_sound_is_raised_piece_after_piece_as_if_it_were_one() {
        let sound: Vec<i16> = (0..3_200).map(|at| (at % 160) * 100).collect();
        let mut whole = Raised { to: VOICE_RATE, last: 0 };
        let mut parts = Raised { to: VOICE_RATE, last: 0 };
        let together: Vec<i16> = sound.chunks(1_600).flat_map(|piece| parts.piece(piece)).collect();
        assert_eq!(whole.piece(&sound), together);
        assert_eq!(together.len(), 4_800);
        assert_eq!(Raised { to: RATE, last: 0 }.piece(&sound), sound);
    }

    #[test]
    fn the_model_is_told_whom_it_speaks_as_and_what_is_not_its_own_to_do() {
        let start = Start { character: "Deevi, warm and brief.".into(), language: "de".into(), before: Vec::new() };
        let told = instructions(&start, "To hand something over, ring the bell.");
        assert!(told.contains("Deevi, warm and brief.") && told.contains("speak German"), "{told}");
        assert!(told.contains("remembers. To hand something over, ring the bell.\n"), "{told}");
        assert!(!told.contains("  "), "a line is one line: {told}");
        assert!(!instructions(&Start::default(), "").contains("Whom you speak as"));
    }
}
