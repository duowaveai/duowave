//! What a person's words put on did not begin to sound, and nothing is tried any more (skills/media/playback.rs): they
//! are told so where they asked. On 31.12 the home said «Включаю», every station refused within half a second, and only
//! the log knew.
//!
//! One line, through the outbox as everything the home says by itself: the chat of their words keeps it, and a speaker
//! that was asked says it. Words the computer's ear heard, or a phone's in a call, are answered by that ear
//! (`NewsOut::Line`), typed ones in the chat alone.

use super::layer::TalkLayer;
use super::origin::Via;
use super::place::in_a_room;
use crate::core::origin::Origin;
use crate::door::Urgency;
use crate::inbox::keys;
use crate::outbox::{sources, Channel, NewItem, Why};
use crate::skills::commands::say;
use crate::skills::media::media_types::MediaItem;
use crate::skills::media::playback::PlaybackReport;
use crate::utils::time::now_ms;

/// The words, in the language of the phrase: the radio, the music, or the thing by its name.
fn line_of(item: &MediaItem, asked: &Origin) -> String {
    let language = asked.language.clone().unwrap_or_else(|| crate::locale::of_phrase(None, None, ""));
    match item.r#type.as_str() {
        "FmRadio" => say(&language, "media.radio_silent", &[]),
        "Track" => say(&language, "media.music_silent", &[]),
        _ => say(&language, "media.silent", &[("title", &item.title)]),
    }
}

impl TalkLayer {
    /// Tells whoever asked for it (`asked`) that it did not begin.
    pub fn unplayed(&self, report: &PlaybackReport, asked: &Origin) {
        let Some(outbox) = self.outbox() else { return };
        let (id, text) = (format!("unplayed:{}", report.play_id), line_of(&report.item, asked));
        // Its chat, as the phrase's own line has it: the one it named, else the home's.
        let key = asked.thread.as_deref().map_or_else(|| format!("player-{}", report.device), keys::thread);
        let mut item = NewItem::new(&key, sources::PLAYER, Why::Asked, Urgency::Now, &text)
            .device(Some(&asked.device))
            .waits((asked.via == Via::Voice).then(|| now_ms() + super::windows::WAITED))
            .idem(&id);
        // A speaker says what the outbox sends it.
        let speaker = in_a_room(&asked.device);
        if !speaker {
            item = item.channel(Channel::Chat);
        }
        match outbox.put(item) {
            Ok(_) if speaker || asked.via != Via::Voice => {}
            Ok(_) => self.tell_line(id, text, asked),
            Err(outcome) => tracing::info!(target: "talk", "{id}: not put in the outbox ({outcome:?})"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;

    use super::super::acts::tests::layer;
    use super::super::news::NewsOut;
    use super::super::origin::{Activator, COMPUTER};
    use super::*;
    use crate::core::events::EventBus;
    use crate::outbox::{Channels, Item, Outbox};
    use crate::settings::definitions::{QuietHours, QUIET_HOURS};
    use crate::skills::media::playback::PlaybackNews;
    use crate::storage::Db;

    /// What the speakers said and what went into which chat.
    #[derive(Default)]
    struct Seen(Mutex<Vec<String>>);

    #[async_trait]
    impl Channels for Seen {
        async fn aloud(&self, item: &Item) -> Option<String> {
            let device = item.device.clone().unwrap_or_default();
            self.0.lock().unwrap().push(format!("{device} says: {}", item.text));
            Some(format!("speaker:{device}"))
        }

        async fn chat(&self, item: &Item, quiet: bool) -> bool {
            assert!(!quiet);
            self.0.lock().unwrap().push(format!("{} has: {}", item.thread().unwrap_or("the home's chat"), item.text));
            true
        }

        async fn phone(&self, _: &Item) -> bool {
            panic!("no notification of it")
        }
    }

    fn report(kind: &str, play_id: &str) -> PlaybackReport {
        PlaybackReport {
            device: "kitchen".into(),
            play_id: play_id.into(),
            request: None,
            item: MediaItem {
                id: "p-0123456789ab/jazz".into(),
                title: "Джаз ФМ".into(),
                url: "https://jazz.example/jazz.mp3".into(),
                format: "MP3".into(),
                codec: None,
                r#type: kind.into(),
                subtitle: None,
                image_url: None,
                duration_ms: None,
            },
            news: PlaybackNews::Failed,
            via_gateway: false,
        }
    }

    /// At night too: they asked a moment ago and wait. A speaker says its own, an ear is given the line, and typed
    /// words are answered in their chat; the same words are told again when it did not begin again.
    #[tokio::test]
    async fn it_is_told_where_it_was_asked_for() {
        let (layer, _keeper) = layer();
        let db = Arc::new(Db::memory());
        let settings = Arc::new(crate::settings::SettingsService::new(db.clone(), EventBus::new()));
        settings.set(&QUIET_HOURS, &QuietHours { from: 0, to: 24 * 60 - 1 }, None).unwrap();
        let outbox = Outbox::new(db, settings, false, Arc::new(|| chrono_tz::UTC), Arc::new(|| None));
        let seen = Arc::new(Seen::default());
        outbox.set_channels(seen.clone());
        layer.set_outbox(&outbox);
        let mut lines = layer.news_listen();
        let mut told = |count: usize| {
            let (seen, lines) = (seen.clone(), &mut lines);
            let line = lines.try_recv().ok().map(|out| match out {
                NewsOut::Line { id, text, to } => format!("{id} {} {text}", to.device),
                other => panic!("{other:?}"),
            });
            async move {
                for _ in 0..200 {
                    if seen.0.lock().unwrap().len() >= count {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
                (std::mem::take(&mut *seen.0.lock().unwrap()), line)
            }
        };
        let spoken =
            |device: &str, language: &str| Origin { language: Some(language.into()), ..Origin::station(device, true) };

        layer.unplayed(&report("FmRadio", "m1"), &spoken("kitchen", "ru"));
        let (mut said, line) = told(2).await;
        said.sort();
        assert_eq!(said, ["kitchen says: Радио не заиграло.", "the home's chat has: Радио не заиграло."]);
        assert_eq!(line, None, "the speaker says it by itself");

        // Asked again a minute later, and again nothing: not kept back as said already.
        layer.unplayed(&report("FmRadio", "m2"), &spoken("kitchen", "ru"));
        assert_eq!(told(2).await.0.len(), 2);

        let ear = Origin { device: COMPUTER.into(), ..spoken(COMPUTER, "en") };
        layer.unplayed(&report("Track", "m3"), &ear);
        let (said, line) = told(1).await;
        assert_eq!(said, ["the home's chat has: The music didn't start playing."]);
        assert_eq!(line.as_deref(), Some("unplayed:m3 computer The music didn't start playing."));

        let typed =
            Origin { thread: Some("t-7".into()), language: Some("ru".into()), ..Origin::computer(Activator::Text) };
        layer.unplayed(&report("Podcast", "m4"), &typed);
        assert_eq!(told(1).await, (vec!["t-7 has: Включить «Джаз ФМ» не вышло.".to_string()], None));
        assert!(outbox.now_lines(now_ms()).is_empty(), "no news of the home a minute later");
    }
}
