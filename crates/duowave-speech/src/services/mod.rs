//! The clouds that hear and speak for the home (docs/plans/audio-providers.md, «The interface»): a card for each
//! (cards.rs), and a file for one with a form of its own.
//!
//! Most services say a phrase by one common request, `POST /audio/speech`, and hear one by another,
//! `POST /audio/transcriptions`: the home's own servers, an address of one's own, a dozen clouds. `OwnSpeech`
//! (tts/own_speech.rs) and `OpenAiTranscriber` (asr/openai_transcriber.rs) make these requests themselves, and such a
//! service needs a card and no code. One that wants another form gets a file in this folder with one thing in it,
//! `Says` or `Hears`, and its card names it.
//!
//! What is common to all of them stays outside: the queue, the time a phrase may take, the cancel, the ready phrases,
//! Yandex's markup taken out, the sound made for a speaker (Ogg/Opus) or for a computer (WAV).

pub mod cards;
pub mod elevenlabs_hearing;
pub mod elevenlabs_voice;
pub mod gemini_hearing;
pub mod gemini_live;
pub mod gemini_voice;
pub mod line;
pub mod live;
pub mod openai_live;
pub mod openai_voice;
pub mod soniox_hearing;
pub mod soniox_voice;

use std::sync::Arc;

use anyhow::{bail, Result};
use bytes::Bytes;
use duowave_hearing::line::Line;
use futures::future::BoxFuture;
use serde_json::Value;

use crate::asr::{AsrConfig, Heard};
use crate::tts::own_speech::OwnSpeechConfig;

/// A phrase as a service is given it.
#[derive(Debug, Clone, Copy)]
pub struct Phrase<'a> {
    /// Plain text, no markup.
    pub text: &'a str,
    /// The language of the text (`ru`), by its letters, else the home's: «12» has none.
    pub language: &'a str,
    /// The service's own name of the voice.
    pub voice: &'a str,
}

/// A phrase's sound, whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sound {
    /// Ogg/Opus: goes to a speaker as it is.
    Opus(Bytes),
    /// 16-bit WAV at the service's own rate.
    Wav(Bytes),
}

/// A service that says a phrase in a form of its own. Dropped before its end (the answer was stopped, the time is over),
/// `say` leaves no work behind at the service.
pub trait Says: Send + Sync {
    fn say<'a>(&'a self, phrase: Phrase<'a>) -> BoxFuture<'a, Result<Sound>>;

    /// A phrase in this voice may be asked for soon: a connection it would wait for is opened now.
    fn soon(&self, _voice: &str) {}
}

/// How many phrases such a service is asked for at a time: an answer asks for all its phrases at once.
pub const AT_ONCE: usize = 4;

/// Who says the phrases of a voice set up so: by its address, and at an address of one's own by the model. None: the
/// common form.
pub fn says(config: &OwnSpeechConfig, http: &reqwest::Client) -> Option<Arc<dyn Says>> {
    let asked = OwnSpeechConfig { base_url: cards::asked_at(&config.base_url), ..config.clone() };
    if let Some(voice) = cards::at(&config.base_url).and_then(|card| card.voice.as_ref()) {
        return voice.own.and_then(|own| own(&asked, http));
    }
    openai_voice::serves(&config.model)
        .then(|| Arc::new(openai_voice::OpenAiVoice::new(&asked, http.clone())) as Arc<dyn Says>)
}

/// How long a phrase may take at an address of one's own.
pub fn timeout_ms(model: &str) -> u64 {
    match openai_voice::serves(model) {
        true => openai_voice::TIMEOUT_MS,
        false => cards::VOICE_TIMEOUT_MS,
    }
}

/// What a service is given to hear: a phrase, or a whole recording.
#[derive(Clone, Copy)]
pub struct Recording<'a> {
    pub pcm: &'a [i16],
    pub rate: u32,
    /// The language spoken, where somebody knows it.
    pub language: Option<&'a str>,
}

/// A service that hears in a form of its own: the words, with the time of each where the service tells it.
pub trait Hears: Send + Sync {
    fn hear<'a>(&'a self, recording: Recording<'a>) -> BoxFuture<'a, Result<Heard>>;

    /// A line that hears a phrase while it is said, for one ear. None: the service takes whole phrases only.
    fn line(&self, _language: Option<&str>) -> Option<Line> {
        None
    }
}

/// Who hears for a hearing set up so, by its address. None: the common form.
pub fn hears(config: &AsrConfig, http: &reqwest::Client) -> Option<Arc<dyn Hears>> {
    let own = cards::at(&config.base_url)?.hearing.as_ref()?.own?;
    Some(own(&AsrConfig { base_url: cards::asked_at(&config.base_url), ..config.clone() }, http))
}

/// One request to a service, its answer read whole. A refusal is told by the status and the service's own words of it
/// (`words` finds them in its JSON), never by the phrase.
async fn answered(request: reqwest::RequestBuilder, who: &str, words: fn(&Value) -> Option<String>) -> Result<Bytes> {
    let response = request.send().await?;
    let status = response.status();
    let bytes = response.bytes().await?;
    if status.is_success() {
        return Ok(bytes);
    }
    let told = serde_json::from_slice::<Value>(&bytes).ok().as_ref().and_then(words).unwrap_or_default();
    let told: String = told.chars().take(200).collect();
    bail!("{who}: HTTP {} {told}", status.as_u16())
}

/// The kind of a refusal and its words, as most services write them.
fn kind_and_words(kind: &Value, words: &Value) -> Option<String> {
    let parts = [kind, words].map(|part| part.as_str().unwrap_or_default());
    let told = parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    (!told.is_empty()).then_some(told)
}

#[cfg(test)]
mod pretend {
    //! Pretend services for the tests: they keep what they were asked and answer as they are told to.

    use std::sync::{Arc, Mutex};

    use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
    use axum::extract::{OriginalUri, Request, State};
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::{IntoResponse, Response};
    use axum::Router;
    use serde_json::Value;
    use tokio::net::TcpListener;

    use crate::audio::pcm::encode_wav;
    use crate::tts::own_speech::OwnSpeechConfig;

    /// One request as it came.
    #[derive(Debug, Clone)]
    pub struct Asked {
        pub path: String,
        pub headers: HeaderMap,
        /// The body as JSON; null when it is something else.
        pub body: Value,
        pub raw: Vec<u8>,
    }

    impl Asked {
        /// A field of a form.
        pub fn field(&self, name: &str) -> Option<String> {
            let form = String::from_utf8_lossy(&self.raw);
            let (_, field) = form.split_once(&format!("name=\"{name}\"\r\n\r\n"))?;
            Some(field.split("\r\n").next()?.to_string())
        }
    }

    #[derive(Clone)]
    pub struct Service {
        pub url: String,
        pub asked: Arc<Mutex<Vec<Asked>>>,
    }

    impl Service {
        pub fn last(&self) -> Asked {
            self.asked.lock().unwrap().last().cloned().expect("a request")
        }

        pub fn config(&self, model: &str, voice: &str) -> OwnSpeechConfig {
            OwnSpeechConfig {
                base_url: self.url.clone(),
                api_key: Some("test-key".into()),
                model: model.into(),
                voice: voice.into(),
                format: "wav".into(),
                timeout_ms: 5_000,
            }
        }
    }

    type Answers = Arc<dyn Fn(&Asked) -> (StatusCode, Vec<u8>) + Send + Sync>;

    pub async fn service(answers: impl Fn(&Asked) -> (StatusCode, Vec<u8>) + Send + Sync + 'static) -> Service {
        async fn answer(
            State((asked, answers)): State<(Arc<Mutex<Vec<Asked>>>, Answers)>,
            request: Request,
        ) -> Response {
            let (parts, body) = request.into_parts();
            let body = axum::body::to_bytes(body, 1 << 20).await.unwrap();
            let one = Asked {
                path: parts.uri.to_string(),
                headers: parts.headers,
                body: serde_json::from_slice(&body).unwrap_or_default(),
                raw: body.to_vec(),
            };
            let answer = answers(&one);
            asked.lock().unwrap().push(one);
            answer.into_response()
        }
        let asked = Arc::<Mutex<Vec<Asked>>>::default();
        let app = Router::new().fallback(answer).with_state((asked.clone(), Arc::new(answers) as Answers));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        Service { url, asked }
    }

    /// A message of a line, theirs or ours.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Got {
        Text(String),
        Binary(Vec<u8>),
        /// They hang up, with a code and why.
        Close(u16, &'static str),
        /// They are gone without a word.
        Gone,
        /// The line stands, and nothing goes by it any more: a lost network.
        Deaf,
    }

    /// One line as it was opened, and what came by it.
    #[derive(Debug, Clone)]
    pub struct AskedLine {
        pub path: String,
        pub headers: HeaderMap,
        pub messages: Vec<Got>,
        pub closed: bool,
    }

    impl AskedLine {
        pub fn texts(&self) -> Vec<String> {
            let texts =
                self.messages.iter().filter_map(|one| if let Got::Text(text) = one { Some(text) } else { None });
            texts.cloned().collect()
        }

        /// The sound of all its binary messages.
        pub fn sound(&self) -> Vec<u8> {
            let parts =
                self.messages.iter().filter_map(|one| if let Got::Binary(part) = one { Some(part) } else { None });
            parts.flatten().copied().collect()
        }
    }

    #[derive(Clone)]
    pub struct LineService {
        pub url: String,
        asked: Arc<Mutex<Vec<AskedLine>>>,
    }

    impl LineService {
        pub fn lines(&self) -> Vec<AskedLine> {
            self.asked.lock().unwrap().clone()
        }

        /// Waits until what came to it is as wanted.
        pub async fn until(&self, wanted: impl Fn(&[AskedLine]) -> bool) {
            for _ in 0..500 {
                if wanted(&self.asked.lock().unwrap()) {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            panic!("not so in five seconds: {:?}", self.lines());
        }
    }

    type Replies = Arc<dyn Fn(&Got) -> Vec<Got> + Send + Sync>;

    /// A service spoken with over a WebSocket: `answers` says what each message of ours gets.
    pub async fn line_service(answers: impl Fn(&Got) -> Vec<Got> + Send + Sync + 'static) -> LineService {
        async fn talk(mut socket: WebSocket, line: usize, asked: Arc<Mutex<Vec<AskedLine>>>, answers: Replies) {
            'line: while let Some(Ok(message)) = socket.recv().await {
                let got = match message {
                    Message::Text(text) => Got::Text(text.to_string()),
                    Message::Binary(bytes) => Got::Binary(bytes.to_vec()),
                    Message::Close(_) => break,
                    _ => continue,
                };
                let replies = answers(&got);
                asked.lock().unwrap()[line].messages.push(got);
                for reply in replies {
                    let (reply, last) = match reply {
                        Got::Text(text) => (Message::Text(text.into()), false),
                        Got::Binary(bytes) => (Message::Binary(bytes.into()), false),
                        Got::Close(code, why) => (Message::Close(Some(CloseFrame { code, reason: why.into() })), true),
                        Got::Gone => break 'line,
                        Got::Deaf => std::future::pending().await,
                    };
                    if socket.send(reply).await.is_err() || last {
                        break 'line;
                    }
                }
            }
            asked.lock().unwrap()[line].closed = true;
        }
        async fn open(
            State((asked, answers)): State<(Arc<Mutex<Vec<AskedLine>>>, Replies)>,
            OriginalUri(uri): OriginalUri,
            headers: HeaderMap,
            upgrade: WebSocketUpgrade,
        ) -> Response {
            let line = {
                let mut lines = asked.lock().unwrap();
                lines.push(AskedLine { path: uri.to_string(), headers, messages: Vec::new(), closed: false });
                lines.len() - 1
            };
            upgrade.on_upgrade(move |socket| talk(socket, line, asked, answers))
        }
        let asked = Arc::<Mutex<Vec<AskedLine>>>::default();
        let app = Router::new().fallback(open).with_state((asked.clone(), Arc::new(answers) as Replies));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        LineService { url, asked }
    }

    /// A fifth of a second of sound at 24 kHz.
    pub fn samples() -> Vec<i16> {
        (0..4_800).map(|at| (at % 200) as i16 * 50 - 5_000).collect()
    }

    pub fn wav() -> Vec<u8> {
        encode_wav(&samples(), 24_000)
    }
}
