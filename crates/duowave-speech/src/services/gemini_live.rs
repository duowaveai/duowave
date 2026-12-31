//! Gemini's live talk, by the same Live API that hears for us (gemini_hearing.rs): `gemini-live-1` hears and speaks, and
//! asks DuoWave by the one function it has (aistudio.google.com/docs: «Live API», «Capabilities», «Tools», «Session
//! management», and its reference, read on 29.12.2026). Tried with a key on 29.12.2026.
//!
//! - The key goes in the address, as for the hearing: no address of this line may get into a log or an error.
//! - The function does not hold the talk up (`NON_BLOCKING`): the model may speak while DuoWave thinks. A call takes one
//!   answer. It goes when all of the answer is there, or some time after its first phrase; what comes after that goes as
//!   text.
//! - Where the voice stands in the setup is not shown in the documentation for a WebSocket. It is put where the reference
//!   has it for the other models, in `generationConfig`, and it is taken from there.
//! - The person's words come late, together with the beginning of the model's own answer to them.

use std::time::Duration;

use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use super::gemini_hearing::METHOD;
use super::line::RATE;
use super::live::{before, instructions, samples_of, written, LiveConfig, Start, Talks, Told};

/// When Google retires it, this is the line to change.
pub const MODEL: &str = "gemini-live-1";

const FUNCTION: &str = "ask_duowave";
/// How long the phrases of an answer are gathered. A short answer is whole by then, and a long one is not waited for.
const GATHERS: Duration = Duration::from_millis(2_000);

const HANDS: &str =
    "To hand something over, call the function ask_duowave with what the person wants. Keep talking to \
                     them while it works, its answer comes later.";

pub struct GeminiLive {
    url: String,
    key: String,
    model: String,
    voice: String,
}

impl GeminiLive {
    pub fn new(config: &LiveConfig) -> GeminiLive {
        let url = config.base_url.trim_end_matches('/').trim_end_matches("/v1beta");
        GeminiLive {
            url: format!("{url}/{METHOD}"),
            key: config.api_key.clone(),
            model: config.model.clone(),
            voice: config.voice.clone(),
        }
    }
}

fn message(body: Value) -> Message {
    Message::text(body.to_string())
}

/// A text of ours that is not to be answered.
fn aside(text: &str) -> Vec<Message> {
    let turn = json!({ "role": "user", "parts": [{ "text": text }] });
    vec![message(json!({ "clientContent": { "turns": [turn], "turnComplete": false } }))]
}

impl Talks for GeminiLive {
    fn who(&self) -> &'static str {
        "Gemini"
    }

    fn opens(&self, http: &reqwest::Client) -> reqwest::RequestBuilder {
        http.get(&self.url).query(&[("key", &self.key)])
    }

    fn begins(&self, start: &Start) -> Message {
        let mut told = instructions(start, HANDS);
        // This model takes a person's messages only, so what was said before goes here.
        if !start.before.is_empty() {
            told += &format!("\n\nSaid just before:\n{}", before(start));
        }
        let request = "What the person wants, in their own words and language, with all it needs to be understood by \
                       itself.";
        message(json!({
            "setup": {
                "model": format!("models/{}", self.model),
                "generationConfig": {
                    "responseModalities": ["AUDIO"],
                    "speechConfig": { "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": self.voice } } },
                },
                "systemInstruction": { "parts": [{ "text": told }] },
                "tools": [{ "functionDeclarations": [{
                    "name": FUNCTION,
                    "description": "Gives a request of the person to DuoWave and brings its answer.",
                    "behavior": "NON_BLOCKING",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": { "request": { "type": "STRING", "description": request } },
                        "required": ["request"],
                    },
                }] }],
                "inputAudioTranscription": {},
                "outputAudioTranscription": {},
                // Without it a talk ends after fifteen minutes of sound.
                "contextWindowCompression": { "slidingWindow": {} },
            },
        }))
    }

    /// A connection lives about an hour, and `goAway` comes three minutes before its end.
    fn lasts(&self) -> Duration {
        Duration::from_secs(55 * 60)
    }

    fn gathers(&self) -> Option<Duration> {
        Some(GATHERS)
    }

    /// «A clientContent message interrupts current generation.»
    fn learns_in_silence(&self) -> bool {
        true
    }

    fn sound(&self, pcm: &[i16]) -> Message {
        let audio = json!({ "data": written(pcm), "mimeType": format!("audio/pcm;rate={RATE}") });
        message(json!({ "realtimeInput": { "audio": audio } }))
    }

    fn answer(&self, ask: &str, say: &str, know: &str, first: bool) -> Vec<Message> {
        let known = |know: &str| format!("Know it and do not say it: {know}");
        if first {
            let (result, scheduling) = match (say.is_empty(), know.is_empty()) {
                (true, _) => (known(know), "SILENT"),
                (false, true) => (say.to_string(), "WHEN_IDLE"),
                (false, false) => (format!("{say}\n\n{}", known(know)), "WHEN_IDLE"),
            };
            let answer =
                json!({ "id": ask, "name": FUNCTION, "response": { "result": result }, "scheduling": scheduling });
            return vec![message(json!({ "toolResponse": { "functionResponses": [answer] } }))];
        }
        let mut messages = Vec::new();
        if !say.is_empty() {
            let more = format!("DuoWave, not the person. More of its answer, say it: {say}");
            messages.push(message(json!({ "realtimeInput": { "text": more } })));
        }
        if !know.is_empty() {
            messages.extend(aside(&format!("DuoWave, not the person. {}", known(know))));
        }
        messages
    }

    fn knows(&self, words: &str) -> Vec<Message> {
        aside(&format!("DuoWave, not the person. Know it and do not say it: {words}"))
    }

    fn hushes(&self) -> Vec<Message> {
        aside("DuoWave, not the person. The person has stopped you: be silent and wait until they speak.")
    }

    fn tells(&self, message: &Value) -> Vec<Told> {
        let mut told = Vec::new();
        if message.get("setupComplete").is_some() {
            told.push(Told::Ready(None));
        }
        let content = &message["serverContent"];
        let words = |name: &str| content[name]["text"].as_str().filter(|text| !text.is_empty()).map(str::to_string);
        told.extend(words("inputTranscription").map(|words| Told::Heard(words, None)));
        told.extend(words("outputTranscription").map(Told::Says));
        let parts = content.pointer("/modelTurn/parts").and_then(Value::as_array).into_iter().flatten();
        let sounds = parts.map(|part| samples_of(&part["inlineData"]["data"])).filter(|sound| !sound.is_empty());
        told.extend(sounds.map(Told::Sound));
        if content["interrupted"] == true {
            told.push(Told::Interrupted);
        }
        if content["turnComplete"] == true {
            told.push(Told::Silent);
        }
        let calls = message.pointer("/toolCall/functionCalls").and_then(Value::as_array).into_iter().flatten();
        told.extend(calls.filter_map(|call| {
            let reading = call["args"]["request"].as_str().map(str::to_string);
            Some(Told::Asks { id: call["id"].as_str()?.to_string(), reading, at: None })
        }));
        if let Some(ids) = message.pointer("/toolCallCancellation/ids").and_then(Value::as_array) {
            told.push(Told::Forgets(ids.iter().filter_map(|id| id.as_str().map(str::to_string)).collect()));
        }
        if message.get("goAway").is_some() {
            told.push(Told::Leaves);
        }
        told
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::live::{Event, Exchange, Request, Talk};
    use super::super::pretend::{line_service, Got};
    use super::*;

    fn live(url: &str) -> GeminiLive {
        GeminiLive::new(&LiveConfig {
            base_url: format!("{url}/v1beta"),
            api_key: "test-key".into(),
            model: MODEL.into(),
            voice: "Kore".into(),
        })
    }

    fn tells(message: Value) -> Got {
        // Its JSON comes in binary messages.
        Got::Binary(message.to_string().into_bytes())
    }

    fn json_of(message: &Got) -> Value {
        let Got::Text(message) = message else { panic!("Gemini takes JSON only") };
        serde_json::from_str(message).unwrap()
    }

    /// Gemini as its documentation shows it: a call for the first sound, its voice for an answer.
    fn answers(message: &Got) -> Vec<Got> {
        let message = json_of(message);
        let content = |body: Value| tells(json!({ "serverContent": body }));
        if message.get("setup").is_some() {
            return vec![tells(json!({ "setupComplete": {} }))];
        }
        if message.pointer("/realtimeInput/audio").is_some() {
            return vec![
                content(json!({ "inputTranscription": { "text": "Включи" } })),
                content(json!({ "inputTranscription": { "text": "свет." } })),
                tells(json!({ "toolCall": { "functionCalls": [{ "id": "c1", "name": FUNCTION,
                    "args": { "request": "Включить свет на кухне" } }] } })),
            ];
        }
        if message.get("toolResponse").is_none() {
            return Vec::new();
        }
        vec![
            content(json!({ "modelTurn": { "parts": [{ "inlineData": { "data": written(&[1, 2, 3]) } }] },
                "outputTranscription": { "text": "Свет горит." } })),
            content(json!({ "generationComplete": true })),
            content(json!({ "turnComplete": true })),
        ]
    }

    #[tokio::test]
    async fn a_talk_goes_as_gemini_documents_it() {
        let service = line_service(answers).await;
        let before = vec![Exchange { person: "Привет".into(), answer: "Привет!".into() }];
        let start = Start { character: "Your name is Deevi.".into(), language: "uk".into(), before };
        let mut talk = Talk::with(Arc::new(live(&service.url)), crate::test_http(), start);
        assert_eq!(talk.next().await, Some(Event::Ready));
        talk.hear((0..1_600).collect());
        assert_eq!(talk.next().await, Some(Event::Heard("Включи".into())));
        assert_eq!(talk.next().await, Some(Event::Heard(" свет.".into())), "it does not write the space");
        let request =
            Request {
                id: "c1".into(), words: "Включи свет.".into(), reading: Some("Включить свет на кухне".into())
            };
        assert_eq!(talk.next().await, Some(Event::Asks(request)));
        // Two phrases of an answer go as one: a call takes no more.
        talk.answer("c1", "Свет горит.", true);
        talk.answer("c1", "Что-нибудь ещё?", true);
        talk.knows("чайник вскипел");
        talk.answered("c1");
        assert_eq!(talk.next().await, Some(Event::Says("Свет горит.".into())));
        assert_eq!(talk.next().await, Some(Event::Sound(vec![1, 2, 3])));
        drop(talk);
        service.until(|lines| lines[0].closed).await;

        let line = &service.lines()[0];
        assert_eq!(line.path, format!("/{METHOD}?key=test-key"));
        let messages: Vec<Value> = line.messages.iter().map(json_of).collect();
        let setup = &messages[0]["setup"];
        assert_eq!(setup["model"], "models/gemini-live-1");
        assert_eq!(setup["generationConfig"]["responseModalities"], json!(["AUDIO"]));
        let voice = &setup["generationConfig"]["speechConfig"]["voiceConfig"]["prebuiltVoiceConfig"]["voiceName"];
        assert_eq!(voice, "Kore");
        assert_eq!(setup["tools"][0]["functionDeclarations"][0]["name"], FUNCTION);
        assert!(setup.pointer("/generationConfig/thinkingConfig").is_none(), "an answer has its `scheduling` then");
        let told = setup["systemInstruction"]["parts"][0]["text"].as_str().unwrap();
        assert!(told.contains("speak Ukrainian") && told.contains("call the function ask_duowave"), "{told}");
        assert!(told.ends_with("The person: Привет\nYou: Привет!"), "{told}");
        assert_eq!(messages[1]["realtimeInput"]["audio"]["mimeType"], "audio/pcm;rate=16000");
        let answers: Vec<_> = messages.iter().filter_map(|one| one.get("toolResponse")).collect();
        assert_eq!(
            answers,
            [&json!({ "functionResponses": [{ "id": "c1", "name": FUNCTION, "scheduling": "WHEN_IDLE",
                "response": { "result": "Свет горит. Что-нибудь ещё?" } }] })]
        );
        let known = messages.iter().find_map(|one| one.get("clientContent")).expect("what it is to know");
        assert_eq!(known["turnComplete"], false);
    }

    #[tokio::test]
    async fn a_person_who_speaks_over_it_is_told_and_a_wrong_key_too_without_the_key() {
        let service = line_service(|message| match json_of(message).get("setup") {
            Some(_) => vec![tells(json!({ "setupComplete": {} }))],
            None => vec![tells(json!({ "serverContent": { "interrupted": true } })), Got::Close(1008, "Bye.")],
        })
        .await;
        let mut talk = Talk::with(Arc::new(live(&service.url)), crate::test_http(), Start::default());
        assert_eq!(talk.next().await, Some(Event::Ready));
        talk.hear(vec![0; 1_600]);
        assert_eq!(talk.next().await, Some(Event::Interrupted));
        assert_eq!(talk.next().await, Some(Event::Over("Gemini hung up: 1008 Bye.".into())));
        let nobody = Talk::with(Arc::new(live("http://127.0.0.1:9")), crate::test_http(), Start::default());
        let (mut talk, why) = (nobody, "it is told why");
        let Some(Event::Over(told)) = talk.next().await else { panic!("{why}") };
        assert!(!told.contains("test-key"), "{told}");
    }

    #[test]
    fn what_there_is_nothing_to_say_to_stays_unsaid() {
        let live = live("http://localhost");
        let text = |messages: Vec<Message>| -> Vec<Value> {
            messages.iter().map(|one| serde_json::from_str(one.to_text().unwrap()).unwrap()).collect()
        };
        let silent = text(live.answer("c1", "", "Done.", true));
        assert_eq!(silent[0]["toolResponse"]["functionResponses"][0]["scheduling"], "SILENT");
        // The call has its answer already: more of it goes as text.
        let more = text(live.answer("c1", "И ещё одно.", "Показано на экране.", false));
        assert!(more[0]["realtimeInput"]["text"].as_str().unwrap().ends_with("say it: И ещё одно."));
        assert_eq!(more[1]["clientContent"]["turnComplete"], false);
    }
}
