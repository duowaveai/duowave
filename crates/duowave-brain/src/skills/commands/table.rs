//! The commands this build knows: each id with its intent and the slots it reads, in the order that decides which
//! command takes a phrase two of them could (today's order of the Russian rules, the same in every language). A pack
//! says them in its language; it cannot add one.

use serde_json::Value;

use super::engine::Found;
use crate::memory::commands::{Command as MemoryCommand, PauseSpan};
use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::js;
use crate::skills::skill::{intent, text_value};

/// Which rules a command is of: the router asks each set in its own case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Set {
    /// Always.
    Main,
    /// While the player plays: under music recognition hears more than was said.
    WhilePlaying,
    /// While something plays or rings: a mangled stop is a stop.
    WhileBusy,
    /// «Включи <что угодно>» while Yandex serves music first.
    PlayAnything,
    /// The memory's commands.
    Memory,
}

/// A command of the table.
pub struct Command<T> {
    pub id: &'static str,
    pub set: Set,
    /// The slots its patterns may name.
    pub slots: &'static [&'static str],
    pub build: fn(&Found) -> Option<T>,
}

/// What every table says of an id.
pub struct Known {
    pub id: &'static str,
    pub set: Set,
    pub slots: &'static [&'static str],
}

/// The id's entry, in either table.
pub fn spec(id: &str) -> Option<Known> {
    if let Some(command) = INTENTS.iter().find(|command| command.id == id) {
        return Some(Known { id: command.id, set: command.set, slots: command.slots });
    }
    MEMORY.iter().find(|command| command.id == id).map(|command| Known {
        id: command.id,
        set: command.set,
        slots: command.slots,
    })
}

fn fixed(capability: CapabilityName, action: &str) -> Option<Intent> {
    Some(Intent::new(capability, action))
}

fn number(value: f64) -> Option<Value> {
    Some(js::number_value(value))
}

/// «Громче», «чуть погромче», «сделай тише на два», «убавь звук на три»; a repeated word is a step each: «тише, тише,
/// тише».
fn volume_steps(found: &Found) -> f64 {
    let again = found.slot("again");
    found
        .raw("by")
        .and_then(|by| found.pack.words.find_number(by))
        .unwrap_or_else(|| 1.0 + again.map_or(0.0, |again| again.split(' ').count() as f64))
}

fn clock_params(found: &Found, capability: CapabilityName, action: &str) -> Option<Intent> {
    let time = found.pack.words.parse_clock(found.raw("time")?)?;
    Some(intent(
        capability,
        action,
        vec![("hours", Some(Value::from(time.hours))), ("minutes", Some(Value::from(time.minutes)))],
    ))
}

macro_rules! commands {
    ($($id:literal, $set:ident, [$($slot:literal),*], $build:expr;)*) => {
        &[$(Command { id: $id, set: Set::$set, slots: &[$($slot),*], build: $build },)*]
    };
}

use CapabilityName::*;

/// The station's commands.
pub static INTENTS: &[Command<Intent>] = commands![
    // Time and date: the most frequent question, answered without the model.
    "time", Main, [], |_| fixed(Chat, "time");
    "date", Main, [], |_| fixed(Chat, "date");
    // Volume. Live, «чуть погромче» went to the model, which said it was louder and changed nothing.
    "louder", Main, ["again", "by"], |found| Some(intent(Volume, "louder", vec![("steps", number(volume_steps(found)))]));
    "quieter", Main, ["again", "by"], |found| Some(intent(Volume, "quieter", vec![("steps", number(volume_steps(found)))]));
    "volumeMax", Main, [], |_| fixed(Volume, "max");
    "volumeSet", Main, ["n"], |found| {
        let level = found.pack.words.find_number(found.raw("n").unwrap_or(""))?;
        Some(intent(Volume, "set", vec![("level", number(level))]))
    };
    // «Мьют»: live (02.11) it went to the conversation, where the model said it could not mute the speaker; Yandex
    // played a song called «мьют» for it, so it gets the plain words (Yandex's own, in Russian).
    "mute", Main, [], |_| fixed(Volume, "mute");
    "muteSlang", Main, [], |_| Some(intent(Volume, "mute", vec![("yandexText", text_value(Some("Выключи звук.")))]));
    "unmute", Main, [], |_| fixed(Volume, "unmute");
    "unmuteSlang", Main, [], |_| Some(intent(Volume, "unmute", vec![("yandexText", text_value(Some("Включи звук.")))]));
    "volumeStatus", Main, [], |_| fixed(Volume, "status");
    // Player. A stop said again before the station fell silent is one stop: «Стоп. Стоп.» (live, 12.11).
    "stop", Main, [], |_| fixed(Playback, "stop");
    "resume", Main, [], |_| fixed(Playback, "resume");
    "next", Main, [], |_| fixed(Playback, "next");
    // «Проиграй ещё раз этот трек сначала» (live, 02.11); «ещё раз» or «сначала» alone may be about the answer, not
    // the track: the pack's `need`.
    "replay", Main, [], |_| fixed(Playback, "replay");
    "previous", Main, [], |_| fixed(Playback, "previous");
    "bluetoothOn", Main, [], |_| fixed(Bluetooth, "on");
    "bluetoothOff", Main, [], |_| fixed(Bluetooth, "off");
    // Timers. Pause before set: live, «поставь таймер на паузу» was taken for «поставь таймер на …».
    "timerPause", Main, [], |_| fixed(Timers, "pause");
    "timerResume", Main, [], |_| fixed(Timers, "resume");
    "timerCancel", Main, [], |_| fixed(Timers, "cancel");
    "timerSet", Main, ["timer"], |found| {
        let (seconds, name) = found.pack.words.timer_parts(found.raw("timer").unwrap_or(""));
        Some(intent(Timers, "set", vec![("seconds", seconds.map(Value::from)), ("name", name.map(Value::from))]))
    };
    // «Таймер стирка на сорок минут»: the name before the length. «Таймер ещё на пять минут» names nothing: the
    // model's, as before timers had names.
    "timerNamed", Main, ["name", "duration"], |found| {
        let words = &found.pack.words;
        let seconds = words.parse_duration(found.raw("duration").unwrap_or("")).filter(|seconds| *seconds > 0);
        let name = words.timer_name(found.raw("name").unwrap_or(""))?;
        Some(intent(Timers, "set", vec![("seconds", seconds.map(Value::from)), ("name", Some(Value::from(name)))]))
    };
    "timerStatus", Main, [], |_| fixed(Timers, "status");
    // Alarms. Live, «поставь будильник через 2 минуты» went through the model: 1,6 s before Yandex got it.
    "alarmIn", Main, ["duration"], |found| {
        let seconds = found.pack.words.parse_duration(found.raw("duration").unwrap_or("")).filter(|seconds| *seconds > 0)?;
        Some(intent(Alarms, "set", vec![("inSeconds", Some(Value::from(seconds)))]))
    };
    "alarmSet", Main, ["time"], |found| clock_params(found, Alarms, "set").or_else(|| fixed(Alarms, "set"));
    // «Отключи будильник на 8 утра»: live, the model took it for a question about the alarms.
    "alarmCancel", Main, ["time"], |found| match found.raw("time") {
        None => fixed(Alarms, "cancel"),
        Some(_) => clock_params(found, Alarms, "cancel"),
    };
    // A lone «отложи» too: live 03.11, said while the alarm rang, it went to the model.
    "alarmSnooze", Main, [], |_| fixed(Alarms, "snooze");
    "alarmStatus", Main, [], |_| fixed(Alarms, "status");
    "dndOn", Main, [], |_| fixed(DoNotDisturb, "on");
    "dndOff", Main, [], |_| fixed(DoNotDisturb, "off");
    // Content. «Включи радиостудия 21»: live (02.11) recognition glued the word to the station's name (`glued`).
    "radio", Main, ["station", "glued"], |found| {
        Some(intent(Radio, "play", vec![("station", found.text("station").or_else(|| found.text("glued")))]))
    };
    // Ours plays what was liked here; Yandex, on its route, plays its own «Мне нравится».
    "favorites", Main, [], |_| Some(intent(Music, "play", vec![("favorites", Some(Value::Bool(true)))]));
    "music", Main, ["query"], |found| Some(intent(Music, "play", vec![("query", found.text("query"))]));
    "tale", Main, ["topic"], |found| Some(intent(Tales, "tell", vec![("topic", found.text("topic"))]));
    "audiobook", Main, ["query"], |found| Some(intent(Tales, "audiobook", vec![("query", found.text("query"))]));
    // Lookups. «Какая сейчас погода» too: live (02.11) it went to the model, and the temperature missed the display.
    "weather", Main, ["day", "asked"], |found| {
        let parts: Vec<&str> = [found.raw("day"), found.raw("asked")].into_iter().flatten().collect();
        let when = parts.join(" ");
        Some(intent(Weather, "forecast", vec![("when", super::engine::rest(Some(&when)))]))
    };
    // «Расскажи новость» too: live (02.11) it went to the model first, a second more.
    "news", Main, ["topic"], |found| Some(intent(News, "headlines", vec![("topic", found.text("topic"))]));
    // Reminders.
    "reminderList", Main, [], |_| fixed(Reminders, "list");
    "reminderCancel", Main, [], |_| fixed(Reminders, "cancel");
    // «через 10 минут выключи свет», «в 18:30 включи радио» (skills/own/later_skill.rs): the rest put off.
    "later", Main, [], |found| crate::skills::own::later_skill::intent_in(&found.pack.words, found.phrase);
    "laterCancelAll", Main, [], |_| fixed(Later, "cancelAll");
    "laterCancel", Main, [], |_| fixed(Later, "cancel");
    "laterList", Main, [], |_| fixed(Later, "list");
    // Only what the reminders read well; the rest goes on to the model and its set_reminder (live, 06.12: «напомни
    // мне завтра где-то в 12…» got «Скажите, когда напомнить» here).
    "reminder", Main, ["request"], |found| {
        let request = crate::skills::own::reminders_skill::quick_request_in(&found.pack.words, found.raw("request")?)?;
        Some(intent(Reminders, "set", vec![("request", text_value(Some(&request)))]))
    };
    // Calls and voice messages.
    "callAnswer", Main, [], |_| fixed(Calls, "answer");
    "callHangUp", Main, [], |_| fixed(Calls, "hangup");
    // «позвони маме ещё раз»: the contact without the «ещё раз» (live 02.11 it went to Yandex as «маме ещё раз»).
    "call", Main, ["contact"], |found| Some(intent(Calls, "call", vec![("contact", text_value(found.raw("contact")))]));
    // «передай маме, что я задержусь»: the contact, and the message without «что» («Я задержусь»).
    "message", Main, ["contact", "text"], |found| {
        let text = found.raw("text").unwrap_or("");
        // «напиши навык…», «напиши мне виджет…»: a thing to make (src/talk/rules.rs), not a message.
        if crate::talk::rules::names_a_thing(found.raw("contact").unwrap_or(""), text) {
            return None;
        }
        let mut chars = text.chars();
        let capital: String = chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default();
        Some(intent(Calls, "message", vec![("contact", text_value(found.raw("contact"))), ("text", Some(Value::String(capital)))]))
    };
    // Yandex's own, in the Russian pack only. Live 02.11: «Кто сейчас играет?» went to the model, which said it could
    // not.
    "musicRecognition", Main, [], |_| fixed(MusicRecognition, "recognize");
    "morningShow", Main, [], |_| fixed(MorningShow, "start");
    "skill", Main, ["name"], |found| Some(intent(Skills, "launch", vec![("name", text_value(found.raw("name")))]));
    "findPhone", Main, [], |_| fixed(Account, "find_phone");
    "shopping", Main, [], |_| fixed(Account, "shopping_list");
    // Games.
    "game", Main, ["game"], |found| Some(intent(Games, "start", vec![("game", found.text("game"))]));
    // Under music recognition hears more than was said: «Алиса, дальше» came as «Что дальше?» twice (01.11). Yandex
    // gets the command itself: «Что дальше?» it answered with «Не поняла».
    "nextWhilePlaying", WhilePlaying, [], |_| Some(intent(Playback, "next", vec![("yandexText", text_value(Some("Дальше.")))]));
    // Only while it plays: otherwise «мне нравится» is a remark for the model (live 03.11).
    "like", WhilePlaying, [], |_| fixed(Playback, "like");
    "dislike", WhilePlaying, [], |_| fixed(Playback, "dislike");
    // Under loud music or a ringing timer «Алиса, стоп» comes mangled: «Со стол?», «Олесоп» (live, 31.10 and 02.11).
    "stopWhileBusy", WhileBusy, [], |_| Some(intent(Playback, "stop", vec![("yandexText", text_value(Some("Стоп.")))]));
    // «Включи Miyagi»: something to play by its name alone, only while Yandex serves music first; the pack's `not`
    // keeps the home, the settings and our other skills the model's.
    "playAnything", PlayAnything, ["query"], |found| Some(intent(Music, "play", vec![("query", text_value(Some(found.raw("query")?)))]));
];

fn span(found: &Found) -> PauseSpan {
    if found.raw("hour").is_some() {
        PauseSpan::Hour
    } else if found.raw("manual").is_some() {
        PauseSpan::UntilResumed
    } else {
        PauseSpan::Morning
    }
}

fn said(found: &Found) -> Option<String> {
    found.slot("text").map(str::to_string)
}

/// The memory's commands (memory/commands.rs).
pub static MEMORY: &[Command<MemoryCommand>] = commands![
    // Wiping and switching only in the panel, with the right to change memory.
    "memoryPanelOnly", Memory, [], |_| Some(MemoryCommand::PanelOnly);
    "memoryPause", Memory, ["morning", "hour", "manual"], |found| Some(MemoryCommand::Pause(span(found)));
    "memoryResume", Memory, [], |_| Some(MemoryCommand::Resume);
    "aboutMe", Memory, [], |_| Some(MemoryCommand::AboutMe);
    "recall", Memory, ["text"], |found| said(found).map(MemoryCommand::Recall);
    // A work folder's lesson (docs/plans/course-and-lessons.md, section 4), before «запомни»: «запомни для этой папки
    // …» asks for the folder's name, «запомни для папки лендинг …» gives it (with nothing after it, empty).
    "thisFolderLesson", Memory, [], |_| Some(MemoryCommand::ThisFolderLesson);
    "folderLesson", Memory, ["text"], |found| Some(MemoryCommand::FolderLesson(said(found).unwrap_or_default()));
    "remember", Memory, ["text"], |found| said(found).map(MemoryCommand::Remember);
    "forget", Memory, ["text"], |found| said(found).map(MemoryCommand::Forget);
];
