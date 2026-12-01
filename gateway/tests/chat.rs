//! The chat end to end (docs/plans/own-agent/home-agent.md, stages 6, 8 and 11): a typed phrase and its answer land in
//! the person's general chat, and a widget asked for there brings its work's card; a project made by voice has its
//! folder and takes the phrases that name it; «Сейчас» gives each card one verb. Each test starts its own gateway with
//! a fake brain and signs in from scratch.

mod fakes;
mod support;

use fakes::{agent_made, ChatStub};
use reqwest::StatusCode;
use serde_json::{json, Value};
use support::{bearer, message, Gateway};

trait Signed {
    fn signed(self, token: &str) -> Self;
}

impl Signed for reqwest::RequestBuilder {
    fn signed(self, token: &str) -> Self {
        let (name, value) = bearer(token);
        self.header(name, value)
    }
}

/// The workshop's agent asks with the workshop's skill; the conversation's brain with the household's character.
fn by_agent(request: &Value) -> bool {
    request["messages"][0]["content"].as_str().unwrap_or_default().starts_with("# Мастерская")
}

/// A gateway whose brain is the stub, signed in as its admin.
async fn with_brain(llm: &ChatStub) -> (Gateway, String) {
    let vars = [("DIALOG_PROVIDER", "openai"), ("LLM_BASE_URL", llm.url.as_str()), ("LLM_MODEL", "test-llm")];
    let gateway = Gateway::start(&vars).await;
    let setup = message(
        gateway.post("/api/v1/auth/setup").json(&json!({ "password": "admin-password-1" })),
        StatusCode::CREATED,
    );
    let admin = setup.await["token"].as_str().expect("a token").to_string();
    (gateway, admin)
}

async fn threads(gateway: &Gateway, admin: &str) -> Value {
    message(gateway.get("/api/v1/talk/threads").signed(admin), StatusCode::OK).await
}

async fn lines(gateway: &Gateway, admin: &str, thread: &str) -> Vec<Value> {
    let page = message(gateway.get(&format!("/api/v1/talk/threads/{thread}/messages")).signed(admin), StatusCode::OK);
    page.await["lines"].as_array().cloned().unwrap_or_default()
}

/// The lines of a chat once `ready` holds for them: the chat writes when the request has ended, a moment later.
async fn lines_when(gateway: &Gateway, admin: &str, thread: &str, ready: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let mut found = Vec::new();
    for _ in 0..300 {
        found = lines(gateway, admin, thread).await;
        if ready(&found) {
            return found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    found
}

fn texts(lines: &[Value]) -> Vec<String> {
    lines.iter().map(|line| line["text"].as_str().unwrap_or_default().to_string()).collect()
}

#[tokio::test]
async fn a_typed_phrase_and_its_answer_come_into_the_general_chat_with_the_work_it_began() {
    let llm = ChatStub::start().await;
    llm.set_responder(|request| by_agent(request).then(|| agent_made(request, "Часы с секундами.")));
    llm.set_reply("Сейчас полдень.");
    let (gateway, admin) = with_brain(&llm).await;
    let listed = threads(&gateway, &admin).await;
    let main = listed["main"]["id"].as_str().expect("a general chat").to_string();
    assert_eq!(listed["main"]["kind"], "main");
    assert_eq!(listed["projects"], json!([]));

    message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Который час?" })), StatusCode::OK).await;
    let said = lines_when(&gateway, &admin, &main, |lines| lines.len() >= 2).await;
    assert_eq!(texts(&said), ["Который час?", "Сейчас полдень."]);
    assert_eq!((said[0]["who"].clone(), said[0]["channel"].clone()), (json!("person"), json!("computer")));
    assert_eq!(said[1]["who"], "character");

    // The old template's words begin a widget: the answer carries the work's card, drawn as «Сейчас» draws it.
    let began = message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Сделай виджет: часы с секундами" })),
        StatusCode::OK,
    )
    .await;
    let work = began["work"].as_str().expect("a work").to_string();
    let said =
        lines_when(&gateway, &admin, &main, |lines| lines.iter().any(|line| line["card"]["kind"] == "work")).await;
    let carried = said.iter().find(|line| line["card"]["kind"] == "work").expect("a line with the work's card");
    assert_eq!((carried["who"].clone(), carried["card"]["work"].clone()), (json!("character"), json!(work)));
    assert_eq!(carried["card"]["title"], "Часы с секундами");
    assert_eq!(carried["card"]["folded"], false, "the work's only line is drawn whole");
    assert!(carried["card"]["card"]["id"].as_str().is_some_and(|id| id == format!("work:{work}")), "{carried}");

    // «Сейчас» gives the card one verb and says the chat has it.
    let now = message(gateway.get("/api/v1/client/now").signed(&admin), StatusCode::OK).await;
    let card = now["sections"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|section| section["cards"].as_array().cloned().unwrap_or_default())
        .find(|card| card["from"]["id"] == json!(work))
        .expect("the work in «Сейчас»");
    assert!(card["verb"]["text"].as_str().is_some_and(|text| !text.is_empty()), "{card}");
    assert_eq!(card["chat"], true);
    gateway.stop().await;
}

#[tokio::test]
async fn a_project_made_by_voice_has_its_folder_and_takes_the_phrases_that_name_it() {
    let llm = ChatStub::start().await;
    llm.set_reply("Ищу грузчиков.");
    let (gateway, admin) = with_brain(&llm).await;
    let asked = llm.requests().len();
    let made = message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Заведи проект Переезд" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(made["said"], "Проект «Переезд» заведён: свой разговор, папка и регулярные дела.");
    assert_eq!(llm.requests().len(), asked, "the layer made it, not the model");
    let listed = threads(&gateway, &admin).await;
    let project = listed["projects"][0].clone();
    assert_eq!((project["title"].clone(), project["folder"].clone()), (json!("Переезд"), json!("Projects/Переезд")));
    let id = project["id"].as_str().expect("an id").to_string();
    let folder =
        message(gateway.get("/api/v1/folders/browse?address=files/project/Переезд").signed(&admin), StatusCode::OK)
            .await;
    assert_eq!(folder["total"], 0, "the folder is there, empty: {folder}");
    let again = message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Создай проект переезд" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(again["said"], "Проект «Переезд» уже есть.");

    // A phrase in the general chat that names the project goes into it; one typed in the open project too.
    message(
        gateway
            .post("/api/v1/talk")
            .signed(&admin)
            .json(&json!({ "text": "В проекте переезд найди грузчиков на субботу" })),
        StatusCode::OK,
    )
    .await;
    message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "А ещё коробки", "thread": id })),
        StatusCode::OK,
    )
    .await;
    let said = lines_when(&gateway, &admin, &id, |lines| lines.len() >= 4).await;
    assert_eq!(
        texts(&said),
        ["В проекте переезд найди грузчиков на субботу", "Ищу грузчиков.", "А ещё коробки", "Ищу грузчиков."]
    );
    let main = listed["main"]["id"].as_str().unwrap().to_string();
    let general = texts(&lines(&gateway, &admin, &main).await);
    assert!(!general.iter().any(|text| text.contains("грузчиков") || text.contains("коробки")), "{general:?}");

    // «Что в проекте „Переезд“?» — said with no model.
    let what = message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Что в проекте переезд?" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(what["said"], "В проекте «Переезд» сейчас ничего не идёт и ничего не ждёт вас.");

    // Renamed, archived, deleted; a general chat is never deleted.
    let renamed = message(
        gateway
            .patch(&format!("/api/v1/talk/threads/{id}"))
            .signed(&admin)
            .json(&json!({ "title": "Переезд в Тбилиси" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(
        (renamed["title"].clone(), renamed["folder"].clone()),
        (json!("Переезд в Тбилиси"), json!("Projects/Переезд"))
    );
    let archived = message(
        gateway.patch(&format!("/api/v1/talk/threads/{id}")).signed(&admin).json(&json!({ "archived": true })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(archived["archived"], true);
    message(gateway.delete(&format!("/api/v1/talk/threads/{main}")).signed(&admin), StatusCode::NOT_FOUND).await;
    message(gateway.delete(&format!("/api/v1/talk/threads/{id}")).signed(&admin), StatusCode::OK).await;
    assert_eq!(threads(&gateway, &admin).await["projects"], json!([]));
    gateway.stop().await;
}

#[tokio::test]
async fn whats_up_reads_the_top_row_of_now() {
    let llm = ChatStub::start().await;
    let (gateway, admin) = with_brain(&llm).await;
    let said = message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Что там у меня?" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(said["said"], "Сейчас ничего не идёт и ничего не ждёт вас.");
    // «Открой проекты» is the panel's place, never a work named so; no panel listens here.
    let place =
        message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Открой проекты" })), StatusCode::OK)
            .await;
    assert_eq!(place["said"], "Пульт сейчас не открыт.");
    assert!(llm.requests().is_empty(), "the layer answered, not the model");
    gateway.stop().await;
}
