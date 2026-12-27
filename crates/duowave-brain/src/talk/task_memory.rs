//! What a task's doer is told of what was said before (docs/plans/task-threads.md, section 4, «The agent of a task»).
//!
//! A task's lines are its memory: there is no second store. Whoever takes its next run, after a restart, a month or
//! another agent, reads the same lines the person sees. Made by code, never by a model, in three parts
//! (`system::Memory`), each for the doer that lacks it:
//!
//! - `before`: the talk the task was asked for in, as its short memory stands at that moment. It says what the
//!   person's words point at («сделай об этом страницу»). What that talk has forgotten does not go.
//! - `talk`: the task's whole talk with its last run whole, for a doer that holds nothing of it.
//! - `since`: what came to the task after the run the doer goes on from: questions DuoWave's own model answered, a run
//!   another agent made. It holds its own run, and never heard of these.
//!
//! The frames are English, as everything a model is told; the words stand as they were said.

use super::attach::ChatFile;
use super::chat::Chat;
use super::handover::SaidWith;
use super::layer::TalkLayer;
use super::origin::Origin;
use super::pack;
use super::system::Memory;
use super::threads::{self, Message, Who};
use super::works::Work;
use crate::dialog::llm::LlmMessage;
use crate::dialog::{estimate_tokens, TalkKey, TalkOf};

/// The words before a task, at most, in tokens.
const BEFORE_TOKENS: u32 = 1_000;
/// The words said in the task since a run, at most, in tokens.
const SINCE_TOKENS: u32 = 2_000;
/// The task's last run whole, at most, in characters.
const RUN_CHARS: usize = 8_000;
/// The lines read back for `since`, at most.
const SINCE_LINES: usize = 60;
/// The lines of the chat read back before a phrase said earlier, at most.
const BEFORE_LINES: usize = 16;
/// Lines with a longer silence between them are of another talk.
const SILENCE_MS: u64 = 30 * 60_000;
/// Who answers in the chat, as the doer reads it: DuoWave's own quick model.
const FACE: &str = "DuoWave";
const PERSON: &str = "Person";

impl TalkLayer {
    /// What was said in the talk a task is asked for in, just before it.
    pub(super) fn said_before(&self, origin: &Origin) -> Option<String> {
        let memory = self.short_memory()?;
        let turns = memory.so_far(&TalkKey::new(self.talk_of(origin)).on(&origin.device));
        last_words(&spoken(&turns), BEFORE_TOKENS)
    }

    /// What a work's doer is told of its task. `after`: the run it goes on from and holds the talk of, if any; the work
    /// itself when it was held and goes on.
    pub(super) fn memory_of(&self, work: &Work, after: Option<&Work>) -> Memory {
        let mut runs = self.works().in_task(&work.task);
        runs.retain(|run| run.id != work.id || after.is_some_and(|after| after.id == work.id));
        // Nothing before it: a task that begins now.
        let Some(last) = runs.last() else { return Memory::default() };
        let since = after.and_then(|run| self.came_since(work, run, last));
        let mut parts = Vec::new();
        if let Some(memory) = self.short_memory() {
            let turns = memory.so_far(&TalkKey::new(TalkOf::Task(work.task.clone())));
            let spoken = spoken(&turns);
            if !spoken.is_empty() {
                parts.push(format!("What was said in it, the oldest first:\n{}", spoken.join("\n")));
            }
        }
        parts.push(format!("Its last run whole: {}", self.run_whole(last)));
        let talk = format!(
            "[This task began earlier, and DuoWave kept it: you may not be the one who worked on it before.]\n{}",
            parts.join("\n\n")
        );
        Memory { before: None, talk: Some(talk), since }
    }

    fn run_whole(&self, run: &Work) -> String {
        let label = pack::of(self.lang_of_work(run)).work.label;
        super::recent::whole(run, label, RUN_CHARS)
    }

    /// What came to the task after `run`: the questions asked there and the answers DuoWave's own model gave them, and
    /// the newest run another agent made.
    fn came_since(&self, work: &Work, run: &Work, last: &Work) -> Option<String> {
        let mut parts = Vec::new();
        if last.id != run.id {
            parts.push(format!(
                "[Another agent worked on this task after your last answer. Its run whole: {}]",
                self.run_whole(last)
            ));
        }
        let lines = self.chat().and_then(|chat| chat.lines_of_task(&work.task, None, SINCE_LINES).ok());
        let mut lines = lines.unwrap_or_default();
        lines.sort_by_key(|line| (line.at, line.id));
        let answered = quick_answers(&lines, run.ended_at.unwrap_or(run.updated_at));
        if let Some(words) = last_words(&answered, SINCE_TOKENS) {
            parts.push(format!(
                "[Said in this task after your last answer. DuoWave's quick model answered; take it into account, and \
                 correct it where it is wrong.]\n{words}"
            ));
        }
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    }
}

impl Chat {
    /// What a phrase of the chat was said with, for a task made of it later (`TalkLayer::task_of_line`,
    /// `give_answered`): its own files, and the talk up to it with the quick answer it got.
    pub(super) fn said_with(&self, asked: &Message) -> SaidWith {
        let answer = asked.request.as_deref().and_then(|request| threads::answer_of(self.db(), request).ok()?);
        let last = answer.map_or(asked.id, |(answer, _)| answer.id.max(asked.id));
        let lines = self.lines(std::slice::from_ref(&asked.thread), Some(last + 1), BEFORE_LINES).unwrap_or_default();
        SaidWith { files: self.files_with(asked), before: last_words(&exchanges(one_talk(&lines)), BEFORE_TOKENS) }
    }

    /// The files a phrase carries, where they lie on the disk now.
    fn files_with(&self, asked: &Message) -> Vec<ChatFile> {
        let Some(files) = self.files() else { return Vec::new() };
        let named = asked.card.as_ref().map(super::attach::addresses_of).unwrap_or_default();
        named
            .into_iter()
            .filter_map(|(name, address)| {
                let (path, place) = (files.file_at(&address)?, address.clone());
                Some(ChatFile { path, name, place, address, at: asked.at, open: false })
            })
            .collect()
    }
}

/// The end of the lines that is one talk: no silence longer than `SILENCE_MS` inside it. The oldest first.
fn one_talk(lines: &[Message]) -> &[Message] {
    let apart = |pair: &[Message]| pair[1].at.saturating_sub(pair[0].at) > SILENCE_MS;
    let from = lines.windows(2).rposition(apart).map_or(0, |at| at + 1);
    &lines[from..]
}

/// The chat's lines as text, an exchange each: who said what.
fn exchanges(lines: &[Message]) -> Vec<String> {
    let mut said: Vec<String> = Vec::new();
    for line in lines.iter().filter(|line| line.who != Who::System && !line.text.trim().is_empty()) {
        let by = if line.who == Who::Person { PERSON } else { FACE };
        let words = format!("{by}: {}", line.text.trim());
        match said.last_mut().filter(|_| line.who != Who::Person) {
            Some(asked) => {
                asked.push('\n');
                asked.push_str(&words);
            }
            None => said.push(words),
        }
    }
    said
}

/// The pairs of the talk that DuoWave's own model answered after `from`: a phrase and its answer share a request, and
/// the answer began no work.
fn quick_answers(lines: &[Message], from: u64) -> Vec<String> {
    let asked =
        |request: &str| lines.iter().find(|line| line.who == Who::Person && line.request.as_deref() == Some(request));
    lines
        .iter()
        .filter(|line| line.who == Who::Character && line.card.is_none() && !line.text.trim().is_empty())
        .filter_map(|line| Some((line, asked(line.request.as_deref()?)?)))
        .filter(|(_, asked)| asked.at > from && !asked.text.trim().is_empty())
        .map(|(answer, asked)| format!("{PERSON}: {}\n{FACE}: {}", asked.text.trim(), answer.text.trim()))
        .collect()
}

/// A talk as text, an exchange each: who said what.
fn spoken(turns: &[LlmMessage]) -> Vec<String> {
    let mut said: Vec<String> = Vec::new();
    for turn in turns {
        match turn {
            LlmMessage::User(text) | LlmMessage::UserPictures { text, .. } if !text.trim().is_empty() => {
                said.push(format!("{PERSON}: {}", text.trim()));
            }
            LlmMessage::Assistant(turn) if !turn.content.trim().is_empty() => {
                let answer = format!("{FACE}: {}", turn.content.trim());
                match said.last_mut() {
                    Some(asked) => {
                        asked.push('\n');
                        asked.push_str(&answer);
                    }
                    None => said.push(answer),
                }
            }
            _ => {}
        }
    }
    said
}

/// The last exchanges that fit, the oldest first; the last one always, cut from its beginning when it alone is longer.
fn last_words(exchanges: &[String], tokens: u32) -> Option<String> {
    let last = exchanges.last()?;
    if estimate_tokens(last) > tokens {
        let chars: Vec<char> = last.chars().collect();
        let mut from = 0;
        while from < chars.len() {
            from += (chars.len() / 20).max(1);
            let kept: String = chars[from.min(chars.len())..].iter().collect();
            if estimate_tokens(&kept) < tokens {
                return Some(format!("…{kept}")).filter(|kept| kept.chars().count() > 1);
            }
        }
        return None;
    }
    let mut left = tokens;
    let mut from = exchanges.len();
    for (at, exchange) in exchanges.iter().enumerate().rev() {
        let size = estimate_tokens(exchange);
        if size > left {
            break;
        }
        left -= size;
        from = at;
    }
    Some(exchanges[from..].join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialog::llm::AssistantTurn;

    fn answer(text: &str) -> LlmMessage {
        LlmMessage::Assistant(AssistantTurn { content: text.into(), ..AssistantTurn::default() })
    }

    #[test]
    fn a_talk_is_read_as_who_said_what() {
        let turns = [
            LlmMessage::User("сколько стоит музей".into()),
            answer("Пять евро."),
            LlmMessage::User("а трамвай".into()),
        ];
        let said = spoken(&turns);
        assert_eq!(said, ["Person: сколько стоит музей\nDuoWave: Пять евро.", "Person: а трамвай"]);
        assert_eq!(last_words(&said, 1_000).unwrap(), said.join("\n"));
    }

    #[test]
    fn only_the_last_words_that_fit_are_told() {
        let said: Vec<String> = (0..50).map(|n| format!("Person: вопрос номер {n}\nDuoWave: ответ")).collect();
        let kept = last_words(&said, 60).unwrap();
        assert!(kept.contains("номер 49") && !kept.contains("номер 10"), "{kept}");
        assert!(estimate_tokens(&kept) <= 70, "{}", estimate_tokens(&kept));
        // One exchange longer than the room keeps its end: the newest words.
        let long = vec![format!("Person: {}конец", "слово ".repeat(2_000))];
        let kept = last_words(&long, 100).unwrap();
        assert!(kept.starts_with('…') && kept.ends_with("конец") && estimate_tokens(&kept) <= 110, "{}", kept.len());
        assert_eq!(last_words(&[], 100), None);
    }

    #[test]
    fn a_quick_answer_after_a_run_is_told_and_what_began_a_work_is_not() {
        let line = |id: i64, at: u64, who: Who, text: &str, request: &str, card: Option<serde_json::Value>| Message {
            id,
            thread: "t-1".into(),
            at,
            who,
            text: text.into(),
            card,
            channel: None,
            device: None,
            said_by: None,
            request: Some(request.into()),
            episode_id: None,
            meta: None,
            task: Some("1".into()),
            side: true,
            about: None,
            marks: None,
        };
        let lines = [
            line(1, 10, Who::Person, "сделай страницу", "r1", None),
            line(2, 11, Who::Character, "Передаю агенту.", "r1", Some(serde_json::json!({ "kind": "work" }))),
            line(3, 20, Who::Person, "а сколько там разделов", "r2", None),
            line(4, 21, Who::Character, "Четыре.", "r2", None),
            line(5, 30, Who::Person, "заголовок крупнее", "r3", None),
            line(6, 31, Who::Character, "Передаю агенту.", "r3", Some(serde_json::json!({ "kind": "work" }))),
        ];
        assert_eq!(quick_answers(&lines, 15), ["Person: а сколько там разделов\nDuoWave: Четыре."]);
        assert!(quick_answers(&lines, 25).is_empty(), "said before the run ended: it is in its own talk");
    }
}
