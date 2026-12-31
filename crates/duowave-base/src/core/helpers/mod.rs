//! The words of a home's helpers («Турбо») that the floors below the house share: a helper's kind and how far its
//! road goes, the regulator «Что может уходить из дома», an entry of the setting `helpers`, the contract of
//! `/home/v1` (contract.rs) and the reasons «Свой» gives way. The helpers themselves — the list, the link, the checks —
//! are the house's (src/helpers).

pub mod contract;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use self::contract::{Abilities, Ability};

/// Where a helper is, as a person says it: «дома», «мой сервер», «Облако DuoWave».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HelperKind {
    Home,
    Own,
    Cloud,
}

impl HelperKind {
    /// How far its road goes by its kind alone: home — at home; one's own server and DuoWave's cloud — mine.
    pub fn reach(self) -> Reach {
        match self {
            HelperKind::Home => Reach::Home,
            HelperKind::Own | HelperKind::Cloud => Reach::Mine,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            HelperKind::Home => "home",
            HelperKind::Own => "own",
            HelperKind::Cloud => "cloud",
        }
    }

    pub fn parse(text: &str) -> Option<HelperKind> {
        [HelperKind::Home, HelperKind::Own, HelperKind::Cloud].into_iter().find(|kind| kind.as_str() == text)
    }
}

/// How far a road goes, for the regulator: home (this gateway, helpers at a home address), mine (one's own server, the
/// DuoWave cloud), foreign (clouds by keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reach {
    Home,
    Mine,
    Foreign,
}

/// «Что может уходить из дома»: «Только дома» · «Дом и моё облако» · «Любые облака» (the default).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Away {
    Home,
    Mine,
    #[default]
    Any,
}

impl Away {
    /// Whether a road of this reach may be taken: «Только дома» — home only; «Дом и моё облако» — home and mine; «Любые
    /// облака» — all.
    pub fn lets(self, reach: Reach) -> bool {
        match self {
            Away::Home => reach == Reach::Home,
            Away::Mine => reach != Reach::Foreign,
            Away::Any => true,
        }
    }

    pub fn parse(text: &str) -> Option<Away> {
        serde_json::from_value(Value::String(text.to_string())).ok()
    }

    /// Whether the hub may run at `place` (docs/plans/self-host.md, 2.4): «Только дома» — at home only; «Дом и моё
    /// облако» — at home or on one's own server, never in DuoWave's cloud; «Любые облака» — anywhere.
    pub fn lets_hub(self, place: HubPlace) -> bool {
        match self {
            Away::Home => place == HubPlace::Home,
            Away::Mine => place != HubPlace::Cloud,
            Away::Any => true,
        }
    }
}

/// Where the hub runs (docs/plans/self-host.md, 2.4): at home, on one's own server, in DuoWave's cloud.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HubPlace {
    #[default]
    Home,
    Own,
    Cloud,
}

impl HubPlace {
    pub fn as_str(self) -> &'static str {
        match self {
            HubPlace::Home => "home",
            HubPlace::Own => "own",
            HubPlace::Cloud => "cloud",
        }
    }

    pub fn parse(text: &str) -> Option<HubPlace> {
        [HubPlace::Home, HubPlace::Own, HubPlace::Cloud].into_iter().find(|place| place.as_str() == text.trim())
    }

    /// The place a helper's kind names: the hub moved to a Турбо is where that Турбо is.
    pub fn of_kind(kind: HelperKind) -> HubPlace {
        match kind {
            HelperKind::Home => HubPlace::Home,
            HelperKind::Own => HubPlace::Own,
            HelperKind::Cloud => HubPlace::Cloud,
        }
    }

    /// The farther of two places: what a Турбо says of itself and what the hub knows of it, the stricter counts.
    pub fn farther(self, other: HubPlace) -> HubPlace {
        let rank = |place: HubPlace| match place {
            HubPlace::Home => 0,
            HubPlace::Own => 1,
            HubPlace::Cloud => 2,
        };
        if rank(other) > rank(self) {
            other
        } else {
            self
        }
    }
}

/// A helper as the panel shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HelperState {
    /// Not looked at yet, or no key to look with.
    Unknown,
    Up,
    Down,
    /// Switched off.
    Off,
    /// This gateway itself.
    #[serde(rename = "self")]
    Itself,
    /// The same helper as an earlier entry, which is on the line.
    Twin,
}

/// One entry of the setting `helpers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperSetting {
    /// `[a-z0-9-]{1,40}`, never a route word (`RESERVED`); `home-computer` for the pair's door (legacy.rs).
    pub id: String,
    /// What people see: 1–60 characters.
    pub name: String,
    /// `http(s)://host[:port][/path]`, no trailing slash, no query.
    pub url: String,
    pub kind: HelperKind,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// The abilities not taken from it («Не брать у него…»); names this gateway does not know are passed by.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "abilities_lenient")]
    pub without: Vec<Ability>,
    /// The id its contract named at its last look (`contract.helper.id`): a gateway knows itself in a list by it, and
    /// the same helper reached twice by it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub helper_id: Option<String>,
    /// The computer's system as its status said it last — `mac`, `windows`, `linux`: a computer that sleeps is still
    /// «Мак» after the hub's restart (docs/plans/hub-and-devices.md, «Words»). A phone's — `ios`, `android` — as its
    /// app names itself in its own requests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    /// What the computer looks like, as its status said it last: `laptop`, `mini`, `imac`, `pc`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    /// The version of DuoWave its status said last: the page of a computer that sleeps says it, and a new one seen
    /// after it is an update (`device.updated`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// The other addresses its link answers at, as the helper told them (its own home only, the home's networks
    /// only): tried in turn when `url` does not answer (docs/plans/self-host.md, stage 1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
    /// A device that dials this hub through the home's relay (docs/plans/self-host-stage3.md, 2.7): the hub never
    /// dials it, `url` is empty, and its link comes when the device calls. None for every entry the hub dials.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dial: Option<DialMark>,
}

/// How a dialing device paired (2.7): whether it proved this home's key (a Mac-Турбо of this home), and what it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DialMark {
    #[serde(default)]
    pub own_home: bool,
    /// `mac`, `phone` or `other`, as the device said at its pairing.
    #[serde(default)]
    pub device: String,
    #[serde(default)]
    pub since: String,
    /// The person of the home the device acts as (docs/plans/self-host-phone-spec.md, 10.1): the one the admin picked
    /// for the key («Чей телефон»), else, for a phone, the admin who showed it. None: each of its requests names its
    /// person, as a Турбо's do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
}

fn yes() -> bool {
    true
}

/// A list of ability names; the ones this gateway does not know (a newer gateway's) are passed by.
pub fn abilities_lenient<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Ability>, D::Error> {
    let names: Vec<Value> = Vec::deserialize(deserializer)?;
    Ok(sorted(names.iter().filter_map(Value::as_str).filter_map(Ability::parse)))
}

/// Abilities sorted in their declaration order, each once.
pub fn sorted(abilities: impl IntoIterator<Item = Ability>) -> Vec<Ability> {
    abilities.into_iter().collect::<Abilities>().iter().collect()
}

/// Words of `/api/v1/helpers/<word>` beside `{id}`: never an id. `self` is the built-in helper's row (stage 6);
/// `chosen` — «Где работает» (docs/plans/one-interface.md, stage 10).
pub const RESERVED: [&str; 7] = ["order", "away", "key", "clients", "self", "chosen", "outside"];
/// Who else a work can be given to, beside an entry's id and `self` («Кто распознаёт речь» and «Голос»:
/// docs/plans/hub-and-devices.md, stage 5), as `HELPERS_CHOSEN` keeps it: the cloud set up in the panel of a speaker's
/// hub, and Yandex, who recognises what is said to a speaker. The gateway makes an entry's id with a dash in it, so
/// neither word is one.
pub const BY_CLOUD: &str = "cloud";
pub const BY_YANDEX: &str = "yandex";
/// An entry's id: `[a-z0-9-]{1,40}`, not a route word.
pub fn valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !RESERVED.contains(&id)
}

/// The setting `helpers` as read: the items that do not read, whose id is no id, or whose id came before, are passed
/// by (a hand edit, a newer gateway's shape).
pub fn parse_helpers(value: &Value) -> Option<Vec<HelperSetting>> {
    let mut list: Vec<HelperSetting> = Vec::new();
    for item in value.as_array()? {
        let Ok(entry) = serde_json::from_value::<HelperSetting>(item.clone()) else { continue };
        if valid_id(&entry.id) && !list.iter().any(|known| known.id == entry.id) {
            list.push(entry);
        }
    }
    Some(list)
}

/// The longest name of a helper.
pub const NAME_MAX: usize = 60;
/// Why «Свой» gave way to «Вместе», or came back (static; their English is in services.json).
pub const AWAY: &str = "Турбо не на связи";
pub const BACK: &str = "Турбо снова на связи";
pub const NO_HEARING: &str = "нет Турбо со слухом";
pub const NO_VOICE: &str = "нет Турбо с голосом";
pub const GIVEN: &str = "Турбо снова даёт слух и голос";
pub const HEARING_NOT_READY: &str = "слух Турбо ещё не готов";
pub const VOICE_NOT_READY: &str = "голос Турбо ещё не готов";
pub const SHUT: &str = "регулятор не пускает Турбо";
/// «Свой» stood on DuoWave's hearing and voice and they closed (docs/plans/cloud-subscription.md, stage 2): why, and
/// the word of its return.
pub const DUOWAVE_SPENT: &str = "бюджет DuoWave закончился";
pub const DUOWAVE_ENDED: &str = "подписка DuoWave закончилась";
pub const DUOWAVE_LACKS: &str = "в тарифе DuoWave нет слуха или голоса";
pub const DUOWAVE_OFF: &str = "DuoWave не подключён";
pub const DUOWAVE_BACK: &str = "DuoWave снова слышит и говорит";
/// The reasons of a switch out of «Свой» that DuoWave's return undoes.
pub const FOR_DUOWAVE: [&str; 4] = [DUOWAVE_SPENT, DUOWAVE_ENDED, DUOWAVE_LACKS, DUOWAVE_OFF];

/// The Turbo's voice failed lately: when, and why in its words.
static VOICE_FAILED: std::sync::Mutex<Option<(std::time::Instant, String)>> = std::sync::Mutex::new(None);

/// The Turbo's voice is not asked again for this long after it failed: the phrase goes to Alice's voice at once
/// instead of waiting for the same refusal every time.
pub const VOICE_REST: std::time::Duration = std::time::Duration::from_secs(2 * 60);

/// The station's answers tell how the Turbo's voice went: `Some(why)` — it failed and Alice spoke; `None` — it spoke.
pub fn note_turbo_voice(failed: Option<&str>) {
    let mut kept = VOICE_FAILED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *kept = failed.map(|why| (std::time::Instant::now(), why.chars().take(600).collect()));
}

/// The Turbo's voice failed within `within`: why.
pub fn turbo_voice_failed(within: std::time::Duration) -> Option<String> {
    let kept = VOICE_FAILED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    kept.as_ref().filter(|(at, _)| at.elapsed() < within).map(|(_, why)| why.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2.4: «Только дома» keeps the hub at home, «Дом и моё облако» lets it go to one's own server but not to the
    /// DuoWave cloud, «Любые облака» lets it go anywhere.
    #[test]
    fn the_regulator_keeps_the_hub_where_it_says() {
        use HubPlace::{Cloud, Home, Own};
        let lets = |away: Away| [Home, Own, Cloud].map(|place| away.lets_hub(place));
        assert_eq!(lets(Away::Home), [true, false, false]);
        assert_eq!(lets(Away::Mine), [true, true, false]);
        assert_eq!(lets(Away::Any), [true, true, true]);
        assert_eq!(HubPlace::parse(" own "), Some(Own));
        assert_eq!(HubPlace::parse("server"), None);
        assert_eq!(HubPlace::of_kind(HelperKind::Cloud), Cloud);
        assert_eq!(Home.farther(Own), Own);
        assert_eq!(Cloud.farther(Own), Cloud);
    }
}
