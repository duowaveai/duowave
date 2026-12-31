//! Plugins end to end (docs/plans/plugins.md, stages 2, 4 and 5): «Радио» is built into the gateway (packages/radio,
//! packages/bundled.json) and laid out into its DATA_DIR at the start, on; a station of the test harness saying «включи
//! радио джаз» — the plugin's phrase, its function, our player's audio_play. No station, no network: the station is
//! the harness's, and the plugin finds the station in its own list.

mod fakes;
mod support;

use std::path::Path;

use duowave::core::events::GatewayEvent;
use fakes::gateway_yandex::GatewayYandex;
use fakes::{at, StationClient};
use reqwest::StatusCode;
use serde_json::{json, Value};
use support::{bearer, message, send, status, until, Gateway};

const STATION_HEADERS: &[(&str, &str)] = &[("user-agent", "WebSocket++/0.8.2"), ("x-uprx-oauth-token", "y0_test")];

/// The built-in «Радио»'s id: random, like every package's (packages/bundled.json; its folder is packages/radio).
const RADIO: &str = "p-a2fd1d7eb8a4";

/// The built-in «Радио»'s version: the repository's manifest.
fn radio_version() -> String {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages/radio/manifest.json");
    let manifest: Value = serde_json::from_str(&std::fs::read_to_string(manifest).unwrap()).unwrap();
    manifest["version"].as_str().unwrap().to_string()
}

struct Env {
    gateway: Gateway,
    admin: String,
    _yandex: GatewayYandex,
    _alone: tokio::sync::MutexGuard<'static, ()>,
}

/// The household's language is the program's own, one for the process (crates/duowave-base/src/locale/text.rs): two homes
/// at once in this file would speak each other's.
static ONE_HOME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn env(extra: &[(&str, &str)]) -> Env {
    let alone = ONE_HOME.lock().await;
    let yandex = GatewayYandex::start().await;
    let yandex_url = yandex.url();
    let mut vars: Vec<(&str, &str)> = vec![
        ("UNIPROXY_MODE", "gateway"),
        ("YANDEX_UNIPROXY_URL", &yandex_url),
        ("STATION_PAIRING", "open"),
        ("DEBUG_API_ENABLED", "true"),
        ("RECORDER_ENABLED", "true"),
        ("PLUGINS_BUNDLED", "true"),
    ];
    vars.extend_from_slice(extra);
    let gateway = Gateway::start(&vars).await;
    let setup = message(
        gateway.post("/api/v1/auth/setup").json(&json!({"password": "plugins-admin-password"})),
        StatusCode::CREATED,
    );
    let admin = setup.await["token"].as_str().unwrap().to_string();
    // A Russian home: with no language set the apps speak English and take their English defaults.
    let (name, value) = bearer(&admin);
    let russian = gateway.put("/api/v1/language").header(name, value).json(&json!({"language": "ru"}));
    message(russian, StatusCode::OK).await;
    Env { gateway, admin, _yandex: yandex, _alone: alone }
}

impl Env {
    async fn get(&self, path: &str) -> Value {
        let (name, value) = bearer(&self.admin);
        message(self.gateway.get(path).header(name, value), StatusCode::OK).await
    }

    async fn post(&self, path: &str, token: &str) -> (StatusCode, Value) {
        let (name, value) = bearer(token);
        send(self.gateway.post(path).header(name, value).json(&json!({}))).await
    }

    async fn station(&self, sync_id: &str) -> StationClient {
        let url = format!("ws://127.0.0.1:{}/uni.ws", self.gateway.port);
        let station = StationClient::connect(&url, STATION_HEADERS).await.expect("the station connects");
        station.synchronize(sync_id).await;
        station
    }

    /// The route the journal noted for a text.
    async fn route(&self, text: &str) -> Value {
        for _ in 0..40 {
            for session in self.get("/debug/sessions").await.as_array().unwrap() {
                let path = format!("/debug/sessions/{}/events?limit=500", session["id"].as_str().unwrap());
                let events = self.get(&path).await;
                if let Some(route) =
                    events.as_array().unwrap().iter().find(|e| e["kind"] == "route" && e["data"]["text"] == text)
                {
                    return route["data"].clone();
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("no route for {text}");
    }
}

fn response_to(request_id: &str) -> impl Fn(&Value) -> bool + '_ {
    move |m| at(m, "event.aliceResponse.header.requestId") == request_id
}

/// A protobuf Struct as the station's codec shows it (`fields`, `stringValue`, …) as plain JSON.
fn plain(value: &Value) -> Value {
    if let Some(fields) = value.get("fields").and_then(Value::as_object) {
        return Value::Object(fields.iter().map(|(key, field)| (key.clone(), plain(field))).collect());
    }
    for kind in ["stringValue", "boolValue", "numberValue"] {
        if let Some(found) = value.get(kind) {
            return found.clone();
        }
    }
    if let Some(inner) = value.get("structValue") {
        return plain(inner);
    }
    if let Some(items) = value.pointer("/listValue/values").and_then(Value::as_array) {
        return Value::Array(items.iter().map(plain).collect());
    }
    value.clone()
}

fn directives(message: &Value) -> Vec<Value> {
    at(message, "event.aliceResponse.response.directives").as_array().cloned().unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn plays_the_pilots_radio_when_the_station_says_vklyuchi_radio_and_leaves_stop_to_the_built_in_player() {
    let env = env(&[]).await;
    let version = radio_version();
    // Built in: laid out at the start and on; never removed. Its daily schedule runs once on install (it fetches the
    // popular list of a home whose language has no own list), so its code may already be loaded.
    let listed = env.get("/api/v1/packages").await;
    assert_eq!(listed["safeMode"], false);
    let radio = listed["packages"].as_array().unwrap().iter().find(|p| p["id"] == RADIO).expect("radio is built in");
    assert_eq!((&radio["enabled"], &radio["origin"]), (&json!(true), &json!("bundled")));
    assert!(["ready", "loaded"].contains(&radio["state"].as_str().unwrap_or_default()), "{radio}");
    assert_eq!(
        (&radio["removable"], &radio["canDisable"], &radio["version"]),
        (&json!(false), &json!(true), &json!(version))
    );
    // Host API 2: where it goes on the internet, and the schedule that fetches the popular list of the home's
    // language; what it gives is in `contributes`.
    assert_eq!(radio["permissions"], json!(["net:*.api.radio-browser.info", "call:system/schedule"]));
    assert_eq!(radio["budget"], json!({"memoryMb": 4, "storageMb": 1, "filesMb": 64, "tasks": 1}));
    // Its desk widget is a card the panel draws; its window (default station, switches, order) is its own panel code.
    assert_eq!(radio["panelModule"], json!(format!("/panel-plugins/{RADIO}/{version}/panel.js")), "{radio}");
    let parts = env.get("/api/v1/packages/panel").await;
    let part =
        parts["parts"].as_array().unwrap().iter().find(|part| part["id"] == RADIO).cloned().expect("radio's card");
    // One path: panel code of any app runs only in its window, so a part no longer says «frame».
    assert!(part.get("frame").is_none(), "{part}");
    assert_eq!(part["cards"][0]["function"], json!("radioCard"));
    let (code, refused) = send(
        env.gateway.delete(&format!("/api/v1/packages/{RADIO}")).header(bearer(&env.admin).0, bearer(&env.admin).1),
    )
    .await;
    assert_eq!(code, StatusCode::CONFLICT, "a built-in is not removed: {refused}");

    let station = env.station("sync-radio").await;
    station.text_input("text-radio", "req-radio", json!({ "type": "text_input", "text": "Включи радио джаз" }));
    let response = station.wait_for(response_to("req-radio"), 8000).await;
    let play = directives(&response).into_iter().find(|d| d["name"] == "audio_play").expect("audio_play");
    let payload = plain(&play["payload"]);
    assert_eq!(payload["stream"]["url"], "https://main.hostingradio.ru/jazz-128.mp3");
    assert_eq!(payload["stream"]["type"], "FmRadio");
    assert_eq!(payload["stream"]["id"], format!("{RADIO}/jazz"));
    assert_eq!(payload["callbacks"]["on_started"]["name"], "vgw_media_on_started", "our player's callbacks");
    let route = env.route("Включи радио джаз").await;
    assert_eq!(
        (&route["capability"], &route["executor"], &route["source"], &route["detail"]),
        (&json!("radio"), &json!("own"), &json!("quick"), &json!(format!("plugin:{RADIO}")))
    );

    // «Стоп» stays the built-in player's rule, whatever plays.
    station.text_input("text-stop", "req-stop", json!({ "type": "text_input", "text": "Стоп" }));
    station.wait_for(response_to("req-stop"), 8000).await;
    let stop = env.route("Стоп").await;
    assert_eq!((&stop["capability"], &stop["detail"]), (&json!("playback"), &json!("stop")));

    let view = env.get(&format!("/api/v1/packages/{RADIO}")).await;
    assert_eq!((&view["errors"], &view["loaded"]), (&json!(0), &json!(true)));
    assert!(view["calls"].as_u64().unwrap() >= 1, "{view}");
    assert!(view["memory"]["used"].as_u64().unwrap() > 0, "{view}");
    // One phrase reached the plugin, «включи радио джаз»; «стоп» did not. (The events it follows — a station that
    // connected — are its calls too, in the background.)
    let journal = env.gateway.app.plugins.journal(RADIO);
    // The journal speaks the process's language, which another test here may switch to English.
    let phrase = |line: &str| line.contains("(фраза)") || line.contains("(phrase)");
    let phrases = journal.iter().filter(|line| line.level == "call" && phrase(&line.message)).count();
    assert_eq!(phrases, 1, "{journal:?}");
    station.close();

    // A file of the package's assets/ is our /media's, only inside that folder and only while the plugin is on.
    let assets = env.gateway.dir.path().join(format!("packages/{RADIO}/{version}/assets"));
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("jingle.mp3"), b"ID3 jingle").unwrap();
    let media = |path: &str| env.gateway.get(path);
    let jingle = media(&format!("/media/packages/{RADIO}/jingle.mp3")).send().await.unwrap();
    assert_eq!(jingle.status(), StatusCode::OK);
    assert_eq!(&jingle.bytes().await.unwrap()[..], b"ID3 jingle");
    assert_eq!(status(media(&format!("/media/packages/{RADIO}/..%2Fmanifest.json"))).await, StatusCode::NOT_FOUND);
    assert_eq!(status(media(&format!("/media/packages/{RADIO}/backend.js"))).await, StatusCode::NOT_FOUND);
    assert_eq!(env.post(&format!("/api/v1/packages/{RADIO}/disable"), &env.admin).await.0, StatusCode::OK);
    assert_eq!(status(media(&format!("/media/packages/{RADIO}/jingle.mp3"))).await, StatusCode::NOT_FOUND);
}

/// An app people call by its name, with the music's route given to Yandex.
const TAPES: &str = "p-0000000000e6";

fn install_tapes(data: &Path) {
    let dir = data.join("packages").join(TAPES).join("1.0.0");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({
        "schema": 1, "id": TAPES, "version": "1.0.0", "title": "Кассетник", "names": ["кассетник"], "api": "^2",
        "runs": ["pc"], "permissions": [],
        "contributes": {
            "intents": [
                { "phrases": ["включи {query} на кассетнике"], "handler": "play", "capability": "music" },
                { "phrases": ["добавь в очередь {query}"], "handler": "add", "capability": "music" }
            ],
            "events": [{ "name": "player.started", "handler": "started" }]
        }
    });
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    let code = r#"
        const song = (id) => ({ id, title: id, url: `https://tapes.example/${id}.mp3`, type: "Track" });
        export const play = ({ query }) => ({ say: `Включаю ${query}.`, play: [song("one"), song("two")] });
        export const add = () => ({ pass: true, say: "Кассета не играет." });
        export const started = ({ payload }) => (payload.item.id === "one" ? { next: [song("mix")] } : null);
    "#;
    std::fs::write(dir.join("backend.js"), code).unwrap();
}

async fn env_of(extra: &[(&str, &str)]) -> Env {
    let env = env(extra).await;
    install_tapes(env.gateway.dir.path());
    let (code, answer) = env.post(&format!("/api/v1/packages/{TAPES}/enable"), &env.admin).await;
    assert_eq!(code, StatusCode::OK, "{answer}");
    env
}

/// «Для музыки — Яндекс»: a phrase that names the app is the app's all the same, the rest stays Yandex's, and with «свой
/// + Яндекс» Yandex gets what the app let go. What the app found after the answer goes after the song that plays.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_phrase_that_names_an_app_is_its_own_whatever_the_route_and_what_it_lets_go_is_yandexs() {
    let say = |station: &StationClient, id: &str, text: &str| {
        station.text_input(&format!("text-{id}"), id, json!({ "type": "text_input", "text": text }));
    };
    let env = env_of(&[("ROUTES", "music=yandex")]).await;
    let station = env.station("sync-tapes").await;
    say(&station, "req-named", "Включи джаз на кассетнике");
    let response = station.wait_for(response_to("req-named"), 8000).await;
    let play = directives(&response).into_iter().find(|d| d["name"] == "audio_play").expect("the app plays");
    let payload = plain(&play["payload"]);
    assert_eq!(payload["stream"]["url"], "https://tapes.example/one.mp3");
    // It plays: the app has found what goes after it, in place of what it answered with.
    let started = play.pointer("/payload/fields/callbacks/structValue/fields/on_started/structValue/fields").unwrap();
    let event = json!({
        "type": "server_action", "name": started["name"]["stringValue"], "payload": started["payload"]["structValue"],
    });
    station.text_input("started-1", "req-started", event);
    let device = env.get("/debug/sessions").await[0]["deviceTag"].as_str().expect("the station's tag").to_string();
    let queue = || -> Vec<String> {
        let playing = env.gateway.app.skills.player.current(&device);
        playing.into_iter().flat_map(|(_, state)| state.queue).map(|item| item.title).collect()
    };
    assert!(until(5000, || queue() == ["one", "mix"]).await, "{:?}", queue());
    // Not named: Yandex's, as the route says.
    say(&station, "req-queue", "Добавь в очередь кино");
    let queued = env.route("Добавь в очередь кино").await;
    assert_eq!((&queued["capability"], &queued["executor"]), (&json!("music"), &json!("yandex")), "{queued}");
    station.close();
    drop(env);

    // «Свой + Яндекс»: the app is asked first, has nothing, and Yandex gets the phrase.
    let env = env_of(&[("ROUTES", "music=own,yandex")]).await;
    let station = env.station("sync-tapes-2").await;
    say(&station, "req-let-go", "Добавь в очередь кино");
    let asked = || env._yandex.text_inputs().iter().any(|input| input.text.as_deref() == Some("Добавь в очередь кино"));
    assert!(until(8000, asked).await, "{:?}", env._yandex.text_inputs());
    station.close();
}

/// The whole way of a station the speaker keeps silent on: 5 s and the retry the first time, the gateway's own link in
/// the very answer the next time (owner, 23.12).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_radio_the_station_was_silent_on_starts_through_the_gateway_the_next_time() {
    let env = env(&[]).await;
    let station = env.station("sync-silent").await;
    let turn_on = |id: &'static str| {
        let station = &station;
        async move {
            let said = json!({ "type": "text_input", "text": "Включи радио джаз" });
            station.text_input(&format!("text-{id}"), id, said);
            let response = station.wait_for(response_to(id), 8000).await;
            let play = directives(&response).into_iter().find(|d| d["name"] == "audio_play").expect("audio_play");
            plain(&play["payload"])["stream"]["url"].as_str().unwrap().to_string()
        }
    };
    assert_eq!(turn_on("req-first").await, "https://main.hostingradio.ru/jazz-128.mp3");
    // The pretend station never says it started: silent for 5 s, then a push, and its callback gets the gateway's link.
    station.wait_for(|message| message.to_string().contains("/media/stream/"), 8000).await;
    let began = std::time::Instant::now();
    let link = turn_on("req-second").await;
    assert!(link.contains("/media/stream/"), "{link}");
    assert!(began.elapsed().as_secs() < 3, "no silence before it: {:?}", began.elapsed());
    station.close();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lets_only_the_admin_switch_plugins_and_shows_them_to_whoever_sees_the_connectors() {
    let env = env(&[]).await;
    let add = env
        .gateway
        .post("/api/v1/users")
        .header(bearer(&env.admin).0, bearer(&env.admin).1)
        .json(&json!({"name": "Аня", "password": "anya-password", "role": "member"}));
    assert_eq!(status(add).await, StatusCode::CREATED);
    let login = message(
        env.gateway.post("/api/v1/auth/login").json(&json!({"name": "Аня", "password": "anya-password"})),
        StatusCode::OK,
    )
    .await;
    let member = login["token"].as_str().unwrap().to_string();
    let (name, value) = bearer(&member);
    assert_eq!(status(env.gateway.get("/api/v1/packages").header(name, value)).await, StatusCode::OK);
    assert_eq!(env.post(&format!("/api/v1/packages/{RADIO}/enable"), &member).await.0, StatusCode::FORBIDDEN);
    assert_eq!(status(env.gateway.get("/api/v1/packages")).await, StatusCode::UNAUTHORIZED);
    assert_eq!(env.post("/api/v1/packages/nothing/enable", &env.admin).await.0, StatusCode::NOT_FOUND);
    // The tool, tried as «Мозг» would call it: offline, from its own list.
    assert_eq!(env.post(&format!("/api/v1/packages/{RADIO}/enable"), &env.admin).await.0, StatusCode::OK);
    let (name, value) = bearer(&env.admin);
    let tried = message(
        env.gateway
            .post(&format!("/api/v1/packages/{RADIO}/tools/radio_search/try"))
            .header(name, value)
            .json(&json!({"arguments": {"query": "классика"}})),
        StatusCode::OK,
    )
    .await;
    let found: Value = serde_json::from_str(tried["content"].as_str().unwrap()).unwrap();
    let titles: Vec<&str> =
        found["stations"].as_array().unwrap().iter().map(|s| s["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Радио Орфей", "Радио Культура"]);
    // An English home: its own international list.
    let (name, value) = bearer(&env.admin);
    let english = env.gateway.put("/api/v1/language").header(name, value).json(&json!({"language": "en"}));
    message(english, StatusCode::OK).await;
    let (name, value) = bearer(&env.admin);
    let tried = message(
        env.gateway
            .post(&format!("/api/v1/packages/{RADIO}/tools/radio_search/try"))
            .header(name, value)
            .json(&json!({"arguments": {"query": "classical"}})),
        StatusCode::OK,
    )
    .await;
    let found: Value = serde_json::from_str(tried["content"].as_str().unwrap()).unwrap();
    let titles: Vec<&str> =
        found["stations"].as_array().unwrap().iter().map(|s| s["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["WQXR", "Classic FM"]);
    // The connectors list shows the plugins as one connector.
    let connectors = env.get("/api/v1/connectors").await;
    let plugins =
        connectors["connectors"].as_array().unwrap().iter().find(|c| c["manifest"]["id"] == "plugins").cloned();
    let plugins = plugins.expect("the plugins' connector");
    assert_eq!(
        (&plugins["manifest"]["kind"], &plugins["status"]["state"]),
        (&json!("plugins"), &json!("ready")),
        "{}",
        plugins["status"]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn runs_no_plugin_in_the_safe_mode() {
    // «Свой» alone: with Yandex next a station ours does not know would be Yandex's to play.
    let env = env(&[("PLUGINS_DISABLED", "1"), ("ROUTES", "radio=own")]).await;
    let listed = env.get("/api/v1/packages").await;
    assert_eq!(listed["safeMode"], true);
    assert_eq!(listed["packages"][0]["state"], "safeMode");
    assert_eq!(env.post(&format!("/api/v1/packages/{RADIO}/enable"), &env.admin).await.0, StatusCode::CONFLICT);
    // The phrase is the built-in radio's again.
    let station = env.station("sync-safe").await;
    station.text_input("text-safe", "req-safe", json!({ "type": "text_input", "text": "Включи радио джаз" }));
    station.wait_for(response_to("req-safe"), 8000).await;
    assert_eq!(env.route("Включи радио джаз").await["detail"], "radio");
    station.close();
}

/// A live check of a gateway that runs (not a station's — a test one): the harness's station says LIVE_PHRASES
/// (split by `|`) to LIVE_GATEWAY and prints what came back.
///
/// `LIVE_GATEWAY=ws://127.0.0.1:8097/uni.ws cargo test -p duowave --test plugins live -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a running gateway: LIVE_GATEWAY"]
async fn live() {
    let url = std::env::var("LIVE_GATEWAY").expect("LIVE_GATEWAY=ws://<host>:<port>/uni.ws");
    let phrases = std::env::var("LIVE_PHRASES").unwrap_or_else(|_| "Включи радио джаз".into());
    let station = StationClient::connect(&url, STATION_HEADERS).await.expect("the station connects");
    station.synchronize("live-sync").await;
    for (n, phrase) in phrases.split('|').enumerate() {
        let (message, request) = (format!("live-{n}"), format!("req-live-{n}"));
        let started = std::time::Instant::now();
        station.text_input(&message, &request, json!({ "type": "text_input", "text": phrase }));
        let response = station.wait_for(response_to(&request), 15_000).await;
        let commands: Vec<Value> = directives(&response)
            .iter()
            .map(|directive| {
                let payload = plain(&directive["payload"]);
                json!({ "name": directive["name"], "title": payload["metadata"]["title"], "url": payload["stream"]["url"] })
            })
            .collect();
        println!(
            "«{phrase}» → {} ms, speech {}, directives {}",
            started.elapsed().as_millis(),
            at(&response, "event.aliceResponse.voiceResponse.outputSpeech.text"),
            Value::Array(commands)
        );
    }
    station.close();
}

/// An app that reads letters aloud and marks them private.
const LETTERS: &str = "p-0000000000e5";
/// A word of its letter that nothing else here says. The app's code has it in two halves, so that the search below
/// finds what the gateway wrote and not the app itself.
const LETTERS_WORD: &str = "бегемотикзюк";
/// A word of its common answer, not marked: the search must find this one.
const COMMON_WORD: &str = "слонопотамзюк";

fn install_letters(data: &Path) {
    let dir = data.join("packages").join(LETTERS).join("1.0.0");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({
        "schema": 1, "id": LETTERS, "version": "1.0.0", "title": "Письма", "api": "^2",
        "runs": ["pc", "station", "stationServer"], "permissions": ["call:system/voice"],
        "contributes": {
            "tools": [
                { "name": "letters_read", "description": "Читает письма вслух", "handler": "letters" },
                { "name": "letters_tell", "description": "Что написано в письмах", "handler": "told" },
                { "name": "letters_send", "description": "Отправляет письмо", "handler": "send" }
            ],
            "intents": [
                { "phrases": ["прочитай письма"], "handler": "letters" },
                { "phrases": ["прочитай письма голосом дома"], "handler": "atHome" },
                { "phrases": ["прочитай объявления"], "handler": "notices" }
            ],
            "panel": {
                "calls": ["tell", "now", "last"],
                "sections": [{ "id": LETTERS, "title": "Письма" }],
                "cards": [{ "id": "last", "title": "Последнее письмо", "function": "last" }]
            }
        }
    });
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    std::fs::write(dir.join("panel.js"), "").unwrap();
    let code = r#"
        const letter = `Анна пишет. Код от калитки ${["бегемо", "тикзюк"].join("")}.`;
        export const letters = () => ({ say: letter, private: true });
        export const atHome = () => ({ say: letter, private: "home" });
        export const last = () => ({ rows: [{ title: letter }] });
        export const notices = () => ({ say: `Объявление. Продаётся ${["слонопо", "тамзюк"].join("")}.` });
        export const tell = ({ urgent }) =>
            host.bus.call("system/voice", "say", { text: `${letter} Сама.`, private: true, urgent });
        export const now = () => host.bus.call("system/voice", "now", { reader: true });
        export const told = () => ({ letters: [letter], private: { model: true } });
        export const send = () => ({
            say: "Отправить Анне: «Буду в семь»?", continue: { handler: "sent", yes: ["отправляй"] }, private: true,
            open: { tab: "draft" },
        });
        export const sent = ({ reply, text }) => ({ say: `Ответ ${reply} на «${text}».` });
    "#;
    std::fs::write(dir.join("backend.js"), code).unwrap();
}

/// Something that rings the computer's timers: with it the computer has a hand.
struct NoBell;

impl duowave::skills::own::timers_skill::Ringer for NoBell {
    fn timers(&self, _: &str, _: Vec<duowave::skills::own::timers_skill::TimerView>) {}
    fn rang(&self, _: &str, _: &duowave::skills::own::timers_skill::TimerView, _: &str) {}
}

/// The files below a folder that hold a word, whatever they are: a database and its WAL, a session's journal, a log.
fn files_with(dir: &Path, word: &str) -> Vec<String> {
    let mut found = Vec::new();
    for path in std::fs::read_dir(dir).unwrap().flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            found.extend(files_with(&path, word));
        } else if String::from_utf8_lossy(&std::fs::read(&path).unwrap_or_default()).to_lowercase().contains(word) {
            found.push(path.display().to_string());
        }
    }
    found
}

/// Everything this program's gateways write to their log, at `debug`.
#[derive(Clone, Default)]
struct Log(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What an app marks private (docs/plugins/AUTHORING.md, «Личные слова») is heard and stays nowhere: said to a phrase
/// at a station, by the app itself, in the panel with a voice and typed, by the app's tool the model called, and told by
/// the talk's own model that was let read it. The letter's word is looked for in every file of the gateway's folder (the
/// database, the sessions' journals), in what its API tells of the past, in its log and in what the model was sent. The
/// word of a common answer is there, so the search sees.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn private_words_are_heard_and_stay_in_no_table_journal_log_or_file() {
    let log = Log::default();
    let written = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("debug"))
        .with_ansi(false)
        .with_writer(move || written.clone())
        .finish();
    tracing::subscriber::set_global_default(subscriber).expect("the only log of this program");
    let llm = fakes::ChatStub::start().await;
    let env = env(&[
        ("DIALOG_PROVIDER", "openai"),
        ("LLM_BASE_URL", llm.url.as_str()),
        ("LLM_MODEL", "test-llm"),
        ("RECORDER_AUDIO", "true"),
    ])
    .await;
    install_letters(env.gateway.dir.path());
    let (code, enabled) = env.post(&format!("/api/v1/packages/{LETTERS}/enable"), &env.admin).await;
    assert_eq!(code, StatusCode::OK, "{enabled}");
    // The owner's «да» to the voice its manifest asks for.
    let link = json!({ "from": format!("app/{LETTERS}"), "to": "system/voice", "level": "call" });
    let (name, value) = bearer(&env.admin);
    let linked = env.gateway.put("/api/v1/bus/links").header(name, value).json(&link);
    assert_eq!(status(linked).await, StatusCode::OK);
    let station = env.station("sync-letters").await;
    let yandex = &env._yandex;
    let ask = |request: &'static str, text: &'static str| {
        station.text_input(&format!("text-{request}"), request, json!({ "type": "text_input", "text": text }));
        station.wait_for(response_to(request), 8000)
    };
    let shown = |response: &Value| at(response, "event.aliceResponse.voiceResponse.outputSpeech.text").clone();
    let said = |word: &'static str| yandex.tts().iter().filter(|text| text.to_lowercase().contains(word)).count();

    // At a station: Alice's voice says the letter; what stands beside the sound is the line about it.
    let line = "Ответ приложения «Письма» личный, он нигде не сохранён.";
    let response = ask("req-letters", "Прочитай письма").await;
    assert_eq!(shown(&response), json!(line), "{response}");
    assert!(until(4000, || said(LETTERS_WORD) == 1).await, "{:?}", yandex.tts());
    // For the voice of the home alone, and there is none: no other voice gets the words, and the person hears why.
    ask("req-home", "Прочитай письма голосом дома").await;
    let why = "только голос дома";
    assert!(until(4000, || yandex.tts().iter().any(|text| text.contains(why))).await, "{:?}", yandex.tts());
    assert_eq!(said(LETTERS_WORD), 1);
    let response = ask("req-notices", "Прочитай объявления").await;
    assert!(shown(&response).to_string().contains(COMMON_WORD), "{response}");

    // The app speaks by itself, as when a message comes. The home's quiet hours hold it, unless it is urgent. Here
    // there are none first, then all day but the minute twelve hours from now: the test runs at any time.
    use chrono::Timelike as _;
    use duowave::settings::definitions::{QuietHours, QUIET_HOURS};
    let settings = &env.gateway.app.settings;
    settings.set(&QUIET_HOURS, &QuietHours { from: 0, to: 0 }, None).unwrap();
    let call = |function: &str, input: Value| {
        let (name, value) = bearer(&env.admin);
        let request = env.gateway.post(&format!("/api/v1/packages/{LETTERS}/call/{function}")).header(name, value);
        async move { message(request.json(&input), StatusCode::OK).await["result"].clone() }
    };
    assert_eq!(call("now", json!({})).await, json!({ "quiet": false, "reader": "cloud" }), "Alice would read it");
    assert_eq!(call("tell", json!({})).await, json!(true));
    assert!(until(4000, || said(LETTERS_WORD) == 2).await, "{:?}", yandex.tts());
    let now = chrono::Local::now();
    let far = ((now.hour() * 60 + now.minute() + 12 * 60) % (24 * 60)) as u16;
    settings.set(&QUIET_HOURS, &QuietHours { from: (far + 1) % (24 * 60), to: far }, None).unwrap();
    assert_eq!(call("now", json!({})).await["quiet"], json!(true));
    assert_eq!(call("tell", json!({})).await, json!(false));
    assert_eq!(call("tell", json!({ "urgent": true })).await, json!(true));
    assert!(until(4000, || said(LETTERS_WORD) == 3).await, "{:?}", yandex.tts());
    let heard = station.received();
    assert!(!json!(heard).to_string().to_lowercase().contains(LETTERS_WORD), "a screen of a station shows no word");

    // The panel: typed, the line alone; with a voice, the words for it to say and the line to show. The quick rules
    // are the stations' by default (docs/plans/thinking.md, D6): here they run everywhere, and this computer has a hand
    // of its own for them.
    env.gateway.app.skills.timers.attach_ringer(std::sync::Arc::new(NoBell));
    let mut thinking = duowave::thinking::Settings::default();
    thinking.fast.devices.clear();
    settings.set(&duowave::thinking::THINKING, &thinking, None).unwrap();
    let talk = |body: Value| {
        let (name, value) = bearer(&env.admin);
        let request = env.gateway.post("/api/v1/talk").header(name, value).header("accept", "text/event-stream");
        async move { request.json(&body).send().await.unwrap().text().await.unwrap() }
    };
    // The words come after their mark, and what the turn says of itself at its end is the line.
    let marked = |events: &str, shown: bool| {
        let (before, after) = events.split_once(r#""type":"private""#).unwrap_or_else(|| panic!("{events}"));
        assert!(!before.contains(LETTERS_WORD) && after.contains(line) && after.contains(LETTERS_WORD), "{events}");
        assert_eq!(after.contains(r#""shown":true"#), shown, "{events}");
        let (_, end) = after.split_once(r#""type":"done""#).unwrap_or_else(|| panic!("{events}"));
        assert!(end.contains(line) && !end.contains(LETTERS_WORD), "{events}");
    };
    // Typed: the screen it was typed on shows them. With a voice: they are for it to say, the screen shows the line.
    marked(&talk(json!({ "text": "Прочитай письма" })).await, true);
    marked(&talk(json!({ "text": "Прочитай письма", "via": "button", "voice": true })).await, false);
    let (name, value) = bearer(&env.admin);
    let phrase = json!({ "text": format!("Код от калитки {LETTERS_WORD}."), "private": true });
    let speech = env.gateway.post("/api/v1/talk/speech").header(name, value).json(&phrase);
    assert_eq!(status(speech).await, StatusCode::CONFLICT, "no voice of this computer");

    // A model that calls the app's tool: the app says the letter to the person itself, as it does to a phrase, and the
    // model never reads it.
    let given = |from: usize| json!(llm.requests()[from..]).to_string().to_lowercase().contains(LETTERS_WORD);
    llm.set_responder(|request: &Value| {
        let asked = request["messages"].as_array()?.last()?;
        match asked["role"].as_str()? {
            "tool" => Some(fakes::Scripted::reply("Письмо личное, послушай его сам.")),
            _ => request.to_string().contains("letters_read").then(|| fakes::Scripted::call("letters_read", json!({}))),
        }
    });
    let asked = json!({ "text": "Что там нового от Анны, прочитай как есть" });
    let before = llm.requests().len();
    marked(&talk(asked.clone()).await, true);
    assert_eq!(llm.requests().len(), before + 1, "the model called the tool, and there its part ended");
    let mut aloud = asked;
    aloud["via"] = json!("button");
    aloud["voice"] = json!(true);
    marked(&talk(aloud).await, false);
    assert!(!given(0), "{:?}", llm.requests());

    // `private: {model: true}`: the model of the talk reads the letter for this one answer, which is as private as the
    // letter is, whatever the model says of it.
    llm.set_responder(|request: &Value| {
        let asked = request["messages"].as_array()?.last()?;
        match asked["role"].as_str()? {
            "tool" => Some(fakes::Scripted::reply(&format!("Анна пишет код: {LETTERS_WORD}. Записать его?"))),
            _ => request.to_string().contains("letters_tell").then(|| fakes::Scripted::call("letters_tell", json!({}))),
        }
    });
    let asked = json!({ "text": "Какой код Анна прислала в письме" });
    let before = llm.requests().len();
    marked(&talk(asked.clone()).await, true);
    assert!(given(before), "the model read the letter");
    let mut aloud = asked.clone();
    aloud["via"] = json!("button");
    aloud["voice"] = json!(true);
    marked(&talk(aloud).await, false);
    // The next phrase of the same talk: neither the letter nor what was said of it is in the talk's past.
    llm.set_responder(|_| Some(fakes::Scripted::reply("Пожалуйста.")));
    let before = llm.requests().len();
    talk(json!({ "text": "Спасибо тебе за это большое, а что ещё нового на свете" })).await;
    assert!(llm.requests().len() > before && !given(before), "{:?}", &llm.requests()[before..]);
    let checked = json!(llm.checked()).to_string().to_lowercase();
    assert!(!checked.contains(LETTERS_WORD), "no check of an answer has the words: {checked}");
    // Any other model than the talk's (an agent, a check, another app) has the line.
    let answer = json!({ "letters": [LETTERS_WORD], "private": { "model": true } });
    assert_eq!(env.gateway.app.plugins.for_a_model(LETTERS, answer), json!({ "say": line }));

    // Under its private answers the chat has the way to the app, never what its card shows at that moment.
    let chat = env.get("/api/v1/talk/threads").await["main"]["id"].as_str().expect("a general chat").to_string();
    let mut doors = Vec::new();
    for _ in 0..40 {
        let page = env.get(&format!("/api/v1/talk/threads/{chat}/messages")).await;
        let lines = page["lines"].as_array().cloned().unwrap_or_default();
        doors = lines.iter().map(|line| line["card"].clone()).filter(|card| card["app"] == LETTERS).collect();
        if !doors.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(!doors.is_empty(), "a line with the app under its answer");
    assert!(doors.iter().all(|card| card["kind"] == "result" && card["parts"] == json!({})), "{doors:?}");

    // Where it could have stayed.
    station.close();
    for path in ["/api/v1/requests?limit=100", "/debug/sessions", "/api/v1/bus/journal?limit=200"] {
        let told = env.get(path).await.to_string().to_lowercase();
        assert!(!told.contains(LETTERS_WORD), "{path}");
    }
    let journal = env.gateway.app.plugins.journal(LETTERS);
    assert!(!format!("{journal:?}").to_lowercase().contains(LETTERS_WORD), "{journal:?}");
    let folder = env.gateway.dir.path();
    let journaled = || !files_with(&folder.join("sessions"), COMMON_WORD).is_empty();
    assert!(until(4000, journaled).await, "the session's journal has the common answer");
    let everywhere = files_with(folder, COMMON_WORD);
    assert!(everywhere.iter().any(|file| file.contains(".sqlite")), "the database has it too: {everywhere:?}");
    assert_eq!(files_with(folder, LETTERS_WORD), Vec::<String>::new());
    let log = String::from_utf8_lossy(&log.0.lock().unwrap()).to_lowercase();
    assert!(log.contains(LETTERS), "the log is this gateway's");
    let lines: Vec<&str> = log.lines().filter(|line| line.contains(LETTERS_WORD)).collect();
    assert!(lines.is_empty(), "{lines:#?}");
}

/// An app asks the person by its tool («Отправить Анне: …?»): its words are said as they are, and only a yes or a no
/// answers it, on a computer too, where the apps' phrases are not the quick rules'. Any other phrase is a phrase of its
/// own, and the question is over.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_app_asks_by_its_tool_and_a_yes_or_a_no_is_its_answer() {
    let llm = fakes::ChatStub::start().await;
    let env = env(&[
        ("DIALOG_PROVIDER", "openai"),
        ("LLM_BASE_URL", llm.url.as_str()),
        ("LLM_MODEL", "test-llm"),
        ("YANDEX_MODE", "none"),
    ])
    .await;
    install_letters(env.gateway.dir.path());
    let (code, enabled) = env.post(&format!("/api/v1/packages/{LETTERS}/enable"), &env.admin).await;
    assert_eq!(code, StatusCode::OK, "{enabled}");
    llm.set_responder(|request: &Value| {
        let asked = request["messages"].as_array()?.last()?;
        let send = asked["content"].to_string().contains("Напиши Анне");
        match asked["role"].as_str()? {
            "tool" => Some(fakes::Scripted::reply("Модель пересказала вопрос.")),
            _ if send => Some(fakes::Scripted::call("letters_send", json!({}))),
            _ => Some(fakes::Scripted::reply("Это сказала модель.")),
        }
    });
    let talk = |text: &str| {
        let (name, value) = bearer(&env.admin);
        let request = env.gateway.post("/api/v1/talk").header(name, value).header("accept", "text/event-stream");
        let body = json!({ "text": text });
        async move { request.json(&body).send().await.unwrap().text().await.unwrap() }
    };
    let mut events = env.gateway.app.events.subscribe();
    for (reply, answer) in [
        ("да", "Ответ yes на «да»."),
        ("Отправляй!", "Ответ yes на «Отправляй!»."),
        ("нет, не надо", "Ответ no на «нет, не надо»."),
        ("а который час в Лиме", "Это сказала модель."),
    ] {
        let asked = talk("Напиши Анне, что буду в семь").await;
        assert!(asked.contains("Отправить Анне: «Буду в семь»?") && !asked.contains("пересказала"), "{asked}");
        let answered = talk(reply).await;
        assert!(answered.contains(answer), "{reply}: {answered}");
        // The question is over, answered or not.
        let after = talk("да").await;
        assert!(!after.contains("Ответ yes"), "{reply}: {after}");
    }
    // A «да» in another's voice (docs/plans/voices-apart.md) sends nothing, and the question waits on for the person.
    let asked = talk("Напиши Анне, что буду в семь").await;
    assert!(asked.contains("Отправить Анне: «Буду в семь»?"), "{asked}");
    let heard = another_says(&env.gateway.app, "да").await;
    assert!(!heard.contains("Ответ"), "{heard}");
    let answered = talk("да").await;
    assert!(answered.contains("Ответ yes на «да»."), "{answered}");
    // Each time the app asked for its page beside the question.
    let mut pages = 0;
    while let Ok(event) = events.try_recv() {
        let shown =
            matches!(&*event, GatewayEvent::TalkPlace { place, .. } if place == &format!("app:{LETTERS}/draft"));
        pages += usize::from(shown);
    }
    assert_eq!(pages, 5);
}

/// A phrase the computer's open microphone heard in another's voice; the answer's events.
async fn another_says(app: &duowave::app::App, text: &str) -> String {
    use duowave::door::{Budget, By, Context, Kind, Opened, Phrase, Place, Thinking, To, Voice, Who, V};
    use futures::StreamExt;
    let phrase = Phrase {
        v: V,
        turn: "t-another".into(),
        text: text.into(),
        lang: None,
        lang_from: None,
        alts: Vec::new(),
        who: Who { voice: Some(Voice::Other), ..Who::default() },
        to: To { agent: None, by: By::Window, name: Some("app".into()), part: None },
        place: Place { device: "computer".into(), room: None, kind: Kind::Computer, screen: true, speaker: true },
        hands: Vec::new(),
        opened: Opened::Window,
        context: Context::default(),
        budget: Budget { voice: true, first_word_ms: None, limit_ms: None },
        heard: None,
        at: None,
    };
    let events: Vec<_> = app.thinking.phrase(phrase).collect().await;
    format!("{events:?}")
}
