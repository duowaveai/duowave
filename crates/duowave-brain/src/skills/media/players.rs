//! Whose player an act is for (docs/plans/control-from-anywhere.md): «выключи музыку» said into a phone, «погромче» to
//! the computer, an agent's «pause», while the music plays on a speaker of another room. One rule for all of them:
//!
//! 1. the device that is named: by its room, its id, or by what it is («на колонке», «на компьютере»);
//! 2. a speaker that heard acts itself;
//! 3. a computer or a phone that heard: the device that plays, itself first; then one that stands paused; for the
//!    volume then the only one that can;
//! 4. several alike: the person is asked, each named;
//! 5. nothing plays: it is said.
//!
//! The act goes to every device by one road (`act`): a button of the player by `SkillsService::press`, the volume by
//! `SkillsService::tell`. Only what plays and how loud it is may be told to a device from another one: a timer rings
//! where it was asked for.

use chrono::Utc;

use crate::core::capabilities::CapabilityName;
use crate::core::identity::Principal;
use crate::door::{Device, Kind, Plays};
use crate::ear::{Command, DeviceState};
use crate::skills::capabilities::Intent;
use crate::skills::js::number_text;
use crate::skills::router::Resolution;
use crate::skills::skill::ExecutionContext;
use crate::skills::skills_service::SkillsService;
use crate::skills::text::{alike, normalize};

/// What any device of the home may be told from another one, by the names of the groups of hands.
pub const AWAY: &[CapabilityName] = &[CapabilityName::Playback, CapabilityName::Volume];

/// Whether a group of hands acts on the other devices of the home too.
pub fn away(group: &str) -> bool {
    AWAY.iter().any(|capability| capability.as_str() == group)
}

/// What an act looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// What plays, to be quiet: «стоп», «пауза».
    Stop,
    /// What stands paused, to go on: «продолжи».
    Resume,
    /// What plays: «дальше», «нравится».
    Playing,
    /// How loud it is.
    Volume,
}

impl Want {
    /// None: not an act on what plays or how loud.
    pub fn of(intent: &Intent) -> Option<Want> {
        match (intent.capability, intent.action.as_str()) {
            (CapabilityName::Playback, "stop" | "pause") => Some(Want::Stop),
            (CapabilityName::Playback, "resume") => Some(Want::Resume),
            (CapabilityName::Playback, _) => Some(Want::Playing),
            (CapabilityName::Volume, _) => Some(Want::Volume),
            _ => None,
        }
    }

    fn group(self) -> CapabilityName {
        match self {
            Want::Stop | Want::Resume | Want::Playing => CapabilityName::Playback,
            Want::Volume => CapabilityName::Volume,
        }
    }
}

/// The device an act is for.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    Device(Device),
    /// Several fit alike: the person says which.
    Ask(Vec<Device>),
    /// No device of the home is called so.
    Unknown,
    /// Nothing plays there, or anywhere.
    Nothing,
    /// No device of the home can do it.
    Nobody,
}

/// Whether a device does this now: it says so by its hands, or its player holds something of ours.
pub fn able(device: &Device, group: CapabilityName) -> bool {
    device.plays.is_some() || device.hands.iter().any(|hand| hand.group == group.as_str())
}

/// The device an act is for, by the rule above. `heard`: the device the phrase was said to, or none (an agent's call);
/// `named`: the device as it was said.
pub fn choose(devices: &[Device], heard: Option<&str>, named: Option<&str>, want: Want) -> Choice {
    let able = |device: &&Device| able(device, want.group());
    if let Some(named) = named.map(str::trim).filter(|named| !named.is_empty()) {
        let called = called(devices, named);
        if called.is_empty() {
            return Choice::Unknown;
        }
        let called: Vec<&Device> = called.into_iter().filter(able).collect();
        return match called.as_slice() {
            [] => Choice::Nothing,
            [only] => Choice::Device((*only).clone()),
            several => match among(several, heard, want) {
                Choice::Nothing => Choice::Ask(several.iter().map(|device| (*device).clone()).collect()),
                choice => choice,
            },
        };
    }
    let itself = devices.iter().find(|device| Some(device.device.as_str()) == heard);
    if let Some(speaker) = itself.filter(|device| is_speaker(device.kind)) {
        return Choice::Device(speaker.clone());
    }
    let able: Vec<&Device> = devices.iter().filter(able).collect();
    if able.is_empty() {
        return Choice::Nobody;
    }
    among(&able, heard, want)
}

/// Of these devices, the one an act looks for: those that fit best first, among them the one that heard.
fn among(able: &[&Device], heard: Option<&str>, want: Want) -> Choice {
    let on = |device: &Device| device.plays.as_ref().is_some_and(|plays| plays.on);
    let paused = |device: &Device| device.plays.as_ref().is_some_and(|plays| !plays.on);
    let fit = |wanted: &dyn Fn(&Device) -> bool| -> Vec<&Device> {
        able.iter().copied().filter(|device| wanted(device)).collect()
    };
    let levels = match want {
        Want::Stop | Want::Playing => [fit(&on), fit(&paused)],
        Want::Resume => [fit(&paused), fit(&on)],
        Want::Volume => [fit(&on), able.to_vec()],
    };
    let Some(level) = levels.into_iter().find(|level| !level.is_empty()) else { return Choice::Nothing };
    match level
        .iter()
        .find(|device| Some(device.device.as_str()) == heard)
        .or(level.first().filter(|_| level.len() == 1))
    {
        Some(device) => Choice::Device((*device).clone()),
        None => Choice::Ask(level.into_iter().cloned().collect()),
    }
}

/// The home's only speaker. What plays is known from its last word: after a restart of the hub, or for music begun past
/// it, «выключи» with nothing known to play is still told to it.
pub fn only_speaker(devices: &[Device]) -> Option<&Device> {
    let mut speakers = devices.iter().filter(|device| is_speaker(device.kind));
    speakers.next().filter(|_| speakers.next().is_none())
}

fn is_speaker(kind: Kind) -> bool {
    matches!(kind, Kind::Station | Kind::Box)
}

/// A device for a model or an agent: its room, else what it is, else its id where the home has several such.
pub fn name_of(device: &Device, devices: &[Device]) -> String {
    if let Some(room) = &device.room {
        return room.clone();
    }
    let alone = devices.iter().filter(|other| other.room.is_none() && is_speaker(other.kind)).count() < 2;
    match device.kind {
        Kind::Computer => "this computer".to_string(),
        Kind::Station | Kind::Box if alone => "the speaker".to_string(),
        _ => device.device.clone(),
    }
}

/// The names of several devices, each with what it plays: «Кухня» (Jazz FM), «this computer».
pub fn names_of(some: &[Device], devices: &[Device]) -> String {
    let named = |device: &Device| {
        let name = format!("«{}»", name_of(device, devices));
        match device.plays.as_ref().and_then(|plays| plays.title.as_deref()) {
            Some(title) => format!("{name} ({title})"),
            None => name,
        }
    };
    some.iter().map(named).collect::<Vec<_>>().join(", ")
}

/// What a device plays and how loud it is, for a model or an agent: «Кухня» plays «Jazz FM», volume 4. `titled`: with
/// the title of what plays.
pub fn state_of(device: &Device, devices: &[Device], titled: bool) -> String {
    const TITLE: usize = 60;
    let title = |plays: &Plays| match plays.title.as_deref().map(str::trim).filter(|title| titled && !title.is_empty())
    {
        Some(title) if title.chars().count() > TITLE => {
            format!(" «{}…»", title.chars().take(TITLE - 1).collect::<String>())
        }
        Some(title) => format!(" «{title}»"),
        None => String::new(),
    };
    let plays = match &device.plays {
        Some(plays) if plays.on => format!("plays{}", title(plays)),
        Some(plays) => format!("stands paused{}", title(plays)),
        None => "plays nothing".to_string(),
    };
    let volume = device.volume.map(|level| format!(", volume {}", number_text(level))).unwrap_or_default();
    format!("«{}» {plays}{volume}", name_of(device, devices))
}

/// The home's speakers and its computer for the passport (talk/passport.rs), a line each: what it is, whether it plays
/// and how loud. `titled`: with the title of what plays, for a program that asks for this part alone.
pub fn passport_lines(devices: &[Device], titled: bool) -> Vec<String> {
    let mut lines: Vec<String> = devices
        .iter()
        .filter(|device| device.speaker)
        .map(|device| {
            let what = if is_speaker(device.kind) && device.room.is_some() { " (a speaker)" } else { "" };
            format!("- {}{what}", state_of(device, devices, titled))
        })
        .collect();
    if !lines.is_empty() {
        lines.push(
            "  player_control rules what plays there and how loud; an app's tool that plays takes `room`.".into(),
        );
    }
    lines
}

/// The line of a picture that says what the home's players do and that they are told from here: for a device that is no
/// speaker, whose own the acts of a speaker are not. None: no player in the home to tell.
pub fn told_from_here(devices: &[Device]) -> Option<String> {
    /// So many named, a home with more says how many are left.
    const NAMED: usize = 6;
    let able: Vec<&Device> = devices.iter().filter(|device| AWAY.iter().any(|group| able(device, *group))).collect();
    if able.is_empty() {
        return None;
    }
    let mut states: Vec<String> = able.iter().take(NAMED).map(|device| state_of(device, devices, true)).collect();
    if able.len() > NAMED {
        states.push(format!("and {} more", able.len() - NAMED));
    }
    Some(format!(
        "- The home's players, each told from here too (stop, pause, go on, the next one, the volume): {}.",
        states.join("; ")
    ))
}

/// Whether a text says a room, in any of its endings: «в спальне» is «спальня», «в детской» is «Детская».
pub fn says_room(text: &str, room: &str) -> bool {
    let (text, room) = (normalize(text), normalize(room));
    !room.is_empty() && room.split(' ').all(|name| text.split(' ').any(|word| alike(word, name)))
}

/// The kind of device a word is a name of, where a device has none of its own: «на колонке», «на компьютере».
fn kind_named(word: &str) -> Option<Kind> {
    const SPEAKER: &[&str] = &["колонк", "станци", "speaker", "station"];
    const COMPUTER: &[&str] = &["компьютер", "ноутбук", "макбук", "computer", "laptop", "macbook"];
    // Short words, whole: «максимум» is no Mac.
    const SHORT: &[&str] =
        &["мак", "маке", "мака", "маку", "маком", "mac", "комп", "компе", "компа", "компу", "пк", "pc"];
    let begins = |stems: &[&str]| stems.iter().any(|stem| word.starts_with(stem));
    if begins(SPEAKER) {
        Some(Kind::Station)
    } else if begins(COMPUTER) || SHORT.contains(&word) {
        Some(Kind::Computer)
    } else {
        None
    }
}

/// The kind of device a word of a phrase names, by the words before it. «Станция» is as often a radio's («следующая
/// станция»): it is a speaker only as a place, «на станции», "on the station".
fn kind_said<'a>(word: &str, before: impl DoubleEndedIterator<Item = &'a str>) -> Option<Kind> {
    let radio = ["станци", "station"].iter().any(|stem| word.starts_with(stem));
    kind_named(word).filter(|_| !radio || before.rev().map(normalize).find(|word| word != "the").is_some_and(leads))
}

/// Whether a word leads to a place: «на», «в», "on".
fn leads(word: String) -> bool {
    matches!(word.as_str(), "в" | "во" | "на" | "с" | "со" | "in" | "on" | "at")
}

fn is_of(device: &Device, kind: Kind) -> bool {
    if is_speaker(kind) {
        is_speaker(device.kind)
    } else {
        device.kind == kind
    }
}

/// Whether a name is a word for the home's computer: «компьютер», «this computer», «мак».
pub fn names_computer(named: &str) -> bool {
    normalize(named).split(' ').any(|word| kind_named(word) == Some(Kind::Computer))
}

/// The devices of the home called so: the one of that id, those of that room, those of that kind.
pub fn called<'a>(devices: &'a [Device], named: &str) -> Vec<&'a Device> {
    if let Some(device) = devices.iter().find(|device| device.device.eq_ignore_ascii_case(named)) {
        return vec![device];
    }
    let of_room =
        |device: &&Device| device.room.as_deref().is_some_and(|room| says_room(named, room) || says_room(room, named));
    let rooms: Vec<&Device> = devices.iter().filter(of_room).collect();
    if !rooms.is_empty() {
        return rooms;
    }
    match normalize(named).split(' ').find_map(kind_named) {
        Some(kind) => devices.iter().filter(|device| is_of(device, kind)).collect(),
        None => Vec::new(),
    }
}

/// The device a phrase itself names, as `choose` takes it: another device's room, or a word for a kind of device the
/// home has. None: it names none.
pub fn named_in(text: &str, devices: &[Device], heard: &str) -> Option<String> {
    let room = devices
        .iter()
        .filter(|device| device.device != heard)
        .find(|device| device.room.as_deref().is_some_and(|room| says_room(text, room)));
    if let Some(device) = room {
        return Some(device.device.clone());
    }
    let words = normalize(text);
    let words: Vec<&str> = words.split(' ').collect();
    let has = |kind: Kind| devices.iter().any(|device| is_of(device, kind));
    let word = (0..words.len()).find(|at| kind_said(words[*at], words[..*at].iter().copied()).is_some_and(has))?;
    Some(words[word].to_string())
}

/// A phrase without the words that name a device («в спальне», «на колонке»): the rules read the act alone. `kinds`:
/// the words for a kind of device too.
pub fn without_names(text: &str, devices: &[Device], heard: &str, kinds: bool) -> String {
    let rooms: Vec<String> = devices
        .iter()
        .filter(|device| device.device != heard)
        .filter_map(|device| device.room.as_deref())
        .filter(|room| says_room(text, room))
        .flat_map(|room| normalize(room).split(' ').map(str::to_string).collect::<Vec<_>>())
        .collect();
    let names = |word: &str, before: &[&str]| {
        rooms.iter().any(|name| alike(word, name)) || (kinds && kind_said(word, before.iter().copied()).is_some())
    };
    let mut kept: Vec<&str> = Vec::new();
    for word in text.split_whitespace() {
        if !names(&normalize(word), &kept) {
            kept.push(word);
            continue;
        }
        // What leads to the name goes with it: «в», «на», «on the».
        while kept.last().map(|last| normalize(last)).is_some_and(|last| last == "the" || leads(last)) {
            kept.pop();
        }
    }
    kept.join(" ")
}

/// What an act did on a device.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Acted {
    /// How loud it is now, when the act was about that and it is known.
    pub level: Option<f64>,
    /// The skill's own words for people: a like kept, an app that did not answer.
    pub words: Option<String>,
}

/// Does an act on what a device plays, or how loud it is, wherever it was asked for. The capability's route and the
/// rights of whoever asks (`principal`; None: an agent, whose grant is its right) hold as for a phrase the device heard
/// itself. Err: why nothing was done, in words for people.
pub async fn act(
    skills: &SkillsService,
    principal: Option<&Principal>,
    device: &str,
    intent: &Intent,
    language: &str,
) -> Result<Acted, String> {
    // Whether the device's own assistant is there to be told, the press knows.
    if let Resolution::Unsupported { reason } = skills.router.resolve(intent, true, principal) {
        return Err(reason);
    }
    if intent.capability == CapabilityName::Playback {
        let pressed =
            skills.press(device, &intent.action, Some(language)).await.map_err(|error| error.message.clone())?;
        tracing::info!(
            target: "skills",
            "{device}: «{}» asked from elsewhere ({} commands)",
            intent.action,
            pressed.commands
        );
        return Ok(Acted { level: None, words: pressed.words });
    }
    let skill = skills.skill(intent.capability).ok_or_else(|| format!("no skill for {}", intent.capability))?;
    // The level it stands at, so that «погромче» counts from there.
    let state = skills.device_state(device).map(|(state, _)| state).unwrap_or_default();
    let context = ExecutionContext {
        language: language.to_string(),
        device_state: Some(DeviceState { sound_level: skills.volume_of(device), ..state }),
        ..ExecutionContext::new(device, Utc::now())
    };
    let outcome = skill.execute(intent, &context).await.map_err(|error| error.to_string())?;
    let set = outcome.commands.iter().find_map(|command| match command {
        Command::SetVolume { level, .. } => Some(*level),
        _ => None,
    });
    let asked = (intent.action == "status").then(|| skills.volume_of(device)).flatten();
    if !skills.tell(device, outcome.commands) {
        return Err(crate::tr!(placement::speaker_is_offline));
    }
    tracing::info!(target: "skills", "{device}: the volume «{}» asked from elsewhere", intent.action);
    Ok(Acted { level: set.or(asked), words: outcome.speech })
}

/// Why a call of a model or an agent did nothing, in words for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotDone {
    pub words: String,
    /// The device was found, and the act failed on it.
    pub failed: bool,
}

/// A call of a model or an agent about what plays or how loud: the device by the rule, the act there, and what it did.
/// `field`: the call's field that names a device.
#[allow(clippy::too_many_arguments)]
pub async fn call(
    skills: &SkillsService,
    principal: Option<&Principal>,
    devices: &[Device],
    heard: Option<&str>,
    named: Option<&str>,
    field: &str,
    intent: &Intent,
    language: &str,
) -> Result<(Device, Acted), NotDone> {
    let not_done = |words: String| Err(NotDone { words, failed: false });
    let Some(want) = Want::of(intent) else { return not_done("Not an act on what plays.".into()) };
    let nothing = "Nothing plays on any device of the home now, so nothing was done: say so.";
    let device = match choose(devices, heard, named, want) {
        Choice::Device(device) => device,
        Choice::Ask(several) => {
            return not_done(format!(
            "Which device? {}. Nothing was done: ask the person which one, then call again with `{field}` set to its \
name.",
            names_of(&several, devices)
        ))
        }
        Choice::Unknown => {
            let known: Vec<Device> = devices.iter().filter(|device| device.speaker).cloned().collect();
            return not_done(format!(
                "The home has no device «{}», so nothing was done. It has: {}.",
                named.unwrap_or_default(),
                names_of(&known, devices)
            ));
        }
        Choice::Nothing => {
            // What plays is known from a speaker's last word: the home's only one is told to be quiet all the same.
            if let Some(only) = only_speaker(devices).filter(|_| want == Want::Stop && named.is_none()) {
                let _ = act(skills, principal, &only.device, intent, language).await;
            }
            return not_done(nothing.into());
        }
        Choice::Nobody => {
            return not_done("No device of the home plays anything of ours now, so nothing was done: say so.".into())
        }
    };
    match act(skills, principal, &device.device, intent, language).await {
        Ok(acted) => Ok((device, acted)),
        Err(why) => {
            Err(NotDone { words: format!("Not done on «{}»: {why}", name_of(&device, devices)), failed: true })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::door::HandSpec;

    fn device(id: &str, room: Option<&str>, kind: Kind, plays: Option<bool>) -> Device {
        let groups: &[&str] = if is_speaker(kind) { &["playback", "volume", "timers"] } else { &["timers"] };
        Device {
            device: id.into(),
            room: room.map(str::to_string),
            kind,
            screen: false,
            speaker: true,
            hands: groups.iter().map(|group| HandSpec::group(group, group)).collect(),
            busy: false,
            plays: plays.map(|on| Plays { title: Some(format!("{id} fm")), on }),
            volume: None,
        }
    }

    fn speaker(id: &str, room: &str, plays: Option<bool>) -> Device {
        device(id, Some(room), Kind::Station, plays)
    }

    fn computer(plays: Option<bool>) -> Device {
        device("computer", None, Kind::Computer, plays)
    }

    /// What the rule gives: a device's id, «ask: …» with the ids, or the word of the choice.
    fn chosen(devices: &[Device], heard: &str, named: Option<&str>, want: Want) -> String {
        match choose(devices, Some(heard), named, want) {
            Choice::Device(device) => device.device,
            Choice::Ask(several) => {
                format!("ask: {}", several.iter().map(|device| device.device.as_str()).collect::<Vec<_>>().join(" "))
            }
            Choice::Unknown => "unknown".into(),
            Choice::Nothing => "nothing".into(),
            Choice::Nobody => "nobody".into(),
        }
    }

    #[test]
    fn a_phone_and_a_computer_mean_the_device_that_plays_and_a_speaker_means_itself() {
        let home = [speaker("k", "Кухня", Some(true)), speaker("b", "Спальня", None), computer(None)];
        for heard in ["phone:1", "computer"] {
            assert_eq!(chosen(&home, heard, None, Want::Stop), "k", "{heard}: the one that plays");
            assert_eq!(chosen(&home, heard, None, Want::Volume), "k", "{heard}: the one that plays is made louder");
        }
        assert_eq!(chosen(&home, "b", None, Want::Stop), "b", "a speaker that heard is itself, whatever plays");
        assert_eq!(chosen(&home, "phone:1", Some("спальня"), Want::Stop), "b", "named");
        // The computer plays too: said to it, it is itself; into a phone, the person says which.
        let both = [speaker("k", "Кухня", Some(true)), computer(Some(true))];
        assert_eq!(chosen(&both, "computer", None, Want::Stop), "computer");
        assert_eq!(chosen(&both, "phone:1", None, Want::Stop), "ask: k computer");
        assert_eq!(chosen(&both, "phone:1", Some("на компьютере"), Want::Stop), "computer");
        assert_eq!(chosen(&both, "computer", Some("колонка"), Want::Stop), "k");
    }

    #[test]
    fn what_stands_paused_goes_on_and_nothing_playing_is_said() {
        let home = [speaker("k", "Кухня", Some(false)), speaker("b", "Спальня", Some(true)), computer(None)];
        assert_eq!(chosen(&home, "phone:1", None, Want::Resume), "k", "the paused one goes on");
        assert_eq!(chosen(&home, "phone:1", None, Want::Playing), "b", "the next track of the one that plays");
        let quiet = [speaker("k", "Кухня", None), speaker("b", "Спальня", None), computer(None)];
        assert_eq!(chosen(&quiet, "phone:1", None, Want::Stop), "nothing");
        assert_eq!(chosen(&quiet, "phone:1", None, Want::Volume), "ask: k b", "two speakers, neither plays");
        assert_eq!(chosen(&quiet[1..], "phone:1", None, Want::Volume), "b", "the only one that can");
        assert_eq!(chosen(&quiet[2..], "phone:1", None, Want::Stop), "nobody", "a computer with nothing to play");
        assert_eq!(chosen(&quiet, "phone:1", Some("чердак"), Want::Stop), "unknown");
        assert_eq!(chosen(&quiet, "phone:1", Some("компьютер"), Want::Stop), "nothing", "it plays nothing");
        assert_eq!(chosen(&quiet, "phone:1", Some("колонка"), Want::Stop), "ask: k b", "«колонка» is two of them");
        assert_eq!(only_speaker(&quiet), None);
        assert_eq!(only_speaker(&quiet[1..]).map(|device| device.device.as_str()), Some("b"));
    }

    #[test]
    fn a_phrase_names_a_device_in_any_ending_and_the_rules_read_the_act_alone() {
        let home = [speaker("k", "Кухня", None), speaker("d", "Детская комната", None), computer(None)];
        let named = |text: &str| named_in(text, &home, "phone:1");
        assert_eq!(named("выключи музыку на кухне").as_deref(), Some("k"));
        assert_eq!(named("потише в детской комнате").as_deref(), Some("d"));
        assert_eq!(named("выключи музыку на колонке").as_deref(), Some("колонке"));
        assert_eq!(named("стоп на маке").as_deref(), Some("маке"));
        assert_eq!(named("громкость на максимум"), None, "«максимум» is no Mac");
        assert_eq!(named("пауза на станции").as_deref(), Some("станции"));
        assert_eq!(named("stop the music on the station").as_deref(), Some("station"));
        for radio in ["следующая станция", "выключи эту станцию", "turn the station off"]
        {
            assert_eq!(named(radio), None, "«{radio}» is about a radio station");
        }
        assert_eq!(named("выключи музыку"), None);
        let act = |text: &str| without_names(text, &home, "phone:1", true);
        assert_eq!(act("выключи музыку на кухне"), "выключи музыку");
        assert_eq!(act("в детской комнате потише"), "потише");
        assert_eq!(act("выключи музыку на колонке."), "выключи музыку");
        assert_eq!(act("stop the music on the speaker"), "stop the music");
        assert_eq!(act("громкость на максимум"), "громкость на максимум");
        assert_eq!(act("выключи музыку на станции"), "выключи музыку");
        assert_eq!(act("выключи эту станцию"), "выключи эту станцию");
        assert_eq!(without_names("выключи музыку на колонке", &home, "k", false), "выключи музыку на колонке");
    }

    #[test]
    fn the_home_s_players_are_told_with_what_they_play_and_how_loud() {
        let mut kitchen = speaker("k", "Кухня", Some(true));
        kitchen.volume = Some(4.0);
        let home = [kitchen, speaker("b", "Спальня", Some(false)), computer(None)];
        assert_eq!(
            told_from_here(&home).as_deref(),
            Some(
                "- The home's players, each told from here too (stop, pause, go on, the next one, the volume): «Кухня» \
plays «k fm», volume 4; «Спальня» stands paused «b fm»."
            ),
            "a computer that holds nothing is no player"
        );
        assert_eq!(told_from_here(&[computer(None)]), None);
        // The passport names what it can, and quotes no title: it goes with every task, to a cloud's model too.
        assert_eq!(
            passport_lines(&home, false)[..3],
            [
                "- «Кухня» plays, volume 4 (a speaker)",
                "- «Спальня» stands paused (a speaker)",
                "- «this computer» plays nothing"
            ]
        );
        assert_eq!(passport_lines(&home, true)[0], "- «Кухня» plays «k fm», volume 4 (a speaker)");
        assert!(told_from_here(&[computer(Some(true))]).unwrap().ends_with("«this computer» plays «computer fm»."));
        let many: Vec<Device> = (0..8).map(|n| speaker(&n.to_string(), &format!("Зал {n}"), None)).collect();
        assert!(told_from_here(&many).unwrap().ends_with("«Зал 5» plays nothing; and 2 more."));
    }

    /// What a call of a model or an agent did, in words, and what the devices were told.
    async fn asked(devices: &[Device], heard: &str, named: Option<&str>, intent: Intent) -> (String, Vec<String>) {
        use crate::skills::skills_service::tests::{build, Pushed};
        let built = build(&[]);
        let pushed = std::sync::Arc::new(Pushed(std::sync::Mutex::new(Vec::new())));
        built.service.player_watch.set_pusher(pushed.clone());
        let said = match call(&built.service, None, devices, Some(heard), named, "room", &intent, "ru").await {
            Ok((device, acted)) => format!("{} {:?}", device.device, acted.level),
            Err(why) => format!("{}{}", if why.failed { "failed: " } else { "" }, why.words),
        };
        let told = pushed.0.lock().unwrap().iter().map(|(device, command)| format!("{device} {command}")).collect();
        (said, told)
    }

    #[tokio::test]
    async fn a_call_acts_on_the_device_that_plays_or_says_why_nothing_was_done() {
        let stop = || Intent::new(CapabilityName::Playback, "stop");
        let mut four = Intent::new(CapabilityName::Volume, "set");
        four.params.insert("level".into(), 4.into());
        let home = [speaker("k", "Кухня", None), speaker("b", "Спальня", Some(true)), computer(None)];

        assert_eq!(asked(&home, "phone:1", None, stop()).await, ("b None".into(), vec!["b stop_player".into()]));
        assert_eq!(
            asked(&home, "phone:1", None, four.clone()).await,
            ("b Some(4.0)".into(), vec!["b set_volume".into()]),
            "the level it is at now is known"
        );
        assert_eq!(asked(&home, "phone:1", Some("кухня"), four).await.1, ["k set_volume"]);

        // Two play: nothing is done, and the model is given their names to ask by.
        let two = [speaker("k", "Кухня", Some(true)), speaker("b", "Спальня", Some(true))];
        let (said, told) = asked(&two, "phone:1", None, stop()).await;
        assert!(said.contains("«Кухня» (k fm), «Спальня» (b fm)") && said.contains("`room`"), "{said}");
        assert!(told.is_empty(), "{told:?}");
        let (said, told) = asked(&two, "phone:1", Some("чердак"), stop()).await;
        assert!(said.contains("no device «чердак»") && said.contains("«Кухня»"), "{said}");
        assert!(told.is_empty(), "{told:?}");

        // Nothing is known to play: that is said, and the only speaker is told to be quiet all the same.
        let quiet = [speaker("k", "Кухня", None), computer(None)];
        let (said, told) = asked(&quiet, "phone:1", None, stop()).await;
        assert!(said.starts_with("Nothing plays"), "{said}");
        assert_eq!(told, ["k stop_player"]);
        let (said, told) = asked(&quiet[1..], "phone:1", None, stop()).await;
        assert!(said.starts_with("No device of the home plays"), "{said}");
        assert!(told.is_empty(), "{told:?}");
    }

    #[test]
    fn a_device_without_a_room_is_named_by_what_it_is_and_two_by_their_ids() {
        let one = [device("s-1", None, Kind::Station, Some(true)), computer(None)];
        assert_eq!(name_of(&one[0], &one), "the speaker");
        assert_eq!(names_of(&one, &one), "«the speaker» (s-1 fm), «this computer»");
        let two = [device("s-1", None, Kind::Station, None), device("s-2", None, Kind::Station, None)];
        assert_eq!(name_of(&two[1], &two), "s-2");
        assert_eq!(chosen(&two, "phone:1", Some("s-2"), Want::Stop), "s-2", "and is found by it");
        assert_eq!(chosen(&one, "phone:1", Some("the speaker"), Want::Stop), "s-1");
        assert_eq!(chosen(&one, "phone:1", Some("this computer"), Want::Volume), "nothing");
    }
}
