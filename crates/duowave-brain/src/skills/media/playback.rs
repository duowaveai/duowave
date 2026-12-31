//! What the station says of what our player plays (docs/plans/plugins.md, «Ответы колонки — в журнал и плагину»,
//! stage 5а). Before, its answers to audio_play (`vgw_media_on_started`, `…_stopped`, `…_failed`) were only in the
//! session's own journal: on 07.11 «Джаз не играет» was found by reading it by hand. Now:
//!
//! - the request that started the item gets a note — «колонка начала играть», «остановилась», «молчит 5 с»;
//! - the plugin whose item it is hears `player.started`, `player.stopped`, `player.failed`, `player.silent` and may
//!   answer a silence with the next station (`{play: […]}`); an item another play took the place of while it went on
//!   is told stopped from here — the station's word of it comes for a play no longer followed;
//! - a stream the station keeps silent on goes the gateway's way (the owner's decision 9): no `on_started` within
//!   `SILENT_AFTER` — the gateway relays it through its own /media (an AAC stream transcoded where that is allowed),
//!   and the station is told to play that instead, through a push it calls back for (as our speech without a
//!   request is). Through the gateway too silent — the plugin is told, and the request says so;
//! - that the station is silent on a live radio by itself is kept for `WAY_FOR`, like a cache: the next time the stream
//!   goes the gateway's way at once, with no silence before it (23.12: every «включи радио» waited 5 s again). Then the
//!   station's own way is tried anew. Silent or failed through the gateway — forgotten at once; a restart forgets all;
//! - nothing of what a person asked for began to sound, and nothing is left to try: they are told where they asked
//!   (31.12: «Включаю», eighteen stations refused in half a second, and not a word of it).
//!
//! The station is never touched beyond the commands our player sends anyway; the station's own player decides.

use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;

use super::media_types::MediaItem;
use super::player::{MediaPlayer, PlayState, PlayerEvent, PlayerState};
use crate::core::origin::Origin;
use crate::ear::Command;

/// The station had this long to say it started; then it is silent (07.11: «Хит FM» started within 1–3 s).
pub const SILENT_AFTER: Duration = Duration::from_secs(5);

/// How long a stream the station was silent on starts through the gateway at once: counted from that silence, not from
/// the last play, so its own way is tried again every day.
pub const WAY_FOR: Duration = Duration::from_secs(24 * 3600);
/// How many such streams are kept at most; the oldest go first.
const MAX_WAYS: usize = 100;

/// How long words given to a device's own assistant wait for the device to call back with them.
const ASSISTANT_WAIT: Duration = Duration::from_secs(10);

/// The kind of an item that is a live radio.
const LIVE: &str = "FmRadio";

/// Our push for the fallback: the station calls back with it, and the answer plays the item anew.
pub const RETRY_CALLBACK: &str = "retry";

/// What happened to an item, as the station said or kept silent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackNews {
    Started,
    Stopped,
    Finished,
    Failed,
    /// No word from the station; `retrying`: the gateway's relay is tried next.
    Silent {
        seconds: u64,
        retrying: bool,
    },
}

impl PlaybackNews {
    /// The plugins' event of it.
    pub fn event(self) -> &'static str {
        match self {
            PlaybackNews::Started => "player.started",
            PlaybackNews::Stopped | PlaybackNews::Finished => "player.stopped",
            PlaybackNews::Failed => "player.failed",
            PlaybackNews::Silent { .. } => "player.silent",
        }
    }

    /// It does not sound, and the gateway has no other way for it: another item may be put in its place.
    pub fn is_over(self) -> bool {
        matches!(self, PlaybackNews::Failed | PlaybackNews::Silent { retrying: false, .. })
    }

    /// The note in the request's journal.
    pub fn note(self, title: &str, via_gateway: bool) -> String {
        let way = if via_gateway { " (через хаб)" } else { "" };
        match self {
            PlaybackNews::Started => format!("колонка начала играть: {title}{way}"),
            PlaybackNews::Stopped => format!("колонка остановила: {title}"),
            PlaybackNews::Finished => format!("доиграло: {title}"),
            PlaybackNews::Failed => format!("колонка не смогла играть: {title}{way}"),
            PlaybackNews::Silent { seconds, retrying: true } => {
                format!("колонка молчит {seconds} с: {title} — пробую через хаб")
            }
            PlaybackNews::Silent { seconds, retrying: false } => format!("колонка молчит {seconds} с: {title}{way}"),
        }
    }
}

/// One word about one item, for whoever hears of it.
#[derive(Debug, Clone)]
pub struct PlaybackReport {
    pub device: String,
    pub play_id: String,
    /// The request that started it.
    pub request: Option<String>,
    pub item: MediaItem,
    pub news: PlaybackNews,
    pub via_gateway: bool,
}

/// Who hears of the player: the request journal and the plugins (wired in app.rs).
pub trait PlaybackSink: Send + Sync {
    /// True: an app was asked what to play in place of an item that does not sound (`PlaybackNews::is_over`), and the
    /// watch is told either way — `replace`, or `nothing_instead`.
    fn report(&self, report: &PlaybackReport) -> bool;
    /// Nothing of what a person asked for began to sound, and nothing is tried any more: they are told where they asked.
    fn unplayed(&self, report: &PlaybackReport, asked: &Origin);
}

/// How the station is told something nobody asked for: a push of our server action it calls back for.
pub trait Pusher: Send + Sync {
    /// Whether a station of the device is on the line to take it.
    fn push(&self, device: &str, command: Command) -> bool;
    /// Whether it can take anything now (the computer's player: the DuoWave app is there to play).
    fn ready(&self) -> bool {
        true
    }
    /// Whether the device's own assistant is on the line for it: what it plays is its to stop, told by words.
    fn assistant(&self, device: &str) -> bool {
        let _ = device;
        false
    }
    /// Words given to the device's own assistant as if said to it aloud: whether the device took them.
    fn tell_assistant(&self, device: &str, words: String) -> BoxFuture<'static, bool> {
        let _ = (device, words);
        Box::pin(async { false })
    }
}

/// The gateway's own way for a stream (gateway/media/stream.rs): the link the station fetches it by, or why not.
pub trait StreamRelay: Send + Sync {
    fn relay(&self, url: &str, media_base: Option<&str>) -> Result<String, String>;
}

/// A stream a device was silent on by itself.
struct Way {
    device: String,
    /// The stream's own link.
    url: String,
    /// The gateway's link it was given last.
    link: String,
    since: Instant,
}

pub struct PlaybackWatch {
    me: Weak<PlaybackWatch>,
    player: Arc<MediaPlayer>,
    sink: OnceLock<Arc<dyn PlaybackSink>>,
    pusher: OnceLock<Arc<dyn Pusher>>,
    /// The computer's own player (here.rs): the pusher of the device `computer`.
    here: OnceLock<Arc<dyn Pusher>>,
    relay: OnceLock<Arc<dyn StreamRelay>>,
    /// The plays a retry is waiting to answer, by device: the play id that went silent.
    retries: Mutex<Vec<(String, String)>>,
    /// Plays that start after the speech before them (`start_later`), by device: their silence is not counted yet.
    deferred: Mutex<Vec<(String, String)>>,
    /// The streams that start through the gateway at once.
    ways: Mutex<Vec<Way>>,
    silent_after: Duration,
    way_for: Duration,
}

impl PlaybackWatch {
    /// The watch over a player: every item it starts is timed.
    pub fn new(player: Arc<MediaPlayer>) -> Arc<PlaybackWatch> {
        PlaybackWatch::with(player, SILENT_AFTER)
    }

    pub fn with(player: Arc<MediaPlayer>, silent_after: Duration) -> Arc<PlaybackWatch> {
        PlaybackWatch::timed(player, silent_after, WAY_FOR)
    }

    fn timed(player: Arc<MediaPlayer>, silent_after: Duration, way_for: Duration) -> Arc<PlaybackWatch> {
        let watch = Arc::new_cyclic(|me| PlaybackWatch {
            me: me.clone(),
            player: player.clone(),
            sink: OnceLock::new(),
            pusher: OnceLock::new(),
            here: OnceLock::new(),
            relay: OnceLock::new(),
            retries: Mutex::new(Vec::new()),
            deferred: Mutex::new(Vec::new()),
            ways: Mutex::new(Vec::new()),
            silent_after,
            way_for,
        });
        let me = Arc::downgrade(&watch);
        player.on_start(Box::new(move |device, play_id| {
            if let Some(watch) = me.upgrade() {
                watch.started(device, play_id);
            }
        }));
        let me = Arc::downgrade(&watch);
        player.on_replace(Box::new(move |device, replaced| {
            if let Some(watch) = me.upgrade() {
                watch.replaced(device, replaced);
            }
        }));
        let me = Arc::downgrade(&watch);
        player.on_way(Box::new(move |device, item| me.upgrade()?.known_way(device, item)));
        watch
    }

    /// Another play took the place of one that went on: its plugin hears it stopped, its request notes it — the
    /// radio's «играет N мин» does not stay under the music that came after it.
    fn replaced(&self, device: &str, replaced: &PlayerState) {
        let Some(item) = replaced.queue.get(replaced.index) else { return };
        self.tell(
            device,
            &replaced.play_id,
            replaced.request.clone(),
            item,
            PlaybackNews::Stopped,
            replaced.via_gateway(),
        );
    }

    pub fn set_sink(&self, sink: Arc<dyn PlaybackSink>) {
        let _ = self.sink.set(sink);
    }

    pub fn set_pusher(&self, pusher: Arc<dyn Pusher>) {
        let _ = self.pusher.set(pusher);
    }

    pub fn set_relay(&self, relay: Arc<dyn StreamRelay>) {
        let _ = self.relay.set(relay);
    }

    /// The computer's own player takes the device `computer`'s commands (here.rs).
    pub fn set_here(&self, here: Arc<dyn Pusher>) {
        let _ = self.here.set(here);
    }

    /// Whether the computer plays by itself now: its player is there and the DuoWave app follows it.
    pub fn plays_here(&self) -> bool {
        self.here.get().is_some_and(|here| here.ready())
    }

    /// Who takes a device's commands: the computer's own player for `computer`, the stations' link for the rest.
    fn pusher_for(&self, device: &str) -> Option<&Arc<dyn Pusher>> {
        if device == crate::core::origin::COMPUTER {
            return self.here.get();
        }
        self.pusher.get()
    }

    /// A command to the device's station on the line now (`*`: the newest): whether one took it.
    pub fn push(&self, device: &str, command: Command) -> bool {
        self.pusher_for(device).is_some_and(|pusher| pusher.push(device, command))
    }

    /// Whether the device's own assistant is on the line for it (`Pusher::assistant`).
    pub fn assistant(&self, device: &str) -> bool {
        self.pusher_for(device).is_some_and(|pusher| pusher.assistant(device))
    }

    /// Words given to the device's own assistant, within `ASSISTANT_WAIT`: whether the device took them.
    pub async fn tell_assistant(&self, device: &str, words: &str) -> bool {
        let Some(pusher) = self.pusher_for(device) else { return false };
        let told = pusher.tell_assistant(device, words.to_string());
        tokio::time::timeout(ASSISTANT_WAIT, told).await.unwrap_or(false)
    }

    /// The gateway's own link for a stream (`/media/stream/…`), or why not; None — no relay here.
    pub fn relay_link(&self, url: &str, media_base: Option<&str>) -> Option<Result<String, String>> {
        self.relay.get().map(|relay| relay.relay(url, media_base))
    }

    fn ways(&self) -> std::sync::MutexGuard<'_, Vec<Way>> {
        self.ways.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The device was silent on this stream by itself, and the gateway gives it on by `link` now. Only a live radio: the
    /// relay cannot go on from the middle of a track, so a track keeps its own link for the next time.
    fn keep_way(&self, device: &str, item: &MediaItem, link: &str) {
        if item.r#type != LIVE {
            return;
        }
        let url = item.url.as_str();
        let mut ways = self.ways();
        ways.retain(|way| way.since.elapsed() < self.way_for && !(way.device == device && way.url == url));
        // Kept in the order of their silence.
        if ways.len() >= MAX_WAYS {
            ways.remove(0);
        }
        ways.push(Way { device: device.into(), url: url.into(), link: link.into(), since: Instant::now() });
    }

    /// The gateway's link for a stream the device was silent on lately; None — its own link is tried.
    fn known_way(&self, device: &str, item: &MediaItem) -> Option<String> {
        let mut ways = self.ways();
        let way = ways.iter_mut().find(|way| way.device == device && way.url == item.url)?;
        if way.since.elapsed() >= self.way_for {
            return None;
        }
        let link = self.relay_link(&item.url, self.player.media_base(device).as_deref())?.ok()?;
        way.link.clone_from(&link);
        tracing::info!(target: "skills", "{device}: «{}» goes through the gateway at once: silent by itself lately", item.title);
        Some(link)
    }

    /// The gateway's way did not play either: the next time the stream's own link is tried first.
    fn forget_way(&self, device: &str, link: &str) {
        self.ways().retain(|way| !(way.device == device && way.link == link));
    }

    /// The player's word of an item (the station's `vgw_media_on_*` callback, the computer's player page): the
    /// player and the watch hear it, and what plays next, if anything, comes back. The watch hears of the item the
    /// word is about: after the player took a start of its queued item, before an end moves it on to the next.
    pub fn heard(&self, device: &str, event: PlayerEvent, play_id: &str) -> Option<Vec<Command>> {
        if event != PlayerEvent::Started {
            self.on_event(device, event, play_id);
        }
        let next = self.player.on_event(device, event, play_id, crate::utils::time::now_ms());
        if event == PlayerEvent::Started {
            self.on_event(device, PlayerEvent::Started, play_id);
        }
        next
    }

    /// An item started: the station has `silent_after` to say so.
    fn started(&self, device: &str, play_id: &str) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        let (me, device, play_id, wait) = (self.me.clone(), device.to_string(), play_id.to_string(), self.silent_after);
        runtime.spawn(async move {
            tokio::time::sleep(wait).await;
            if let Some(watch) = me.upgrade() {
                watch.check_silence(&device, &play_id);
            }
        });
    }

    fn check_silence(&self, device: &str, play_id: &str) {
        if self.is_deferred(device, play_id) {
            return;
        }
        let Some((item, state)) = self.player.current(device) else { return };
        if state.play_id != play_id || state.state != PlayState::Starting || state.stopped_unbegun() {
            return;
        }
        let via_gateway = state.via_gateway();
        if via_gateway {
            self.forget_way(device, &item.url);
        }
        let seconds = self.silent_after.as_secs().max(1);
        let relayed = (!via_gateway)
            .then(|| self.relay.get())
            .flatten()
            .filter(|_| self.pusher_for(device).is_some())
            .filter(|_| item.url.starts_with("http://") || item.url.starts_with("https://"))
            .map(|relay| relay.relay(&item.url, self.player.media_base(device).as_deref()));
        let retrying = matches!(relayed, Some(Ok(_)));
        self.tell(
            device,
            play_id,
            state.request.clone(),
            &item,
            PlaybackNews::Silent { seconds, retrying },
            via_gateway,
        );
        match relayed {
            Some(Ok(url)) => {
                if self.player.reroute(device, play_id, &url) {
                    self.keep_way(device, &item, &url);
                    tracing::info!(target: "skills", "{device}: «{}» silent {seconds} s — through the gateway now", item.title);
                    self.retry(device, play_id);
                }
            }
            Some(Err(why)) => {
                tracing::info!(target: "skills", "{device}: «{}» silent {seconds} s; the gateway's way is closed: {why}", item.title)
            }
            None => {}
        }
    }

    /// Plays the current item of `play_id` anew (a new link, a new queue): a push the station calls back for.
    pub fn retry(&self, device: &str, play_id: &str) -> bool {
        let Some(pusher) = self.pusher_for(device) else { return false };
        self.retries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((device.to_string(), play_id.to_string()));
        pusher.push(device, Command::AskAgain { play_id: play_id.to_string() })
    }

    fn deferred(&self) -> std::sync::MutexGuard<'_, Vec<(String, String)>> {
        self.deferred.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn is_deferred(&self, device: &str, play_id: &str) -> bool {
        self.deferred().iter().any(|(waiting, id)| waiting == device && id == play_id)
    }

    /// The play `play_id` (already the player's) starts after `delay` — the speech before it: the station is asked
    /// then, through the same callback as a retry, and its silence is counted from there. An answer that says a lot
    /// and then plays (the morning show) is not cut by its own music. False when no station can be asked later.
    pub fn start_later(&self, device: &str, play_id: &str, delay: Duration) -> bool {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return false };
        if self.pusher_for(device).is_none() {
            return false;
        }
        self.deferred().push((device.to_string(), play_id.to_string()));
        let (me, device, play_id) = (self.me.clone(), device.to_string(), play_id.to_string());
        runtime.spawn(async move {
            tokio::time::sleep(delay).await;
            let Some(watch) = me.upgrade() else { return };
            let current = watch.player.current(&device).is_some_and(|(_, state)| state.play_id == play_id);
            if current && watch.is_deferred(&device, &play_id) {
                watch.retry(&device, &play_id);
            } else {
                // The person went on meanwhile («стоп», another request): nothing waits any more.
                watch.deferred().retain(|(waiting, id)| !(*waiting == device && *id == play_id));
            }
        });
        true
    }

    /// The station's callback to the retry: the item anew, if that play still waits for it.
    pub fn retried(&self, device: &str, play_id: &str) -> Option<Vec<Command>> {
        self.deferred().retain(|(waiting, id)| !(waiting == device && id == play_id));
        let waited = {
            let mut retries = self.retries.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let before = retries.len();
            retries.retain(|(waiting, id)| !(waiting == device && id == play_id));
            retries.len() != before
        };
        let current = self.player.current(device).filter(|(_, state)| state.play_id == play_id);
        if !waited || current.is_none() {
            return None;
        }
        self.player.step(device, 0, 0)
    }

    /// A plugin answered a silence or a failure with what to play instead: the queue in place of this play's, played
    /// now. False when the play is over (the person went on or stopped it, too many did not begin).
    pub fn replace(&self, device: &str, play_id: &str, queue: Vec<MediaItem>) -> bool {
        self.player.replace(device, play_id, queue) && self.retry(device, play_id)
    }

    /// Nothing plays in place of an item that does not sound: whoever asked for it is told, once — when nothing of what
    /// they asked for sounded before it.
    pub fn nothing_instead(&self, report: &PlaybackReport) {
        let Some(asked) = self.player.take_asked(&report.device, &report.play_id) else { return };
        tracing::info!(target: "skills", "{}: «{}» did not begin, nor anything in its place", report.device, report.item.title);
        if let Some(sink) = self.sink.get() {
            sink.unplayed(report, &asked);
        }
    }

    /// One of the station's callbacks for our player.
    pub fn on_event(&self, device: &str, event: PlayerEvent, play_id: &str) {
        let Some((item, state)) = self.player.current(device) else { return };
        if state.play_id != play_id {
            return;
        }
        let news = match event {
            PlayerEvent::Started => PlaybackNews::Started,
            PlayerEvent::Stopped => PlaybackNews::Stopped,
            PlayerEvent::Finished => PlaybackNews::Finished,
            PlayerEvent::Failed => PlaybackNews::Failed,
        };
        let via_gateway = state.via_gateway();
        if via_gateway && news == PlaybackNews::Failed {
            self.forget_way(device, &item.url);
        }
        self.tell(device, play_id, state.request.clone(), &item, news, via_gateway);
    }

    fn tell(
        &self,
        device: &str,
        play_id: &str,
        request: Option<String>,
        item: &MediaItem,
        news: PlaybackNews,
        via_gateway: bool,
    ) {
        let report = PlaybackReport {
            device: device.to_string(),
            play_id: play_id.to_string(),
            request,
            item: item.clone(),
            news,
            via_gateway,
        };
        let answers = self.sink.get().is_some_and(|sink| sink.report(&report));
        if news.is_over() && !answers {
            self.nothing_instead(&report);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, url: &str) -> MediaItem {
        MediaItem {
            id: id.into(),
            title: id.into(),
            url: url.into(),
            format: "MP3".into(),
            codec: None,
            r#type: "FmRadio".into(),
            subtitle: None,
            image_url: None,
            duration_ms: None,
        }
    }

    /// What was told of the player. The second: an app is asked what to play instead.
    #[derive(Default)]
    struct Heard(Mutex<Vec<(Option<String>, String)>>, std::sync::atomic::AtomicBool);

    impl PlaybackSink for Heard {
        fn report(&self, report: &PlaybackReport) -> bool {
            self.0
                .lock()
                .unwrap()
                .push((report.request.clone(), report.news.note(&report.item.title, report.via_gateway)));
            self.1.load(std::sync::atomic::Ordering::Relaxed)
        }

        fn unplayed(&self, report: &PlaybackReport, asked: &Origin) {
            self.0.lock().unwrap().push((None, format!("{} is told: {}", asked.device, report.item.title)));
        }
    }

    #[derive(Default)]
    struct Pushed(Mutex<Vec<(String, String)>>);

    impl Pusher for Pushed {
        fn push(&self, device: &str, command: Command) -> bool {
            self.0.lock().unwrap().push((device.to_string(), command.name().to_string()));
            true
        }
    }

    struct Relay;

    impl StreamRelay for Relay {
        fn relay(&self, url: &str, media_base: Option<&str>) -> Result<String, String> {
            if url.contains("aac") {
                return Err("AAC здесь не перекодировать".into());
            }
            Ok(format!("{}/stream/t1", media_base.unwrap_or("http://gw/media")))
        }
    }

    #[tokio::test]
    async fn notes_the_stations_answers_in_the_request_and_takes_the_gateways_way_for_a_silent_stream() {
        let player = Arc::new(MediaPlayer::new());
        let watch = PlaybackWatch::with(player.clone(), Duration::from_millis(30));
        let (heard, pushed) = (Arc::new(Heard::default()), Arc::new(Pushed::default()));
        watch.set_sink(heard.clone());
        watch.set_pusher(pushed.clone());
        watch.set_relay(Arc::new(Relay));
        player.note_request("kitchen", "r1", Some("http://192.0.2.10/media".into()));

        // «Хит FM» starts: the request hears it.
        player.play("kitchen", vec![item("hit", "https://hitfm.example/hit.mp3")], 0, 0);
        let play = player.current("kitchen").unwrap().1.play_id;
        player.on_event("kitchen", PlayerEvent::Started, &play, 1);
        watch.on_event("kitchen", PlayerEvent::Started, &play);
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(
            heard.0.lock().unwrap().as_slice(),
            [(Some("r1".to_string()), "колонка начала играть: hit".to_string())]
        );

        // «Джаз» stays silent: the gateway's way next, the station told through a push.
        player.play("kitchen", vec![item("jazz", "https://jazz.example/jazz-128.mp3")], 0, 0);
        let silent = player.current("kitchen").unwrap().1.play_id;
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(heard.0.lock().unwrap().last().unwrap().1.contains("молчит 1 с: jazz — пробую через хаб"));
        assert_eq!(pushed.0.lock().unwrap().as_slice(), [("kitchen".to_string(), "ask_again".to_string())]);
        assert_eq!(player.current("kitchen").unwrap().0.url, "http://192.0.2.10/media/stream/t1");
        let again = watch.retried("kitchen", &silent).expect("the station's callback gets the item anew");
        assert_eq!(again[0].played().unwrap().0.url, "http://192.0.2.10/media/stream/t1");
        assert!(watch.retried("kitchen", &silent).is_none(), "once");

        // Through the gateway too silent: told, no third way.
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(heard.0.lock().unwrap().last().unwrap().1.ends_with("молчит 1 с: jazz (через хаб)"));
        assert_eq!(pushed.0.lock().unwrap().len(), 1);

        // An AAC stream where it cannot be transcoded: silent, and the plugin will hear it, nothing pushed.
        player.play("kitchen", vec![item("record", "https://record.example/rr_main96.aac")], 0, 0);
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(heard.0.lock().unwrap().last().unwrap().1.ends_with("молчит 1 с: record"));
        assert_eq!(pushed.0.lock().unwrap().len(), 1);

        // A plugin's next station in place of the silent one.
        let record = player.current("kitchen").unwrap().1.play_id;
        assert!(watch.replace("kitchen", &record, vec![item("relax", "https://relax.example/r.mp3")]));
        let next = watch.retried("kitchen", &record).unwrap();
        assert_eq!(next[0].played().unwrap().0.url, "https://relax.example/r.mp3");
    }

    /// Owner, 23.12: every «включи радио» waited 5 s for the station's own way again. Kept like a cache, not for good.
    #[tokio::test]
    async fn a_stream_the_station_was_silent_on_goes_through_the_gateway_at_once_for_a_while() {
        /// A link per stream, as the gateway's tokens are.
        struct Links;
        impl StreamRelay for Links {
            fn relay(&self, url: &str, _: Option<&str>) -> Result<String, String> {
                Ok(format!("http://gw/media/stream/{}", url.rsplit('/').next().unwrap_or_default()))
            }
        }
        const JAZZ: (&str, &str) = ("https://jazz.example/jazz", "http://gw/media/stream/jazz");
        let player = Arc::new(MediaPlayer::new());
        let watch = PlaybackWatch::timed(player.clone(), Duration::from_millis(40), Duration::from_millis(600));
        watch.set_pusher(Arc::new(Pushed::default()));
        watch.set_relay(Arc::new(Links));
        let play = |device: &str| {
            let queue = vec![item("jazz", JAZZ.0), item("rock", "https://rock.example/rock")];
            player.play(device, queue, 0, 0)[0].played().unwrap().0.url.clone()
        };
        let says = |device: &str, event: PlayerEvent| {
            let id = player.current(device).unwrap().1.play_id;
            watch.heard(device, event, &id);
        };
        let silence = || tokio::time::sleep(Duration::from_millis(80));

        // The first time: silent, then through the gateway, and there it plays.
        assert_eq!(play("kitchen"), JAZZ.0);
        let first = player.current("kitchen").unwrap().1.play_id;
        silence().await;
        let since = Instant::now();
        assert_eq!(watch.retried("kitchen", &first).unwrap()[0].played().unwrap().0.url, JAZZ.1);
        says("kitchen", PlayerEvent::Started);

        // The next time at once; another stream and another station have ways of their own.
        assert_eq!(play("kitchen"), JAZZ.1);
        says("kitchen", PlayerEvent::Started);
        assert_eq!(player.step("kitchen", 1, 0).unwrap()[0].played().unwrap().0.url, "https://rock.example/rock");
        says("kitchen", PlayerEvent::Started);
        assert_eq!(play("bedroom"), JAZZ.0);
        says("bedroom", PlayerEvent::Started);

        // Its time counts from the silence, not from the last play: then the station's own way is tried again.
        tokio::time::sleep(Duration::from_millis(620).saturating_sub(since.elapsed())).await;
        assert_eq!(play("kitchen"), JAZZ.0);
        silence().await;
        assert_eq!(play("kitchen"), JAZZ.1);

        // Silent through the gateway too, or failed there: forgotten at once.
        silence().await;
        assert_eq!(play("kitchen"), JAZZ.0);
        silence().await;
        assert_eq!(play("kitchen"), JAZZ.1);
        says("kitchen", PlayerEvent::Failed);
        assert_eq!(play("kitchen"), JAZZ.0);
    }

    #[test]
    fn no_more_than_a_hundred_such_streams_are_kept() {
        let watch = PlaybackWatch::with(Arc::new(MediaPlayer::new()), SILENT_AFTER);
        watch.set_relay(Arc::new(Relay));
        for n in 0..MAX_WAYS + 5 {
            watch.keep_way("kitchen", &item("r", &format!("https://radio.example/{n}")), "http://gw/media/stream/t1");
        }
        // A track goes on from where it was paused, and the relay cannot: not kept.
        let track = MediaItem { r#type: "Track".into(), ..item("t", "https://music.example/t.mp3") };
        watch.keep_way("kitchen", &track, "http://gw/media/stream/t2");
        assert!(watch.known_way("kitchen", &track).is_none());
        assert_eq!(watch.ways().len(), MAX_WAYS);
        let known = |n: usize| watch.known_way("kitchen", &item("r", &format!("https://radio.example/{n}"))).is_some();
        assert!(!known(4) && known(5) && known(MAX_WAYS + 4), "the oldest go first");
    }

    /// Review J10: another play over the radio — its plugin hears the radio stopped (`player.stopped`), in the radio's
    /// own request; the station's late word of it is not told twice. The same item again is no stop, nor is one that
    /// the station stopped or that ended: those were told already.
    #[tokio::test]
    async fn an_item_another_play_took_the_place_of_is_told_stopped() {
        let player = Arc::new(MediaPlayer::new());
        let watch = PlaybackWatch::with(player.clone(), Duration::from_secs(60));
        let heard = Arc::new(Heard::default());
        watch.set_sink(heard.clone());
        let notes = || heard.0.lock().unwrap().clone();
        let started = |at: u64| {
            let play = player.current("kitchen").unwrap().1.play_id;
            player.on_event("kitchen", PlayerEvent::Started, &play, at);
            play
        };

        // «Хит FM» plays; «включи мою музыку» over it: the radio is told stopped, in the radio's request.
        player.note_request("kitchen", "r1", None);
        player.play("kitchen", vec![item("hit", "https://hitfm.example/hit.mp3")], 0, 0);
        let radio = started(1);
        player.note_request("kitchen", "r2", None);
        player.play("kitchen", vec![item("a", "http://gw/media/a.mp3"), item("b", "http://gw/media/b.mp3")], 0, 0);
        assert_eq!(notes(), [(Some("r1".to_string()), "колонка остановила: hit".to_string())]);
        watch.on_event("kitchen", PlayerEvent::Stopped, &radio);
        assert_eq!(notes().len(), 1, "the station's late word of it is not told again");

        // A track not started yet is no stop; a started one that «дальше» leaves is.
        assert!(player.step("kitchen", 1, 0).is_some());
        assert_eq!(notes().len(), 1);
        started(2);
        assert!(player.step("kitchen", -1, 0).is_some());
        assert_eq!(notes().last().unwrap().1, "колонка остановила: b");

        // The same item again — «сначала», a retry — goes on: no stop.
        started(3);
        assert!(player.step("kitchen", 0, 0).is_some());
        assert_eq!(notes().len(), 2);

        // Paused by us and stopped by the station: told by its own word, not again by the next play.
        let paused = started(4);
        player.stopping("kitchen", 5);
        player.on_event("kitchen", PlayerEvent::Stopped, &paused, 6);
        player.play("kitchen", vec![item("hit", "https://hitfm.example/hit.mp3")], 0, 0);
        assert_eq!(notes().len(), 2);
    }

    /// 31.12: «Включаю», every station refused, and nobody was told. Whoever asked is told, once, when nothing of it
    /// began: not when something sounded, not when they stopped it, and nobody when no words began it.
    #[tokio::test]
    async fn whoever_asked_is_told_once_when_nothing_of_it_began() {
        let player = Arc::new(MediaPlayer::new());
        let watch = PlaybackWatch::with(player.clone(), Duration::from_millis(30));
        let (heard, pushed) = (Arc::new(Heard::default()), Arc::new(Pushed::default()));
        watch.set_sink(heard.clone());
        watch.set_pusher(pushed.clone());
        let asked = Origin::computer(crate::core::origin::Activator::Text);
        let play = |id: &str, by: Option<&Origin>| {
            player.play_for("kitchen", vec![item(id, "https://radio.example/a")], 0, 0, by);
            player.current("kitchen").unwrap().1.play_id
        };
        let silence = || tokio::time::sleep(Duration::from_millis(80));
        let told = || -> Vec<String> {
            let heard = heard.0.lock().unwrap();
            heard.iter().filter(|(_, note)| note.contains("is told")).map(|(_, note)| note.clone()).collect()
        };

        let refused = play("jazz", Some(&asked));
        watch.heard("kitchen", PlayerEvent::Failed, &refused);
        assert_eq!(told(), ["computer is told: jazz"]);
        watch.heard("kitchen", PlayerEvent::Failed, &refused);
        assert_eq!(told().len(), 1, "once");
        play("rock", Some(&asked));
        silence().await;
        assert_eq!(told().last().unwrap(), "computer is told: rock", "silent, with no other way for it");

        // It sounded, and broke off later; a button's play; one the person stopped before it began.
        let sounded = play("pop", Some(&asked));
        watch.heard("kitchen", PlayerEvent::Started, &sounded);
        watch.heard("kitchen", PlayerEvent::Failed, &sounded);
        play("disco", None);
        silence().await;
        play("folk", Some(&asked));
        player.stopping("kitchen", 1);
        let notes = heard.0.lock().unwrap().len();
        silence().await;
        assert_eq!(heard.0.lock().unwrap().len(), notes, "stopped: its silence is no news");
        assert_eq!(told().len(), 2);

        // An app has another station: nobody is told until it has none, and the words are the first ones' still.
        heard.1.store(true, std::sync::atomic::Ordering::Relaxed);
        let first = play("jazz", Some(&asked));
        watch.heard("kitchen", PlayerEvent::Failed, &first);
        assert!(watch.replace("kitchen", &first, vec![item("blues", "https://radio.example/b")]));
        watch.retried("kitchen", &first).unwrap();
        let (blues, state) = player.current("kitchen").unwrap();
        watch.heard("kitchen", PlayerEvent::Failed, &state.play_id);
        assert_eq!(told().len(), 2, "the app is asked again");
        let report = PlaybackReport {
            device: "kitchen".into(),
            play_id: state.play_id.clone(),
            request: None,
            item: blues,
            news: PlaybackNews::Failed,
            via_gateway: false,
        };
        watch.nothing_instead(&report);
        watch.nothing_instead(&report);
        assert_eq!(told()[2..], ["computer is told: blues"]);
    }

    #[tokio::test]
    async fn starts_the_music_after_the_speech_before_it_and_counts_its_silence_from_there() {
        let player = Arc::new(MediaPlayer::new());
        let watch = PlaybackWatch::with(player.clone(), Duration::from_millis(30));
        let (heard, pushed) = (Arc::new(Heard::default()), Arc::new(Pushed::default()));
        watch.set_sink(heard.clone());
        watch.set_pusher(pushed.clone());
        watch.set_relay(Arc::new(Relay));

        // The morning show speaks first: its music waits, and the wait is no silence.
        player.play("kitchen", vec![item("fire", "https://music.example/fire.mp3")], 0, 0);
        let play = player.current("kitchen").unwrap().1.play_id;
        assert!(watch.start_later("kitchen", &play, Duration::from_millis(80)));
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(heard.0.lock().unwrap().is_empty() && pushed.0.lock().unwrap().is_empty());
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(pushed.0.lock().unwrap().as_slice(), [("kitchen".to_string(), "ask_again".to_string())]);
        let now = watch.retried("kitchen", &play).expect("the station's callback gets the music");
        assert_eq!(now[0].played().unwrap().0.url, "https://music.example/fire.mp3");
        // From here its silence counts.
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(heard.0.lock().unwrap().last().unwrap().1.contains("молчит 1 с: fire"));

        // «Стоп» during the speech: nothing is asked later.
        player.play("kitchen", vec![item("sea", "https://music.example/sea.mp3")], 0, 0);
        let play = player.current("kitchen").unwrap().1.play_id;
        assert!(watch.start_later("kitchen", &play, Duration::from_millis(30)));
        player.play("kitchen", vec![item("other", "https://music.example/other.mp3")], 0, 0);
        let pushes = pushed.0.lock().unwrap().len();
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(pushed.0.lock().unwrap().len() <= pushes + 1, "the other play may be retried, not the sea");
        assert!(watch.retried("kitchen", &play).is_none());
    }
}
