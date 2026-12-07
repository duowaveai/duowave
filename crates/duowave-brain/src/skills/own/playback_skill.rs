//! Stop, pause, continue, next, previous for whatever the station plays: its player and a phone over Bluetooth.
//! Stop and pause are the commands Yandex sends (seen); the others are from the wiki. A like or a dislike is ours
//! for our music (`ours`, from the router) and Yandex's for its own (`external`). What an app plays by itself (AirPlay,
//! `app` from the router) takes the commands through the app (skills/media/app_playback.rs).

use std::sync::{Arc, RwLock};

use futures::future::BoxFuture;

use crate::ear::Command;
use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::commands;
use crate::skills::js;
use crate::skills::media::app_playback::AppPlayback;
use crate::skills::skill::{ExecutionContext, Outcome, OwnSkill};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerAction {
    Resume,
    Next,
    Previous,
    Replay,
}

impl PlayerAction {
    fn parse(action: &str) -> Option<PlayerAction> {
        match action {
            "resume" => Some(PlayerAction::Resume),
            "next" => Some(PlayerAction::Next),
            "previous" => Some(PlayerAction::Previous),
            "replay" => Some(PlayerAction::Replay),
            _ => None,
        }
    }
}

/// Our own player (content from /media) answers next, previous, continue and «сначала» itself (media_skills.rs).
pub trait PlayerControl: Send + Sync {
    /// Whether our player owns what the station plays now.
    fn owns(&self, device_tag: &str) -> bool;
    fn control(&self, action: PlayerAction, context: &ExecutionContext) -> Option<Outcome>;
    /// We stop or pause it: the station's stop that follows is not the end of the track.
    fn stopping(&self, device_tag: &str);
    /// «Мне нравится», «не нравится» for what it plays now.
    fn rate(&self, liked: bool, context: &ExecutionContext) -> Option<Outcome>;
    /// «Что играет» of what it plays: the title and who, in words, in the language of the question.
    fn describe(&self, device_tag: &str, language: &str) -> Option<String>;
}

#[derive(Default)]
pub struct PlaybackSkill {
    player: RwLock<Option<Arc<dyn PlayerControl>>>,
    /// The apps that play by themselves: a command marked `app` goes to its app.
    apps: RwLock<Option<Arc<AppPlayback>>>,
}

impl PlaybackSkill {
    pub fn new() -> PlaybackSkill {
        PlaybackSkill::default()
    }

    /// Our media player, once it exists, takes next, previous and continue for its own content.
    pub fn attach_player(&self, player: Arc<dyn PlayerControl>) {
        *self.player.write().unwrap() = Some(player);
    }

    fn player(&self) -> Option<Arc<dyn PlayerControl>> {
        self.player.read().unwrap().clone()
    }

    /// The apps that play by themselves on a station.
    pub fn attach_apps(&self, apps: Arc<AppPlayback>) {
        *self.apps.write().unwrap() = Some(apps);
    }

    /// The command to the app that plays: silent when done, as the station's own pause; in words when not, in the
    /// language of the phrase. «Стоп» and «пауза» are one command of the station's (a pause and a cleared queue,
    /// «продолжи» brings ours back): the app pauses too, so that «продолжай» has something to go on with.
    async fn app_command(&self, app: &str, action: &str, language: &str) -> Outcome {
        let action = if action == "stop" { "pause" } else { action };
        let Some(apps) = self.apps.read().unwrap().clone() else {
            return Outcome::speech(commands::say(language, "playback.app_unavailable", &[]));
        };
        match apps.command(app, action).await {
            Ok(()) => Outcome::default(),
            Err(why) => {
                tracing::warn!(target: "skills", "{app}: {action} — {why}");
                Outcome::speech(commands::say(language, "playback.app_silent", &[("app", &apps.title(app))]))
            }
        }
    }

    fn play(&self, intent: &Intent, context: &ExecutionContext) -> anyhow::Result<Outcome> {
        let device = context.device_tag.as_str();
        let language = context.language.as_str();
        let ours = self.player().filter(|player| player.owns(device));
        if intent.action == "like" || intent.action == "dislike" {
            let outcome = ours.and_then(|player| player.rate(intent.action == "like", context));
            return Ok(
                outcome.unwrap_or_else(|| Outcome::speech(commands::say(language, "playback.rate_ours_only", &[])))
            );
        }
        if intent.action == "what" {
            let said = ours.and_then(|player| player.describe(device, language));
            return Ok(Outcome::speech(said.unwrap_or_else(|| commands::say(language, "playback.unknown", &[]))));
        }
        if let (Some(action), Some(player)) = (PlayerAction::parse(&intent.action), &ours) {
            if let Some(outcome) = player.control(action, context) {
                return Ok(outcome);
            }
        }
        if intent.action == "stop" || intent.action == "pause" {
            if let Some(player) = &ours {
                player.stopping(device);
            }
        }
        Ok(match intent.action.as_str() {
            // A stop with nothing playing: the station stopped speaking at the wake word; no word, no command.
            "silence" => Outcome::default(),
            "stop" => Outcome::commands(vec![Command::StopPlayer]),
            "pause" => Outcome::commands(vec![Command::PausePlayer]),
            "resume" => Outcome::commands(vec![Command::ContinuePlayer]),
            "next" => Outcome::commands(vec![Command::NextTrack]),
            "previous" => Outcome::commands(vec![Command::PreviousTrack]),
            // No command of the station's for it is known: Yandex's player starts its track over itself.
            "replay" => Outcome::speech(commands::say(language, "playback.no_replay", &[])),
            other => anyhow::bail!("playback: unknown action {other}"),
        })
    }
}

impl OwnSkill for PlaybackSkill {
    fn capability(&self) -> CapabilityName {
        CapabilityName::Playback
    }

    fn verified(&self, intent: &Intent) -> bool {
        if js::truthy(intent.params.get("external")) {
            return false;
        }
        if ["like", "dislike", "what"].contains(&intent.action.as_str()) {
            return js::is_true(&intent.params, "ours");
        }
        matches!(intent.action.as_str(), "stop" | "pause" | "silence")
    }

    fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        Box::pin(async move {
            if let Some(app) = intent.params.get("app").and_then(serde_json::Value::as_str) {
                return Ok(self.app_command(app, &intent.action, &context.language).await);
            }
            self.play(intent, context)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    async fn said(action: &str, language: &str, app: bool) -> Option<String> {
        let mut intent = Intent::new(CapabilityName::Playback, action);
        if app {
            intent.params.insert("app".into(), "airplay".into());
        }
        let mut context = ExecutionContext::new("h:test", Utc::now());
        context.language = language.into();
        PlaybackSkill::new().execute(&intent, &context).await.unwrap().speech
    }

    #[tokio::test]
    async fn says_what_it_cannot_do_in_the_language_of_the_phrase() {
        assert_eq!(said("like", "ru", false).await.as_deref(), Some("Отметить могу только нашу музыку."));
        assert_eq!(said("what", "ru", false).await.as_deref(), Some("Не знаю, что сейчас играет."));
        assert_eq!(said("replay", "ru", false).await.as_deref(), Some("Начать сначала пока не умею."));
        assert_eq!(said("next", "ru", true).await.as_deref(), Some("Приложение сейчас недоступно."));
        assert_eq!(said("dislike", "en", false).await.as_deref(), Some("I can only rate our own music."));
        assert_eq!(said("what", "en", false).await.as_deref(), Some("I don't know what's playing now."));
        assert_eq!(said("replay", "en", false).await.as_deref(), Some("I can't start it over yet."));
        assert_eq!(said("next", "en", true).await.as_deref(), Some("The app isn't available right now."));
        assert_eq!(said("stop", "en", false).await, None);
    }
}
