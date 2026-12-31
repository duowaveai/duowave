//! «Состояние дома» (docs/plans/home-setup-flow.md, stage 4): one look at what the home needs, row by row, each with
//! the one thing that fixes it. The last step of «Первые шаги» on every path and a card on the desk while anything is
//! not green. Before it the answers were spread over `/health`, `/api/v1/home/devices`, `/api/v1/placement`,
//! `/api/v1/helpers` and `/api/v1/brain`, and «говорит Алиса» meant four different faults (test 21.11).
//!
//! `GET /api/v1/home/status` at the centre → `{rows: [{id, state: ok|warn|bad, text, action?}]}`:
//!
//! - `voice` — the station's voice goes to DuoWave (a station centre: its own gateway; a computer centre: a station
//!   connected to it);
//! - `brain` — the model answers, or why not (the backup answers, a key that stopped working);
//! - `turbo` — a Turbo is there and on the line, and the station reaches it;
//! - `characterVoice` — the character's voice speaks, not Alice's;
//! - `mode` — who answers: «Алиса», «Алиса + ваш ИИ», «Ваш ИИ»;
//! - `wifi` — only on a station that lost its Wi-Fi in the last day: how often and how long, and the likely cause it
//!   sees itself — AliceBridge's agent stuck on a Wi-Fi change, a weak signal, too little free memory (a tester's
//!   Mini 2, 22.11; operations/network_watch.rs keeps the outages).
//!
//! The stations found on the network that are not in the home are the panel's row: the computer's search finds them
//! (`/api/v1/stations/connect/discover`), the centre on a station does not search.
//!
//! The actions are names the panel knows — `pointLocal`, `brain`, `turbo`, `firewall`, `voice`, `mode` — and each leads
//! to a screen that is there already.

use axum::routing::get;
use axum::Router;
use serde::Serialize;
use serde_json::{json, Value};

use super::Parts;
use crate::core::availability::State as Way;
use crate::core::identity::permissions::STATION_VIEW;
use crate::operations::network_watch::Outages;
use crate::operations::system_memory::{Counters, Pressure};
use crate::platform::http::{ok, ApiResult, Caller, Uses};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RowState {
    Ok,
    Warn,
    Bad,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub id: &'static str,
    pub state: RowState,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<&'static str>,
    /// The computer the row's action is about (its own id): «Разрешить в брандмауэре» is shown on that very computer,
    /// elsewhere the way to it — a home may have several Turbos.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turbo: Option<String>,
}

fn row(id: &'static str, state: RowState, text: String, action: Option<&'static str>) -> Row {
    Row { id, state, text, action, turbo: None }
}

/// A Turbo as the centre knows it: a helper of its list, or the computer a station leans on by the pair's key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TurboFact {
    pub name: String,
    pub up: bool,
    pub error: Option<String>,
    /// The computer's own id, when the centre knows it.
    pub id: Option<String>,
    /// It told the centre its firewall or network keeps the station out (placement/watch.rs, `report_network`).
    pub firewall: bool,
}

/// What the centre knows, gathered once (`facts`), and turned into rows by `rows` — the tests feed it by hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// The centre is a station.
    pub on_station: bool,
    /// The station's voice goes to DuoWave; None — not known (no station, its file not read).
    pub voice: Option<bool>,
    pub brain: Way,
    pub brain_title: Option<String>,
    pub brain_reason: Option<String>,
    /// The Turbos switched on, the computer's own built-in one left out.
    pub turbos: Vec<TurboFact>,
    /// The voice speaks the character's, not Alice's.
    pub own_voice: bool,
    /// The Turbo's voice failed lately and Alice's spoke instead (station_session.rs, `with_alice_after`): why, and
    /// the computer whose voice it was.
    pub voice_failed: Option<VoiceFailed>,
    /// DuoWave's voice is the home's and it is closed now (a spent budget, the plan over): why, in a person's words.
    pub voice_closed: Option<String>,
    /// DuoWave's budget holds the agent's tasks and waits for a person's answer: why, in their words.
    pub tasks_held: Option<String>,
    pub mode: crate::settings::definitions::PanelMode,
    /// A station's Wi-Fi drops of the last day; None — none, or not a station.
    pub wifi: Option<WifiFact>,
    /// A home of one computer: it talks by this computer's microphone and no speaker is let in. The speaker's row and,
    /// with no Turbo, the Turbos' row would speak of what the home never had (the owner, 01.12: a home whose first
    /// steps were closed without a choice is one computer).
    pub computer_only: bool,
    /// A computer centre: a speaker of the home is coming back after the centre's restart (its presence
    /// «reconnecting»), so «not connected» is not told yet. Its socket opens at the first word or within minutes.
    pub station_returning: bool,
}

/// The Turbo's voice did not speak: Windows' application control kept its engine from starting (WinError 4551, Smart
/// App Control — 22.11, every answer of a Windows Turbo was silent), or another reason in its own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceFailed {
    pub blocked_by_windows: bool,
    pub why: String,
    /// The computer whose voice it was (its own id), when the centre knows it.
    pub turbo: Option<String>,
    pub name: Option<String>,
}

/// A failure of the Turbo's voice is kept for the row this long after the last one.
const VOICE_FAILED_FOR: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// The Turbo's voice and its last failure: the helpers' words of the base floor (core/helpers): the station's answers
/// note it, the status card reads it.
pub use crate::core::helpers::{note_turbo_voice, turbo_voice_failed, VOICE_REST};

/// Windows' application control (Smart App Control, WDAC) refused a file: WinError 4551.
pub fn blocked_by_windows(why: &str) -> bool {
    why.contains("WinError 4551") || why.contains("Application Control policy")
}

/// The station's Wi-Fi in the last day, when it dropped: how often, how long, and the likely cause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiFact {
    pub drops: usize,
    pub minutes: u64,
    pub hint: Option<String>,
}

/// A signal this weak or weaker drops (−80 dBm is about to).
const WEAK_DBM: f64 = -75.0;
/// Worth a row — and a card on the desk for a day: this many drops in the last day, or this many minutes without the
/// network. One router restart is not.
const WORTH_DROPS: usize = 3;
const WORTH_MINUTES: u64 = 5;
/// Where AliceBridge keeps its agent's settings (stations/connect/neighbours.rs reads it from a computer over SSH).
const ALICEBRIDGE_CONFIG: &str = "/data/quasar/alicebridge-agent/config.json";

/// The last day of outages at `now` (unix ms): how many there were in it and their minutes in it — one going on counts
/// to now.
pub fn day_of(outages: &Outages, now: u64) -> (usize, u64) {
    let since = now.saturating_sub(24 * 3600 * 1000);
    let spans: Vec<(u64, u64)> = outages
        .ended
        .iter()
        .filter(|outage| outage.to > since)
        .map(|outage| (outage.from.max(since), outage.to))
        .chain(outages.offline_since.map(|from| (from.max(since), now)))
        .collect();
    let ms: u64 = spans.iter().map(|(from, to)| to.saturating_sub(*from)).sum();
    (spans.len(), ms.div_ceil(60_000))
}

/// AliceBridge's agent stuck on a Wi-Fi change, as neighbours.rs's script reads it: the rollback phase with the
/// confirmation timed out — the station drops off the network every 40–50 s.
fn alicebridge_stuck(config: &str) -> bool {
    let compact: String = config.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("\"phase\":\"rolling_back\"") && config.contains("Wi-Fi confirmation timed out")
}

/// The likely cause of the drops, as far as the station sees it; None — nothing seen.
pub fn wifi_hint(alicebridge: Option<&str>, dbm: Option<f64>, memory: Option<&Counters>) -> Option<String> {
    if alicebridge.is_some_and(alicebridge_stuck) {
        return Some(crate::tr!(placement::probably_alicebridge_s));
    }
    if let Some(dbm) = dbm.filter(|dbm| *dbm <= WEAK_DBM) {
        return Some(crate::tr!(placement::wi_fi_signal, dbm = dbm.round() as i64));
    }
    if let Some(memory) = memory.filter(|memory| memory.pressure != Pressure::Normal) {
        return Some(crate::tr!(placement::little_free_ram, mb = memory.pool_mb));
    }
    None
}

/// On the station: its drops of the last day, when there were enough to be worth a row, with what it sees of their
/// cause.
fn wifi_fact() -> Option<WifiFact> {
    let outages = crate::operations::network_watch::shared()?.outages();
    let (drops, minutes) = day_of(&outages, crate::utils::time::now_ms());
    if drops < WORTH_DROPS && minutes < WORTH_MINUTES {
        return None;
    }
    let alicebridge = std::fs::read_to_string(ALICEBRIDGE_CONFIG).ok();
    let dbm = std::fs::read_to_string("/proc/net/wireless")
        .ok()
        .as_deref()
        .and_then(crate::operations::device_state::parse_wireless)
        .and_then(|wifi| wifi.dbm);
    let memory = crate::operations::system_memory::read_counters();
    Some(WifiFact { drops, minutes, hint: wifi_hint(alicebridge.as_deref(), dbm, memory.as_ref()) })
}

/// The speaker's voice: through DuoWave, past it, away, or no speaker yet.
fn voice_row(facts: &Facts) -> Row {
    match (facts.voice, facts.on_station) {
        (Some(true), _) => row("voice", RowState::Ok, crate::tr!(placement::speaker_s_voice), None),
        (Some(false), true) => {
            row("voice", RowState::Bad, crate::tr!(placement::speaker_s_voice_goes), Some("pointLocal"))
        }
        (Some(false), false) if facts.station_returning => {
            row("voice", RowState::Ok, crate::tr!(placement::speaker_is_connecting), None)
        }
        (Some(false), false) => {
            row("voice", RowState::Warn, crate::tr!(placement::speaker_is_not_connected), Some("station"))
        }
        (None, _) => row("voice", RowState::Warn, crate::tr!(placement::there_is_no_speaker), Some("station")),
    }
}

/// The rows, in the order the household fixes them: the voice first — without it nothing else is heard.
pub fn rows(facts: &Facts) -> Vec<Row> {
    use crate::settings::definitions::PanelMode;
    let mut rows = Vec::new();
    if !facts.computer_only {
        rows.push(voice_row(facts));
    }
    // A station that lost its Wi-Fi in the last day: what else fails may well be that.
    if let Some(wifi) = &facts.wifi {
        let said = crate::tr!(placement::in_last_day, drops = wifi.drops, minutes = wifi.minutes);
        let text = match &wifi.hint {
            Some(hint) => format!("{said} {hint}"),
            None => said,
        };
        rows.push(row("wifi", RowState::Warn, text, None));
    }
    let brain_title = facts.brain_title.clone().unwrap_or_else(|| crate::tr!(placement::model));
    rows.push(match facts.brain {
        Way::Ready => row("brain", RowState::Ok, crate::tr!(placement::ai_answers_title, title = brain_title), None),
        Way::Fallback => row(
            "brain",
            RowState::Warn,
            crate::tr!(
                placement::backup_model_answers,
                why = facts.brain_reason.clone().unwrap_or_else(|| crate::tr!(placement::chosen_one_does))
            ),
            Some("brain"),
        ),
        Way::Off => row(
            "brain",
            // In «Алиса» Yandex answers: no model is needed yet.
            if facts.mode == PanelMode::Relay { RowState::Warn } else { RowState::Bad },
            crate::tr!(
                placement::ai_does_not,
                why = facts.brain_reason.clone().unwrap_or_else(|| crate::tr!(placement::no_model_is))
            ),
            Some("brain"),
        ),
    });
    if let Some(why) = &facts.tasks_held {
        rows.push(row("tasks", RowState::Warn, why.clone(), Some("brain")));
    }
    // A computer centre does the Turbo's work itself (character's voice, hearing): no Turbo is missing there.
    if !(facts.turbos.is_empty() && !facts.on_station) {
        rows.push(turbo_row(&facts.turbos));
    }
    rows.push(if let Some(failed) = &facts.voice_failed {
        voice_failed_row(failed)
    } else if let Some(why) = &facts.voice_closed {
        row(
            "characterVoice",
            RowState::Warn,
            crate::tr!(placement::duowave_voice_is_closed, why = why.clone()),
            Some("voice"),
        )
    } else if facts.own_voice {
        row("characterVoice", RowState::Ok, crate::tr!(placement::answers_sound_in), None)
    } else if facts.computer_only {
        // Alice speaks through a speaker, and here is none.
        row("characterVoice", RowState::Warn, crate::tr!(services::no_voice_is), Some("voice"))
    } else {
        row("characterVoice", RowState::Warn, crate::tr!(placement::answers_sound_in_speaker), Some("voice"))
    });
    rows.push(row(
        "mode",
        RowState::Ok,
        match facts.mode {
            PanelMode::Relay => crate::tr!(placement::speaker_answers_this),
            PanelMode::Gateway => crate::tr!(placement::speaker_and_your),
            PanelMode::Own => crate::tr!(placement::your_ai_answers),
        },
        Some("mode"),
    ));
    rows
}

/// The Turbo's voice failed, Alice's spoke. Windows' application control: said plainly, with the way on that very
/// computer (`windowsVoice`, owner 22.11: tell what to do — keep Alice's voice or open Windows' settings, with a
/// warning). Another reason: its words, and the voice to choose.
fn voice_failed_row(failed: &VoiceFailed) -> Row {
    let name = failed.name.clone().unwrap_or_else(|| crate::tr!(placement::turbo));
    if failed.blocked_by_windows {
        return Row {
            turbo: failed.turbo.clone(),
            ..row(
                "characterVoice",
                RowState::Warn,
                crate::tr!(placement::character_s_voice, name = name),
                Some("windowsVoice"),
            )
        };
    }
    row(
        "characterVoice",
        RowState::Warn,
        crate::tr!(
            placement::character_s_voice_on,
            name = name,
            why = failed.why.trim_end_matches('.').chars().take(200).collect::<String>()
        ),
        Some("voice"),
    )
}

/// The Turbos in one row. A home may have several (22.11): one away while another helps is a warning, all away a
/// fault. «Разрешить в брандмауэре» only where the Turbo said its firewall keeps the station out (22.11: the button
/// stood by «не принимает ключ» on a Mac).
pub fn turbo_row(turbos: &[TurboFact]) -> Row {
    let names =
        |list: &[&TurboFact]| list.iter().map(|turbo| format!("«{}»", turbo.name)).collect::<Vec<_>>().join(", ");
    let up: Vec<&TurboFact> = turbos.iter().filter(|turbo| turbo.up).collect();
    let down =
        turbos.iter().find(|turbo| !turbo.up && turbo.firewall).or_else(|| turbos.iter().find(|turbo| !turbo.up));
    match (turbos.is_empty(), down) {
        (true, _) => row("turbo", RowState::Warn, crate::tr!(placement::no_turbo_character), Some("turbo")),
        (false, Some(turbo)) => {
            // «Турбо не на связи» for a reason says the name's words once more.
            let away = match turbo.error.as_deref().filter(|why| *why != crate::core::helpers::AWAY) {
                Some(error) => crate::tr!(
                    placement::turbo_name_is,
                    name = turbo.name.clone(),
                    error = error.trim_end_matches('.').to_string()
                ),
                None => crate::tr!(placement::turbo_name_is_offline, name = turbo.name.clone()),
            };
            let text = if up.is_empty() {
                format!("{away}.")
            } else {
                crate::tr!(placement::away_names_helps, away = away, names = names(&up))
            };
            let state = if up.is_empty() { RowState::Bad } else { RowState::Warn };
            Row {
                turbo: turbo.firewall.then(|| turbo.id.clone()).flatten(),
                ..row("turbo", state, text, turbo.firewall.then_some("firewall"))
            }
        }
        (false, None) if up.len() == 1 => {
            row("turbo", RowState::Ok, crate::tr!(placement::turbo_name_is_online, name = up[0].name.clone()), None)
        }
        (false, None) => {
            row("turbo", RowState::Ok, crate::tr!(placement::turbos_online_names, names = names(&up)), None)
        }
    }
}

/// The centre's facts now.
pub fn facts(parts: &Parts) -> Facts {
    use crate::helpers::HelperState;
    use crate::placement::service::Role;
    let on_station = parts.placement.role() == Role::Station;
    let health = serde_json::to_value(parts.health.status()).unwrap_or(Value::Null);
    let placement = parts.placement.health_value();
    let voice = if on_station {
        placement.pointer("/voice/local").and_then(Value::as_bool)
    } else {
        // A computer centre: a station whose voice comes here now.
        health.pointer("/station/connected").and_then(Value::as_bool)
    };
    let now = parts.brain.now(crate::config::ModelProfile::Fast);
    // Who each computer is: the id its entry keeps, else the one its last look read.
    let named: std::collections::BTreeMap<String, String> =
        parts.helpers.list().into_iter().filter_map(|entry| Some((entry.id, entry.helper_id?))).collect();
    let mut turbos: Vec<TurboFact> = parts
        .helpers
        .views()
        .into_iter()
        .filter(|helper| helper.enabled && !helper.builtin)
        .filter(|helper| !matches!(helper.state, HelperState::Off | HelperState::Itself))
        .map(|helper| {
            let id = named.get(&helper.id).cloned().or_else(|| helper.helper.as_ref().map(|me| me.id.clone()));
            // A report from a computer that did not name itself (before 0.18.2) is the old door's.
            let said = turbo_says(id.as_deref())
                .or_else(|| (helper.id == crate::helpers::HOME_COMPUTER).then(|| turbo_says(None)).flatten());
            let up = helper.state == HelperState::Up;
            TurboFact {
                name: helper.name,
                up,
                firewall: !up && said.is_some(),
                // A Turbo out of reach that said why (Windows' firewall, a public network): its words, not the look's.
                error: if up { helper.error } else { said.or(helper.error) },
                id,
            }
        })
        .collect();
    // A station's computer by the pair's key (`placement/helper`): its door, `homeServer`.
    if let Some(home) =
        placement.get("homeServer").filter(|home| home.get("enabled").and_then(Value::as_bool) != Some(false))
    {
        let state = home.get("state").and_then(Value::as_str).unwrap_or("none");
        if state != "none" && turbos.is_empty() {
            let said = if state == "up" { None } else { turbo_says(None) };
            turbos.push(TurboFact {
                name: crate::tr!(services::computer),
                up: state == "up",
                firewall: said.is_some(),
                error: said.or_else(|| home.get("error").and_then(Value::as_str).map(str::to_string)),
                id: None,
            });
        }
    }
    Facts {
        on_station,
        voice,
        brain: now.state,
        brain_title: now.title.or(now.model),
        brain_reason: now.reason,
        turbos,
        own_voice: parts.voice.chosen_provider() != crate::config::TtsProvider::Yandex,
        voice_failed: voice_failed(parts),
        voice_closed: parts.voice.cloud_closed_why(),
        tasks_held: parts.brain.tasks_held(),
        mode: parts.modes.current(),
        wifi: if on_station { wifi_fact() } else { None },
        computer_only: !on_station && talks_by_this_computer(parts) && !parts.stations.any_approved(),
        station_returning: !on_station && station_returning(parts),
    }
}

/// A station of the home heard lately and coming back now, or alive by another channel: the devices' list says
/// «на связи» for it, so the status does not say «не на связи».
fn station_returning(parts: &Parts) -> bool {
    use crate::core::stations::presence::PresenceState;
    parts.stations.list().into_iter().any(|entry| {
        parts.presence.of(&entry.view.device).is_some_and(|presence| {
            matches!(presence.state, PresenceState::Reconnecting | PresenceState::Alive | PresenceState::Voice)
        })
    })
}

/// «Как говорить с DuoWave» is this computer's microphone (the first steps' «Начать»).
fn talks_by_this_computer(parts: &Parts) -> bool {
    use crate::settings::definitions::{TalkInput, VOICE_INPUT};
    parts.settings.get(&VOICE_INPUT, None).map(|voice| voice.input) == Some(TalkInput::Computer)
}

/// The Turbo's voice failed lately, with the computer that gives the voice now (the first on the list).
fn voice_failed(parts: &Parts) -> Option<VoiceFailed> {
    let why = turbo_voice_failed(VOICE_FAILED_FOR)?;
    let giver = parts.helpers.offer(crate::helpers::contract::Ability::Voice).and_then(|giver| match giver {
        crate::helpers::Giver::Helper(remote) => Some(remote.id().to_string()),
        crate::helpers::Giver::Itself => None,
    });
    let entry = giver.and_then(|id| parts.helpers.entry(&id));
    Some(VoiceFailed {
        blocked_by_windows: blocked_by_windows(&why),
        turbo: entry.as_ref().and_then(|entry| entry.helper_id.clone()),
        name: entry.map(|entry| entry.name),
        why,
    })
}

pub fn routes<S: crate::home::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/home/status", get(status))
        .route("/api/v1/home/turbo-network", axum::routing::post(turbo_network))
}

/// What a Turbo told of its network last (placement/watch.rs, `report_network`): why the station may not reach it.
struct TurboNetwork {
    closed: bool,
    advice: Option<String>,
    at: std::time::Instant,
}

/// Each computer's last report, by its own id ("" — a computer before 0.18.2 that did not name itself).
static TURBO_NETWORK: std::sync::Mutex<std::collections::BTreeMap<String, TurboNetwork>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// A report older than this says nothing.
const REPORT_FOR: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// The Turbo's network, from the computer with the pair's key only.
async fn turbo_network(
    Uses(parts): Uses<Parts>,
    caller: Caller,
    crate::platform::http::Body(body): crate::platform::http::Body<Value>,
) -> ApiResult<Value> {
    if !crate::placement::peer::from_peer(&caller, parts.placement.peer_key()) {
        return Err(crate::platform::http::ApiError::forbidden(crate::tr!(placement::only_home_s_computer)));
    }
    let advice = body.get("advice").and_then(Value::as_str).map(|text| text.chars().take(400).collect::<String>());
    let closed = body.get("closed").and_then(Value::as_bool).unwrap_or(false);
    let who = body.pointer("/helper/id").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    let mut kept = TURBO_NETWORK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    kept.retain(|_, report| report.at.elapsed() < REPORT_FOR);
    // A few computers at most: a home's own.
    if kept.len() < 16 || kept.contains_key(who) {
        kept.insert(who.chars().take(64).collect(), TurboNetwork { closed, advice, at: std::time::Instant::now() });
    }
    Ok(ok(json!({ "kept": true })))
}

/// Why this computer (by its own id; None — one that did not name itself) may be out of reach, as it said lately.
pub fn turbo_says(who: Option<&str>) -> Option<String> {
    let kept = TURBO_NETWORK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    kept.get(who.unwrap_or_default())
        .filter(|report| report.closed && report.at.elapsed() < REPORT_FOR)
        .and_then(|report| report.advice.clone())
}

async fn status(Uses(parts): Uses<Parts>, caller: Caller) -> ApiResult<Value> {
    caller.permitted(STATION_VIEW)?;
    let rows = rows(&facts(&parts));
    let green = rows.iter().all(|row| row.state == RowState::Ok);
    Ok(ok(json!({ "rows": rows, "green": green })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::definitions::PanelMode;

    fn facts(computer_only: bool) -> Facts {
        Facts {
            on_station: false,
            voice: Some(false),
            brain: Way::Ready,
            brain_title: Some("Модель".into()),
            brain_reason: None,
            turbos: Vec::new(),
            own_voice: true,
            voice_failed: None,
            voice_closed: None,
            tasks_held: None,
            mode: PanelMode::Own,
            wifi: None,
            computer_only,
            station_returning: false,
        }
    }

    #[test]
    fn a_home_of_one_computer_hears_nothing_of_a_speaker_or_a_turbo() {
        let ids = |facts: &Facts| rows(facts).into_iter().map(|row| row.id).collect::<Vec<_>>();
        let with_a_speaker = ids(&facts(false));
        assert!(with_a_speaker.contains(&"voice"), "{with_a_speaker:?}");
        let one_computer = ids(&facts(true));
        assert!(!one_computer.contains(&"voice") && !one_computer.contains(&"turbo"), "{one_computer:?}");
        assert!(one_computer.contains(&"brain"), "{one_computer:?}");
    }

    #[test]
    fn a_home_of_one_computer_without_a_voice_is_not_told_of_alice() {
        let said = |computer_only: bool| {
            let facts = Facts { own_voice: false, ..facts(computer_only) };
            let row = rows(&facts).into_iter().find(|row| row.id == "characterVoice").unwrap();
            assert_eq!((row.state, row.action), (RowState::Warn, Some("voice")));
            row.text
        };
        assert_eq!(said(true), crate::tr!(services::no_voice_is));
        assert_eq!(said(false), crate::tr!(placement::answers_sound_in_speaker));
    }

    #[test]
    fn a_computer_hub_is_its_own_turbo() {
        let hub = rows(&facts(false));
        assert!(!hub.iter().any(|row| row.id == "turbo"), "a computer centre does the Turbo's work");
        let station = rows(&Facts { on_station: true, voice: Some(true), ..facts(false) });
        assert!(station.iter().any(|row| row.id == "turbo" && row.state == RowState::Warn));
    }

    /// A Mac that sleeps is told once, not «Турбо «Мак» не на связи: Турбо не на связи».
    #[test]
    fn a_turbo_off_the_line_is_told_once() {
        let away = |why: &str| {
            let turbo = TurboFact { name: "Мак".into(), error: Some(why.into()), ..TurboFact::default() };
            turbo_row(&[turbo]).text
        };
        assert_eq!(away(crate::core::helpers::AWAY), "Турбо «Мак» не на связи.");
        assert_eq!(away("не ответило вовремя."), "Турбо «Мак» не на связи: не ответило вовремя.");
    }

    /// DuoWave's voice closed by its budget: the row says so in a person's words, not «голосом персонажа».
    #[test]
    fn a_closed_voice_of_the_subscription_is_said_with_its_reason() {
        let why = "Бюджет DuoWave закончился. Он обновится 24 января.".to_string();
        let said = rows(&Facts { voice_closed: Some(why.clone()), ..facts(false) });
        let row = said.iter().find(|row| row.id == "characterVoice").unwrap();
        assert_eq!((row.state, row.action), (RowState::Warn, Some("voice")));
        assert!(row.text.ends_with(&why), "{}", row.text);
    }

    /// The tasks' budget is used up and nobody answered yet: a row says so and leads to «Мышление».
    #[test]
    fn a_budget_that_holds_the_tasks_is_a_row_of_its_own() {
        let why = "Бюджет задач DuoWave закончился. Он обновится 24 января.".to_string();
        let said = rows(&Facts { tasks_held: Some(why.clone()), ..facts(false) });
        let row = said.iter().find(|row| row.id == "tasks").unwrap();
        assert_eq!((row.state, row.action, row.text.as_str()), (RowState::Warn, Some("brain"), why.as_str()));
        assert!(rows(&facts(false)).iter().all(|row| row.id != "tasks"));
    }

    #[test]
    fn a_speaker_coming_back_after_a_restart_is_not_told_away() {
        let voice = |facts: &Facts| rows(facts).into_iter().find(|row| row.id == "voice").unwrap();
        assert_eq!(voice(&facts(false)).state, RowState::Warn);
        assert_eq!(voice(&Facts { station_returning: true, ..facts(false) }).state, RowState::Ok);
    }
}
