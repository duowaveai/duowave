use serde_json::{json, Value};

use super::items::{first_sentence, of_computer, plain_title, voice_title, Computer, Item, State};
use super::{Doer, Part};
use crate::settings::definitions::WaitingChoice;

const MAC: &str = "mac-1";

/// What the computer says, all of it told by its own words.
fn told(part: Part, models: &Value) -> Vec<Item> {
    of_computer(part, &computer(models))
}

fn computer(models: &Value) -> Computer<'_> {
    Computer { group: MAC, models, character: None, waits: None, up: true }
}

fn ids(items: &[Item]) -> Vec<&str> {
    items.iter().map(|item| item.id.as_str()).collect()
}

fn chosen(model: &str, voice: Option<&str>) -> WaitingChoice {
    WaitingChoice { model: model.into(), voice: voice.map(str::to_string), ..WaitingChoice::default() }
}

fn ears() -> Value {
    let local = |installed: bool, runs: bool, size: u64| json!({ "installed": installed, "runsHere": runs, "size": size, "languages": ["ru"] });
    json!({
        "asr": [
            { "id": "yandex", "title": "Яндекс", "active": false },
            { "id": "gigaam-v4", "title": "GigaAM v4 RNNT — точнее всех", "active": true, "recommended": true,
              "description": "Лучше всех слышит русский. Ставит знаки.", "local": local(true, true, 200_000_000) },
            { "id": "gigaam-v4-ctc", "title": "GigaAM v4 CTC", "active": false, "recommended": true,
              "local": local(true, true, 200_000_000) },
            { "id": "parakeet", "title": "Parakeet", "active": false, "pending": true, "local": local(false, true, 600_000_001) },
            { "id": "whisper", "title": "Whisper", "active": false, "local": local(false, true, 600_000_001) },
            { "id": "canary", "title": "Canary", "active": false, "local": local(false, false, 1) }
        ],
        "localAsr": { "phase": "downloading", "bytes": 300, "total": 1000 }
    })
}

#[test]
fn a_computer_hears_with_the_models_that_run_on_it() {
    let mut models = ears();
    let items = told(Part::Hearing, &models);
    let of = |id: &str| items.iter().find(|item| item.card == id).unwrap();
    assert_eq!(ids(&items), ["mac-1:gigaam-v4", "mac-1:gigaam-v4-ctc", "mac-1:parakeet", "mac-1:whisper"]);
    let first = of("gigaam-v4");
    assert_eq!((first.title.as_str(), first.about.as_deref()), ("GigaAM v4 RNNT", Some("Лучше всех слышит русский")));
    assert_eq!((first.works, first.advised, first.languages.as_slice()), (true, true, ["ru".to_string()].as_slice()));
    assert!(!of("gigaam-v4-ctc").advised, "one of them has the word");
    assert_eq!(of("gigaam-v4-ctc").state, State::Ready);
    assert_eq!(of("parakeet").state, State::Loading { percent: Some(30) });
    assert_eq!(of("whisper").state, State::Download { mb: Some(601) });

    // The file is here and the model is being read: how far that is nobody knows.
    models["localAsr"]["phase"] = json!("loading");
    assert_eq!(told(Part::Hearing, &models)[2].state, State::Loading { percent: None });
    // It works already with the one that was on its way, whatever its phase says.
    (models["asr"][3]["active"], models["asr"][3]["local"]["installed"]) = (json!(true), json!(false));
    assert_eq!(told(Part::Hearing, &models)[2].state, State::Ready);
    // It did not come down: its row says why, and that of no other.
    models["asr"][3]["active"] = json!(false);
    models["localAsr"] = json!({ "phase": "failed", "error": "Модель не скачалась: нет ответа вовремя" });
    let items = told(Part::Hearing, &models);
    assert_eq!(items[2].state, State::Download { mb: Some(601) });
    let why: Vec<_> = items.iter().map(|item| item.why.as_deref()).collect();
    assert_eq!(why, [None, None, Some("Модель не скачалась: нет ответа вовремя"), None]);
}

#[test]
fn what_was_chosen_for_a_sleeping_computer_waits_unless_it_was_refused() {
    let models = ears();
    let waits = chosen("whisper", None);
    let of = |waits: &WaitingChoice| {
        let items = of_computer(Part::Hearing, &Computer { waits: Some(waits), up: false, ..computer(&models) });
        let whisper = items.into_iter().find(|item| item.card == "whisper").unwrap();
        (whisper.state, whisper.why)
    };
    assert_eq!(of(&waits), (State::Waits, None));
    let why = Some("Мало памяти.".to_string());
    assert_eq!(of(&WaitingChoice { why: why.clone(), ..waits }), (State::Download { mb: Some(601) }, why));
}

fn mouths() -> Value {
    json!({
        "tts": [
            { "id": "yandex", "engine": "yandex", "title": "Алиса", "voices": [{ "id": "yandex", "name": "Алиса" }] },
            { "id": "silero", "engine": "silero", "title": "Silero v5 — пять голосов", "description": "Быстрая. Своя.",
              "installed": true, "active": true, "recommended": true, "locale": "ru_RU", "voices": [
                { "id": "silero/xenia", "name": "Ксения", "sex": "female" }, { "id": "silero/eugene", "name": "Евгений", "sex": "male" }
            ] },
            { "id": "qwen", "engine": "qwen", "title": "Qwen3 TTS", "installed": false, "needs": { "downloadMb": 2400 },
              "voices": [{ "id": "qwen/calm", "name": "Спокойный женский", "language": "ru" }, { "id": "qwen/warm", "name": "Тёплый" }] },
            { "id": "piper-en_US-amy-low", "engine": "piper", "title": "Amy · en", "description": "Среднее качество · en_US",
              "locale": "en_US", "installed": true, "voices": [{ "id": "piper-en_US-amy-low", "name": "Amy" }] },
            { "id": "own:v1", "engine": "own", "title": "Мой голос", "group": "own", "installed": true,
              "own": { "samples": 2, "engineTitle": "OmniVoice" }, "voices": [{ "id": "own:v1", "name": "Мой голос" }] },
            { "id": "own:v2", "engine": "own", "title": "Без записи", "group": "own", "installed": true,
              "own": { "samples": 0 }, "voices": [{ "id": "own:v2", "name": "Без записи" }] },
            { "id": "own:c-p-arthur-1", "engine": "own", "title": "Артур", "group": "character", "installed": true,
              "own": { "samples": 1 }, "voices": [{ "id": "own:c-p-arthur-1", "name": "Артур" }] },
            { "id": "heavy", "engine": "heavy", "title": "Heavy", "state": "unsupported", "voices": [{ "id": "heavy", "name": "H" }] }
        ],
        "ttsActive": { "modelId": "silero", "voiceId": "silero/xenia" }
    })
}

#[test]
fn a_computer_speaks_with_its_voices_and_each_says_what_a_person_would() {
    let mut models = mouths();
    let items = told(Part::Voice, &models);
    let of = |id: &str| items.iter().find(|item| item.voice.as_deref() == Some(id)).unwrap();
    let rows = ["silero/xenia", "silero/eugene", "qwen/calm", "qwen/warm", "piper-en_US-amy-low", "own:v1", "own:v2"];
    assert_eq!(ids(&items), rows.map(|id| format!("mac-1:{id}")), "nobody's character's voice, none it cannot do");

    let xenia = of("silero/xenia");
    assert_eq!((xenia.title.as_str(), xenia.model.as_deref(), &xenia.about), ("Ксения", Some("Silero v5"), &None));
    assert_eq!((xenia.works, xenia.languages.as_slice(), xenia.listen), (true, ["ru".to_string()].as_slice(), true));
    assert!(!of("silero/eugene").works, "another voice of the same model");
    assert_eq!(json!(xenia)["sex"], "female");

    let calm = of("qwen/calm");
    assert_eq!((calm.title.as_str(), &calm.model), ("Qwen3 TTS, спокойный женский", &None));
    assert_eq!((&calm.state, calm.listen), (&State::Download { mb: Some(2400) }, false));

    let amy = of("piper-en_US-amy-low");
    assert_eq!((amy.title.as_str(), amy.model.as_deref()), ("Amy", Some("Piper")));
    assert_eq!(
        (amy.about.as_deref(), amy.languages.as_slice()),
        (Some("Среднее качество"), ["en".to_string()].as_slice())
    );

    let mine = of("own:v1");
    assert_eq!((mine.own, mine.model.as_deref(), mine.listen), (Some("own"), Some("OmniVoice"), true));
    assert!(!of("own:v2").listen, "it has nothing to be heard by");

    // The character who answers now shows the voice it came with, and no other does.
    let who = |package: &'static str| Computer { character: Some(package), ..computer(&models) };
    assert!(ids(&of_computer(Part::Voice, &who("p-arthur"))).contains(&"mac-1:own:c-p-arthur-1"));
    assert_eq!(of_computer(Part::Voice, &who("p-other")).len(), items.len());

    // Off the line nothing of it can be heard.
    assert!(of_computer(Part::Voice, &Computer { up: false, ..computer(&models) }).iter().all(|item| !item.listen));

    // On its way: that voice of the model alone. One that waits for the person's word is not.
    models["ttsPending"] = json!({ "modelId": "qwen", "voiceId": "qwen/warm", "progress": 40, "state": "waiting" });
    let state = |models: &Value, at: usize| told(Part::Voice, models)[at].state.clone();
    assert_eq!(state(&models, 3), State::Loading { percent: Some(40) });
    assert_eq!(state(&models, 2), State::Download { mb: Some(2400) });
    models["ttsPending"]["state"] = json!("tight");
    assert_eq!(state(&models, 3), State::Download { mb: Some(2400) });
    // What stopped it stands at that voice alone: the memory in the computer's words, a failure with its cause.
    let why = |models: &Value| told(Part::Voice, models).into_iter().map(|item| item.why).collect::<Vec<_>>();
    assert!(why(&models).iter().all(Option::is_none), "nothing was said");
    models["ttsPending"]["reason"] = json!("ОЗУ впритык.");
    assert_eq!(why(&models)[2..4], [None, Some("ОЗУ впритык.".to_string())]);
    models["ttsPending"] = json!({ "modelId": "qwen", "state": "failed", "reason": "связь оборвалась" });
    let both = Some("Голос не установился: связь оборвалась".to_string());
    assert_eq!(why(&models)[1..5], [None, both.clone(), both, None], "of a model with no voice named, all of its own");
}

#[test]
fn the_chosen_voice_tells_that_its_server_starts_or_did_not_come_up() {
    let mut models = mouths();
    let rows = |models: &Value| {
        let items = told(Part::Voice, models);
        assert_eq!(items[1].state, State::Ready, "another voice of the model is only one to choose");
        assert!(items[1..].iter().all(|item| item.why.is_none()));
        (items[0].state.clone(), items[0].why.clone())
    };
    models["ttsManaged"] = json!({ "phase": "installing", "percent": 45 });
    assert_eq!(rows(&models), (State::Loading { percent: Some(45) }, None));
    models["ttsManaged"] = json!({ "phase": "starting", "percent": 100, "error": "умер" });
    assert_eq!(rows(&models), (State::Loading { percent: None }, None), "it tries again");
    models["ttsManaged"]["phase"] = json!("failed");
    assert_eq!(rows(&models), (State::Ready, Some("умер".into())));
    models["restarting"] = json!("tts");
    assert_eq!(rows(&models), (State::Loading { percent: None }, None));
    // Up, and it has the voice: nothing to tell.
    models["restarting"] = Value::Null;
    (models["ttsManaged"], models["ttsUp"]) = (json!({ "phase": "ready", "percent": 100 }), json!(true));
    models["tts"][1]["loaded"] = json!(true);
    assert_eq!(rows(&models), (State::Ready, None));
}

#[test]
fn a_voice_that_waits_for_its_computer_is_the_one_that_was_chosen() {
    let models = mouths();
    let waits = chosen("silero", Some("silero/eugene"));
    let items = of_computer(Part::Voice, &Computer { waits: Some(&waits), up: false, ..computer(&models) });
    assert_eq!((&items[0].state, &items[1].state), (&State::Ready, &State::Waits));
}

#[test]
fn a_title_is_the_name_alone() {
    assert_eq!(plain_title("Silero v5 — пять голосов"), "Silero v5");
    assert_eq!(first_sentence("Слышит v3.5 лучше всех. И ещё."), "Слышит v3.5 лучше всех");
    assert_eq!(first_sentence("यह तेज़ है। और भी।"), "यह तेज़ है");
    assert_eq!(first_sentence("без точки"), "без точки");
    assert_eq!(voice_title("silero-ru/xenia", "Silero", Some("Ксения")), ("Ксения".into(), Some("Silero".into())));
    assert_eq!(voice_title("qwen/a", "Qwen", Some("Ясный")), ("Qwen, ясный".into(), None));
    assert_eq!(voice_title("piper-amy", "Amy", None), ("Amy".into(), None));
}

/// Only the one who does it was named: what it worked with goes on, and nothing is downloaded that need not be.
#[test]
fn whoever_was_only_named_works_with_what_it_has() {
    let item = |id: &str, state: State| Item { id: id.into(), state, ..Item::default() };
    let far = || State::Download { mb: None };
    let first = |items: Vec<Item>| Doer { items, ..Doer::default() }.first().map(|item| item.id.clone());
    let advised = |item: Item| Item { advised: true, ..item };
    let list = || vec![item("far", far()), item("here", State::Ready), advised(item("best", State::Ready))];
    assert_eq!(first(list()).as_deref(), Some("best"));
    let with = |more: Item| first(list().into_iter().chain([more]).collect());
    assert_eq!(with(Item { usual: true, ..item("usual", State::Ready) }).as_deref(), Some("usual"));
    assert_eq!(with(Item { works: true, ..item("works", State::Waits) }).as_deref(), Some("works"));
    assert_eq!(first(vec![item("far", far()), advised(item("good", far()))]).as_deref(), Some("good"));
    assert_eq!(first(Vec::new()), None);
}
