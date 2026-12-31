//! A question the home has about what an agent asked for, seen through to its answer (docs/plans/home-questions.md,
//! talk/home_asks.rs).
//!
//! Every shared tool an agent calls runs as a call of its own (`Call`), and a question raised while it runs is kept with
//! it (`Asked::ask_from`), whatever the tool. So the rule has one place: a home's question on an agent's call ends in an
//! answer, or in a question the person sees. The person's own words in the task answer it when «Чутьё» finds the answer
//! there; else the person is asked in that task, and the answer counts whenever it comes. The home itself then does
//! what the agent asked for: the agent never calls again to pass an answer on.
//!
//! The agent's call waits as long as its harness lets it, as a question of its own does. An answer that comes later goes
//! into its task as words of the home.

use std::sync::Arc;

use serde_json::{json, Value};
use tokio::sync::oneshot;

use super::home_line::{AgentLine, Out};
use crate::core::identity::Principal;
use crate::talk::home_asks::HomeAsks;
use crate::talk::ready::Answer;
use crate::talk::system::Reply;
use crate::talk::works::Work;
use crate::talk::TalkLayer;

/// One answer may raise the next question («работать в ней?», then «добавить туда или начать новую?»): so many in one
/// call at most.
const MOST: usize = 4;

/// What the call says while the person has the home's question in front of them.
const WAITS: &str = "Nothing is begun yet. The home needs the person's answer to this question first; they have it in \
front of them, with the answers to press or say. Do not call this again and do not ask them yourself. Once they answer, \
the home does it itself and tells you here, even after your turn ends. Until then do not say that it is done or begun: \
go on with what does not need it, or end your turn saying what is waited for.";

/// What an agent's own question gets while the home's stands in the same task: a task has one question.
pub(super) fn first(question: &str) -> String {
    format!(
        "not asked: the home waits for the person's answer to its own question in this task, «{question}». It tells you \
         here once they answer; ask yours after that."
    )
}

/// Who gave the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
    /// It stood in what they had said in the task.
    Earlier,
    /// They answered when the home asked.
    Asked,
}

/// A question of the call and what became of it.
struct Step {
    question: String,
    answer: String,
    by: By,
}

/// How a call ended whose question the home saw through.
struct Done {
    steps: Vec<Step>,
    /// The home's words of what it did, or why it did not.
    said: Option<String>,
    /// The work it began.
    began: Option<Work>,
    /// The person answered in words that are no answer of the question: the agent reads them.
    own_words: Option<(String, String)>,
    /// Nobody can answer any more: the task was stopped.
    gone: bool,
}

/// A call of a shared tool by an agent.
pub(super) struct Call {
    talk: Arc<TalkLayer>,
    line: Arc<AgentLine>,
    id: String,
    tool: String,
    /// The agent's task it was made for.
    task: Option<String>,
    principal: String,
    name: String,
    since: u64,
    out: Out,
}

impl Drop for Call {
    fn drop(&mut self) {
        self.talk.asked.end_call(&self.id);
    }
}

impl Call {
    pub(super) fn begin(
        talk: Arc<TalkLayer>,
        line: Arc<AgentLine>,
        tool: &str,
        task: Option<String>,
        principal: &Principal,
        out: Out,
    ) -> Call {
        let id = talk.asked.begin_call();
        let (principal, name) = (principal.id.clone(), principal.name.clone());
        Call { talk, line, id, tool: tool.into(), task, principal, name, since: crate::utils::time::now_ms(), out }
    }

    pub(super) fn id(&self) -> &str {
        &self.id
    }

    /// The tool's answer as it came when the home had no question; else what came of the question, as far as the call
    /// may wait for it.
    pub(super) async fn settled(self, came: Result<String, String>) -> Result<String, String> {
        let Some(asks) = self.talk.asks_of_call(&self.id) else { return came };
        let wait = self.line.home_wait();
        let (tell, mut told) = oneshot::channel::<Done>();
        let tool = self.tool.clone();
        tokio::spawn(async move {
            let done = self.through().await;
            // Nobody waits on the line any more: it goes into the task.
            if let Err(done) = tell.send(done) {
                self.later(&done);
            }
        });
        let done = match tokio::time::timeout(wait, &mut told).await {
            Ok(done) => done.ok(),
            Err(_) => {
                told.close();
                told.try_recv().ok()
            }
        };
        Ok(match done {
            Some(done) => done.told(&tool),
            None => json!({ "work": null, "state": "waits for the person", "home_asks": asks.text, "note": WAITS })
                .to_string(),
        })
    }

    async fn through(&self) -> Done {
        let mut done = Done { steps: Vec::new(), said: None, began: None, own_words: None, gone: false };
        while let Some(asks) = self.talk.asks_of_call(&self.id).filter(|_| done.steps.len() < MOST) {
            let work = self.task.as_deref().and_then(|task| self.talk.system_work(&self.line.target_of(task)));
            let earlier = match &work {
                Some(work) => self.talk.already_answered(&asks, work, &self.id).await,
                None => None,
            };
            let (answer, by) = match earlier {
                Some(answer) => (answer, By::Earlier),
                None => match self.asked(&asks, work.as_ref()).await {
                    Some(Ok(answer)) => (answer, By::Asked),
                    Some(Err(words)) => {
                        self.wrote(&asks.text, Some((By::Asked, &words)), work.as_ref());
                        done.own_words = Some((asks.text, words));
                        return done;
                    }
                    None => {
                        self.wrote(&asks.text, None, work.as_ref());
                        done.gone = true;
                        return done;
                    }
                },
            };
            let words = asks.words_of(&answer);
            self.wrote(&asks.text, Some((by, &words)), work.as_ref());
            done.steps.push(Step { question: asks.text.clone(), answer: words, by });
            done.said = self.talk.answer_call(&self.id, answer).await;
        }
        let works = self.talk.works().all(None, None).into_iter();
        done.began = works
            .filter(|work| work.started_at >= self.since && work.origin.who.as_deref() == Some(self.name.as_str()))
            .max_by_key(|work| work.started_at);
        done
    }

    /// The person's answer: the question's own, or their other words. None: it is asked of nobody any more.
    async fn asked(&self, asks: &HomeAsks, work: Option<&Work>) -> Option<Result<Answer, String>> {
        let key = match work {
            Some(work) => crate::inbox::keys::work(&work.id),
            None => crate::inbox::keys::agent(&self.principal),
        };
        let until = crate::utils::time::now_ms() + super::home_line::ON_PERSON.as_millis() as u64;
        self.out.question(&self.principal, &key, &asks.text, until).await;
        let reply = self.line.ask_for_home(&asks.text, asks.expects.clone(), asks.danger, self.task.as_deref()).await?;
        let mut answer = asks.answer_of(&reply);
        if let (None, Reply::Free(words)) = (&answer, &reply) {
            // «В первую, где видео»: an answer in words of their own.
            let lang = work.map(|work| self.talk.lang_of_work(work)).unwrap_or(crate::locale::SOURCE);
            answer = self.talk.answer_in(asks, words, lang, &self.id).await;
        }
        self.talk.answered_when_asked(asks, answer.as_ref(), &self.id);
        Some(match (answer, reply) {
            (Some(answer), _) => Ok(answer),
            (None, Reply::Free(words)) => Err(words),
            (None, reply) => Err(format!("{reply:?}")),
        })
    }

    /// The question and how it ended, in the journal of events (`home.asked`).
    fn wrote(&self, question: &str, answered: Option<(By, &str)>, work: Option<&Work>) {
        use crate::course::{self, kinds, Event, How};
        let (by, how) = match answered {
            Some((By::Earlier, _)) => ("words", How::Guessed),
            Some((By::Asked, _)) => ("person", How::Said),
            None => ("nobody", How::Seen),
        };
        tracing::info!(target: "talk", "agent {}: the home's question on its {} ended: {by}", self.name, self.tool);
        let Some(db) = &self.out.db else { return };
        let who = match (answered, work.and_then(|work| work.origin.who.as_deref())) {
            (None, _) => course::DUOWAVE.to_string(),
            (_, Some(person)) => course::person(person),
            (_, None) => course::HOUSEHOLD.to_string(),
        };
        let course = work.and_then(|work| course::course_of(db, course::Owner::Work, &work.id));
        let course = course.unwrap_or_else(|| course::course_or_new(course::current().as_deref()));
        let mut data = json!({ "tool": self.tool, "agent": self.principal, "by": by });
        if let Some((_, answer)) = answered {
            data["answer"] = json!(answer);
        }
        let mut event = Event::new(course, kinds::HOME_ASKED, who, how).text(question.to_string()).data(data);
        if let Some(work) = work {
            event = event.work(work.id.clone());
        }
        db.course().write(event);
    }

    /// The answer came after the agent's call was over.
    fn later(&self, done: &Done) {
        let Some(task) = self.task.as_deref().filter(|_| !done.gone) else { return };
        let words = format!("(The home, about your earlier call of {}: {})", self.tool, done.told(&self.tool));
        if !self.line.told_later(task, &words) {
            tracing::info!(target: "talk", "agent {}: nobody to tell what came of its {}", self.name, self.tool);
        }
    }
}

impl Done {
    /// For the agent: what the home asked, what the person answered, what the home did.
    fn told(&self, tool: &str) -> String {
        let asked: Vec<Value> = self
            .steps
            .iter()
            .map(|step| {
                let by = match step.by {
                    By::Earlier => "the person, in what they had said in this task",
                    By::Asked => "the person, asked by the home",
                };
                json!({ "question": step.question, "answer": step.answer, "answered_by": by })
            })
            .collect();
        let mut told = json!({ "work": self.began.as_ref().map(|work| work.id.clone()), "home_asked": asked });
        if let Some(said) = &self.said {
            told["said"] = json!(said);
        }
        let begins = tool == "work_start";
        told["state"] = json!(match (&self.began, &self.own_words) {
            _ if self.gone => "not done: the task was stopped before the person answered",
            (_, Some(_)) => "not done: the person answered in words of their own, act on them",
            (Some(_), _) => "started",
            (None, _) if begins => "not started: `said` tells why",
            (None, _) => "done as `said` tells",
        });
        if let Some((question, words)) = &self.own_words {
            told["home_asks"] = json!(question);
            told["person_said"] = json!(words);
        }
        told.to_string()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use serde_json::Map;

    use super::super::home_line::tests::{admin, args, bench, key, until, Bench};
    use super::super::home_line::SharedTools;
    use super::*;
    use crate::core::identity::permissions::AGENT_SCREEN;
    use crate::dialog::connectors::{LineUse, Mark, ToolContext, ToolContribution};
    use crate::dialog::llm::LlmTool;
    use crate::talk::asked::{InSystem, Kind, Pending};
    use crate::talk::origin::Origin;
    use crate::talk::works::WorkState;

    /// A tool of the home that has a question before it does its thing, whatever the tool: the test names the question.
    struct Asks {
        talk: Arc<TalkLayer>,
        raises: Mutex<Vec<(Kind, Pending)>>,
    }

    impl SharedTools for Asks {
        fn shared(&self) -> Vec<ToolContribution> {
            let (talk, raises) = (self.talk.clone(), self.raises.lock().unwrap().clone());
            vec![ToolContribution {
                tool: LlmTool { name: "home_thing".into(), description: "d".into(), parameters: json!({}) },
                app: None,
                permission: String::new(),
                run: Arc::new(move |_: Map<String, Value>, context: ToolContext| {
                    let (talk, raises) = (talk.clone(), raises.clone());
                    Box::pin(async move {
                        let mut origin = Origin { call: context.told.call().map(str::to_string), ..admin() };
                        origin.who = Some(context.principal.name.clone());
                        for (kind, pending) in raises {
                            talk.asked.ask_from(&origin, "", kind, pending);
                        }
                        Ok("the tool's own words".to_string())
                    })
                }),
                read_only: false,
                plays: false,
                outside: false,
                spoken: false,
                kept: None,
                line: Some(LineUse { grant: AGENT_SCREEN, mark: Mark::Change }),
            }]
        }
    }

    fn home(raises: Vec<(Kind, Pending)>) -> (Bench, Arc<Asks>) {
        let bench = bench();
        bench.line.set_talk(&bench.layer);
        let asks = Arc::new(Asks { talk: bench.layer.clone(), raises: Mutex::new(raises) });
        bench.line.set_connectors(&asks);
        (bench, asks)
    }

    fn pending(question: &str) -> Pending {
        Pending { question: Some(question.into()), text: "сделай".into(), ..Pending::default() }
    }

    fn agent() -> Principal {
        key(&["agent.*"])
    }

    /// The agent calls the tool, in the task named or in none.
    fn calls(bench: &Bench, task: Option<&str>) -> tokio::task::JoinHandle<Result<String, String>> {
        let (line, given) = (bench.line.clone(), task.map(|task| json!({ "task": task })).unwrap_or(json!({})));
        tokio::spawn(async move { line.call(&agent(), "home_thing", &args(given)).await })
    }

    fn asked_of(bench: &Bench, question: &str) -> Option<Work> {
        bench.layer.works().all(None, None).into_iter().find(|work| {
            let asked = work.question.as_ref();
            asked.is_some_and(|asked| asked.kind == Some(Kind::Question) && asked.text == question)
        })
    }

    async fn task(bench: &Bench, title: &str) -> Work {
        let card = args(json!({ "task": "t-1", "title": title }));
        assert_eq!(bench.line.call(&agent(), "desk_card", &card).await.as_deref(), Ok("shown"));
        let named = || bench.layer.works().all(None, None).into_iter().find(|work| work.title == title);
        until("the task shows", || named().is_some()).await;
        named().unwrap()
    }

    /// The rule itself: whatever the home asks about an agent's call, the person sees it in the home's own words, may
    /// answer it, and the agent hears what came of it. Never the question alone, as if it were the tool's result.
    #[tokio::test]
    async fn any_question_of_the_home_on_an_agents_call_is_asked_of_the_person_and_its_answer_reaches_the_agent() {
        let in_system = InSystem { system: "one".into(), folder: "f".into(), folder_name: "Сайт".into() };
        let raised = vec![
            (Kind::Project, pending("Папку «Сайт» я нашла сама. Работать в ней?")),
            (Kind::Similar, pending("Поправить «Часы» или сделать новую?")),
            (
                Kind::Similar,
                Pending {
                    in_system: Some(in_system), ..pending("Добавить туда или начать новую?")
                },
            ),
            (
                Kind::Which,
                Pending {
                    choices: vec!["1".into(), "2".into()],
                    names: vec!["Часы".into(), "Будильник".into()],
                    ..pending("Какую?")
                },
            ),
            (Kind::Copy, pending("Сделать свою копию?")),
            (Kind::Remake, pending("Сделать заново?")),
            (Kind::Meant, pending("Это к «Отелям»?")),
            (Kind::Off, pending("Сделать без него?")),
            (Kind::Cloud, pending("В облако уйдут задача и изменения. Отдать?")),
            (Kind::Run, pending("Запуск платный. Запускать?")),
            (Kind::Delete, pending("Удалить черновик?")),
        ];
        for (kind, waits) in raised {
            for known in [true, false] {
                let question = waits.question.clone().unwrap();
                let (bench, _asks) = home(vec![(kind, waits.clone())]);
                if known {
                    task(&bench, "Меню").await;
                }
                let call = calls(&bench, known.then_some("t-1"));
                until(&format!("{kind:?}: asked"), || asked_of(&bench, &question).is_some()).await;
                let work = asked_of(&bench, &question).unwrap();
                assert_eq!(work.title == "Меню", known, "{kind:?}: in the task it was asked for");
                let device = crate::talk::COMPUTER;
                assert!(bench.layer.asked.open(device).is_none(), "{kind:?}: no question nobody heard");
                let choice = work.question.as_ref().and_then(|question| question.expects.clone());
                let reply = match choice {
                    Some(crate::talk::system::Expects::Choice { options }) => {
                        assert!(options.len() > 1 && options.iter().all(|option| !option.is_empty()), "{kind:?}");
                        Reply::Choice(1)
                    }
                    _ => Reply::No,
                };
                let tap = Origin { via: crate::talk::origin::Via::Text, ..admin() }
                    .from_place(crate::core::danger::Place::Window);
                assert!(bench.layer.reply_work(tap, &work.id, reply).await.is_some(), "{kind:?}");
                let told: Value = serde_json::from_str(&call.await.unwrap().unwrap()).unwrap();
                assert_eq!(told["home_asked"][0]["question"], json!(question), "{told}");
                assert_eq!(told["home_asked"][0]["answered_by"], "the person, asked by the home");
                assert!(told["home_asked"][0]["answer"].as_str().is_some_and(|answer| !answer.is_empty()), "{told}");
                assert!(told["said"].is_string() && told["state"].is_string(), "{told}");
            }
        }
    }

    #[tokio::test]
    async fn a_call_the_home_has_no_question_about_answers_as_it_came() {
        let (bench, _asks) = home(Vec::new());
        assert_eq!(calls(&bench, None).await.unwrap().as_deref(), Ok("the tool's own words"));
        crate::course::flush(&bench.db);
        let filter = crate::course::Filter { kinds: vec!["home.asked".into()], ..Default::default() };
        assert!(crate::course::read(&bench.db, &filter).unwrap().is_empty());
    }

    /// The person took longer than the agent's call may wait: the agent hears that nothing is begun, its own question
    /// waits its turn, and the late answer is acted on by the home, which tells it into the task.
    #[tokio::test]
    async fn an_answer_after_the_call_is_acted_on_and_told_into_the_task() {
        let (bench, _asks) = home(vec![(Kind::Project, pending("Работать в ней?"))]);
        let work = task(&bench, "Меню").await;
        tokio::time::pause();
        let call = calls(&bench, Some("t-1"));
        until("asked", || asked_of(&bench, "Работать в ней?").is_some()).await;
        tokio::time::advance(Duration::from_secs(31)).await;
        let told: Value = serde_json::from_str(&call.await.unwrap().unwrap()).unwrap();
        assert_eq!((told["work"].is_null(), told["state"].as_str()), (true, Some("waits for the person")));
        assert_eq!(told["home_asks"], "Работать в ней?");
        assert!(asked_of(&bench, "Работать в ней?").is_some(), "the question stays with the person");

        let own = args(json!({ "question": "Начинаем?", "task": "t-1" }));
        let refused = bench.line.call(&agent(), "ask_yes_no", &own).await.unwrap_err();
        assert!(refused.contains("«Работать в ней?»"), "{refused}");
        assert_eq!(bench.layer.works().get(&work.id).unwrap().question.unwrap().text, "Работать в ней?");

        assert!(bench.layer.reply_work(admin(), &work.id, Reply::No).await.is_some());
        until("the question is closed", || bench.layer.works().get(&work.id).unwrap().question.is_none()).await;
        let filter = crate::course::Filter { kinds: vec!["home.asked".into()], ..Default::default() };
        let mut kept = Vec::new();
        for _ in 0..100 {
            crate::course::flush(&bench.db);
            kept = crate::course::read(&bench.db, &filter).unwrap();
            if !kept.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let data = kept[0].event.data.clone().unwrap();
        assert_eq!((data["by"].as_str(), data["answer"].as_str()), (Some("person"), Some("no")), "{data}");
        assert_eq!(kept[0].event.work.as_deref(), Some(work.id.as_str()));
    }

    /// A task stopped with the home's question open: nobody can answer it, and nothing is begun by it.
    #[tokio::test]
    async fn a_task_stopped_takes_the_question_with_it() {
        let (bench, _asks) = home(vec![(Kind::Project, pending("Работать в ней?"))]);
        let work = task(&bench, "Меню").await;
        let call = calls(&bench, Some("t-1"));
        until("asked", || asked_of(&bench, "Работать в ней?").is_some()).await;
        bench.layer.works().update(&work.id, |work| {
            work.state = WorkState::Stopped;
            work.question = None;
        });
        let told: Value = serde_json::from_str(&call.await.unwrap().unwrap()).unwrap();
        assert!(told["state"].as_str().unwrap().starts_with("not done"), "{told}");
        assert!(told["work"].is_null());
    }

    /// The agent ended its task while the person was still thinking: the question gets a card of its own.
    #[tokio::test]
    async fn a_question_whose_task_ended_stands_on_its_own() {
        let (bench, _asks) = home(vec![(Kind::Project, pending("Работать в ней?"))]);
        let work = task(&bench, "Меню").await;
        let call = calls(&bench, Some("t-1"));
        until("asked", || asked_of(&bench, "Работать в ней?").is_some()).await;
        let ends = args(json!({ "task": "t-1", "line": "Жду ответа", "state": "ready" }));
        assert_eq!(bench.line.call(&agent(), "task_step", &ends).await.as_deref(), Ok("ended"));
        until("on its own", || asked_of(&bench, "Работать в ней?").is_some_and(|other| other.id != work.id)).await;
        let own = asked_of(&bench, "Работать в ней?").unwrap();
        assert!(bench.layer.reply_work(admin(), &own.id, Reply::Yes).await.is_some());
        assert!(call.await.unwrap().unwrap().contains("home_asked"));
    }

    /// Something took the question's place in the task (a step to allow): once that is over, the question is back.
    #[tokio::test]
    async fn a_question_whose_place_was_taken_comes_back() {
        let (bench, _asks) = home(vec![(Kind::Project, pending("Работать в ней?"))]);
        let work = task(&bench, "Меню").await;
        let call = calls(&bench, Some("t-1"));
        until("asked", || asked_of(&bench, "Работать в ней?").is_some()).await;
        bench.layer.works().update(&work.id, |work| work.question = None);
        until("asked again", || asked_of(&bench, "Работать в ней?").is_some()).await;
        assert!(bench.layer.reply_work(admin(), &work.id, Reply::Yes).await.is_some());
        assert!(call.await.unwrap().unwrap().contains("home_asked"));
    }

    /// Quiet hours: nothing is said aloud, the question goes to the phone.
    #[tokio::test]
    async fn in_the_quiet_hours_the_question_goes_to_the_phone() {
        let (bench, _asks) = home(vec![(Kind::Copy, pending("Сделать свою копию?"))]);
        bench.quiet.store(true, std::sync::atomic::Ordering::Relaxed);
        let call = calls(&bench, None);
        until("asked", || asked_of(&bench, "Сделать свою копию?").is_some()).await;
        assert_eq!(*bench.sent.lock().unwrap(), ["Сделать свою копию?"]);
        let work = asked_of(&bench, "Сделать свою копию?").unwrap();
        bench.layer.reply_work(Origin { via: crate::talk::origin::Via::Text, ..admin() }, &work.id, Reply::No).await;
        assert!(call.await.unwrap().is_ok());
    }
}
