//! The command packs: the built-in ones read and keep every example; an offered one is checked before it is taken;
//! English says the main commands with their parts; times, plurals and durations are read and said per language.

use serde_json::{json, Value};

use super::engine;
use super::table::{self, Set};
use super::*;
use crate::locale::packs::{Packs, Refusal};
use crate::memory::commands::{Command, PauseSpan};

fn en() -> &'static Pack {
    pack("en").expect("the English pack is built in")
}

fn ru() -> &'static Pack {
    pack("ru").expect("the Russian pack is built in")
}

/// A main command said to one pack alone, as heard: its id and its intent.
fn said(pack: &'static Pack, text: &str) -> Option<(&'static str, Intent)> {
    let packs = [pack];
    engine::heard(text, &packs, |phrase| engine::first(table::INTENTS, Set::Main, &packs, phrase))
        .map(|hit| (hit.id, hit.value))
}

fn param(intent: &Intent, name: &str) -> Value {
    intent.params.get(name).cloned().unwrap_or(Value::Null)
}

/// A pack's text with these commands and examples, nothing else.
fn offered(commands: Value, examples: Value) -> String {
    json!({"language": "de", "version": 2, "format": FORMAT, "status": "draft", "commands": commands, "examples": examples})
        .to_string()
}

fn leaked(text: &str) -> &'static Pack {
    Box::leak(Box::new(Pack::read(text).expect("the pack reads")))
}

#[test]
fn the_built_in_packs_keep_every_example() {
    for code in ["ru", "en"] {
        let pack = pack(code).unwrap_or_else(|| panic!("{code} is built in"));
        assert_eq!(pack.language, code);
        assert!(pack.model.is_some(), "{code} decides the model's path");
        pack.check().unwrap_or_else(|error| panic!("{code}: {error}"));
        for id in pack.ids() {
            assert!(pack.examples.get(id).is_some_and(|examples| !examples.is_empty()), "{code}: {id} has no example");
        }
    }
    let english = en().ids();
    let russian = ru().ids();
    assert!(english.is_subset(&russian), "English says only commands Russian says: {:?}", english.difference(&russian));
    for yandex in ["musicRecognition", "morningShow", "skill", "findPhone", "shopping", "muteSlang", "unmuteSlang"] {
        assert!(!english.contains(yandex), "{yandex} is Yandex's own, in Russian only");
    }
}

#[test]
fn english_says_the_main_commands_with_their_parts() {
    let (id, intent) = said(en(), "Set a timer for five minutes").unwrap();
    assert_eq!((id, param(&intent, "seconds")), ("timerSet", json!(300)));
    let (id, intent) = said(en(), "set a pasta timer for 10 minutes").unwrap();
    assert_eq!((id, param(&intent, "seconds"), param(&intent, "name")), ("timerNamed", json!(600), json!("pasta")));
    let (id, intent) = said(en(), "volume 5").unwrap();
    assert_eq!((id, param(&intent, "level")), ("volumeSet", json!(5)));
    let (id, intent) = said(en(), "turn it up by three").unwrap();
    assert_eq!((id, param(&intent, "steps")), ("louder", json!(3)));
    let (_, intent) = said(en(), "louder, louder").unwrap();
    assert_eq!(param(&intent, "steps"), json!(2));
    let (id, intent) = said(en(), "Set an alarm for 7 am").unwrap();
    assert_eq!((id, param(&intent, "hours"), param(&intent, "minutes")), ("alarmSet", json!(7), json!(0)));
    let (_, intent) = said(en(), "wake me up at seven thirty pm").unwrap();
    assert_eq!((param(&intent, "hours"), param(&intent, "minutes")), (json!(19), json!(30)));
    let (id, intent) = said(en(), "set an alarm in 20 minutes").unwrap();
    assert_eq!((id, param(&intent, "inSeconds")), ("alarmIn", json!(1200)));
    let (id, intent) = said(en(), "Call mom again").unwrap();
    assert_eq!((id, param(&intent, "contact")), ("call", json!("mom")));
    let (id, intent) = said(en(), "Tell mom that I'll be late").unwrap();
    assert_eq!(
        (id, param(&intent, "contact"), param(&intent, "text")),
        ("message", json!("mom"), json!("I'll be late"))
    );
    let (id, intent) = said(en(), "What's the weather tomorrow?").unwrap();
    assert_eq!((id, param(&intent, "when")), ("weather", json!("tomorrow")));
    let (id, intent) = said(en(), "Remind me to call mom in an hour").unwrap();
    assert_eq!((id, param(&intent, "request")), ("reminder", json!("in an hour to call mom")));
    let (id, intent) = said(en(), "in 10 minutes turn off the light").unwrap();
    assert_eq!(
        (id, param(&intent, "after"), param(&intent, "command")),
        ("later", json!(600), json!("turn off the light"))
    );
    let (_, intent) = said(en(), "tomorrow at 9 am play some music").unwrap();
    assert_eq!(
        (param(&intent, "hours"), param(&intent, "tomorrow"), param(&intent, "command")),
        (json!(9), json!(true), json!("play some music"))
    );
    assert_eq!(said(en(), "in the morning turn off the light"), None, "no length after «in»");
    assert_eq!(said(en(), "remind me to call mom"), None, "no time: the model's");
}

#[test]
fn a_phrase_is_of_the_pack_that_took_it() {
    let found = find(Set::Main, "Turn it up").unwrap();
    assert_eq!((found.id, found.language), ("louder", "en"));
    let found = find(Set::Main, "Сделай погромче").unwrap();
    assert_eq!((found.id, found.language), ("louder", "ru"));
    assert_eq!(memory("Remember that I'm allergic to nuts").map(|(_, language)| language), Some("en"));
}

#[test]
fn english_memory_commands_keep_the_apostrophe() {
    let packs = [en()];
    let remember = engine::memory("Remember that I'm allergic to nuts", &packs).map(|hit| hit.value);
    assert_eq!(remember, Some(Command::Remember("i'm allergic to nuts".into())));
    let pause = engine::memory("Don't remember anything until morning", &packs).map(|hit| hit.value);
    assert_eq!(pause, Some(Command::Pause(PauseSpan::Morning)));
}

#[test]
fn the_packs_keep_an_apostrophe_in_a_word_the_talk_parts_it() {
    assert_eq!(normalize("What's the weather?"), "what's the weather");
    assert_eq!(normalize("Rock ’n’ roll"), "rock n roll");
    assert_eq!(crate::skills::text::normalize("What's the weather?"), "what s the weather");
}

/// A polite word of a language can be its «yes» too: «ya» in Indonesian, «जी» in Hindi. Beside a command it goes, alone
/// it is the answer. Every yes and no of every talk pack is still there with the language's own commands held.
#[test]
fn a_yes_of_polite_words_alone_stays() {
    let locales = format!("{}/../../gateway/locales", env!("CARGO_MANIFEST_DIR"));
    let read = |kind: &str, code: &str| std::fs::read_to_string(format!("{locales}/{kind}/{code}.json"));
    let mut seen = 0;
    for file in std::fs::read_dir(format!("{locales}/talk")).unwrap() {
        let code = file.unwrap().path().file_stem().unwrap().to_string_lossy().into_owned();
        let Ok(commands) = read("commands", &code) else { continue };
        let packs = [leaked(&commands), ru(), en()];
        let talk: Value = serde_json::from_str(&read("talk", &code).unwrap()).unwrap();
        for list in ["yes", "no"] {
            for word in talk["work"]["allow"][list].as_array().unwrap_or_else(|| panic!("{code}: no {list}")) {
                let word = word.as_str().unwrap();
                assert!(
                    !engine::normalize_with(word, &packs).is_empty(),
                    "{code}: the {list} «{word}» is read as nothing"
                );
            }
        }
        seen += 1;
    }
    assert_eq!(seen, 14);
    let id = [leaked(&read("commands", "id").unwrap()), en()];
    assert_eq!(engine::normalize_with("Ya!", &id), "ya");
    assert_eq!(engine::normalize_with("Tolong nyalakan lampu ya", &id), "nyalakan lampu");
    assert_eq!(engine::normalize_with("пожалуйста, стоп", &[ru()]), "стоп");
}

#[test]
fn the_wake_word_said_first_goes() {
    let wake = engine::wake_regex(&["Джарвис", "Jarvis"]);
    assert_eq!(wake.replace("джарвис стоп", ""), "стоп");
    assert_eq!(wake.replace("jarvis stop", ""), "stop");
    assert_eq!(wake.replace("стоп джарвис", ""), "стоп джарвис");
    assert!(!engine::wake_regex::<&str>(&[]).is_match("стоп"));
}

#[test]
fn a_text_is_read_by_the_pack_of_its_language() {
    assert_eq!(pack_for_text("через 5 минут").language, "ru");
    assert_eq!(pack_for_text("in five minutes").language, "en");
    assert_eq!(crate::skills::text::parse_clock("через 5 минут"), None, "not «5» read in English");
    assert_eq!(crate::skills::text::parse_duration("in five minutes"), Some(300));
}

#[test]
fn english_reads_durations_and_clock_times() {
    let words = &en().words;
    assert_eq!(words.parse_duration("an hour and a half"), Some(5400));
    assert_eq!(words.parse_duration("half an hour"), Some(1800));
    assert_eq!(words.parse_duration("one hour twenty minutes"), Some(4800));
    assert_eq!(words.parse_duration("twenty-five minutes"), Some(1500));
    assert_eq!(words.parse_duration("90 seconds"), Some(90));
    assert_eq!(words.parse_duration("tomorrow"), None);
    let clock = |hours, minutes| Some(ClockTime { hours, minutes });
    assert_eq!(words.parse_clock("6:30 pm"), clock(18, 30));
    assert_eq!(words.parse_clock("seven thirty"), clock(7, 30));
    assert_eq!(words.parse_clock("12 am"), clock(0, 0));
    assert_eq!(words.parse_clock("noon"), clock(12, 0));
    assert_eq!(words.parse_clock("midnight"), clock(0, 0));
    assert_eq!(words.parse_clock("half past six"), None, "the model's");
    assert_eq!(words.parse_clock("in 5 minutes"), None, "a length, not a time");
}

/// A task for an agent with a time in it: the time first, last or alone (docs/plans/agent-first-decisions.md, stage 2).
#[test]
fn a_task_says_its_time_first_last_or_alone() {
    let clock = |hours, minutes| ClockTime { hours, minutes };
    let ru = &ru().words;
    assert_eq!(ru.when_in("через минуту найди три рецепта"), Some(When::After(60)));
    assert_eq!(ru.when_in("найди три рецепта через 10 минут"), Some(When::After(600)));
    assert_eq!(ru.when_in("в 18:52"), Some(When::At { day: 0, clock: clock(18, 52) }));
    assert_eq!(ru.when_in("найди три рецепта"), None);
    let en = &en().words;
    assert_eq!(en.when_in("in a minute find three dinner recipes"), Some(When::After(60)));
    assert_eq!(
        en.when_in("find three dinner recipes tomorrow at 7 pm"),
        Some(When::At { day: 1, clock: clock(19, 0) })
    );
    assert_eq!(en.when_in("find three dinner recipes"), None);
}

#[test]
fn a_reminder_says_its_time_first_or_last() {
    let clock = |hours, minutes| ClockTime { hours, minutes };
    let ru = &ru().words;
    let read = ru.read_request("через 10 минут выключить чайник").unwrap();
    assert_eq!((read.when, read.text.as_str()), (When::After(600), "выключить чайник"));
    let read = ru.read_request("выключить чайник через 10 минут").unwrap();
    assert_eq!(
        (read.when, read.text.as_str(), read.time_first.as_str()),
        (When::After(600), "выключить чайник", "через 10 минут выключить чайник")
    );
    let read = ru.read_request("завтра в 9 утра позвонить маме").unwrap();
    assert_eq!((read.when, read.text.as_str()), (When::At { day: 1, clock: clock(9, 0) }, "позвонить маме"));
    let read = ru.read_request("послезавтра в полдень что пора к врачу").unwrap();
    assert_eq!((read.when, read.text.as_str()), (When::At { day: 2, clock: clock(12, 0) }, "пора к врачу"));
    let en = &en().words;
    let read = en.read_request("in ten minutes to turn off the kettle").unwrap();
    assert_eq!((read.when, read.text.as_str()), (When::After(600), "turn off the kettle"));
    let read = en.read_request("to call mom tomorrow at 7 pm").unwrap();
    assert_eq!((read.when, read.text.as_str()), (When::At { day: 1, clock: clock(19, 0) }, "call mom"));
    let read = en.read_request("tomorrow around noon to sign up for the course").unwrap();
    assert_eq!(read.when, When::At { day: 1, clock: clock(12, 0) });
    assert_eq!(en.read_request("to call mom"), None, "no time");
    assert_eq!(en.read_request("in ten minutes"), None, "nothing to remind of");
}

#[test]
fn a_when_said_with_its_word_after_the_length() {
    let text = json!({
        "language": "tr", "version": 1, "format": FORMAT, "status": "draft",
        "words": {"numbers": {"on": 10.0}, "units": {"minute": ["dakika"], "hour": ["saat"]}, "after_last": ["sonra"]}
    })
    .to_string();
    let words = &leaked(&text).words;
    let read = words.read_request("10 dakika sonra çaydanlığı kapat").unwrap();
    assert_eq!((read.when, read.text.as_str()), (When::After(600), "çaydanlığı kapat"));
    assert_eq!(words.when_first(&["on", "dakika", "sonra", "ışığı", "kapat"]), Some((When::After(600), 3)));
    let read = words.read_request("çaydanlığı kapat 1 saat sonra").unwrap();
    assert_eq!((read.when, read.text.as_str()), (When::After(3600), "çaydanlığı kapat"));
    assert_eq!(words.when_first(&["10", "dakika", "ışığı", "kapat"]), None, "no word after the length");
    let later = crate::skills::own::later_skill::intent_in(words, "10 dakika sonra ışığı kapat").unwrap();
    assert_eq!((param(&later, "after"), param(&later, "command")), (json!(600), json!("ışığı kapat")));
    // A language that says the word first reads as before.
    assert_eq!(en().words.when_first(&["ten", "minutes", "after"]), None);
}

#[test]
fn plural_categories_of_languages() {
    assert_eq!(
        [1, 2, 5, 11, 21, 22, 25, 111].map(|n| category("ru", n)),
        ["one", "few", "many", "many", "one", "few", "many", "many"]
    );
    assert_eq!([0, 1, 2].map(|n| category("en", n)), ["other", "one", "other"]);
    assert_eq!([1, 12, 22, 25].map(|n| category("pl", n)), ["one", "many", "few", "many"]);
    assert_eq!([0, 1, 2].map(|n| category("fr", n)), ["one", "one", "other"]);
    assert_eq!([0, 1, 2, 3, 11, 100].map(|n| category("ar", n)), ["zero", "one", "two", "few", "many", "other"]);
    assert_eq!(category("ja", 1), "other");
}

#[test]
fn durations_are_said_in_the_language_asked() {
    assert_eq!(say_duration("en", 90, false), "1 minute 30 seconds");
    assert_eq!(say_duration("en", 7200, true), "2 hours");
    assert_eq!(say_duration("en", 0, false), "0 seconds");
    assert_eq!(say_duration("ru", 61, true), "1 минуту 1 секунду");
    assert_eq!(say_duration("ru", 3900, false), "1 час 5 минут");
    assert_eq!(say_duration("de", 60, false), "1 minute", "a language without a pack: English");
    assert_eq!(count("ru", "units.hour", 22), "22 часа");
}

#[test]
fn a_reply_missing_everywhere_is_its_id() {
    assert_eq!(say("ru", "no.such.reply", &[]), "no.such.reply");
    assert_eq!(fill("Через {time}, {time}", &[("time", "5 минут")]), "Через 5 минут, 5 минут");
    assert!(list("en", "no.such.list").is_empty());
}

#[test]
fn an_offered_pack_that_breaks_is_refused() {
    let broken = Pack::read(&offered(json!({"time": ["(wie spät"]}), json!({})));
    assert!(broken.is_err());
    let slot = Pack::read(&offered(json!({"time": ["wie spät in {zone}"]}), json!({}))).unwrap_err();
    assert!(slot.contains("does not read"), "{slot}");
    let twice = Pack::read(&offered(json!({"time": ["wie spät ist es"], "date": ["wie spät ist es"]}), json!({})));
    assert!(twice.unwrap_err().contains("says both"));
    let not = json!({"language": "de", "version": 2, "format": FORMAT, "status": "draft",
        "commands": {"music": ["spiel {query}"]}, "not": {"music": {"zone": "x"}}});
    assert!(Pack::read(&not.to_string()).unwrap_err().contains("does not read"));
    let unknown = json!({"language": "de", "version": 2, "format": FORMAT, "status": "draft", "colour": 1});
    assert!(Pack::read(&unknown.to_string()).is_err(), "a field this build does not know");
}

#[test]
fn an_offered_pack_whose_example_another_command_takes_is_refused() {
    // «wie spät ist es jetzt» is said as the date's, but the time, before it, says it first.
    let commands =
        json!({"time": ["wie spät ist es( jetzt)?"], "date": ["wie spät ist es jetzt", "welcher tag ist heute"]});
    let pack = leaked(&offered(commands.clone(), json!({"date": ["Wie spät ist es jetzt?"]})));
    let error = pack.check().unwrap_err();
    assert!(error.contains("taken by time"), "{error}");
    let good =
        leaked(&offered(commands.clone(), json!({"time": ["Wie spät ist es?"], "date": ["Welcher Tag ist heute?"]})));
    assert_eq!(good.check(), Ok(()));
    let silent = leaked(&offered(json!({"time": ["wie spät ist es"]}), json!({"date": ["welcher tag ist heute"]})));
    assert!(silent.check().unwrap_err().contains("does not say"));

    // Through the foundation: refused, and the pack in use stays.
    let packs = Packs::new();
    packs.register(crate::locale::packs::Spec {
        kind: Kind::Commands,
        format: FORMAT,
        parse,
        check: Some(check),
        built_in: &[],
    });
    let refused =
        packs.offer(Kind::Commands, "de", &offered(commands.clone(), json!({"date": ["wie spät ist es jetzt"]})));
    assert!(matches!(refused, Err(Refusal::Check(_))), "{refused:?}");
    assert!(packs.current::<&'static Pack>(Kind::Commands, "de").is_none(), "nothing taken");
    let taken = packs.offer(Kind::Commands, "de", &offered(commands, json!({"time": ["wie spät ist es"]})));
    assert!(taken.is_ok(), "{taken:?}");
    let de = packs.current::<&'static Pack>(Kind::Commands, "de").expect("taken");
    assert_eq!(de.language, "de");
}

#[test]
fn an_id_this_build_does_not_know_is_skipped() {
    let text = offered(
        json!({"teleport": ["beam mich hoch"], "time": ["wie spät ist es"]}),
        json!({"teleport": ["beam mich hoch"]}),
    );
    let pack = leaked(&text);
    assert_eq!(pack.ids().into_iter().collect::<Vec<_>>(), ["time"]);
    assert_eq!(pack.check(), Ok(()), "the examples of a skipped id are skipped too");
    let (id, _) = said(pack, "Wie spät ist es?").unwrap();
    assert_eq!(id, "time");
}

#[test]
fn a_language_without_a_model_section_offers_the_tools() {
    let pack = leaked(&offered(json!({"time": ["wie spät ist es"]}), json!({})));
    assert!(pack.model.is_none());
    assert!(crate::skills::quick_commands::looks_like_command_in("xx-unknown", "mach das licht an"));
}

#[test]
fn the_weather_words_say_the_week_the_day_and_the_place() {
    let (ru, en) = (&ru().words, &en().words);
    assert!(ru.says_week("на неделю в москве") && en.says_week("for the week"));
    assert!(!ru.says_week("завтра"));
    assert_eq!(ru.day_in(&["погода", "на", "послезавтра"]), Some(2));
    assert_eq!(en.day_in(&["what", "about", "tomorrow"]), Some(1));
    assert_eq!(en.day_in(&["now"]), None);
    assert_eq!(ru.place_in("завтра в москве").as_deref(), Some("москве"));
    assert_eq!(ru.place_in("во владимире").as_deref(), Some("владимире"));
    assert_eq!(en.place_in("tomorrow in new york").as_deref(), Some("new york"));
    assert_eq!(en.place_in("tomorrow"), None);
}

#[test]
fn a_phrase_keeps_the_vowel_signs_of_its_letters() {
    // Devanagari's and Bengali's vowel signs and virama are marks: cleaning them away broke every word.
    assert_eq!(super::slots::plain("अलार्म रद्द करो!", &[]), "अलार्म रद्द करो");
    assert_eq!(super::slots::plain("অ্যালার্ম বন্ধ করো।", &[]), "অ্যালার্ম বন্ধ করো");
    assert_eq!(super::slots::plain("Bật đèn, nhé", &[]), "bật đèn nhé");
}
