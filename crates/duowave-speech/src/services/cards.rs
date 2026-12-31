//! The services outside the home that hear and speak for it, a card each (docs/plans/audio-providers.md, stage 2).
//!
//! A card is all that the setting, the screens and «Выход в интернет» know of a service: whose key it takes, what it
//! hears and speaks with, how long a model still works. One that takes a phrase by the common request needs nothing
//! more. One with a form of its own names its file. A new service is a card here, and its name stands nowhere else.
//!
//! Not here: DuoWave by subscription (its address, model and voices come from the account) and an address of one's own.

use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::line::Lines;
use super::live::{LiveConfig, Talks};
use super::{
    elevenlabs_hearing, elevenlabs_voice, gemini_hearing, gemini_live, gemini_voice, openai_live, openai_voice,
};
use super::{soniox_hearing, soniox_voice, Hears, Says};
use crate::asr::AsrConfig;
use crate::tts::own_speech::OwnSpeechConfig;

pub struct Card {
    /// As the setting and the panel name it.
    pub id: &'static str,
    pub title: &'static str,
    pub key: Key,
    pub hearing: Option<Hearing>,
    pub voice: Option<Voice>,
    /// A model of its that talks with a person by itself, while DuoWave thinks.
    pub live: Option<Live>,
    /// What a person is to know before they give it a key, in their language.
    pub note: Option<fn() -> String>,
}

/// What a person is to know of a service before they give it a key. The program words it in their language ([`word_by`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    /// Gemini's free level: what Google does with what it is sent, and how little a day holds.
    GeminiFreeLevel,
}

static WORDS: OnceLock<fn(Note) -> String> = OnceLock::new();

/// The program's words for the notes: a card is one for the whole program, so its words are too. The first call counts;
/// until then a note is in English.
pub fn word_by(words: fn(Note) -> String) {
    let _ = WORDS.set(words);
}

impl Note {
    fn words(self) -> String {
        match WORDS.get() {
            Some(words) => words(self),
            None => self.english().to_string(),
        }
    }

    fn english(self) -> &'static str {
        match self {
            Note::GeminiFreeLevel => {
                "On the free tier Google uses this data to improve its products, and the voice says about ten \
                 phrases a day. About twenty live calls a day are possible."
            }
        }
    }
}

/// The key a service is asked with.
pub struct Key {
    /// Its name in the safe.
    pub at: &'static str,
    /// It is the one «Мышление» has for the same service.
    pub shared: bool,
    /// Where a person gets one.
    pub page: &'static str,
    /// How it begins, where that tells it from another service's. Google gives keys of two kinds.
    pub begins: &'static [&'static str],
    /// The header it goes in. None: `Authorization: Bearer`.
    pub header: Option<&'static str>,
    /// An address that answers with success only to a key that is good.
    pub check: &'static str,
}

/// A service's hearing.
pub struct Hearing {
    pub url: &'static str,
    /// It hears a phrase while it is said: the sound goes out as it comes, not once the phrase is over.
    pub live: bool,
    /// The first hears while nobody named one.
    pub models: &'static [&'static str],
    pub stops: &'static [Stops],
    /// Dollars for an hour of sound, as the service names it.
    pub hour: Option<f64>,
    /// Its form, when it is not the common one.
    pub own: Option<OwnHearing>,
}

pub type OwnHearing = fn(&AsrConfig, &reqwest::Client) -> Arc<dyn Hears>;

/// A service's voice.
pub struct Voice {
    pub url: &'static str,
    /// The first speaks while nobody named one.
    pub models: &'static [&'static str],
    pub stops: &'static [Stops],
    /// The voice that speaks while nobody chose one.
    pub voice: &'static str,
    /// The voices we know. They stand in while the service's own list is not read; empty: only the list tells.
    pub voices: &'static [&'static str],
    /// A woman's voice or a man's, by what the service's papers say where its list does not.
    pub sex: fn(&str) -> Option<Sex>,
    pub list: Option<List>,
    /// What the common form is asked for: `opus` goes to a speaker as it came, `wav` where the service has no Opus.
    pub format: &'static str,
    /// How long one phrase may take.
    pub timeout_ms: u64,
    pub hour: Option<f64>,
    /// Its form. None from it: this model takes the common one.
    pub own: Option<OwnVoice>,
}

pub type OwnVoice = fn(&OwnSpeechConfig, &reqwest::Client) -> Option<Arc<dyn Says>>;

/// A service's live model.
pub struct Live {
    pub url: &'static str,
    /// The first talks while nobody named one.
    pub models: &'static [&'static str],
    pub stops: &'static [Stops],
    /// The voice that speaks while nobody chose one.
    pub voice: &'static str,
    pub voices: &'static [&'static str],
    /// Dollars for an hour of talk, at most.
    pub hour: Option<f64>,
    pub own: OwnLive,
}

pub type OwnLive = fn(&LiveConfig) -> Arc<dyn Talks>;

/// Where a service lists its voices, asked with its key.
pub struct List {
    pub url: fn(&str) -> String,
    /// The voices of a model in the answer.
    pub read: fn(&Value, &str) -> Vec<NamedVoice>,
}

/// Whose voice it sounds like, only where the service or the model says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sex {
    Female,
    Male,
}

impl Sex {
    /// As a service's list writes it.
    fn read(value: &Value) -> Option<Sex> {
        match value.as_str()?.trim().to_ascii_lowercase().as_str() {
            "female" => Some(Sex::Female),
            "male" => Some(Sex::Male),
            _ => None,
        }
    }
}

/// A voice as a service lists it: its own name of it, the one to show, and what the service says of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NamedVoice {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sex: Option<Sex>,
    /// The service's own words, in English.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
}

/// A service's words of a voice are cut to this many characters: they stand in a row of a list.
const ABOUT_MOST: usize = 160;

impl NamedVoice {
    /// A voice that has one name for all.
    pub fn of(id: &str) -> NamedVoice {
        NamedVoice { id: id.into(), title: id.into(), sex: None, about: None }
    }

    fn told(self, sex: &Value, about: &Value) -> NamedVoice {
        let about: String = about.as_str().unwrap_or_default().trim().chars().take(ABOUT_MOST).collect();
        NamedVoice { sex: Sex::read(sex), about: Some(about).filter(|about| !about.is_empty()), ..self }
    }
}

/// A model that its service turns off.
pub struct Stops {
    pub model: &'static str,
    /// The first day it does not work, `2027-02-26`.
    pub on: &'static str,
}

/// A phrase from a cloud takes longer than one from home.
pub const VOICE_TIMEOUT_MS: u64 = 15_000;

/// Where a request to a service goes: to its own address. A debug build sends them all to a pretend service while
/// `DUOWAVE_PRETEND_SPEECH` names it (scripts/dev/pretend-voice.mjs), each with its host in the path, so that a live talk
/// is tried on a phone with no key and no money. The other builds know of no such address.
pub fn asked_at(url: &str) -> String {
    let pretend = std::env::var("DUOWAVE_PRETEND_SPEECH").ok().filter(|_| cfg!(debug_assertions));
    asked_by(pretend.as_deref(), url)
}

fn asked_by(pretend: Option<&str>, url: &str) -> String {
    match (pretend, url.strip_prefix("https://")) {
        (Some(pretend), Some(place)) => format!("{}/{place}", pretend.trim_end_matches('/')),
        _ => url.to_string(),
    }
}

pub const CARDS: &[Card] = &[
    Card {
        id: "openai",
        title: "OpenAI",
        key: Key {
            at: "llm:openai:key",
            shared: true,
            page: "https://platform.openai.com/api-keys",
            begins: &["sk-"],
            header: None,
            check: "https://api.openai.com/v1/models",
        },
        hearing: Some(Hearing {
            url: "https://api.openai.com/v1",
            live: false,
            models: &["gpt-transcribe"],
            stops: &[
                Stops { model: "gpt-4o-mini-transcribe-2025-03-20", on: "2027-01-20" },
                Stops { model: "gpt-4o-mini-transcribe-2025-12-15", on: "2027-02-26" },
                Stops { model: "gpt-4o-mini-transcribe", on: "2027-02-26" },
                Stops { model: "gpt-4o-transcribe", on: "2027-02-26" },
                Stops { model: "whisper-1", on: "2027-02-26" },
            ],
            hour: Some(0.27),
            own: None,
        }),
        voice: Some(Voice {
            url: "https://api.openai.com/v1",
            models: &[openai_voice::MODEL],
            stops: &[
                Stops { model: "gpt-4o-mini-tts", on: "2027-01-06" },
                Stops { model: "tts-1", on: "2027-01-06" },
                Stops { model: "tts-1-hd", on: "2027-01-06" },
            ],
            voice: openai_voice::VOICE,
            voices: openai_voice::VOICES,
            sex: |_| None,
            list: None,
            format: "opus",
            timeout_ms: openai_voice::TIMEOUT_MS,
            hour: Some(1.54),
            own: Some(|config, http| match openai_voice::serves(&config.model) {
                true => Some(Arc::new(openai_voice::OpenAiVoice::new(config, http.clone()))),
                false => None,
            }),
        }),
        live: Some(Live {
            url: "https://api.openai.com/v1",
            models: &[openai_live::MODEL],
            stops: &[],
            voice: openai_live::VOICE,
            voices: openai_live::VOICES,
            hour: Some(3.00),
            own: |config| Arc::new(openai_live::OpenAiLive::new(config)),
        }),
        note: None,
    },
    Card {
        id: "openrouter",
        title: "OpenRouter",
        key: Key {
            at: "llm:openrouter:key",
            shared: true,
            page: "https://openrouter.ai/settings/keys",
            begins: &["sk-or-"],
            header: None,
            // Its list of models answers to anybody.
            check: "https://openrouter.ai/api/v1/key",
        },
        hearing: Some(Hearing {
            url: "https://openrouter.ai/api/v1",
            live: false,
            models: &["openai/gpt-transcribe", "openai/whisper-large-v3-turbo", "google/gemini-3.5-transcribe"],
            stops: &[],
            hour: None,
            own: None,
        }),
        voice: Some(Voice {
            url: "https://openrouter.ai/api/v1",
            models: &["google/gemini-3.8-flash-lite-tts", "google/gemini-3.8-flash-tts"],
            stops: &[],
            voice: gemini_voice::VOICE,
            voices: gemini_voice::VOICES,
            sex: gemini_voice::sex,
            list: Some(List {
                url: |model| format!("https://openrouter.ai/api/v1/audio/speech/models/{model}"),
                read: |answer, _| {
                    let kinds = answer["output_modalities"].as_array().into_iter().flatten();
                    let voices =
                        kinds.filter_map(|kind| kind.pointer("/supported_parameters/voice/values")?.as_array());
                    voices.flatten().filter_map(Value::as_str).map(NamedVoice::of).collect()
                },
            }),
            // Read in its list on 29.12.2026: Gemini's voices give WAV there, no voice of OpenAI is offered.
            format: "wav",
            timeout_ms: VOICE_TIMEOUT_MS,
            hour: None,
            own: None,
        }),
        live: None,
        note: None,
    },
    Card {
        id: "gemini",
        title: "Gemini",
        key: Key {
            at: "llm:gemini:key",
            shared: true,
            page: "https://aistudio.google.com/apikey",
            begins: &["AIza", "AQ."],
            header: Some("x-goog-api-key"),
            check: "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1",
        },
        hearing: Some(Hearing {
            url: gemini_voice::URL,
            live: true,
            models: &[gemini_hearing::MODEL],
            stops: &[],
            hour: Some(0.38),
            own: Some(|config, http| Arc::new(Lines::new(gemini_hearing::GeminiHearing::new(config), http.clone()))),
        }),
        voice: Some(Voice {
            url: gemini_voice::URL,
            models: gemini_voice::MODELS,
            stops: &[],
            voice: gemini_voice::VOICE,
            voices: gemini_voice::VOICES,
            sex: gemini_voice::sex,
            list: None,
            format: "wav",
            timeout_ms: VOICE_TIMEOUT_MS,
            hour: None,
            own: Some(|config, http| Some(Arc::new(gemini_voice::GeminiVoice::new(config, http.clone())))),
        }),
        live: Some(Live {
            url: gemini_voice::URL,
            models: &[gemini_live::MODEL],
            stops: &[],
            voice: gemini_voice::VOICE,
            voices: gemini_voice::VOICES,
            hour: Some(1.38),
            own: |config| Arc::new(gemini_live::GeminiLive::new(config)),
        }),
        note: Some(|| Note::GeminiFreeLevel.words()),
    },
    Card {
        id: "elevenlabs",
        title: "ElevenLabs",
        key: Key {
            // The one the apps' voices have (duowave-pc, capabilities/voices.rs).
            at: "voice:elevenlabs:key",
            shared: false,
            page: "https://elevenlabs.io/app/settings/api-keys",
            begins: &["sk_"],
            header: Some("xi-api-key"),
            check: "https://api.elevenlabs.io/v2/voices?page_size=1",
        },
        hearing: Some(Hearing {
            url: elevenlabs_voice::URL,
            live: false,
            models: &[elevenlabs_hearing::MODEL],
            stops: &[],
            hour: None,
            own: Some(|config, http| Arc::new(elevenlabs_hearing::ElevenLabsHearing::new(config, http.clone()))),
        }),
        voice: Some(Voice {
            url: elevenlabs_voice::URL,
            models: elevenlabs_voice::MODELS,
            stops: &[],
            voice: elevenlabs_voice::VOICE,
            // A voice is an id there, and every account has voices of its own.
            voices: &[],
            sex: |_| None,
            list: Some(List {
                url: |_| "https://api.elevenlabs.io/v2/voices?page_size=100".into(),
                read: |answer, _| {
                    let voices = answer["voices"].as_array().into_iter().flatten();
                    let named = voices.filter_map(|voice| {
                        let id = voice["voice_id"].as_str()?;
                        let title = voice["name"].as_str().unwrap_or(id).to_string();
                        let named = NamedVoice { title, ..NamedVoice::of(id) };
                        Some(named.told(&voice["labels"]["gender"], &voice["description"]))
                    });
                    named.collect()
                },
            }),
            format: "wav",
            timeout_ms: VOICE_TIMEOUT_MS,
            hour: None,
            own: Some(|config, http| Some(Arc::new(elevenlabs_voice::ElevenLabsVoice::new(config, http.clone())))),
        }),
        live: None,
        note: None,
    },
    Card {
        id: "soniox",
        title: "Soniox",
        key: Key {
            at: "speech:soniox:key",
            shared: false,
            page: "https://console.soniox.com",
            begins: &[],
            header: None,
            check: "https://api.soniox.com/v1/tts-models",
        },
        hearing: Some(Hearing {
            url: soniox_hearing::URL,
            live: true,
            models: &[soniox_hearing::MODEL],
            stops: &[],
            // It counts the time the line is open.
            hour: Some(0.12),
            own: Some(|config, http| Arc::new(Lines::new(soniox_hearing::SonioxHearing::new(config), http.clone()))),
        }),
        voice: Some(Voice {
            url: soniox_voice::URL,
            models: soniox_voice::MODELS,
            stops: &[],
            voice: soniox_voice::VOICE,
            voices: soniox_voice::VOICES,
            sex: |_| None,
            list: Some(List {
                url: |_| "https://api.soniox.com/v1/tts-models".into(),
                read: |answer, model| {
                    let models = answer["models"].as_array().into_iter().flatten();
                    let ours = models.filter(|one| one["id"] == model || one["aliased_model_id"] == model);
                    let voices = ours.flat_map(|one| one["voices"].as_array().into_iter().flatten());
                    let named = voices.filter_map(|voice| {
                        Some(NamedVoice::of(voice["id"].as_str()?).told(&voice["gender"], &voice["description"]))
                    });
                    named.collect()
                },
            }),
            format: "wav",
            timeout_ms: VOICE_TIMEOUT_MS,
            hour: Some(0.70),
            own: Some(|config, http| Some(Arc::new(soniox_voice::SonioxVoice::new(config, http.clone())))),
        }),
        live: None,
        note: None,
    },
    Card {
        id: "groq",
        title: "Groq",
        key: Key {
            at: "llm:groq:key",
            shared: true,
            page: "https://console.groq.com/keys",
            begins: &["gsk_"],
            header: None,
            check: "https://api.groq.com/openai/v1/models",
        },
        hearing: Some(Hearing {
            url: "https://api.groq.com/openai/v1",
            live: false,
            models: &["whisper-large-v3-turbo", "whisper-large-v3"],
            stops: &[],
            hour: Some(0.04),
            own: None,
        }),
        // Its voices speak English and Arabic only.
        voice: None,
        live: None,
        note: None,
    },
    Card {
        id: "mistral",
        title: "Mistral",
        key: Key {
            at: "llm:mistral:key",
            shared: true,
            page: "https://console.mistral.ai/api-keys",
            begins: &[],
            header: None,
            check: "https://api.mistral.ai/v1/models",
        },
        hearing: Some(Hearing {
            url: "https://api.mistral.ai/v1",
            live: false,
            models: &["voxtral-mini-transcribe-3", "voxtral-small-transcribe-3"],
            stops: &[],
            hour: None,
            own: None,
        }),
        voice: None,
        live: None,
        note: None,
    },
];

/// Who serves a part, as the setting keeps it: a card's id, or one of the three below. An id this version does not know
/// (a newer one wrote it) stays as it is and serves nothing, and the other part of the setting is read all the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Service(Cow<'static, str>);

impl Service {
    /// DuoWave by subscription: the key of «Мозг», the rest from the account.
    pub const DUOWAVE: Service = Service(Cow::Borrowed("duowave"));
    /// An address of one's own in the common form.
    pub const CUSTOM: Service = Service(Cow::Borrowed("custom"));
    pub const OFF: Service = Service(Cow::Borrowed("off"));

    pub fn id(&self) -> &str {
        &self.0
    }

    pub fn card(&self) -> Option<&'static Card> {
        CARDS.iter().find(|card| card.id == self.0)
    }

    /// The name people know it by. One's own address and «off» have none: the screens word them.
    pub fn title(&self) -> &str {
        match self.card() {
            Some(card) => card.title,
            None if *self == Service::DUOWAVE => "DuoWave",
            None => &self.0,
        }
    }
}

impl Card {
    pub fn service(&self) -> Service {
        Service(Cow::Borrowed(self.id))
    }

    /// Every address its key goes to: «Выход в интернет» decides for all of them at once.
    pub fn addresses(&self, base: &str) -> Vec<String> {
        vec![base.to_string(), self.key.check.to_string()]
    }
}

impl Key {
    /// A request with the key where this service wants it.
    pub fn signs(&self, request: reqwest::RequestBuilder, key: &str) -> reqwest::RequestBuilder {
        match self.header {
            Some(header) => request.header(header, key),
            None => request.bearer_auth(key),
        }
    }
}

/// The host of an address, lower case.
fn host_of(url: &str) -> Option<String> {
    url::Url::parse(url).ok()?.host_str().map(|host| host.trim_end_matches('.').to_ascii_lowercase())
}

/// The service a voice's or a hearing's address belongs to: one set up in the .env has no id.
pub fn at(url: &str) -> Option<&'static Card> {
    let host = host_of(url)?;
    let ours = |url: &str| host_of(url).is_some_and(|known| known == host);
    CARDS.iter().find(|card| {
        card.hearing.as_ref().is_some_and(|hearing| ours(hearing.url))
            || card.voice.as_ref().is_some_and(|voice| ours(voice.url))
    })
}

/// A service that hears or speaks goes by the key kept under this name, which is «Мышление»'s too.
pub fn shares(key: &str) -> bool {
    CARDS.iter().any(|card| card.key.shared && card.key.at == key)
}

/// Whose key it is, by its beginning. None: it does not tell. Anthropic and DeepSeek neither hear nor speak, and their
/// keys begin as OpenAI's does: they are named, so that such a key does not go to OpenAI.
pub fn whose_key(key: &str) -> Option<&'static str> {
    let key = key.trim();
    if key.starts_with("sk-ant-") {
        return Some("Anthropic");
    }
    let hex = |rest: &str| rest.len() == 32 && rest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if key.strip_prefix("sk-").is_some_and(hex) {
        return Some("DeepSeek");
    }
    let fits = |card: &Card| card.key.begins.iter().filter(|begins| key.starts_with(**begins)).map(|it| it.len()).max();
    CARDS.iter().filter_map(|card| Some((fits(card)?, card.title))).max().map(|(_, title)| title)
}

/// The model that serves on a day: the one a person named while it works, else the service's own. With it, the named
/// model that is being turned off, if it is one.
pub fn model_on(
    named: Option<&str>,
    models: &'static [&'static str],
    stops: &'static [Stops],
    day: &str,
) -> (String, Option<&'static Stops>) {
    let first = models.first().copied().unwrap_or_default();
    let Some(named) = named else { return (first.to_string(), None) };
    let stops = stops.iter().find(|one| one.model == named);
    match stops {
        Some(stops) if day >= stops.on => (first.to_string(), Some(stops)),
        stops => (named.to_string(), stops),
    }
}

/// Today, `2026-12-29`, as `Stops::on` is written.
pub fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_pretend_service_stands_in_for_the_clouds_alone() {
        let live = "https://api.openai.com/v1";
        assert_eq!(asked_by(None, live), live);
        assert_eq!(asked_by(Some("http://127.0.0.1:7970/"), live), "http://127.0.0.1:7970/api.openai.com/v1");
        let home = "http://127.0.0.1:8100/v1";
        assert_eq!(asked_by(Some("http://127.0.0.1:7970"), home), home, "a server of the home's own is asked itself");
    }

    #[test]
    fn every_card_is_whole() {
        for (at, card) in CARDS.iter().enumerate() {
            assert!(CARDS[..at].iter().all(|other| other.id != card.id), "{}: one card for a service", card.id);
            assert!(card.hearing.is_some() || card.voice.is_some(), "{}", card.id);
            let named = [Service::DUOWAVE, Service::CUSTOM, Service::OFF].iter().all(|one| one.id() != card.id);
            assert!(named, "{}: the name is taken", card.id);
            let hearing = card.hearing.iter().map(|one| (one.url, one.models, one.stops));
            let voice = card.voice.iter().map(|one| (one.url, one.models, one.stops));
            let live = card.live.iter().map(|one| (one.url, one.models, one.stops));
            for (url, models, stops) in hearing.chain(voice).chain(live) {
                assert!(url.starts_with("https://") && !url.ends_with('/'), "{url}");
                assert!(!models.is_empty(), "{}: a model to begin with", card.id);
                for one in stops {
                    assert!(!models.contains(&one.model), "{} is offered and stops", one.model);
                    assert!(one.on.len() == 10 && chrono_like(one.on), "{}", one.on);
                }
            }
            if let Some(voice) = &card.voice {
                assert!(voice.voices.is_empty() || voice.voices.contains(&voice.voice), "{}", card.id);
                assert!(matches!(voice.format, "opus" | "wav"), "{}", card.id);
            }
            if let Some(live) = &card.live {
                assert!(live.voices.contains(&live.voice), "{}", card.id);
                assert_eq!(super::at(live.url).map(|one| one.id), Some(card.id), "known by its address");
            }
            assert!(card.key.page.starts_with("https://") && card.key.check.starts_with("https://"));
        }
    }

    fn chrono_like(day: &str) -> bool {
        let parts: Vec<_> = day.split('-').map(|part| part.parse::<u32>().unwrap_or(0)).collect();
        matches!(parts[..], [2026..=2100, 1..=12, 1..=31])
    }

    #[test]
    fn an_id_nobody_knows_stays_as_it_is_and_serves_nothing() {
        let service: Service = serde_json::from_value(json!("newer")).unwrap();
        assert!(service.card().is_none());
        assert_eq!((service.title(), serde_json::to_value(&service).unwrap()), ("newer", json!("newer")));
        let known: Service = serde_json::from_value(json!("openrouter")).unwrap();
        assert_eq!(known, known.card().unwrap().service());
        assert_eq!(known.title(), "OpenRouter");
    }

    #[test]
    fn a_key_is_told_by_its_beginning() {
        assert_eq!(whose_key("sk-proj-1"), Some("OpenAI"));
        assert_eq!(whose_key(" sk-or-v1-1"), Some("OpenRouter"));
        assert_eq!(whose_key("sk-ant-api03-1"), Some("Anthropic"));
        assert_eq!(whose_key(&format!("sk-{}", "0123456789abcdef".repeat(2))), Some("DeepSeek"));
        assert_eq!(whose_key("sk_1234"), Some("ElevenLabs"));
        assert_eq!(whose_key("gsk_1"), Some("Groq"));
        assert_eq!(whose_key("AIza1"), Some("Gemini"));
        assert_eq!(whose_key("AQ.Ab1"), Some("Gemini"));
        assert_eq!(whose_key("AQVN1"), None, "Yandex Cloud's");
        assert_eq!(whose_key("0123456789abcdef"), None);
    }

    #[test]
    fn a_model_that_stops_is_asked_for_until_its_day_and_never_after() {
        let hearing = Service(Cow::Borrowed("openai")).card().unwrap().hearing.as_ref().unwrap();
        let on = |named, day| {
            let (model, stops) = model_on(named, hearing.models, hearing.stops, day);
            (model, stops.map(|stops| stops.on))
        };
        assert_eq!(on(None, "2026-12-29"), ("gpt-transcribe".into(), None));
        assert_eq!(on(Some("whisper-1"), "2027-02-25"), ("whisper-1".into(), Some("2027-02-26")));
        assert_eq!(on(Some("whisper-1"), "2027-02-26"), ("gpt-transcribe".into(), Some("2027-02-26")));
        assert_eq!(on(Some("whisper-1"), "2028-01-01"), ("gpt-transcribe".into(), Some("2027-02-26")));
        assert_eq!(on(Some("of-tomorrow"), "2028-01-01"), ("of-tomorrow".into(), None));
        assert!(today().as_str() > "2026-12-01" && today().len() == 10);
    }

    #[test]
    fn a_service_is_known_by_its_address() {
        assert_eq!(at("https://api.openai.com/v1").unwrap().id, "openai");
        assert_eq!(at("https://openrouter.ai/api/v1").unwrap().id, "openrouter");
        assert_eq!(at("https://generativelanguage.googleapis.com/v1beta/").unwrap().id, "gemini");
        assert!(at("http://127.0.0.1:8090/v1").is_none() && at("no address").is_none());
    }

    #[test]
    fn the_voices_are_read_from_each_services_own_list() {
        let read = |id: &'static str, model: &str, answer: Value| {
            let voice = CARDS.iter().find(|card| card.id == id).unwrap().voice.as_ref().unwrap();
            (voice.list.as_ref().unwrap().read)(&answer, model)
        };
        let pair = |id: &str, title: &str| NamedVoice { title: title.into(), ..NamedVoice::of(id) };
        // As OpenRouter answered on 29.12.2026, shortened.
        let answer = json!({ "id": "google/gemini-3.8-flash-lite-tts", "output_modalities": [{ "type": "speech",
            "supported_parameters": { "voice": { "type": "enum", "values": ["Zephyr", "Puck"] } } }],
            "endpoints": [{ "output_modalities": [] }] });
        assert_eq!(read("openrouter", "", answer), [pair("Zephyr", "Zephyr"), pair("Puck", "Puck")]);
        assert!(read(
            "openrouter",
            "",
            json!({ "output_modalities": [{ "supported_parameters": {
            "voice": { "type": "unknown" } } }] })
        )
        .is_empty());
        let answer = json!({ "voices": [{ "voice_id": "JBF", "name": "George", "labels": { "gender": "Male" },
            "description": " Warm and calm. " }, { "voice_id": "x", "labels": { "gender": "neutral" } }, {}] });
        let george = NamedVoice { sex: Some(Sex::Male), about: Some("Warm and calm.".into()), ..pair("JBF", "George") };
        assert_eq!(read("elevenlabs", "", answer), [george, pair("x", "x")]);
        let answer = json!({ "models": [{ "id": "tts-rt-v1", "voices": [{ "id": "Old" }] },
            { "id": "tts-rt-v2", "voices": [{ "id": "Maya", "gender": "female" }] }] });
        assert_eq!(
            read("soniox", "tts-rt-v2", answer),
            [NamedVoice { sex: Some(Sex::Female), ..pair("Maya", "Maya") }]
        );
    }

    #[test]
    fn a_womans_or_a_mans_voice_is_told_by_the_papers_where_the_list_does_not() {
        let sex = |id: &str, voice: &str| {
            let card = CARDS.iter().find(|card| card.id == id).unwrap();
            (card.voice.as_ref().unwrap().sex)(voice)
        };
        assert_eq!((sex("gemini", "Kore"), sex("gemini", "Puck")), (Some(Sex::Female), Some(Sex::Male)));
        assert_eq!((sex("openrouter", "Zephyr"), sex("gemini", "Newer")), (Some(Sex::Female), None));
        // OpenAI says nothing of its voices, and we do not guess.
        assert_eq!(sex("openai", "marin"), None);
    }
}
