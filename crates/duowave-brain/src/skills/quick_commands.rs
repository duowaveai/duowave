//! Quick rules: frequent commands recognised without the model, at once and the same way every time. Patterns
//! are anchored on the whole command, so "включи свет на кухне" is not taken for "включи" anything else; what
//! they do not cover goes to the model with tools.
//!
//! The rules are the command packs' (`skills/commands`, docs/plans/multilingual-speech.md): every language the home
//! holds, by one engine, the household's first. A match carries the language of the pack that took it.

#[cfg(test)]
use regex::Regex;
#[cfg(test)]
use serde_json::Value;

#[cfg(test)]
use super::capabilities::CapabilityName;
use super::capabilities::Intent;
use super::commands::{self, Set};
use crate::config::ModelProfile;

#[derive(Debug, Clone, PartialEq)]
pub struct QuickMatch {
    pub intent: Intent,
    /// The rule's name, for the journal.
    pub rule: &'static str,
    /// The language of the pack the rule is of; none — a rule of no one language.
    pub language: Option<String>,
}

impl QuickMatch {
    /// A rule's intent, of no one language.
    pub fn new(intent: Intent, rule: &'static str) -> QuickMatch {
        QuickMatch { intent, rule, language: None }
    }
}

fn matched(set: Set, text: &str) -> Option<QuickMatch> {
    commands::find(set, text).map(|found| QuickMatch {
        intent: found.intent,
        rule: found.id,
        language: Some(found.language.to_string()),
    })
}

/// A quick rule for the command, if one matches the whole of it.
pub fn match_quick_command(text: &str) -> Option<QuickMatch> {
    matched(Set::Main, text)
}

/// A stop and nothing else, as recognition heard it («Стоп.», «Хватит», «Состоп», «Стоп. Стоп.»): interim recognition
/// ends the command on it without waiting for the end of speech (src/speech/interim_recognition.rs).
pub fn is_stop(text: &str) -> bool {
    match_quick_command(text).is_some_and(|found| found.rule == "stop")
}

/// A command as recognition heard it, through `matcher` (rules that take a whole normalized command): as heard,
/// then without what is left of the wake word, then without a word before the command. The plugins' phrases are
/// heard the same way as the built-in rules, each variant normalized as those rules read phrases (`text::normalize`:
/// «let's» as «let s»).
pub fn match_heard<T>(text: &str, matcher: impl Fn(&str) -> Option<T>) -> Option<T> {
    commands::heard(text, |phrase| matcher(&crate::skills::text::normalize(phrase)))
}

/// Under music recognition hears more than was said: «Алиса, дальше» came as «Что дальше?» twice (01.11). While
/// the player plays such a phrase is the player's; otherwise it stays the model's.
pub fn match_while_playing(text: &str) -> Option<QuickMatch> {
    matched(Set::WhilePlaying, text)
}

/// Under loud music or a ringing timer «Алиса, стоп» comes mangled: «Со стол?», «Олесоп» (live, 31.10 and 02.11).
/// While something plays or rings, such a word alone is a stop (the timer's or the alarm's while one rings: the
/// router's interceptor).
pub fn match_while_busy(text: &str) -> Option<QuickMatch> {
    matched(Set::WhileBusy, text)
}

/// «Включи Miyagi», «поставь что-нибудь спокойное»: something to play, by its name alone. Only while Yandex serves
/// music first (the router asks): it gets the request itself and knows artists, stations and the rest; without
/// the rule the model chose first, 1–1,7 s more (live, 02.11).
pub fn match_play_anything(text: &str) -> Option<QuickMatch> {
    matched(Set::PlayAnything, text)
}

/// The language of a phrase no rule took, as the rule of `locale::of_phrase` gives it from the text alone.
fn language_of(text: &str) -> String {
    crate::locale::of_phrase(None, None, text)
}

/// Whether a command for the station is likely (an imperative, a wish to hear something, words of station
/// capabilities outside a question). Then the model's choice of tool comes before any answer; otherwise the
/// answer is a conversation and starts at once with the jingle.
pub fn looks_like_command(text: &str) -> bool {
    looks_like_command_in(&language_of(text), text)
}

/// `looks_like_command` by the words of the phrase's language; a language without them: a command, so the model has
/// its tools.
pub fn looks_like_command_in(language: &str, text: &str) -> bool {
    match commands::pack(language).and_then(|pack| pack.model.as_ref()) {
        Some(model) => model.looks_like_command(&commands::normalize(text)),
        None => true,
    }
}

/// The model profile: smart for tools and hard questions, fast for short replies.
pub fn choose_profile(text: &str, command: bool) -> ModelProfile {
    choose_profile_in(&language_of(text), text, command)
}

/// `choose_profile` by the words of the phrase's language; a language without them: smart.
pub fn choose_profile_in(language: &str, text: &str, command: bool) -> ModelProfile {
    if command || hard_in(language, text) {
        return ModelProfile::Smart;
    }
    ModelProfile::Fast
}

/// A hard question: one of its words, or a phrase of 14 words and more; in a language without the words, every
/// question.
fn hard_in(language: &str, text: &str) -> bool {
    match commands::pack(language).and_then(|pack| pack.model.as_ref()) {
        Some(model) => model.hard(&commands::normalize(text)),
        None => true,
    }
}

/// Why `choose_profile` gave this profile for the phrase, for the deal (src/router): «Быстрая» only for a short one;
/// «Умная» for a command or a hard question. A phrase that is both is the command's: the rule asks that first.
pub fn profile_reason(text: &str, profile: ModelProfile) -> crate::router::Reason {
    profile_reason_in(&language_of(text), text, profile)
}

/// `profile_reason` by the words of the phrase's language.
pub fn profile_reason_in(language: &str, text: &str, profile: ModelProfile) -> crate::router::Reason {
    use crate::router::Reason;
    match profile {
        ModelProfile::Fast => Reason::RuleShort,
        ModelProfile::Smart if looks_like_command_in(language, text) => Reason::RuleCommand,
        ModelProfile::Smart if hard_in(language, text) => Reason::RuleHard,
        ModelProfile::Smart => Reason::RuleCommand,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn quick(text: &str) -> Option<Intent> {
        match_quick_command(text).map(|found| found.intent)
    }

    fn exact(capability: CapabilityName, action: &str, params: Value) -> Option<Intent> {
        Some(Intent { capability, action: action.into(), params: params.as_object().cloned().unwrap() })
    }

    fn is(text: &str, capability: CapabilityName, action: &str) {
        let found = quick(text).unwrap_or_else(|| panic!("{text}: no rule"));
        assert_eq!((found.capability, found.action.as_str()), (capability, action), "{text}");
    }

    fn param(text: &str, key: &str) -> Value {
        quick(text).unwrap_or_else(|| panic!("{text}: no rule")).params.get(key).cloned().unwrap_or(Value::Null)
    }

    use CapabilityName::*;

    #[test]
    fn knows_volume_commands() {
        assert_eq!(quick("Громче"), exact(Volume, "louder", json!({"steps": 1})));
        assert_eq!(quick("сделай громче на два"), exact(Volume, "louder", json!({"steps": 2})));
        is("потише", Volume, "quieter");
        assert_eq!(quick("Чуть погромче."), exact(Volume, "louder", json!({"steps": 1})));
        assert_eq!(quick("Ещё чуть-чуть тише"), exact(Volume, "quieter", json!({"steps": 1})));
        assert_eq!(quick("Тише, тише, тише."), exact(Volume, "quieter", json!({"steps": 3})));
        assert_eq!(quick("убавь звук на три"), exact(Volume, "quieter", json!({"steps": 3})));
        assert_eq!(quick("Громкость 7."), exact(Volume, "set", json!({"level": 7})));
        is("громкость на максимум", Volume, "max");
        is("выключи звук", Volume, "mute");
        // Live (02.11): «Мьют» went to the conversation.
        is("Мьют.", Volume, "mute");
        is("замьють", Volume, "mute");
        is("Самьют.", Volume, "mute");
        assert_eq!(param("Самьют.", "yandexText"), json!("Выключи звук."));
        is("размьють", Volume, "unmute");
    }

    #[test]
    fn knows_the_player() {
        is("Стоп.", Playback, "stop");
        is("Алиса, хватит", Playback, "stop");
        // «Алиса, стоп» said quickly: the wake word's «с» heard with the command.
        is("Состоп.", Playback, "stop");
        is("So stop.", Playback, "stop");
        is("Продолжу.", Playback, "resume");
        // Live (02.11): «ты» before the command; the track again from the start.
        is("Ты продолжи.", Playback, "resume");
        is("Ну стоп.", Playback, "stop");
        // Said again before the station fell silent (live, 12.11).
        is("Стоп. Стоп.", Playback, "stop");
        is("Хватит, хватит!", Playback, "stop");
        is("Проиграй ещё раз этот трек сначала.", Playback, "replay");
        is("включи эту песню заново", Playback, "replay");
        is("повтори трек", Playback, "replay");
        is("включи песню сначала", Playback, "replay");
        // About the answer, not the track.
        assert_eq!(quick("Ещё раз"), None);
        assert_eq!(quick("сначала"), None);
        assert_eq!(quick("Ты кто?"), None);
    }

    #[test]
    fn says_which_text_is_a_stop_and_nothing_else() {
        for text in ["Стоп.", "Хватит!", "Состоп.", "Стоп. Стоп.", "Замолчи.", "Ну стоп.", "Выключи музыку."]
        {
            assert!(is_stop(text), "{text}");
        }
        // More words after it, before it, or another command.
        for text in ["Стоп, а какая погода?", "Отлично. Стоп. Стоп.", "Стоп-кран", "Продолжи.", "Сто.", ""]
        {
            assert!(!is_stop(text), "{text}");
        }
    }

    #[test]
    fn likes_what_plays_only_while_it_plays_and_plays_what_was_liked_live_03_11() {
        let playing =
            |text: &str| match_while_playing(text).map(|found| (found.intent.capability, found.intent.action));
        for like in ["Мне нравится.", "мне очень нравится", "Поставь лайк", "лайк", "лайкни", "запомни эту песню"]
        {
            assert_eq!(playing(like), Some((Playback, "like".to_string())), "{like}");
        }
        for dislike in ["Мне не нравится.", "не нравится", "дизлайк", "поставь дизлайк"]
        {
            assert_eq!(playing(dislike), Some((Playback, "dislike".to_string())), "{dislike}");
        }
        // With nothing playing it is a remark for the model.
        assert_eq!(quick("Мне нравится."), None);
        assert_eq!(playing("Мне нравится твой голос"), None);
        for favorites in
            ["Включи любимое", "включи мою любимую музыку", "поставь понравившиеся песни", "включи избранное"]
        {
            assert_eq!(quick(favorites), exact(Music, "play", json!({"favorites": true})), "{favorites}");
        }
    }

    #[test]
    fn takes_off_what_is_left_of_the_wake_word_only_when_the_phrase_as_heard_matches_nothing() {
        is("За что сейчас играет?", MusicRecognition, "recognize");
        is("Сдальше", Playback, "next");
        assert_eq!(quick("За что?"), None);
        assert_eq!(quick("Сохрани это"), None);
        assert_eq!(quick("С днём рождения"), None);
        is("Сколько времени", Chat, "time");
        is("продолжи", Playback, "resume");
        is("следующий трек", Playback, "next");
        is("назад", Playback, "previous");
    }

    #[test]
    fn knows_timers_alarms_and_do_not_disturb() {
        assert_eq!(quick("Поставь таймер на 5 минут"), exact(Timers, "set", json!({"seconds": 300})));
        assert_eq!(quick("таймер на полчаса"), exact(Timers, "set", json!({"seconds": 1800})));
        is("отмени таймер", Timers, "cancel");
        is("через 10 минут выключи свет", Later, "set");
        is("в 18:30 включи радио", Later, "set");
        is("отмени отложенное", Later, "cancel");
        is("отмени все отложенные", Later, "cancelAll");
        is("что отложено", Later, "list");
        is("сколько осталось", Timers, "status");
        assert_eq!(quick("Поставь будильник на 7:30"), exact(Alarms, "set", json!({"hours": 7, "minutes": 30})));
        assert_eq!(quick("разбуди меня через 2 минуты"), exact(Alarms, "set", json!({"inSeconds": 120})));
        is("не беспокоить", DoNotDisturb, "on");
    }

    #[test]
    fn names_a_timer_said_with_what_it_is_for() {
        let set = |seconds: Option<u64>, name: &str| exact(Timers, "set", json!({"seconds": seconds, "name": name}));
        assert_eq!(quick("Поставь таймер на чай на пять минут"), set(Some(300), "чай"));
        assert_eq!(quick("таймер на пять минут на чай"), set(Some(300), "чай"));
        assert_eq!(quick("таймер на сорок минут для стирки"), set(Some(2400), "стирки"));
        assert_eq!(quick("поставь таймер стирка на сорок минут"), set(Some(2400), "стирка"));
        // Only the name: the length is asked next, the name waits for it.
        assert_eq!(quick("поставь таймер на чай"), exact(Timers, "set", json!({"name": "чай"})));
        // No name: as before.
        assert_eq!(quick("Поставь таймер на 5 минут"), exact(Timers, "set", json!({"seconds": 300})));
    }

    /// Review G10: a number said without its unit is no name — «На сколько поставить таймер?», not «…таймер «пять»?»;
    /// nor is a word of the request itself.
    #[test]
    fn names_a_timer_neither_by_a_bare_number_nor_by_a_word_of_the_request() {
        assert_eq!(quick("Поставь таймер на пять"), exact(Timers, "set", json!({})));
        assert_eq!(quick("таймер на 5"), exact(Timers, "set", json!({})));
        assert_eq!(quick("засеки двадцать пять"), exact(Timers, "set", json!({})));
        // The name stays, the length is asked again.
        assert_eq!(quick("поставь таймер на чай на пять"), exact(Timers, "set", json!({"name": "чай"})));
        assert_eq!(quick("таймер на пять для стирки"), exact(Timers, "set", json!({"name": "стирки"})));
        // «Ещё», «снова», «мне»: the model's, as before timers had names.
        for text in ["Поставь таймер ещё на пять минут", "таймер снова на 10 минут", "поставь таймер мне на пять минут"]
        {
            assert_eq!(quick(text), None, "{text}");
        }
    }

    #[test]
    fn takes_the_timer_and_alarm_phrases_of_the_live_check_02_11() {
        // «Поставь таймер на паузу» was a timer to set, «на сколько?» in a loop.
        assert_eq!(quick("Поставь таймер на паузу."), exact(Timers, "pause", json!({})));
        is("Таймер на паузу.", Timers, "pause");
        is("Продолжи таймер.", Timers, "resume");
        is("Отключи таймер.", Timers, "cancel");
        assert_eq!(quick("Поставь будильник через 2 минуты."), exact(Alarms, "set", json!({"inSeconds": 120})));
        assert_eq!(
            quick("Отключи будильник на 8:00 утра."),
            exact(Alarms, "cancel", json!({"hours": 8, "minutes": 0}))
        );
        assert_eq!(quick("Выключи будильник"), exact(Alarms, "cancel", json!({})));
        assert_eq!(quick("Отмени будильник на завтра"), None);
        is("Какие будильники сейчас установлены?", Alarms, "status");
        is("Отложи будильник.", Alarms, "snooze");
        is("Отложи.", Alarms, "snooze");
        assert_eq!(quick("Отложи на завтра"), None);
    }

    #[test]
    fn knows_content_lookups_calls_and_yandex_services() {
        assert_eq!(quick("Включи радио Студия 21"), exact(Radio, "play", json!({"station": "студия 21"})));
        assert_eq!(quick("включи радио"), exact(Radio, "play", json!({})));
        // Recognition glued the words (live, 02.11).
        assert_eq!(quick("Включи радиостудия 21."), exact(Radio, "play", json!({"station": "студия 21"})));
        assert_eq!(quick("включи радиостанцию европа плюс"), exact(Radio, "play", json!({"station": "европа плюс"})));
        assert_eq!(quick("расскажи сказку про ежика"), exact(Tales, "tell", json!({"topic": "ежика"})));
        assert_eq!(quick("какая погода завтра"), exact(Weather, "forecast", json!({"when": "завтра"})));
        assert_eq!(quick("Какая сейчас погода?"), exact(Weather, "forecast", json!({"when": "сейчас"})));
        assert_eq!(
            quick("какая завтра погода в москве"),
            exact(Weather, "forecast", json!({"when": "завтра в москве"}))
        );
        assert_eq!(quick("какая погода"), exact(Weather, "forecast", json!({})));
        assert_eq!(quick("будет ли дождь завтра"), exact(Weather, "forecast", json!({"when": "завтра"})));
        // Live (02.11): «новость» went to the model first.
        assert_eq!(quick("Расскажи новость."), exact(News, "headlines", json!({})));
        assert_eq!(quick("какие новости про футбол"), exact(News, "headlines", json!({"topic": "про футбол"})));
        assert_eq!(
            quick("напомни через минуту выключить чайник"),
            exact(Reminders, "set", json!({"request": "через минуту выключить чайник"}))
        );
        assert_eq!(
            quick("Напомни мне завтра где-то в 12:00 зарегаться в Discord."),
            exact(Reminders, "set", json!({"request": "завтра где-то в 12:00 зарегаться в discord"}))
        );
        for model in [
            "напомни про счета",
            "Напомни мне завтра где-то в 12:00, чтобы я сделал этот, как его? Сейчас, секунду. Секунду, погоди, погоди, \
             погоди. Чтобы я зарегался в Discord.",
        ] {
            assert_eq!(match_quick_command(model), None, "{model}");
        }
        is("ответь", Calls, "answer");
        assert_eq!(quick("позвони маме"), exact(Calls, "call", json!({"contact": "маме"})));
        let mother = Regex::new("^мам[еу]$").unwrap();
        for again in [
            "позвони маме ещё раз",
            "позвони маме еще раз",
            "набери маму снова",
            "позвони маме обратно",
            "перезвони маме ещё раз",
        ] {
            let contact = param(again, "contact");
            assert!(mother.is_match(contact.as_str().unwrap()), "{again}: {contact}");
        }
        assert_eq!(
            quick("Передай маме, что я задержусь."),
            exact(Calls, "message", json!({"contact": "маме", "text": "Я задержусь"}))
        );
        assert_eq!(param("напиши папе ужин готов", "contact"), json!("папе"));
        assert_eq!(param("напиши папе ужин готов", "text"), json!("Ужин готов"));
        is("что сейчас играет", MusicRecognition, "recognize");
        is("запусти навык угадай мелодию", Skills, "launch");
        is("который час", Chat, "time");
    }

    #[test]
    fn asks_yandex_what_plays_however_it_is_asked_live_02_11() {
        for text in [
            "Кто сейчас играет?",
            "Какая музыка сейчас играет?",
            "Какая это песня?",
            "Что за песня сейчас играет?",
            "Что звучит?",
            "Кто это поёт?",
            "Какой трек играет?",
            "Определи песню.",
        ] {
            is(text, MusicRecognition, "recognize");
        }
        for text in ["Какая песня у тебя любимая?", "Во что сейчас играем?", "Кто играет в финале?"]
        {
            assert_eq!(quick(text), None, "{text}");
        }
    }

    #[test]
    fn leaves_the_rest_to_the_model() {
        assert_eq!(quick("включи свет на кухне"), None);
        assert_eq!(quick("почему небо голубое"), None);
        assert_eq!(quick("как дела"), None);
    }

    #[test]
    fn tells_commands_from_conversation_and_picks_the_model_profile() {
        assert!(looks_like_command("включи свет на кухне"));
        assert!(looks_like_command("хочу послушать что-нибудь спокойное"));
        assert!(!looks_like_command("почему небо голубое"));
        assert!(!looks_like_command("сколько стоит таймер на кухню"));
        assert!(looks_like_command("говори потише"));
        assert_eq!(choose_profile("как дела", false), ModelProfile::Fast);
        assert_eq!(choose_profile("почему небо голубое", false), ModelProfile::Smart);
        assert_eq!(choose_profile("включи свет", true), ModelProfile::Smart);
    }

    #[test]
    fn says_why_the_rule_gave_its_profile() {
        use crate::router::Reason;
        let reason = |text: &str, command: bool| profile_reason(text, choose_profile(text, command));
        assert_eq!(reason("как дела", false), Reason::RuleShort);
        assert_eq!(reason("почему небо голубое", false), Reason::RuleHard);
        let long = "как ты думаешь сколько лет может прожить обычная домашняя кошка если её хорошо кормить и лечить";
        assert!(!looks_like_command(long));
        assert_eq!(reason(long, false), Reason::RuleHard);
        assert_eq!(reason("включи свет на кухне", true), Reason::RuleCommand);
        // An answer to the command's question («На сколько?» — «На две минуты»): the short rule gave the model.
        assert_eq!(reason("на две минуты", false), Reason::RuleShort);
    }

    #[test]
    fn checks_the_glued_radio_name_as_the_look_ahead_did() {
        // «радиостанция …» without «включи радиостанцию»: neither a station's name nor the station rule.
        assert_eq!(quick("включи радиостанция"), None);
        assert_eq!(quick("вруби радиорекорд"), exact(Radio, "play", json!({"station": "рекорд"})));
        assert_eq!(rule_of("Включи радиостудия 21."), Some("radio"));
    }

    fn rule_of(text: &str) -> Option<&'static str> {
        match_quick_command(text).map(|found| found.rule)
    }
}
