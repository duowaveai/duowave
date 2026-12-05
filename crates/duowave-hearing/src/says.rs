//! What hearing tells a person, as data. The core holds no language of its own: a program words each [`Say`] in its
//! own language with a [`Wording`] (DuoWave: the texts its panel has always shown, `duowave-pc`'s
//! `speech::asr::local::words`). [`English`] is the wording a program gets when it gives none.
//!
//! The texts that come from elsewhere stay as they came: an engine's error, a system's I/O error, a log line.

use std::sync::Arc;

use crate::local::download::DownloadError;
use crate::local::protocol::WorkerFault;

/// A thing to tell a person about recognition on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Say {
    /// No model is chosen yet.
    NoModelChosen,
    /// The model is loading.
    Loading,
    /// The model is still downloading.
    StillDownloading { done_mb: u64, total_mb: u64 },
    /// The model has no file for this computer's engine (a model of a recognition server).
    NoSuchModel { model: String },
    /// The processor lacks instructions the engine is built with (a comma-separated list).
    ProcessorLacks { features: String },
    /// The model did not download; `error` is the download's trouble, already worded.
    DownloadFailed { error: String },
    /// A download's trouble.
    Download(DownloadError),
    /// Recognition failed this many times in five minutes, and the restarts are paused; `why` is the last failure,
    /// already worded.
    KeepsFailing { count: usize, why: String },
    /// Recognition stopped with the program.
    Stopped,
    /// The worker ended by itself.
    WorkerEnded,
    /// The worker did not start.
    WorkerDidNotStart { error: String },
    /// The worker answered something it was not asked for.
    WrongAnswer { answer: String },
    /// The worker's pipe broke: it fell.
    WorkerDied { error: String },
    /// The worker gave no answer for this long.
    WorkerHung { seconds: u64 },
    /// The worker's own failure: what failed, and the engine's message.
    Worker { fault: WorkerFault, error: String },
    /// How a process ended.
    Exit(Exit),
    /// A process ended, and how could not be learned.
    ExitUnknown { error: String },
}

/// How a process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// By a signal (Unix).
    Signal { signal: i32, crash: Option<Crash> },
    /// With a status (Windows: a crash shows as an NTSTATUS exit code).
    Status { code: i32, status: u32, crash: Option<Crash> },
    /// With an exit code.
    Code(i32),
    /// With no exit code.
    NoCode,
}

impl Exit {
    pub fn of(status: &std::process::ExitStatus) -> Exit {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            if let Some(signal) = status.signal() {
                return Exit::Signal { signal, crash: Crash::of_signal(signal) };
            }
        }
        match status.code() {
            Some(code) if cfg!(windows) => {
                let status = code as u32;
                Exit::Status { code, status, crash: Crash::of_status(status) }
            }
            Some(code) => Exit::Code(code),
            None => Exit::NoCode,
        }
    }
}

/// What a crash was, as the system tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crash {
    /// Windows' STATUS_ILLEGAL_INSTRUCTION: a build tuned to another processor (no AVX2 or AVX-512?).
    IllegalInstructionInBuild,
    /// SIGILL: the processor does not know an instruction of this build.
    IllegalInstruction,
    AccessViolation,
    OutOfMemory,
    StackOverflow,
    DllMissing,
    DllFunctionMissing,
    DllInitFailed,
    Abort,
    /// SIGKILL: killed by the system (out of memory?).
    Killed,
}

impl Crash {
    /// Windows' statuses for a process that crashed, as its exit code.
    pub fn of_status(status: u32) -> Option<Crash> {
        Some(match status {
            0xC000_001D => Crash::IllegalInstructionInBuild,
            0xC000_0005 => Crash::AccessViolation,
            0xC000_0017 | 0xC000_009A => Crash::OutOfMemory,
            0xC000_00FD => Crash::StackOverflow,
            0xC000_0135 => Crash::DllMissing,
            0xC000_0139 => Crash::DllFunctionMissing,
            0xC000_0142 => Crash::DllInitFailed,
            0xC000_0409 | 3 => Crash::Abort,
            _ => return None,
        })
    }

    /// The signals a crashed process ends with.
    pub fn of_signal(signal: i32) -> Option<Crash> {
        Some(match signal {
            4 => Crash::IllegalInstruction,
            6 => Crash::Abort,
            7 | 11 => Crash::AccessViolation,
            9 => Crash::Killed,
            _ => return None,
        })
    }
}

/// A program's words for what hearing tells a person.
pub trait Wording: Send + Sync {
    fn say(&self, what: &Say) -> String;
}

/// The wording a program gets when it gives none.
pub struct English;

/// [`English`], shared.
pub fn english() -> Arc<dyn Wording> {
    Arc::new(English)
}

impl Wording for English {
    fn say(&self, what: &Say) -> String {
        match what {
            Say::NoModelChosen => "no recognition model is chosen".into(),
            Say::Loading => "the recognition model is loading".into(),
            Say::StillDownloading { done_mb, total_mb } => {
                format!("the recognition model is still downloading ({done_mb} of {total_mb} MB)")
            }
            Say::NoSuchModel { model } => {
                format!("The model «{model}» cannot recognize on this computer. Choose another one.")
            }
            Say::ProcessorLacks { features } => format!(
                "Recognition cannot run on this computer: the processor lacks the instructions {features}. Choose \
                 another way to recognize speech."
            ),
            Say::DownloadFailed { error } => format!("The model did not download: {error}"),
            Say::Download(error) => error.to_string(),
            Say::KeepsFailing { count, why } => format!("recognition failed {count} times in 5 minutes: {why}"),
            Say::Stopped => "recognition stopped".into(),
            Say::WorkerEnded => "the recognition worker ended by itself".into(),
            Say::WorkerDidNotStart { error } => format!("the recognition worker did not start: {error}"),
            Say::WrongAnswer { answer } => format!("the recognition worker answered something else: {answer}"),
            Say::WorkerDied { error } => format!("the recognition worker fell ({error})"),
            Say::WorkerHung { seconds } => format!("the recognition worker hung (no answer for {seconds} s)"),
            Say::Worker { fault, error } => match fault {
                WorkerFault::EngineDidNotStart => format!("the recognition engine did not start: {error}"),
                WorkerFault::ModelDidNotLoad => format!("the model did not load: {error}"),
                WorkerFault::NoModel => "no model is loaded".into(),
            },
            Say::Exit(exit) => english_exit(exit),
            Say::ExitUnknown { error } => format!("the exit code is unknown: {error}"),
        }
    }
}

fn english_exit(exit: &Exit) -> String {
    match *exit {
        Exit::Signal { signal, crash: Some(crash) } => format!("signal {signal}: {}", english_crash(crash)),
        Exit::Signal { signal, crash: None } => format!("signal {signal}"),
        Exit::Status { status, crash: Some(crash), .. } => {
            format!("exit code 0x{status:08X}: {}", english_crash(crash))
        }
        Exit::Status { code, status, crash: None } => format!("exit code {code} (0x{status:08X})"),
        Exit::Code(code) => format!("exit code {code}"),
        Exit::NoCode => "no exit code".into(),
    }
}

fn english_crash(crash: Crash) -> &'static str {
    match crash {
        Crash::IllegalInstructionInBuild => {
            "the processor does not know an instruction of this build (no AVX2 or AVX-512?)"
        }
        Crash::IllegalInstruction => "the processor does not know an instruction of this build",
        Crash::AccessViolation => "access to memory that is not its own",
        Crash::OutOfMemory => "out of memory",
        Crash::StackOverflow => "stack overflow",
        Crash::DllMissing => "a DLL is missing",
        Crash::DllFunctionMissing => "a DLL lacks a function",
        Crash::DllInitFailed => "a DLL did not start",
        Crash::Abort => "aborted",
        Crash::Killed => "killed by the system (out of memory?)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows' «illegal instruction» is what a build tuned to another processor dies with (the test of 21.11).
    #[test]
    fn names_the_crash_statuses_a_worker_ends_with() {
        assert_eq!(Crash::of_status(0xC000_001D), Some(Crash::IllegalInstructionInBuild));
        assert_eq!(Crash::of_status(0xC000_0135), Some(Crash::DllMissing));
        assert_eq!(Crash::of_status(1), None);
        assert_eq!(Crash::of_signal(4), Some(Crash::IllegalInstruction));
        assert_eq!(
            English.say(&Say::Exit(Exit::Status {
                code: -1073741795,
                status: 0xC000_001D,
                crash: Crash::of_status(0xC000_001D)
            })),
            "exit code 0xC000001D: the processor does not know an instruction of this build (no AVX2 or AVX-512?)"
        );
    }

    #[test]
    fn a_failure_keeps_the_words_it_came_with() {
        let why = English.say(&Say::WorkerDied { error: "early eof".into() });
        assert_eq!(
            English.say(&Say::KeepsFailing { count: 3, why }),
            "recognition failed 3 times in 5 minutes: the recognition worker fell (early eof)"
        );
    }
}
