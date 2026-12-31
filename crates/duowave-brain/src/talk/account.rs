//! A work held by the home's account at DuoWave (docs/plans/cloud-subscription.md, stage 3): the budget of the tasks
//! is used up, or the plan is over or lacks what the work needs. The work does not end. It asks what to do, in its
//! chat, on its card and aloud: buy tokens (a page of the cabinet), go on with the person's own key, or wait. Once
//! the account lets it, by an answer or by a date, it goes on in the same session.
//!
//! What holds a use and what a person's answer changes is Thinking's (`AccountDesk`); the layer asks and answers.

use std::sync::{Arc, Weak};

use super::asked::Kind;
use super::layer::{AgentReach, TalkLayer};
use super::pack;
use super::ready::Answer;
use super::systems::SYSTEM_EXECUTOR;
use super::works::{Offer, Question, Work};
use super::Origin;
use crate::core::account::{Choice, HoldWhy, Use};
use crate::dialog::brain::AccountAsk;
use crate::utils::time::now_ms;

/// How long the question stands aloud. It stays on the work after that: silence waits.
const ASK_FOR_MS: u64 = 60_000;

/// The home's account at DuoWave as a held work needs it.
pub trait AccountDesk: Send + Sync {
    /// What holds a use, with what the person can answer. None: nothing holds it.
    fn asks(&self, usage: Use) -> Option<AccountAsk>;
    /// The person's answer. The words it is said with (whose key pays from now on), or why it is not taken. `who`:
    /// the person's id, when known.
    fn choose(&self, usage: Use, choice: Choice, who: Option<&str>) -> Result<String, String>;
}

/// The use a question of the account is about: its offers carry it.
pub fn use_of(question: &Question) -> Use {
    question.offers.iter().find_map(|offer| Use::parse(&offer.id)).unwrap_or(Use::Agent)
}

/// What the question offers, in the order of its words: the cabinet's page, the person's own key, waiting. With no
/// key of their own the offer leads to where one is chosen.
fn offers_of(usage: Use, ask: &AccountAsk) -> Vec<Offer> {
    let offer = |kind: &str, title: String| Offer { kind: kind.into(), id: usage.as_str().into(), title };
    let mut offers = Vec::new();
    if let Some(page) = ask.page {
        let title = match ask.why {
            HoldWhy::Budget => crate::tr!(works::buy_tokens),
            HoldWhy::Absent => crate::tr!(works::see_plans),
            HoldWhy::Ended | HoldWhy::Revoked => crate::tr!(works::renew_plan),
        };
        offers.push(offer(page, title));
    }
    if usage == Use::Agent {
        offers.push(offer(if ask.own.is_some() { "own" } else { "key" }, crate::tr!(works::on_own_key)));
    }
    if ask.waits {
        offers.push(offer("wait", crate::tr!(works::wait)));
    }
    offers
}

impl TalkLayer {
    /// The home's account at DuoWave, for the works it holds.
    pub fn set_account(&self, desk: &Arc<dyn AccountDesk>) {
        let _ = self.account.set(Arc::downgrade(desk));
    }

    fn account_desk(&self) -> Option<Arc<dyn AccountDesk>> {
        self.account.get().and_then(Weak::upgrade)
    }

    /// The account holds a system's work: the work asks what to do. A work asks each time it is held, whatever was
    /// answered on another one: a person who chose to wait yesterday may buy tokens today.
    pub(super) fn account_waits(&self, target: &str, usage: Use) {
        let Some(work) = self.works.of_target(SYSTEM_EXECUTOR, target).filter(Work::going) else { return };
        let Some(ask) = self.account_desk().and_then(|desk| desk.asks(usage)) else { return };
        let offers = offers_of(usage, &ask);
        let changed = self.works.update(&work.id, |work| {
            let mut question = Question::new(ask.question.clone(), now_ms() + ASK_FOR_MS, Kind::Account);
            question.offers = offers.clone();
            super::gates::hold(&mut question, work.plan.as_ref(), super::gates::LIMIT, None);
            work.question = Some(question);
        });
        if let Some(work) = changed {
            self.told(&work, "asks");
        }
    }

    /// The account lets the work go on: its question goes.
    pub(super) fn account_goes(&self, target: &str) {
        let Some(work) = self.works.of_target(SYSTEM_EXECUTOR, target).filter(Work::going) else { return };
        if work.question.as_ref().and_then(|question| question.kind) != Some(Kind::Account) {
            return;
        }
        if let Some(work) = self.works.update(&work.id, |work| work.question = None) {
            self.told(&work, "working");
        }
    }

    /// Why this origin may not answer so. Whose money pays is a permission: the home's admin, or the household where
    /// the admin lets it allow things by voice. Waiting and stopping reach as far as a task by voice does.
    pub(super) fn account_refused(&self, origin: &Origin, answer: &Answer) -> Option<String> {
        let words = &pack::of(self.lang_of_origin(origin)).work.system;
        let reach = match answer {
            Answer::OwnKey => AgentReach::Permission,
            _ => AgentReach::NoFolder,
        };
        self.agent_refused(origin, reach, words.admin_only)
    }

    /// The person's own key, or waiting, to a held work's question. The words said; an answer not taken says why, and
    /// the question stays.
    pub(super) fn account_answer(&self, origin: &Origin, id: &str, choice: Choice) -> String {
        let what = || pack::of(self.lang_of_origin(origin)).work.say.what.to_string();
        let Some(question) = self.works.get(id).filter(Work::going).and_then(|work| work.question) else {
            return what();
        };
        let Some(desk) = self.account_desk() else { return what() };
        let usage = use_of(&question);
        // The budget may be back already: then the work goes on by itself, and there is nothing to answer.
        let plan = desk.asks(usage).is_some_and(|ask| ask.why != HoldWhy::Budget);
        let said = match desk.choose(usage, choice, origin.who.as_deref()) {
            Ok(said) => said,
            Err(why) => return why,
        };
        if let Some(work) = self.works.update(id, |work| work.question = None) {
            self.told(&work, "answered");
        }
        match choice {
            Choice::Own => format!("{said} {}", crate::tr!(services::going_on_now)),
            Choice::Wait if plan => crate::tr!(works::waits_for_plan),
            Choice::Wait => crate::tr!(works::waits_for_budget),
        }
    }

    /// «Докупи» said to the question: a page of the cabinet opens on a screen, so the home says where. The question
    /// stays, and the work goes on by itself once the tokens came.
    pub(super) fn account_buy(&self, id: &str) -> String {
        let question = self.works.get(id).and_then(|work| work.question);
        let buys = question.is_some_and(|question| question.offers.iter().any(|offer| offer.kind == "topup"));
        if buys {
            crate::tr!(works::buy_on_screen)
        } else {
            crate::tr!(works::plans_on_screen)
        }
    }

    /// Why a run of the home's own (a widget at the Workshop) failed, when DuoWave's budget is why: the budget's
    /// words, for the end of a sentence. `error`: the model's error, as the run kept it.
    pub(super) fn account_why(&self, error: &str) -> Option<String> {
        if !error.contains("DuoWave") {
            return None;
        }
        let ask = self.account_desk()?.asks(Use::Agent)?;
        Some(ask.words.trim_end_matches('.').to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;
    use crate::core::events::EventBus;
    use crate::core::identity::Role;
    use crate::talk::origin::Activator;
    use crate::talk::system::stand_in::StandIn;
    use crate::talk::system::{Can, SystemEvent, SystemState};
    use crate::talk::systems::{SystemExecutor, Systems};

    /// An account that holds the tasks until it is let go, and what it was answered.
    struct Desk {
        ask: Mutex<Option<AccountAsk>>,
        chosen: Mutex<Vec<(Use, Choice, Option<String>)>>,
    }

    impl AccountDesk for Desk {
        fn asks(&self, usage: Use) -> Option<AccountAsk> {
            self.ask.lock().unwrap().clone().filter(|_| usage == Use::Agent)
        }

        fn choose(&self, usage: Use, choice: Choice, who: Option<&str>) -> Result<String, String> {
            let own = self.ask.lock().unwrap().as_ref().and_then(|ask| ask.own.clone());
            if choice == Choice::Own && own.is_none() {
                return Err("Своего ключа нет.".into());
            }
            self.chosen.lock().unwrap().push((usage, choice, who.map(str::to_string)));
            Ok(own.filter(|_| choice == Choice::Own).map(|key| format!("Платит ключ {key}.")).unwrap_or_default())
        }
    }

    fn ask(own: Option<&str>) -> AccountAsk {
        AccountAsk {
            words: "Бюджет задач закончился.".into(),
            question: "Бюджет задач закончился. Что делать?".into(),
            why: HoldWhy::Budget,
            page: Some("topup"),
            own: own.map(str::to_string),
            waits: true,
            until: None,
        }
    }

    fn admin() -> Origin {
        let mut origin = Origin::computer(Activator::Text);
        origin.role = Some(Role::Admin);
        origin.who = Some("u1".into());
        origin
    }

    struct Stand {
        layer: Arc<TalkLayer>,
        executor: Arc<SystemExecutor>,
        desk: Arc<Desk>,
        /// The layer holds the account weakly, as the gateway's own.
        _account: Arc<dyn AccountDesk>,
        work: String,
        inside: String,
    }

    impl Stand {
        /// An agent's task that the account holds.
        async fn held(own: Option<&str>) -> Stand {
            let layer = TalkLayer::new(None, EventBus::new());
            let systems = Systems::new();
            let can = Can { start: true, list: true, anywhere: true, tell_after: true, result: true, ..Can::default() };
            systems.add(Arc::new(StandIn::new("гермес", can)));
            let executor = SystemExecutor::new(&layer, &systems, false);
            let desk = Arc::new(Desk { ask: Mutex::new(Some(ask(own))), chosen: Mutex::default() });
            let account: Arc<dyn AccountDesk> = desk.clone();
            layer.set_account(&account);
            layer.start_anywhere(admin(), "гермес", "найди три рецепта ужина").unwrap();
            let mut found = None;
            for _ in 0..250 {
                found = layer.works().all(None, None).into_iter().find_map(|work| {
                    let target = work.target.clone().filter(|target| !target.contains('~'))?;
                    Some((work.id, target.split_once('/')?.1.to_string()))
                });
                if found.is_some() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            let (work, inside) = found.expect("the agent's work");
            let stand = Stand { layer, executor, desk, _account: account, work, inside };
            stand.limit();
            stand
        }

        fn limit(&self) {
            let event = SystemEvent::Limit { work: self.inside.clone(), until: None, account: Some(Use::Agent) };
            self.executor.heard("гермес", event);
        }

        fn question(&self) -> Option<Question> {
            self.layer.works().get(&self.work).and_then(|work| work.question)
        }

        async fn answer(&self, origin: Origin, answer: Answer) -> String {
            self.layer.answer(origin, &self.work, Kind::Account, false, answer).await
        }
    }

    /// The question of a held task: its words, what it offers in their order, and it stays until the task goes on.
    #[tokio::test]
    async fn a_held_task_asks_and_its_question_goes_when_it_goes_on() {
        let stand = Stand::held(Some("OpenRouter")).await;
        let question = stand.question().expect("the task asks");
        assert_eq!(question.kind, Some(Kind::Account));
        assert_eq!(question.text, "Бюджет задач закончился. Что делать?");
        let kinds: Vec<&str> = question.offers.iter().map(|offer| offer.kind.as_str()).collect();
        assert_eq!(kinds, ["topup", "own", "wait"]);
        assert_eq!(use_of(&question), Use::Agent);
        assert!(stand.layer.works().get(&stand.work).is_some_and(|work| work.going()), "the task did not end");
        // «Докупить» said aloud opens nothing: it says where, and the question stays.
        let said = stand.answer(admin(), Answer::Buy).await;
        assert_eq!(said, crate::tr!(works::buy_on_screen));
        assert!(stand.question().is_some());
        // The tokens came.
        let going = SystemEvent::State { work: stand.inside.clone(), state: SystemState::Working, line: None };
        stand.executor.heard("гермес", going);
        assert!(stand.question().is_none());
    }

    /// The three answers: the person's own key by an admin only, waiting, and a key that is not there.
    #[tokio::test]
    async fn an_answer_reaches_the_account_and_whose_money_pays_is_the_admins_word() {
        let stand = Stand::held(Some("OpenRouter")).await;
        let mut guest = admin();
        guest.role = Some(Role::Member);
        stand.answer(guest, Answer::OwnKey).await;
        assert!(stand.desk.chosen.lock().unwrap().is_empty(), "not theirs to say");
        assert!(stand.question().is_some());
        let said = stand.answer(admin(), Answer::OwnKey).await;
        assert!(said.starts_with("Платит ключ OpenRouter."), "{said}");
        assert_eq!(*stand.desk.chosen.lock().unwrap(), [(Use::Agent, Choice::Own, Some("u1".to_string()))]);
        assert!(stand.question().is_none());

        // Held again: a new question. Waiting is said back, and the task stays.
        stand.limit();
        assert!(stand.question().is_some());
        assert_eq!(stand.answer(admin(), Answer::Wait).await, crate::tr!(works::waits_for_budget));
        assert!(stand.question().is_none());
        assert!(stand.layer.works().get(&stand.work).is_some_and(|work| work.going()));

        // No key of their own: the offer leads to where one is chosen, and by voice the home says so.
        let stand = Stand::held(None).await;
        let question = stand.question().unwrap();
        assert!(question.offers.iter().any(|offer| offer.kind == "key"));
        assert_eq!(stand.answer(admin(), Answer::OwnKey).await, "Своего ключа нет.");
        assert!(stand.question().is_some(), "the question stays");
    }
}
