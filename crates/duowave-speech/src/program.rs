//! What a program hands the core. The core reads no settings, no database and no secrets, and asks nobody behind the
//! program's back: a key and a text come with a call, the rest is here.

use std::sync::Arc;

use reqwest::header::HeaderMap;

/// The language the household speaks, asked at every phrase: a home may change it any time. None: nobody set it, and a
/// service hears for itself which one it is.
pub use duowave_hearing::local::supervisor::Household;

/// The program around a voice and a recognizer.
#[derive(Clone)]
pub struct Program {
    /// The program's HTTP client: its TLS, its proxy, its way out. The core makes none of its own.
    pub http: reqwest::Client,
    /// What recognition follows when its settings name no language. None by default.
    pub household: Household,
    /// The language a text is in, for a service that is to be told it. By default Russian or English, by the letters: a
    /// program that speaks more languages gives its own.
    pub language_of: Arc<dyn Fn(&str) -> String + Send + Sync>,
    /// Whether an address is at home. What is sent there stays in the house, and the servers there are the computer's
    /// own: they take a sound as it is, and a text with its numbers in words. By default this computer alone.
    pub at_home: Arc<dyn Fn(&str) -> bool + Send + Sync>,
}

impl Program {
    pub fn new(http: reqwest::Client) -> Program {
        Program {
            http,
            household: Arc::new(|| None),
            language_of: Arc::new(|text| crate::languages::letters(text).unwrap_or("en").to_string()),
            at_home: Arc::new(on_this_computer),
        }
    }
}

fn on_this_computer(url: &str) -> bool {
    match url::Url::parse(url).ok().as_ref().and_then(url::Url::host) {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(name)) => name == "localhost",
        None => false,
    }
}

/// Who counts the calls of a service the home pays for by a plan (DuoWave by subscription): it marks each call and hears
/// of each answer.
pub trait Counter: Send + Sync {
    /// The call with the mark the service knows it by.
    fn mark(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder;
    /// An answer came, with this status and these headers. None: the call went through.
    fn answered(&self, status: u16, headers: &HeaderMap) -> Option<Refusal>;
}

/// What a refusal of a counted call means for what comes next.
#[derive(Debug)]
pub enum Refusal {
    /// Nothing more goes out until the hold ends: the budget is spent, the plan is over, the key is refused. The error is
    /// the program's own, given on as it is, so that the program tells a hold from a service that broke.
    Held(anyhow::Error),
    /// The plan does not hold the asked voice.
    Voice,
    /// The sound is over the limit of one call: it is cut into parts.
    TooLarge,
    /// The service is busy or failed: this call alone is lost.
    Passing,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_says_nothing_has_this_computer_at_home_and_reads_the_letters() {
        let program = Program::new(crate::test_http());
        for url in ["http://127.0.0.1:8091/v1", "http://localhost:8091/v1", "http://[::1]:8091/v1"] {
            assert!((program.at_home)(url), "{url}");
        }
        for url in ["https://api.openai.com/v1", "http://192.168.1.7:8091/v1", "no address"] {
            assert!(!(program.at_home)(url), "{url}");
        }
        assert_eq!((program.language_of)("Привет"), "ru");
        assert_eq!((program.language_of)("Hello"), "en");
        assert_eq!((program.household)(), None);
    }
}
