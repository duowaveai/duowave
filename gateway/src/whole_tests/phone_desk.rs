//! The desk as a phone draws it, over the whole gateway (docs/plans/phone-cards/README.md): the list of its widgets, a
//! card, a tap, a change, and the pictures of the cards.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::app::App;
use crate::bus::BusFolders;
use crate::client::{drawn_of, Client};
use crate::config::{Config, Env};
use crate::core::events::GatewayEvent;
use crate::core::identity::principal::{household_principal, user_principal};
use crate::core::identity::Role;
use crate::course;
use crate::platform::http::UpOrigin;
use crate::plugins::registry::tests::{manifest, write_package};

/// An app's id, as every package has it.
const APP: &str = "p-0c5a1d7e92b4";

/// The parts a phone names.
const PARTS: &str = "android/1.0; parts=big,cap,rows,items,feed,picture,buttons,look,say";

struct Home {
    app: Arc<App>,
    dir: tempfile::TempDir,
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    bytes: Vec<u8>,
}

impl Answer {
    fn header(&self, name: &str) -> &str {
        self.headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default()
    }

    /// What it answered, when it went well.
    fn message(&self) -> Value {
        assert_eq!(self.status, StatusCode::OK, "{}", String::from_utf8_lossy(&self.bytes));
        serde_json::from_slice::<Value>(&self.bytes).unwrap()["message"].clone()
    }
}

impl Home {
    fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let text = |sub: &str| dir.path().join(sub).to_string_lossy().into_owned();
        write_package(&dir.path().join("packages"), &manifest(APP, "1.0.0"), Some("export const x = 1;"));
        let env = [
            ("STATE_DIR", text("state")),
            ("DATA_DIR", text("data")),
            ("PACKAGES_DIR", text("packages")),
            ("DIALOG_PROVIDER", "echo".into()),
        ];
        let app = App::build(Config::for_tests(&Env::from_pairs(env))).unwrap();
        Home { app, dir }
    }

    /// A request as a person's phone sends it over its line, away from home.
    async fn phone(&self, role: Role, path: &str) -> Answer {
        self.over_the_line(role, Request::builder().uri(path).body(Body::empty()).unwrap()).await
    }

    async fn send(&self, role: Role, path: &str, body: Value) -> Answer {
        let request = Request::builder().method("POST").uri(path).header("content-type", "application/json");
        self.over_the_line(role, request.body(Body::from(body.to_string())).unwrap()).await
    }

    async fn over_the_line(&self, role: Role, request: Request<Body>) -> Answer {
        self.by(role, false, request).await
    }

    async fn by(&self, role: Role, near: bool, mut request: Request<Body>) -> Answer {
        request.headers_mut().insert("x-duowave-client", PARTS.parse().unwrap());
        request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([0, 0, 0, 0], 0))));
        let principal = user_principal("p-anya", "Аня", role, None);
        request.extensions_mut().insert(UpOrigin { entry: "phone-1".into(), principal, near, phone: true });
        self.answer(request).await
    }

    /// The same phone at home.
    async fn near(&self, role: Role, path: &str) -> Answer {
        self.by(role, true, Request::builder().uri(path).body(Body::empty()).unwrap()).await
    }

    async fn answer(&self, request: Request<Body>) -> Answer {
        let response = crate::app::router(self.app.clone()).oneshot(request).await.unwrap();
        let (status, headers) = (response.status(), response.headers().clone());
        let bytes = response.into_body().collect().await.unwrap().to_bytes().to_vec();
        Answer { status, headers, bytes }
    }

    fn write(&self, address: &str, write: impl FnOnce(&Path)) {
        let files = self.app.bus.files().unwrap();
        let path = files.places().spot(&crate::bus::address::Address::parse(address).unwrap()).unwrap().path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        write(&path);
    }

    fn client(&self) -> Client {
        let mut headers = HeaderMap::new();
        headers.insert("x-duowave-client", PARTS.parse().unwrap());
        Client::of(&headers, &self.app.bus)
    }
}

fn photo(side: u32) -> impl FnOnce(&Path) {
    move |path| image::RgbImage::from_pixel(side, side, image::Rgb([200, 90, 30])).save(path).unwrap()
}

#[tokio::test]
async fn a_picture_of_a_card_has_an_address_that_changes_with_the_file() {
    let home = Home::new();
    let own = |name: &str| format!("files/app/{APP}/{name}");
    home.write(&own("poster 1.png"), photo(300));
    home.write(&own("mark.png"), |path| {
        image::RgbaImage::from_pixel(64, 64, image::Rgba([0, 0, 0, 0])).save(path).unwrap()
    });
    home.write(&own("page.png"), |path| std::fs::write(path, "<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap());
    let card = json!({
        "look": { "picture": { "name": "poster 1.png" } },
        "items": [
            { "title": "Берег", "picture": { "name": "poster 1.png", "url": "https://example.com/other" } },
            { "title": "Обзор", "mark": { "name": "mark.png" } },
            { "title": "Нет файла", "picture": { "name": "gone.png", "url": "https://example.com/other" } },
        ],
    });
    let given = |card: &Value| drawn_of(card.clone(), &home.client(), Some(APP));
    let drawn = given(&card);
    let address = drawn["items"][0]["picture"]["url"].as_str().unwrap().to_string();
    assert!(address.starts_with(&format!("/api/v1/client/picture?app={APP}&name=poster+1.png&v=")), "{address}");
    assert_eq!(drawn["look"]["picture"]["url"], address.as_str());
    assert_eq!(
        drawn["items"][2]["picture"],
        json!({ "name": "gone.png" }),
        "no file, no address, and none of a card's own"
    );

    // Made small, kept for ever by its address; what is see-through stays so.
    let answer = home.phone(Role::Member, &format!("{address}&size=100")).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", String::from_utf8_lossy(&answer.bytes));
    assert_eq!(answer.header("content-type"), "image/jpeg");
    assert!(answer.header("cache-control").contains("immutable"), "{}", answer.header("cache-control"));
    assert_eq!(image::load_from_memory(&answer.bytes).unwrap().width(), 100);
    let mark = drawn["items"][1]["mark"]["url"].as_str().unwrap();
    assert_eq!(home.phone(Role::Member, &format!("{mark}&size=64")).await.header("content-type"), "image/png");

    // Written anew under its name: another address, and the old one is not for ever any more.
    home.write(&own("poster 1.png"), photo(310));
    assert_ne!(given(&card)["items"][0]["picture"]["url"], address.as_str());
    assert_eq!(home.phone(Role::Member, &address).await.header("cache-control"), "private, no-cache");

    let at = |name: &str| format!("/api/v1/client/picture?app={APP}&name={name}");
    assert_eq!(home.phone(Role::Member, &at("gone.png")).await.status, StatusCode::NOT_FOUND);
    assert_eq!(home.phone(Role::Member, &at("page.png")).await.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(home.phone(Role::Guest, &at("mark.png")).await.status, StatusCode::FORBIDDEN);
    assert_eq!(home.phone(Role::Member, "/api/v1/client/picture?name=mark.png").await.status, StatusCode::BAD_REQUEST);
}

/// A card asks for pictures of the home as the panel does: another's file, or one kept at home, stays closed.
#[tokio::test]
async fn a_picture_of_the_home_opens_by_the_rights_of_its_folder() {
    let home = Home::new();
    home.write("files/home/Photos/cat.png", photo(80));
    home.write("files/work/w-1/poster.png", photo(80));
    let at = |address: &str| format!("/api/v1/client/picture?address={address}");
    // «Фото» is not open away from home by itself: from afar there is no such file.
    assert_eq!(home.phone(Role::Admin, &at("files/home/Photos/cat.png")).await.status, StatusCode::NOT_FOUND);
    assert_eq!(home.near(Role::Admin, &at("files/home/Photos/cat.png")).await.status, StatusCode::OK);
    // A work's picture: the chat's.
    assert_eq!(home.phone(Role::Member, &at("files/work/w-1/poster.png")).await.status, StatusCode::OK);
    // An app with no link to «Фото» does not get it for the person either.
    let by_app = format!("{}&app={APP}", at("files/home/Photos/cat.png"));
    assert!(home.phone(Role::Admin, &by_app).await.status.is_client_error());
    assert!(home.dir.path().exists());
}

/// An app with cards, their data from its own functions.
const LIGHT: &str = "p-1a2b3c4d5e6f";
/// One of the admins only: it asks for another person's folder.
const COOKS: &str = "p-2b3c4d5e6f70";
/// One with a page of its own and its tile.
const PAGE: &str = "p-3c4d5e6f7081";

const LIGHT_CODE: &str = r#"
export function main() { return { big: "2", cap: "Горит", line: { points: [1, 2] }, look: { scene: "rain" } }; }
export function quiet() { return { empty: "Пока пусто" }; }
export function words() { return "не карточка"; }
export function flip(input) { return { card: { cap: `${input.id} ${input.on}` } }; }
export function note() { return { ok: true }; }
export function hidden() { return { cap: "never" }; }
"#;

impl Home {
    /// The home with its apps on.
    async fn with_apps() -> Home {
        let home = Home::new();
        let packages = home.dir.path().join("packages");
        let app = |id: &str, title: &str, rights: Value, panel: Value| {
            json!({ "schema": 1, "id": id, "version": "1.0.0", "title": title, "api": "^2",
                "runs": ["pc", "station", "stationServer"], "permissions": rights, "contributes": { "panel": panel } })
        };
        let cards = json!([
            { "id": "main", "function": "main", "title": "Лампы", "size": "large", "refreshS": 3 },
            { "id": "quiet", "function": "quiet" },
            { "id": "words", "function": "words" },
        ]);
        let calls = json!(["main", "quiet", "words", "flip", "note"]);
        let light = app(LIGHT, "Свет", json!([]), json!({ "calls": calls, "cards": cards }));
        write_package(&packages, &light, Some(LIGHT_CODE));
        let cooks = json!({ "calls": ["main"], "cards": [{ "id": "main", "function": "main" }] });
        let cooks = app(COOKS, "Кухня", json!(["call:files/person/u-cook"]), cooks);
        write_package(&packages, &cooks, Some("export function main() { return { cap: \"суп\" }; }"));
        let page = json!({ "calls": ["list"], "window": { "tile": { "size": "large" } } });
        let page = write_package(
            &packages,
            &app(PAGE, "Касса", json!([]), page),
            Some("export function list() { return {}; }"),
        );
        std::fs::write(page.join("window.html"), "<!doctype html><title>Касса</title><p>Касса</p>").unwrap();
        home.app.plugins.rescan();
        for id in [LIGHT, COOKS, PAGE] {
            home.app.plugins.enable(id, None).await.unwrap();
        }
        home
    }

    /// The person's own desk as the panel left it.
    fn lay(&self, layout: Value) {
        crate::talk::desks::rewrite(&self.app.db, "gateway:p-anya", |_| layout).unwrap();
    }

    fn layout(&self) -> Value {
        crate::talk::desks::kept(&self.app.db, "gateway:p-anya").unwrap().unwrap().0
    }
}

fn card_of(app: &str, id: &str) -> String {
    format!("package.{app}.card.{id}")
}

fn keys(list: &Value) -> Vec<&str> {
    list["widgets"].as_array().unwrap().iter().map(|widget| widget["key"].as_str().unwrap()).collect()
}

fn one<'a>(list: &'a Value, key: &str) -> &'a Value {
    let widgets = list["widgets"].as_array().unwrap();
    widgets.iter().find(|widget| widget["key"] == key).unwrap_or_else(|| panic!("no {key} in {list}"))
}

/// A desk with an app's card, another's page and a card this person may not see.
fn laid() -> Value {
    let (main, cooks, page) = (card_of(LIGHT, "main"), card_of(COOKS, "main"), format!("package.{PAGE}.window"));
    json!({ "v": 1, "start": 2, "hidden": ["core.timers"], "added": [page, cooks, main], "places": {}, "order": [],
        "cells": {
            "core.hub": { "col": 0, "row": 0, "size": "large" },
            main: { "col": 4, "row": 0, "size": "wide" },
            page: { "col": 8, "row": 0, "size": "large" },
        } })
}

#[tokio::test]
async fn a_phone_reads_the_list_of_the_desk() {
    let home = Home::with_apps().await;
    let hello = home.phone(Role::Member, "/api/v1/client/hello").await.message();
    assert!(hello["can"].as_array().unwrap().contains(&json!("desk")), "{hello}");
    let (main, page) = (card_of(LIGHT, "main"), format!("package.{PAGE}.window"));

    // Nobody changed the desk: its start set, the hub first.
    let fresh = home.phone(Role::Member, "/api/v1/client/desk").await.message();
    assert_eq!((fresh["desk"].as_str(), keys(&fresh)[0]), (Some("gateway"), "core.hub"));
    assert!(!keys(&fresh).contains(&main.as_str()), "{fresh}");

    home.lay(laid());
    let list = home.phone(Role::Member, "/api/v1/client/desk").await.message();
    let on = keys(&list);
    assert!(!on.iter().any(|key| key.contains(COOKS)), "another person's app: {on:?}");
    assert!(!on.contains(&"core.timers"), "taken off: {on:?}");
    // The hub leads, a widget with no cells yet is next, then the computer's reading order.
    assert_eq!(on[0], "core.hub");
    assert_eq!(on[on.len() - 2..], [main.as_str(), page.as_str()]);
    assert_eq!(
        *one(&list, &main),
        json!({ "key": main, "draw": "card", "title": "Лампы", "app": { "id": LIGHT, "title": "Свет" },
            "size": "small", "sizes": ["small", "wide", "tall", "large"], "refreshS": 10,
            "open": { "panel": format!("#/widget/{main}") } })
    );
    assert_eq!(
        *one(&list, &page),
        json!({ "key": page, "draw": "open", "title": "Касса", "app": { "id": PAGE, "title": "Касса" },
            "size": "small", "sizes": ["small", "wide", "large"], "open": { "panel": format!("#/app-{PAGE}") } })
    );
    let hub = one(&list, "core.hub");
    assert_eq!(
        (&hub["draw"], &hub["size"], &hub["open"]["panel"]),
        (&json!("open"), &json!("small"), &json!("#/home"))
    );

    // A project's desk: its own cards, no hub; another person's project is not there.
    let project = home.app.chat.create_project(&household_principal(Role::Admin, None), "Кофейня").unwrap().id;
    let list = home.phone(Role::Member, &format!("/api/v1/client/desk?desk=project:{project}")).await.message();
    assert!(keys(&list).iter().all(|key| key.starts_with("core.project-")), "{list}");
    assert_eq!(list["widgets"][0]["open"]["panel"], format!("#/desk/{project}"));
    let other = user_principal("u-cook", "Повар", Role::Member, None);
    let other = home.app.chat.create_project(&other, "Своё").unwrap().id;
    let refused = home.phone(Role::Admin, &format!("/api/v1/client/desk?desk=project:{other}")).await;
    assert_eq!(refused.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_phone_reads_one_card_and_has_it_until_it_changes() {
    let home = Home::with_apps().await;
    let at = |key: &str| format!("/api/v1/client/desk/widgets/{key}");
    let main = at(&card_of(LIGHT, "main"));
    let answer = home.phone(Role::Member, &main).await;
    let tag = answer.header("etag").to_string();
    let card = answer.message();
    assert!(card["at"].as_u64().is_some_and(|at| at > 1_700_000_000_000), "{card}");
    assert_eq!((&card["refreshS"], card.get("nothing")), (&json!(10), None));
    assert_eq!((&card["card"]["big"], &card["card"]["look"]), (&json!("2"), &json!({ "scene": "rain" })));
    // This phone does not draw a line: it gives way to the panel.
    assert_eq!((card["card"].get("line"), &card["card"]["buttons"][0]["tap"]), (None, &json!("panel")));

    let again = Request::builder().uri(&main).header("if-none-match", &tag).body(Body::empty()).unwrap();
    let same = home.over_the_line(Role::Member, again).await;
    assert_eq!((same.status, same.bytes.len(), same.header("etag")), (StatusCode::NOT_MODIFIED, 0, tag.as_str()));
    let old = Request::builder().uri(&main).header("if-none-match", "\"other\"").body(Body::empty()).unwrap();
    assert_eq!(home.over_the_line(Role::Member, old).await.status, StatusCode::OK);

    let quiet = home.phone(Role::Member, &at(&card_of(LIGHT, "quiet"))).await.message();
    assert_eq!((&quiet["nothing"], &quiet["card"]), (&json!(true), &json!({ "empty": "Пока пусто" })));
    for (key, status) in [
        (card_of(LIGHT, "words"), StatusCode::BAD_GATEWAY),
        (card_of(LIGHT, "gone"), StatusCode::NOT_FOUND),
        (card_of("p-ffffffffffff", "main"), StatusCode::NOT_FOUND),
        (card_of(COOKS, "main"), StatusCode::FORBIDDEN),
        ("core.hub".to_string(), StatusCode::NOT_FOUND),
        ("pinned.pc-000000000000".to_string(), StatusCode::NOT_FOUND),
    ] {
        assert_eq!(home.phone(Role::Member, &at(&key)).await.status, status, "{key}");
    }
    assert_eq!(home.phone(Role::Guest, &main).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_tap_in_a_card_reaches_the_app_with_what_the_part_and_the_person_gave() {
    let home = Home::with_apps().await;
    let key = card_of(LIGHT, "main");
    let tap = |tap: &str, with: Value, value: Value| json!({ "card": format!("desk:{key}"), "tap": tap, "with": with, "value": value });
    let sent = |body: Value| home.send(Role::Member, "/api/v1/client/tap", body);
    // The person's word stands over the part's own.
    let done = sent(tap("flip", json!({ "id": "кухня", "on": true }), json!({ "on": false }))).await.message();
    assert_eq!((&done["said"], done.get("open")), (&json!(""), None));
    assert_eq!((&done["widget"]["key"], &done["widget"]["card"]), (&json!(key), &json!({ "cap": "кухня false" })));
    // No card in the answer: the card is read again.
    let read = sent(tap("note", Value::Null, Value::Null)).await.message();
    assert_eq!(read["widget"]["card"]["big"], "2");
    assert_eq!(sent(tap("panel", Value::Null, Value::Null)).await.message()["open"], "panel");
    assert_eq!(sent(tap("hidden", Value::Null, Value::Null)).await.status, StatusCode::FORBIDDEN, "not of its calls");
    assert_eq!(sent(tap("flip", json!([1]), Value::Null)).await.status, StatusCode::BAD_REQUEST);
    let mut other = tap("main", Value::Null, Value::Null);
    other["card"] = json!(format!("desk:{}", card_of(COOKS, "main")));
    assert_eq!(sent(other).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_phone_changes_its_order_and_sizes_and_what_is_on_the_desk() {
    let home = Home::with_apps().await;
    home.lay(laid());
    let cells = home.layout()["cells"].clone();
    let mut events = home.app.events.subscribe();
    let (main, page) = (card_of(LIGHT, "main"), format!("package.{PAGE}.window"));
    let change = |body: Value| home.send(Role::Member, "/api/v1/client/desk/change", body);

    let moved = change(json!({ "do": "move", "key": page, "onto": "core.hub" })).await.message();
    assert_eq!(keys(&moved)[..2], [page.as_str(), "core.hub"]);
    let last = change(json!({ "do": "move", "key": page, "onto": null })).await.message();
    assert_eq!(*keys(&last).last().unwrap(), page);
    let sized = change(json!({ "do": "size", "key": main, "size": "tall" })).await.message();
    assert_eq!(one(&sized, &main)["size"], "tall");
    assert_eq!(home.layout()["cells"], cells, "the computer's desk stays as it was");

    let told = |events: &mut tokio::sync::broadcast::Receiver<Arc<GatewayEvent>>| {
        std::iter::from_fn(|| events.try_recv().ok())
            .filter(|event| matches!(&**event, GatewayEvent::DeskChanged { desk, .. } if desk == "gateway"))
            .count()
    };
    assert_eq!(told(&mut events), 3);
    // Where it stands already: nothing is written.
    change(json!({ "do": "move", "key": page, "onto": page })).await.message();
    assert_eq!(told(&mut events), 0);

    let removed = change(json!({ "do": "remove", "key": main })).await.message();
    assert!(!keys(&removed).contains(&main.as_str()));
    assert!(home.layout()["hidden"].as_array().unwrap().contains(&json!(main)));
    assert_eq!(change(json!({ "do": "size", "key": main, "size": "wide" })).await.status, StatusCode::NOT_FOUND);
    let back = change(json!({ "do": "add", "key": main })).await.message();
    assert!(keys(&back).contains(&main.as_str()));

    for (body, status) in [
        (json!({ "do": "size", "key": page, "size": "tall" }), StatusCode::BAD_REQUEST),
        (json!({ "do": "size", "key": page, "size": "huge" }), StatusCode::BAD_REQUEST),
        (json!({ "do": "turn", "key": page }), StatusCode::BAD_REQUEST),
        (json!({ "do": "add", "key": card_of(COOKS, "main") }), StatusCode::NOT_FOUND),
        (json!({ "do": "move", "key": "core.nothing" }), StatusCode::NOT_FOUND),
        (json!({ "do": "remove", "key": page, "desk": "project:t-000000000000" }), StatusCode::NOT_FOUND),
    ] {
        assert_eq!(change(body.clone()).await.status, status, "{body}");
    }

    // Each is in the one event log, with who, and that it was the phone's own.
    let filter = course::Filter { kinds: vec!["desk.change".into()], ..Default::default() };
    let seen: Vec<Value> = course::read(&home.app.db, &filter)
        .unwrap()
        .into_iter()
        .map(|stored| {
            assert_eq!(stored.event.who, "person-p-anya");
            let data = stored.event.data.unwrap_or_default();
            json!([data["what"], data["widget"], data["phone"]])
        })
        .collect();
    let expected = [
        json!(["move", page, true]),
        json!(["move", page, true]),
        json!(["resized", main, true]),
        json!(["remove", main, null]),
        json!(["add", main, null]),
    ];
    assert_eq!(seen, expected);
}

#[tokio::test]
async fn an_agents_pinned_card_stands_in_the_list_until_it_is_taken_off() {
    use crate::talk::pinned::{pin, NewPinned};
    let home = Home::with_apps().await;
    let pinned = |desk: &str| {
        let new = NewPinned {
            agent: "agent-a1b2c3d4e5f6".into(),
            desk: desk.into(),
            title: Some("Выручка".into()),
            card: json!({ "big": "12 400 ₽", "say": "Выручка за день" }),
            origin: None,
            created_by: "person-p-anya".into(),
        };
        pin(&home.app.db, new).unwrap().0.key()
    };
    let (mine, other) = (pinned("gateway:p-anya"), pinned("gateway:u-cook"));
    let list = home.phone(Role::Member, "/api/v1/client/desk").await.message();
    let there = one(&list, &mine);
    assert_eq!((&there["draw"], &there["title"], &there["size"]), (&json!("card"), &json!("Выручка"), &json!("small")));
    let at = |key: &str| format!("/api/v1/client/desk/widgets/{key}");
    let card = home.phone(Role::Member, &at(&mine)).await.message();
    assert_eq!(card["card"]["big"], "12 400 ₽");
    assert_eq!(home.phone(Role::Admin, &at(&other)).await.status, StatusCode::NOT_FOUND, "another person's desk");
    let off = home.send(Role::Member, "/api/v1/client/desk/change", json!({ "do": "remove", "key": mine })).await;
    assert!(!keys(&off.message()).contains(&mine.as_str()));
    assert_eq!(home.phone(Role::Member, &at(&mine)).await.status, StatusCode::NOT_FOUND, "deleted, as in the panel");
}

#[tokio::test]
async fn the_hubs_own_widgets_come_as_cards_by_the_persons_rights() {
    let home = Home::new();
    // «Персонаж» is not of the start set: a person puts it on the desk.
    let added = json!({ "do": "add", "key": "core.character" });
    let list = home.send(Role::Admin, "/api/v1/client/desk/change", added).await.message();
    let at = |id: &str| format!("/api/v1/client/desk/widgets/core.{id}");
    for id in ["character", "recent", "music", "timers", "works", "unsupported"] {
        let there = one(&list, &format!("core.{id}"));
        assert_eq!((&there["draw"], there["refreshS"].is_u64()), (&json!("card"), true), "{there}");
        let card = home.phone(Role::Admin, &at(id)).await.message();
        assert_eq!(card["refreshS"], there["refreshS"], "{card}");
        assert!(card["card"].is_object(), "{card}");
    }
    let memory = home.phone(Role::Admin, &at("memory")).await.message();
    assert_eq!(memory["card"]["rows"][0]["value"], "0");
    // No question and no task yet: nothing to draw but the words, so the widget hides.
    for id in ["recent", "works", "unsupported"] {
        let card = home.phone(Role::Admin, &at(id)).await.message();
        assert_eq!((&card["nothing"], card["card"]["empty"].is_string()), (&json!(true), true), "{card}");
        assert_eq!(one(&list, &format!("core.{id}"))["hidesEmpty"], true);
    }
    assert_eq!(one(&list, "core.works")["open"]["screen"], "tasks");
    // A tile has nothing to say it is empty by, and is small until somebody picks another size on a phone.
    let tile = one(&list, "core.showcase");
    assert_eq!((&tile["draw"], &tile["size"], tile.get("hidesEmpty")), (&json!("open"), &json!("small"), None));
    let wide = json!({ "do": "size", "key": "core.showcase", "size": "wide" });
    let sized = home.send(Role::Admin, "/api/v1/client/desk/change", wide).await.message();
    assert_eq!(one(&sized, "core.showcase")["size"], "wide");
    assert_eq!(home.phone(Role::Guest, &at("recent")).await.status, StatusCode::FORBIDDEN);
    // Each card stands where the panel shows the widget itself, or its own place.
    assert_eq!(one(&list, "core.character")["open"]["panel"], "#/settings/character");
    let tap = |id: &str, tap: &str, value: Value| {
        home.send(
            Role::Admin,
            "/api/v1/client/tap",
            json!({ "card": format!("desk:core.{id}"), "tap": tap, "value": value }),
        )
    };
    assert_eq!(tap("recent", "pause", Value::Null).await.status, StatusCode::FORBIDDEN, "it has no taps");
    assert_eq!(tap("hub", "mode", Value::Null).await.status, StatusCode::NOT_FOUND);
}
