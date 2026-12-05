//! The call-notes heart of DuoWave's hearing core (docs/plans/hearing-core-and-apps.md, «duowave-meetings»): a
//! meeting's two tracks in, a transcript by who and when, the sound and the transcript saved as the meeting goes, the
//! notes from a template, and the list of meetings. No interface and no language a person reads: the program words
//! everything, [`transcript::Who::You`] and [`transcript::Who::Others`] included (DuoWave: «Вы», «Собеседники»).
//!
//! The way through:
//!
//! 1. [`meeting::Meeting::start`] into a folder of the program's choosing, with its recognizer and voice activity
//!    (from `duowave-hearing`) and [`meeting::Settings`]; the events come out on the receiver it gives.
//! 2. [`meeting::Meeting::push`] each track's frames as capture gives them, timed on one clock: the microphone as
//!    `You`, what the computer plays as `Others`. Each track is cut on pauses on its own and recognised while the
//!    meeting goes; [`meeting::Event::Segment`] brings each line, [`meeting::Event::Echo`] takes back a `You` line
//!    that was the others' voice heard by the microphone ([`echo`]).
//! 3. [`meeting::Meeting::finish`] gives the [`checkpoints::Recorded`] meeting: its card, its transcript by time.
//!    Every 30 s on the way the folder was made safe on disk ([`checkpoints`]); a meeting cut by a crash is found
//!    with [`checkpoints::needs_restore`] and brought back with [`checkpoints::restore`].
//! 4. [`summaries::summarize`] writes the notes through the program's [`summaries::Summarizer`] (a language model)
//!    after a [`summaries::Template`]; [`checkpoints::save_summary`] keeps them in the folder.
//! 5. [`meeting_index::Index`] keeps the meetings in the program's SQLite database, for its list and its search.
//!
//! The modules: [`meeting`], [`transcript`], [`echo`], [`checkpoints`], [`ogg`] (the tracks' files),
//! [`summaries`], [`meeting_index`].

pub mod checkpoints;
pub mod echo;
pub mod meeting;
pub mod meeting_index;
pub mod ogg;
pub mod summaries;
pub mod transcript;
