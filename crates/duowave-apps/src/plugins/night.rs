//! «Приложения», a part of the sleep (docs/plans/widgets-apps.md, «Updates»): at night it looks at the apps made at
//! home and offers what to do with them, as a card in each admin's general chat. An app whose journal has errors since
//! the last night is offered a fix («почини «Курс»: в журнале ошибки»); one nobody has called for 14 nights, seen for
//! more than 14 days, is offered to be taken off the desk («убери «Часы» в черновики»). At most three offers a night,
//! and none again within seven days. Each offer is an `app.offer` event. No model is asked.
//!
//! On by default (`sleep.apps`). What it saw is its own memory (`sleep.apps.seen`): when the last night looked, each
//! app's calls and how many nights they stood still, what it offered and when, each night's cards.

use std::collections::BTreeMap;
use std::sync::Arc;

use futures::future::BoxFuture;
use futures::FutureExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::controller::PluginHost;
use super::manifest::PackageKind;
use crate::core::events::Actor;
use crate::core::identity::principal::Principal;
use crate::core::settings::{SettingDefinition, SettingScope};
use crate::sleep::{Night, PartReport, PartState, SleepPart};
use crate::utils::time::{now_iso, now_ms};

/// The part's switch: on until a person turns it off.
pub const SLEEP_APPS: SettingDefinition<bool> = SettingDefinition {
    key: "sleep.apps",
    scope: SettingScope::Global,
    description: "Приложения: ночью предлагать починить или убрать приложения",
    sensitive: false,
    parse: |value| value.as_bool(),
};

/// What the nights saw.
pub const SLEEP_APPS_SEEN: SettingDefinition<Seen> = SettingDefinition {
    key: "sleep.apps.seen",
    scope: SettingScope::Global,
    description: "Приложения: что видели прошлые ночи",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// At most this many offers a night.
const A_NIGHT: usize = 3;
/// An offer is not made again within this.
const AGAIN_AFTER_MS: u64 = 7 * 24 * 3_600_000;
/// Nights with no new call before an app is offered to be taken off.
const STILL_NIGHTS: u32 = 14;
/// And it is known at least this long.
const STILL_AGE_MS: u64 = 14 * 24 * 3_600_000;
/// How many nights' cards are kept for a rollback.
const NIGHTS_KEPT: usize = 10;

/// An app as the nights saw it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSeen {
    /// Its calls when the last night looked (the host counts them since its start).
    pub calls: u64,
    /// Nights in a row with no new call.
    pub still: u32,
    /// When a night first saw it, ms.
    pub first: u64,
}

/// One night's offers and the cards they went in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NightNote {
    pub offers: Vec<NightOffer>,
    pub lines: Vec<i64>,
}

/// The part's memory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// When the last night looked: the journals are read after it.
    pub last: Option<String>,
    pub apps: BTreeMap<String, AppSeen>,
    /// `fix:<app>`, `remove:<app>` → when offered, ms.
    pub offered: BTreeMap<String, u64>,
    /// By the night's id.
    pub nights: BTreeMap<String, NightNote>,
}

/// One offer: the app, what (`fix`, `remove`), the card's item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NightOffer {
    pub app: String,
    pub what: String,
    pub title: String,
    pub phrase: String,
    pub why: String,
}

/// Puts the night's offers as one card into each admin's general chat; the cards' line ids.
pub type OfferCards = Arc<dyn Fn(&[NightOffer]) -> Result<Vec<i64>, String> + Send + Sync>;

pub struct AppsNight {
    host: Arc<PluginHost>,
    cards: OfferCards,
}

impl AppsNight {
    pub fn new(host: Arc<PluginHost>, cards: OfferCards) -> AppsNight {
        AppsNight { host, cards }
    }

    fn seen(&self) -> Seen {
        self.host.settings().get(&SLEEP_APPS_SEEN, None).unwrap_or_default()
    }

    /// The apps made at home that are installed: id and title.
    fn made_at_home(&self) -> Vec<(String, String)> {
        let mut apps: Vec<(String, String)> = self
            .host
            .installed_all()
            .into_iter()
            .filter(|package| matches!(package.manifest.kind, PackageKind::App | PackageKind::Plugin))
            .filter(|package| self.host.origin_of(&package.manifest.id).editable())
            .map(|package| (package.manifest.id.clone(), package.manifest.title.clone()))
            .collect();
        apps.sort();
        apps
    }

    async fn look(&self, night: &Night) -> PartReport {
        let mut seen = self.seen();
        let now = now_ms();
        seen.offered.retain(|_, at| now.saturating_sub(*at) < AGAIN_AFTER_MS);
        let apps = self.made_at_home();
        let last = seen.last.clone();
        let mut offers = Vec::new();
        for (id, title) in &apps {
            let calls = self.host.view_one(id).await.map(|view| view.calls).unwrap_or(0);
            let app = seen.apps.entry(id.clone()).or_insert(AppSeen { calls, still: 0, first: now });
            if calls != app.calls && calls > 0 {
                app.still = 0;
            } else if app.first != now {
                app.still += 1;
            }
            app.calls = calls;
            let errors = self
                .host
                .journal(id)
                .iter()
                .filter(|line| line.level == "error" && last.as_ref().is_none_or(|last| line.at > *last))
                .count();
            let offer = if errors > 0 {
                Some(NightOffer {
                    app: id.clone(),
                    what: "fix".into(),
                    title: crate::tr!("Починить «{title}»", title = title.clone()),
                    phrase: crate::tr!("почини «{title}»: в журнале ошибки", title = title.clone()),
                    why: crate::tr!("ошибок в журнале: {count}", count = errors),
                })
            } else if app.still >= STILL_NIGHTS && now.saturating_sub(app.first) >= STILL_AGE_MS {
                Some(NightOffer {
                    app: id.clone(),
                    what: "remove".into(),
                    title: crate::tr!("Убрать «{title}» со стола", title = title.clone()),
                    phrase: crate::tr!("убери «{title}» в черновики", title = title.clone()),
                    why: crate::tr!("не открывали {nights} ночей", nights = app.still),
                })
            } else {
                None
            };
            let Some(offer) = offer else { continue };
            let key = format!("{}:{}", offer.what, offer.app);
            if offers.len() < A_NIGHT && !seen.offered.contains_key(&key) {
                seen.offered.insert(key, now);
                offers.push(offer);
            }
        }
        seen.apps.retain(|id, _| apps.iter().any(|(known, _)| known == id));
        seen.last = Some(now_iso());
        let mut report = if offers.is_empty() {
            PartReport::new(self, PartState::Done, crate::tr!("Предлагать нечего."))
        } else {
            for offer in &offers {
                let event = crate::course::Event::new(
                    crate::course::NONE,
                    crate::course::kinds::APP_OFFER,
                    crate::course::DUOWAVE,
                    crate::course::How::Guessed,
                )
                .text(offer.title.clone())
                .data(json!({ "app": offer.app, "what": offer.what, "why": offer.why, "night": night.run_id }));
                self.host.db().course().write(event);
            }
            let lines = match (self.cards)(&offers) {
                Ok(lines) => lines,
                Err(why) => {
                    tracing::info!(target: "sleep", "apps: the offers' card is not in the chat: {why}");
                    Vec::new()
                }
            };
            seen.nights.insert(night.run_id.clone(), NightNote { offers: offers.clone(), lines });
            while seen.nights.len() > NIGHTS_KEPT {
                let Some(oldest) = seen.nights.keys().next().cloned() else { break };
                seen.nights.remove(&oldest);
            }
            let mut report =
                PartReport::new(self, PartState::Done, crate::tr!("Предложено: {count}.", count = offers.len()));
            report.lines = offers.iter().map(|offer| offer.title.clone()).collect();
            report
        };
        if let Err(error) = self.host.settings().set(&SLEEP_APPS_SEEN, &seen, None) {
            report = PartReport::new(self, PartState::Failed, error.message);
        }
        report
    }
}

impl SleepPart for AppsNight {
    fn id(&self) -> &'static str {
        "apps"
    }

    fn title(&self) -> String {
        crate::tr!("Приложения")
    }

    fn enabled(&self) -> bool {
        self.host.settings().get(&SLEEP_APPS, None).unwrap_or(true)
    }

    fn work(&self) -> Result<(), String> {
        if self.made_at_home().is_empty() {
            return Err(crate::tr!("Приложений, сделанных дома, нет."));
        }
        Ok(())
    }

    fn run<'a>(&'a self, night: &'a Night) -> BoxFuture<'a, PartReport> {
        self.look(night).boxed()
    }

    fn traces(&self, run_id: &str) -> usize {
        self.seen().nights.get(run_id).map_or(0, |note| note.offers.len())
    }

    fn details(&self, run_id: &str) -> Value {
        json!({ "offers": self.seen().nights.get(run_id).map(|note| note.offers.clone()).unwrap_or_default() })
    }

    /// The night's cards not answered yet say «Пропущено».
    fn roll_back(&self, run_id: &str, _actor: &Principal) -> Result<usize, String> {
        let Some(note) = self.seen().nights.get(run_id).cloned() else { return Ok(0) };
        let db = self.host.db();
        let mut skipped = 0;
        for id in note.lines {
            let Some(mut card) =
                crate::talk::threads::line(db, id).map_err(|error| error.to_string())?.and_then(|line| line.card)
            else {
                continue;
            };
            if card.get("answer").is_none_or(Value::is_null) {
                card["answer"] = json!({ "skipped": true, "at": now_ms() });
                crate::talk::threads::set_card(db, id, &card).map_err(|error| error.to_string())?;
                skipped += 1;
            }
        }
        Ok(skipped)
    }

    fn switch(&self, on: bool, actor: Option<Actor>) -> Result<(), String> {
        self.host.settings().set(&SLEEP_APPS, &on, actor).map_err(|error| error.message)
    }
}
