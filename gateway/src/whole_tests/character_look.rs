//! The tests of a character's look (characters/look.rs) that need the whole gateway: a package's set, its answer, its
//! files over HTTP, the event; and the samples the phones are built against (docs/plans/phone-character/samples).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::app::App;
use crate::characters::contributes::{read, Character, CharacterPackage};
use crate::characters::look::{Set, MOODS};
use crate::characters::picture::made::{apng_of, webp_of};
use crate::core::events::GatewayEvent;
use crate::core::identity::principal::user_principal;
use crate::core::identity::Role;
use crate::platform::http::UpOrigin;
use crate::whole_tests::characters::app;
use crate::whole_tests::characters_contributes::{arthur_manifest, write_arthur};

/// Arthur with moods: `idle`, `listen`, `success`, and `sad` without a loop.
fn with_look(version: &str) -> Value {
    let mut manifest = arthur_manifest(version);
    let mood = |id: &str| {
        json!({ "still": format!("look/{id}-still.webp"), "loop": format!("look/{id}.webp"),
                "big": format!("look/{id}-big.webp"), "watch": format!("look/{id}-watch.png") })
    };
    manifest["contributes"]["characters"][0]["look"] = json!({
        "mark": "look/mark.webp",
        "face": { "x": 0.443, "y": 0.523, "size": 0.803 },
        "stand": { "x": 0.443, "y": 0.883 },
        "moods": {
            "idle": mood("idle"), "listen": mood("listen"), "success": mood("success"),
            "sad": { "still": "look/sad-still.webp", "color": "#5B6C7A" },
            "dancing": mood("idle")
        }
    });
    manifest
}

/// A see-through picture that can be drawn.
fn drawn(side: u32) -> Vec<u8> {
    let mut file = std::io::Cursor::new(Vec::new());
    let picture = image::RgbaImage::from_fn(side, side, |x, y| image::Rgba([x as u8, y as u8, 90, (x % 255) as u8]));
    picture.write_to(&mut file, image::ImageFormat::WebP).unwrap();
    file.into_inner()
}

fn write_with_look(root: &Path, manifest: &Value) -> CharacterPackage {
    let package = write_arthur(root, manifest);
    let look = package.assets.join("look");
    std::fs::create_dir_all(&look).unwrap();
    std::fs::write(package.assets.join("avatar.webp"), drawn(256)).unwrap();
    std::fs::write(look.join("mark.webp"), webp_of(128, 0, 0, 1)).unwrap();
    for (mark, id) in ["idle", "listen", "success", "sad"].iter().enumerate() {
        let mark = mark as u8 + 10;
        std::fs::write(look.join(format!("{id}-still.webp")), webp_of(256, 0, 0, mark)).unwrap();
        std::fs::write(look.join(format!("{id}.webp")), webp_of(256, 48, 84, mark)).unwrap();
        std::fs::write(look.join(format!("{id}-big.webp")), webp_of(512, 48, 84, mark)).unwrap();
        std::fs::write(look.join(format!("{id}-watch.png")), apng_of(192, 24, 168, mark)).unwrap();
    }
    package
}

fn arthur(root: &Path, manifest: &Value) -> Character {
    read(&write_with_look(root, manifest)).remove(0).unwrap()
}

/// A home where Arthur answers.
fn home(manifest: &Value) -> (tempfile::TempDir, Arc<App>) {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    write_with_look(&dir.path().join("packages"), manifest);
    app.characters.sync();
    (dir, app)
}

fn chooses(app: &App, id: &str) {
    app.personas.set(json!({ "presetId": id }).as_object().unwrap(), None).unwrap();
}

/// As a phone away from home asks, over its line.
async fn get(app: &Arc<App>, path: &str) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut request = Request::builder().uri(path).header("host", "127.0.0.1").body(Body::empty()).unwrap();
    request.extensions_mut().insert(ConnectInfo(std::net::SocketAddr::from(([0, 0, 0, 0], 0))));
    let principal = user_principal("user-anya", "Аня", Role::Member, None);
    request.extensions_mut().insert(UpOrigin { entry: "phone-1".into(), principal, near: false, phone: true });
    let answer = crate::app::router(app.clone()).oneshot(request).await.unwrap();
    let (head, body) = answer.into_parts();
    (head.status, head.headers, axum::body::to_bytes(body, 1 << 20).await.unwrap().to_vec())
}

fn said(bytes: &[u8]) -> Value {
    serde_json::from_slice::<Value>(bytes).unwrap()["message"].clone()
}

#[test]
fn reads_a_set_and_leaves_out_what_does_not_check_out() {
    let root = tempfile::tempdir().unwrap();
    let mut manifest = with_look("1.0.0");
    let look = &mut manifest["contributes"]["characters"][0]["look"];
    look["glyph"] = json!("../outside.png");
    look["moods"]["success"]["loop"] = json!("look/nothing.webp");
    look["moods"]["listen"]["still"] = json!("look/page.svg");
    let character = arthur(root.path(), &manifest);
    let look = &character.look;
    assert_eq!(look.moods.keys().copied().collect::<Vec<_>>(), ["idle", "sad", "success"], "listen has no still");
    assert_eq!((look.glyph.as_ref(), look.mark.as_deref()), (None, Some("look/mark.webp")));
    assert_eq!(look.moods["success"].moving, None);
    assert_eq!(look.moods["sad"].color.as_deref(), Some("#5B6C7A"));

    // Without `idle` there is nothing to end a replacement with: the character shows its portrait.
    let mut manifest = with_look("1.0.1");
    manifest["contributes"]["characters"][0]["look"]["moods"].as_object_mut().unwrap().remove("idle");
    let character = arthur(root.path(), &manifest);
    assert!(character.look.moods.is_empty() && character.look.mark.is_some());
}

#[tokio::test]
async fn gives_all_ten_moods_with_the_nearest_ones_pictures() {
    let (_dir, app) = home(&with_look("1.0.0"));
    chooses(&app, "arthur:arthur");
    let look = app.characters.look(None, None, Set::Main).unwrap();
    assert_eq!(look.moods.len(), MOODS.len());
    let from = |id: &str| look.moods[id].from;
    assert_eq!((from("listen"), from("think"), from("sad")), ("listen", "idle", "sad"));
    assert_eq!((from("tender"), from("wink"), from("success")), ("success", "success", "success"));
    let round = look.moods["listen"].moving.as_ref().unwrap();
    assert_eq!((round.w, round.frames, round.ms), (Some(256), Some(48), Some(4032)));
    assert_eq!(look.moods["listen"].big.as_ref().unwrap().w, Some(512));
    assert_eq!(look.moods["sad"].moving, None, "it brought no loop");
    // The same pictures have one address: a client takes them once.
    assert_eq!(look.moods["think"].still, look.moods["idle"].still);
}

#[tokio::test]
async fn a_character_without_moods_shows_its_portrait_and_the_built_in_one_his_own_code() {
    let (_dir, app) = home(&arthur_manifest("1.0.0"));
    let deevi = serde_json::to_value(app.characters.look(None, None, Set::Main).unwrap()).unwrap();
    assert_eq!((&deevi["draw"], &deevi["character"]["id"]), (&json!("deevi"), &json!("alice")));
    assert_eq!(
        deevi["moods"]["sad"],
        json!({ "from": "sad", "color": null, "still": null, "loop": null, "big": null, "enter": null })
    );
    let arthur = app.characters.look(None, Some("arthur:arthur"), Set::Main).unwrap();
    assert!(arthur.moods.values().all(|mood| mood.from == "portrait" && mood.still == arthur.portrait));
    assert!(arthur.portrait.is_some() && arthur.mark.is_none() && arthur.face.is_none());
    assert!(app.characters.look(None, Some("nobody:nobody"), Set::Main).is_err());
}

#[tokio::test]
async fn serves_the_pictures_for_good_and_a_watch_its_own() {
    let (_dir, app) = home(&with_look("1.0.0"));
    chooses(&app, "arthur:arthur");
    let (code, _, body) = get(&app, "/api/v1/character/look").await;
    let look = said(&body);
    assert_eq!((code, &look["draw"]), (StatusCode::OK, &json!("files")));
    let (code, _, body) = get(&app, &format!("/api/v1/character/look?rev={}", look["rev"].as_str().unwrap())).await;
    assert_eq!((code, body.len()), (StatusCode::NOT_MODIFIED, 0));

    let (code, headers, body) = get(&app, look["moods"]["idle"]["loop"]["url"].as_str().unwrap()).await;
    assert_eq!((code, body), (StatusCode::OK, webp_of(256, 48, 84, 10)));
    assert_eq!(headers["content-type"], "image/webp");
    assert_eq!(headers["cache-control"], "private, max-age=31536000, immutable");
    assert_eq!(headers["x-content-type-options"], "nosniff");

    // A watch: a PNG made from the package's picture, no bigger than it shows.
    let small = said(&get(&app, "/api/v1/character/look?set=small").await.2);
    let portrait = &small["portrait"];
    assert_eq!((&portrait["w"], &small["moods"]["idle"]["big"]), (&json!(192), &Value::Null));
    let (code, headers, body) = get(&app, portrait["url"].as_str().unwrap()).await;
    assert_eq!((code, &headers["content-type"]), (StatusCode::OK, &axum::http::HeaderValue::from_static("image/png")));
    let picture = image::load_from_memory(&body).unwrap();
    assert_eq!((picture.width(), picture.color().has_alpha()), (192, true));

    // Its own loop comes from the package as it is.
    let round = &small["moods"]["idle"]["loop"];
    assert_eq!((&round["w"], &round["frames"], &round["ms"]), (&json!(192), &json!(24), &json!(4032)));
    let (code, headers, body) = get(&app, round["url"].as_str().unwrap()).await;
    assert_eq!((code, &headers["content-type"]), (StatusCode::OK, &axum::http::HeaderValue::from_static("image/png")));
    assert_eq!(body, apng_of(192, 24, 168, 10));

    // Nothing but the looks' own files, whatever the name.
    for name in ["manifest.json", "0011223344556677.webp", "..%2F..%2Fmanifest.json", "a-192.png", "a-9000.png"] {
        assert_eq!(get(&app, &format!("/api/v1/character/look/file/{name}")).await.0, StatusCode::NOT_FOUND, "{name}");
    }
}

#[tokio::test]
async fn tells_the_screens_only_when_the_look_is_another() {
    let (dir, app) = home(&with_look("1.0.0"));
    app.characters.start();
    let mut events = app.events.subscribe();
    let mut told = async || {
        let mut told = Vec::new();
        // Quiet for this long: nothing more comes.
        while let Ok(Ok(event)) = tokio::time::timeout(Duration::from_millis(300), events.recv()).await {
            if let GatewayEvent::CharacterLook { place } = &*event {
                told.push(place.clone());
            }
        }
        told
    };
    chooses(&app, "arthur:arthur");
    assert_eq!(told().await, [None], "another character answers");
    chooses(&app, "arthur:arthur");
    app.characters.sync();
    assert_eq!(told().await, [], "the same one looks the same");

    // Its package brought another picture under the same names.
    let still = dir.path().join("packages/arthur/1.0.0/assets/look/idle-still.webp");
    std::fs::write(still, webp_of(256, 0, 0, 200).into_iter().chain([0, 0]).collect::<Vec<_>>()).unwrap();
    let change = GatewayEvent::PackagesChanged {
        package_id: "arthur".into(),
        change: "updated".into(),
        version: None,
        error: None,
        actor: None,
    };
    app.events.emit(change);
    assert_eq!(told().await, [None]);
}

/// What a sample and an answer have to agree on: everything but the words of a certain file. A picture's address becomes
/// the number of the picture, so what is one picture in the sample is one here.
fn shape(answer: &Value) -> Value {
    fn walk(value: &Value, key: &str, files: &mut Vec<String>) -> Value {
        match value {
            Value::Object(map) => map.iter().map(|(key, one)| (key.clone(), walk(one, key, files))).collect(),
            Value::String(url) if key == "url" => {
                let (hash, kind) = url.rsplit('/').next().unwrap().split_at(32);
                let at = files.iter().position(|one| one == hash).unwrap_or_else(|| {
                    files.push(hash.into());
                    files.len() - 1
                });
                json!(format!("{}{at}{kind}", url.trim_end_matches(&url[url.len() - 32 - kind.len()..])))
            }
            Value::String(rev) if key == "rev" => json!(rev.len()),
            Value::Number(_) if ["bytes", "frames", "ms"].contains(&key) => json!("a number"),
            _ => value.clone(),
        }
    }
    walk(answer, "", &mut Vec::new())
}

/// The samples the phones are built against were made by hand of Alfred's real pictures: this home has made-up ones of
/// the same sizes, and its answers have the same shape.
#[tokio::test]
async fn the_phones_samples_are_of_the_shape_this_gateway_answers() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/plans/phone-character/samples");
    // The public tree goes without docs/plans (scripts/release/exclude.txt): nothing to compare with there.
    if !folder.is_dir() {
        return;
    }
    let person = |package: &str, id: &str, title: &str| {
        let mut manifest = arthur_manifest("2.1.0");
        manifest["id"] = json!(package);
        manifest["title"] = json!(title);
        manifest["contributes"]["characters"][0]["id"] = json!(id);
        manifest["contributes"]["characters"][0]["color"] = json!("#2F6B56");
        manifest
    };
    let mut alfred = person("p-6dbdfc39330b", "arthur", "Альфред");
    let own = ["idle", "listen", "think", "speak", "sad"];
    let moods: serde_json::Map<String, Value> = own
        .iter()
        .map(|id| (id.to_string(), with_look("1.0.0")["contributes"]["characters"][0]["look"]["moods"]["idle"].clone()))
        .map(|(id, mood)| {
            let named = mood
                .as_object()
                .unwrap()
                .iter()
                .map(|(kind, file)| (kind.clone(), json!(file.as_str().unwrap().replace("idle", &id))));
            (id.clone(), Value::Object(named.collect()))
        })
        .collect();
    alfred["contributes"]["characters"][0]["look"] = with_look("1.0.0")["contributes"]["characters"][0]["look"].clone();
    alfred["contributes"]["characters"][0]["look"]["moods"] = Value::Object(moods);
    let (dir, app) = home(&alfred);
    let assets = dir.path().join("packages/p-6dbdfc39330b/2.1.0/assets");
    std::fs::write(assets.join("avatar.webp"), drawn(512)).unwrap();
    for (mark, id) in own.iter().enumerate() {
        let mark = mark as u8 + 40;
        std::fs::write(assets.join(format!("look/{id}-still.webp")), webp_of(256, 0, 0, mark)).unwrap();
        std::fs::write(assets.join(format!("look/{id}.webp")), webp_of(256, 48, 84, mark)).unwrap();
        std::fs::write(assets.join(format!("look/{id}-big.webp")), webp_of(512, 48, 84, mark)).unwrap();
        std::fs::write(assets.join(format!("look/{id}-watch.png")), apng_of(192, 24, 168, mark)).unwrap();
    }
    let keeper = person("p-0c5a1d7e92b4", "keeper", "Смотритель");
    let root = write_arthur(&dir.path().join("packages"), &keeper);
    std::fs::write(root.assets.join("avatar.webp"), drawn(512)).unwrap();
    app.characters.sync();

    let alfred = "character=p-6dbdfc39330b:arthur";
    for (sample, query) in [
        ("look-files", alfred.to_string()),
        ("look-small", format!("{alfred}&set=small")),
        ("look-portrait-only", "character=p-0c5a1d7e92b4:keeper".into()),
        ("look-deevi", String::new()),
    ] {
        let kept = std::fs::read(folder.join(format!("{sample}.json"))).unwrap();
        let (code, _, body) = get(&app, &format!("/api/v1/character/look?{query}")).await;
        assert_eq!(code, StatusCode::OK, "{sample}");
        assert_eq!(shape(&said(&body)), shape(&said(&kept)), "{sample}: the answer changed. Tell the phones first");
    }
}
