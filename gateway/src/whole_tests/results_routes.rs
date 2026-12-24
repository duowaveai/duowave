//! The results' routes and their pages (client/results.rs, client/result_pages.rs) over the whole gateway: what opens,
//! for whom and where, and that a page's address leads to nothing else.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::app::App;
use crate::bus::BusFolders;
use crate::config::{Config, Env};
use crate::core::identity::principal::user_principal;
use crate::core::identity::{Principal, Role};
use crate::platform::http::UpOrigin;
use crate::talk::threads::{self, HOUSEHOLD};
use crate::talk::works::{made, Made, NewWork, Work, WorkState, SYSTEM};
use crate::talk::{Activator, Origin};
use crate::utils::time::now_ms;

/// The whole gateway over a folder of a test's own.
pub(super) struct Home {
    pub(super) app: Arc<App>,
    _dir: tempfile::TempDir,
}

/// Who asks: a person of the home, at home or away from it.
#[derive(Clone, Copy)]
pub(super) struct By(pub(super) &'static str, pub(super) Role, pub(super) bool);

pub(super) const ANYA: By = By("p-anya", Role::Member, true);
const ANYA_AWAY: By = By("p-anya", Role::Member, false);
pub(super) const BORYA: By = By("p-borya", Role::Member, true);
const GUEST: By = By("p-guest", Role::Guest, true);
const BOSS: By = By("p-boss", Role::Admin, true);

impl By {
    pub(super) fn principal(self) -> Principal {
        let name = match self.0 {
            "p-borya" => "Боря",
            "p-guest" => "Гость",
            "p-boss" => "Вера",
            _ => "Аня",
        };
        user_principal(self.0, name, self.1, None)
    }
}

pub(super) struct Answer {
    pub(super) status: StatusCode,
    headers: HeaderMap,
    bytes: Vec<u8>,
}

impl Answer {
    pub(super) fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }

    /// What it says, of an answer that must have come.
    pub(super) fn said(&self) -> Value {
        assert_eq!(self.status, StatusCode::OK, "{}", self.text());
        serde_json::from_slice::<Value>(&self.bytes).unwrap()["message"].clone()
    }

    pub(super) fn refused(&self, status: StatusCode, words: &str) {
        assert_eq!(self.status, status, "{}", self.text());
        assert!(self.text().contains(words), "{words}: {}", self.text());
    }

    fn header(&self, name: impl header::AsHeaderName) -> &str {
        self.headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default()
    }
}

impl Home {
    pub(super) fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let text = |sub: &str| dir.path().join(sub).to_string_lossy().into_owned();
        let env = [
            ("STATE_DIR", text("state")),
            ("DATA_DIR", text("data")),
            ("PACKAGES_DIR", text("packages")),
            ("DIALOG_PROVIDER", "echo".into()),
        ];
        let app = App::build(Config::for_tests(&Env::from_pairs(env))).unwrap();
        Home { app, _dir: dir }
    }

    pub(super) async fn send(&self, request: Request<Body>) -> Answer {
        let response = crate::app::router(self.app.clone()).oneshot(request).await.unwrap();
        let (status, headers) = (response.status(), response.headers().clone());
        let bytes = response.into_body().collect().await.unwrap().to_bytes().to_vec();
        Answer { status, headers, bytes }
    }

    /// A request as a person's panel sends it.
    pub(super) async fn ask(&self, by: By, method: &str, path: &str, body: Value) -> Answer {
        let sent = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
        let request = Request::builder().method(method).uri(format!("/api/v1/talk/{path}"));
        let request = request.header("content-type", "application/json").header("accept-language", "ru");
        let mut request = request.body(sent).unwrap();
        request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([0, 0, 0, 0], 0))));
        let from = UpOrigin { entry: "panel-1".into(), principal: by.principal(), near: by.2, phone: false };
        request.extensions_mut().insert(from);
        self.send(request).await
    }

    pub(super) async fn get(&self, by: By, path: &str) -> Answer {
        self.ask(by, "GET", path, Value::Null).await
    }

    /// A page's file as a frame asks for it, with no key.
    async fn frame(&self, address: &str, from: [u8; 4]) -> Answer {
        let mut request = Request::builder().uri(address).body(Body::empty()).unwrap();
        request.extensions_mut().insert(ConnectInfo(SocketAddr::from((from, 5000))));
        self.send(request).await
    }

    /// A request of the app's own window on this computer, with the key it was given.
    async fn window(&self, method: &str, path: &str, body: Value, from: [u8; 4], key: &str) -> Answer {
        let sent = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
        let request = Request::builder().method(method).uri(path).header("content-type", "application/json");
        let mut request = request.header("authorization", format!("Bearer {key}")).body(sent).unwrap();
        request.extensions_mut().insert(ConnectInfo(SocketAddr::from((from, 5000))));
        self.send(request).await
    }

    /// What the app opens its window with. A thing has to lie untouched for a few seconds first.
    pub(super) async fn ticket(&self) -> String {
        let results = self.app.talk.results().unwrap().clone();
        let second = std::time::Duration::from_secs(1);
        let ticket = tokio::task::spawn_blocking(move || (0..10).find_map(|_| results.next_shot(second)));
        ticket.await.unwrap().unwrap()
    }

    /// The app gives the picture its window drew.
    pub(super) fn taken(&self, ticket: &str) {
        let rgba = (0..780 * 1040).flat_map(|at| if at % 780 < 90 { [20, 60, 90, 255] } else { [255; 4] }).collect();
        let picture = crate::utils::preview::Taken::Pixels { width: 780, height: 1040, rgba };
        self.app.talk.results().unwrap().shot_taken(ticket, picture, 520).unwrap();
    }

    /// A run of a task of its own in this person's general chat, or in the home's.
    pub(super) fn run(&self, words: &str, who: &str) -> Work {
        let chat = threads::main_of(&self.app.db, who, now_ms()).unwrap();
        self.app.talk.works().create(NewWork {
            kind: SYSTEM,
            face: None,
            executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
            target: None,
            title: words.into(),
            brief: words.into(),
            origin: Origin::computer(Activator::Text).of(&ANYA.principal()).in_thread(Some(chat.id)),
            again: false,
        })
    }

    pub(super) fn place(&self, address: &str) -> PathBuf {
        let files = self.app.bus.files().unwrap();
        let path = files.places().spot(&crate::bus::address::Address::parse(address).unwrap()).unwrap().path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        path
    }

    /// A file as a program writes it: nothing is told of it.
    pub(super) fn write(&self, address: &str, what: impl AsRef<[u8]>) {
        std::fs::write(self.place(address), what).unwrap();
    }

    /// A run leaves a file; the id of the result it is.
    pub(super) fn leaves(&self, work: &Work, address: &str, what: impl AsRef<[u8]>) -> String {
        self.write(address, what);
        let title = address.rsplit('/').next().unwrap().to_string();
        let thing = Made { kind: made::FILE.into(), id: address.into(), title, at: now_ms() };
        let work = self.app.talk.works().made(&work.id, thing.clone()).unwrap();
        let results = self.app.talk.results().unwrap();
        results.made(&work, &thing);
        results.of_task(&work.task)[0].id.clone()
    }

    pub(super) fn ends(&self, work: &Work) {
        let over = |work: &mut Work| {
            work.state = WorkState::Done;
            work.ended_at = Some(now_ms());
        };
        self.app.talk.works().update(&work.id, over).unwrap();
    }

    /// A page of a run with a style, a picture and a second page.
    fn site(&self, words: &str) -> String {
        let work = self.run(words, ANYA.0);
        let at = |name: &str| format!("files/work/{}/site/{name}", work.id);
        std::fs::write(self.place(&at("style.css")), "body { margin: 0 }").unwrap();
        std::fs::write(self.place(&at("about.html")), "<p>о поездке</p>").unwrap();
        std::fs::write(self.place(&at("img/мост.svg")), "<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
        let page = "<html><head><title>Порту</title></head><body><img src='img/мост.svg'></body></html>";
        let id = self.leaves(&work, &at("index.html"), page);
        self.ends(&work);
        id
    }
}

const HERE: [u8; 4] = [127, 0, 0, 1];

/// The page is a program of somebody's: it runs in a closed room, reads its own files alone, and its address opens
/// nothing else.
#[tokio::test]
async fn a_page_opens_in_a_closed_room_with_its_own_files() {
    let home = Home::new();
    let id = home.site("оформи поездку страницей");
    let one = home.get(ANYA, &format!("results/{id}")).await.said();
    assert_eq!((one["result"]["kind"].as_str(), one["can"]["save"].as_bool()), (Some("page"), Some(true)), "{one}");
    assert_eq!(one["task"]["title"], "оформи поездку страницей");

    let asked = json!({ "at": "http://127.0.0.1:7780/station/h%3Akitchen" });
    let given = home.ask(ANYA, "POST", &format!("results/{id}/page"), asked.clone()).await.said();
    let address = given["address"].as_str().unwrap().to_string();
    assert!(given["until"].as_u64().unwrap() > now_ms() && given.get("window").is_none(), "{given}");
    let (folder, name) = address.rsplit_once('/').unwrap();
    assert_eq!((name, folder.len()), ("index.html", "/app-window/result/".len() + 32));
    let page = home.frame(&address, HERE).await;
    assert_eq!((page.status, page.header(header::CONTENT_TYPE)), (StatusCode::OK, "text/html; charset=utf-8"));
    let words = page.text();
    let (storage, helper) = (words.find("localStorage").unwrap(), words.find("duowavePage").unwrap());
    assert!(storage < helper && helper < words.find("<title>").unwrap(), "{words}");
    let policy = page.header(header::CONTENT_SECURITY_POLICY).to_string();
    let own = format!("http://127.0.0.1:7780/station/h%3Akitchen{folder}/");
    for said in [
        "sandbox allow-scripts allow-forms",
        "default-src 'none'",
        &format!("script-src {own} 'unsafe-inline' 'unsafe-eval' blob:"),
        &format!("img-src {own} data: blob:"),
        &format!("connect-src {own}"),
        "frame-src 'none'",
        "form-action 'none'",
        "frame-ancestors 'self'",
    ] {
        assert!(policy.split("; ").any(|directive| directive == said), "{said} in {policy}");
    }
    assert_eq!(page.header("connection-allowlist"), "(response-origin)");
    // Its files come with the same fence, but run nothing: a picture may be a page of code itself. The second page has
    // the helper.
    let (_, still) = policy.split_once("; ").unwrap();
    for (file, kind) in [("style.css", "text/css"), ("img/%D0%BC%D0%BE%D1%81%D1%82.svg", "image/svg+xml")] {
        let part = home.frame(&format!("{folder}/{file}"), HERE).await;
        assert_eq!((part.status, part.header(header::CONTENT_TYPE)), (StatusCode::OK, kind), "{file}");
        assert_eq!(part.header(header::CONTENT_SECURITY_POLICY), format!("sandbox; {still}"), "{file}");
        assert_eq!(part.header("connection-allowlist"), "(response-origin)", "{file}");
        assert_eq!(part.header(header::ACCESS_CONTROL_ALLOW_ORIGIN), "*", "{file}");
    }
    assert!(home.frame(&format!("{folder}/about.html"), HERE).await.text().contains("duowavePage"));
    assert_eq!(home.frame(&format!("{folder}/"), HERE).await.text(), words, "the folder is its first page");
    for wrong in ["нет.html", "..%2f..%2findex.html", "%2e%2e/index.html", "img", "img/"] {
        let wrong: String = url::Url::parse(&format!("http://x{folder}/{wrong}")).unwrap().path().to_string();
        home.frame(&wrong, HERE).await.refused(StatusCode::NOT_FOUND, "");
    }
    let stranger = "/app-window/result/0123456789abcdef0123456789abcdef/index.html";
    home.frame(stranger, HERE).await.refused(StatusCode::NOT_FOUND, "Страница закрыта");
    home.frame(&address, [8, 8, 8, 8]).await.refused(StatusCode::NOT_FOUND, "Страница закрыта");
    // The same version again is the same address; without a plain one the page reads nothing at all.
    assert_eq!(home.ask(ANYA, "POST", &format!("results/{id}/page"), asked).await.said()["address"], address);
    let bare = home.ask(ANYA_AWAY, "POST", &format!("results/{id}/page"), json!({ "at": "a; b" })).await.said();
    let page = home.frame(bare["address"].as_str().unwrap(), HERE).await;
    let policy = page.header(header::CONTENT_SECURITY_POLICY);
    assert!(policy.contains("connect-src 'none'") && policy.contains("script-src 'self' "), "{policy}");
    // In the phone's app on an iPhone the panel is at an address of the app's own.
    let phone = json!({ "at": "duowave-panel://panel" });
    let address = home.ask(ANYA, "POST", &format!("results/{id}/page"), phone).await.said()["address"].clone();
    let page = home.frame(address.as_str().unwrap(), HERE).await;
    let own = format!("duowave-panel://panel{}/", address.as_str().unwrap().rsplit_once('/').unwrap().0);
    let policy = page.header(header::CONTENT_SECURITY_POLICY);
    assert!(
        policy.contains(&format!("; script-src {own} ")) && policy.contains(&format!("; img-src {own} ")),
        "{policy}"
    );

    // Not another person's, to whom it is not there at all.
    for (method, path) in [("GET", ""), ("GET", "/bytes"), ("GET", "/text"), ("DELETE", "")] {
        let answer = home.ask(BORYA, method, &format!("results/{id}{path}"), Value::Null).await;
        answer.refused(StatusCode::NOT_FOUND, "Такого результата нет");
    }
    let page = home.ask(BORYA, "POST", &format!("results/{id}/page"), json!({})).await;
    page.refused(StatusCode::NOT_FOUND, "Такого результата нет");
}

/// «Открыть в браузере»: a browser's own document could leave for any address with what it holds, so the address opens a
/// page of ours, and the result's stands in its frame.
#[tokio::test]
async fn a_browser_gets_a_page_of_ours_with_the_page_in_a_frame() {
    let home = Home::new();
    let id = home.site("оформи поездку страницей");
    let renamed = json!({ "title": "Лиссабон <b>& Порту" });
    home.ask(ANYA, "PATCH", &format!("results/{id}"), renamed).await.said();
    let ask = |browser: bool| json!({ "at": "http://127.0.0.1:7780", "browser": browser });
    let in_panel = home.ask(ANYA, "POST", &format!("results/{id}/page"), ask(false)).await.said();
    let given = home.ask(ANYA, "POST", &format!("results/{id}/page"), ask(true)).await.said();
    let address = given["address"].as_str().unwrap();
    let token = address.strip_prefix("/app-window/result/").unwrap();
    assert_eq!(token.len(), 32, "{address}");

    let ours = home.frame(address, HERE).await;
    let words = ours.text();
    assert_eq!((ours.status, ours.header(header::CONTENT_TYPE)), (StatusCode::OK, "text/html; charset=utf-8"));
    assert!(words.contains("<title>Лиссабон &lt;b&gt;&amp; Порту</title>"), "{words}");
    assert!(words.contains(&format!("src=\"{token}/index.html\"")) && !words.contains("allow-same-origin"), "{words}");
    assert!(words.contains(">Открыть $HOST$?<") && words.contains(">Ссылка ведёт наружу: $HREF$<"), "{words}");
    let marks = ["$LANG$", "$TITLE$", "$PAGE$", "$ASK$", "$TEXT$", "$STAY$", "$OPEN$"];
    assert!(marks.iter().all(|mark| !words.contains(mark)), "every mark has its words: {words}");
    let policy = ours.header(header::CONTENT_SECURITY_POLICY);
    for said in ["default-src 'none'", "frame-src 'self'", "base-uri 'none'", "frame-ancestors 'none'"] {
        assert!(policy.split("; ").any(|directive| directive == said), "{said} in {policy}");
    }
    assert!(policy.contains("script-src 'sha256-") && !policy.contains("script-src 'unsafe"), "{policy}");
    assert_eq!(ours.header("connection-allowlist"), "", "a link the person said yes to leaves from here");

    // The page inside has the same room, and may print itself; the panel's own may not.
    let print = "window.print()";
    let page = home.frame(&format!("{address}/index.html"), HERE).await;
    let policy = page.header(header::CONTENT_SECURITY_POLICY);
    assert!(policy.starts_with("sandbox allow-scripts allow-forms allow-modals; default-src 'none'"), "{policy}");
    assert!(page.text().contains(print) && page.header("connection-allowlist") == "(response-origin)");
    let in_panel = in_panel["address"].as_str().unwrap();
    assert!(!home.frame(in_panel, HERE).await.text().contains(print));
    // The panel's address opens no page of ours.
    let bare = in_panel.trim_end_matches("/index.html");
    home.frame(bare, HERE).await.refused(StatusCode::NOT_FOUND, "Страница закрыта");
}

/// A file goes out as the household said of its folder: not to a role it is closed to, and only at home while it is
/// kept there. What it says is read into parts, and a download runs nothing.
#[tokio::test]
async fn a_file_obeys_its_folder_and_an_answer_the_chat_alone() {
    let home = Home::new();
    let work = home.run("сделай смету", HOUSEHOLD);
    let id = home.leaves(&work, "files/home/Documents/смета.csv", "Статья;Цена\nОтель;120\n");
    let path = |act: &str| format!("results/{id}/{act}");
    let read = home.get(ANYA, &path("text")).await.said();
    assert_eq!(read["sheets"][0]["rows"][1], json!(["Отель", "120"]), "{read}");
    home.get(ANYA_AWAY, &path("text")).await.refused(StatusCode::FORBIDDEN, "только дома");
    home.get(GUEST, &path("bytes")).await.refused(StatusCode::FORBIDDEN, "вам закрыта");
    assert_eq!(home.get(ANYA_AWAY, &format!("results/{id}")).await.said()["can"]["save"], json!(false));
    home.get(ANYA, &path("media")).await.refused(StatusCode::CONFLICT, "не фото");

    let saved = home.get(ANYA, &path("bytes?save=true")).await;
    assert_eq!(saved.text(), "Статья;Цена\nОтель;120\n");
    let named = "attachment; filename*=UTF-8''%D1%81%D0%BC%D0%B5%D1%82%D0%B0.csv";
    assert_eq!(saved.header(header::CONTENT_DISPOSITION), named);
    assert_eq!(saved.header(header::CONTENT_SECURITY_POLICY), "sandbox; default-src 'none'");
    let copy = home.ask(ANYA, "POST", &path("save"), json!({})).await.said();
    assert_eq!(copy, json!({ "address": "files/home/Documents/смета (2).csv", "name": "смета (2).csv" }));

    // An answer kept from the chat has no folder: it opens wherever the chat does.
    let chat = threads::main_of(&home.app.db, ANYA.0, now_ms()).unwrap();
    let said = threads::NewMessage {
        thread: chat.id,
        at: now_ms(),
        who: Some(threads::Who::Character),
        text: "Мост Луиша I: **1886** год".into(),
        ..Default::default()
    };
    let line = threads::append(&home.app.db, said).unwrap().unwrap().id;
    home.ask(BORYA, "POST", "results", json!({ "line": line })).await.refused(StatusCode::CONFLICT, "нечего");
    let kept = home.ask(ANYA, "POST", "results", json!({ "line": line })).await.said();
    assert_eq!((kept["kind"].as_str(), kept["fresh"].as_bool()), (Some("message"), Some(false)), "{kept}");
    let of_it = |act: &str| format!("results/{}{act}", kept["id"].as_str().unwrap());
    let read = home.get(ANYA_AWAY, &of_it("/text")).await.said();
    assert_eq!(read, json!({ "kind": "markdown", "text": "Мост Луиша I: **1886** год", "cut": false }));
    let copy = home.ask(ANYA, "POST", &of_it("/save"), json!({})).await.said();
    assert!(copy["name"].as_str().unwrap().ends_with(".md"), "{copy}");
    home.ask(ANYA, "POST", &of_it("/page"), json!({})).await.refused(StatusCode::CONFLICT, "не страница");
}

/// The list by sort and by page, a new name, «Убрать» and «Вернуть», and «Вернуть эту» of an old version: never while
/// an agent is at it.
#[tokio::test]
async fn a_person_names_removes_and_brings_back_a_result_and_its_versions() {
    let home = Home::new();
    let first = home.run("сделай план", ANYA.0);
    let address = format!("files/work/{}/план.md", first.id);
    let id = home.leaves(&first, &address, "первый");
    home.ends(&first);
    let second = home.run("добавь музеи", ANYA.0);
    home.app.talk.works().update(&second.id, |work| work.task = first.task.clone()).unwrap();
    home.leaves(&home.app.talk.works().get(&second.id).unwrap(), &address, "второй");

    let one = home.get(ANYA, &format!("results/{id}?version=1")).await.said();
    assert_eq!((one["result"]["version"].as_u64(), one["result"]["newest"].as_u64()), (Some(1), Some(2)), "{one}");
    assert_eq!((one["versions"][0]["version"].as_u64(), one["can"]["restore"].as_bool()), (Some(2), Some(true)));
    let read = |version: &str| format!("results/{id}/text{version}");
    assert_eq!(home.get(ANYA, &read("?version=1")).await.said()["text"], "первый");
    home.get(ANYA, &read("?version=7")).await.refused(StatusCode::NOT_FOUND, "Этой версии больше нет");

    let back = json!({ "version": 1 });
    let restore = format!("results/{id}/restore");
    home.ask(ANYA, "POST", &restore, back.clone()).await.refused(StatusCode::CONFLICT, "Агент сейчас меняет");
    home.ends(&second);
    assert_eq!(home.ask(ANYA, "POST", &restore, back).await.said()["newest"], 3);
    assert_eq!(home.get(ANYA, &read("")).await.said()["text"], "первый");
    assert_eq!(std::fs::read_to_string(home.place(&address)).unwrap(), "первый", "its own file too");
    // Changed by hand since: opening it finds a version of its own.
    std::fs::write(home.place(&address), "мой").unwrap();
    let one = home.get(ANYA, &format!("results/{id}")).await.said();
    assert_eq!((one["result"]["newest"].as_u64(), one["versions"][0].get("work")), (Some(4), None), "{one}");

    let named = home.ask(ANYA, "PATCH", &format!("results/{id}"), json!({ "title": "Поездка" })).await.said();
    assert_eq!(named["title"], "Поездка");
    let nameless = home.ask(ANYA, "PATCH", &format!("results/{id}"), json!({ "title": " " })).await;
    nameless.refused(StatusCode::BAD_REQUEST, "Назовите результат");
    home.site("страница");
    let titles = |list: Value| -> Vec<String> {
        list["results"].as_array().unwrap().iter().map(|one| one["title"].as_str().unwrap().into()).collect()
    };
    assert_eq!(titles(home.get(ANYA, "results").await.said()).len(), 2);
    assert_eq!(titles(home.get(ANYA, "results?sort=file").await.said()), ["Поездка"]);
    assert!(titles(home.get(ANYA, "results?sort=chat").await.said()).is_empty());
    assert!(titles(home.get(BORYA, "results").await.said()).is_empty());
    home.get(ANYA, "results?sort=drafts").await.refused(StatusCode::BAD_REQUEST, "page | file");
    let page = home.get(ANYA, "results?limit=1").await.said();
    let rest = home.get(ANYA, &format!("results?limit=1&before={}", page["next"])).await.said();
    assert_eq!((titles(page).len(), titles(rest.clone()), rest.get("next")), (1, vec!["Поездка".to_string()], None));

    assert_eq!(home.ask(ANYA, "DELETE", &format!("results/{id}"), Value::Null).await.said()["removed"], true);
    assert!(titles(home.get(ANYA, "results?sort=file").await.said()).is_empty());
    let again = home.ask(ANYA, "POST", &format!("results/{id}/back"), json!({})).await.said();
    assert_eq!((again.get("removed"), again["fresh"].as_bool()), (None, Some(true)), "{again}");
    assert_eq!(home.ask(ANYA, "POST", &format!("results/{id}/seen"), json!({})).await.said()["fresh"], false);
}

/// Whoever sees a result does not change it for the others, nor the file in its own folder: the one who began its task
/// does, an admin, and whoever kept it there.
#[tokio::test]
async fn only_who_leads_a_result_changes_it() {
    let home = Home::new();
    let address = "files/home/Documents/смета.csv";
    let first = home.run("сделай смету", HOUSEHOLD);
    let id = home.leaves(&first, address, "первая");
    home.ends(&first);
    let second = home.run("добавь отель", HOUSEHOLD);
    home.app.talk.works().update(&second.id, |work| work.task = first.task.clone()).unwrap();
    home.leaves(&home.app.talk.works().get(&second.id).unwrap(), address, "вторая");
    home.ends(&second);

    let old = format!("results/{id}?version=1");
    let acts = [
        ("PATCH", "", json!({ "title": "Чужая" })),
        ("DELETE", "", Value::Null),
        ("POST", "/back", json!({})),
        ("POST", "/restore", json!({ "version": 1 })),
    ];
    for by in [BORYA, GUEST] {
        let can = home.get(by, &old).await.said()["can"].clone();
        assert_eq!((&can["change"], &can["restore"]), (&json!(false), &json!(false)), "{can}");
        for (method, act, body) in &acts {
            let answer = home.ask(by, method, &format!("results/{id}{act}"), body.clone()).await;
            answer.refused(StatusCode::FORBIDDEN, "кто начал работу");
        }
    }
    assert_eq!(std::fs::read_to_string(home.place(address)).unwrap(), "вторая");
    for by in [ANYA, BOSS] {
        let can = home.get(by, &old).await.said()["can"].clone();
        assert_eq!((&can["change"], &can["restore"]), (&json!(true), &json!(true)), "{can}");
    }
    let (method, act, body) = &acts[3];
    assert_eq!(home.ask(BOSS, method, &format!("results/{id}{act}"), body.clone()).await.said()["newest"], 3);

    let chat = threads::main_of(&home.app.db, HOUSEHOLD, now_ms()).unwrap();
    let said = threads::NewMessage {
        thread: chat.id,
        at: now_ms(),
        who: Some(threads::Who::Character),
        text: "Мост Луиша I: 1886 год".into(),
        ..Default::default()
    };
    let line = threads::append(&home.app.db, said).unwrap().unwrap().id;
    let kept = home.ask(BORYA, "POST", "results", json!({ "line": line })).await.said();
    let of_borya = format!("results/{}", kept["id"].as_str().unwrap());
    home.ask(GUEST, "DELETE", &of_borya, Value::Null).await.refused(StatusCode::FORBIDDEN, "кто начал работу");
    assert_eq!(home.ask(BORYA, "DELETE", &of_borya, Value::Null).await.said()["removed"], true);
}

/// A page's small picture: the app's window takes it, signed in as nobody and by a ticket good once, and everybody who
/// sees the page gets it as they get a photograph's.
#[tokio::test]
async fn the_app_takes_a_small_picture_of_a_page() {
    let home = Home::new();
    let id = home.site("оформи поездку страницей");
    let one = home.get(ANYA, &format!("results/{id}")).await.said();
    assert!(one["result"].get("small").is_none(), "{one}");
    home.get(ANYA, &format!("results/{id}/small")).await.refused(StatusCode::CONFLICT, "");

    let ticket = home.ticket().await;
    let shot = "/api/v1/talk/shot";
    let asked = json!({ "ticket": ticket, "at": "http://127.0.0.1:7780" });
    let away = home.window("POST", shot, asked.clone(), [192, 168, 1, 20], "").await;
    assert_eq!(away.status, StatusCode::FORBIDDEN, "on this computer only: {}", away.text());
    let given = home.window("POST", shot, asked.clone(), HERE, "").await.said();
    assert_eq!((given["result"]["id"].as_str(), given["result"]["kind"].as_str()), (Some(id.as_str()), Some("page")));
    let page = home.frame(given["page"]["address"].as_str().unwrap(), HERE).await;
    assert!(page.status == StatusCode::OK && page.text().contains("мост.svg"), "{}", page.text());
    assert_eq!(home.window("POST", shot, asked, HERE, "").await.status, StatusCode::NOT_FOUND, "once");

    // Its key is nobody's sign-in: neither the page as a person has it, nor another thing of the home.
    let key = given["key"].as_str().unwrap();
    for path in [format!("/api/v1/talk/results/{id}"), "/api/v1/talk/tasks".into(), "/api/v1/workshop".into()] {
        let answer = home.window("GET", &path, Value::Null, HERE, key).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{path}: {}", answer.text());
    }
    home.window("POST", &format!("{shot}/{key}"), json!({ "height": 520 }), HERE, "").await.said();
    home.taken(&ticket);
    let late = home.window("GET", &format!("{shot}/{key}/bytes"), Value::Null, HERE, "").await;
    assert_eq!(late.status, StatusCode::NOT_FOUND, "the key is good while the picture is taken");

    let one = home.get(ANYA, &format!("results/{id}")).await.said();
    assert_eq!(one["result"]["small"], true, "{one}");
    let small = home.get(ANYA, &format!("results/{id}/small?size=520")).await;
    assert_eq!((small.status, small.header("content-type")), (StatusCode::OK, "image/jpeg"));
    let small = image::load_from_memory(&small.bytes).unwrap();
    assert_eq!((small.width(), small.height()), (390, 520));
    home.get(BORYA, &format!("results/{id}/small")).await.refused(StatusCode::NOT_FOUND, "");
}

/// The window that draws a widget looks at the example of that one draft: it runs nothing for real, writes nothing, and
/// sees no other draft.
#[tokio::test]
async fn the_window_looks_at_the_example_of_one_draft() {
    let home = Home::new();
    let (mine, other) = ("p-0123456789ab", "p-ba9876543210");
    for draft in [mine, other] {
        home.app.workshop.create(draft, Some("plugin"), Some("Погода"), None).unwrap();
    }
    let work = home.run("сделай виджет погоды", ANYA.0);
    let thing = Made { kind: made::WIDGET.into(), id: mine.into(), title: "Погода".into(), at: now_ms() };
    let work = home.app.talk.works().made(&work.id, thing.clone()).unwrap();
    home.app.talk.results().unwrap().made(&work, &thing);

    let asked = json!({ "ticket": home.ticket().await, "at": "http://127.0.0.1:7780" });
    let given = home.window("POST", "/api/v1/talk/shot", asked, HERE, "").await.said();
    assert_eq!((given["result"]["draft"].as_str(), given.get("page")), (Some(mine), None), "{given}");
    let key = given["key"].as_str().unwrap();
    let draft = |id: &str, rest: &str| format!("/api/v1/workshop/drafts/{id}{rest}");
    for path in [draft(mine, ""), draft(mine, "/files/manifest.json")] {
        home.window("GET", &path, Value::Null, HERE, key).await.said();
        let near = home.window("GET", &path, Value::Null, [192, 168, 1, 20], key).await;
        assert_eq!(near.status, StatusCode::FORBIDDEN, "on this computer only");
    }
    let run = |example: bool| json!({ "function": "none", "example": example });
    let no = [
        ("GET", draft(other, ""), Value::Null),
        ("GET", "/api/v1/workshop".to_string(), Value::Null),
        ("POST", draft(mine, "/run"), run(false)),
        ("PUT", draft(mine, "/files/a.js"), json!({ "content": "1" })),
        ("DELETE", draft(mine, ""), Value::Null),
        ("POST", draft(mine, "/install"), json!({})),
    ];
    for (method, path, body) in no {
        let answer = home.window(method, &path, body, HERE, key).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {path}: {}", answer.text());
    }
    let answer = home.window("POST", &draft(mine, "/run"), run(true), HERE, key).await;
    assert_ne!(answer.status, StatusCode::FORBIDDEN, "{}", answer.text());
}
