//! Access end to end (test/access.e2e-spec.ts): people, keys, the gate. Each test starts its own gateway on a free
//! port and signs in from scratch. What the Node test asked of routes not ported yet — the station's mode and the
//! debug API, the station socket — is asked of the access routes that check the same rights (the household for
//! station.view, the journal for journal.view); the station socket's step waits for the uniproxy.
//!
//! test/access.e2e-spec.ts, the Node original, is removed from the tree: git tag `node-gateway-last`.

mod support;

use reqwest::StatusCode;
use serde_json::{json, Value};
use support::{bearer, message, send, status, until, Gateway};

/// The Node test's environment, without what DATA_DIR already moves.
const ENV: &[(&str, &str)] = &[
    ("UNIPROXY_MODE", "gateway"),
    ("DEBUG_API_ENABLED", "true"),
    ("STATION_PAIRING", "tofu"),
    ("ALLOWED_HOSTS", "gateway.example.org"),
];

const TUNNEL: &[(&str, &str)] = &[("cf-connecting-ip", "203.0.113.7"), ("cf-ray", "8f00000000000000-WAW")];

fn through_tunnel(request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    TUNNEL.iter().fold(request, |request, (name, value)| request.header(*name, *value))
}

/// The first-run setup from this computer: the admin's token.
async fn setup(gateway: &Gateway, password: &str) -> String {
    let setup = message(gateway.post("/api/v1/auth/setup").json(&json!({ "password": password })), StatusCode::CREATED);
    setup.await["token"].as_str().expect("a token").to_string()
}

async fn person_id(gateway: &Gateway, admin: &str, name: &str) -> String {
    let people = message(gateway.get("/api/v1/users").signed(admin), StatusCode::OK).await;
    people.as_array().unwrap().iter().find(|person| person["name"] == name).expect("the person")["id"]
        .as_str()
        .unwrap()
        .to_string()
}

trait Signed {
    fn signed(self, token: &str) -> Self;
}

impl Signed for reqwest::RequestBuilder {
    fn signed(self, token: &str) -> Self {
        let (name, value) = bearer(token);
        self.header(name, value)
    }
}

#[tokio::test]
async fn makes_the_first_password_the_admin_once_from_this_computer_without_a_code() {
    let gateway = Gateway::start(ENV).await;
    assert_eq!(
        message(gateway.get("/api/v1/auth/state"), StatusCode::OK).await,
        json!({
            "configured": false,
            "accounts": 0,
            "needsCode": false,
            "station": cfg!(feature = "station"),
            "windowOnly": false
        })
    );
    assert_eq!(
        status(gateway.post("/api/v1/auth/setup").json(&json!({"password": "short"}))).await,
        StatusCode::BAD_REQUEST
    );
    let setup =
        message(gateway.post("/api/v1/auth/setup").json(&json!({"password": "admin-password-1"})), StatusCode::CREATED)
            .await;
    let admin = setup["token"].as_str().unwrap();
    assert_eq!(setup["user"]["name"], "admin");
    assert_eq!(setup["user"]["role"], "admin");
    assert_eq!(setup["user"]["canSignIn"], true);
    assert_eq!(
        status(gateway.post("/api/v1/auth/setup").json(&json!({"password": "another-password"}))).await,
        StatusCode::FORBIDDEN
    );
    let me = message(gateway.get("/api/v1/auth/me").signed(admin), StatusCode::OK).await;
    let permissions: Vec<&str> = me["permissions"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    for permission in ["users.manage", "models.manage", "stations.manage"] {
        assert!(permissions.contains(&permission), "{permission} in {permissions:?}");
    }
    assert_eq!((me["kind"].as_str(), me["role"].as_str()), (Some("user"), Some("admin")));
    assert_eq!(
        message(gateway.get("/api/v1/auth/state"), StatusCode::OK).await,
        json!({
            "configured": true,
            "accounts": 1,
            "needsCode": false,
            "station": cfg!(feature = "station"),
            "windowOnly": false
        })
    );
}

#[tokio::test]
async fn gives_a_station_the_scripts_for_sdelayu_sam_as_plain_sh_by_the_address_it_asked_connecting_stays_the_admins() {
    let gateway = Gateway::start(ENV).await;
    let admin = setup(&gateway, "admin-password-1").await;
    let script = |host: &str| gateway.get("/station/connect.sh").header(reqwest::header::HOST, host);
    let connect = script("192.0.2.10").send().await.unwrap();
    assert_eq!(connect.status(), StatusCode::OK);
    assert!(connect.headers()["content-type"].to_str().unwrap().contains("text/plain"));
    let text = connect.text().await.unwrap();
    assert!(text.starts_with("#!/bin/sh"), "{text}");
    assert!(text.contains("voice.sh point 'ws://192.0.2.10/uni.ws' ''"), "{text}");
    let named = script("gateway.local:8080").send().await.unwrap().text().await.unwrap();
    assert!(named.contains("voice.sh point 'ws://gateway.local:8080/uni.ws' ''"), "{named}");
    let restore = gateway.get("/station/restore.sh").send().await.unwrap();
    assert_eq!(restore.status(), StatusCode::OK);
    assert!(restore.text().await.unwrap().contains("voice.sh drop"));
    let uninstall = gateway.get("/station/uninstall.sh").send().await.unwrap();
    assert_eq!(uninstall.status(), StatusCode::OK);
    assert!(uninstall.text().await.unwrap().contains("uninstall.sh [--keep-data]"));

    // Connecting one from the panel is a PC's (the station's own build has no SSH). Every request here stops at the
    // gate or at the check of what it asks: nothing reaches a station.
    if duowave::core::build::computer() {
        assert_eq!(status(gateway.get("/api/v1/stations/connect/discover")).await, StatusCode::UNAUTHORIZED);
        let connect = json!({"address": "192.0.2.23", "gateway": "192.0.2.10"});
        assert_eq!(status(gateway.post("/api/v1/stations/connect").json(&connect)).await, StatusCode::UNAUTHORIZED);
        let check =
            gateway.post("/api/v1/stations/connect/check").signed(&admin).json(&json!({"address": "not-an-address"}));
        assert_eq!(status(check).await, StatusCode::BAD_REQUEST);
        let injected = json!({"address": "192.0.2.23", "gateway": "x;reboot"});
        assert_eq!(
            status(gateway.post("/api/v1/stations/connect").signed(&admin).json(&injected)).await,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            status(gateway.get("/api/v1/stations/connect/jobs/none").signed(&admin)).await,
            StatusCode::NOT_FOUND
        );
    }
}

#[tokio::test]
async fn closes_every_route_that_does_not_say_otherwise_and_opens_the_stations_own() {
    let gateway = Gateway::start(ENV).await;
    let content = gateway.dir.path().join("content");
    std::fs::create_dir_all(content.join("music")).unwrap();
    std::fs::create_dir_all(content.join("messages")).unwrap();
    std::fs::write(content.join("music/song.mp3"), [1u8; 1024]).unwrap();
    std::fs::write(content.join("messages/voice_мама.ogg"), [2u8; 1024]).unwrap();
    let admin = setup(&gateway, "admin-password-1").await;
    let mut closed = vec![
        "/api/v1/users",
        "/api/v1/auth/me",
        "/api/v1/access/catalog",
        "/api/v1/household",
        "/api/v1/api-keys",
        "/api/v1/audit",
        "/api/v1/requests",
        "/api/v1/live",
        "/api/v1/connectors",
        "/api/v1/stations",
    ];
    if duowave::core::build::computer() {
        closed.push("/calls/status");
        // Stage 10 of docs/plans/one-interface.md: the app's login item, the agent's machine, its logs and its rights.
        closed.extend(["/api/v1/desktop/autostart", "/api/v1/own-agent/machine", "/api/v1/own-agent/log"]);
        closed.push("/api/v1/own-agent/rights");
    }
    for path in closed {
        let (code, body) = send(gateway.get(path)).await;
        assert_eq!(code, StatusCode::UNAUTHORIZED, "{path}");
        assert_eq!(body["message"], "Нужно войти.");
        assert_eq!(body["path"], path);
    }
    // The station's own: its connectivity check and our content for its player.
    let check = gateway.get("/generate_204").send().await.unwrap();
    assert_eq!(check.status(), StatusCode::NO_CONTENT);
    let song = gateway.get("/media/music/song.mp3").send().await.unwrap();
    assert_eq!(song.status(), StatusCode::OK);
    assert_eq!(song.bytes().await.unwrap().len(), 1024);
    // The family's voice messages are not served, whoever asks.
    let message = gateway.get("/media/messages/voice_%D0%BC%D0%B0%D0%BC%D0%B0.ogg").signed(&admin);
    assert_eq!(status(message).await, StatusCode::NOT_FOUND);
    // Open to all: the panel's first question, health, the panel's files.
    assert_eq!(status(gateway.get("/api/v1/auth/state")).await, StatusCode::OK);
    assert_eq!(status(gateway.get("/health")).await, StatusCode::OK);
    // The bare address leads to the panel.
    let plain =
        duowave::utils::http::client_builder().redirect(reqwest::redirect::Policy::none()).no_proxy().build().unwrap();
    let root = plain.get(gateway.url("/")).send().await.unwrap();
    assert_eq!(root.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(root.headers()["location"], "/panel");
    let (panel, body) = send(gateway.get("/panel/people")).await;
    assert!(
        panel == StatusCode::OK
            || (panel == StatusCode::NOT_FOUND && body["message"].as_str().unwrap().contains("not built")),
        "{panel} {body}"
    );
    // A path that exists with another method is no route either, as Express said.
    let (code, body) = send(gateway.get("/api/v1/auth/login")).await;
    assert_eq!((code, body["message"].as_str()), (StatusCode::NOT_FOUND, Some("Cannot GET /api/v1/auth/login")));
}

#[tokio::test]
async fn gives_each_role_what_it_may_do_and_ends_a_persons_sessions_when_their_rights_change() {
    let gateway = Gateway::start(ENV).await;
    let admin = setup(&gateway, "admin-password-1").await;
    let add = |body: Value| gateway.post("/api/v1/users").signed(&admin).json(&body);
    assert_eq!(
        status(add(json!({"name": "Аня", "password": "anya-password", "role": "member"}))).await,
        StatusCode::CREATED
    );
    assert_eq!(status(add(json!({"name": "аня", "password": "other-password"}))).await, StatusCode::BAD_REQUEST);
    // With two people, the login asks who.
    assert_eq!(
        status(gateway.post("/api/v1/auth/login").json(&json!({"password": "anya-password"}))).await,
        StatusCode::UNAUTHORIZED
    );
    let anya = message(
        gateway.post("/api/v1/auth/login").json(&json!({"name": "Аня", "password": "anya-password"})),
        StatusCode::OK,
    )
    .await;
    assert_eq!(anya["user"]["role"], "member");
    let token = anya["token"].as_str().unwrap();
    // A member sees the station (station.view) but changes nothing of the house and reads no journal.
    assert_eq!(status(gateway.get("/api/v1/household").signed(token)).await, StatusCode::OK);
    assert_eq!(status(gateway.get("/api/v1/connectors").signed(token)).await, StatusCode::OK);
    let (code, body) = send(gateway.put("/api/v1/household").signed(token).json(&json!({"role": "guest"}))).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    assert_eq!(body["message"], "Нет права: добавлять людей, менять их роли, права и ключи доступа.");
    assert_eq!(status(gateway.get("/api/v1/users").signed(token)).await, StatusCode::FORBIDDEN);
    assert_eq!(status(gateway.get("/api/v1/requests").signed(token)).await, StatusCode::FORBIDDEN);

    let id = person_id(&gateway, &admin, "Аня").await;
    let change = json!({"role": "guest", "restrictions": {"deny": ["use:music", "use:nonsense"]}});
    assert_eq!(
        status(gateway.patch(&format!("/api/v1/users/{id}")).signed(&admin).json(&change)).await,
        StatusCode::OK
    );
    assert_eq!(status(gateway.get("/api/v1/auth/me").signed(token)).await, StatusCode::UNAUTHORIZED);
    let people = message(gateway.get("/api/v1/users").signed(&admin), StatusCode::OK).await;
    let updated = people.as_array().unwrap().iter().find(|person| person["id"] == id.as_str()).unwrap().clone();
    assert_eq!((updated["role"].as_str(), &updated["restrictions"]), (Some("guest"), &json!({"deny": ["use:music"]})));

    // A profile without a password is somebody the station knows, not an account.
    let kid = message(add(json!({"name": "Миша", "role": "guest"})), StatusCode::CREATED).await;
    assert_eq!(kid["canSignIn"], false);
    assert_eq!(status(add(json!({"name": "Без пароля", "role": "admin"}))).await, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn keeps_an_admin_the_last_one_can_be_neither_demoted_nor_removed() {
    let gateway = Gateway::start(ENV).await;
    let admin = setup(&gateway, "admin-password-1").await;
    let id = person_id(&gateway, &admin, "admin").await;
    let (code, body) =
        send(gateway.patch(&format!("/api/v1/users/{id}")).signed(&admin).json(&json!({"role": "member"}))).await;
    assert_eq!(
        (code, body["message"].as_str()),
        (StatusCode::BAD_REQUEST, Some("Это последний администратор: сначала назначьте другого."))
    );
    assert_eq!(status(gateway.delete(&format!("/api/v1/users/{id}")).signed(&admin)).await, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn changes_ones_own_password_the_old_sessions_end_the_caller_gets_a_new_token() {
    let gateway = Gateway::start(ENV).await;
    let admin = setup(&gateway, "admin-password-1").await;
    let change = |current: &str| {
        gateway
            .put("/api/v1/auth/password")
            .signed(&admin)
            .json(&json!({"current": current, "next": "admin-password-2"}))
    };
    assert_eq!(status(change("wrong")).await, StatusCode::BAD_REQUEST);
    let fresh = message(change("admin-password-1"), StatusCode::OK).await["token"].as_str().unwrap().to_string();
    assert_eq!(status(gateway.get("/api/v1/auth/me").signed(&admin)).await, StatusCode::UNAUTHORIZED);
    assert_eq!(status(gateway.get("/api/v1/auth/me").signed(&fresh)).await, StatusCode::OK);
    // «Выйти везде» ends this session too.
    let (code, body) = send(gateway.post("/api/v1/auth/logout-everywhere").signed(&fresh)).await;
    assert_eq!((code, body), (StatusCode::NO_CONTENT, Value::Null));
    assert_eq!(status(gateway.get("/api/v1/auth/me").signed(&fresh)).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn gives_a_script_or_an_agent_a_key_with_exactly_its_rights_shown_once_revocable() {
    let gateway = Gateway::start(ENV).await;
    let admin = setup(&gateway, "admin-password-1").await;
    let created = message(
        gateway.post("/api/v1/api-keys").signed(&admin).json(&json!({"name": "OpenClaw", "grants": ["station.view"]})),
        StatusCode::CREATED,
    )
    .await;
    let secret = created["secret"].as_str().unwrap();
    assert!(secret.starts_with("vgw_"), "{secret}");
    assert_eq!(status(gateway.get("/api/v1/household").signed(secret)).await, StatusCode::OK);
    assert_eq!(
        status(gateway.put("/api/v1/household").signed(secret).json(&json!({"role": "guest"}))).await,
        StatusCode::FORBIDDEN
    );
    let me = message(gateway.get("/api/v1/auth/me").signed(secret), StatusCode::OK).await;
    assert_eq!(
        me,
        json!({"id": created["key"]["id"], "kind": "apiKey", "name": "OpenClaw", "permissions": ["station.view"]})
    );
    assert_eq!(
        status(gateway.post("/api/v1/auth/logout-everywhere").signed(secret)).await,
        StatusCode::FORBIDDEN,
        "for people, not for keys"
    );
    let listed = message(gateway.get("/api/v1/api-keys").signed(&admin), StatusCode::OK).await;
    assert!(!listed.to_string().contains(secret));
    let id = created["key"]["id"].as_str().unwrap();
    assert_eq!(status(gateway.delete(&format!("/api/v1/api-keys/{id}")).signed(&admin)).await, StatusCode::NO_CONTENT);
    assert_eq!(status(gateway.get("/api/v1/household").signed(secret)).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn answers_nothing_that_needs_a_sign_in_from_outside_the_home_without_panel_remote() {
    let gateway = Gateway::start(ENV).await;
    let admin = setup(&gateway, "admin-password-1").await;
    let (code, body) = send(through_tunnel(gateway.get("/api/v1/auth/me").signed(&admin))).await;
    assert_eq!(
        (code, body["message"].as_str()),
        (StatusCode::FORBIDDEN, Some("Пульт вне дома выключен (PANEL_REMOTE)."))
    );
    let login = gateway.post("/api/v1/auth/login").json(&json!({"password": "admin-password-1"}));
    assert_eq!(status(through_tunnel(login)).await, StatusCode::FORBIDDEN);
    let setup = gateway.post("/api/v1/auth/setup").json(&json!({"password": "admin-password-1"}));
    assert_eq!(status(through_tunnel(setup)).await, StatusCode::FORBIDDEN, "the first run only from home");
    // Health from outside says only that the gateway is up.
    assert_eq!(message(through_tunnel(gateway.get("/health")), StatusCode::OK).await, json!({"status": "ok"}));
    assert_eq!(message(gateway.get("/health"), StatusCode::OK).await["mode"], "gateway");
}

#[tokio::test]
async fn answers_its_own_names_only_and_says_what_every_response_is() {
    let gateway = Gateway::start(ENV).await;
    let host = |name: &str| gateway.get("/health").header(reqwest::header::HOST, name);
    assert_eq!(status(host("evil.example.com")).await, StatusCode::MISDIRECTED_REQUEST);
    assert_eq!(status(host("gateway.example.org")).await, StatusCode::OK);
    assert_eq!(status(host("mac-mini.local:3000")).await, StatusCode::OK);
    let health = gateway.get("/health").send().await.unwrap();
    assert_eq!(health.headers()["x-content-type-options"], "nosniff");
    // Framed only by itself: the helper's windows of the station are the panel again (docs/plans/desk.md, stage 4).
    assert_eq!(health.headers()["x-frame-options"], "SAMEORIGIN");
}

#[tokio::test]
async fn keeps_who_changed_what() {
    let gateway = Gateway::start(ENV).await;
    let admin = setup(&gateway, "admin-password-1").await;
    let anya = json!({"name": "Аня", "password": "anya-password"});
    assert_eq!(status(gateway.post("/api/v1/users").signed(&admin).json(&anya)).await, StatusCode::CREATED);
    let id = person_id(&gateway, &admin, "Аня").await;
    let change =
        gateway.patch(&format!("/api/v1/users/{id}")).signed(&admin).json(&json!({"profile": {"color": "#112233"}}));
    assert_eq!(status(change).await, StatusCode::OK);
    let key = message(
        gateway.post("/api/v1/api-keys").signed(&admin).json(&json!({"name": "curl", "grants": ["station.view"]})),
        StatusCode::CREATED,
    )
    .await;
    let revoke = gateway.delete(&format!("/api/v1/api-keys/{}", key["key"]["id"].as_str().unwrap())).signed(&admin);
    assert_eq!(status(revoke).await, StatusCode::NO_CONTENT);
    let wrong = gateway.post("/api/v1/auth/login").json(&json!({"name": "Аня", "password": "wrong-password"}));
    assert_eq!(status(wrong).await, StatusCode::UNAUTHORIZED);

    let audit = &gateway.app.access.audit;
    let expected = ["user.created", "user.updated", "apiKey.created", "apiKey.revoked", "auth.login", "auth.failed"];
    let all_written = || {
        let actions: Vec<String> = audit.recent(100).unwrap().into_iter().map(|entry| entry.action).collect();
        expected.iter().all(|action| actions.iter().any(|written| written == action))
    };
    assert!(until(2000, all_written).await, "the audit log follows the bus");
    let entries = message(gateway.get("/api/v1/audit?limit=50").signed(&admin), StatusCode::OK).await;
    let entries = entries.as_array().unwrap();
    let updated = entries.iter().find(|entry| entry["action"] == "user.updated").unwrap();
    assert_eq!(updated["actor"]["name"], "admin");
    assert_eq!(updated["details"]["changes"], json!(["profile"]));
    let failed = entries.iter().find(|entry| entry["action"] == "auth.failed").unwrap();
    assert_eq!((failed["actor"].clone(), failed["details"]["name"].as_str()), (Value::Null, Some("Аня")));
}

#[tokio::test]
async fn makes_a_source_wait_after_five_wrong_passwords_even_with_the_right_one() {
    let gateway = Gateway::start(ENV).await;
    setup(&gateway, "admin-password-2").await;
    for attempt in 0..5 {
        let wrong =
            gateway.post("/api/v1/auth/login").json(&json!({"name": "admin", "password": format!("wrong-{attempt}")}));
        assert_eq!(status(wrong).await, StatusCode::UNAUTHORIZED);
    }
    let right = gateway.post("/api/v1/auth/login").json(&json!({"name": "admin", "password": "admin-password-2"}));
    let (code, body) = send(right).await;
    assert_eq!(
        (code, body["message"].as_str()),
        (StatusCode::TOO_MANY_REQUESTS, Some("Слишком много попыток — подождите 15 мин."))
    );
}

#[tokio::test]
async fn lists_the_catalog_for_the_editors_and_sets_the_households_voice() {
    let gateway = Gateway::start(ENV).await;
    let admin = setup(&gateway, "admin-password-1").await;
    let catalog = message(gateway.get("/api/v1/access/catalog").signed(&admin), StatusCode::OK).await;
    let roles: Vec<&str> = catalog["roles"].as_array().unwrap().iter().filter_map(|role| role["id"].as_str()).collect();
    assert_eq!(roles, ["admin", "member", "guest"]);
    assert_eq!(catalog["roles"][0]["grants"], json!(["*"]));
    assert_eq!(
        catalog["permissions"][0],
        json!({"id": "station.view", "title": "Смотреть колонку: состояние, сессии, маршруты, модели, характер"})
    );
    assert_eq!(
        catalog["capabilities"][0],
        json!({"id": "chat", "title": "Разговор, время, дата", "permission": "use:chat"})
    );
    let household = message(gateway.get("/api/v1/household").signed(&admin), StatusCode::OK).await;
    assert_eq!(household, json!({"role": "member", "restrictions": {}, "agent": "safe"}));
    let guest = message(
        gateway
            .put("/api/v1/household")
            .signed(&admin)
            .json(&json!({"role": "guest", "restrictions": {"allow": ["use:calls"]}})),
        StatusCode::OK,
    )
    .await;
    assert_eq!(guest, json!({"role": "guest", "restrictions": {"allow": ["use:calls"]}, "agent": "safe"}));
    assert_eq!(gateway.app.access.household.speaker(None).role, Some(duowave::core::identity::Role::Guest));
}

/// `/mcp/home` (docs/plans/own-agent.md, stage 1): an agent's key with the grants `agent.*` speaks MCP to the home:
/// its tools by its grants, its own task shown in «Работы» as begun outside. A key without them gets no tool, and a
/// call of a tool it was not given is refused in words.
#[tokio::test]
async fn an_agents_key_speaks_mcp_to_the_home_by_its_grants() {
    let gateway = Gateway::start(ENV).await;
    let admin = setup(&gateway, "admin-password-1").await;
    let key = |grants: Value| {
        let request = gateway.post("/api/v1/api-keys").signed(&admin);
        let request = request.json(&json!({"name": "Hermes", "grants": grants}));
        async move { message(request, StatusCode::CREATED).await["secret"].as_str().unwrap().to_string() }
    };
    let rpc = |secret: &str, id: u64, method: &str, params: Value| {
        let request = gateway.post("/mcp/home").signed(secret);
        let request = request.json(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        async move {
            let (code, body) = send(request).await;
            assert_eq!(code, StatusCode::OK, "{body}");
            body
        }
    };
    let agent = key(json!(["agent.say", "agent.ask", "agent.notify", "agent.desk"])).await;
    let begun = rpc(&agent, 1, "initialize", json!({"protocolVersion": "2025-06-18"})).await;
    assert_eq!(begun["result"]["serverInfo"]["name"], "duowave-home", "{begun}");
    let tools = rpc(&agent, 2, "tools/list", json!({})).await;
    let names: Vec<&str> =
        tools["result"]["tools"].as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap()).collect();
    // agent.desk also opens the desks' list of the home line; changing a desk is a taking agent's (agent.screen).
    assert_eq!(
        names,
        [
            "say",
            "ask_yes_no",
            "notify",
            "desk_card",
            "task_step",
            "task_plan",
            "marks_done",
            "task_place",
            "project_start",
            "project_way",
            "show_card",
            "ask_choice",
            "hear_file",
            "desks_list"
        ]
    );
    let card = json!({"name": "desk_card", "arguments": {"task": "t-1", "title": "Билеты в Казань", "line": "цены"}});
    let shown = rpc(&agent, 3, "tools/call", card).await;
    assert_eq!(
        (shown["result"]["content"][0]["text"].as_str(), shown["result"]["isError"].as_bool()),
        (Some("shown"), Some(false))
    );
    let mut found = None;
    for _ in 0..200 {
        let works = message(gateway.get("/api/v1/works").signed(&admin), StatusCode::OK).await;
        found = works.as_array().unwrap().iter().find(|work| work["title"] == "Билеты в Казань").cloned();
        if found.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let work = found.expect("the task in «Работы»");
    assert_eq!((work["kind"].as_str(), work["outside"].as_bool()), (Some("system"), Some(true)), "{work}");

    // A key with another right: no tools here, and a call is refused in words; no key, no answer.
    let viewer = key(json!(["station.view"])).await;
    let none = rpc(&viewer, 4, "tools/list", json!({})).await;
    assert_eq!(none["result"]["tools"], json!([]));
    let refused = rpc(&viewer, 5, "tools/call", json!({"name": "say", "arguments": {"text": "x"}})).await;
    assert_eq!(refused["result"]["isError"], true);
    assert!(refused["result"]["content"][0]["text"].as_str().unwrap().starts_with("У этого ключа нет права"));
    let bare = gateway.post("/mcp/home").json(&json!({"jsonrpc": "2.0", "id": 6, "method": "ping"}));
    assert_eq!(status(bare).await, StatusCode::UNAUTHORIZED);

    // A file an agent of another computer sends (agent_hears.rs) goes by its address, with no key; one that nobody gave
    // is no address. Its size is no reason to refuse it.
    let sent = gateway.put(&format!("/mcp/sound/{}", "0".repeat(48))).body(vec![0u8; 3 * 1024 * 1024]);
    let answer = sent.send().await.unwrap();
    assert_eq!(answer.status(), StatusCode::NOT_FOUND);
    assert!(answer.text().await.unwrap().starts_with("no such address"));
}

/// The desktop app's window key (docs/plans/onboarding-computer.md, part K): 64 hex digits, as the app makes it.
const WINDOW_KEY: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";

fn window_env() -> Vec<(&'static str, &'static str)> {
    let mut env = ENV.to_vec();
    env.push(("DUOWAVE_WINDOW_KEY", WINDOW_KEY));
    env
}

#[tokio::test]
async fn the_app_window_signs_in_as_the_owner_without_a_password_and_nothing_else_does() {
    let gateway = Gateway::start(&window_env()).await;
    let window = || gateway.post("/api/v1/auth/window").header("content-type", "application/json").body("{}");
    // No key, a wrong key, a forwarded or tunnelled request, a foreign page's origin: refused.
    assert_eq!(status(window()).await, StatusCode::FORBIDDEN);
    assert_eq!(status(window().header("x-duowave-window", "0".repeat(64))).await, StatusCode::FORBIDDEN);
    assert_eq!(
        status(window().header("x-duowave-window", WINDOW_KEY).header("x-forwarded-for", "192.168.1.20")).await,
        StatusCode::FORBIDDEN,
        "a proxy on this computer is not the app's window"
    );
    assert_eq!(status(through_tunnel(window().header("x-duowave-window", WINDOW_KEY))).await, StatusCode::FORBIDDEN);
    assert_eq!(
        status(window().header("x-duowave-window", WINDOW_KEY).header("origin", "http://evil.example.org")).await,
        StatusCode::FORBIDDEN
    );
    // The window itself: the owner, made now — an admin without a password.
    let first = message(window().header("x-duowave-window", WINDOW_KEY), StatusCode::OK).await;
    assert_eq!(first["fresh"], true);
    assert_eq!(first["user"]["role"], "admin");
    assert_eq!(first["user"]["canSignIn"], false, "no password yet");
    let owner = first["token"].as_str().unwrap().to_string();
    let me = message(gateway.get("/api/v1/auth/me").signed(&owner), StatusCode::OK).await;
    assert_eq!(me["role"], "admin");
    let state = message(gateway.get("/api/v1/auth/state"), StatusCode::OK).await;
    assert_eq!(
        (state["configured"].clone(), state["accounts"].clone(), state["windowOnly"].clone()),
        (json!(true), json!(0), json!(true))
    );
    // Again (a new start of the app): the same owner, not a new one; its own origin is fine.
    let again = message(
        window().header("x-duowave-window", WINDOW_KEY).header("origin", "http://127.0.0.1:7780"),
        StatusCode::OK,
    )
    .await;
    assert_eq!(again["fresh"], false);
    assert_eq!(again["user"]["id"], first["user"]["id"]);
    // Nobody signs in with a password, nor takes the first setup now.
    assert_eq!(
        status(gateway.post("/api/v1/auth/login").json(&json!({"password": "anything-at-all"}))).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        status(gateway.post("/api/v1/auth/setup").json(&json!({"password": "a-page-password-1"}))).await,
        StatusCode::FORBIDDEN
    );
    // The first password later, without a current one: then the phone signs in with it.
    let next = message(
        gateway.put("/api/v1/auth/password").signed(&owner).json(&json!({"next": "owner-password-1"})),
        StatusCode::OK,
    )
    .await;
    assert!(next["token"].as_str().is_some_and(|token| !token.is_empty()));
    let state = message(gateway.get("/api/v1/auth/state"), StatusCode::OK).await;
    assert_eq!((state["accounts"].clone(), state["windowOnly"].clone()), (json!(1), json!(false)));
    message(gateway.post("/api/v1/auth/login").json(&json!({"password": "owner-password-1"})), StatusCode::OK).await;
    // A second change needs the current password, as always.
    assert_eq!(
        status(
            gateway
                .put("/api/v1/auth/password")
                .signed(next["token"].as_str().unwrap())
                .json(&json!({"next": "owner-password-2"}))
        )
        .await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn without_the_apps_key_there_is_no_window_and_the_sign_in_takes_json_only() {
    let gateway = Gateway::start(ENV).await;
    let window = gateway.post("/api/v1/auth/window").header("content-type", "application/json").body("{}");
    assert_eq!(status(window.header("x-duowave-window", WINDOW_KEY)).await, StatusCode::FORBIDDEN);
    // A page of another site can post text/plain to 127.0.0.1 without asking: the first setup refuses it.
    let page = gateway
        .post("/api/v1/auth/setup")
        .header("content-type", "text/plain")
        .body(r#"{"password":"a-page-password-1"}"#);
    assert_eq!(status(page).await, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let state = message(gateway.get("/api/v1/auth/state"), StatusCode::OK).await;
    assert_eq!(state["configured"], false, "nobody was made");
    let login = gateway.post("/api/v1/auth/login").header("content-type", "text/plain").body(r#"{"password":"x"}"#);
    assert_eq!(status(login).await, StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

/// The stage's hand check of 11.12 (docs/reviews/2026-12-11-stage-hand-check.md, finding 9): «Сейчас» needed the right
/// to use the apps, so a person who may answer a work's question without it saw no answers. Now each person reads what
/// they may see and answer: a member who leads a project, without the right to the apps, reads its work's question with
/// its answers and answers it; a member with no claim on it reads nothing of it and taps nothing; the admin reads all.
#[tokio::test]
async fn the_feed_gives_each_person_the_works_they_may_see_and_answer() {
    use duowave::core::identity::principal::household_principal;
    use duowave::core::identity::roles::Role;
    use duowave::talk::asked::Kind;
    use duowave::talk::threads::{set_field, Field};
    use duowave::talk::works::{NewWork, Question, WorkResult, WorkState};
    use duowave::talk::{Activator, Origin};

    let gateway = Gateway::start(ENV).await;
    let admin = setup(&gateway, "admin-password-1").await;
    let mut tokens = Vec::new();
    for (name, password, deny) in
        [("Лена", "lena-password", json!(["use:plugins"])), ("Олег", "oleg-password", json!([]))]
    {
        let person = json!({ "name": name, "password": password, "role": "member" });
        assert_eq!(status(gateway.post("/api/v1/users").signed(&admin).json(&person)).await, StatusCode::CREATED);
        let id = person_id(&gateway, &admin, name).await;
        let change = json!({ "restrictions": { "deny": deny } });
        assert_eq!(
            status(gateway.patch(&format!("/api/v1/users/{id}")).signed(&admin).json(&change)).await,
            StatusCode::OK
        );
        let login = gateway.post("/api/v1/auth/login").json(&json!({ "name": name, "password": password }));
        tokens.push((id, message(login, StatusCode::OK).await["token"].as_str().unwrap().to_string()));
    }
    let [(lena_id, lena), (_, oleg)] = <[(String, String); 2]>::try_from(tokens).unwrap();
    // A project of the home led by Лена, and a work in it that asks once it ended; another outside any project.
    let chat = &gateway.app.chat;
    let cafe = chat.create_project(&household_principal(Role::Admin, None), "Кофейня").unwrap().id;
    set_field(chat.db(), &cafe, &Field::Leader(Some(format!("person:{lena_id}")))).unwrap();
    let asking = |thread: Option<&str>| {
        let works = gateway.app.talk.works();
        let work = works.create(NewWork {
            kind: duowave::talk::works::SYSTEM,
            face: None,
            executor: "system".into(),
            target: None,
            title: "Курс биткоина".into(),
            brief: "Проверь курс биткоина".into(),
            origin: Origin::computer(Activator::Text).in_thread(thread.map(str::to_string)),
            again: false,
        });
        let question = Question::new("Курс биткоина: готово. Рассказать подробнее?".into(), u64::MAX, Kind::More);
        let result = WorkResult { line: question.text.clone(), ..WorkResult::default() };
        works
            .update(&work.id, |work| {
                work.state = WorkState::Ready;
                work.result = Some(result);
                work.question = Some(question);
            })
            .unwrap()
            .id
    };
    let led = asking(Some(&cafe));
    let anyones = asking(None);
    let cards = |token: &str| {
        let request = gateway.get("/api/v1/client/now").signed(token);
        async move {
            let now = message(request, StatusCode::OK).await;
            let sections = now["sections"].as_array().cloned().unwrap_or_default();
            sections.iter().flat_map(|section| section["cards"].as_array().cloned().unwrap_or_default()).collect()
        }
    };
    let ids = |cards: &[Value]| cards.iter().map(|card| card["from"]["id"].as_str().unwrap().to_string()).collect();

    let lenas: Vec<Value> = cards(&lena).await;
    assert_eq!(ids(&lenas), vec![led.clone()], "her project's work; not one that needs the apps: {lenas:?}");
    let answers: Vec<&str> =
        lenas[0]["card"]["buttons"].as_array().unwrap().iter().filter_map(|button| button["text"].as_str()).collect();
    assert_eq!(answers, ["Подробнее", "Не надо"]);
    let tap = json!({ "card": format!("work:{led}"), "tap": "answer", "with": { "answer": "no" } });
    assert_eq!(status(gateway.post("/api/v1/client/tap").signed(&oleg).json(&tap)).await, StatusCode::NOT_FOUND);
    let said = message(gateway.post("/api/v1/client/tap").signed(&lena).json(&tap), StatusCode::OK).await;
    assert!(said["said"].as_str().is_some_and(|said| !said.is_empty()), "{said}");

    let olegs: Vec<Value> = cards(&oleg).await;
    assert_eq!(ids(&olegs), vec![anyones.clone()], "no claim on the project's work: {olegs:?}");
    let all: Vec<String> = ids(&cards(&admin).await);
    assert!(all.contains(&led) && all.contains(&anyones), "the admin reads all: {all:?}");
    gateway.stop().await;
}
