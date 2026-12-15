//! The works a hub began here (docs/plans/self-host.md, stage 2, 2.2): they run in this computer's folders, but their
//! face is the hub's. So what such a work tells goes into a numbered log of the work instead of to this gateway's
//! listeners — `<data>/works/<id>/link.jsonl`, one line `{n, at, event}` per event, numbered from 1 and kept over a
//! restart. The hub reads the log after the last number it has (home_server/works.rs); the course events of the
//! work's steps go there too, and the hub writes them into its own course. This gateway writes neither deals nor
//! course events for such a work.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

pub use crate::helpers::remote_works::{LinkEvent, Numbered, Word};
use crate::router::budgets::Spending;
use crate::utils::time::now_ms;

/// The log's file name in the work's folder.
const FILE: &str = "link.jsonl";
/// A page of the log is at most this many bytes, whatever the number of its events.
const PAGE_BYTES: usize = 4 * 1024 * 1024;

/// Whose work it is: the hub that began it (its link client, or its key at home) and what its door said last, with
/// the words that make the agent go on after a cut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubMark {
    pub hub: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<Word>,
    #[serde(default)]
    pub resume: String,
}

/// The numbered logs of the hub's works.
pub struct HubLogs {
    dir: PathBuf,
    /// Per work: where each of its lines begins, line `n` at `[n - 1]`; read from the file at the first touch.
    lines: Mutex<HashMap<String, Vec<u64>>>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Where each whole line of the file begins. A line the file ends in the middle of (a stop while it was written) is
/// cut away, so the next one begins on its own line.
fn read_lines(path: &Path) -> Vec<u64> {
    let Ok(file) = File::open(path) else { return Vec::new() };
    let mut reader = BufReader::new(file);
    let (mut starts, mut at, mut line) = (Vec::new(), 0u64, Vec::new());
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(read) if line.ends_with(b"\n") => {
                starts.push(at);
                at += read as u64;
            }
            Ok(_) => {
                if let Ok(file) = OpenOptions::new().write(true).open(path) {
                    let _ = file.set_len(at);
                }
                break;
            }
        }
    }
    starts
}

impl HubLogs {
    /// The logs under `<data>/works`.
    pub fn new(dir: PathBuf) -> HubLogs {
        HubLogs { dir, lines: Mutex::new(HashMap::new()) }
    }

    fn path(&self, work: &str) -> PathBuf {
        super::runs::folder_of(&self.dir, work).join(FILE)
    }

    /// An event of the work, numbered after the last: its number (0 — not written).
    pub fn add(&self, work: &str, event: LinkEvent) -> u64 {
        let path = self.path(work);
        let mut all = locked(&self.lines);
        let lines = all.entry(work.to_string()).or_insert_with(|| read_lines(&path));
        let n = lines.len() as u64 + 1;
        let line = match serde_json::to_string(&Numbered { n, at: now_ms(), event }) {
            Ok(line) => line,
            Err(error) => {
                tracing::warn!(target: "works", "an event of the hub's work {work} not written: {error}");
                return 0;
            }
        };
        let written = (|| -> std::io::Result<u64> {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
            let start = file.seek(SeekFrom::End(0))?;
            file.write_all(format!("{line}\n").as_bytes())?;
            Ok(start)
        })();
        match written {
            Ok(start) => {
                lines.push(start);
                n
            }
            Err(error) => {
                tracing::warn!(target: "works", "an event of the hub's work {work} not written: {error}");
                0
            }
        }
    }

    /// The last number of the work's log (0 — none yet).
    pub fn last(&self, work: &str) -> u64 {
        let path = self.path(work);
        let mut all = locked(&self.lines);
        all.entry(work.to_string()).or_insert_with(|| read_lines(&path)).len() as u64
    }

    /// The events after the number `after`, at most `max`; the last number; whether more are left.
    pub fn since(&self, work: &str, after: u64, max: usize) -> (Vec<Numbered>, u64, bool) {
        let path = self.path(work);
        let start = {
            let mut all = locked(&self.lines);
            let lines = all.entry(work.to_string()).or_insert_with(|| read_lines(&path));
            let last = lines.len() as u64;
            match lines.get(after as usize) {
                Some(start) => (*start, last),
                None => return (Vec::new(), last, false),
            }
        };
        let (start, last) = start;
        let mut events = Vec::new();
        let Ok(mut file) = File::open(&path) else { return (events, last, false) };
        if file.seek(SeekFrom::Start(start)).is_err() {
            return (events, last, false);
        }
        let mut reader = BufReader::new(file);
        let (mut line, mut bytes) = (String::new(), 0usize);
        while events.len() < max && bytes < PAGE_BYTES {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(read) if line.ends_with('\n') => {
                    bytes += read;
                    match serde_json::from_str::<Numbered>(line.trim_end()) {
                        Ok(numbered) if numbered.n > after => events.push(numbered),
                        Ok(_) => {}
                        Err(error) => {
                            tracing::warn!(target: "works", "a line of the hub's work {work} not read: {error}")
                        }
                    }
                }
                Ok(_) => break,
            }
        }
        let seen = events.last().map_or(after, |numbered| numbered.n);
        (events, last, seen < last)
    }

    /// What the work's runs after `upto` spent, by the log: the hub's deals do not have them yet.
    pub fn spent_after(&self, work: &str, upto: u32) -> Spending {
        let mut spending = Spending::default();
        let mut after = 0;
        loop {
            let (events, _, more) = self.since(work, after, 1000);
            for numbered in &events {
                if let LinkEvent::Ran { run, spent } = &numbered.event {
                    if *run > upto {
                        spent.add_to(&mut spending);
                    }
                }
            }
            after = events.last().map_or(after, |numbered| numbered.n);
            if !more || events.is_empty() {
                return spending;
            }
        }
    }

    /// The work's log is gone with its folder: forgotten here too.
    pub fn forget(&self, work: &str) {
        locked(&self.lines).remove(work);
    }
}

/// Two spendings together.
pub fn plus(a: Spending, b: Spending) -> Spending {
    let mut tokens = a.tokens;
    tokens.add(b.tokens);
    Spending { usd_micro: a.usd_micro + b.usd_micro, tokens, unpriced: a.unpriced + b.unpriced }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helpers::remote_works::RunSpent;

    fn ran(run: u32, usd_micro: u64) -> LinkEvent {
        LinkEvent::Ran {
            run,
            spent: RunSpent {
                provider: "claude-code".into(),
                model: "claude-sonnet-5-5".into(),
                kind: "anthropic".into(),
                cloud: true,
                seat: crate::router::Seat::Worker,
                reason: "seat".into(),
                tokens: crate::router::Tokens { input: 10, output: 5, cache_read: 0, cache_write: 0 },
                rounds: 1,
                ms: 10,
                outcome: "ok".into(),
                bill: Some(crate::helpers::remote_works::RunBill {
                    via: "harness:claude-code".into(),
                    billing: "plan".into(),
                    usd_micro: Some(usd_micro),
                    from: crate::router::pool::PriceSource::Harness,
                }),
            },
        }
    }

    #[test]
    fn the_numbers_go_on_after_a_restart_and_a_line_cut_in_the_middle_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let logs = HubLogs::new(dir.path().to_path_buf());
        assert_eq!(logs.last("w1"), 0);
        assert_eq!(logs.add("w1", LinkEvent::Taken), 1);
        assert_eq!(logs.add("w1", LinkEvent::Goes), 2);
        assert_eq!(logs.add("w2", LinkEvent::Taken), 1, "each work counts its own");
        // A stop while a line was written: half a line at the end.
        let path = dir.path().join("w1").join(FILE);
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(br#"{"n":3,"at":1,"event":{"is":"go"#).unwrap();
        drop(file);
        let again = HubLogs::new(dir.path().to_path_buf());
        assert_eq!(again.last("w1"), 2);
        assert_eq!(again.add("w1", LinkEvent::Cut), 3);
        let (events, last, more) = again.since("w1", 0, 10);
        assert_eq!(events.iter().map(|numbered| numbered.n).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(events[2].event, LinkEvent::Cut);
        assert_eq!((last, more), (3, false));
        let (events, last, more) = again.since("w1", 1, 1);
        assert_eq!((events.len(), events[0].n, last, more), (1, 2, 3, true));
        assert!(again.since("w1", 3, 10).0.is_empty());
        assert!(again.since("w3", 0, 10).0.is_empty(), "no log, no events");
    }

    #[test]
    fn the_runs_after_the_hubs_word_are_counted_on_top() {
        let dir = tempfile::tempdir().unwrap();
        let logs = HubLogs::new(dir.path().to_path_buf());
        logs.add("w1", ran(1, 1_000_000));
        logs.add("w1", LinkEvent::Taken);
        logs.add("w1", ran(2, 2_000_000));
        logs.add("w1", ran(3, 3_000_000));
        assert_eq!(logs.spent_after("w1", 0).usd_micro, 6_000_000);
        assert_eq!(logs.spent_after("w1", 2).usd_micro, 3_000_000);
        assert_eq!(logs.spent_after("w1", 3), Spending::default());
        let both = plus(logs.spent_after("w1", 1), Spending { usd_micro: 1, unpriced: 1, ..Spending::default() });
        assert_eq!((both.usd_micro, both.unpriced, both.tokens()), (5_000_001, 1, 30));
    }
}
