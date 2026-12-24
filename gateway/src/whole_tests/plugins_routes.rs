//! The tests of `plugins/routes.rs` that need the whole gateway (`App`): its crate does not have it, the program does.

use axum::extract::{Path, RawQuery};
use axum::http::{header, StatusCode};
use serde_json::json;

use crate::config::{Config, Env};
use crate::core::identity::principal::{household_principal, user_principal};
use crate::core::identity::Role;
use crate::platform::http::{ApiResult, Body, Caller, Uses};
use crate::plugins::catalog::tests::{arthur, site};
use crate::plugins::install::tests::{character_manifest, vgp};
use crate::plugins::routes::*;

fn status<T>(result: ApiResult<T>) -> StatusCode {
    match result {
        Ok(answer) => answer.0,
        Err(error) => error.status,
    }
}

/// The switch «Расписания плагинов»: whoever sees the connectors sees it, only the admin turns it, and it is kept;
/// a plugin's schedule is seen the same way, its jobs paused and run by the admin alone.
#[tokio::test]
async fn the_schedules_switch_and_a_plugins_schedule_are_the_admins_to_change() {
    let app = crate::app::App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap();
    let admin = || Caller::local(app.clone(), Some(user_principal("u1", "Админ", Role::Admin, None)));
    let member = || Caller::local(app.clone(), Some(user_principal("u2", "Аня", Role::Member, None)));
    let seen = schedules_switch(Uses::of(&app), member()).await.unwrap().1;
    assert_eq!(seen, json!({ "on": true, "allowed": true }));
    let refused = schedules_set(Uses::of(&app), member(), Body(SwitchBody { on: false })).await;
    assert_eq!(status(refused), StatusCode::FORBIDDEN);
    let off = schedules_set(Uses::of(&app), admin(), Body(SwitchBody { on: false })).await.unwrap().1;
    assert_eq!(off, json!({ "on": false, "allowed": true }));
    assert!(!app.schedules.is_on());
    // A plugin with no schedule: nothing to show, nothing to run.
    let none = schedule(Uses::of(&app), member(), Path("nothing".into())).await.unwrap().1;
    assert_eq!(none, json!({ "on": false, "jobs": [] }));
    let pause = schedule_pause(
        Uses::of(&app),
        member(),
        Path(("nothing".into(), "x".into())),
        Body(PauseBody { paused: true }),
    )
    .await;
    assert_eq!(status(pause), StatusCode::FORBIDDEN);
    let run = schedule_run(Uses::of(&app), admin(), Path(("nothing".into(), "x".into()))).await;
    assert_eq!(status(run), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn installs_and_removes_by_the_packages_kind_and_never_code_from_an_unsigned_catalog() {
    let site = site().await;
    let mut theme = arthur("1.0.0");
    theme["id"] = json!("dusk");
    theme["kind"] = json!("theme");
    let mut plugin = arthur("1.0.0");
    // Not a built-in's id: «Радио» is laid out by the build itself.
    plugin["id"] = json!("clock");
    plugin["kind"] = json!("plugin");
    let mut dusk = character_manifest("dusk", "1.0.0");
    dusk["kind"] = json!("theme");
    dusk["contributes"] = json!({ "themes": [] });
    site.publish(&[
        (arthur("1.2.0"), vgp(&character_manifest("arthur", "1.2.0"))),
        (theme, vgp(&dusk)),
        (plugin, b"code".to_vec()),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let text = |sub: &str| dir.path().join(sub).to_string_lossy().into_owned();
    let env = Env::from_pairs([
        ("STATE_DIR", String::new()),
        ("PACKAGES_DIR", text("packages")),
        ("VOICE_LAB_DIR", text("voice-lab")),
        ("TTS_MODELS_DIR", text("voices")),
        ("DATA_DIR", text("data")),
        ("PACKAGES_FEED_URL", site.url.clone()),
    ]);
    let app = crate::app::App::build(Config::for_tests(&env)).unwrap();
    let admin = || Caller::local(app.clone(), Some(user_principal("u1", "Админ", Role::Admin, None)));
    let member = || Caller::local(app.clone(), Some(user_principal("u2", "Аня", Role::Member, None)));
    let body = || Body(InstallBody::default());

    let listed = catalog(Uses::of(&app), member(), RawQuery(None)).await.unwrap().1;
    assert_eq!(listed.packages.len(), 3);
    let installing = install(
        Uses::of(&app),
        Uses::of(&app),
        Uses::of(&app),
        Uses::of(&app),
        member(),
        Path("arthur".into()),
        body(),
    )
    .await;
    assert_eq!(status(installing), StatusCode::FORBIDDEN, "a character is who may change the character's");
    let installed =
        install(Uses::of(&app), Uses::of(&app), Uses::of(&app), Uses::of(&app), admin(), Path("arthur".into()), body())
            .await
            .unwrap();
    assert_eq!((installed.0, installed.1["source"].as_str()), (StatusCode::CREATED, Some("catalog")));
    assert!(app.characters.character("arthur:arthur").is_some(), "its characters at once");
    assert_eq!(
        status(
            install(
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                member(),
                Path("dusk".into()),
                body()
            )
            .await
        ),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        status(
            install(
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                admin(),
                Path("dusk".into()),
                body()
            )
            .await
        ),
        StatusCode::CREATED
    );
    let unsigned =
        install(Uses::of(&app), Uses::of(&app), Uses::of(&app), Uses::of(&app), admin(), Path("clock".into()), body())
            .await;
    assert_eq!(status(unsigned), StatusCode::CONFLICT);
    assert!(!dir.path().join("packages/clock").exists());
    // The built-in «Радио» is there from the build (under its random id), and it is not removed.
    assert!(dir.path().join("packages/p-a2fd1d7eb8a4").is_dir());
    assert_eq!(
        status(
            remove(
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                admin(),
                Path("p-a2fd1d7eb8a4".into())
            )
            .await
        ),
        StatusCode::CONFLICT
    );

    // The owner's switch: off, nothing installs.
    let off = catalog_switch(Uses::of(&app), admin(), Body(CatalogSwitch { enabled: Some(false), show_hidden: None }))
        .await
        .unwrap();
    assert!(!off.1.enabled);
    assert_eq!(
        status(
            update(
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                admin(),
                Path("arthur".into()),
                Body(UpdateBody::default())
            )
            .await
        ),
        StatusCode::CONFLICT
    );
    let switched =
        catalog_switch(Uses::of(&app), member(), Body(CatalogSwitch { enabled: Some(true), show_hidden: None })).await;
    assert_eq!(status(switched), StatusCode::FORBIDDEN);

    assert_eq!(
        status(
            remove(
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                member(),
                Path("arthur".into())
            )
            .await
        ),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        status(
            remove(
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                Uses::of(&app),
                admin(),
                Path("arthur".into())
            )
            .await
        ),
        StatusCode::OK
    );
    assert!(app.characters.character("arthur:arthur").is_none());
    let image = preview(Uses::of(&app), member(), Path(("arthur".into(), "image".into()))).await.unwrap();
    assert_eq!(image.headers()[header::CONTENT_TYPE], "image/webp");
}

/// Clean-path check 18.11, item 23: the rights approved with an install become links although the package is not
/// switched on yet — the install approves them before it switches on.
#[tokio::test]
async fn the_rights_approved_with_an_install_are_given_before_the_package_is_switched_on() {
    let dir = tempfile::tempdir().unwrap();
    let packages = dir.path().join("packages");
    let mut manifest = crate::plugins::registry::tests::manifest("word", "1.0.0");
    manifest["permissions"] = json!(["call:system/voice"]);
    crate::plugins::registry::tests::write_package(&packages, &manifest, Some("export function f() { return 1; }"));
    let env = Env::from_pairs([
        ("STATE_DIR", String::new()),
        ("PACKAGES_DIR", packages.to_string_lossy().into_owned()),
        ("DATA_DIR", dir.path().join("data").to_string_lossy().into_owned()),
        ("PLUGINS_BUNDLED", "false".into()),
    ]);
    let app = crate::app::App::build(Config::for_tests(&env)).unwrap();
    app.plugins.rescan();
    assert!(app.plugins.installed("word").is_some() && app.plugins.package("word").is_none(), "in place, off");
    let admin = Caller::local(app.clone(), Some(user_principal("u1", "Админ", Role::Admin, None)));
    approve_rights(&app.plugins, &app.bus, &admin, "word", None);
    let links = app.bus.links.all();
    assert!(
        links.iter().any(|link| link.source == crate::bus::links::LinkSource::Install
            && link.to == crate::bus::address::Pattern::parse("system/voice").unwrap()),
        "{links:?}"
    );
}

/// docs/plans/widgets-apps.md, §8: who sees an app's widgets is computed from its rights, and the gateway enforces
/// it — the panel's app list leaves the app out for anyone outside, and their calls for its cards are refused.
#[tokio::test]
async fn an_apps_widgets_are_shown_and_called_only_inside_its_audience() {
    use crate::mcp::mcp_service::McpServerInput;
    use crate::plugins::registry::tests::write_package;
    let dir = tempfile::tempdir().unwrap();
    let text = |sub: &str| dir.path().join(sub).to_string_lossy().into_owned();
    let env = Env::from_pairs([
        ("STATE_DIR", String::new()),
        ("PACKAGES_DIR", text("packages")),
        ("VOICE_LAB_DIR", text("voice-lab")),
        ("TTS_MODELS_DIR", text("voices")),
        ("DATA_DIR", text("data")),
    ]);
    let app = crate::app::App::build(Config::for_tests(&env)).unwrap();
    // The admins' connection «Касса», off: nothing connects in a test.
    let input: McpServerInput = serde_json::from_value(json!({
        "title": "Касса", "transport": "http", "url": "https://cash.example.invalid/mcp", "adminOnly": true,
        "enabled": false, "apps": true
    }))
    .unwrap();
    let cash = app.mcp.add(&input, None).unwrap();
    assert!(cash.apps && cash.admin_only);
    let app_of = |id: &str, right: String| {
        json!({
            "schema": 1, "id": id, "version": "1.0.0", "title": id, "api": "^2",
            "runs": ["pc", "station", "stationServer"],
            "permissions": [right],
            "contributes": { "panel": { "calls": ["today"], "cards": [{ "id": "sales", "function": "today" }] } }
        })
    };
    let code = "export function today() { return { big: { value: \"12 400\" } }; }";
    let packages = dir.path().join("packages");
    write_package(&packages, &app_of("p-0000000000a1", format!("call:mcp/{}", cash.id)), Some(code));
    write_package(&packages, &app_of("p-0000000000b2", "call:files/person/u-cook".into()), Some(code));
    write_package(&packages, &app_of("p-0000000000c3", "call:system/notify".into()), Some(code));
    app.plugins.rescan();
    for id in ["p-0000000000a1", "p-0000000000b2", "p-0000000000c3"] {
        app.plugins.enable(id, None).await.unwrap();
    }
    let person =
        |id: &str, name: &str, role: Role| Caller::local(app.clone(), Some(user_principal(id, name, role, None)));
    let admin = || person("u-admin", "Администратор", Role::Admin);
    let cook = || person("u-cook", "Повар", Role::Member);
    let barista = || person("u-barista", "Бариста", Role::Member);
    let parts = |caller: Caller| {
        let app = app.clone();
        async move {
            let answer = panel_parts(Uses::of(&app), Uses::of(&app), caller).await.unwrap().1;
            let mut ids: Vec<String> = answer["parts"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|part| part["id"].as_str().map(str::to_string))
                .filter(|id| id.starts_with("p-00000000"))
                .collect();
            ids.sort();
            ids
        }
    };
    assert_eq!(parts(admin()).await, ["p-0000000000a1", "p-0000000000c3"]);
    assert_eq!(parts(cook()).await, ["p-0000000000b2", "p-0000000000c3"]);
    assert_eq!(parts(barista()).await, ["p-0000000000c3"]);
    let call = |caller: Caller, id: &str| {
        let app = app.clone();
        let id = id.to_string();
        async move { status(panel_call(Uses::of(&app), caller, Path((id, "today".into())), Body(json!({}))).await) }
    };
    assert_eq!(call(barista(), "p-0000000000a1").await, StatusCode::FORBIDDEN, "the admins' connection");
    assert_eq!(call(barista(), "p-0000000000b2").await, StatusCode::FORBIDDEN, "the cook's own folder");
    assert_eq!(call(admin(), "p-0000000000b2").await, StatusCode::FORBIDDEN, "an admin is not the cook");
    assert_eq!(call(admin(), "p-0000000000a1").await, StatusCode::OK);
    assert_eq!(call(cook(), "p-0000000000b2").await, StatusCode::OK);
    assert_eq!(call(barista(), "p-0000000000c3").await, StatusCode::OK);
    // The list: a member does not see the apps outside; an admin sees every package to manage it.
    let listed = |caller: Caller| {
        let app = app.clone();
        async move {
            let view = list(Uses::of(&app), Uses::of(&app), caller).await.unwrap().1;
            let mut ids: Vec<String> = view
                .packages
                .iter()
                .map(|package| package.id.clone())
                .filter(|id| id.starts_with("p-00000000"))
                .collect();
            ids.sort();
            ids
        }
    };
    assert_eq!(listed(barista()).await, ["p-0000000000c3"]);
    assert_eq!(listed(admin()).await.len(), 3);
    assert_eq!(status(one(Uses::of(&app), barista(), Path("p-0000000000a1".into())).await), StatusCode::NOT_FOUND);
    // The connection no longer for admins only: everyone's.
    let open: McpServerInput = serde_json::from_value(json!({ "adminOnly": false })).unwrap();
    app.mcp.update(&cash.id, &open, None).unwrap();
    assert_eq!(call(barista(), "p-0000000000a1").await, StatusCode::OK);
}

/// docs/plans/app-places.md, «A count on the row»: an app says how many new things wait in it, for everyone or for one
/// person. A person's own count is in their parts alone; a zero is kept, an app that never counted has no count.
#[tokio::test]
async fn an_apps_count_is_in_its_part_and_one_persons_in_nobody_elses() {
    use crate::plugins::registry::tests::write_package;
    use crate::plugins::runtime::CallKind;
    let dir = tempfile::tempdir().unwrap();
    let text = |sub: &str| dir.path().join(sub).to_string_lossy().into_owned();
    let env = Env::from_pairs([
        ("STATE_DIR", String::new()),
        ("PACKAGES_DIR", text("packages")),
        ("VOICE_LAB_DIR", text("voice-lab")),
        ("TTS_MODELS_DIR", text("voices")),
        ("DATA_DIR", text("data")),
    ]);
    let app = crate::app::App::build(Config::for_tests(&env)).unwrap();
    for id in ["u-cook", "u-barista"] {
        let person = |c: &rusqlite::Connection| {
            c.execute(
                "INSERT INTO users (id, name, role, status, created_at, updated_at) VALUES (?1, ?1, 'member', 'active', 'now', 'now')",
                [id],
            )
        };
        app.db.with(person).unwrap();
    }
    let manifest = |id: &str| {
        json!({
            "schema": 1, "id": id, "version": "1.0.0", "title": id, "api": "^2",
            "runs": ["pc", "station", "stationServer"], "permissions": [],
            "contributes": { "panel": { "calls": ["count"], "cards": [{ "id": "new", "function": "count" }] } }
        })
    };
    let code = "export function count({ value, person }) { host.badge(value, person ? { person } : {}); return {}; }";
    for id in ["p-0000000000a1", "p-0000000000b2"] {
        write_package(&dir.path().join("packages"), &manifest(id), Some(code));
    }
    app.plugins.rescan();
    for id in ["p-0000000000a1", "p-0000000000b2"] {
        app.plugins.enable(id, None).await.unwrap();
    }
    let person = |id: &str| Caller::local(app.clone(), Some(user_principal(id, id, Role::Member, None)));
    let shared = || Caller::local(app.clone(), Some(household_principal(Role::Member, None)));
    let badge = |caller: Caller, id: &'static str| {
        let app = app.clone();
        async move {
            let answer = panel_parts(Uses::of(&app), Uses::of(&app), caller).await.unwrap().1;
            answer["parts"].as_array().unwrap().iter().find(|part| part["id"] == json!(id)).unwrap()["badge"].clone()
        }
    };
    let count = |input: serde_json::Value| app.plugins.call("p-0000000000a1", "count", input, CallKind::Background);

    assert_eq!(badge(person("u-cook"), "p-0000000000a1").await, json!(null), "it never counted");
    count(json!({ "value": 5 })).await.unwrap();
    count(json!({ "value": 2, "person": "u-cook" })).await.unwrap();
    assert_eq!(badge(person("u-cook"), "p-0000000000a1").await, json!(2), "their own");
    assert_eq!(badge(person("u-barista"), "p-0000000000a1").await, json!(5), "everyone's");
    assert_eq!(badge(shared(), "p-0000000000a1").await, json!(5));
    assert_eq!(badge(shared(), "p-0000000000b2").await, json!(null), "another app's row is its own");
    count(json!({ "value": 0, "person": "u-cook" })).await.unwrap();
    assert_eq!(badge(person("u-cook"), "p-0000000000a1").await, json!(0), "nothing new for them, and it counts");
    assert!(count(json!({ "value": 1, "person": "u-stranger" })).await.is_err());

    // Taken away with the app: put back, it has counted nothing yet.
    app.plugins.forget("p-0000000000a1").await.unwrap();
    assert_eq!(app.plugins.badge_of("p-0000000000a1", &household_principal(Role::Member, None)), None);
}

/// docs/plans/widgets-apps.md, stage 6: an app's HTML window is served to the panel's frame without a key, under a
/// content policy of no network, the storage and the helper first in its head; only for the version on, with its
/// file, at home or to a paired phone over its line. The page reaches the app's own calls only, and a person outside
/// the app's audience gets no window.
#[tokio::test]
async fn an_app_window_has_no_network_and_reaches_only_its_own_functions() {
    use crate::mcp::mcp_service::McpServerInput;
    use crate::plugins::registry::tests::write_package;
    use axum::extract::ConnectInfo;
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let dir = tempfile::tempdir().unwrap();
    let text = |sub: &str| dir.path().join(sub).to_string_lossy().into_owned();
    let env = Env::from_pairs([
        ("STATE_DIR", String::new()),
        ("PACKAGES_DIR", text("packages")),
        ("VOICE_LAB_DIR", text("voice-lab")),
        ("TTS_MODELS_DIR", text("voices")),
        ("DATA_DIR", text("data")),
    ]);
    let app = crate::app::App::build(Config::for_tests(&env)).unwrap();
    let input: McpServerInput = serde_json::from_value(json!({
        "title": "Касса", "transport": "http", "url": "https://cash.example.invalid/mcp", "adminOnly": true,
        "enabled": false, "apps": true
    }))
    .unwrap();
    let cash = app.mcp.add(&input, None).unwrap();
    let windowed = |id: &str, rights: serde_json::Value| {
        json!({
            "schema": 1, "id": id, "version": "1.0.0", "title": "Дела", "api": "^2",
            "runs": ["pc", "station", "stationServer"], "permissions": rights,
            "contributes": { "panel": { "calls": ["list"], "window": { "tile": { "size": "large" } } } }
        })
    };
    let code = "export function list() { return { chores: [] }; } export function other() { return 1; }";
    let packages = dir.path().join("packages");
    let (tally, till) = ("p-0000000000d4", "p-0000000000e5");
    let page = "<!doctype html><html><head><title>Дела</title></head><body><script>duowave.call('list')</script></body></html>";
    for (id, rights) in [(tally, json!([])), (till, json!([format!("call:mcp/{}", cash.id)]))] {
        let folder = write_package(&packages, &windowed(id, rights), Some(code));
        std::fs::write(folder.join("window.html"), page).unwrap();
    }
    app.plugins.rescan();
    for id in [tally, till] {
        app.plugins.enable(id, None).await.unwrap();
    }
    let router = crate::app::router(app.clone());
    let get = |uri: String, from: [u8; 4]| {
        let router = router.clone();
        async move {
            let mut request = axum::http::Request::builder().uri(uri).body(axum::body::Body::empty()).unwrap();
            request.extensions_mut().insert(ConnectInfo(std::net::SocketAddr::from((from, 5000))));
            let response = router.oneshot(request).await.unwrap();
            let (status, headers) = (response.status(), response.headers().clone());
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            (status, headers, String::from_utf8_lossy(&bytes).into_owned())
        }
    };
    let home = [127, 0, 0, 1];
    let (code, headers, served) = get(format!("/app-window/{tally}/1.0.0"), home).await;
    assert_eq!(code, StatusCode::OK, "{served}");
    assert_eq!(headers[header::CONTENT_TYPE], "text/html; charset=utf-8");
    let policy = headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap().to_string();
    assert_eq!(headers["connection-allowlist"], "(response-origin)");
    for directive in
        ["sandbox allow-scripts allow-forms", "default-src 'none'", "connect-src 'none'", "frame-src 'none'"]
    {
        assert!(policy.split("; ").any(|said| said == directive), "{directive} in {policy}");
    }
    let scripts = policy.split("; ").find_map(|said| said.strip_prefix("script-src ")).unwrap();
    let hashes: Vec<&str> = scripts.split(' ').collect();
    assert!(hashes.len() == 3 && hashes.iter().all(|hash| hash.starts_with("'sha256-")), "{scripts}");
    let head = served.split("<head>").nth(1).unwrap();
    assert!(head.starts_with("<script>(function(){function S()"), "the room's script first: {head}");
    assert!(
        head.contains("window.duowave=duowave") && head.find("window.duowave").unwrap() < head.find("<title>").unwrap()
    );
    for uri in [format!("/app-window/{tally}/0.9.0"), "/app-window/p-0000000000ff/1.0.0".to_string()] {
        assert_eq!(get(uri.clone(), home).await.0, StatusCode::NOT_FOUND, "{uri}");
    }
    assert_eq!(get(format!("/app-window/{tally}/1.0.0"), [8, 8, 8, 8]).await.0, StatusCode::NOT_FOUND, "outside");
    // A paired phone over its line from outside (its panel in the app, docs/plans/self-host-phone-spec.md, 10.4): the
    // panel answers it there, so its windows open too.
    let phone = |uri: String| {
        let router = router.clone();
        async move {
            let mut request = axum::http::Request::builder().uri(uri).body(axum::body::Body::empty()).unwrap();
            request.extensions_mut().insert(ConnectInfo(std::net::SocketAddr::from(([0, 0, 0, 0], 0))));
            let principal = user_principal("u-1", "Маша", Role::Member, None);
            let origin =
                crate::platform::http::UpOrigin { entry: "phone-1".into(), principal, near: false, phone: true };
            request.extensions_mut().insert(origin);
            router.oneshot(request).await.unwrap().status()
        }
    };
    assert_eq!(phone(format!("/app-window/{tally}/1.0.0")).await, StatusCode::OK, "a phone over its line");
    std::fs::remove_file(packages.join(till).join("1.0.0/window.html")).unwrap();
    assert_eq!(get(format!("/app-window/{till}/1.0.0"), home).await.0, StatusCode::NOT_FOUND, "no file");
    app.plugins.disable(tally, None).await.unwrap();
    assert_eq!(get(format!("/app-window/{tally}/1.0.0"), home).await.0, StatusCode::NOT_FOUND, "off");
    app.plugins.enable(tally, None).await.unwrap();
    std::fs::write(packages.join(till).join("1.0.0/window.html"), page).unwrap();

    // Its calls: only those it lists; a person outside its audience gets neither the window nor the call.
    let person =
        |id: &str, name: &str, role: Role| Caller::local(app.clone(), Some(user_principal(id, name, role, None)));
    let call = |caller: Caller, id: &str, function: &str| {
        let app = app.clone();
        let (id, function) = (id.to_string(), function.to_string());
        async move { status(panel_call(Uses::of(&app), caller, Path((id, function)), Body(json!({}))).await) }
    };
    let barista = || person("u-barista", "Бариста", Role::Member);
    assert_eq!(call(barista(), tally, "list").await, StatusCode::OK);
    assert_eq!(call(barista(), tally, "other").await, StatusCode::FORBIDDEN, "not among its calls");
    assert_eq!(call(barista(), till, "list").await, StatusCode::FORBIDDEN, "the admins' connection");
    let answer = panel_parts(Uses::of(&app), Uses::of(&app), barista()).await.unwrap().1;
    let windows: Vec<&str> = answer["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|part| part.get("window").is_some())
        .filter_map(|part| part["id"].as_str())
        .collect();
    assert_eq!(windows, [tally]);
    let part = answer["parts"].as_array().unwrap().iter().find(|part| part["id"] == tally).unwrap();
    assert_eq!(part["window"]["page"], format!("/app-window/{tally}/1.0.0"));
}
