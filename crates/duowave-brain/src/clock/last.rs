//! What a timer's last run came to. A turn ends with one line (`Ended::Done`): the inbox keeps it for the log, and the
//! timer as its `last`, which the next run reads. The line is written and read here, so a person's screen tells what
//! came of the run and never shows the log's own words.

use serde::Serialize;

use super::Timer;

/// A turn's result that says its check could not be done (talk/background.rs, `nothing_to_tell` with `failed`).
pub const CHECK_FAILED: &str = "check failed: ";
const NOTHING: &str = "nothing to tell";
const WORK: &str = "work ";
/// Where the assistant's words went, the first word of their line.
const WENT: [&str; 7] = ["said", "written", "held", "quiet", "dropped", "going", "same"];

/// How a run went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RunEnd {
    /// The assistant did it itself: its words are in the chat.
    Told,
    /// It found nothing worth telling. The words, when there are any, say why.
    Nothing,
    /// An agent took it: the run is a task, with its own talk and results.
    Task,
    /// It failed or did not come: the words are a sentence for a person that says why.
    Note,
}

/// The last run of a timer as a person's screen shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastRun {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    pub how: RunEnd,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

impl LastRun {
    /// None: it has not run yet.
    pub fn of(timer: &Timer) -> Option<LastRun> {
        let last = timer.last.as_deref().map(str::trim).filter(|last| !last.is_empty())?;
        let (how, words) = read(last);
        Some(LastRun { at: timer.last_at, how, words: words.map(str::to_string) })
    }
}

/// The line of a run whose words went out; `went` is one of `WENT`.
pub fn told(went: &str, said: &str) -> String {
    debug_assert!(WENT.contains(&went), "{went}");
    format!("{went}: {said}")
}

/// The line of a run with nothing to tell.
pub fn nothing(why: Option<&str>) -> String {
    match why.map(str::trim).filter(|why| !why.is_empty()) {
        Some(why) => format!("{NOTHING}: {why}"),
        None => NOTHING.to_string(),
    }
}

/// The line of a run an agent took: its work.
pub fn work(id: &str) -> String {
    format!("{WORK}{id}")
}

fn read(last: &str) -> (RunEnd, Option<&str>) {
    if let Some(rest) = last.strip_prefix(NOTHING) {
        return (RunEnd::Nothing, rest.strip_prefix(':').map(str::trim).filter(|why| !why.is_empty()));
    }
    if last.strip_prefix(WORK).is_some_and(|id| !id.is_empty() && !id.contains(char::is_whitespace)) {
        return (RunEnd::Task, None);
    }
    match last.split_once(": ") {
        Some((went, said)) if WENT.contains(&went) => (RunEnd::Told, Some(said)),
        _ => (RunEnd::Note, Some(last)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_s_line_is_read_back_as_it_was_written() {
        for went in WENT {
            assert_eq!(read(&told(went, "Дождь: зонт пригодится.")), (RunEnd::Told, Some("Дождь: зонт пригодится.")));
        }
        assert_eq!(read(&nothing(Some("цена не изменилась"))), (RunEnd::Nothing, Some("цена не изменилась")));
        assert_eq!(read(&nothing(Some(" "))), (RunEnd::Nothing, None));
        assert_eq!(read(&nothing(None)), (RunEnd::Nothing, None));
        assert_eq!(read(&work("12")), (RunEnd::Task, None));
        for note in ["Не получилось: страница не открылась", "Пропущено: проект на паузе.", "work on it later"]
        {
            assert_eq!(read(note), (RunEnd::Note, Some(note)));
        }
    }
}
