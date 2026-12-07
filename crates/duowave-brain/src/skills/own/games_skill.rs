//! Voice games on the model (quiz, words, riddles): the model hosts, the station keeps listening after each move,
//! follow-ups come back here until the player says enough or goes quiet for a few minutes. The host's prompt is the
//! command pack's, in the language of the phrase that started the game: the model hosts in it.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use futures::future::BoxFuture;
use regex::Regex;
use tokio_util::sync::CancellationToken;

use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::commands;
use crate::skills::js;
use crate::skills::skill::{ContinuationRequest, ExecutionContext, Outcome, OwnSkill, PhraseStream};
use crate::skills::text::normalize;

/// Hosts a game on the model: its own prompt and history per device (key, system, text, cancel, fresh).
pub type GameHost = Arc<dyn Fn(String, String, String, CancellationToken, bool) -> PhraseStream + Send + Sync>;

/// Whether the model answers now: the panel may switch it off and on without a restart.
pub type ModelOn = Arc<dyn Fn() -> bool + Send + Sync>;

const PLAY_MS: u64 = 3 * 60_000;
/// The words that end a game, Russian and English in any home (a player may say «stop» in a Russian one too), as
/// `normalize` leaves them: «I'm done» is «i m done».
static STOP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        "^(хватит|стоп|закончим|закончить|выход|выйти|надоело|не хочу( больше)?( играть)?|давай закончим|конец игры",
        "|stop|quit|enough|exit|end|end game|end the game|game over|i ?m done|i quit|stop playing|let ?s stop",
        "|that ?s enough|no more|i don ?t want to play( anymore)?)$",
    ))
    .expect("a valid pattern")
});

/// The host's prompt in a language, with the sounds it may put in when synthesis markup is on.
fn host_prompt(language: &str, game: &str, sounds: bool) -> String {
    let mut prompt = commands::say(language, "games.prompt", &[("game", game)]);
    if sounds {
        prompt.push('\n');
        prompt.push_str(&commands::say(language, "games.prompt_sounds", &[]));
    }
    prompt
}

pub struct GamesSkill {
    host: Option<GameHost>,
    /// Sounds in the speech: only when synthesis markup is on (TTS_MARKUP).
    sounds: bool,
    hosting: ModelOn,
    /// Per device, the game it plays and the language it is hosted in.
    games: Mutex<HashMap<String, (String, String)>>,
}

impl GamesSkill {
    pub fn new(host: Option<GameHost>, sounds: bool, hosting: Option<ModelOn>) -> GamesSkill {
        GamesSkill {
            host,
            sounds,
            hosting: hosting.unwrap_or_else(|| Arc::new(|| true)),
            games: Mutex::new(HashMap::new()),
        }
    }

    fn play(&self, intent: &Intent, context: &ExecutionContext) -> anyhow::Result<Outcome> {
        let device = context.device_tag.as_str();
        let language = context.language.as_str();
        let Some(host) = self.host.as_ref().filter(|_| (self.hosting)()) else {
            return Ok(Outcome::speech(commands::say(language, "games.no_model", &[])));
        };
        let moves = |phrases: PhraseStream| Outcome {
            phrases: Some(phrases),
            listen: true,
            continuation: Some(ContinuationRequest { capability: CapabilityName::Games, ttl_ms: PLAY_MS }),
            ..Outcome::default()
        };
        match intent.action.as_str() {
            "start" => {
                let game = js::string_param(&intent.params, "game")
                    .filter(|game| !game.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| commands::say(language, "games.any_game", &[]));
                self.games.lock().unwrap().insert(device.to_string(), (game.clone(), language.to_string()));
                let phrases = host(
                    format!("game:{device}"),
                    host_prompt(language, &game, self.sounds),
                    commands::say(language, "games.first_move", &[]),
                    context.cancel.clone(),
                    true,
                );
                Ok(moves(phrases))
            }
            "continue" => {
                let text = js::string_or_empty(intent.params.get("text"));
                if STOP.is_match(&normalize(&text)) {
                    self.games.lock().unwrap().remove(device);
                    return Ok(Outcome::speech(commands::say(language, "games.bye", &[])));
                }
                let kept = self.games.lock().unwrap().get(device).cloned();
                let (game, hosted_in) = kept
                    .unwrap_or_else(|| (commands::say(language, "games.players_choice", &[]), language.to_string()));
                let phrases = host(
                    format!("game:{device}"),
                    host_prompt(&hosted_in, &game, self.sounds),
                    text,
                    context.cancel.clone(),
                    false,
                );
                Ok(moves(phrases))
            }
            other => anyhow::bail!("games: unknown action {other}"),
        }
    }
}

impl OwnSkill for GamesSkill {
    fn capability(&self) -> CapabilityName {
        CapabilityName::Games
    }

    fn verified(&self, _intent: &Intent) -> bool {
        true
    }

    fn available(&self) -> bool {
        self.host.is_some() && (self.hosting)()
    }

    fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        Box::pin(async move { self.play(intent, context) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use futures::StreamExt;
    use serde_json::json;

    #[tokio::test]
    async fn hosts_a_game_on_the_model_and_keeps_the_follow_ups_until_the_player_stops() {
        let calls: Arc<Mutex<Vec<(String, String, bool)>>> = Arc::default();
        let seen = calls.clone();
        let host: GameHost = Arc::new(move |key, _system, text, _cancel, fresh| {
            seen.lock().unwrap().push((key, text, fresh));
            futures::stream::iter([Ok("Ваш ход!".to_string())]).boxed()
        });
        let skill = GamesSkill::new(Some(host), false, None);
        let context = ExecutionContext::new("h:test", Utc::now());
        let run = |action: &str, params: serde_json::Value| Intent {
            capability: CapabilityName::Games,
            action: action.into(),
            params: params.as_object().cloned().unwrap(),
        };
        let start = skill.execute(&run("start", json!({"game": "города"})), &context).await.unwrap();
        assert!(start.listen);
        assert_eq!(start.continuation.map(|c| c.capability), Some(CapabilityName::Games));
        let phrases: Vec<String> = start.phrases.unwrap().map(|phrase| phrase.unwrap()).collect().await;
        assert_eq!(phrases, ["Ваш ход!"]);
        let step = skill.execute(&run("continue", json!({"text": "Москва"})), &context).await.unwrap();
        let phrases: Vec<String> = step.phrases.unwrap().map(|phrase| phrase.unwrap()).collect().await;
        assert_eq!(phrases, ["Ваш ход!"]);
        {
            let calls = calls.lock().unwrap();
            assert_eq!(calls.len(), 2);
            assert_eq!((calls[0].0.as_str(), calls[0].2), ("game:h:test", true));
            assert!(calls[0].1.contains("Начнём"));
            assert_eq!(calls[1], ("game:h:test".into(), "Москва".into(), false));
        }
        let stop = skill.execute(&run("continue", json!({"text": "Хватит"})), &context).await.unwrap();
        assert_eq!(stop.speech.as_deref(), Some("Хорошо, поиграем в другой раз."));
        assert!(stop.phrases.is_none() && !stop.listen && stop.continuation.is_none());
    }

    #[tokio::test]
    async fn needs_the_model() {
        let skill = GamesSkill::new(None, false, None);
        assert!(!skill.available());
        let mut context = ExecutionContext::new("h:test", Utc::now());
        let outcome = skill.execute(&Intent::new(CapabilityName::Games, "start"), &context).await.unwrap();
        assert_eq!(outcome.speech.as_deref(), Some("Игры пока не работают: нет модели."));
        context.language = "en".into();
        let outcome = skill.execute(&Intent::new(CapabilityName::Games, "start"), &context).await.unwrap();
        assert_eq!(outcome.speech.as_deref(), Some("Games don't work yet: there's no model."));
    }

    /// The prompts and the texts a host was given.
    type Calls = Arc<Mutex<Vec<(String, String)>>>;

    /// A host that keeps the prompts and the texts it was given.
    fn recording() -> (GameHost, Calls) {
        let calls: Calls = Arc::default();
        let seen = calls.clone();
        let host: GameHost = Arc::new(move |_key, system, text, _cancel, _fresh| {
            seen.lock().unwrap().push((system, text));
            futures::stream::iter([Ok("Your move!".to_string())]).boxed()
        });
        (host, calls)
    }

    fn run(action: &str, params: serde_json::Value) -> Intent {
        Intent {
            capability: CapabilityName::Games,
            action: action.into(),
            params: params.as_object().cloned().unwrap(),
        }
    }

    #[tokio::test]
    async fn hosts_in_the_language_the_game_was_started_in_and_ends_on_an_english_stop() {
        let (host, calls) = recording();
        let skill = GamesSkill::new(Some(host), true, None);
        let mut english = ExecutionContext::new("h:test", Utc::now());
        english.language = "en".into();
        skill.execute(&run("start", json!({"game": "cities"})), &english).await.unwrap();
        // A move with no letters of its language reads as Russian in a Russian home: the game stays English.
        let russian = ExecutionContext::new("h:test", Utc::now());
        skill.execute(&run("continue", json!({"text": "42"})), &russian).await.unwrap();
        {
            let calls = calls.lock().unwrap();
            assert!(calls[0].0.starts_with("You are hosting the voice game “cities”"), "{}", calls[0].0);
            assert!(calls[0].0.contains("Speak in English") && calls[0].0.contains("for a wrong one."));
            assert_eq!(calls[0].1, "Let's begin! Explain the rules in one sentence and make the first move.");
            assert_eq!(calls[1], (calls[0].0.clone(), "42".to_string()));
        }
        for stop in ["Stop.", "I'm done", "that's enough", "I don't want to play anymore"] {
            skill.execute(&run("start", json!({})), &english).await.unwrap();
            let ended = skill.execute(&run("continue", json!({"text": stop})), &english).await.unwrap();
            assert_eq!(ended.speech.as_deref(), Some("Okay, let's play another time."), "{stop}");
            assert!(ended.phrases.is_none() && !ended.listen, "{stop}");
        }
        let any = calls.lock().unwrap().last().unwrap().0.clone();
        assert!(any.contains("“player's choice: quiz, cities or riddles”"), "{any}");
    }

    #[tokio::test]
    async fn hosts_a_russian_game_with_the_prompt_as_it_was() {
        let (host, calls) = recording();
        let skill = GamesSkill::new(Some(host), true, None);
        let context = ExecutionContext::new("h:test", Utc::now());
        skill.execute(&run("start", json!({})), &context).await.unwrap();
        let (system, text) = calls.lock().unwrap()[0].clone();
        assert_eq!(
            system,
            [
                "Ты ведёшь голосовую игру «на выбор игрока: викторина, города или загадки» с одним игроком на умной \
                 колонке; всё, что ты пишешь, будет озвучено.",
                "Говори коротко: одна-две фразы за ход, без списков и разметки. Каждый твой ход заканчивай вопросом или",
                "приглашением сделать ход. Следи за правилами и счётом сам. Игра идёт, пока игрок не скажет закончить.",
                "Можешь вставлять звуки разметкой синтеза: <speaker audio=\"alice-sounds-game-win-1.opus\"> за верный \
                 ответ,",
                "<speaker audio=\"alice-sounds-game-loss-2.opus\"> за неверный.",
            ]
            .join("\n")
        );
        assert_eq!(text, "Начнём! Объясни правила в одной фразе и сделай первый ход.");
        // A Russian move that is no stop word goes on to the host.
        let moved = skill.execute(&run("continue", json!({"text": "Хватит ли трёх попыток?"})), &context).await;
        assert!(moved.unwrap().phrases.is_some());
    }
}
