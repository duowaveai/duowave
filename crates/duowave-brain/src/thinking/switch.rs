//! Which Thinking stands behind the door (docs/plans/thinking.md, §1 and §11): one door for the audio side, several
//! Thinkings behind it. Per phrase the switch picks one — by the agent the phrase is said to (a second agent's own
//! Thinking, stage M10), else by the setting `thinking.implementation` for the phrase's kind of device and voice or
//! text (ours, or the talk layer's stand-in) — and keeps whose each turn, hand call and notice is, so the news about
//! them reaches the one that made them. The audio side still sees one door (the contract's rule 1).
//!
//! - A notice comes from the Thinking that stands for its device's kind now: the others' notices of the same works
//!   are not said twice.
//! - One turn per device still holds (rule 6): the audio side stops the one running first, whoever's it is.
//! - **By meaning** (layer 6 of docs/plans/continuous-talk-b9-fixes.md): a phrase said on this computer that calls no
//!   part by its words is asked «Чутьё»'s `screen` while the screen part is on. In shadow the question is asked beside
//!   and only written; once the seat's check for `screen` passed, the phrase waits for it (at most `SCREEN_MS`) and goes
//!   to the screen part when `screen` is sure.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use futures::StreamExt;

use crate::door::{self, Event, Events, Kind, News, Notices, Outcome, Outside, Phrase, Told, Unasked, What};
use crate::sense::{self, Mode, Sense};
use crate::settings::SettingsService;

use super::settings::{Implementation, Settings, Where};

/// Whose a turn, a call or a notice is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Whose {
    Talk,
    Ours,
    /// A second agent's Thinking, by its agent's id.
    Agent(String),
    /// A part said to by its own key (`to.part`, docs/plans/touch.md), or called by its words («На компьютере …»,
    /// docs/plans/touch-voice.md): «Управление экраном».
    Part(String),
}

/// Whether a phrase calls a part by its words at the start («На компьютере …»).
pub type Calls = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// Whether «Чутьё»'s `screen` may give a part a phrase by its meaning now (the screen part: while it is on).
pub type Meant = Arc<dyn Fn() -> bool + Send + Sync>;

/// How long a phrase waits for «Чутьё»'s `screen` once it decides: past it, the phrase goes on as before.
const SCREEN_MS: u64 = 1_500;
/// `screen` stands from this sureness up: a wrong one takes the mouse from the person.
const SCREEN_SURE: f32 = 0.85;

/// One of the computer's own parts behind the door.
#[derive(Clone)]
pub struct Part {
    pub thinking: Arc<dyn door::Thinking>,
    /// Whether a phrase calls it by its words: it may say no while the part is off. None — only its own key says to it.
    pub called: Option<Calls>,
    /// Whether «Чутьё»'s `screen` may give it a phrase said on this computer that calls nobody (layer 6 of
    /// docs/plans/continuous-talk-b9-fixes.md). None — never.
    pub meant: Option<Meant>,
}

/// The computer's own parts, said to by their own key (`to.part`) or called by their words. One for the gateway: the
/// computer's door and the stations' share it, so a part added once is heard from both.
#[derive(Default)]
pub struct OwnParts(Mutex<HashMap<String, Part>>);

impl OwnParts {
    pub fn add(&self, name: &str, part: Part) {
        lock(&self.0).insert(name.to_string(), part);
    }

    pub fn thinking(&self, name: &str) -> Option<Arc<dyn door::Thinking>> {
        lock(&self.0).get(name).map(|part| part.thinking.clone())
    }

    /// The part this phrase calls by its words.
    pub fn called(&self, text: &str) -> Option<String> {
        let parts: Vec<(String, Part)> =
            lock(&self.0).iter().map(|(name, part)| (name.clone(), part.clone())).collect();
        parts
            .into_iter()
            .find(|(_, part)| part.called.as_ref().is_some_and(|called| called(text)))
            .map(|(name, _)| name)
    }

    /// The part «Чутьё»'s `screen` may give a phrase to now.
    pub fn meant(&self) -> Option<String> {
        let parts: Vec<(String, Part)> =
            lock(&self.0).iter().map(|(name, part)| (name.clone(), part.clone())).collect();
        parts.into_iter().find(|(_, part)| part.meant.as_ref().is_some_and(|meant| meant())).map(|(name, _)| name)
    }
}

/// The door's one side, with several Thinkings behind it.
pub struct Switch {
    talk: Arc<dyn door::Thinking>,
    ours: Arc<dyn door::Thinking>,
    /// Second agents' Thinkings (M10): `to.agent` → its Thinking.
    agents: Mutex<HashMap<String, Arc<dyn door::Thinking>>>,
    /// The parts said to by their own keys (`to.part`) or called by their words. They say nothing outside a turn:
    /// what they start is a work, and the work's end is the talk's notice.
    parts: Arc<OwnParts>,
    settings: Arc<SettingsService>,
    turns: Arc<Mutex<HashMap<String, Whose>>>,
    /// A device → its turn going on: a new phrase there stops it, whoever's it is (the contract's rule 6).
    devices: Arc<Mutex<HashMap<String, String>>>,
    /// The turns ended lately: `said` comes after their end.
    ended: Arc<Mutex<std::collections::VecDeque<(String, Whose)>>>,
    calls: Arc<Mutex<HashMap<String, Whose>>>,
    notices: Arc<Mutex<HashMap<String, Whose>>>,
    /// «Чутьё» as the switch asks it: its gateway's (`asking`), else the program's.
    sense: Option<Arc<Sense>>,
    /// Where a phrase is said, settled as it comes in, before any Thinking or «Чутьё» reads it (talk/place.rs).
    places: Option<crate::talk::place::Places>,
    /// One reading for a phrase (stage Б2 of docs/plans/sense-decision-models.md): its questions are planned here,
    /// before anyone is asked.
    planner: Option<Planner>,
}

/// Plans a phrase's reading at the door (`OurThinking::plan`): the phrase with its place settled, whether it goes to
/// our Thinking, and `screen`'s question when the switch asks it.
pub type Planner = Arc<dyn Fn(&Phrase, bool, Option<&sense::Question>) + Send + Sync>;

/// How many ended turns the switch remembers for their `said`.
const ENDED_KEPT: usize = 32;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The kind of the device a notice is for: the computer, a phone in a call, or a station.
fn kind_of(device: Option<&str>) -> Kind {
    match device {
        Some(crate::talk::COMPUTER) | None => Kind::Computer,
        Some(device) if crate::core::origin::is_phone(device) => Kind::Phone,
        Some(_) => Kind::Station,
    }
}

impl Switch {
    pub fn new(talk: Arc<dyn door::Thinking>, ours: Arc<dyn door::Thinking>, settings: Arc<SettingsService>) -> Switch {
        Switch::with_parts(talk, ours, settings, Arc::default())
    }

    /// The same, with the gateway's own parts: those added to them later are heard here too.
    pub fn with_parts(
        talk: Arc<dyn door::Thinking>,
        ours: Arc<dyn door::Thinking>,
        settings: Arc<SettingsService>,
        parts: Arc<OwnParts>,
    ) -> Switch {
        Switch {
            talk,
            ours,
            agents: Mutex::new(HashMap::new()),
            parts,
            settings,
            turns: Arc::new(Mutex::new(HashMap::new())),
            devices: Arc::new(Mutex::new(HashMap::new())),
            ended: Arc::new(Mutex::new(std::collections::VecDeque::new())),
            calls: Arc::new(Mutex::new(HashMap::new())),
            notices: Arc::new(Mutex::new(HashMap::new())),
            sense: None,
            places: None,
            planner: None,
        }
    }

    /// The same, settling the place of each phrase first.
    pub fn placing(mut self, places: crate::talk::place::Places) -> Switch {
        self.places = Some(places);
        self
    }

    /// The same, planning each phrase's reading before anyone is asked.
    pub fn planning(mut self, planner: Planner) -> Switch {
        self.planner = Some(planner);
        self
    }

    /// The same, asking this «Чутьё»: its gateway's own (`TalkLayer::sense`).
    pub fn asking(mut self, sense: Arc<Sense>) -> Switch {
        self.sense = Some(sense);
        self
    }

    /// A second agent's Thinking takes the phrases said to it (`to.agent`) from now on.
    pub fn add_agent(&self, agent: &str, thinking: Arc<dyn door::Thinking>) {
        lock(&self.agents).insert(agent.to_string(), thinking);
    }

    pub fn remove_agent(&self, agent: &str) {
        lock(&self.agents).remove(agent);
    }

    /// A part takes the phrases said to it by its own key (`to.part`) from now on.
    pub fn add_part(&self, part: &str, thinking: Arc<dyn door::Thinking>) {
        self.parts.add(part, Part { thinking, called: None, meant: None });
    }

    fn thinking(&self, whose: &Whose) -> Option<Arc<dyn door::Thinking>> {
        match whose {
            Whose::Talk => Some(self.talk.clone()),
            Whose::Ours => Some(self.ours.clone()),
            Whose::Agent(agent) => lock(&self.agents).get(agent).cloned(),
            Whose::Part(part) => self.parts.thinking(part),
        }
    }

    /// Who takes this phrase.
    pub fn whose(&self, phrase: &Phrase) -> Whose {
        if let Some(part) = phrase.to.part.as_deref().filter(|part| self.parts.thinking(part).is_some()) {
            return Whose::Part(part.to_string());
        }
        if let Some(agent) = phrase.to.agent.as_deref().filter(|agent| lock(&self.agents).contains_key(*agent)) {
            return Whose::Agent(agent.to_string());
        }
        // «На компьютере …» (docs/plans/touch-voice.md): the part its words call, unless an agent of its own took it.
        if let Some(part) = self.parts.called(&phrase.text) {
            return Whose::Part(part);
        }
        let settings = Settings::of(&self.settings);
        match settings.implementation(Where::of(phrase.place.kind, phrase.budget.voice)) {
            Implementation::Talk => Whose::Talk,
            Implementation::Ours => Whose::Ours,
        }
    }

    /// «Чутьё»'s `screen` for a phrase (layer 6 of docs/plans/continuous-talk-b9-fixes.md): one said or typed on this
    /// computer that goes to a Thinking, while a part takes phrases by their meaning; the part, and the question. The
    /// window's phrases are not asked: the reader tells their noise (talk/reader.rs).
    fn screen_question(&self, phrase: &Phrase, whose: &Whose) -> Option<(String, sense::Question)> {
        if !matches!(whose, Whose::Talk | Whose::Ours)
            || phrase.place.kind != Kind::Computer
            || matches!(phrase.opened, door::Opened::Window)
            || phrase.text.trim().is_empty()
        {
            return None;
        }
        let part = self.parts.meant()?;
        let lang = crate::talk::thinking::language_of(phrase);
        let mut question = crate::dialog::sense_models::screen_question(&phrase.text, Some(&lang));
        question.device = Some(phrase.place.device.clone());
        question.about = Some(phrase.turn.clone());
        question.deadline_ms = Some(SCREEN_MS);
        Some((part, question))
    }

    /// The phrase by «Чутьё»'s `screen`: in shadow the question is asked beside and only written, and the phrase goes
    /// on at once; once it decides, the phrase waits for it and goes to the part when `screen` is sure. A later phrase
    /// on the device meanwhile: this one is dropped, as its turn was stopped.
    fn by_meaning(
        &self,
        part: String,
        question: sense::Question,
        thinking: Arc<dyn door::Thinking>,
        phrase: Phrase,
    ) -> Events {
        let asked = self.sense.clone();
        let mode = asked.clone().unwrap_or_else(sense::home).mode(sense::Kind::Screen);
        let Some(to_part) = self.parts.thinking(&part).filter(|_| mode != Mode::Off) else {
            return thinking.phrase(phrase);
        };
        if mode == Mode::Shadow {
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    asked.unwrap_or_else(sense::home).ask_async(&question).await;
                });
            }
            return thinking.phrase(phrase);
        }
        let (turns, devices) = (self.turns.clone(), self.devices.clone());
        let started = std::time::Instant::now();
        futures::stream::once(async move {
            let sense = asked.unwrap_or_else(sense::home);
            let answer = sense.ask_async(&question).await;
            let sure = answer.sureness().unwrap_or(0.0);
            let screen = answer.pick.as_deref() == Some("screen") && sure >= SCREEN_SURE;
            if let Some(journal) = sense.journal() {
                let acted = match (screen, answer.pick.as_deref()) {
                    (true, _) => "screen",
                    (_, Some("screen")) => "unsure",
                    (_, None) => "none",
                    _ => "other",
                };
                journal.acted(sense::Kind::Screen, &phrase.turn, acted);
            }
            let (device, turn) = (phrase.place.device.clone(), phrase.turn.clone());
            if lock(&devices).get(&device) != Some(&turn) {
                tracing::info!(target: "thinking", "{device} {turn}: a later phrase came while «Чутьё» was asked");
                let end = What::End {
                    outcome: Outcome::Dropped,
                    reason: None,
                    said: String::new(),
                    ms: started.elapsed().as_millis() as u64,
                    error: None,
                };
                return futures::stream::iter(vec![Event::new(&turn, None, end)]).boxed();
            }
            if !screen {
                return thinking.phrase(phrase);
            }
            tracing::info!(target: "thinking", "{device} {turn}: «Чутьё» gives the phrase to {part} at p {sure:.2}");
            lock(&turns).insert(turn, Whose::Part(part));
            to_part.phrase(phrase)
        })
        .flatten()
        .boxed()
    }
}

impl door::Thinking for Switch {
    fn phrase(&self, phrase: Phrase) -> Events {
        let mut phrase = phrase;
        if let Some(places) = &self.places {
            places(&mut phrase);
        }
        let whose = self.whose(&phrase);
        let chain = match &whose {
            Whose::Talk => "talk",
            Whose::Ours => "ours",
            Whose::Agent(agent) | Whose::Part(agent) => agent.as_str(),
        };
        tracing::info!(target: "thinking", "{} {}: the phrase goes to {chain}", phrase.place.device, phrase.turn);
        let Some(thinking) = self.thinking(&whose) else { return self.ours.phrase(phrase) };
        let turn = phrase.turn.clone();
        // One turn per device: the one going on there stops, whoever's it is.
        let before = lock(&self.devices).insert(phrase.place.device.clone(), turn.clone());
        if let Some(before) = before.filter(|before| *before != turn) {
            let going = lock(&self.turns).get(&before).cloned();
            if let Some(thinking) = going.and_then(|going| self.thinking(&going)) {
                thinking.tell(News::new(Told::Stop { turn: before, why: door::StopWhy::New, heard: None }));
            }
        }
        lock(&self.turns).insert(turn.clone(), whose.clone());
        let screen = self.screen_question(&phrase, &whose);
        // One reading for the phrase: planned once the turn before it was stopped (what it cut is known) and before
        // `screen` is asked, so the first question that reaches the decision model brings the others with it.
        if let Some(planner) = &self.planner {
            planner(&phrase, whose == Whose::Ours, screen.as_ref().map(|(_, question)| question));
        }
        let events = match screen {
            Some((part, question)) => self.by_meaning(part, question, thinking, phrase),
            None => thinking.phrase(phrase),
        };
        let (turns, calls, ended) = (self.turns.clone(), self.calls.clone(), self.ended.clone());
        events
            .inspect(move |event| match &event.what {
                // Whose the turn is now: «Чутьё»'s `screen` may have given it to a part.
                What::Hands { call, .. } => {
                    let now = lock(&turns).get(&turn).cloned().unwrap_or_else(|| whose.clone());
                    lock(&calls).insert(call.clone(), now);
                }
                What::End { .. } => {
                    if let Some(whose) = lock(&turns).remove(&turn) {
                        let mut ended = lock(&ended);
                        ended.push_back((turn.clone(), whose));
                        while ended.len() > ENDED_KEPT {
                            ended.pop_front();
                        }
                    }
                }
                _ => {}
            })
            .boxed()
    }

    fn tell(&self, mut news: News) {
        if let (Told::Aside { phrase, .. }, Some(places)) = (&mut news.what, &self.places) {
            places(phrase);
        }
        let whose = match &news.what {
            Told::Aside { phrase, .. } => Some(self.whose(phrase)),
            Told::Stop { turn, .. } => lock(&self.turns).get(turn).cloned(),
            Told::Said { turn, .. } => lock(&self.ended)
                .iter()
                .rev()
                .find(|(ended, _)| ended == turn)
                .map(|(_, whose)| whose.clone())
                .or_else(|| lock(&self.turns).get(turn).cloned()),
            Told::HandsDone { call, .. } => lock(&self.calls).remove(call),
            Told::Delivered { notice: Some(notice), .. } => lock(&self.notices).get(notice).cloned(),
            Told::NoAnswer { .. } | Told::Delivered { notice: None, .. } | Told::Talk { .. } | Told::Unknown => None,
        };
        match whose.and_then(|whose| self.thinking(&whose)) {
            Some(thinking) => thinking.tell(news),
            // Nobody known: every Thinking hears it (a question's window, a notice from before a restart).
            None => {
                self.talk.tell(news.clone());
                self.ours.tell(news.clone());
                let agents: Vec<_> = lock(&self.agents).values().cloned().collect();
                for agent in agents {
                    agent.tell(news.clone());
                }
            }
        }
    }

    fn notices(&self) -> Notices {
        let (talk, ours) = (self.talk.notices(), self.ours.notices());
        let tagged =
            futures::stream::select(talk.map(|outside| (Whose::Talk, outside)), ours.map(|o| (Whose::Ours, o)));
        let agents: Vec<_> = lock(&self.agents).iter().map(|(id, thinking)| (id.clone(), thinking.clone())).collect();
        let mut streams: Vec<futures::stream::BoxStream<'static, (Whose, Outside)>> = vec![tagged.boxed()];
        for (id, thinking) in agents {
            streams.push(
                thinking
                    .notices()
                    .map(move |mut outside| {
                        // An agent's notice is said in its voice: its `as`.
                        if let Unasked::Notice(notice) = &mut outside.what {
                            notice.speaker.get_or_insert_with(|| id.clone());
                        }
                        (Whose::Agent(id.clone()), outside)
                    })
                    .boxed(),
            );
        }
        let me =
            SwitchView { settings: self.settings.clone(), notices: self.notices.clone(), calls: self.calls.clone() };
        futures::stream::select_all(streams)
            .filter_map(move |(whose, outside)| {
                let keep = me.keep(&whose, &outside);
                async move { keep.then_some(outside) }
            })
            .boxed()
    }
}

/// What the notices' filter needs of the switch, without holding the switch.
struct SwitchView {
    settings: Arc<SettingsService>,
    notices: Arc<Mutex<HashMap<String, Whose>>>,
    calls: Arc<Mutex<HashMap<String, Whose>>>,
}

impl SwitchView {
    /// Who says the notices of a kind of device now. A phone's are the talk layer's always: our Thinking is one for the
    /// home and tells the computer's works, the talk layer behind a phone's door tells that phone's
    /// (docs/plans/voiced-results.md: every «Готово» for a phone was dropped here, taken for a station's).
    fn speaks_for(&self, kind: Kind) -> Whose {
        if kind == Kind::Phone {
            return Whose::Talk;
        }
        match Settings::of(&self.settings).implementation(Where::of(kind, true)) {
            Implementation::Talk => Whose::Talk,
            Implementation::Ours => Whose::Ours,
        }
    }

    /// A notice is said when its Thinking stands for its device's kind now; an agent's always. A withdrawal goes from
    /// the one whose the notice was; of a notice nobody knows (from before a restart), from the one that speaks now.
    fn keep(&self, whose: &Whose, outside: &Outside) -> bool {
        match &outside.what {
            Unasked::Notice(notice) => {
                let kind = kind_of(notice.to.as_ref().and_then(|hint| hint.device.as_deref()));
                let keep = matches!(whose, Whose::Agent(_)) || *whose == self.speaks_for(kind);
                if keep {
                    lock(&self.notices).insert(notice.notice.clone(), whose.clone());
                }
                keep
            }
            Unasked::Withdraw { notice } => {
                let known = lock(&self.notices).get(notice).cloned();
                match known {
                    Some(known) => known == *whose,
                    None => matches!(whose, Whose::Agent(_)) || *whose == self.speaks_for(Kind::Computer),
                }
            }
            Unasked::Hands { call, .. } => {
                lock(&self.calls).insert(call.clone(), whose.clone());
                true
            }
            Unasked::Unknown => false,
        }
    }
}
