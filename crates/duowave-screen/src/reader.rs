//! A thread of its own that reads what a program may be slow to say: whoever asks waits its time and no longer, and
//! what came too late is not read.

use std::sync::{mpsc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

type Job<S> = Box<dyn FnOnce(&mut S) + Send>;

/// The thread, started by the first question and kept for the program's life. `S` is what it works with, made and used
/// only there.
pub(crate) struct Reader<S> {
    name: &'static str,
    start: fn() -> S,
    inbox: Mutex<Option<mpsc::Sender<Job<S>>>>,
}

impl<S: 'static> Reader<S> {
    pub(crate) const fn new(name: &'static str, start: fn() -> S) -> Reader<S> {
        Reader { name, start, inbox: Mutex::new(None) }
    }

    /// What `read` says; None when it is not said in time.
    pub(crate) fn ask<T: Send + 'static>(
        &self,
        wait: Duration,
        read: impl FnOnce(&mut S) -> T + Send + 'static,
    ) -> Option<T> {
        let (reply, answer) = mpsc::channel();
        let until = Instant::now() + wait;
        self.send(Box::new(move |state| {
            // One question held the thread up: nobody waits for the ones behind it any more.
            if Instant::now() < until {
                let _ = reply.send(read(state));
            }
        }))?;
        answer.recv_timeout(wait).ok()
    }

    /// Has `work` done after everything asked before it; nobody waits for it.
    pub(crate) fn tell(&self, work: impl FnOnce(&mut S) + Send + 'static) {
        self.send(Box::new(work));
    }

    fn send(&self, job: Job<S>) -> Option<()> {
        let mut inbox = self.inbox.lock().unwrap_or_else(PoisonError::into_inner);
        let back = match inbox.as_ref() {
            Some(thread) => match thread.send(job) {
                Ok(()) => return Some(()),
                Err(mpsc::SendError(job)) => job,
            },
            None => job,
        };
        let (sender, jobs) = mpsc::channel::<Job<S>>();
        let start = self.start;
        thread::Builder::new()
            .name(self.name.into())
            .spawn(move || {
                let mut state = start();
                for job in jobs {
                    job(&mut state);
                }
            })
            .map_err(|error| tracing::warn!(target: "screen", "no thread {}: {error}", self.name))
            .ok()?;
        sender.send(back).ok()?;
        *inbox = Some(sender);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_comes_from_one_thread_that_keeps_its_state() {
        static COUNTER: Reader<u32> = Reader::new("test-counter", || 40);
        let next = || {
            COUNTER.ask(Duration::from_secs(5), |count| {
                *count += 1;
                *count
            })
        };
        assert_eq!((next(), next()), (Some(41), Some(42)));
    }

    #[test]
    fn a_slow_answer_is_not_waited_for_and_the_questions_behind_it_are_dropped() {
        static SLOW: Reader<Vec<&'static str>> = Reader::new("test-slow", Vec::new);
        let short = Duration::from_millis(30);
        let slow = SLOW.ask(short, |read| {
            thread::sleep(Duration::from_millis(150));
            read.push("slow");
        });
        assert_eq!(slow, None);
        assert_eq!(SLOW.ask(short, |read| read.push("behind")), None);
        assert_eq!(SLOW.ask(Duration::from_secs(5), |read| read.clone()), Some(vec!["slow"]));
    }

    #[test]
    fn what_is_told_is_done_in_its_order_however_late() {
        static TOLD: Reader<Vec<u8>> = Reader::new("test-told", Vec::new);
        for number in 0..3 {
            TOLD.tell(move |told| {
                thread::sleep(Duration::from_millis(20));
                told.push(number);
            });
        }
        assert_eq!(TOLD.ask(Duration::from_secs(5), |told| told.clone()), Some(vec![0, 1, 2]));
    }

    #[test]
    fn a_thread_that_fell_is_started_again() {
        static FALLS: Reader<u8> = Reader::new("test-falls", || 7);
        assert_eq!(
            FALLS.ask(Duration::from_secs(5), |_| -> u8 { panic!("the thread falls, as the test wants") }),
            None
        );
        // The fallen thread's inbox closes a moment later.
        let until = Instant::now() + Duration::from_secs(5);
        let mut answer = None;
        while answer.is_none() && Instant::now() < until {
            answer = FALLS.ask(Duration::from_millis(200), |state| *state);
        }
        assert_eq!(answer, Some(7));
    }
}
