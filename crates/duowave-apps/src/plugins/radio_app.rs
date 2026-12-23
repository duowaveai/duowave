//! Checks of the built-in app Radio (`packages/radio`) in the real engine: what «включи радио» begins with after a
//! station the speaker was silent on.
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use serde_json::{json, Map, Value};

use super::quickjs::QuickJs;
use super::runtime::{CallKind, HostApi, PluginCode, PluginRuntime};

/// A home without the network: the radio's own list, and what it keeps.
#[derive(Default)]
struct Home {
    kv: Mutex<Map<String, Value>>,
}

impl HostApi for Home {
    fn fetch(&self, _: Value) -> BoxFuture<'static, Result<Value, String>> {
        Box::pin(async { Err("no network".into()) })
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
    fn kv_keys(&self, prefix: &str) -> Result<Vec<String>, String> {
        Ok(self.kv.lock().unwrap().keys().filter(|key| key.starts_with(prefix)).cloned().collect())
    }
    fn say(&self, _: String, _: Option<String>) -> BoxFuture<'static, Result<bool, String>> {
        Box::pin(async { Ok(false) })
    }
    fn settings(&self) -> Map<String, Value> {
        Map::new()
    }
    fn log(&self, _: &str, _: &str) {}
    fn locale(&self) -> String {
        "ru".into()
    }
    fn call(&self, _: &str, input: Value) -> BoxFuture<'static, Result<Value, String>> {
        Box::pin(async move { Err(format!("nobody answers {input}")) })
    }
}

/// Owner, 23.12: the last station was dead, and every «включи радио» began with it again, 10 s of silence each time.
#[tokio::test]
async fn a_silent_last_station_is_not_begun_with_for_a_day() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/radio");
    let read = |file: &str| std::fs::read_to_string(folder.join(file)).unwrap();
    let manifest: Value = serde_json::from_str(&read("manifest.json")).unwrap();
    let code = PluginCode {
        id: "radio".into(),
        version: "1.0.0".into(),
        source: read("backend.js"),
        memory_mb: manifest["budget"]["memoryMb"].as_u64().unwrap(),
        ..PluginCode::default()
    };
    let home = Arc::new(Home::default());
    let app = QuickJs.start(code, home.clone()).await.unwrap();
    let request = json!({ "device": "kitchen" });
    let radio = || async {
        let answer = app.call("playStation", json!({ "request": request }), CallKind::Voice).await.unwrap();
        answer["play"].as_array().unwrap().iter().map(|one| one["id"].clone()).collect::<Vec<_>>()
    };
    let silent = |id: Value| {
        let payload = json!({ "item": { "id": id, "title": "x" }, "device": "kitchen", "retrying": false });
        app.call("onPlayer", json!({ "name": "player.silent", "payload": payload }), CallKind::Background)
    };

    // The last one the person asked for, and it plays.
    let last = radio().await[2].clone();
    let station = json!({ "id": last, "title": "Последняя", "url": "https://last.example/live" });
    home.kv_set("last", station).unwrap();
    assert_eq!(radio().await[0], last);

    // Silent: another plays in its place, and «включи радио» begins with that one; the silent one waits at the end.
    let instead = silent(last.clone()).await.unwrap()["play"][0]["id"].clone();
    assert_ne!(instead, last);
    let queue = radio().await;
    assert_eq!((&queue[0], queue.last()), (&instead, Some(&last)));
    // That one silent too: the next.
    silent(instead.clone()).await.unwrap();
    let third = radio().await[0].clone();
    assert!(third != last && third != instead);

    // A day later the last station is tried again: it was never replaced for good.
    for (key, kept) in home.kv.lock().unwrap().iter_mut().filter(|(key, _)| key.starts_with("broken:")) {
        assert!(kept["at"].is_i64(), "{key}");
        kept["at"] = json!(kept["at"].as_i64().unwrap() - 25 * 3_600_000);
    }
    assert_eq!(radio().await[0], last);
    app.stop();
}
