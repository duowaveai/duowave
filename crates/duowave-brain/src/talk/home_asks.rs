//! A question the home has about what an agent asked for (docs/plans/home-questions.md).
//!
//! The home asks before it does some things: «Папку «…» я нашла сама. Работать в ней?», «Добавить туда или начать
//! новую?», «Какую: … или …?». A person's phrase raises such a question on their device, where they hear it. An agent's
//! call used to raise it on the computer, where nobody had said a word: it came back to the agent as the tool's text,
//! the person never saw it, and the work never began (29.12). Now it stays with the call (`Asked::ask_from`), and the
//! home line sees it through (mcp/home_asks.rs), whatever tool raised it:
//!
//! 1. the person's own words in the task may answer it already: «Чутьё» reads them (`already_answered`);
//! 2. they do not, or nobody can tell: the person is asked, in that very task, with the answers to press or say;
//! 3. the answer goes the one way of all answers (`TalkLayer::answer`), and the home does what waited for it.
//!
//! What spends money, sends or deletes is never read from earlier words (`HomeAsks::consent`): only the person's own
//! answer to that very question counts, as `core::danger` says.

use std::collections::BTreeMap;

use super::asked::{Kind, Pending, Question};
use super::layer::TalkLayer;
use super::pack::{self, Pack};
use super::ready::Answer;
use super::system::{Expects, Reply};
use super::threads::Who;
use super::works::Work;
use crate::core::danger::Danger;

/// How long a model may read the person's words: nobody waits on the line, and late means the person is asked.
const DEADLINE_MS: u64 = 8_000;
/// The person's lines of the task read for the answer, the latest, and the most of them in characters.
const LINES: usize = 60;
const CHARS: usize = 2_000;

/// Other things of a kind told to the model beside the one asked about, at most.
const OTHERS: usize = 20;

/// What the home knows of the thing it asks about and its question does not say. People name things their own way: by
/// another name, by the place, by who does it. A model that sees only the question's words takes a neighbour for the
/// thing, or the thing for a stranger.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Known {
    /// Every name of the very thing asked about.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub about: Vec<String>,
    /// The others of its kind here, each with its names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<String>,
    /// More of an answer, by its key: who does that work, and where.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub details: BTreeMap<String, String>,
}

/// A home's question as a work's question shows it, and what each of its answers is to the layer.
#[derive(Debug, Clone, PartialEq)]
pub struct HomeAsks {
    pub text: String,
    pub expects: Expects,
    /// Its yes is dangerous: it counts by the one rule.
    pub danger: Option<Danger>,
    /// Only the person's answer to this very question counts, never what they said before it.
    pub consent: bool,
    /// The answers: the key «Чутьё» picks one by, its words, and the layer's own.
    answers: Vec<(String, String, Answer)>,
    /// What the home knows besides, for whoever reads the person's words.
    pub known: Known,
}

impl HomeAsks {
    /// None: the question has no words to ask it by.
    pub fn of(pack: &Pack, kind: Kind, pending: Option<&Pending>) -> Option<HomeAsks> {
        let text = pending?.question.as_deref().map(str::trim).filter(|text| !text.is_empty())?.to_string();
        let choice = |options: Vec<(String, Answer)>| {
            let answers: Vec<_> =
                options.into_iter().enumerate().map(|(at, (words, is))| ((at + 1).to_string(), words, is)).collect();
            let expects = Expects::Choice { options: answers.iter().map(|(_, words, _)| words.clone()).collect() };
            HomeAsks { text: text.clone(), expects, danger: None, consent: false, answers, known: Known::default() }
        };
        let yes_no = |danger: Option<Danger>, consent: bool| HomeAsks {
            text: text.clone(),
            expects: Expects::YesNo,
            danger,
            consent,
            answers: vec![("yes".into(), "yes".into(), Answer::Yes), ("no".into(), "no".into(), Answer::No)],
            known: Known::default(),
        };
        let work = &pack.work;
        Some(match kind {
            Kind::Similar if pending?.in_system.is_some() => choice(vec![
                (work.system.add_there.to_string(), Answer::Edit),
                (work.system.begin_new.to_string(), Answer::New),
            ]),
            Kind::Similar => choice(vec![
                (work.say.similar_change.to_string(), Answer::Edit),
                (work.say.similar_new.to_string(), Answer::New),
            ]),
            Kind::Which => {
                let named = pending?.names.iter().enumerate();
                choice(named.map(|(at, name)| (name.clone(), Answer::Choice(at))).collect())
            }
            Kind::Project | Kind::Copy | Kind::Remake | Kind::Off | Kind::Meant => yes_no(None, false),
            Kind::Run => yes_no(Some(Danger::Money), true),
            Kind::Cloud => yes_no(Some(Danger::Outside), true),
            Kind::Delete => yes_no(Some(Danger::Delete), true),
            // A question of another kind is the person's alone to answer.
            _ => yes_no(None, true),
        })
    }

    /// What a reply is to the layer. None: words that are no answer of the question's own.
    pub fn answer_of(&self, reply: &Reply) -> Option<Answer> {
        let found = match reply {
            Reply::Yes => self.answers.iter().find(|(.., is)| *is == Answer::Yes),
            Reply::No => self.answers.iter().find(|(.., is)| *is == Answer::No),
            Reply::Choice(at) => self.answers.get(*at),
            Reply::Free(words) => {
                let said = crate::skills::text::normalize(words);
                self.answers.iter().find(|(_, option, _)| crate::skills::text::normalize(option) == said)
            }
        };
        found.map(|(.., is)| is.clone())
    }

    /// The words of an answer, for the agent that called.
    pub fn words_of(&self, answer: &Answer) -> String {
        self.answers.iter().find(|(.., is)| is == answer).map(|(_, words, _)| words.clone()).unwrap_or_default()
    }

    /// The question «Чутьё» is asked about these words of the person's, in `lang`.
    pub fn read_in(&self, said: &str, lang: &str) -> crate::sense::Question {
        let answers: Vec<_> = self.answers.iter().map(|(key, words, _)| (key.clone(), words.clone())).collect();
        crate::dialog::sense_models::answered_question(&self.text, &answers, &self.known, said, Some(lang))
    }
}

/// A thing by its name with the others it is called by, as «Сейчас» writes a project: «site (лендинг)».
pub(crate) fn called(names: &[String]) -> String {
    match names.split_first() {
        Some((name, others)) if !others.is_empty() => format!("{name} ({})", others.join(", ")),
        Some((name, _)) => name.clone(),
        None => String::new(),
    }
}

impl TalkLayer {
    /// The question the home raised on this call, in the language of the work the call was made for.
    pub fn asks_of_call(&self, call: &str) -> Option<HomeAsks> {
        let (origin, question) = self.asked.of_call(call)?;
        let mut asks = HomeAsks::of(pack::of(self.lang_of_origin(&origin)), question.kind, question.pending.as_ref())?;
        asks.known = self.known_of(&question);
        Some(asks)
    }

    /// What the home knows of what this question is about. Facts of the home alone: a word of the agent whose call
    /// raised it could talk the model into an answer.
    fn known_of(&self, question: &Question) -> Known {
        let mut known = Known::default();
        let Some(pending) = &question.pending else { return known };
        match question.kind {
            Kind::Project => {
                let folders = self.folders_called();
                for (id, names) in &folders {
                    match Some(id) == pending.thing.as_ref() {
                        true => known.about = names.clone(),
                        false => known.others.push(called(names)),
                    }
                }
                // The places only sessions of programs were in: a person names them all the same.
                let systems = self.systems();
                known.others.extend(systems.map(|it| super::layer::places_beside(&it, &folders)).unwrap_or_default());
                known.others.truncate(OTHERS);
            }
            Kind::Similar => known.details.extend(self.whose(&question.work).map(|whose| ("1".to_string(), whose))),
            Kind::Which => {
                let choices = pending.choices.iter().enumerate();
                known.details = choices.filter_map(|(at, id)| Some(((at + 1).to_string(), self.whose(id)?))).collect();
            }
            _ => {}
        }
        known
    }

    /// Who does a work and in which folder, by the names people call them.
    fn whose(&self, work: &str) -> Option<String> {
        let work = self.works.get(work)?;
        let agent = work.system.as_ref().and_then(|system| self.system_names().remove(system));
        let folder = self.folder_of_work(&work).and_then(|folder| {
            self.folders_called().into_iter().find(|(id, _)| *id == folder).map(|(_, names)| called(&names))
        });
        let facts: Vec<String> = agent.into_iter().chain(folder).collect();
        (!facts.is_empty()).then(|| facts.join(", "))
    }

    /// The answer the person gave already, in their own words in the task (`work`): «Чутьё» reads them, once it passed
    /// its check of the kind (`sense_models::check_seat`). None: they said nothing of it, only they may answer, or
    /// nobody could tell — the person is asked.
    pub async fn already_answered(&self, asks: &HomeAsks, work: &Work, call: &str) -> Option<Answer> {
        if asks.consent {
            return None;
        }
        self.answer_in(asks, &self.said_in(work)?, self.lang_of_work(work), call).await
    }

    /// The answer these words of the person give to the question, if «Чутьё» finds one in them.
    pub async fn answer_in(&self, asks: &HomeAsks, said: &str, lang: &str, call: &str) -> Option<Answer> {
        use crate::sense;
        if asks.consent || said.trim().is_empty() {
            return None;
        }
        self.seat_check(sense::Kind::Answered);
        let mut question = asks.read_in(said, lang);
        question.about = Some(call.to_string());
        question.deadline_ms = Some(DEADLINE_MS);
        let sense = self.sense();
        let pick = sense.ask_async(&question).await.pick;
        let found = asks.answers.iter().find(|(key, ..)| Some(key) == pick.as_ref());
        if let Some(journal) = sense.journal() {
            journal.acted(sense::Kind::Answered, call, if found.is_some() { "said" } else { "asked" });
        }
        found.map(|(.., is)| is.clone())
    }

    /// What the person answered when asked, beside what «Чутьё» made of their earlier words.
    pub fn answered_when_asked(&self, asks: &HomeAsks, answer: Option<&Answer>, call: &str) {
        let key = asks.answers.iter().find(|(.., is)| Some(is) == answer).map_or("own words", |(key, ..)| key);
        if let Some(journal) = self.sense().journal() {
            journal.outcome(crate::sense::Kind::Answered, call, key);
        }
    }

    /// The call's question answered: what waited for it is done, and these are the home's words of it. It may have
    /// raised the next question on the same call.
    pub async fn answer_call(&self, call: &str, answer: Answer) -> Option<String> {
        let (origin, question) = self.asked.of_call(call)?;
        Some(self.answer(origin, &question.work, question.kind, question.again, answer).await)
    }

    /// The person's own words in a task's talk, the oldest line first, the latest of them when they are many. Only what
    /// stands in the talk as a person's line: a brief may be an agent's.
    fn said_in(&self, work: &Work) -> Option<String> {
        let lines = self.chat()?.lines_of_task(&work.task, None, LINES).ok()?;
        let mut said: Vec<&str> = Vec::new();
        let mut left = CHARS;
        for line in lines.iter().rev().filter(|line| line.who == Who::Person) {
            let text = line.text.trim();
            let long = text.chars().count();
            if text.is_empty() {
                continue;
            }
            if long > left {
                break;
            }
            left -= long;
            said.push(text);
        }
        said.reverse();
        (!said.is_empty()).then(|| said.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;

    use super::super::origin::Origin;
    use super::super::task_tests::{bench, typed};
    use super::super::threads::NewMessage;
    use super::*;
    use crate::memory::text::Lang;
    use crate::sense::{self, By, Missed, Mode, ModelStep, Sense};

    /// A seat that reads the words given as this answer, on or in shadow.
    struct Reads {
        pick: &'static str,
        mode: Mode,
        asked: Mutex<Vec<sense::Question>>,
    }

    #[async_trait]
    impl ModelStep for Reads {
        fn by(&self) -> By {
            By::Model
        }
        fn mode(&self, _kind: sense::Kind) -> Mode {
            self.mode
        }
        async fn ask(&self, question: &sense::Question) -> Result<sense::Answer, Missed> {
            self.asked.lock().unwrap().push(question.clone());
            let p = vec![(self.pick.to_string(), 0.97)];
            Ok(sense::Answer { pick: Some(self.pick.into()), p, ..sense::Answer::default() })
        }
    }

    fn reads(talk: &TalkLayer, pick: &'static str, mode: Mode) -> Arc<Reads> {
        let model = Arc::new(Reads { pick, mode, asked: Default::default() });
        talk.set_sense(Arc::new(Sense::new(Vec::new()).with_models(vec![model.clone()])));
        model
    }

    fn pending(question: &str) -> Pending {
        Pending { question: Some(question.into()), ..Pending::default() }
    }

    fn of(kind: Kind, pending: &Pending) -> HomeAsks {
        HomeAsks::of(pack::of(Lang::Ru), kind, Some(pending)).unwrap_or_else(|| panic!("{kind:?}: no way to ask it"))
    }

    /// Whatever kind of question the home raises, it can be put to the person, and each answer they can give is one the
    /// layer acts on. A kind nobody thought of here is the person's alone to answer.
    #[test]
    fn every_kind_can_be_asked_and_each_of_its_answers_is_one_of_the_layers() {
        for kind in Kind::ALL {
            let names = vec!["Часы".to_string(), "Будильник".to_string()];
            let asks = of(*kind, &Pending { names, ..pending("Какую?") });
            let answers = match &asks.expects {
                Expects::YesNo => vec![Reply::Yes, Reply::No],
                Expects::Choice { options } => {
                    assert!(options.len() > 1, "{kind:?}: nothing to choose from");
                    (0..options.len()).map(Reply::Choice).collect()
                }
                Expects::Free => panic!("{kind:?}: the layer reads no words of its own here"),
            };
            for reply in answers {
                let answer = asks.answer_of(&reply).unwrap_or_else(|| panic!("{kind:?}: {reply:?} is no answer"));
                assert!(!asks.words_of(&answer).is_empty(), "{kind:?}");
            }
            assert_eq!(asks.danger.is_some(), matches!(kind, Kind::Run | Kind::Cloud | Kind::Delete), "{kind:?}");
            assert!(asks.danger.is_none() || asks.consent, "{kind:?}: a dangerous yes is never read from words");
        }
        assert!(HomeAsks::of(pack::of(Lang::Ru), Kind::Project, None).is_none());
    }

    #[test]
    fn an_option_said_in_its_own_words_is_that_option() {
        let names = vec!["Часы".to_string(), "Будильник".to_string()];
        let asks = of(Kind::Which, &Pending { names, ..pending("Какую?") });
        assert_eq!(asks.answer_of(&Reply::Free("будильник".into())), Some(Answer::Choice(1)));
        assert_eq!(asks.answer_of(&Reply::Free("никакую".into())), None);
    }

    /// The task's work with these lines of the person's in its talk, and one of the agent's.
    async fn said(bench: &super::super::task_tests::Bench, lines: &[&str]) -> Work {
        let work = bench.task("подготовь среду").await;
        let thread = bench.chat.main_of(&super::super::task_tests::admin()).unwrap().id;
        let line = |who: Who, text: &str| NewMessage {
            thread: thread.clone(),
            at: crate::utils::time::now_ms(),
            who: Some(who),
            text: text.into(),
            task: Some(work.task.clone()),
            side: true,
            ..NewMessage::default()
        };
        for text in lines {
            assert!(bench.chat.keep(line(Who::Person, text)));
        }
        assert!(bench.chat.keep(line(Who::Character, "Работаю в этой папке, да.")));
        work
    }

    /// The talk of 29.12: the person had said where to work, and the home's question about that very folder went to
    /// nobody. Their words answer it now, theirs alone, and the agent's do not.
    #[tokio::test]
    async fn the_persons_own_words_answer_the_homes_question() {
        let bench = bench();
        let work = said(&bench, &["Да, работай в папке dev-env."]).await;
        let asks = of(Kind::Project, &pending("Папку «dev-env» я нашла сама. Работать в ней?"));
        let model = reads(&bench.talk, "yes", Mode::On);
        assert_eq!(bench.talk.already_answered(&asks, &work, "call-0").await, Some(Answer::Yes));
        let asked = model.asked.lock().unwrap()[0].clone();
        assert_eq!(asked.kind, sense::Kind::Answered);
        assert!(asked.text.contains("Да, работай в папке dev-env."), "{}", asked.text);
        assert!(!asked.text.contains("Работаю в этой папке"), "an agent's words answer nothing: {}", asked.text);
        assert_eq!(asked.about.as_deref(), Some("call-0"));
    }

    /// Nobody guesses: the model found no answer, is not switched on yet, or there is none, and so the person is asked.
    #[tokio::test]
    async fn without_a_sure_answer_the_person_is_asked() {
        let bench = bench();
        let work = said(&bench, &["Подготовь среду."]).await;
        let asks = of(Kind::Project, &pending("Работать в ней?"));
        assert_eq!(bench.talk.already_answered(&asks, &work, "call-0").await, None, "no model");
        reads(&bench.talk, sense::UNSAID, Mode::On);
        assert_eq!(bench.talk.already_answered(&asks, &work, "call-0").await, None, "nothing said of it");
        // «В recipes-backup» is no refusal: the folder they named must not be lost behind a «no».
        reads(&bench.talk, sense::OTHER, Mode::On);
        assert_eq!(bench.talk.answer_in(&asks, "В соседней папке.", "ru", "call-0").await, None, "another thing named");
        reads(&bench.talk, "yes", Mode::Shadow);
        assert_eq!(bench.talk.already_answered(&asks, &work, "call-0").await, None, "its check is not passed");
    }

    /// Money, the cloud and what cannot be undone: earlier words are not even read.
    #[tokio::test]
    async fn a_dangerous_yes_is_never_read_from_earlier_words() {
        let bench = bench();
        let work = said(&bench, &["Да, отдавай в облако, запускай и удаляй."]).await;
        let model = reads(&bench.talk, "yes", Mode::On);
        for kind in [Kind::Cloud, Kind::Run, Kind::Delete] {
            let asks = of(kind, &pending("Отдать?"));
            assert_eq!(bench.talk.already_answered(&asks, &work, "call-0").await, None, "{kind:?}");
            assert_eq!(bench.talk.answer_in(&asks, "да", "ru", "call-0").await, None, "{kind:?}");
        }
        assert!(model.asked.lock().unwrap().is_empty());
    }

    /// A question raised on a call is the call's: no device waits for its answer. Once the call is over it is gone.
    #[test]
    fn a_question_of_a_call_waits_on_no_device() {
        let talk = bench().talk;
        let call = talk.asked.begin_call();
        let origin = Origin { call: Some(call.clone()), ..typed() };
        talk.asked.ask_from(&origin, "w1", Kind::Project, pending("Работать в ней?"));
        assert!(talk.asked.open(&origin.device).is_none());
        assert_eq!(talk.asks_of_call(&call).unwrap().text, "Работать в ней?");
        talk.asked.end_call(&call);
        assert!(talk.asks_of_call(&call).is_none());
        // A person's phrase: their device's, as ever.
        talk.asked.ask_from(&typed(), "w1", Kind::Project, pending("Работать в ней?"));
        assert!(talk.asked.open(&typed().device).is_some());
    }
}
