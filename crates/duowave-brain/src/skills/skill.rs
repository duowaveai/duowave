//! What a skill is: the context of the request it serves, what it does with it, and the interface every one of our
//! implementations of a capability has.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use futures::future::BoxFuture;
use futures::stream::BoxStream;
use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

use super::capabilities::{CapabilityName, Intent};
use crate::core::private::Private;
use crate::ear::{Command, DeviceState};

/// Speech that comes phrase by phrase (a tale the model tells, a game's move); it may fail on the way.
pub type PhraseStream = BoxStream<'static, anyhow::Result<String>>;

/// Called once with the moment the station stops speaking an answer (ms since the epoch, from the audio it was sent):
/// the turn timer counts from there (plugins/skill.rs).
pub type SpokenHook = Box<dyn FnOnce(u64) + Send>;

/// What an executor knows about the request it serves.
#[derive(Debug, Clone)]
pub struct ExecutionContext {
    /// The device, as the journal names it: per-device state (timers, the player) is kept under it.
    pub device_tag: String,
    /// The request's text after the wake word.
    pub text: String,
    pub timezone: Option<String>,
    pub device_state: Option<DeviceState>,
    /// Where the ear fetches our /media: `http://<the host it connects to>/media`.
    pub media_base_url: Option<String>,
    pub now: DateTime<Utc>,
    /// The request is over (cancelled, a newer one came): lookups and the model stop.
    pub cancel: CancellationToken,
    /// Who speaks, as the household knows them (a recognised person, or the voice of the house): an app this request
    /// reaches acts in their chain on the bus (src/bus/trail.rs). None where nobody speaks.
    pub speaker: Option<crate::core::identity::Principal>,
    /// The language of the phrase (`locale::of_phrase`): the replies are said in it, a reminder fires in it.
    pub language: String,
    /// The answer will be heard, not read (a phrase typed in the chat, a panel without a voice): an app with private
    /// words has nobody to say them to otherwise.
    pub aloud: bool,
    /// What is not ours goes on to Yandex: the capability's route has it («свой + Яндекс») and it is up on the device
    /// that heard (`Router::goes_on`). A skill that found nothing of ours hands the request on (`Outcome::handed_on`)
    /// instead of saying so, or of playing something else in its place.
    pub yandex_next: bool,
    /// Where the words it serves were said: what they put on and does not begin to sound is told there. None — nobody's
    /// words.
    pub asked: Option<crate::core::origin::Origin>,
}

impl ExecutionContext {
    /// A context for a device now, nothing else known.
    pub fn new(device_tag: &str, now: DateTime<Utc>) -> ExecutionContext {
        ExecutionContext {
            device_tag: device_tag.to_string(),
            text: String::new(),
            timezone: None,
            device_state: None,
            media_base_url: None,
            now,
            cancel: CancellationToken::new(),
            speaker: None,
            language: crate::locale::of_phrase(None, None, ""),
            aloud: true,
            yandex_next: false,
            asked: None,
        }
    }
}

/// What the talk's history keeps of a request Yandex took: the model reads that it was served, and by whom.
pub const YANDEX_TOOK_IT: &str = "(Yandex took this request.)";

/// Follow-ups without the wake word go back to the executor until it lets go (a game).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContinuationRequest {
    pub capability: CapabilityName,
    pub ttl_ms: u64,
}

/// What our implementation does with a request.
#[derive(Default)]
pub struct Outcome {
    /// Speech, said in Alice's voice.
    pub speech: Option<String>,
    /// Speech that comes phrase by phrase (a tale the model tells).
    pub phrases: Option<PhraseStream>,
    /// What the ear does in the answer (src/ear: the volume, the player, timers…); its adapter says it in its own words.
    pub commands: Vec<Command>,
    /// The station listens after the answer: the conversation goes on (a game, a question).
    pub listen: bool,
    /// For the model: a lookup's result it puts into words instead of `speech` (weather, smart home state).
    pub data: Option<String>,
    /// Follow-ups without the wake word go back to this executor until it lets go (a game).
    pub continuation: Option<ContinuationRequest>,
    /// Keep the spoken audio in this file (a told tale, to play again).
    pub record_audio: Option<PathBuf>,
    /// For the model's history: what was really done behind a short `speech` («Передала.»), so the model stands
    /// by it (live 02.11: it told the user its «Передала» were wrong and nothing was sent).
    pub done: Option<String>,
    /// For the model's history: what it keeps in place of `speech` (the talk's works: the work's line, not «Делаю: …»
    /// — a phrase of ours in the history is a pattern the model would say next time without doing anything).
    pub kept: Option<String>,
    /// The answer's speech has ended on the station: called with when. An answer not spoken to its end (superseded,
    /// cancelled, deferred) never calls it.
    pub on_spoken: Option<SpokenHook>,
    /// Not ours after all: the request goes on to Yandex, which its route names and which is up
    /// (`ExecutionContext::yandex_next`); the speech here is said only where Yandex went away meanwhile
    /// (docs/plans/speaker-alone.md, stage 2).
    pub to_yandex: bool,
    /// A card of the kit's parts for the chat, under the request's answer (docs/architecture/cards.md, «The sources
    /// and their doors»): the weather, a station's timer, the alarms. Whoever carries out the outcome hands it on to
    /// its gateway's chat (`TalkLayer::skill_card`); a model's own `show_card` takes its place.
    pub card: Option<Value>,
    /// `speech` is only said, kept nowhere (an app's `private`): the talk's history, the journals and the model get
    /// the line it carries. Such an answer has no `data`: the model never puts it into words.
    pub private: Option<Private>,
}

impl Outcome {
    pub fn speech(text: impl Into<String>) -> Outcome {
        Outcome { speech: Some(text.into()), ..Outcome::default() }
    }

    pub fn commands(commands: Vec<Command>) -> Outcome {
        Outcome { commands, ..Outcome::default() }
    }

    /// Nothing of ours for the request: `words` say so, or the request goes on to Yandex where its route has it next.
    pub fn handed_on(context: &ExecutionContext, words: impl Into<String>) -> Outcome {
        let kept = context.yandex_next.then(|| YANDEX_TOOK_IT.to_string());
        Outcome { to_yandex: context.yandex_next, kept, ..Outcome::speech(words) }
    }

    /// Speech with the ear's commands.
    pub fn said(text: impl Into<String>, commands: Vec<Command>) -> Outcome {
        Outcome { speech: Some(text.into()), commands, ..Outcome::default() }
    }

    /// Speech that comes phrase by phrase (a game's), waited for and made the outcome's own: a tool's answer is whole,
    /// and one taken for silence left the person with nothing (28.12: «Включаю историю…» and no story). A stream that
    /// gave nothing is an error, never a «done».
    pub async fn whole(mut self) -> anyhow::Result<Outcome> {
        use futures::StreamExt;
        let Some(mut phrases) = self.phrases.take() else { return Ok(self) };
        let mut said = Vec::new();
        while let Some(phrase) = phrases.next().await {
            match phrase {
                Ok(phrase) => said.push(phrase),
                Err(error) if said.is_empty() => return Err(error),
                Err(_) => break,
            }
        }
        let said = said.iter().map(|phrase| phrase.trim()).filter(|phrase| !phrase.is_empty()).collect::<Vec<_>>();
        if said.is_empty() {
            anyhow::bail!("the skill had nothing to say");
        }
        self.speech = Some(said.join(" "));
        Ok(self)
    }

    /// What a face's tool gives of this outcome (fix 4 of docs/plans/continuous-talk-b9-fixes.md), the one way for every
    /// door: a lookup's data is the model's to put into words; a skill's speech without data is its act's own line, in
    /// the phrase's language, said as it is (`ToolOutcome::told`), the model reading what was done (`done`) or that
    /// line. Headlines are other people's text: after them the model is offered nothing that acts.
    ///
    /// Private speech stays out of a model's turn, which keeps all it says and may think in a cloud: the model gets the
    /// line that stands for it.
    pub fn into_tool(self, capability: CapabilityName) -> crate::dialog::ToolOutcome {
        use crate::dialog::ToolOutcome;
        if let Some(private) = self.private {
            return ToolOutcome::from(private.instead);
        }
        let speech = self.speech.filter(|speech| !speech.trim().is_empty());
        let outcome = match (self.data, speech) {
            (Some(data), _) => ToolOutcome::from(data),
            (None, Some(speech)) => ToolOutcome::from(self.done.unwrap_or_else(|| speech.clone())).telling(speech),
            (None, None) => ToolOutcome::from(self.done.unwrap_or_else(|| "done".into())),
        };
        if capability == CapabilityName::News {
            ToolOutcome { tainted: true, ..outcome }
        } else {
            outcome
        }
    }

    /// Nothing to say and nothing to do (a stop with nothing playing).
    pub fn is_empty(&self) -> bool {
        self.speech.is_none()
            && self.phrases.is_none()
            && self.commands.is_empty()
            && !self.listen
            && self.data.is_none()
            && self.continuation.is_none()
            && self.record_audio.is_none()
            && self.done.is_none()
    }
}

impl std::fmt::Debug for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let speech = match &self.private {
            Some(private) => self.speech.as_ref().map(|_| &private.instead),
            None => self.speech.as_ref(),
        };
        f.debug_struct("Outcome")
            .field("speech", &speech)
            .field("phrases", &self.phrases.as_ref().map(|_| "…"))
            .field("commands", &self.commands.iter().map(Command::name).collect::<Vec<_>>())
            .field("listen", &self.listen)
            .field("data", &self.data)
            .field("continuation", &self.continuation)
            .field("record_audio", &self.record_audio)
            .field("done", &self.done)
            .field("card", &self.card)
            .field("on_spoken", &self.on_spoken.as_ref().map(|_| "…"))
            .field("private", &self.private)
            .finish()
    }
}

/// Our implementation of a capability.
pub trait OwnSkill: Send + Sync {
    /// A phrase the quick rules take for this intent is better answered by the talking model here: a tale nobody
    /// recorded.
    fn leaves_to_model(&self, _intent: &Intent) -> bool {
        false
    }

    fn capability(&self) -> CapabilityName;
    /// Whether the commands this intent needs are confirmed on our station. An unconfirmed one (known only from
    /// the wiki) is used only when its route has no Yandex to fall back to.
    fn verified(&self, intent: &Intent) -> bool;
    /// Whether it can work now: a smart home system configured, a content source with something in it.
    fn available(&self) -> bool {
        true
    }
    /// Whether this intent can be served as it is now: an app that waits for its own key cannot, and its phrase is
    /// not taken from whoever could do the task («Распределитель», the hand check of 05.12).
    fn ready(&self, _intent: &Intent) -> bool {
        true
    }
    fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>>;
}

/// An intent with parameters; a `None` value is left out, as an undefined property is.
pub fn intent(capability: CapabilityName, action: &str, params: Vec<(&str, Option<Value>)>) -> Intent {
    let mut map = Map::new();
    for (key, value) in params {
        if let Some(value) = value {
            map.insert(key.to_string(), value);
        }
    }
    Intent { capability, action: action.to_string(), params: map }
}

/// A string parameter, or none.
pub fn text_value(text: Option<&str>) -> Option<Value> {
    text.map(|text| Value::String(text.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fix 4 of docs/plans/continuous-talk-b9-fixes.md: one way for every door. A lookup's data is the model's; an
    /// act's speech is its own line, said as it is, the model reading what was done; headlines stay tainted.
    #[test]
    fn a_skill_s_speech_is_its_act_s_own_line_and_its_data_the_model_s() {
        let set = Outcome::speech("Таймер на 10 минут.").into_tool(CapabilityName::Timers);
        assert_eq!((set.content.as_str(), set.told.as_deref()), ("Таймер на 10 минут.", Some("Таймер на 10 минут.")));
        let sent = Outcome {
            done: Some("Sent to Masha: «буду в семь»".into()), ..Outcome::speech("Передала.")
        }
        .into_tool(CapabilityName::Timers);
        assert_eq!((sent.content.as_str(), sent.told.as_deref()), ("Sent to Masha: «буду в семь»", Some("Передала.")));
        let weather =
            Outcome { data: Some("+5".into()), ..Outcome::speech("Плюс пять.") }.into_tool(CapabilityName::Weather);
        assert_eq!((weather.content.as_str(), weather.told), ("+5", None));
        let news = Outcome { data: Some("headlines".into()), ..Outcome::default() }.into_tool(CapabilityName::News);
        assert!(news.tainted && news.told.is_none());
        let quiet = Outcome::default().into_tool(CapabilityName::Timers);
        assert_eq!((quiet.content.as_str(), quiet.told), ("done", None));
    }

    /// Private speech is only said: a model's turn gets the line that stands for it, whatever else the outcome has,
    /// and a debug print shows no word of it.
    #[test]
    fn private_speech_reaches_no_model_and_no_debug_print() {
        let read = || Outcome {
            private: Some(Private { instead: "Ответ личный.".into(), ..Private::default() }),
            done: Some("Read: ключ под ковриком".into()),
            ..Outcome::speech("Анна пишет: ключ под ковриком.")
        };
        let tool = read().into_tool(CapabilityName::Plugins);
        assert_eq!((tool.content.as_str(), tool.told), ("Ответ личный.", None));
        let shown = format!("{:?}", Outcome { done: None, ..read() });
        assert!(shown.contains("Ответ личный.") && !shown.contains("ковриком"), "{shown}");
    }
}
