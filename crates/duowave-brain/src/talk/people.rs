//! Several people in a project (docs/plans/projects-board.md, §10): who answers a work's question, and where the
//! question goes.
//!
//! - **Who answers a gate:** the project's leader when the leader is a person; else the one who began the work; an
//!   admin always. A work of no project, or begun with no person (a station's voice, a timer), is anyone's who may use
//!   the apps, as today.
//! - **Where it goes:** the outbox's items that carry the question name that person (`person`), so their wishes and
//!   their chat decide, not the home's.
//!
//! - **Who sees a work** in the clients' feed (the stage's hand check of 11.12, finding 9): who may answer it, and an
//!   admin. A work that is anyone's is theirs who may use the apps; a project's work is its leader's or its starter's
//!   alone. The feed serves each person those works, with their answers, and their taps reach only those.
//!
//! One check for every door that answers: the panel's `work_do`, the client cards' taps.

use super::threads::{Thread, ThreadKind};
use super::works::Work;
use super::TalkLayer;
use crate::core::identity::permissions::{use_of, SETTINGS_EDIT};
use crate::core::identity::{can, Principal};
use crate::skills::capabilities::CapabilityName;

/// Who answers a work's question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answerer {
    /// Anyone who may use the apps: a work of no project, or begun by nobody the home knows.
    Anyone,
    /// The project's leader, a person: their id.
    Leader(String),
    /// The one who began the work: their name or id as the origin keeps it.
    Starter(String),
}

impl Answerer {
    /// The person the outbox sends the question to, by id; none for `Anyone`.
    pub fn person(&self) -> Option<&str> {
        match self {
            Answerer::Anyone => None,
            Answerer::Leader(id) | Answerer::Starter(id) => Some(id),
        }
    }
}

/// Who answers a work of this project (§10), its thread read already.
pub fn answerer_in(thread: Option<&Thread>, work: &Work) -> Answerer {
    let Some(thread) = thread.filter(|thread| thread.kind == ThreadKind::Project) else { return Answerer::Anyone };
    if let Some(person) = thread.leader.as_deref().and_then(|leader| leader.strip_prefix("person:")) {
        return Answerer::Leader(person.to_string());
    }
    match work.origin.who.as_deref().filter(|who| !who.is_empty()) {
        Some(who) => Answerer::Starter(who.to_string()),
        None => Answerer::Anyone,
    }
}

/// Whether this person may answer: an admin always, else as `answerer` says.
pub fn may_answer_as(answerer: &Answerer, principal: Option<&Principal>) -> bool {
    if can(principal, SETTINGS_EDIT) {
        return true;
    }
    match answerer {
        Answerer::Anyone => true,
        Answerer::Leader(id) => principal.is_some_and(|principal| super::chat::owner_of(principal) == *id),
        Answerer::Starter(who) => principal.is_some_and(|principal| principal.name == *who || principal.id == *who),
    }
}

/// Whether this person has a claim on a work: they may answer it, and a work that is anyone's needs the right to use
/// the apps. The clients' feed shows a person only the works they claim.
pub fn claims_as(answerer: &Answerer, principal: Option<&Principal>) -> bool {
    match answerer {
        Answerer::Anyone => can(principal, SETTINGS_EDIT) || can(principal, &use_of(CapabilityName::Plugins)),
        Answerer::Leader(_) | Answerer::Starter(_) => may_answer_as(answerer, principal),
    }
}

/// A person's name by their id: an active one of the home.
fn person_name(chat: &super::chat::Chat, id: &str) -> Option<String> {
    use rusqlite::OptionalExtension;
    chat.db()
        .with(|c| {
            c.query_row("SELECT name FROM users WHERE id = ?1 AND status = 'active'", [id], |row| row.get(0)).optional()
        })
        .ok()
        .flatten()
}

/// A person's id by the name or the id an origin keeps: an active one of the home; none when two have the name.
fn person_id(chat: &super::chat::Chat, who: &str) -> Option<String> {
    let found: Vec<String> = chat
        .db()
        .with(|c| {
            let mut found =
                c.prepare("SELECT id FROM users WHERE (name = ?1 OR id = ?1) AND status = 'active' LIMIT 2")?;
            let ids = found.query_map([who], |row| row.get(0))?.collect();
            ids
        })
        .ok()?;
    match <[String; 1]>::try_from(found) {
        Ok([id]) => Some(id),
        Err(_) => None,
    }
}

impl TalkLayer {
    /// The person who asked for a work, by their id. None: the household's voice, or nobody the home knows.
    pub fn asked_by(&self, work: &Work) -> Option<String> {
        let who = work.origin.who.as_deref().filter(|who| !who.is_empty())?;
        person_id(&*self.chat()?, who)
    }

    /// The project a work belongs to, read from the chat's store.
    fn project_thread(&self, work: &Work) -> Option<Thread> {
        let id = work.origin.thread.as_deref()?;
        let chat = self.chat()?;
        super::threads::thread(chat.db(), id).ok().flatten().filter(|thread| thread.kind == ThreadKind::Project)
    }

    /// Who answers this work's question (§10).
    pub fn answerer(&self, work: &Work) -> Answerer {
        answerer_in(self.project_thread(work).as_ref(), work)
    }

    /// Whether this person may answer the work's question («Подробнее» is anyone's): the words why not, in the
    /// person's terms, else nothing.
    pub fn may_answer(&self, principal: Option<&Principal>, work: &Work) -> Result<(), String> {
        let answerer = self.answerer(work);
        if may_answer_as(&answerer, principal) {
            return Ok(());
        }
        Err(match &answerer {
            Answerer::Leader(id) => {
                let name = self.chat().and_then(|chat| person_name(&chat, id)).unwrap_or_else(|| id.clone());
                crate::tr!(works::name_or_admin, name = name)
            }
            _ => crate::tr!(works::only_who_began),
        })
    }

    /// Whether this person has a claim on the work (`claims_as`): the clients' feed shows it to them, and their taps
    /// reach it.
    pub fn claims(&self, principal: Option<&Principal>, work: &Work) -> bool {
        // An admin's claim needs no project read.
        can(principal, SETTINGS_EDIT) || claims_as(&self.answerer(work), principal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::Role;

    fn person(id: &str, name: &str, role: Role) -> Principal {
        crate::core::identity::principal::user_principal(id, name, role, None)
    }

    #[test]
    fn the_leader_answers_else_who_began_it_and_an_admin_always() {
        let lena = person("u-lena", "Лена", Role::Member);
        let oleg = person("u-oleg", "Олег", Role::Member);
        let admin = person("u-admin", "Аня", Role::Admin);
        let led = Answerer::Leader("u-lena".into());
        assert!(may_answer_as(&led, Some(&lena)) && may_answer_as(&led, Some(&admin)));
        assert!(!may_answer_as(&led, Some(&oleg)), "the leader answers, not who began it");
        let began = Answerer::Starter("Олег".into());
        assert!(may_answer_as(&began, Some(&oleg)) && !may_answer_as(&began, Some(&lena)));
        assert!(may_answer_as(&Answerer::Anyone, None));
        assert_eq!(led.person(), Some("u-lena"));
    }

    /// A claim on a work is the right to answer it; a work that is anyone's needs the right to use the apps too.
    #[test]
    fn a_claim_is_the_right_to_answer_and_anyones_work_is_for_who_uses_the_apps() {
        let lena = person("u-lena", "Лена", Role::Member);
        let guest = person("u-gost", "Гость", Role::Guest);
        let admin = person("u-admin", "Аня", Role::Admin);
        let led = Answerer::Leader("u-lena".into());
        assert!(claims_as(&led, Some(&lena)) && claims_as(&led, Some(&admin)) && !claims_as(&led, Some(&guest)));
        assert!(claims_as(&Answerer::Anyone, Some(&lena)), "a member uses the apps");
        assert!(!claims_as(&Answerer::Anyone, Some(&guest)), "a guest does not");
        assert!(!claims_as(&Answerer::Anyone, None), "nobody signed in");
        assert!(claims_as(&Answerer::Starter("Гость".into()), Some(&guest)), "who began it, whatever their role");
    }
}
