//! Our media as skills: radio from our station list, music from our library, recorded tales,
//! and the control of what our player plays.

use std::sync::Arc;

use futures::future::BoxFuture;

use super::favorites::Favorites;
use super::media_types::MediaKind;
use super::player::{MediaPlayer, OUR_AUDIO_PLAY_VERIFIED};
use super::sources::MediaSources;
use crate::ear::Command;
use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::commands::say;
use crate::skills::js;
use crate::skills::own::playback_skill::{PlayerAction, PlayerControl};
use crate::skills::skill::{ExecutionContext, Outcome, OwnSkill};
use crate::utils::time::now_ms;

/// Radio from the radio sources — our station list, a plugin's catalog: each station's own stream, as Yandex plays
/// radio.
pub struct RadioSkill {
    sources: Arc<MediaSources>,
    player: Arc<MediaPlayer>,
}

impl RadioSkill {
    pub fn new(sources: Arc<MediaSources>, player: Arc<MediaPlayer>) -> RadioSkill {
        RadioSkill { sources, player }
    }

    async fn play(&self, intent: &Intent, context: &ExecutionContext) -> anyhow::Result<Outcome> {
        let query = js::string_param(&intent.params, "station").map(str::to_string);
        let base = context.media_base_url.clone();
        let no_station = || Outcome::handed_on(context, say(&context.language, "media.no_station", &[]));
        let Some((source, found)) = self.sources.find(MediaKind::Radio, query, base.clone()).await else {
            return Ok(no_station());
        };
        let Some(first) = found.into_iter().next() else {
            return Ok(no_station());
        };
        // The rest of that source's list after the match: "дальше" switches the station.
        let all = source.search(None, base).await;
        let mut queue = vec![first.clone()];
        queue.extend(all.into_iter().filter(|item| item.id != first.id));
        Ok(Outcome::commands(self.player.play_for(&context.device_tag, queue, 0, 0, context.asked.as_ref())))
    }
}

impl OwnSkill for RadioSkill {
    fn capability(&self) -> CapabilityName {
        CapabilityName::Radio
    }

    fn verified(&self, _intent: &Intent) -> bool {
        OUR_AUDIO_PLAY_VERIFIED
    }

    fn available(&self) -> bool {
        self.sources.available(MediaKind::Radio)
    }

    fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        Box::pin(self.play(intent, context))
    }
}

/// Music from the music sources (our folder, a plugin's library) through our /media: «включи любимое» plays what
/// was liked, a shuffle leaves out what was disliked.
pub struct MusicSkill {
    sources: Arc<MediaSources>,
    player: Arc<MediaPlayer>,
    favorites: Option<Arc<Favorites>>,
}

impl MusicSkill {
    pub fn new(sources: Arc<MediaSources>, player: Arc<MediaPlayer>, favorites: Option<Arc<Favorites>>) -> MusicSkill {
        MusicSkill { sources, player, favorites }
    }

    async fn play(&self, intent: &Intent, context: &ExecutionContext) -> anyhow::Result<Outcome> {
        let query = js::string_param(&intent.params, "query").map(str::to_string);
        let base = context.media_base_url.clone();
        let found = self.sources.find(MediaKind::Music, query.clone(), base.clone()).await;
        let mut items = found.map(|(_, items)| items).unwrap_or_default();
        if js::truthy(intent.params.get("favorites")) {
            let liked = self.favorites.as_ref().map(|favorites| favorites.liked()).unwrap_or_default();
            items = self
                .sources
                .all(MediaKind::Music, base)
                .await
                .into_iter()
                .filter(|item| liked.contains(&item.id))
                .collect();
            if items.is_empty() {
                return Ok(Outcome::handed_on(context, say(&context.language, "media.no_favorites", &[])));
            }
        } else if let (None, Some(favorites)) = (query.as_ref().filter(|query| !query.is_empty()), &self.favorites) {
            // Asked for anything: what was disliked stays out; asked by name, it plays.
            let disliked = favorites.disliked();
            items.retain(|item| !disliked.contains(&item.id));
        }
        if items.is_empty() {
            let Some(query) = query.filter(|query| !query.is_empty()) else {
                return Ok(Outcome::handed_on(context, say(&context.language, "media.no_music", &[])));
            };
            let not_found = say(&context.language, "media.not_found", &[("query", &query)]);
            // «Свой + Яндекс»: what is not in one's own music is Yandex's to play, by name and by mood alike
            // (29.12.2026: a person's «расслабляющая музыка» ended here in «ничего не нашлось», and in the radio).
            if context.yandex_next {
                return Ok(Outcome::handed_on(context, not_found));
            }
            // Without Yandex, asked by mood or genre («что-нибудь спокойное»): the radio may have it.
            let radio = self.sources.find(MediaKind::Radio, Some(query.clone()), context.media_base_url.clone()).await;
            if let Some((_, stations)) = radio.filter(|(_, stations)| !stations.is_empty()) {
                let title = stations[0].title.clone();
                let asked = context.asked.as_ref();
                let mut outcome = Outcome::commands(self.player.play_for(&context.device_tag, stations, 0, 0, asked));
                outcome.speech = Some(say(&context.language, "media.radio_instead", &[("title", &title)]));
                return Ok(outcome);
            }
            return Ok(Outcome::speech(not_found));
        }
        items.truncate(50);
        Ok(Outcome::commands(self.player.play_for(&context.device_tag, items, 0, 0, context.asked.as_ref())))
    }
}

impl OwnSkill for MusicSkill {
    fn capability(&self) -> CapabilityName {
        CapabilityName::Music
    }

    fn verified(&self, _intent: &Intent) -> bool {
        OUR_AUDIO_PLAY_VERIFIED
    }

    fn available(&self) -> bool {
        self.sources.available(MediaKind::Music)
    }

    fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        Box::pin(self.play(intent, context))
    }
}

/// Tales: a recorded one from our shelf, played by the player (pause and "продолжи" work). One nobody recorded is the
/// talking model's to tell, with the home's skills (28.12: the app «Сказки» and the model's tool for it are gone).
pub struct TalesSkill {
    /// The tales sources: our recorded tales and audiobooks, a plugin's.
    shelf: Arc<MediaSources>,
    player: Arc<MediaPlayer>,
}

impl TalesSkill {
    pub fn new(shelf: Arc<MediaSources>, player: Arc<MediaPlayer>) -> TalesSkill {
        TalesSkill { shelf, player }
    }

    async fn play(&self, intent: &Intent, context: &ExecutionContext) -> anyhow::Result<Outcome> {
        let topic = js::string_param(&intent.params, "topic")
            .or_else(|| js::string_param(&intent.params, "query"))
            .filter(|topic| !topic.is_empty())
            .map(str::to_string);
        let found = self.shelf.find(MediaKind::Tales, topic.clone(), context.media_base_url.clone()).await;
        let mut found = found.map(|(_, items)| items).unwrap_or_default();
        // The best match first, and of a shelf kept by languages (`tales/<code>/`) the one in the person's.
        found.sort_by_key(|item| match item.id.split('/').collect::<Vec<_>>().as_slice() {
            [_, folder, _, ..] if *folder == context.language => 0,
            [_, folder, _, ..] if folder.len() == 2 => 2,
            _ => 1,
        });
        if let Some(recorded) = found.into_iter().next() {
            let asked = context.asked.as_ref();
            return Ok(Outcome::commands(self.player.play_for(&context.device_tag, vec![recorded], 0, 0, asked)));
        }
        let language = &context.language;
        let words = match (intent.action.as_str(), topic) {
            ("audiobook", Some(topic)) => say(language, "media.no_audiobook", &[("topic", &topic)]),
            ("audiobook", None) => say(language, "media.no_audiobooks", &[]),
            (_, Some(topic)) => say(language, "media.not_found", &[("query", &topic)]),
            (_, None) => say(language, "media.no_tales", &[]),
        };
        Ok(Outcome::handed_on(context, words))
    }
}

impl OwnSkill for TalesSkill {
    fn capability(&self) -> CapabilityName {
        CapabilityName::Tales
    }

    fn verified(&self, _intent: &Intent) -> bool {
        OUR_AUDIO_PLAY_VERIFIED
    }

    /// «Включи сказку» in a home with no recordings: the model tells one.
    fn leaves_to_model(&self, intent: &Intent) -> bool {
        intent.action == "tell" && !self.shelf.available(MediaKind::Tales)
    }

    fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        Box::pin(self.play(intent, context))
    }
}

/// Next, previous and continue for what our player plays: a new audio_play from its queue; likes of its tracks.
pub struct MediaControl {
    player: Arc<MediaPlayer>,
    favorites: Option<Arc<Favorites>>,
}

impl MediaControl {
    pub fn new(player: Arc<MediaPlayer>, favorites: Option<Arc<Favorites>>) -> MediaControl {
        MediaControl { player, favorites }
    }
}

impl PlayerControl for MediaControl {
    fn rate(&self, liked: bool, context: &ExecutionContext) -> Option<Outcome> {
        let (item, _) = self.player.current(&context.device_tag)?;
        let favorites = self.favorites.as_ref()?;
        let language = context.language.as_str();
        if item.r#type != "Track" {
            return Some(Outcome::speech(say(language, "media.only_songs", &[])));
        }
        let changed = favorites.rate(&item, liked, context.now);
        if liked {
            return Some(Outcome::speech(say(
                language,
                if changed { "media.liked" } else { "media.already_liked" },
                &[],
            )));
        }
        // A dislike skips it too, as on Alice; at the end of the queue the music stops.
        let next = self.player.step(&context.device_tag, 1, 0);
        if next.is_none() {
            self.player.stopping(&context.device_tag, now_ms());
        }
        Some(Outcome::said(say(language, "media.disliked", &[]), next.unwrap_or_else(|| vec![Command::StopPlayer])))
    }

    fn describe(&self, device_tag: &str, language: &str) -> Option<String> {
        let (item, _) = self.player.current(device_tag)?;
        let title = item.title.trim();
        if title.is_empty() {
            return None;
        }
        Some(match item.subtitle.as_deref().map(str::trim).filter(|who| !who.is_empty()) {
            Some(who) => say(language, "media.playing_by", &[("title", title), ("who", who)]),
            None => say(language, "media.playing", &[("title", title)]),
        })
    }

    fn owns(&self, device_tag: &str) -> bool {
        self.player.current(device_tag).is_some_and(|(_, state)| {
            state.state != super::player::PlayState::Finished && now_ms().saturating_sub(state.at) < 6 * 3_600_000
        })
    }

    fn stopping(&self, device_tag: &str) {
        self.player.stopping(device_tag, now_ms());
    }

    fn control(&self, action: PlayerAction, context: &ExecutionContext) -> Option<Outcome> {
        let (device, asked) = (context.device_tag.as_str(), context.asked.as_ref());
        match action {
            PlayerAction::Replay => self.player.step_for(device, 0, 0, asked).map(Outcome::commands),
            PlayerAction::Resume => {
                let current = self.player.current(device);
                let reported = context.device_state.as_ref().and_then(|state| state.player.as_ref());
                // Where the station says it stands; without its word (the panel's «продолжить») where it stood by our
                // count — not from the start.
                let offset = match (&current, reported) {
                    (Some((item, _)), Some(reported)) if reported.id.as_deref() == Some(item.id.as_str()) => {
                        reported.offset_ms.unwrap_or(0).max(0) as u64
                    }
                    (Some((_, state)), _) => state.position_ms(context.now.timestamp_millis().max(0) as u64),
                    _ => 0,
                };
                let radio = current.as_ref().is_some_and(|(item, _)| item.r#type == "FmRadio");
                self.player.step_for(device, 0, if radio { 0 } else { offset }, asked).map(Outcome::commands)
            }
            PlayerAction::Next | PlayerAction::Previous => {
                let delta = if action == PlayerAction::Next { 1 } else { -1 };
                Some(match self.player.step_for(device, delta, 0, asked) {
                    Some(directives) => Outcome::commands(directives),
                    None => Outcome::speech(say(
                        &context.language,
                        if action == PlayerAction::Next { "media.last" } else { "media.first" },
                        &[],
                    )),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ear::state::{DeviceState, PlayerState as StationPlayer, PlayerView};
    use crate::skills::media::media_types::MediaSource;
    use crate::skills::media::player::PlayerEvent;
    use crate::skills::media::sources::{FolderLibrary, StaticRadioCatalog};
    use crate::storage::{Db, StateStore};
    use chrono::Utc;
    use serde_json::{json, Value};

    struct Content {
        dir: tempfile::TempDir,
    }

    impl Content {
        fn new() -> Content {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(
                dir.path().join("radio.json"),
                json!([
                    {"id": "studio21", "title": "Студия 21", "aliases": ["studio 21"], "url": "https://hls.example/studio21.m3u8"},
                    {"id": "jazz", "title": "Джаз ФМ", "url": "https://radio.example/jazz.mp3"},
                ])
                .to_string(),
            )
            .unwrap();
            std::fs::create_dir_all(dir.path().join("music/Альбом")).unwrap();
            std::fs::write(dir.path().join("music/Альбом/Кино - Группа крови.mp3"), "ID3").unwrap();
            std::fs::write(dir.path().join("music/Кино - Звезда по имени Солнце.mp3"), "ID3").unwrap();
            Content { dir }
        }

        fn radio(&self) -> Arc<StaticRadioCatalog> {
            Arc::new(StaticRadioCatalog::new(self.dir.path().join("radio.json")))
        }

        fn music(&self) -> Arc<FolderLibrary> {
            Arc::new(FolderLibrary::new(self.dir.path().to_path_buf(), "music", "Track"))
        }

        /// The one source, as the skills take their kind's sources.
        fn sources(source: Arc<dyn MediaSource>) -> Arc<MediaSources> {
            MediaSources::new(vec![source])
        }
    }

    fn context() -> ExecutionContext {
        let mut context = ExecutionContext::new("h:test", Utc::now());
        context.media_base_url = Some("http://gateway.local/media".into());
        context
    }

    fn intent(capability: CapabilityName, params: Value) -> Intent {
        Intent { capability, action: "play".into(), params: params.as_object().cloned().unwrap() }
    }

    /// What the ear is told to play, as the Station's audio_play names its stream (src/gateway/commands/player.rs keeps
    /// the rest of that command: metadata, callbacks).
    fn payload(command: &Command) -> serde_json::Map<String, Value> {
        let (item, _, offset_ms) = command.played().expect("a play");
        let mut stream = json!({
            "id": item.id, "url": item.url, "format": item.format, "type": item.r#type, "offset_ms": offset_ms,
            "duration_ms": item.duration_ms.unwrap_or(2_147_483_647),
        });
        if let Some(codec) = &item.codec {
            stream["codec"] = json!(codec);
        }
        json!({ "stream": stream }).as_object().cloned().unwrap()
    }

    fn playing(outcome: &Outcome) -> String {
        payload(&outcome.commands[0])["stream"]["id"].as_str().unwrap().to_string()
    }

    fn favorites() -> Arc<Favorites> {
        Arc::new(Favorites::new(StateStore::open(Arc::new(Db::memory()), "favorites")))
    }

    #[tokio::test]
    async fn finds_a_radio_station_by_name_or_alias_and_plays_it_with_our_callbacks() {
        let content = Content::new();
        let player = Arc::new(MediaPlayer::new());
        let skill = RadioSkill::new(Content::sources(content.radio()), player.clone());
        assert!(skill.available());
        let outcome =
            skill.execute(&intent(CapabilityName::Radio, json!({"station": "студия 21"})), &context()).await.unwrap();
        let play = &outcome.commands[0];
        assert_eq!(play.played().unwrap().0.title, "Студия 21");
        let payload = payload(play);
        assert_eq!(
            payload["stream"],
            json!({"id": "studio21", "url": "https://hls.example/studio21.m3u8", "format": "HLS", "type": "FmRadio", "offset_ms": 0, "duration_ms": 2147483647})
        );
        // One thing for the ear: play it (a live radio has no next track to ask for: the Station's adapter knows it).
        assert_eq!(outcome.commands.len(), 1);
        let queue: Vec<String> = player.current("h:test").unwrap().1.queue.into_iter().map(|item| item.id).collect();
        assert_eq!(queue, ["studio21", "jazz"]);
        let missing = skill.execute(&intent(CapabilityName::Radio, json!({"station": "нет такой"})), &context()).await;
        assert_eq!(missing.unwrap().speech.as_deref(), Some("Такой станции не нашлось."));
    }

    #[tokio::test]
    async fn plays_our_music_from_media_and_goes_on_to_the_next_track_when_one_finishes() {
        let content = Content::new();
        let player = Arc::new(MediaPlayer::new());
        let skill = MusicSkill::new(Content::sources(content.music()), player.clone(), None);
        let outcome = skill
            .execute(&intent(CapabilityName::Music, json!({"query": "кино группа крови"})), &context())
            .await
            .unwrap();
        let stream = &payload(&outcome.commands[0])["stream"];
        assert_eq!((stream["format"].as_str(), stream["type"].as_str()), (Some("MP3"), Some("Track")));
        assert_eq!(
            stream["url"],
            format!(
                "http://gateway.local/media/music/{}/{}",
                js::encode_uri_component("Альбом"),
                js::encode_uri_component("Кино - Группа крови.mp3")
            )
        );

        // The whole artist as a queue; the end of the first asks for the second.
        skill.execute(&intent(CapabilityName::Music, json!({"query": "кино"})), &context()).await.unwrap();
        let (_, state) = player.current("h:test").unwrap();
        assert_eq!(state.queue.len(), 2);
        let next = player.on_event("h:test", PlayerEvent::Finished, &state.play_id, now_ms()).unwrap();
        assert_eq!(payload(&next[0])["stream"]["id"], state.queue[1].id.as_str());
        assert!(player.on_event("h:test", PlayerEvent::Finished, "an old play", now_ms()).is_none());

        // Not in one's own music: the radio, when it has it; else «ничего не нашлось».
        let both = MediaSources::new(vec![content.music(), content.radio()]);
        let skill = MusicSkill::new(both, player.clone(), None);
        let jazz = skill.execute(&intent(CapabilityName::Music, json!({"query": "джаз"})), &context()).await.unwrap();
        assert_eq!(playing(&jazz), "jazz");
        assert_eq!(jazz.speech.as_deref(), Some("В своей музыке такого нет. Включаю радио «Джаз ФМ»."));
        let none = skill.execute(&intent(CapabilityName::Music, json!({"query": "опера"})), &context()).await.unwrap();
        assert_eq!(none.speech.as_deref(), Some("По запросу «опера» ничего не нашлось."));
        assert!(!none.to_yandex, "no Yandex to go on to: said so");
        let nothing = MusicSkill::new(MediaSources::new(Vec::new()), player.clone(), None);
        let empty = nothing.execute(&intent(CapabilityName::Music, json!({})), &context()).await.unwrap();
        assert!(!empty.to_yandex && empty.speech.as_deref() == Some("Музыки пока нет."));
    }

    /// «Свой + Яндекс» (29.12.2026, a person's «включи расслабляющую музыку»): ours plays what it has, and everything
    /// else — by name, by mood, unnamed, the liked — goes on to Yandex, with nothing of ours started in its place. The
    /// radio's station we do not have and the tale nobody recorded go the same way.
    #[tokio::test]
    async fn what_is_not_ours_goes_on_to_yandex_where_the_route_has_it_next() {
        let content = Content::new();
        let next = ExecutionContext { yandex_next: true, ..context() };
        let player = Arc::new(MediaPlayer::new());
        let both = MediaSources::new(vec![content.music(), content.radio()]);
        let music = MusicSkill::new(both.clone(), player.clone(), Some(favorites()));
        for asked in [json!({"query": "джаз"}), json!({"query": "опера"}), json!({"favorites": true})] {
            let outcome = music.execute(&intent(CapabilityName::Music, asked.clone()), &next).await.unwrap();
            assert!(outcome.to_yandex && outcome.commands.is_empty(), "{asked}: {outcome:?}");
            assert_eq!(outcome.kept.as_deref(), Some(crate::skills::skill::YANDEX_TOOK_IT), "{asked}");
        }
        assert!(player.current("h:test").is_none(), "the radio was not started in Yandex's place");
        let nothing = MusicSkill::new(MediaSources::new(Vec::new()), player.clone(), None);
        assert!(nothing.execute(&intent(CapabilityName::Music, json!({})), &next).await.unwrap().to_yandex);
        let radio = RadioSkill::new(both.clone(), player.clone());
        let missing = radio.execute(&intent(CapabilityName::Radio, json!({"station": "нет такой"})), &next).await;
        assert!(missing.unwrap().to_yandex);
        let tales = TalesSkill::new(MediaSources::new(Vec::new()), player.clone());
        assert!(
            tales.execute(&intent(CapabilityName::Tales, json!({"topic": "Колобок"})), &next).await.unwrap().to_yandex
        );
        // Ours is ours.
        let ours = music.execute(&intent(CapabilityName::Music, json!({"query": "кино"})), &next).await.unwrap();
        assert!(!ours.to_yandex && !ours.commands.is_empty());
    }

    #[tokio::test]
    async fn lets_dalshe_and_prodolzhi_play_from_our_queue_at_the_position_the_station_reports() {
        let content = Content::new();
        let player = Arc::new(MediaPlayer::new());
        let control = MediaControl::new(player.clone(), None);
        let items = content.music().search(Some("кино".into()), Some("http://gateway.local/media".into())).await;
        player.play("h:test", items.clone(), 0, 0);
        assert!(control.owns("h:test"));
        let next = control.control(PlayerAction::Next, &context()).unwrap();
        assert_eq!(playing(&next), items[1].id);
        let mut reported = context();
        reported.device_state = Some(DeviceState {
            player: Some(PlayerView {
                state: StationPlayer::Stopped,
                id: Some(items[1].id.clone()),
                title: None,
                r#type: None,
                offset_ms: Some(42_000),
            }),
            ..DeviceState::default()
        });
        let resume = control.control(PlayerAction::Resume, &reported).unwrap();
        assert_eq!(payload(&resume.commands[0])["stream"]["id"], items[1].id.as_str());
        assert_eq!(payload(&resume.commands[0])["stream"]["offset_ms"], 42_000);
        assert_eq!(
            control.control(PlayerAction::Next, &context()).unwrap().speech.as_deref(),
            Some("Это было последнее.")
        );
        // «Сначала»: the same track from its start.
        let replay = control.control(PlayerAction::Replay, &context()).unwrap();
        assert_eq!(payload(&replay.commands[0])["stream"]["id"], items[1].id.as_str());
        assert_eq!(payload(&replay.commands[0])["stream"]["offset_ms"], 0);
    }

    /// Review G5: the panel's «продолжить» has no word from the station — the track goes on where it was paused, by
    /// our count, not from its start.
    #[tokio::test]
    async fn continues_where_it_stood_by_our_count_when_the_station_says_nothing() {
        let player = Arc::new(MediaPlayer::new());
        let control = MediaControl::new(player.clone(), None);
        let track = crate::skills::media::media_types::MediaItem {
            id: "music/a.mp3".into(),
            title: "a".into(),
            url: "http://gateway.local/media/music/a.mp3".into(),
            format: "MP3".into(),
            codec: None,
            r#type: "Track".into(),
            subtitle: None,
            image_url: None,
            duration_ms: Some(240_000),
        };
        player.play("h:test", vec![track], 0, 0);
        let play = player.current("h:test").unwrap().1.play_id;
        let started = now_ms() - 200_000;
        player.on_event("h:test", PlayerEvent::Started, &play, started);
        player.stopping("h:test", started + 130_000);
        player.on_event("h:test", PlayerEvent::Stopped, &play, started + 130_000);
        let resume = control.control(PlayerAction::Resume, &context()).unwrap();
        assert_eq!(payload(&resume.commands[0])["stream"]["offset_ms"], 130_000);
    }

    #[tokio::test]
    async fn keeps_likes_of_our_tracks_vklyuchi_lyubimoe_plays_them_a_dislike_skips_the_track_and_leaves_it_out_of_a_shuffle(
    ) {
        let content = Content::new();
        let favorites = favorites();
        let player = Arc::new(MediaPlayer::new());
        let control = MediaControl::new(player.clone(), Some(favorites.clone()));
        let skill = MusicSkill::new(Content::sources(content.music()), player.clone(), Some(favorites.clone()));
        let play = |params: Value| intent(CapabilityName::Music, params);

        let empty = skill.execute(&play(json!({"favorites": true})), &context()).await.unwrap();
        assert!(empty.speech.unwrap().starts_with("В любимом пока пусто"));
        let first = playing(&skill.execute(&play(json!({"query": "группа крови"})), &context()).await.unwrap());
        assert_eq!(control.rate(true, &context()).unwrap().speech.as_deref(), Some("Добавлено в любимое."));
        assert_eq!(control.rate(true, &context()).unwrap().speech.as_deref(), Some("Эта песня уже в любимом."));
        assert_eq!(playing(&skill.execute(&play(json!({"favorites": true})), &context()).await.unwrap()), first);

        // The other track, disliked: the music goes on past it (here the queue ends, so it stops), and a shuffle
        // leaves it out.
        let other = playing(&skill.execute(&play(json!({"query": "звезда"})), &context()).await.unwrap());
        let dislike = control.rate(false, &context()).unwrap();
        assert_eq!(dislike.speech.as_deref(), Some("Хорошо, больше не поставлю."));
        assert!(dislike.commands.iter().any(|command| matches!(command, Command::StopPlayer | Command::PausePlayer)));
        for _ in 0..5 {
            assert_ne!(playing(&skill.execute(&play(json!({})), &context()).await.unwrap()), other);
        }
        // Asked by name, it still plays.
        assert_eq!(playing(&skill.execute(&play(json!({"query": "звезда"})), &context()).await.unwrap()), other);
        let ratings: Vec<(String, bool)> = favorites.ratings().into_iter().map(|r| (r.id, r.liked)).collect();
        assert_eq!(ratings, [(first, true), (other, false)]);
    }

    #[tokio::test]
    async fn marks_only_songs() {
        let content = Content::new();
        let player = Arc::new(MediaPlayer::new());
        let control = MediaControl::new(player.clone(), Some(favorites()));
        let radio = content.radio().search(Some("джаз".into()), None).await;
        player.play("h:test", radio, 0, 0);
        assert_eq!(control.rate(true, &context()).unwrap().speech.as_deref(), Some("Отмечать могу только песни."));
    }

    /// A home without recordings leaves the tale to the model; one with them plays its own, the person's language first.
    #[tokio::test]
    async fn a_recorded_tale_is_played_and_one_nobody_recorded_is_the_model_s_to_tell() {
        let content = Content::new();
        let shelf = |content: &Content| {
            Content::sources(Arc::new(FolderLibrary::new(content.dir.path().to_path_buf(), "tales", "FairyTale")))
        };
        let player = Arc::new(MediaPlayer::new());
        let skill = TalesSkill::new(shelf(&content), player.clone());
        let tale = |params: serde_json::Value| Intent {
            capability: CapabilityName::Tales,
            action: "tell".into(),
            params: params.as_object().cloned().unwrap(),
        };
        let book = Intent { action: "audiobook".into(), ..tale(json!({"query": "Ёжика!"})) };
        assert!(skill.leaves_to_model(&tale(json!({}))) && !skill.leaves_to_model(&book));
        assert_eq!(
            skill.execute(&book, &context()).await.unwrap().speech.as_deref(),
            Some("Аудиокниги «Ёжика!» не нашлось.")
        );
        for file in ["tales/de/Rotkaeppchen.mp3", "tales/Repka.mp3", "tales/ru/Kolobok.mp3"] {
            let file = content.dir.path().join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"").unwrap();
        }
        assert!(!skill.leaves_to_model(&tale(json!({}))));
        skill.execute(&tale(json!({})), &context()).await.unwrap();
        assert_eq!(player.current("h:test").unwrap().0.title, "Kolobok");
        let other = skill.execute(&tale(json!({"topic": "ежика"})), &context()).await.unwrap();
        assert!(other.commands.is_empty() && other.speech.is_some_and(|said| said.contains("ежика")));
    }

    fn english() -> ExecutionContext {
        let mut context = context();
        context.language = "en".into();
        context
    }

    /// A phrase in English is answered in English: the skills' own lines, the names of stations and tracks as they are.
    #[tokio::test]
    async fn answers_a_phrase_in_english_in_english() {
        let content = Content::new();
        let player = Arc::new(MediaPlayer::new());
        let radio = RadioSkill::new(Content::sources(content.radio()), player.clone());
        let missing =
            radio.execute(&intent(CapabilityName::Radio, json!({"station": "nothing like it"})), &english()).await;
        assert_eq!(missing.unwrap().speech.as_deref(), Some("I couldn't find that station."));

        let both = MediaSources::new(vec![content.music(), content.radio()]);
        let music = MusicSkill::new(both, player.clone(), None);
        let jazz = music.execute(&intent(CapabilityName::Music, json!({"query": "джаз"})), &english()).await.unwrap();
        assert_eq!(jazz.speech.as_deref(), Some("That's not in your music. Playing the radio station “Джаз ФМ”."));
        let none = music.execute(&intent(CapabilityName::Music, json!({"query": "opera"})), &english()).await.unwrap();
        assert_eq!(none.speech.as_deref(), Some("I couldn't find “opera”."));
        let nothing = MusicSkill::new(MediaSources::new(Vec::new()), player.clone(), None);
        let empty = nothing.execute(&intent(CapabilityName::Music, json!({})), &english()).await.unwrap();
        assert_eq!(empty.speech.as_deref(), Some("There's no music yet."));

        let favorites = favorites();
        let control = MediaControl::new(player.clone(), Some(favorites.clone()));
        let music = MusicSkill::new(Content::sources(content.music()), player.clone(), Some(favorites));
        let liked =
            music.execute(&intent(CapabilityName::Music, json!({"favorites": true})), &english()).await.unwrap();
        assert_eq!(
            liked.speech.as_deref(),
            Some("Your favorites are empty for now. Say “I like this song” while a song is playing.")
        );
        music.execute(&intent(CapabilityName::Music, json!({"query": "кино"})), &english()).await.unwrap();
        let said = |outcome: Option<Outcome>| outcome.and_then(|outcome| outcome.speech);
        assert_eq!(said(control.rate(true, &english())).as_deref(), Some("Added to favorites."));
        assert_eq!(said(control.rate(true, &english())).as_deref(), Some("This song is already in your favorites."));
        assert_eq!(
            said(control.control(PlayerAction::Previous, &english())).as_deref(),
            Some("This is the first one.")
        );
        assert_eq!(said(control.rate(false, &english())).as_deref(), Some("OK, I won't play it again."));
        assert_eq!(said(control.control(PlayerAction::Next, &english())).as_deref(), Some("That was the last one."));
        player.play("h:test", content.radio().search(Some("джаз".into()), None).await, 0, 0);
        assert_eq!(said(control.rate(true, &english())).as_deref(), Some("I can only rate songs."));

        let shelf =
            Content::sources(Arc::new(FolderLibrary::new(content.dir.path().to_path_buf(), "tales", "FairyTale")));
        let tales = TalesSkill::new(shelf, Arc::new(MediaPlayer::new()));
        let book = Intent {
            capability: CapabilityName::Tales,
            action: "audiobook".into(),
            params: json!({"topic": "Peter Pan"}).as_object().cloned().unwrap(),
        };
        let said = |outcome: anyhow::Result<Outcome>| outcome.unwrap().speech;
        assert_eq!(
            said(tales.execute(&book, &english()).await).as_deref(),
            Some("I couldn't find the audiobook “Peter Pan”.")
        );
        let any_book = Intent { params: serde_json::Map::new(), ..book.clone() };
        assert_eq!(said(tales.execute(&any_book, &english()).await).as_deref(), Some("There are no audiobooks yet."));
        let tale = Intent { action: "tell".into(), ..any_book };
        assert_eq!(said(tales.execute(&tale, &english()).await).as_deref(), Some("There are no fairy tales yet."));
    }

    /// «Что играет» reaches `describe` with no phrase: the title and who are said in the household's language.
    #[tokio::test]
    async fn says_what_plays_in_the_households_language() {
        let player = Arc::new(MediaPlayer::new());
        let control = MediaControl::new(player.clone(), None);
        let mut track = crate::skills::media::media_types::MediaItem {
            id: "music/a.mp3".into(),
            title: "Группа крови".into(),
            url: "http://gateway.local/media/music/a.mp3".into(),
            format: "MP3".into(),
            codec: None,
            r#type: "Track".into(),
            subtitle: Some("Кино".into()),
            image_url: None,
            duration_ms: None,
        };
        player.play("h:test", vec![track.clone()], 0, 0);
        assert_eq!(control.describe("h:test", "ru").as_deref(), Some("Сейчас играет «Группа крови», Кино."));
        track.subtitle = None;
        player.play("h:test", vec![track], 0, 0);
        assert_eq!(control.describe("h:test", "ru").as_deref(), Some("Сейчас играет «Группа крови»."));
        assert_eq!(control.describe("h:other", "ru"), None);
    }
}
