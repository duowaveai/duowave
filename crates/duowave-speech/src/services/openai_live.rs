//! OpenAI's live talk, GPT-Live: it hears and speaks at once, and the work is a «backend's», which is DuoWave here
//! (developers.openai.com: «Live delegation», «Live prompting», «Live conversations», the reference of its primary
//! WebSocket, read on 29.12.2026). Tried with a key on 29.12.2026.
//!
//! - Its voice comes without a gap from the first second to the last, a tenth of a second at a time, as it sounds. While
//!   it says nothing these are zeros, and between its words they never are: pieces of zeros are not told (`tells`).
//! - One rate serves both ways for a whole session. It is 24 kHz, for the voice; the microphone's sound is raised to it.
//! - A request (a «delegation») comes without its words, only with its place in the session. The words are in the
//!   transcript.
//! - `commentary` is said aloud, `thinking` is only known. Both may be put in the model's own words: what is to be said
//!   to the letter is said by the home's voice.
//! - It names no event for the end of its speech, for a person who speaks over it or for the end of a request.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use super::live::{instructions, samples_of, written, Exchange, LiveConfig, Start, Talks, Told, VOICE_RATE};

/// When OpenAI retires it, this is the line to change.
pub const MODEL: &str = "gpt-live-1.2";
pub const VOICE: &str = "marin";
pub const VOICES: &[&str] = &[
    "marin",
    "cedar",
    "aabha",
    "alloy",
    "ash",
    "bailin",
    "ballad",
    "beacon",
    "bossa",
    "brise",
    "calandria",
    "cinder",
    "compas",
    "coral",
    "delta",
    "destello",
    "echo",
    "flitz",
    "gleam",
    "halo",
    "harema",
    "hornero",
    "juni",
    "lino",
    "luciernaga",
    "meridian",
    "nader",
    "nira",
    "noeul",
    "nuri",
    "orkun",
    "pearl",
    "quartz",
    "ripple",
    "sage",
    "sandeul",
    "senda",
    "shida",
    "shimmer",
    "sillage",
    "stone",
    "tanyang",
    "tempo",
    "verse",
    "vesper",
    "willow",
    "yaz",
    "yomna",
];

/// A request that is answered sooner than this gets no «one moment» before its answer: it is the most OpenAI allows.
const ACKNOWLEDGES_AFTER_MS: u32 = 800;
/// What goes at once is 500 tokens at most. A token is two letters or more in every language we speak.
const AT_ONCE: usize = 900;

const HANDS: &str = "To hand something over, delegate it to the backend: DuoWave is the backend, and it gets the \
                     person's own words.";
const HUSH: &str = "The person has stopped you. Be silent now and wait until they speak. Do not go back to what you \
                    were saying.";

pub struct OpenAiLive {
    url: String,
    key: String,
    model: String,
    voice: String,
    sent: AtomicU64,
}

impl OpenAiLive {
    pub fn new(config: &LiveConfig) -> OpenAiLive {
        OpenAiLive {
            url: format!("{}/live/sessions", config.base_url.trim_end_matches('/')),
            key: config.api_key.clone(),
            model: config.model.clone(),
            voice: config.voice.clone(),
            sent: AtomicU64::new(0),
        }
    }

    /// A message with an id of its own: an error names it.
    fn message(&self, mut body: Value) -> Message {
        body["event_id"] = format!("ours-{}", self.sent.fetch_add(1, Ordering::Relaxed)).into();
        Message::text(body.to_string())
    }

    fn appends(&self, kind: &str, ask: Option<&str>, words: &str) -> Vec<Message> {
        let append = |piece| {
            self.message(json!({ "type": format!("session.{kind}.append"), "delegation_id": ask, "content": piece }))
        };
        pieces(words).into_iter().map(append).collect()
    }
}

/// It says nothing: zeros, or next to them.
fn is_silence(pcm: &[i16]) -> bool {
    pcm.iter().all(|sample| sample.unsigned_abs() <= 8)
}

/// The text in pieces that go at once, cut after a sentence, or else between words.
fn pieces(text: &str) -> Vec<&str> {
    let (mut pieces, mut rest) = (Vec::new(), text.trim());
    while let Some((most, _)) = rest.char_indices().nth(AT_ONCE) {
        let most = &rest[..most];
        let sentence = most
            .rfind(['.', '!', '?', '…', '।', '\n'])
            .map(|at| at + most[at..].chars().next().map_or(1, char::len_utf8));
        let cut = sentence.or_else(|| most.rfind(' ')).filter(|at| *at > 0).unwrap_or(most.len());
        pieces.push(rest[..cut].trim());
        rest = rest[cut..].trim_start();
    }
    if !rest.is_empty() {
        pieces.push(rest);
    }
    pieces
}

impl Talks for OpenAiLive {
    fn who(&self) -> &'static str {
        "OpenAI"
    }

    fn opens(&self, http: &reqwest::Client) -> reqwest::RequestBuilder {
        http.get(&self.url).bearer_auth(&self.key)
    }

    fn begins(&self, start: &Start) -> Message {
        let said = |role: &str, kind: &str, text: &str| json!({ "type": "message", "role": role, "content": [{ "type": kind, "text": text }] });
        // An answer goes as the output it was: as an input it ends the session (live, 29.12.2026).
        let both =
            |one: &Exchange| [said("user", "input_text", &one.person), said("assistant", "output_text", &one.answer)];
        self.message(json!({
            "type": "session.start",
            "session": {
                "model": self.model,
                "instructions": instructions(start, HANDS),
                "input": start.before.iter().flat_map(both).collect::<Vec<_>>(),
                "audio": {
                    "format": { "type": "audio/pcm", "rate": VOICE_RATE },
                    "output": { "voice": self.voice },
                },
                "delegation": { "type": "client", "acknowledgement_delay_ms": ACKNOWLEDGES_AFTER_MS },
                "store": false,
            },
        }))
    }

    /// It tells the time a session ends at. This is for one that does not.
    fn lasts(&self) -> Duration {
        Duration::from_secs(30 * 60)
    }

    fn hears_at(&self) -> u32 {
        VOICE_RATE
    }

    /// «Append the delta exactly as received.»
    fn writes_spaces(&self) -> bool {
        true
    }

    fn sound(&self, pcm: &[i16]) -> Message {
        Message::text(json!({ "type": "session.input_audio.append", "audio": written(pcm) }).to_string())
    }

    fn answer(&self, ask: &str, say: &str, know: &str, _: bool) -> Vec<Message> {
        let mut messages = self.appends("thinking", Some(ask), know);
        messages.extend(self.appends("commentary", Some(ask), say));
        messages
    }

    fn knows(&self, words: &str) -> Vec<Message> {
        self.appends("thinking", None, words)
    }

    fn hushes(&self) -> Vec<Message> {
        self.appends("instructions", None, HUSH)
    }

    fn closes(&self) -> Option<Message> {
        Some(self.message(json!({ "type": "session.close" })))
    }

    fn tells(&self, message: &Value) -> Vec<Told> {
        let delta = || message["delta"].as_str().unwrap_or_default().to_string();
        let told = match message["type"].as_str().unwrap_or_default() {
            "session.started" => Told::Ready(message["session"]["expires_at"].as_u64()),
            "session.output_audio.delta" => match samples_of(&message["delta"]) {
                pcm if is_silence(&pcm) => return Vec::new(),
                pcm => Told::Sound(pcm),
            },
            "session.input_transcript.delta" => Told::Heard(delta(), message["end_ms"].as_u64()),
            "session.output_transcript.delta" => Told::Says(delta()),
            "session.delegation.created" => {
                let Some(id) = message["delegation"]["id"].as_str() else { return Vec::new() };
                Told::Asks { id: id.to_string(), reading: None, at: message["offset_ms"].as_u64() }
            }
            "session.closed" => {
                Told::Over(format!("the session is closed: {}", message["reason"].as_str().unwrap_or("?")))
            }
            "error" => {
                let error = &message["error"];
                Told::Refused(super::kind_and_words(&error["code"], &error["message"]).unwrap_or_default())
            }
            _ => return Vec::new(),
        };
        vec![told]
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::live::{Event, Request, Talk};
    use super::super::pretend::{line_service, Got};
    use super::*;

    fn live(url: &str) -> OpenAiLive {
        OpenAiLive::new(&LiveConfig {
            base_url: format!("{url}/v1"),
            api_key: "test-key".into(),
            model: MODEL.into(),
            voice: VOICE.into(),
        })
    }

    fn start() -> Start {
        Start {
            character: "Your name is Deevi.".into(),
            language: "ru".into(),
            before: vec![Exchange { person: "Привет".into(), answer: "Привет!".into() }],
        }
    }

    fn tells(message: Value) -> Got {
        Got::Text(message.to_string())
    }

    fn json_of(message: &Got) -> Value {
        let Got::Text(message) = message else { panic!("GPT-Live takes JSON only") };
        serde_json::from_str(message).unwrap()
    }

    /// GPT-Live as its documentation shows it. The first sound is a person who asks for the light.
    fn answers(message: &Got) -> Vec<Got> {
        static SOUNDS: AtomicU64 = AtomicU64::new(0);
        let message = json_of(message);
        let words = |kind: &str, delta: &str, end: u64| {
            tells(json!({ "type": format!("session.{kind}_transcript.delta"), "delta": delta,
                "start_ms": end - 200, "end_ms": end }))
        };
        let sound = |pcm: &[i16]| tells(json!({ "type": "session.output_audio.delta", "delta": written(pcm) }));
        match message["type"].as_str().unwrap() {
            // It sounds from the first second on: with zeros.
            "session.start" => {
                vec![tells(json!({ "type": "session.started", "session": { "id": "s1" } })), sound(&[0; 2_400])]
            }
            "session.input_audio.append" if SOUNDS.fetch_add(1, Ordering::SeqCst) == 0 => vec![
                words("input", "Включи", 400),
                tells(json!({ "type": "session.delegation.created", "offset_ms": 1000,
                    "delegation": { "id": "item_1", "type": "delegation", "target": "client" } })),
                words("input", " свет.", 900),
            ],
            "session.commentary.append" => vec![
                tells(json!({ "type": "session.commentary.appended", "client_event_id": message["event_id"] })),
                sound(&[0; 2_400]),
                sound(&[100, 200, 300]),
                sound(&[0; 2_400]),
                words("output", "Свет горит.", 2_000),
            ],
            _ => Vec::new(),
        }
    }

    #[tokio::test]
    async fn a_talk_goes_as_openai_documents_it() {
        let service = line_service(answers).await;
        let mut talk = Talk::with(Arc::new(live(&service.url)), crate::test_http(), start());
        // Two tenths of a second, said before the line is open.
        talk.hear((0..3_200).collect());
        assert_eq!(talk.next().await, Some(Event::Ready));
        assert_eq!(talk.next().await, Some(Event::Heard("Включи".into())));
        assert_eq!(talk.next().await, Some(Event::Heard(" свет.".into())));
        let request = Request { id: "item_1".into(), words: "Включи свет.".into(), reading: None };
        assert_eq!(talk.next().await, Some(Event::Asks(request)));
        talk.answer("item_1", "Свет на кухне горит.", true);
        talk.answer("item_1", "Лампа «Кухня»: 80 %", false);
        talk.answered("item_1");
        // Of its three pieces one is speech.
        assert_eq!(talk.next().await, Some(Event::Sound(vec![100, 200, 300])));
        assert_eq!(talk.next().await, Some(Event::Says("Свет горит.".into())));
        talk.knows("The home said: чайник вскипел.");
        talk.hush();
        drop(talk);
        service.until(|lines| lines[0].closed).await;

        let line = &service.lines()[0];
        assert_eq!(line.path, "/v1/live/sessions");
        assert_eq!(line.headers["authorization"], "Bearer test-key");
        let messages: Vec<Value> = line.messages.iter().map(json_of).collect();
        let session = &messages[0]["session"];
        assert_eq!(messages[0]["type"], "session.start");
        assert_eq!(session["model"], MODEL);
        assert_eq!(session["audio"]["format"], json!({ "type": "audio/pcm", "rate": 24_000 }));
        assert_eq!(session["audio"]["output"]["voice"], "marin");
        assert_eq!(session["delegation"], json!({ "type": "client", "acknowledgement_delay_ms": 800 }));
        assert_eq!(session["input"][0]["content"], json!([{ "type": "input_text", "text": "Привет" }]));
        assert_eq!(session["input"][1]["role"], "assistant");
        assert_eq!(session["input"][1]["content"], json!([{ "type": "output_text", "text": "Привет!" }]));
        let told = session["instructions"].as_str().unwrap();
        assert!(told.contains("Your name is Deevi.") && told.contains("speak Russian"), "{told}");
        assert!(told.contains("delegate it to the backend"), "{told}");

        // A tenth of a second at 24 kHz in a message.
        let sounds: Vec<_> = messages.iter().filter(|one| one["type"] == "session.input_audio.append").collect();
        assert_eq!(sounds.len(), 2);
        assert_eq!(samples_of(&sounds[0]["audio"]).len(), 2_400);
        let texts = |kind: &str| -> Vec<(Value, Value)> {
            let kind = format!("session.{kind}.append");
            let ours = messages.iter().filter(|one| one["type"] == kind.as_str());
            ours.map(|one| (one["delegation_id"].clone(), one["content"].clone())).collect()
        };
        assert_eq!(texts("commentary"), [(json!("item_1"), json!("Свет на кухне горит."))]);
        assert_eq!(
            texts("thinking"),
            [(json!("item_1"), json!("Лампа «Кухня»: 80 %")), (Value::Null, json!("The home said: чайник вскипел."))]
        );
        assert_eq!(texts("instructions"), [(Value::Null, json!(HUSH))]);
        assert_eq!(messages.last().unwrap()["type"], "session.close");
    }

    #[tokio::test]
    async fn a_talk_it_does_not_take_is_over_and_says_why() {
        let service = line_service(|_| {
            vec![tells(json!({ "type": "error", "error": { "type": "invalid_request_error",
                "code": "invalid_model", "message": "No such model." } }))]
        })
        .await;
        let mut talk = Talk::with(Arc::new(live(&service.url)), crate::test_http(), Start::default());
        assert_eq!(talk.next().await, Some(Event::Over("OpenAI: invalid_model No such model.".into())));
        assert_eq!(talk.next().await, None);
    }

    #[test]
    fn a_long_answer_goes_in_pieces_and_none_of_it_is_lost() {
        assert_eq!(pieces(" Да. "), ["Да."]);
        assert!(pieces("  ").is_empty());
        let sentence = "Сегодня на небе ни одного облака, и к вечеру станет ещё теплее. ";
        let text = sentence.repeat(40);
        let cut = pieces(&text);
        assert!(cut.len() > 2 && cut.iter().all(|piece| piece.chars().count() <= AT_ONCE && piece.ends_with('.')));
        assert_eq!(cut.join(" "), text.trim());
        // No sentence and no space to cut at.
        let solid = "я".repeat(2_000);
        assert_eq!(pieces(&solid).concat(), solid);
    }
}
