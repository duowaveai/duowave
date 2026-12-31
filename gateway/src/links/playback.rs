//! What the station says of what our player plays (skills/media/playback.rs, stage 5a of docs/plans/plugins.md), to
//! whoever hears of it: the journal of the request that started the item ("the station started playing", "silent for
//! 5 s"), the plugin whose item it is (`player.*` events), and whoever asked for it when nothing of it began to sound.

use std::sync::{Arc, Weak};

use crate::core::origin::Origin;
use crate::core::requests::{Place, RequestPhase};
use crate::plugins::PluginHost;
use crate::requests::RequestsService;
use crate::skills::media::playback::{PlaybackReport, PlaybackSink};
use crate::talk::TalkLayer;

pub struct PlaybackLinks {
    pub requests: Arc<RequestsService>,
    pub plugins: Weak<PluginHost>,
    pub talk: Weak<TalkLayer>,
    /// The panel's widgets: what plays changed.
    pub events: crate::core::events::EventBus,
}

impl PlaybackSink for PlaybackLinks {
    fn report(&self, report: &PlaybackReport) -> bool {
        if let Some(request) = &report.request {
            let note = report.news.note(&report.item.title, report.via_gateway);
            self.requests.annotate(request, RequestPhase::Play, Some(Place::Own), &note);
        }
        let answers = self.plugins.upgrade().is_some_and(|plugins| plugins.player_news(report));
        self.events.emit(crate::core::events::GatewayEvent::StationStateChanged {
            device: report.device.clone(),
            what: "player".into(),
        });
        answers
    }

    fn unplayed(&self, report: &PlaybackReport, asked: &Origin) {
        if let Some(talk) = self.talk.upgrade() {
            talk.unplayed(report, asked);
        }
    }
}
