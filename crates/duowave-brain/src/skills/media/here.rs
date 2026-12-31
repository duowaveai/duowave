//! The computer's own player (docs/plans/radio-and-package-languages.md, A5): a home without a Yandex station, or a
//! request said to the computer, plays our media — the radio, music, tales of the plugins and ours — on the computer.
//!
//! The computer is one more device of our player (`MediaPlayer`, device `computer`): its queue, its play ids, «дальше»,
//! the silence watch and the plugins' `player.*` events are the same as a station's. What a station's own player does
//! with `audio_play`, this player gives to the DuoWave app: it keeps what should sound now (`HereView`), the app follows
//! it with a hidden window of the panel (`/panel/player`, desktop/src-tauri/src/player.rs) that plays it in an `<audio>`,
//! and the page tells back started, finished, failed (`POST /api/v1/player/here`), as a station's callbacks do. A
//! pause and a stop are ours, so they are told to the player here at once.
//!
//! While the computer listens or speaks, the music goes quieter (`duck`), as a station's does under its own speech.

use std::sync::{Arc, RwLock, Weak};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::watch;

use super::playback::{PlaybackWatch, Pusher};
use super::player::{MediaPlayer, PlayerEvent};
use crate::core::events::{EventBus, GatewayEvent};
use crate::ear::player::ComputerPlayer;
use crate::ear::Command;
use crate::utils::time::now_ms;

/// The device of the computer's player: the computer's own (`core::origin::COMPUTER`).
pub const HERE: &str = crate::core::origin::COMPUTER;

/// The volume's scale, as a station's: 0–10.
const MAX_VOLUME: f64 = 10.0;
/// Where the volume starts.
const START_VOLUME: f64 = 7.0;

/// What sounds now: the item of a play.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HereItem {
    pub play_id: String,
    pub url: String,
    /// HLS or MP3 (any file or stream the page's `<audio>` takes by itself).
    pub format: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_url: Option<String>,
    /// FmRadio, Track, FairyTale, AudioBook.
    pub kind: String,
    /// Where in the item it starts.
    pub offset_ms: u64,
}

/// What the computer's player page reads: what sounds, paused or not, how loud.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HereView {
    /// The DuoWave app is here to play: on a station and on a server without the app there is no player.
    pub available: bool,
    pub item: Option<HereItem>,
    pub paused: bool,
    /// 0–10.
    pub volume: f64,
    pub muted: bool,
    /// The computer listens or speaks: the music goes quieter.
    pub ducked: bool,
}

impl Default for HereView {
    fn default() -> HereView {
        HereView { available: false, item: None, paused: false, volume: START_VOLUME, muted: false, ducked: false }
    }
}

/// The page's word of a play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HereWord {
    Started,
    Finished,
    Failed,
    /// The page cannot play the stream itself (HLS outside WebKit): the gateway's relay is asked for it.
    Relay,
}

pub struct HerePlayer {
    playback: Arc<PlaybackWatch>,
    player: Arc<MediaPlayer>,
    view: watch::Sender<HereView>,
    events: Option<EventBus>,
}

/// The installed player of this gateway: the computer's voice channel and the panel's chat give it the commands for
/// the computer. Replaced when the engine starts again (the DuoWave app may start its engine more than once).
static INSTALLED: RwLock<Option<Weak<HerePlayer>>> = RwLock::new(None);

/// This gateway's player for the computer's commands.
pub fn install(here: &Arc<HerePlayer>) {
    *INSTALLED.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::downgrade(here));
}

/// The installed player, while its gateway lives.
pub fn installed() -> Option<Arc<HerePlayer>> {
    INSTALLED.read().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref().and_then(Weak::upgrade)
}

/// Whether the computer has its player's hands now (the groups `playback` and `volume`): the app is there to play and
/// something of ours sounds or stands paused on it. With nothing there, «пауза» and «громче» stay a station's.
pub fn hands_now() -> bool {
    installed().is_some_and(|here| here.holds())
}

/// A hand the door sends to the computer, if it is a command of its player: done, or why not. None — not one of the
/// player's (the computer's other hands, a skill's recording), or no player here.
pub fn hand(device: &str, args: &Value) -> Option<Result<(), String>> {
    if device != HERE {
        return None;
    }
    let command = crate::ear::hands::command_of(args)?;
    if !HerePlayer::takes(&command) {
        return None;
    }
    let here = installed()?;
    Some(here.apply(&command))
}

/// The installed player as the voice channels are given it (`ear::player`).
pub struct Installed;

impl ComputerPlayer for Installed {
    fn duck(&self, on: bool) {
        if let Some(here) = installed() {
            here.duck(on);
        }
    }

    fn holds(&self) -> bool {
        hands_now()
    }

    fn hand(&self, device: &str, args: &Value) -> Option<Result<(), String>> {
        hand(device, args)
    }
}

/// The watch's way to the computer's player: a push is a command applied here.
struct HerePusher(Weak<HerePlayer>);

impl Pusher for HerePusher {
    fn push(&self, _device: &str, command: Command) -> bool {
        self.0.upgrade().is_some_and(|here| here.apply(&command).is_ok())
    }

    fn ready(&self) -> bool {
        self.0.upgrade().is_some_and(|here| here.available())
    }
}

impl HerePlayer {
    /// The computer's player over our player and its watch: the watch's pushes for `computer` come here.
    pub fn new(playback: Arc<PlaybackWatch>, player: Arc<MediaPlayer>, events: Option<EventBus>) -> Arc<HerePlayer> {
        let (view, _) = watch::channel(HereView::default());
        let here = Arc::new(HerePlayer { playback, player, view, events });
        here.playback.set_here(Arc::new(HerePusher(Arc::downgrade(&here))));
        here
    }

    /// Whether a command is the computer's player's.
    pub fn takes(command: &Command) -> bool {
        matches!(
            command,
            Command::Play { .. }
                | Command::AskAgain { .. }
                | Command::PausePlayer
                | Command::ContinuePlayer
                | Command::StopPlayer
                | Command::NextTrack
                | Command::PreviousTrack
                | Command::SetVolume { .. }
                | Command::Louder
                | Command::Quieter
                | Command::Mute
                | Command::Unmute
        )
    }

    /// The DuoWave app follows the player (or went away).
    pub fn set_available(&self, available: bool) {
        self.change("available", |view| {
            let changed = view.available != available;
            view.available = available;
            changed
        });
    }

    pub fn available(&self) -> bool {
        self.view.borrow().available
    }

    /// Where the page fetches our /media: the gateway on this computer (`http://127.0.0.1:<port>/media`).
    pub fn set_media_base(&self, base: &str) {
        self.player.set_media_base(HERE, base);
    }

    pub fn view(&self) -> HereView {
        self.view.borrow().clone()
    }

    /// The app follows what should sound.
    pub fn subscribe(&self) -> watch::Receiver<HereView> {
        self.view.subscribe()
    }

    /// Something of ours sounds or stands paused here.
    pub fn holds(&self) -> bool {
        let view = self.view.borrow();
        view.available && view.item.is_some()
    }

    /// The computer listens or speaks (its voice channel): the music goes quieter, and back after.
    pub fn duck(&self, on: bool) {
        self.change("duck", |view| {
            let changed = view.ducked != on;
            view.ducked = on;
            changed
        });
    }

    /// A command of the brain for the computer's player; Err — why it was not done.
    pub fn apply(&self, command: &Command) -> Result<(), String> {
        if !self.available() {
            return Err("no player on this computer: the DuoWave app is not running here".into());
        }
        match command {
            Command::Play { item, play_id, offset_ms } => {
                let item = HereItem {
                    play_id: play_id.clone(),
                    url: item.url.clone(),
                    format: item.format.clone(),
                    title: item.title.clone(),
                    subtitle: item.subtitle.clone(),
                    image_url: item.image_url.clone(),
                    kind: item.r#type.clone(),
                    offset_ms: *offset_ms,
                };
                tracing::info!(target: "skills", "computer: plays «{}»", item.title);
                self.change("play", |view| {
                    view.item = Some(item);
                    view.paused = false;
                    true
                });
                Ok(())
            }
            Command::AskAgain { play_id } => {
                // A station calls back for it; here the play is taken at once.
                for next in self.playback.retried(HERE, play_id).unwrap_or_default() {
                    self.apply(&next)?;
                }
                Ok(())
            }
            Command::PausePlayer => {
                let paused = self.view.borrow().item.as_ref().map(|item| item.play_id.clone());
                self.change("pause", |view| {
                    let changed = view.item.is_some() && !view.paused;
                    view.paused = view.item.is_some();
                    changed
                });
                if let Some(play_id) = paused {
                    self.stopped(&play_id);
                }
                Ok(())
            }
            Command::ContinuePlayer => {
                self.change("continue", |view| {
                    let changed = view.paused;
                    view.paused = false;
                    changed
                });
                Ok(())
            }
            Command::StopPlayer => {
                let stopped = self.view.borrow().item.as_ref().map(|item| item.play_id.clone());
                self.change("stop", |view| {
                    view.paused = false;
                    view.item.take().is_some()
                });
                if let Some(play_id) = stopped {
                    self.stopped(&play_id);
                }
                Ok(())
            }
            Command::NextTrack | Command::PreviousTrack => {
                let delta = if *command == Command::NextTrack { 1 } else { -1 };
                for next in self.player.step(HERE, delta, 0).unwrap_or_default() {
                    self.apply(&next)?;
                }
                Ok(())
            }
            Command::SetVolume { level, whisper } => {
                // A whispered answer is a station's own speech; the music here keeps its level.
                if !*whisper {
                    let level = level.clamp(0.0, MAX_VOLUME);
                    self.change("volume", |view| {
                        let changed = view.volume != level || view.muted;
                        view.volume = level;
                        view.muted = false;
                        changed
                    });
                }
                Ok(())
            }
            Command::Louder | Command::Quieter => {
                let step = if *command == Command::Louder { 1.0 } else { -1.0 };
                self.change("volume", |view| {
                    view.volume = (view.volume + step).clamp(0.0, MAX_VOLUME);
                    view.muted = false;
                    true
                });
                Ok(())
            }
            Command::Mute | Command::Unmute => {
                let muted = *command == Command::Mute;
                self.change("volume", |view| {
                    let changed = view.muted != muted;
                    view.muted = muted;
                    changed
                });
                Ok(())
            }
            other => Err(format!("the computer's player has no «{}»", other.name())),
        }
    }

    /// The page's word of a play: the player and the watch hear it as a station's callback, and what plays next comes
    /// here. A play that ended or failed with nothing after it leaves the page silent.
    pub fn heard(&self, play_id: &str, word: HereWord) -> Result<(), String> {
        let event = match word {
            HereWord::Started => PlayerEvent::Started,
            HereWord::Finished => PlayerEvent::Finished,
            HereWord::Failed => PlayerEvent::Failed,
            HereWord::Relay => return self.relay(play_id),
        };
        for next in self.playback.heard(HERE, event, play_id).unwrap_or_default() {
            self.apply(&next)?;
        }
        if event != PlayerEvent::Started {
            self.change("ended", |view| {
                let ended = view.item.as_ref().is_some_and(|item| item.play_id == play_id);
                if ended {
                    view.item = None;
                    view.paused = false;
                }
                ended
            });
        }
        Ok(())
    }

    /// The play goes the gateway's way (`/media/stream/…`, ffmpeg to MP3): the page cannot play the stream itself.
    fn relay(&self, play_id: &str) -> Result<(), String> {
        let (item, state) = self.player.current(HERE).ok_or("nothing plays")?;
        if state.play_id != play_id {
            return Err("another play goes on".into());
        }
        if state.via_gateway() {
            return Err("it goes through the gateway already".into());
        }
        let base = self.player.media_base(HERE);
        let url = self.playback.relay_link(&item.url, base.as_deref()).ok_or("no relay on this gateway")??;
        if !self.player.reroute(HERE, play_id, &url) {
            return Err("another play goes on".into());
        }
        tracing::info!(target: "skills", "computer: «{}» goes through the gateway", item.title);
        self.change("relay", |view| match view.item.as_mut().filter(|item| item.play_id == play_id) {
            Some(item) => {
                item.url = url;
                true
            }
            None => false,
        });
        Ok(())
    }

    /// Our own pause or stop of a play: the player hears it stopped at once, as a station's `on_stopped`.
    fn stopped(&self, play_id: &str) {
        self.player.stopping(HERE, now_ms());
        for next in self.playback.heard(HERE, PlayerEvent::Stopped, play_id).unwrap_or_default() {
            let _ = self.apply(&next);
        }
    }

    /// Changes the view; the app and the page hear of a real change.
    fn change(&self, what: &str, modify: impl FnOnce(&mut HereView) -> bool) {
        if self.view.send_if_modified(modify) {
            if let Some(events) = &self.events {
                events.emit(GatewayEvent::HerePlayerChanged { what: what.to_string() });
            }
        }
    }
}

/// `/api/v1/player/here`: the computer's player page reads what should sound and tells what it did. Only from this
/// computer: the player is its own.
pub fn routes<S: crate::skills::RouteNeeds>() -> axum::Router<S> {
    use crate::core::identity::permissions::STATION_VIEW;
    use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
    use crate::skills::SkillsService;
    use axum::routing::get;

    async fn view(Uses(skills): Uses<Arc<SkillsService>>, caller: Caller) -> ApiResult<Value> {
        caller.permitted(STATION_VIEW)?;
        caller.zone_at_least(Zone::Local)?;
        Ok(ok(serde_json::to_value(skills.here.view()).unwrap_or(Value::Null)))
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Word {
        play_id: String,
        event: HereWord,
    }

    async fn word(Uses(skills): Uses<Arc<SkillsService>>, caller: Caller, Body(body): Body<Word>) -> ApiResult<Value> {
        caller.permitted(STATION_VIEW)?;
        caller.zone_at_least(Zone::Local)?;
        skills.here.heard(&body.play_id, body.event).map_err(ApiError::bad_request)?;
        Ok(ok(serde_json::to_value(skills.here.view()).unwrap_or(Value::Null)))
    }

    axum::Router::new().route("/api/v1/player/here", get(view).post(word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::media::media_types::MediaItem;
    use crate::skills::media::playback::{PlaybackNews, PlaybackReport, PlaybackSink};
    use std::sync::Mutex;

    fn item(id: &str, kind: &str) -> MediaItem {
        MediaItem {
            id: id.into(),
            title: id.into(),
            url: format!("https://radio.example/{id}.mp3"),
            format: "MP3".into(),
            codec: None,
            r#type: kind.into(),
            subtitle: None,
            image_url: None,
            duration_ms: None,
        }
    }

    #[derive(Default)]
    struct Heard(Mutex<Vec<(String, PlaybackNews)>>);

    impl PlaybackSink for Heard {
        fn report(&self, report: &PlaybackReport) -> bool {
            self.0.lock().unwrap().push((report.device.clone(), report.news));
            false
        }

        fn unplayed(&self, _: &PlaybackReport, _: &crate::core::origin::Origin) {}
    }

    fn here() -> (Arc<HerePlayer>, Arc<MediaPlayer>, Arc<Heard>) {
        let player = Arc::new(MediaPlayer::new());
        let watch = PlaybackWatch::new(player.clone());
        let heard = Arc::new(Heard::default());
        watch.set_sink(heard.clone());
        let here = HerePlayer::new(watch, player.clone(), None);
        (here, player, heard)
    }

    fn apply_all(here: &HerePlayer, commands: Vec<Command>) {
        for command in commands {
            here.apply(&command).unwrap();
        }
    }

    #[test]
    fn without_the_app_nothing_plays_here() {
        let (here, player, _) = here();
        let commands = player.play(HERE, vec![item("jazz", "FmRadio")], 0, 0);
        assert!(here.apply(&commands[0]).is_err());
        assert!(!here.holds());
    }

    #[test]
    fn a_play_sounds_here_and_its_page_s_words_reach_the_player_and_the_plugins() {
        let (here, player, heard) = here();
        here.set_available(true);
        apply_all(&here, player.play(HERE, vec![item("a", "Track"), item("b", "Track")], 0, 0));
        let first = here.view().item.unwrap();
        assert_eq!(first.title, "a");
        assert!(here.holds());
        here.heard(&first.play_id, HereWord::Started).unwrap();
        // The page says it ended: the next item of the queue sounds.
        here.heard(&first.play_id, HereWord::Finished).unwrap();
        let second = here.view().item.unwrap();
        assert_eq!(second.title, "b");
        here.heard(&second.play_id, HereWord::Finished).unwrap();
        assert!(here.view().item.is_none(), "the queue is over: silence");
        let news: Vec<PlaybackNews> = heard.0.lock().unwrap().iter().map(|(_, news)| *news).collect();
        assert!(news.contains(&PlaybackNews::Started));
        assert!(news.contains(&PlaybackNews::Finished));
        assert!(heard.0.lock().unwrap().iter().all(|(device, _)| device == HERE));
    }

    #[test]
    fn pause_stop_next_and_the_volume_are_the_computer_s_own() {
        let (here, player, heard) = here();
        here.set_available(true);
        apply_all(&here, player.play(HERE, vec![item("a", "Track"), item("b", "Track")], 0, 0));
        let first = here.view().item.unwrap();
        here.heard(&first.play_id, HereWord::Started).unwrap();
        here.apply(&Command::PausePlayer).unwrap();
        assert!(here.view().paused);
        assert!(heard.0.lock().unwrap().iter().any(|(_, news)| *news == PlaybackNews::Stopped), "a pause is told");
        here.apply(&Command::ContinuePlayer).unwrap();
        assert!(!here.view().paused);
        here.apply(&Command::NextTrack).unwrap();
        assert_eq!(here.view().item.unwrap().title, "b");
        here.apply(&Command::Louder).unwrap();
        assert_eq!(here.view().volume, START_VOLUME + 1.0);
        here.apply(&Command::SetVolume { level: 30.0, whisper: false }).unwrap();
        assert_eq!(here.view().volume, MAX_VOLUME);
        here.apply(&Command::Mute).unwrap();
        assert!(here.view().muted);
        here.apply(&Command::StopPlayer).unwrap();
        assert!(here.view().item.is_none());
        assert!(!here.holds());
        assert!(here.apply(&Command::StartBluetooth).is_err());
    }

    #[test]
    fn the_watch_pushes_the_computer_s_commands_here_and_only_while_the_app_is_there() {
        let (here, player, _) = here();
        let watch = here.playback.clone();
        assert!(!watch.plays_here());
        here.set_available(true);
        assert!(watch.plays_here());
        player.play(HERE, vec![item("a", "FmRadio")], 0, 0);
        let play_id = player.current(HERE).unwrap().1.play_id;
        // A plugin's tool played it outside a phrase: the watch asks the device to take it, as a station's retry.
        assert!(watch.retry(HERE, &play_id));
        let shown = here.view().item.unwrap();
        assert_eq!(shown.title, "a");
        assert!(watch.push(HERE, Command::PausePlayer));
        assert!(here.view().paused);
    }

    #[test]
    fn a_hand_for_another_device_or_another_kind_is_not_the_player_s() {
        let args = crate::ear::hands::hand_of(&Command::Louder).1;
        assert!(hand("kitchen", &args).is_none());
        let timer = crate::ear::hands::hand_of(&Command::TimerStop { id: "t".into() }).1;
        assert!(hand(HERE, &timer).is_none());
    }
}
