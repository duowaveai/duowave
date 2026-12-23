//! Checks of the built-in app News (`packages/news`) in the real engine, over feeds that answer when the test says: a
//! voice call has 2 s, and a feed often takes most of it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use serde_json::{json, Map, Value};

use super::quickjs::QuickJs;
use super::runtime::{CallKind, HostApi, PluginCode, PluginInstance, PluginRuntime};

const NONE: &str = "Новости сейчас не получить.";
const KEPT: &str = "Новостные сайты сейчас не отвечают, это последнее, что загрузилось.";

struct Feeds {
    /// How long each feed takes; `*` — the ones not named.
    takes: Mutex<HashMap<String, u64>>,
    /// The feeds the person chose.
    chosen: Vec<&'static str>,
    /// The home's language.
    language: Mutex<&'static str>,
    body: String,
    kv: Mutex<Map<String, Value>>,
    asked: Mutex<Vec<String>>,
    tasks: Mutex<Vec<Value>>,
}

impl Feeds {
    fn new(takes: &[(&str, u64)], chosen: &[&'static str], body: String) -> Arc<Feeds> {
        Arc::new(Feeds {
            takes: Mutex::new(takes.iter().map(|(url, ms)| (url.to_string(), *ms)).collect()),
            chosen: chosen.to_vec(),
            language: Mutex::new("ru"),
            body,
            kv: Mutex::default(),
            asked: Mutex::default(),
            tasks: Mutex::default(),
        })
    }
}

impl HostApi for Feeds {
    fn fetch(&self, request: Value) -> BoxFuture<'static, Result<Value, String>> {
        let url = request["url"].as_str().unwrap().to_string();
        self.asked.lock().unwrap().push(url.clone());
        let takes = self.takes.lock().unwrap();
        let (takes, limit) = (*takes.get(&url).unwrap_or(&takes["*"]), request["timeoutMs"].as_u64().unwrap());
        let body = self.body.clone();
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(takes.min(limit))).await;
            if takes > limit {
                return Err(format!("no answer within {limit} ms"));
            }
            Ok(json!({ "status": 200, "url": url, "headers": {}, "body": body }))
        })
    }
    fn kv_get(&self, key: &str) -> Result<Option<Value>, String> {
        Ok(self.kv.lock().unwrap().get(key).cloned())
    }
    fn kv_set(&self, key: &str, value: Value) -> Result<(), String> {
        self.kv.lock().unwrap().insert(key.into(), value);
        Ok(())
    }
    fn kv_delete(&self, key: &str) -> Result<(), String> {
        self.kv.lock().unwrap().remove(key);
        Ok(())
    }
    fn kv_keys(&self, _: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
    fn say(&self, _: String, _: Option<String>) -> BoxFuture<'static, Result<bool, String>> {
        Box::pin(async { Ok(false) })
    }
    fn settings(&self) -> Map<String, Value> {
        Map::new()
    }
    fn log(&self, _: &str, _: &str) {}
    fn locale(&self) -> String {
        self.language.lock().unwrap().to_string()
    }
    fn call(&self, _: &str, input: Value) -> BoxFuture<'static, Result<Value, String>> {
        let answer = match (input["to"].as_str().unwrap(), input["handle"].as_str().unwrap()) {
            ("system/home", "news-feeds") => {
                Ok(self.chosen.iter().map(|url| json!({ "url": url, "topic": null })).collect())
            }
            ("system/schedule", "set") => {
                self.tasks.lock().unwrap().push(input["input"].clone());
                Ok(Value::Null)
            }
            other => Err(format!("{other:?}")),
        };
        Box::pin(async move { answer })
    }
}

fn rss(titles: &[&str]) -> String {
    let items: String = titles.iter().map(|title| format!("<item><title>{title}</title></item>")).collect();
    format!("<rss><channel><title>Лента</title>{items}</channel></rss>")
}

/// The app as the gateway starts it: its own code in its own budget.
async fn news(host: Arc<Feeds>) -> Arc<dyn PluginInstance> {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/news");
    let read = |file: &str| std::fs::read_to_string(folder.join(file)).unwrap();
    let manifest: Value = serde_json::from_str(&read("manifest.json")).unwrap();
    let code = PluginCode {
        id: "news".into(),
        version: "1.0.0".into(),
        source: read("backend.js"),
        memory_mb: manifest["budget"]["memoryMb"].as_u64().unwrap(),
        ..PluginCode::default()
    };
    QuickJs.start(code, host).await.unwrap()
}

#[tokio::test]
async fn slow_feeds_do_not_cost_the_answer_and_the_next_question_finds_them_loaded() {
    let host = Feeds::new(&[("*", 1_900)], &[], rss(&["Открыли мост", "Завтра концерт"]));
    let app = news(host.clone()).await;
    let ask = || app.call("headlines", json!({}), CallKind::Voice);

    // No feed is in time: said so within the call, not the call's own «не уложился».
    let began = Instant::now();
    assert_eq!(ask().await, Ok(json!(NONE)));
    assert!(began.elapsed() < Duration::from_millis(1_900), "{:?}", began.elapsed());
    assert_eq!(host.asked.lock().unwrap().len(), 4, "several at once");

    // The task it set loads them without hurry.
    let task = host.tasks.lock().unwrap().pop().expect("a task");
    assert_eq!((&task["handler"], &task["after"]), (&json!("refill"), &json!(60)));
    let run = json!({ "schedule": {}, "data": task["data"] });
    assert_eq!(app.call("refill", run, CallKind::Background).await, Ok(Value::Null));

    // Still slow: the loaded ones. No new task: they are young.
    assert_eq!(ask().await.unwrap(), "Главное: 1) Открыли мост 2) Завтра концерт");
    assert!(host.tasks.lock().unwrap().is_empty());

    // Four hours old, the schedule could not load them either: read with a word about it, and loaded again.
    let older = |hours: i64| {
        for kept in host.kv.lock().unwrap().values_mut() {
            kept["at"] = json!(kept["at"].as_i64().unwrap() - hours * 3_600_000);
        }
    };
    older(4);
    assert_eq!(ask().await.unwrap(), format!("Главное: 1) Открыли мост 2) Завтра концерт. {KEPT}"));
    assert_eq!(host.tasks.lock().unwrap().drain(..).count(), 1);

    // The feeds answer again: fresh, without the note.
    host.takes.lock().unwrap().insert("*".into(), 10);
    assert_eq!(ask().await.unwrap(), "Главное: 1) Открыли мост 2) Завтра концерт");

    // A day old: not news any more.
    host.takes.lock().unwrap().insert("*".into(), 1_900);
    older(25);
    assert_eq!(ask().await, Ok(json!(NONE)));
    app.stop();
}

#[tokio::test]
async fn one_quick_feed_among_slow_ones_is_read() {
    const CHOSEN: [&str; 4] = ["https://a.example/", "https://b.example/", "https://c.example/", "https://d.example/"];
    let host = Feeds::new(&[("*", 5_000), (CHOSEN[2], 30)], &CHOSEN, rss(&["Первая"]));
    let app = news(host.clone()).await;
    assert_eq!(app.call("headlines", json!({}), CallKind::Voice).await, Ok(json!("Главное: 1) Первая")));
    assert!(host.tasks.lock().unwrap().is_empty());

    // Nothing at all from the feeds the person chose: the words go on to the built-in news, which reads them longer;
    // the tool, which has nobody behind it, says it failed.
    host.takes.lock().unwrap().insert(CHOSEN[2].into(), 5_000);
    host.kv.lock().unwrap().clear();
    assert_eq!(app.call("headlines", json!({}), CallKind::Voice).await, Ok(Value::Null));
    let tool = app.call("newsHeadlines", json!({ "limit": 2 }), CallKind::Tool).await.unwrap();
    assert_eq!((&tool["ok"], &tool["text"]), (&json!(false), &json!(NONE)));
    app.stop();
}

/// The schedule's run, before anyone asks: one feed that answers is enough, and only a feed an answer would take.
#[tokio::test]
async fn headlines_are_loaded_ahead_in_the_homes_language_only() {
    let host = Feeds::new(&[("*", 1_600)], &[], rss(&["Eine Brücke"]));
    let app = news(host.clone()).await;
    let ahead = || app.call("refresh", json!({ "schedule": {} }), CallKind::Background);
    let asked = || std::mem::take(&mut *host.asked.lock().unwrap());
    let kept = |key: &str| host.kv.lock().unwrap().get(key).map(|kept| kept["url"].as_str().unwrap().to_string());

    *host.language.lock().unwrap() = "de";
    assert_eq!(ahead().await, Ok(Value::Null));
    let german = asked();
    assert_eq!(german.len(), 1, "one that answers is enough: {german:?}");
    let sites = ["tagesschau.de", "dw.com", "spiegel.de", "zeit.de", "deutschlandfunk.de", "sueddeutsche.de"];
    assert!(sites.iter().any(|site| german[0].contains(site)), "{german:?}");
    assert_eq!(kept("last:main"), Some(german[0].clone()));

    // The first question finds them, though no feed is in time for the voice.
    let said = app.call("headlines", json!({}), CallKind::Voice).await.unwrap();
    assert!(said.as_str().unwrap().ends_with("1) Eine Brücke"), "{said}");
    assert!(host.tasks.lock().unwrap().is_empty());
    asked();

    // The home speaks another language: the German ones are not read, the next run brings that language's.
    *host.language.lock().unwrap() = "tr";
    let said = app.call("headlines", json!({ "topic": "spor" }), CallKind::Voice).await.unwrap();
    assert!(!said.as_str().unwrap().contains("Brücke"), "{said}");
    asked();
    assert_eq!(ahead().await, Ok(Value::Null));
    let turkish = asked();
    assert_eq!(turkish.len(), 2, "the main ones and the topic asked about: {turkish:?}");
    let sites = ["trthaber", "turkce", "hurriyet", "cumhuriyet", "sozcu", "haberturk"];
    assert!(turkish.iter().all(|url| sites.iter().any(|site| url.contains(site))), "{turkish:?}");
    assert!(kept("last:main").zip(kept("last:sport")).is_some_and(|(main, sport)| main != german[0] && main != sport));
    app.stop();
}

/// With feeds of the person's own nothing else is asked, whatever the home's language; a dead one gives way to the next.
#[tokio::test]
async fn only_the_chosen_feeds_are_loaded_ahead() {
    const CHOSEN: [&str; 2] = ["https://dead.example/", "https://mine.example/"];
    let host = Feeds::new(&[("*", 10), (CHOSEN[0], 60_000)], &CHOSEN, rss(&["Моя"]));
    let app = news(host.clone()).await;
    for _ in 0..2 {
        assert_eq!(app.call("refresh", json!({}), CallKind::Background).await, Ok(Value::Null));
    }
    let asked = host.asked.lock().unwrap().clone();
    assert!(asked.iter().all(|url| CHOSEN.contains(&url.as_str())), "{asked:?}");
    assert_eq!(host.kv.lock().unwrap()["last:main"]["url"], json!(CHOSEN[1]));
    app.stop();
}

/// The biggest feeds of the catalogs are some 230 KB: four of them at once fit the app's memory.
#[tokio::test]
async fn four_big_feeds_at_once_fit_the_apps_memory() {
    let filler = "Подробности — «здесь». ".repeat(6);
    let item = |n| format!("<item><title>Новость {n}</title><description>{filler}</description></item>");
    let body =
        format!("<rss><channel>{}</channel></rss>", (0..230 * 1024 / item(100).len()).map(item).collect::<String>());
    assert!(body.len() > 220 * 1024, "{}", body.len());
    let host = Feeds::new(&[("*", 20)], &[], body);
    let app = news(host).await;
    let five = "Главное: 1) Новость 0 2) Новость 1 3) Новость 2 4) Новость 3 5) Новость 4";
    for _ in 0..5 {
        assert_eq!(app.call("headlines", json!({}), CallKind::Voice).await, Ok(json!(five)));
    }
    app.stop();
}
