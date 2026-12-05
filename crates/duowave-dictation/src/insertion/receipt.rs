// Adapted from Handy (https://github.com/cjpais/Handy), src-tauri/src/paste_tx/mod.rs. MIT License, Copyright (c) 2025
// CJ Pais; the license text is in THIRD_PARTY.md.

//! When what was in the clipboard comes back after a paste. A fixed wait loses the race with a slow program: the paste
//! keys are only queued, the program reads the clipboard when its event loop gets there, and if the old content is
//! back by then, that is what gets pasted (Handy, #502). So the text goes into the clipboard as a promise, and the
//! system says when a program actually reads it: a read receipt (a Mac: the pasteboard asks the owner object for the
//! data; Windows: delayed rendering sends `WM_RENDERFORMAT`).
//!
//! Two rules make a receipt trustworthy. Only a read after the paste keys counts: one before is a clipboard manager
//! reacting to the change itself. And the old content comes back only while the clipboard is still ours: if the person
//! copied something meanwhile, that wins. Some programs read more than once per paste (Chromium looks, then reads), so
//! the old content waits for a quiet moment after the last read; a ceiling caps how long the text may stay. The failure
//! is always «the text stays a little longer», never «the old content is pasted».

use std::time::{Duration, Instant};

/// How long after the last read the text stays, for programs that read twice.
pub(crate) const QUIET: Duration = Duration::from_millis(200);

/// How long the text may stay in the clipboard without a read: long enough for a busy program to get to it, short
/// enough that a lost paste does not keep the person's clipboard away for long.
pub(crate) const CEILING: Duration = Duration::from_secs(8);

/// When the keys could not be pressed, no read can come: the old content comes back soon.
pub(crate) const CEILING_WITHOUT_KEYS: Duration = Duration::from_millis(500);

/// One paste through the clipboard, shared by the thread that waits and the system's callbacks.
#[derive(Debug)]
pub(crate) struct Transaction {
    /// When the text went into the clipboard.
    pub published: Instant,
    /// When the paste keys were pressed. Marked before pressing: a fast program may read while ⌘ or Ctrl is still down.
    pub pressed: Option<Instant>,
    /// The keys could not be pressed.
    pub keys_failed: bool,
    /// When programs asked for the text.
    pub reads: Vec<Instant>,
    /// Someone else put something in the clipboard.
    pub lost: bool,
    /// A newer paste settled this one early.
    pub cancelled: bool,
}

impl Transaction {
    pub fn new() -> Transaction {
        Transaction {
            published: Instant::now(),
            pressed: None,
            keys_failed: false,
            reads: Vec::new(),
            lost: false,
            cancelled: false,
        }
    }

    /// A program asked for the text.
    pub fn read(&mut self, at: Instant) {
        if self.reads.is_empty() {
            if let Some(pressed) = self.pressed.filter(|pressed| at >= *pressed) {
                tracing::debug!(target: "dictation", "the text was read {} ms after the keys", (at - pressed).as_millis());
            }
        }
        self.reads.push(at);
    }

    fn last_read_after_keys(&self) -> Option<Instant> {
        let pressed = self.pressed?;
        self.reads.iter().copied().rev().find(|read| *read >= pressed)
    }

    /// Whether the program under the cursor read the text.
    pub fn read_after_keys(&self) -> bool {
        self.last_read_after_keys().is_some()
    }
}

/// What the waiting thread does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wait {
    Longer,
    /// Settle: give the old content back if the clipboard is still ours.
    Done,
}

/// Whether to keep waiting for the program to read the text, or settle now. Pure: both systems' waiting loops call it.
pub(crate) fn evaluate(transaction: &Transaction, now: Instant) -> Wait {
    if transaction.lost || transaction.cancelled {
        return Wait::Done;
    }
    if let Some(last) = transaction.last_read_after_keys() {
        if now.duration_since(last) >= QUIET {
            return Wait::Done;
        }
    }
    let ceiling = if transaction.keys_failed { CEILING_WITHOUT_KEYS } else { CEILING };
    if now.duration_since(transaction.published) >= ceiling {
        return Wait::Done;
    }
    Wait::Longer
}

/// Whether the old content may come back: nobody else took the clipboard, and its change count (a Mac) or sequence
/// number (Windows) is still the one our text got.
pub(crate) fn give_back<T: PartialEq>(transaction: &Transaction, ours: T, now: T) -> bool {
    !transaction.lost && ours == now
}

#[cfg(test)]
mod tests {
    use super::*;

    fn published(at: Instant) -> Transaction {
        Transaction { published: at, ..Transaction::new() }
    }

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn without_a_read_the_text_waits_up_to_the_ceiling() {
        let start = Instant::now();
        let transaction = published(start);
        assert_eq!(evaluate(&transaction, start + ms(100)), Wait::Longer);
        assert_eq!(evaluate(&transaction, start + CEILING), Wait::Done);
    }

    #[test]
    fn the_old_content_comes_back_a_quiet_moment_after_the_last_read() {
        let start = Instant::now();
        let mut transaction = published(start);
        transaction.pressed = Some(start + ms(50));
        transaction.read(start + ms(100));
        assert_eq!(evaluate(&transaction, start + ms(150)), Wait::Longer, "a second read may follow");
        transaction.read(start + ms(200));
        assert_eq!(evaluate(&transaction, start + ms(300)), Wait::Longer);
        assert_eq!(evaluate(&transaction, start + ms(200) + QUIET), Wait::Done);
        assert!(transaction.read_after_keys());
    }

    #[test]
    fn a_read_before_the_keys_is_a_clipboard_manager() {
        let start = Instant::now();
        let mut transaction = published(start);
        transaction.read(start + ms(10));
        transaction.pressed = Some(start + ms(100));
        assert!(!transaction.read_after_keys());
        assert_eq!(evaluate(&transaction, start + ms(400)), Wait::Longer);
    }

    #[test]
    fn keys_that_failed_wait_only_briefly() {
        let start = Instant::now();
        let mut transaction = published(start);
        transaction.keys_failed = true;
        assert_eq!(evaluate(&transaction, start + ms(100)), Wait::Longer);
        assert_eq!(evaluate(&transaction, start + CEILING_WITHOUT_KEYS), Wait::Done);
    }

    #[test]
    fn a_clipboard_taken_by_someone_else_is_left_alone() {
        let start = Instant::now();
        let mut transaction = published(start);
        assert!(give_back(&transaction, 7, 7));
        assert!(!give_back(&transaction, 7, 8), "the person copied something meanwhile");
        transaction.lost = true;
        assert_eq!(evaluate(&transaction, start + ms(10)), Wait::Done);
        assert!(!give_back(&transaction, 7, 7));
        let mut cancelled = published(start);
        cancelled.cancelled = true;
        assert_eq!(evaluate(&cancelled, start), Wait::Done, "a newer paste settled it");
    }
}
