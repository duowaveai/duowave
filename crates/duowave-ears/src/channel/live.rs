//! The live talk (docs/plans/audio-providers.md, stage 4; docs/plans/audio-thinking-contract.md, «Live voice»): in a
//! call the person began on this computer or on their phone (docs/plans/phone-live-voice.md) a live model hears them and
//! speaks with them by itself, and gives every request to DuoWave, which thinks. For Thinking it is a talk like any other:
//! a request comes through the door as a phrase, and its answer goes back as the same events.
//!
//! - `LiveTalks` is the one place where a model is plugged in: it opens a talk (`services::live::Talk`), sound in, sound,
//!   words and requests out. A model that thinks by itself with DuoWave's tools is another `LiveTalks`, whose talk runs
//!   the tools behind it and never gives a request; nothing here changes for it.
//! - The microphone goes to the model all the while the call stands: no window opens and no pause ends a phrase. The
//!   channel's own ear stays for what the model must not hear for us, and the model hears silence then: the answer to a
//!   dangerous question (docs/plans/dangerous-yes.md), a part's session, an app's word.
//! - The answer is DuoWave's, the voice is the model's. What it does not say in time is said by our own voice. Private
//!   words, a dangerous question and the notices are always ours to say.
//! - A stop, «подожди» and a phrase said over the answer are found in the person's words here too: the sound waiting in
//!   the port ends at once, whatever the model does.
//! - A line that broke or never opened ends the model's part, not the call: our own ear and voice go on with it.

use futures::future::BoxFuture;
use futures::stream::FuturesUnordered;

use super::endpoint::{level, Loudness};
use super::*;
use crate::speech::services::live::{is_pause, Cut, Event as Line, Exchange, Request, Talk, VOICE_RATE};

/// The home's live model.
pub trait LiveTalks: Send + Sync {
    /// One is chosen, and it may be talked with.
    fn ready(&self) -> bool;
    /// A talk with it begins. `person`: who speaks here, by id; `before`: what was said here just before. None: there is
    /// no such model any more.
    fn open(&self, person: Option<&str>, before: Vec<Exchange>) -> Option<LiveTalk>;
    /// The line of a talk with `service` opened, or is over by itself and `why`: the settings tell of it. Back: why, in
    /// a person's words.
    fn went(&self, service: &'static str, why: Option<&str>) -> Option<String>;
    /// What is said now is for our own ear alone: a dangerous question waits for its answer here.
    fn own_ear(&self) -> bool;
}

/// A talk with a live model, and which one it is.
pub struct LiveTalk {
    /// The service by its id, and by its name for people.
    pub service: &'static str,
    pub title: &'static str,
    pub model: String,
    pub talk: Talk,
}

/// Silent for this long, the model has said what it had to say.
const SETTLES: Duration = Duration::from_millis(700);
/// The room still sounds with the model's last word.
const ECHO: Duration = Duration::from_millis(300);
/// No more words for this long: they are read for a stop.
const READS_AFTER: Duration = Duration::from_millis(350);
/// Words after a pause this long are another phrase.
const APART: Duration = Duration::from_millis(1_500);
/// The least a voice takes for a character: an answer that sounded less is not said yet.
const CHAR_LEAST: Duration = Duration::from_millis(35);
/// What it takes for one mostly: how much of a cut answer was heard.
const CHAR_USUAL: Duration = Duration::from_millis(55);
/// Silent for this long after some of an answer, the model has said it in fewer words.
const SHORTER: Duration = Duration::from_millis(2_500);
/// Not a sound of an answer for this long: our own voice says it.
const UNSAID: Duration = Duration::from_secs(8);
/// This much of a long answer is some of it, not the end of what was said before it.
const SOME: Duration = Duration::from_secs(1);
/// A line not open by then never opens.
const OPENS_IN: Duration = Duration::from_secs(6);
/// The sound kept meanwhile for our own ear.
const KEPT_SOUND: usize = RATE as usize * 8;
/// Nobody has said a word for this long: a notice may be told, the call may end.
const STILL: Duration = Duration::from_millis(1_200);
/// Words that came to nothing are shown for this long: a television's, or a talk between people.
const SHOWN: Duration = Duration::from_secs(5);
/// On a phone's screen a sentence of the model's stands after the person's words it answers. They are all there once no
/// more of them came for this long…
const WORDS_SETTLE: Duration = Duration::from_millis(300);
/// …and are not waited for longer than this after its first word: later ones are of the next phrase (`services::live`).
const WORDS_LATE: Duration = Duration::from_secs(1);
/// The call ends this long after its closing word: the model may have a word to say, and the person too.
const CLOSES_IN: Duration = Duration::from_millis(2_500);
/// None of a reply comes back as words sooner than this after its first sound: it has to be said, heard and written down.
const BACK_IN: Duration = Duration::from_millis(500);
/// A request with the words of a stop this soon after it is that stop.
const SAME_STOP: Duration = Duration::from_secs(3);
/// While words come, the call's quiet is over this much later at most: a TV must not hold it open.
const QUIET_MORE: Duration = Duration::from_secs(15);
/// No call of a live model is longer: every minute of it costs, and one forgotten beside a TV would go on for days.
const LONGEST: Duration = Duration::from_secs(60 * 60);
/// What a line opened later is told of the talk so far, and for how long.
const EXCHANGES: usize = 10;
const EXCHANGES_FOR: Duration = Duration::from_secs(10 * 60);

/// What the model is told of a request that gets no answer.
const STOPPED: &str = "The person stopped this. Say nothing about it.";
const SAID_MORE: &str = "The person has said more. All of it is answered with their next request. Say nothing now.";
const OUR_EAR: &str = "DuoWave is asking the person something itself and hears the answer itself. Say nothing now.";
const ON_THE_SCREEN: &str = "DuoWave waits for the person's answer on the screen. Tell them so in one short sentence.";
const TO_ANOTHER: &str = "The person said this to another device. Say nothing.";
const NOT_ANSWERED: &str = "DuoWave could not answer, and it tells the person so itself. Say nothing.";
const SAID_BY_US: &str = "DuoWave has said the answer itself. Say nothing.";

/// Words our own voice says in a live call: the model is to know them.
pub(super) fn said_by_us(words: &str) -> String {
    format!("DuoWave tells the person in its own voice: {words}")
}

/// What was said here: when, and with whom.
pub(super) type Kept = (Instant, Option<String>, Exchange);

/// What the line has for the channel.
pub(super) enum LiveTold {
    Line(Option<Line>),
    /// A piece of the model's voice is over. False: the device never told that it was said.
    Played(bool),
    /// Something waited for its time.
    Due,
}

/// The line's next word, or never.
pub(super) async fn next(line: &mut Option<LiveLine>) -> LiveTold {
    let Some(line) = line.as_mut() else { return std::future::pending().await };
    let due = line.due_at();
    tokio::select! {
        event = line.talk.next() => LiveTold::Line(event),
        Some(whole) = line.voice.pieces.next() => LiveTold::Played(whole),
        _ = async {
            match due {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        } => LiveTold::Due,
    }
}

/// The line to the live model of a call.
pub(super) struct LiveLine {
    talk: Talk,
    service: &'static str,
    title: &'static str,
    model: String,
    began: Instant,
    ready: bool,
    /// What the microphone heard before the line opened: our own ear's, if it never does.
    kept: Vec<i16>,
    /// The call is not the model's any more: it hears nothing, says its answer to the end and goes.
    leaves: bool,
    /// When the microphone last gave a frame, and whether it gave any.
    sound_at: Instant,
    heard_any: bool,
    /// When a voice of the computer's last sounded.
    echo_at: Option<Instant>,
    loudness: Loudness,
    words: Words,
    voice: Voice,
    given: Option<Given>,
    /// What our own voice says once the model is silent.
    then: Vec<Say>,
    asked: Option<Asked>,
    /// The turn the person has spoken over, and when.
    over: Option<(Instant, String)>,
    /// Words that quieted a turn: nothing of them goes to Thinking.
    quieted: Option<(Instant, String)>,
    /// The call ends then: its closing word was said.
    closes: Option<Instant>,
    /// The trip the call's button began: its first phrase's.
    trip: Option<Arc<RequestHandle>>,
    /// What the two are saying without DuoWave now.
    so_far: Option<Exchange>,
    /// The person's words of it that a phone's screen has as a line already.
    lined: String,
    asks: u32,
    asides: u32,
}

/// The person's words as the line writes them.
#[derive(Default)]
struct Words {
    text: String,
    /// Up to here a phone's screen has them as a line already.
    lined: usize,
    from: Option<Instant>,
    at: Option<Instant>,
    unread: bool,
}

impl Words {
    fn add(&mut self, words: &str) {
        let now = Instant::now();
        if self.at.is_none_or(|at| now - at >= APART) {
            *self = Words { from: Some(now), ..Words::default() };
        }
        self.text.push_str(words);
        (self.at, self.unread) = (Some(now), true);
    }

    fn came_within(&self, time: Duration) -> bool {
        self.at.is_some_and(|at| at.elapsed() < time)
    }

    /// How long the phrase took, in ms.
    fn ms(&self) -> u64 {
        self.from.map_or(0, |from| from.elapsed().as_millis() as u64)
    }
}

/// The model's voice on its way to the person.
struct Voice {
    /// As the port has them: how much is gathered before the first sound, and how long after its time a piece it never
    /// told the end of is taken as played. None: it tells of every one.
    gathers: Duration,
    lost: Option<Duration>,
    /// The pieces the port plays, and when the last of them is over.
    pieces: FuturesUnordered<BoxFuture<'static, bool>>,
    until: Instant,
    /// What waits for more sound, or for our own voice to end.
    held: Vec<i16>,
    held_from: Option<Instant>,
    /// Since when it is silent; None: it sounds.
    silent_from: Option<Instant>,
    /// The reply that sounds now; none before its first sound and once it is over.
    reply: Option<Sounding>,
    /// Its words and when the first of them came, those of the sentence not whole yet, and of the reply before it.
    words: String,
    words_from: Option<Instant>,
    sentence: String,
    before: String,
    /// Its sentences a phone's screen waits for.
    unshown: Vec<String>,
    /// When the model fell silent for the person by itself: their words are awaited.
    yields: Option<Instant>,
    /// The rest of a reply that was cut may still come.
    rest: Option<Cut>,
}

impl Voice {
    fn new(port: &dyn AudioPort) -> Voice {
        let now = Instant::now();
        Voice {
            gathers: port.gathers(),
            lost: port.unheard().is_none().then(|| port.play_grace()),
            pieces: FuturesUnordered::new(),
            until: now,
            held: Vec::new(),
            held_from: None,
            silent_from: Some(now),
            reply: None,
            words: String::new(),
            words_from: None,
            sentence: String::new(),
            before: String::new(),
            unshown: Vec::new(),
            yields: None,
            rest: None,
        }
    }

    fn sounds(&self) -> bool {
        self.silent_from.is_none()
    }

    fn silent_for(&self) -> Option<Duration> {
        self.silent_from.map(|from| from.elapsed())
    }

    /// When its silence means that it has said all it wanted to.
    fn rests_at(&self) -> Option<Instant> {
        self.reply.as_ref()?;
        match self.silent_from {
            Some(from) => Some(from + SETTLES),
            None => self.lost.filter(|_| self.held.is_empty()).map(|lost| self.until + lost),
        }
    }

    /// The reply is over.
    fn rests(&mut self) -> Option<Sounding> {
        if self.sounds() {
            self.pieces = FuturesUnordered::new();
            self.silent_from = Some(Instant::now());
        }
        self.before = std::mem::take(&mut self.words);
        self.words_from = None;
        self.sentence.clear();
        self.unshown.clear();
        let reply = self.reply.take()?;
        Some(Sounding { text: self.before.trim().to_string(), ..reply })
    }

    /// It is cut here. How much of it nobody has heard: of what the port had, as the port tells it, where it does.
    fn stops(&mut self, unheard: Option<Duration>) -> Duration {
        let now = Instant::now();
        let left = unheard.unwrap_or_else(|| self.until.saturating_duration_since(now)) + length(&self.held);
        self.pieces = FuturesUnordered::new();
        self.held.clear();
        self.held_from = None;
        self.until = now;
        self.silent_from.get_or_insert(now);
        left
    }
}

/// How long a piece of the model's voice sounds.
fn length(pcm: &[i16]) -> Duration {
    Duration::from_secs_f64(pcm.len() as f64 / f64::from(VOICE_RATE))
}

/// The lines of an answer the model was given to say, until they are said.
struct Given {
    /// Their ids in the turn, and how many characters each has.
    lines: Vec<(u64, u32)>,
    at: Instant,
    /// How much of the model's voice has come since the first of them.
    came: Duration,
}

/// A question of DuoWave's waits for its answer, or a work has just told of itself.
struct Asked {
    answer_to: Option<String>,
    after: Option<After>,
    until: Instant,
}

impl LiveLine {
    fn new(opened: LiveTalk, port: &dyn AudioPort) -> LiveLine {
        let now = Instant::now();
        LiveLine {
            talk: opened.talk,
            service: opened.service,
            title: opened.title,
            model: opened.model,
            began: now,
            ready: false,
            kept: Vec::new(),
            leaves: false,
            sound_at: now,
            heard_any: false,
            echo_at: None,
            loudness: Loudness::new(),
            words: Words::default(),
            voice: Voice::new(port),
            given: None,
            then: Vec::new(),
            asked: None,
            over: None,
            quieted: None,
            closes: None,
            trip: None,
            so_far: None,
            lined: String::new(),
            asks: 0,
            asides: 0,
        }
    }

    /// The person's phrase so far, for the strip and a phone's screen.
    pub(super) fn heard(&self) -> Option<String> {
        let text = match self.words.lined {
            0 => self.words.text.trim(),
            lined => worded(&self.words.text[lined..]),
        };
        (!text.is_empty() && self.words.came_within(SHOWN)).then(|| text.to_string())
    }

    /// When what the model has said goes to a phone's screen: the person's words before it are all there, or are waited
    /// for no more.
    fn shows_at(&self) -> Option<Instant> {
        let voice = &self.voice;
        let most = voice.words_from.filter(|_| voice.reply.is_some() && !voice.unshown.is_empty())? + WORDS_LATE;
        let settled = self.words.at.filter(|_| self.so_far.is_some()).map(|at| at + WORDS_SETTLE);
        Some(settled.map_or(most, |at| at.min(most)))
    }

    /// The service that hears the call now, by its id and for people.
    pub(super) fn serves(&self) -> Option<(&'static str, &'static str)> {
        (!self.leaves).then_some((self.service, self.title))
    }

    fn due_at(&self) -> Option<Instant> {
        let reads = self.words.at.filter(|_| self.words.unread).map(|at| at + READS_AFTER);
        let plays = self.voice.held_from.map(|from| from + self.voice.gathers);
        reads.into_iter().chain(plays).chain(self.voice.rests_at()).chain(self.shows_at()).min()
    }

    /// The line `id` of the answer is the model's to say, or waits for its silence.
    fn has(&self, id: u64) -> bool {
        self.given.as_ref().is_some_and(|given| given.lines.iter().any(|(given, _)| *given == id))
            || self.then.iter().any(|say| said_as(say) == Some(id))
    }

    /// Nobody speaks, and no question waits for its answer.
    fn quiet(&self) -> bool {
        !self.voice.sounds() && !self.words.came_within(STILL) && self.asked.is_none()
    }
}

impl Actor {
    // ── whose the call is ─────────────────────────────────────────────────────────────────────────────────────────

    /// The home has a live model, and this device says answers aloud and can play its voice.
    pub(super) fn live_ready(&self) -> bool {
        self.deps.takes_live(self.voice_settings().aloud)
    }

    /// The call is the model's now.
    fn live_serves(&self) -> bool {
        self.session.as_ref().is_some_and(|session| session.live && session.muted_from.is_none())
    }

    /// What is said now is for our own ear alone.
    fn own_ear(&self) -> bool {
        self.deps.live.as_ref().is_some_and(|live| live.own_ear())
    }

    /// The model hears while a turn thinks, so our own ear need not. Its line opens now, if it has none.
    pub(super) fn live_hears_on(&mut self) -> bool {
        self.live_serves() && !self.own_ear() && (self.live.is_some() || self.live_opens())
    }

    /// The state is the model's listening.
    pub(super) fn live_listening(&self) -> bool {
        self.state == State::Listening && self.ear.is_none()
    }

    pub(super) fn live_sounds(&self) -> bool {
        self.live.as_ref().is_some_and(|line| line.voice.sounds())
    }

    /// The person speaks to the model now.
    pub(super) fn live_spoken_to(&self) -> bool {
        self.live.as_ref().is_some_and(|line| !line.leaves && line.words.came_within(STILL))
    }

    /// A turn the model answers is not over yet: the model speaks, or has just fallen silent for the person, whose words
    /// tell what of it.
    pub(super) fn live_holds(&self, turn: &Turn) -> bool {
        let yields = |line: &LiveLine| line.voice.yields.is_some_and(|at| at.elapsed() < STILL);
        turn.ask.is_some() && self.live.as_ref().is_some_and(|line| line.voice.sounds() || yields(line))
    }

    /// The model listens, and nobody speaks to it.
    pub(super) fn live_quiet(&self) -> bool {
        self.live_listening() && self.turn.is_none() && self.live.as_ref().is_some_and(LiveLine::quiet)
    }

    /// Our own voice speaks, or is about to; not a line of ours that waits for the model's silence.
    fn ours_sound(&self) -> bool {
        let ours = |id: u64| !self.live.as_ref().is_some_and(|line| line.has(id));
        let turn = self.turn.as_ref();
        self.telling.is_some()
            || self.ring_saying.is_some()
            || self.own_saying.as_ref().is_some_and(|(id, _)| ours(*id))
            || turn.is_some_and(|turn| turn.said.iter().any(|(id, _, done)| done.is_none() && ours(*id)))
    }

    // ── the line ──────────────────────────────────────────────────────────────────────────────────────────────────

    /// What is said next is the model's to hear. False: our own ear's.
    pub(super) fn live_listens(&mut self, opened: Opened, after: Option<After>, answer_to: Option<&str>) -> bool {
        if opened == Opened::Word || !self.live_serves() || self.deps.port.access() == Access::Denied {
            return false;
        }
        let mut answer_to = answer_to.map(str::to_string);
        if self.own_ear() {
            if self.deps.hear.ready() {
                return false;
            }
            // Nobody of ours to hear it: the question waits on the screen, a live model's words answer none (`Thought`).
            if let Some(question) = answer_to.take() {
                self.deps.thinking.tell(News::new(Told::NoAnswer { question }));
            }
        }
        if self.live.is_none() && !self.live_opens() {
            return false;
        }
        self.problem = None;
        self.quiet_next = false;
        self.tone_at = None;
        self.window_until = None;
        self.view.send_modify(|view| view.phrase = None);
        let begins = self.call_begins();
        let until = Instant::now() + Duration::from_millis(self.window_ms());
        if let Some(line) = self.live.as_mut() {
            line.leaves = false;
            // Its start sounds in the room as a voice does.
            line.echo_at = begins.map(|ms| Instant::now() + Duration::from_millis(ms)).or(line.echo_at);
            if answer_to.is_some() || after.is_some() {
                line.asked = Some(Asked { answer_to, after, until });
            }
        }
        self.set(if self.live_sounds() { State::Speaking } else { State::Listening });
        true
    }

    /// A line opens. False: there is no model any more, the call goes on with our own ear.
    fn live_opens(&mut self) -> bool {
        let person = self.person_id();
        self.exchanges.retain(|(at, _, _)| at.elapsed() < EXCHANGES_FOR);
        let theirs = self.exchanges.iter().filter(|(_, whose, _)| *whose == person);
        let before = theirs.map(|(_, _, said)| said.clone()).collect();
        let opened = self.deps.live.as_ref().and_then(|live| live.open(person.as_deref(), before));
        let Some(opened) = opened else {
            if let Some(session) = self.session.as_mut() {
                session.live = false;
            }
            return false;
        };
        tracing::info!(target: "talk", "the call is a live model's: {} ({})", opened.model, opened.service);
        if let Some(parked) = self.parked.take() {
            opened.talk.knows(&format!("The person began a phrase before and did not finish it: {}", parked.text));
        }
        self.live = Some(LiveLine::new(opened, self.deps.port.as_ref()));
        true
    }

    /// The key's tap opened our own ear before anybody knew that it was a call: the model hears from here, unless
    /// somebody speaks into that ear already.
    pub(super) fn live_takes_ear(&mut self) -> bool {
        let unused = |ear: &mut Ear| {
            !ear.endpoint.spoke() && ear.ending.is_none() && ear.answer_to.is_none() && ear.word.is_none()
        };
        if !self.live_serves() || self.own_ear() {
            return false;
        }
        let Some(ear) = self.ear.take_if(unused) else { return false };
        if let Some(text) = ear.goes_on {
            self.parked = Some(Parked { text, until: Instant::now() + Duration::from_millis(PARK_MS) });
        }
        self.listen(Opened::Button, None, None, None);
        match self.live.as_mut() {
            Some(line) => line.trip = ear.trip,
            None => self.trip_ends(ear.trip.as_ref(), RequestStatus::Cancelled),
        }
        true
    }

    /// The line follows the call: it goes once the call is not the model's any more and its answer is said.
    pub(super) fn live_follows(&mut self) {
        let serves = self.live_serves();
        let asked = self.turn.as_ref().is_some_and(|turn| turn.ask.is_some());
        let Some(line) = self.live.as_mut() else { return };
        line.leaves = !serves;
        if line.leaves && !line.voice.sounds() && line.given.is_none() && line.then.is_empty() && !asked {
            self.live_leaves("left", None);
        }
    }

    /// The line is gone, and the event log says why.
    fn live_leaves(&mut self, phase: &str, why: Option<&str>) -> Option<LiveLine> {
        // Its last words are seldom over when a call ends: nobody else will tell the home of them.
        if let Some(said) = self.live.as_mut().and_then(|line| line.so_far.take()) {
            self.live_aside(said);
        }
        let mut line = self.live.take()?;
        self.trip_ends(line.trip.take().as_ref(), RequestStatus::Silent);
        self.live_event(&line, phase, why);
        self.follow_capture();
        Some(line)
    }

    /// A `talk.live` event.
    fn live_event(&self, line: &LiveLine, phase: &str, why: Option<&str>) {
        use crate::course::{self, kinds, Event, How};
        let mut data = serde_json::json!({
            "phase": phase,
            "service": line.service,
            "model": line.model,
            "ms": line.began.elapsed().as_millis() as u64,
        });
        if !self.on_computer() {
            data["device"] = self.deps.place.device.clone().into();
        }
        if let Some(why) = why {
            data["why"] = why.into();
        }
        if phase != "opened" {
            data["asks"] = line.asks.into();
            data["asides"] = line.asides.into();
        }
        (self.deps.course)(Event::new(course::NONE, kinds::TALK_LIVE, course::DUOWAVE, How::Seen).data(data));
    }

    /// The line broke, or never opened: our own ear and voice go on with the call.
    fn live_over(&mut self, why: &str) {
        let listened = self.live_listening();
        let given = self.live_cut("live");
        let opened = self.live.as_ref().is_some_and(|line| line.ready);
        let phase = if opened { "broke" } else { "failed" };
        tracing::warn!(target: "talk", "the live model's line is over ({phase}): {why}");
        let Some(line) = self.live_leaves(phase, Some(why)) else { return };
        let why = self.deps.live.as_ref().and_then(|live| live.went(line.service, Some(why)));
        if let Some(session) = self.session.as_mut() {
            session.live = false;
        }
        if let Some(turn) = self.turn.as_mut() {
            turn.ask = None;
        }
        self.ours_instead(given);
        for say in line.then {
            self.mouth.ask(say);
        }
        // Nobody of ours to hear it further: the call ends, what is thought is still answered.
        let ended = !self.deps.hear.ready() && self.session_over("live").is_some();
        let problem = Some(if opened { Problem::Live } else { Problem::NoLive });
        if listened && ended {
            let over = match opened {
                true => crate::tr!(devices::live_talk_broke),
                false => crate::tr!(devices::live_talk_closed),
            };
            let words = why.iter().fold(over, |over, why| format!("{over} {why}"));
            // Seen together with the call's end: after that a phone is told nothing.
            (self.problem, self.problem_why) = (problem, why);
            return self.say_own(words);
        } else if listened && self.session.is_some() {
            let (after, answer_to) = line.asked.map_or((None, None), |asked| (asked.after, asked.answer_to));
            self.quiet_next = true;
            self.listen(Opened::Window, after, answer_to, None);
            if !line.kept.is_empty() {
                self.ear_frame(&line.kept);
            }
            (self.problem, self.problem_why) = (problem, why);
        } else {
            (self.problem, self.problem_why) = (problem, why);
            self.live_moves_on();
            if self.state == State::Thinking && self.barge.is_none() {
                self.hark(0);
                self.follow_capture();
            }
        }
        self.show(None);
    }

    // ── what the line tells ───────────────────────────────────────────────────────────────────────────────────────

    pub(super) fn live_told(&mut self, told: LiveTold) {
        match told {
            LiveTold::Line(Some(Line::Ready)) => {
                let Some(line) = self.live.as_mut() else { return };
                line.ready = true;
                line.kept = Vec::new();
                if let (Some(line), Some(live)) = (self.live.as_ref(), self.deps.live.as_ref()) {
                    self.live_event(line, "opened", None);
                    live.went(line.service, None);
                }
            }
            LiveTold::Line(Some(Line::Sound(pcm))) => self.live_sound(pcm),
            LiveTold::Line(Some(Line::Heard(words))) => self.live_heard(&words),
            LiveTold::Line(Some(Line::Says(words))) => self.live_words_of_its(&words),
            LiveTold::Line(Some(Line::Asks(request))) => self.live_asks(request),
            LiveTold::Line(Some(Line::SoFar(said))) => {
                if let Some(line) = self.live.as_mut() {
                    line.so_far = Some(said);
                }
                self.live_shows(false);
            }
            LiveTold::Line(Some(Line::Aside(said))) => self.live_aside(said),
            LiveTold::Line(Some(Line::Interrupted)) => self.live_interrupted(),
            LiveTold::Line(Some(Line::Over(why))) => self.live_over(&why),
            LiveTold::Line(None) => self.live_over("the line ended without a word"),
            LiveTold::Played(whole) => {
                let Some(voice) = self.live.as_mut().map(|line| &mut line.voice) else { return };
                if voice.pieces.is_empty() && voice.held.is_empty() {
                    voice.silent_from.get_or_insert_with(Instant::now);
                    // A phone that has stopped telling of it is to say none of it later, over what comes next.
                    if !whole && voice.lost.is_none() {
                        self.deps.port.stop_playing();
                    }
                }
            }
            LiveTold::Due => self.live_due(),
        }
    }

    fn live_due(&mut self) {
        let now = Instant::now();
        let due = |at: Option<Instant>| at.is_some_and(|at| at <= now);
        let Some(line) = self.live.as_ref() else { return };
        let plays = due(line.voice.held_from.map(|from| from + line.voice.gathers));
        let rests = due(line.voice.rests_at());
        if line.words.unread && due(line.words.at.map(|at| at + READS_AFTER)) {
            self.live_reads();
        }
        if plays && self.ours_sound() {
            // Our own voice began meanwhile: it goes first (`live_goes_on`).
            if let Some(line) = self.live.as_mut() {
                line.voice.held_from = None;
            }
        } else if plays {
            self.live_plays();
        }
        self.live_shows(false);
        if rests {
            self.live_rests();
        }
    }

    /// The microphone's sound goes to the model; silence instead of it, while what is said is not for the model.
    pub(super) fn live_frame(&mut self, frame: &[i16]) {
        let (ours, echoes) = (self.ours_sound(), self.hears_echo().is_some());
        let another = self.ear.is_some() || self.barge.is_some();
        let Some(line) = self.live.as_mut() else { return };
        if ours || line.voice.sounds() {
            line.echo_at = Some(Instant::now());
        }
        let echo = echoes && line.echo_at.is_some_and(|at| at.elapsed() < ECHO);
        let deaf = line.leaves || another || ours || echo;
        let late = !line.heard_any && line.sound_at.elapsed() >= LATE_SOUND;
        if late {
            // The sound came only now (macOS's question answered): «слушаю», as our own ear says it.
            if let Some(tone) = self.listen_sound() {
                mouth::sound(&self.deps.port, tone);
            }
        }
        let Some(line) = self.live.as_mut() else { return };
        (line.sound_at, line.heard_any) = (Instant::now(), true);
        if deaf {
            return line.talk.hear(vec![0; frame.len()]);
        }
        if !line.ready && line.kept.len() < KEPT_SOUND {
            line.kept.extend_from_slice(frame);
        }
        line.talk.hear(frame.to_vec());
        for window in frame.chunks(320) {
            self.loudest = self.loudest.max(line.loudness.of(level(window)));
        }
        if self.live_listening() && self.level_at.elapsed() >= LEVEL_EVERY {
            self.level_at = Instant::now();
            let loudest = std::mem::take(&mut self.loudest);
            self.show(Some(loudest));
        }
    }

    /// The person's next words.
    fn live_heard(&mut self, words: &str) {
        let Some(line) = self.live.as_mut() else { return };
        line.words.add(words);
        // An answer being said is waited for.
        if let Some(asked) = line.asked.as_mut() {
            asked.until = asked.until.max(Instant::now() + 2 * STILL);
        }
        self.show(None);
    }

    /// The person's words so far: whether they stop what goes on, or end the call.
    fn live_reads(&mut self) {
        let Some(line) = self.live.as_mut().filter(|line| line.words.unread) else { return };
        line.words.unread = false;
        line.closes = None;
        let text = line.words.text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let its = format!("{} {}", line.voice.before, line.voice.words);
        // Silent for these words already, it was spoken over all the same.
        let yielded = line.voice.yields.take().is_some_and(|at| at.elapsed() < APART + STILL);
        let since = line.voice.reply.as_ref().filter(|_| line.voice.sounds()).map(|reply| reply.since);
        let speaks = yielded || since.is_some();
        // The person's phrase before the reply, whose last words came late.
        let late = since.zip(line.words.from).is_some_and(|(since, from)| from < since + BACK_IN);
        let lang = locale::phrase::decide(None, None, None, &text).code;
        let looks = self.turn.as_ref().is_some_and(|turn| turn.looks);
        let names = (self.deps.names)();
        let hangs_up = self.session.as_ref().is_some_and(|session| session.hangs_up(&text, &lang, &names));
        if self.rings() && matches!(self.hush_asked(&text, &lang, true), Some(Hush::Stop(_))) {
            return self.live_stops_ring(text);
        }
        if (speaks || self.turn.is_some()) && !looks {
            if let Some(hush) = self.hush_asked(&text, &lang, speaks) {
                return self.live_quieted(text, &lang, &hush, speaks);
            }
        }
        if !speaks {
            // «Спасибо», «хватит» with nothing going on; not an answer to a question.
            let closes = self.turn.is_none() && !line_asks(&its) && self.live_closes(&text, &lang);
            if let Some(line) = self.live.as_mut().filter(|line| (hangs_up || closes) && line.asked.is_none()) {
                line.closes = Some(Instant::now() + CLOSES_IN);
            }
            return;
        }
        let echo = is_echo(&text, &its);
        let own = echo || listened(&text, &lang, true);
        // Said over an answer, or answered with a «пока» already: the call ends once the model has said it.
        if let Some(line) = self.live.as_mut().filter(|_| hangs_up && (late || !own)) {
            line.closes = Some(Instant::now() + CLOSES_IN);
        }
        if own {
            // An answer often says the question over: a phrase from before the reply is no echo of it.
            if !late {
                self.over_event(false, if echo { "echo" } else { "nod" }, None);
                if echo && self.hears_own(&text) {
                    self.show(None);
                }
            }
            return;
        }
        // The first second is the end of what the person said before it: the words come late.
        if yielded || since.is_some_and(|since| since.elapsed() >= Duration::from_millis(BARGE_DEAF_MS)) {
            tracing::info!(target: "talk", "the person speaks over the live model: it stops");
            self.over_event(true, "unknown", None);
            self.live_stops();
        }
    }

    /// «Стоп» while a timer rings is the timer's. It goes to Thinking at once, and the model's request with the same words
    /// does not (`live_refuses`). Whatever else sounds or is thought ends with it, and the call goes on.
    fn live_stops_ring(&mut self, text: String) {
        let Some(line) = self.live.as_mut() else { return };
        line.talk.hush();
        line.quieted = Some((Instant::now(), text.clone()));
        let ms = std::mem::take(&mut line.words).ms();
        if let Some(session) = self.session.as_mut() {
            session.heard();
        }
        self.live_stops();
        let trip = self.live_trip(ms);
        let thought = self.live_thought(text, ms, trip);
        self.goes(thought, None);
    }

    /// Words a live model heard, as a phrase of the talk.
    fn live_thought(&self, text: String, ms: u64, trip: Option<Arc<RequestHandle>>) -> Thought {
        Thought {
            reading: None,
            line: None,
            opened: Opened::Button,
            word: None,
            part: None,
            answer_to: None,
            after: None,
            over: None,
            language: locale::phrase::decide(None, None, None, &text),
            voice: None,
            by_cloud: true,
            by_live: self.live.as_ref().map(|line| line.model.clone()),
            ms,
            trip,
            text,
        }
    }

    /// The phrase ends the call: a closing word, with no work of the call acting.
    fn live_closes(&self, text: &str, lang: &str) -> bool {
        self.session.as_ref().is_some_and(|session| session.work_from.is_none() && session.asks.is_none())
            && sense::home().window(text, Some(lang)) == Window::Close
    }

    /// «Стоп», «подожди» over the answer or while it is thought: everything is silent. As from our own ear, a stop ends
    /// the call, unless a work of it acts.
    fn live_quieted(&mut self, text: String, lang: &str, hush: &Hush, speaks: bool) {
        let waits = *hush == Hush::Wait;
        let turn = self.turn.as_ref().map(|turn| turn.id.clone());
        if speaks {
            self.over_event(true, if waits { "wait" } else { "stop" }, None);
        } else {
            tracing::info!(target: "talk", "the live model heard a stop while DuoWave thought: nothing goes");
            self.joined_event(turn.as_deref(), None, "stopped");
        }
        let closes = match hush {
            Hush::Wait => false,
            Hush::Stop(stop) => !speaks || self.live_closes(stop, lang),
        };
        if let Some(line) = self.live.as_mut() {
            line.talk.hush();
            line.closes = closes.then(|| Instant::now() + CLOSES_IN);
            // Over an answer a stop goes to Thinking all the same, as from our own ear: it may stop more than the voice.
            line.quieted = (waits || !speaks).then(|| (Instant::now(), text));
        }
        self.live_stops();
    }

    /// The model's voice and the turn it answers end here; what the person says next is said over them.
    fn live_stops(&mut self) {
        let rest = self.live_cut("over");
        // The line it was in the middle of.
        let begun = rest.filter(|rest| !rest.came.is_zero()).and_then(|rest| rest.lines.into_iter().next());
        self.live_marks(begun.into_iter(), false);
        self.live_spoken_over();
        if let Some(line) = self.live.as_mut() {
            line.voice.rest = Some(Cut::now());
        }
        self.stop_turn(StopWhy::Over);
        self.live_moves_on();
    }

    /// The person speaks over the turn that goes on: their next phrase is told so.
    fn live_spoken_over(&mut self) {
        let turn = self.turn.as_ref().map(|turn| (Instant::now(), turn.id.clone()));
        if let (Some(over), Some(line)) = (turn, self.live.as_mut()) {
            line.over = Some(over);
        }
    }

    /// The model asks DuoWave: a phrase of the talk like any other.
    fn live_asks(&mut self, request: Request) {
        if let Some(line) = self.live.as_mut() {
            line.so_far = None;
        }
        // What went before it is settled first: words said over an answer, an answer said to its end. A question of
        // that answer is answered now.
        self.live_reads();
        self.live_answer(true);
        let answered = match self.turn_over() {
            Some((Outcome::Asked, turn)) => Some((turn.asked, Some(After::Ask))),
            Some((Outcome::Answered, turn)) if turn.work => Some((None, Some(After::Work))),
            _ => None,
        };
        let text = request.words.trim().to_string();
        let language = locale::phrase::decide(None, None, None, &text);
        let lang = language.code.clone();
        let refused = self.live_refuses(&text, &lang);
        let on_computer = self.on_computer();
        let Some(line) = self.live.as_mut() else { return };
        let words = std::mem::take(&mut line.words);
        let lined = std::mem::take(&mut line.lined);
        let line_of = (!on_computer).then(|| unlined(&text, &lined).to_string());
        line.asks += 1;
        if let Some(why) = refused {
            tracing::info!(target: "talk", "a request of the live model does not go to Thinking: {why}");
            line.talk.stopped(&request.id, why);
            return self.show(None);
        }
        (line.closes, line.quieted) = (None, None);
        let asked = line.asked.take().filter(|asked| asked.until > Instant::now());
        let asked = answered.or(asked.map(|asked| (asked.answer_to, asked.after)));
        let (answer_to, after) = asked.unwrap_or_default();
        let from = words.from.unwrap_or_else(Instant::now);
        let over = line.over.take().filter(|(at, _)| from.saturating_duration_since(*at) < APART + STILL);
        let over = over.map(|(_, turn)| turn);
        // What our own voice says now is spoken over; a timer's line is not.
        if self.ours_sound() && self.ring_saying.is_none() {
            self.hush_ours("over");
            self.own_saying = None;
            if let Some((notice, _)) = self.telling.take() {
                self.notice_cut(&notice);
            }
        }
        // Said while DuoWave thought: one phrase with the one before, unless that began a work or got a line of its
        // answer (docs/plans/continuous-talk-b.md, Б1).
        let before = self.turn.as_ref().map(|turn| {
            let joins = !turn.work && turn.said.is_empty();
            (turn.id.clone(), joins.then(|| turn.text.clone()))
        });
        let names = (self.deps.names)();
        let hangs_up = self.session.as_ref().is_some_and(|session| session.hangs_up(&text, &lang, &names));
        let (text, over, how) = match before {
            Some((id, Some(before))) => (format!("{before} {text}"), Some(id), Some("joined")),
            Some((id, None)) => (text, Some(id), Some("alone")),
            None => (text, over, None),
        };
        self.stop_turn(StopWhy::Over);
        if let Some(session) = self.session.as_mut() {
            session.heard();
            if answer_to.is_none() {
                session.closing |= session.ended_by(&text, &lang) || hangs_up;
            }
        }
        let (ms, trip) = (words.ms(), self.live_trip(words.ms()));
        let opened = if answer_to.is_some() || after.is_some() { Opened::Window } else { Opened::Button };
        let thought = Thought {
            reading: request.reading,
            line: line_of,
            opened,
            answer_to,
            after,
            over: over.clone(),
            language,
            ..self.live_thought(text, ms, trip)
        };
        self.goes(thought, Some(request.id));
        if let Some(how) = how {
            let turn = self.turn.as_ref().map(|turn| turn.id.clone());
            self.joined_event(over.as_deref(), turn.as_deref(), how);
        }
        if self.live_sounds() || self.ours_sound() {
            self.show(None);
        } else {
            self.set(State::Thinking);
        }
        self.live_shows(false);
    }

    /// Why a request does not go to Thinking, in words for the model.
    fn live_refuses(&self, text: &str, lang: &str) -> Option<&'static str> {
        let line = self.live.as_ref()?;
        let same = |said: &str| {
            let words = sense::words::household();
            words.split(said) == words.split(text)
        };
        if line.leaves || line.quieted.as_ref().is_some_and(|(at, said)| at.elapsed() < SAME_STOP && same(said)) {
            Some(STOPPED)
        } else if self.ear.is_some() {
            Some(OUR_EAR)
        } else if self.own_ear() {
            Some(if self.deps.hear.ready() { OUR_EAR } else { ON_THE_SCREEN })
        } else if sense::home().for_us(text, Some(lang), &(self.deps.others)()) == ForUs::Station {
            Some(TO_ANOTHER)
        } else {
            None
        }
    }

    /// The trip of a phrase the model heard in `ms`.
    fn live_trip(&mut self, ms: u64) -> Option<Arc<RequestHandle>> {
        let line = self.live.as_mut()?;
        if let Some(trip) = line.trip.take() {
            trip.step(RequestPhase::Recognize, Some(journal::Place::Cloud), Some(&line.model));
            return Some(trip);
        }
        let trip = self.deps.trips.begin()?;
        trip.claim(self.owner);
        trip.heard_before(journal::Place::Cloud, Some(&line.model), ms);
        Some(trip)
    }

    /// The two said this to each other without DuoWave: the home remembers it.
    fn live_aside(&mut self, said: Exchange) {
        self.live_lines(&said.person);
        let Some(line) = self.live.as_mut() else { return };
        line.lined.clear();
        line.so_far = None;
        line.asides += 1;
        line.over = None;
        let ms = std::mem::take(&mut line.words).ms();
        // A question of DuoWave's was met with something else.
        self.live_unanswered(|_| true);
        if let Some(session) = self.session.as_mut() {
            session.heard();
        }
        let trip = self.live_trip(ms);
        if let Some(trip) = trip.as_ref() {
            trip.heard(&said.person);
            self.deps.trips.offer(trip.clone());
        }
        let turn = format!("t-{}-{}", now_ms(), self.id());
        let phrase = Box::new(self.phrase_of(&turn, self.live_thought(said.person.clone(), ms, None)));
        self.deps.thinking.tell(News::new(Told::Aside { phrase, said: said.answer.clone() }));
        if let Some(trip) = trip.as_ref() {
            trip.answered(&said.answer);
        }
        self.trip_ends(trip.as_ref(), RequestStatus::Answered);
        self.exchanged(said);
        self.show(None);
    }

    // ── the model's voice ─────────────────────────────────────────────────────────────────────────────────────────

    fn live_sound(&mut self, pcm: Vec<i16>) {
        let (ears, ours) = (self.ear.is_some(), self.ours_sound());
        let Some(line) = self.live.as_mut() else { return };
        // Nothing sounds over our own ear.
        if ears {
            return line.talk.hush();
        }
        let now = Instant::now();
        let voice = &mut line.voice;
        if voice.rest.as_mut().is_some_and(|rest| rest.sounds(&pcm)) {
            return;
        }
        // Nor does a pause begin a reply.
        if !voice.sounds() && voice.held.is_empty() && is_pause(&pcm) {
            return;
        }
        voice.yields = None;
        let ahead = voice.rest.take().map(Cut::over).unwrap_or_default();
        if let Some(given) = line.given.as_mut() {
            given.came += length(&pcm);
        }
        let goes_on = voice.sounds() && voice.held.is_empty() && !ours;
        if voice.held.is_empty() && !ours {
            voice.held_from = Some(now);
        }
        voice.held.extend(pcm);
        voice.silent_from = None;
        let plays = goes_on || !ours && length(&voice.held) >= voice.gathers;
        if !ahead.is_empty() {
            self.live_words_of_its(&ahead);
        }
        if plays {
            self.live_plays();
        }
    }

    /// What was held of the model's voice sounds, right after what sounds now.
    fn live_plays(&mut self) {
        let request = self.turn.as_ref().and_then(|turn| turn.request.clone());
        let Some(line) = self.live.as_mut() else { return };
        let voice = &mut line.voice;
        let pcm = std::mem::take(&mut voice.held);
        voice.held_from = None;
        voice.until = voice.until.max(Instant::now()) + length(&pcm);
        voice.pieces.push(self.deps.port.play_on(pcm, VOICE_RATE));
        if voice.reply.is_none() {
            voice.reply = Some(Sounding {
                id: 0,
                what: "live".to_string(),
                work: None,
                request,
                text: String::new(),
                began: now_ms(),
                since: Instant::now(),
            });
            let trip = self.turn.as_ref().filter(|turn| turn.ask.is_some()).and_then(|turn| turn.trip.as_ref());
            if let (Some(trip), true) = (trip, line.given.is_some()) {
                trip.step(RequestPhase::Speak, Some(journal::Place::Cloud), Some(&line.model));
            }
        }
        if self.state != State::Speaking {
            self.set(State::Speaking);
        }
        self.live_shows(false);
    }

    /// Our own voice is silent again: what the model says waited for that. False: it says nothing.
    pub(super) fn live_goes_on(&mut self) -> bool {
        if self.ours_sound()
            || self.ear.is_some()
            || !self.live.as_ref().is_some_and(|line| !line.voice.held.is_empty())
        {
            return false;
        }
        self.live_plays();
        true
    }

    /// The words the model says, shown sentence by sentence.
    fn live_words_of_its(&mut self, words: &str) {
        let on_computer = self.on_computer();
        let Some(line) = self.live.as_mut() else { return };
        let voice = &mut line.voice;
        if let Some(rest) = voice.rest.as_mut() {
            return rest.says(words);
        }
        voice.words_from.get_or_insert_with(Instant::now);
        voice.words.push_str(words);
        voice.sentence.push_str(words);
        let sentence = voice.sentence.trim();
        if !sentence.ends_with(['.', '!', '?', '…', '。', '？', '！', '।']) {
            return;
        }
        let sentence = sentence.to_string();
        voice.sentence.clear();
        if on_computer {
            self.saying = Some(sentence);
            return self.show(None);
        }
        voice.unshown.push(sentence);
        self.live_shows(false);
    }

    /// What the model has said goes to a phone's screen, which shows a talk line by line: after the person's words it
    /// answers, and those may be written down later than it (docs/plans/phone-live-voice.md, 1.5). `now`: nothing more
    /// is waited for.
    fn live_shows(&mut self, now: bool) {
        // DuoWave's answer: the phrase it answers is there.
        let answers = self.turn.as_ref().is_some_and(|turn| turn.ask.is_some());
        let Some(line) = self.live.as_mut() else { return };
        let Some(at) = line.shows_at() else { return };
        if !now && !answers && at > Instant::now() {
            return;
        }
        let sentences = std::mem::take(&mut line.voice.unshown);
        if let Some(said) = line.so_far.as_ref().map(|said| said.person.clone()) {
            self.live_lines(&said);
        }
        for sentence in sentences {
            self.saying = Some(sentence);
            self.show(None);
        }
    }

    /// The person's words that the model answers by itself go to a phone's screen as a line of theirs.
    fn live_lines(&mut self, words: &str) {
        if self.on_computer() {
            return;
        }
        let Some(line) = self.live.as_mut() else { return };
        let new = unlined(words, &line.lined).to_string();
        line.lined = words.trim().to_string();
        line.words.lined = line.words.text.len();
        if !new.is_empty() {
            self.view.send_modify(|view| (view.said, view.heard) = (Some(new.clone()), None));
        }
    }

    /// The model has said what it had to say now.
    fn live_rests(&mut self) {
        self.live_ends_line();
        let Some(reply) = self.live.as_mut().and_then(|line| line.voice.rests()) else { return };
        self.line_event(reply, None);
        self.saying = None;
        // A question waits from the model's last word on.
        let until = Instant::now() + Duration::from_millis(self.window_ms());
        if let Some(asked) = self.live.as_mut().and_then(|line| line.asked.as_mut()) {
            asked.until = until;
        }
        if let Some(session) = self.session.as_mut() {
            session.heard();
        }
        self.live_answer(false);
        self.live_moves_on();
    }

    /// The last words of a reply are often without a full stop: they are on a phone's screen all the same.
    fn live_ends_line(&mut self) {
        let on_computer = self.on_computer();
        let Some(voice) = self.live.as_mut().map(|line| &mut line.voice).filter(|_| !on_computer) else { return };
        let last = std::mem::take(&mut voice.sentence);
        voice.unshown.extend(Some(worded(&last).to_string()).filter(|last| !last.is_empty()));
        self.live_shows(true);
    }

    /// The model is silent: what comes after it.
    fn live_moves_on(&mut self) {
        if self.ear.is_none() && !self.ours_sound() {
            match self.turn.as_ref().map(|turn| turn.ended.is_some()) {
                Some(true) => self.maybe_after_turn(),
                Some(false) => self.set(State::Thinking),
                None => {
                    self.set(State::Quiet);
                    self.tell_next();
                }
            }
        }
        self.live_follows();
    }

    /// The answer given to the model is said: its voice covers the words, or it has long been silent after some of them.
    /// `now`: it is silent, and that is enough. Nothing of it for long: our own voice says it.
    fn live_answer(&mut self, now: bool) {
        let Some(line) = self.live.as_mut() else { return };
        let Some(silent) = line.voice.silent_for() else { return };
        if let Some(given) = line.given.as_ref() {
            let chars: u32 = given.lines.iter().map(|(_, chars)| chars).sum();
            let whole = CHAR_LEAST * chars;
            let some = given.came >= (whole / 4).min(SOME);
            let said =
                silent >= SETTLES && given.came >= whole || some && (now || silent.min(given.at.elapsed()) >= SHORTER);
            let last = line.words.at.map_or(given.at, |at| at.max(given.at));
            if said {
                let given = line.given.take();
                self.live_marks(given.into_iter().flat_map(|given| given.lines), true);
            } else if silent.min(last.elapsed()) >= UNSAID {
                tracing::warn!(target: "talk", "the live model does not say an answer: our own voice does");
                let given = line.given.take();
                if let Some(ask) = self.turn.as_mut().and_then(|turn| turn.ask.take()) {
                    line.talk.stopped(&ask, SAID_BY_US);
                }
                self.ours_instead(given);
            } else {
                return;
            }
        }
        if let Some(line) = self.live.as_mut() {
            for say in std::mem::take(&mut line.then) {
                self.mouth.ask(say);
            }
        }
    }

    fn live_marks(&mut self, lines: impl Iterator<Item = (u64, u32)>, full: bool) {
        let Some(turn) = self.turn.as_mut() else { return };
        for (id, _) in lines {
            if let Some(said) = turn.said.iter_mut().find(|(said, _, _)| *said == id) {
                said.2 = Some(full);
            }
        }
    }

    /// Lines of an answer the model has not said are ours to say.
    fn ours_instead(&mut self, given: Option<Given>) {
        let (Some(given), Some(turn)) = (given, self.turn.as_ref()) else { return };
        for (id, text, _) in turn.said.iter().filter(|(id, _, _)| given.lines.iter().any(|(given, _)| given == id)) {
            self.mouth.ask(Say::Say { id: *id, text: speakable(text, &(self.deps.others)()) });
        }
    }

    /// The model's voice is cut here. The lines of its answer that were heard are marked, the rest is given back, and how
    /// much of it sounded.
    fn live_cut(&mut self, by: &str) -> Option<Given> {
        let line = self.live.as_mut()?;
        let unheard = self.deps.port.unheard();
        if !line.voice.pieces.is_empty() {
            self.deps.port.stop_playing();
        }
        let left = line.voice.stops(unheard);
        let reply = line.voice.rests();
        let given = line.given.take();
        if let Some(reply) = reply {
            self.line_event(reply, Some(by));
            if let Some(session) = self.session.as_mut() {
                session.heard();
            }
        }
        self.saying = None;
        let mut given = given?;
        let mut heard = given.came.saturating_sub(left);
        // It may take its time over the words: all of its sound tells how much, where it came ahead.
        let chars: u32 = given.lines.iter().map(|(_, chars)| chars).sum();
        let pace = CHAR_USUAL.max(given.came / chars.max(1));
        let until = given.lines.iter().position(|(_, chars)| match heard.checked_sub(pace * *chars) {
            Some(rest) => {
                heard = rest;
                false
            }
            None => true,
        });
        let rest = given.lines.split_off(until.unwrap_or(given.lines.len()));
        self.live_marks(given.lines.into_iter(), true);
        (!rest.is_empty()).then_some(Given { lines: rest, came: heard, ..given })
    }

    /// The model fell silent for the person's voice by itself: nothing of it sounds any more.
    fn live_interrupted(&mut self) {
        if !self.live.as_ref().is_some_and(|line| line.voice.sounds() || line.given.is_some()) {
            return;
        }
        let rest = self.live_cut("over");
        self.live_marks(rest.into_iter().flat_map(|given| given.lines), false);
        self.live_spoken_over();
        if let Some(line) = self.live.as_mut() {
            line.voice.yields = Some(Instant::now());
        }
        if self.ear.is_none() && !self.ours_sound() {
            let thinks = self.turn.as_ref().is_some_and(|turn| turn.ended.is_none());
            self.set(if thinks { State::Thinking } else { State::Listening });
        }
        self.live_follows();
    }

    /// The channel falls silent, by `by`: the model too.
    pub(super) fn live_hush(&mut self, by: &'static str) {
        self.live_forgets();
        let asked = self.turn.as_ref().is_some_and(|turn| turn.ask.is_some());
        let Some(line) = self.live.as_mut() else { return };
        if line.voice.sounds() || line.given.is_some() || asked {
            line.talk.hush();
            line.voice.rest = Some(Cut::now());
            self.live_cut(by);
        }
    }

    /// What our own voice was to say once the model is silent is not said.
    fn live_forgets(&mut self) {
        let Some(line) = self.live.as_mut() else { return };
        let waits = std::mem::take(&mut line.then);
        self.own_saying.take_if(|(own, _)| waits.iter().any(|say| said_as(say) == Some(*own)));
    }

    // ── DuoWave's answer ──────────────────────────────────────────────────────────────────────────────────────────

    /// The model says a line of the answer to its request. False: it is our own voice's to say.
    pub(super) fn live_says(&mut self, id: u64, text: &str) -> bool {
        let Some(ask) = self.turn.as_ref().and_then(|turn| turn.ask.clone()) else { return false };
        let ours = self.own_ear();
        let words = speakable(text, &(self.deps.others)());
        let Some(line) = self.live.as_mut() else { return false };
        if ours {
            line.talk.answer(&ask, &said_by_us(text), false);
            return false;
        }
        // Said already, what was given before it is not counted with it.
        self.live_answer(false);
        let Some(line) = self.live.as_mut() else { return false };
        line.talk.answer(&ask, &words, true);
        let now = Instant::now();
        let given = line.given.get_or_insert(Given { lines: Vec::new(), at: now, came: Duration::ZERO });
        given.lines.push((id, words.chars().count() as u32));
        given.at = now;
        if let Some(turn) = self.turn.as_mut() {
            turn.said.push((id, text.to_string(), None));
        }
        true
    }

    /// Our own voice says a line of an answer, once the model is silent.
    pub(super) fn ours_says(&mut self, say: Say) {
        match self.live.as_mut().filter(|line| line.voice.sounds() || line.given.is_some()) {
            Some(line) => line.then.push(say),
            None => self.mouth.ask(say),
        }
    }

    /// The model is to know this and not to say it.
    pub(super) fn live_knows(&self, words: &str) {
        if let Some(line) = self.live.as_ref() {
            line.talk.knows(words);
        }
    }

    /// The same of the answer to its request. An answer to our own ear it hears of when that is over (`live_keeps`).
    pub(super) fn live_learns(&self, words: &str) {
        let ask = self.turn.as_ref().and_then(|turn| turn.ask.as_ref());
        if let (Some(ask), Some(line)) = (ask, self.live.as_ref()) {
            line.talk.answer(ask, words, false);
        }
    }

    /// Thinking has said all of its answer.
    pub(super) fn live_answered(&self) {
        let ask = self.turn.as_ref().and_then(|turn| turn.ask.as_ref());
        if let (Some(ask), Some(line)) = (ask, self.live.as_ref()) {
            line.talk.answered(ask);
        }
    }

    /// The turn is stopped: the model gets no more of its answer.
    pub(super) fn live_stopped(&mut self, turn: &Turn, why: StopWhy) {
        self.live_forgets();
        let Some(line) = self.live.as_mut() else { return };
        line.given = None;
        let Some(ask) = turn.ask.as_ref() else { return };
        line.talk.stopped(
            ask,
            match why {
                StopWhy::Over if turn.said.is_empty() => SAID_MORE,
                StopWhy::Timeout => NOT_ANSWERED,
                _ => STOPPED,
            },
        );
    }

    /// What a turn was about is kept for a line opened later. The model that stands now hears of a turn it did not give.
    pub(super) fn live_keeps(&mut self, turn: &Turn) {
        let mut answer: Vec<String> = turn.said.iter().map(|(_, text, _)| turn.noted(text)).collect();
        // Private lines are all noted with the same words.
        answer.dedup();
        if answer.is_empty() || self.deps.live.is_none() {
            return;
        }
        let said = Exchange { person: turn.text.clone(), answer: answer.join(" ") };
        if let Some(line) = self.live.as_ref().filter(|_| turn.ask.is_none()) {
            line.talk.knows(&format!("The person said to DuoWave: {} {}", said.person, said_by_us(&said.answer)));
        }
        self.exchanged(said);
    }

    fn exchanged(&mut self, said: Exchange) {
        self.exchanges.push_back((Instant::now(), self.person_id(), said));
        if self.exchanges.len() > EXCHANGES {
            self.exchanges.pop_front();
        }
    }

    // ── the clock ─────────────────────────────────────────────────────────────────────────────────────────────────

    pub(super) fn live_tick(&mut self) {
        let Some(line) = self.live.as_mut() else {
            // Nobody listens where the model did.
            if self.live_listening() {
                self.set(State::Quiet);
            }
            return;
        };
        if !line.ready && line.began.elapsed() >= OPENS_IN {
            return self.live_over("it did not open in time");
        }
        // The port stopped the capture by itself (a device changed): it opens anew.
        if self.frames.is_none() {
            self.follow_capture();
        }
        self.live_unanswered(|asked| asked.until <= Instant::now());
        self.live_answer(false);
        if self.turn.as_ref().is_some_and(|turn| turn.ask.is_some()) {
            self.maybe_after_turn();
        }
        self.live_follows();
        if !self.live_listening() {
            return;
        }
        if let Some(why) = self.live_ends() {
            if why == "silent" {
                tracing::warn!(target: "talk", "the microphone gives no sound: the live call ends");
                self.problem = Some(Problem::Silent);
            }
            self.session_over(why);
            self.set(State::Quiet);
            return self.tell_next();
        }
        // A notice waits for a quiet moment.
        if !self.waiting.is_empty() {
            self.session_yields();
            self.tell_next();
        }
    }

    /// A question waits no more: nobody has answered it.
    fn live_unanswered(&mut self, over: impl Fn(&Asked) -> bool) {
        let asked = self.live.as_mut().and_then(|line| line.asked.take_if(|asked| over(asked)));
        if let Some(question) = asked.and_then(|asked| asked.answer_to) {
            self.deps.thinking.tell(News::new(Told::NoAnswer { question }));
        }
    }

    /// Why the call ends now, while the model listens.
    fn live_ends(&self) -> Option<&'static str> {
        let (line, session) = (self.live.as_ref()?, self.session.as_ref()?);
        let still = !line.words.came_within(STILL);
        let more = line.words.came_within(2 * STILL) && session.quiet_from.elapsed() < SESSION_QUIET + QUIET_MORE;
        if line.sound_at.elapsed() > if line.heard_any { NO_SOUND } else { NO_SOUND_YET } {
            Some("silent")
        } else if session.closing || still && line.closes.is_some_and(|at| at <= Instant::now()) {
            Some("closing")
        } else if still && session.began.elapsed() >= LONGEST {
            Some("long")
        } else if session.left().is_none() && !more {
            Some("quiet")
        } else if still && self.deps.port.mic_busy() {
            Some("busy")
        } else {
            None
        }
    }
}

/// Words with no more than signs in them are none.
fn worded(words: &str) -> &str {
    if words.contains(char::is_alphanumeric) {
        words.trim()
    } else {
        ""
    }
}

/// What of the person's words is not in the line of theirs that stands on the screen.
fn unlined<'a>(words: &'a str, line: &str) -> &'a str {
    let words = words.trim();
    match words.strip_prefix(line).filter(|_| !line.is_empty()) {
        Some(new) => worded(new).trim_start_matches([',', '.', '!', '?', '…', ';', ':', ' ']),
        None => words,
    }
}

/// The line a `Say` is.
fn said_as(say: &Say) -> Option<u64> {
    match say {
        Say::Say { id, .. } | Say::SayBy { id, .. } => Some(*id),
        _ => None,
    }
}

/// The words end with a question.
fn line_asks(words: &str) -> bool {
    words.trim_end().ends_with(['?', '？', '؟'])
}
