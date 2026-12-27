//! Files at the chat's line end to end (docs/plans/chat-attach.md): a file goes up to the holding place, the message
//! takes it, the gateway places it in the chat's folder (a free name when it is taken) and the model gets its text,
//! cut to the budget. A message of files alone asks the model what they are. A station's own gateway takes no files.

mod fakes;
mod support;

use fakes::ChatStub;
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

async fn signed_in(gateway: &Gateway) -> String {
    let setup = message(
        gateway.post("/api/v1/auth/setup").json(&json!({ "password": "admin-password-1" })),
        StatusCode::CREATED,
    );
    setup.await["token"].as_str().expect("a token").to_string()
}

/// A gateway whose brain is the stub, signed in as its admin.
async fn with_brain(llm: &ChatStub) -> (Gateway, String) {
    let vars = [("DIALOG_PROVIDER", "openai"), ("LLM_BASE_URL", llm.url.as_str()), ("LLM_MODEL", "test-llm")];
    let gateway = Gateway::start(&vars).await;
    let admin = signed_in(&gateway).await;
    (gateway, admin)
}

/// The file goes up to the holding place: its id.
async fn upload(gateway: &Gateway, admin: &str, name: &str, bytes: Vec<u8>) -> Value {
    let path = format!("/api/v1/talk/files?name={}", urlencoding(name));
    message(gateway.post(&path).signed(admin).body(bytes), StatusCode::OK).await
}

fn urlencoding(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// What the person's last message to the model said.
fn last_asked(llm: &ChatStub) -> String {
    let requests = llm.requests();
    let request = requests.last().expect("the model was asked");
    let messages = request["messages"].as_array().cloned().unwrap_or_default();
    let said = messages.iter().rev().find(|message| message["role"] == "user").expect("the person's message");
    said["content"].as_str().map(str::to_string).unwrap_or_else(|| said["content"].to_string())
}

async fn lines_when(gateway: &Gateway, admin: &str, thread: &str, ready: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let mut found = Vec::new();
    for _ in 0..300 {
        let page =
            message(gateway.get(&format!("/api/v1/talk/threads/{thread}/messages")).signed(admin), StatusCode::OK);
        found = page.await["lines"].as_array().cloned().unwrap_or_default();
        if ready(&found) {
            return found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    found
}

#[tokio::test]
async fn a_file_goes_with_the_message_into_the_chat_folder_and_its_text_to_the_model() {
    let llm = ChatStub::start().await;
    llm.set_reply("Смета на три позиции.");
    let (gateway, admin) = with_brain(&llm).await;
    let threads = message(gateway.get("/api/v1/talk/threads").signed(&admin), StatusCode::OK).await;
    let main = threads["main"]["id"].as_str().expect("a general chat").to_string();

    let held = upload(&gateway, &admin, "смета.csv", "позиция;цена\nкраска;1200\n".as_bytes().to_vec()).await;
    let id = held["id"].as_str().expect("a held id").to_string();
    assert_eq!(
        (held["name"].clone(), held["kind"].clone(), held["ask"].clone()),
        (json!("смета.csv"), json!("document"), json!(false))
    );
    let listed = message(gateway.get(&format!("/api/v1/talk/files?ids={id}")).signed(&admin), StatusCode::OK).await;
    assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");

    message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Что тут главное?", "files": [id] })),
        StatusCode::OK,
    )
    .await;
    let asked = last_asked(&llm);
    assert!(asked.contains("Что тут главное?"), "{asked}");
    assert!(asked.contains("краска;1200"), "the file's text reaches the model: {asked}");
    let placed = gateway.dir.path().join("files/home/Chat/смета.csv");
    assert!(placed.is_file(), "the copy lands in the home folder «Чат»");

    let said =
        lines_when(&gateway, &admin, &main, |lines| lines.iter().any(|line| line["card"]["kind"] == "files")).await;
    let person = said.iter().find(|line| line["card"]["kind"] == "files").expect("the person's line with its files");
    assert_eq!(person["text"], "Что тут главное?");
    assert_eq!(person["card"]["files"][0]["address"], "files/home/Chat/смета.csv", "{person}");

    // The same name again, without words: a free name, and the model is asked what the files are.
    let again = upload(&gateway, &admin, "смета.csv", "позиция;цена\nобои;800\n".as_bytes().to_vec()).await;
    let again = again["id"].as_str().expect("a held id").to_string();
    message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "", "files": [again] })), StatusCode::OK)
        .await;
    assert!(gateway.dir.path().join("files/home/Chat/смета (2).csv").is_file(), "never over the file there");
    let asked = last_asked(&llm);
    assert!(asked.contains("обои;800") && asked.contains("Скажи коротко"), "{asked}");
    gateway.stop().await;
}

/// The hand check of 25.12: «дай мне это видео» about a film the person had just sent. The model looked for it in the
/// folders, which are closed to a model in the cloud, and a card of every folder came. Now the film is shown by its own
/// name, from the first round; the folder stays closed to the model.
#[tokio::test]
async fn a_film_sent_to_the_chat_is_given_back_by_its_name() {
    let llm = ChatStub::start().await;
    llm.set_reply("Вижу файл.");
    let (gateway, admin) = with_brain(&llm).await;
    let threads = message(gateway.get("/api/v1/talk/threads").signed(&admin), StatusCode::OK).await;
    let main = threads["main"]["id"].as_str().expect("a general chat").to_string();
    let offered = |request: &Value| {
        let tools = request["tools"].as_array().cloned().unwrap_or_default();
        tools.iter().any(|tool| tool["function"]["name"] == "show_in_chat")
    };
    message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Привет" })), StatusCode::OK).await;
    assert!(!llm.requests().iter().any(offered), "nothing to show yet: the tool costs no words");

    let held = upload(&gateway, &admin, "видео.mp4", b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom".to_vec()).await;
    let id = held["id"].as_str().expect("a held id").to_string();
    message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Что на видео?", "files": [id] })),
        StatusCode::OK,
    )
    .await;
    llm.set_responder(move |request| {
        let asked = fakes::agent_asked(request);
        (asked.contains("дай мне это видео") && offered(request)).then(|| {
            if fakes::tool_answers(request).is_empty() {
                fakes::Scripted::call("show_in_chat", json!({ "what": ["видео.mp4"] }))
            } else {
                fakes::Scripted::reply("Вот оно.")
            }
        })
    });
    let ask = json!({ "text": "дай мне это видео" });
    message(gateway.post("/api/v1/talk").signed(&admin).json(&ask), StatusCode::OK).await;
    let shown = |line: &Value| line["results"].as_array().is_some_and(|results| !results.is_empty());
    let lines = lines_when(&gateway, &admin, &main, |lines| lines.iter().any(shown)).await;
    let line = lines.iter().find(|line| shown(line)).unwrap_or_else(|| panic!("the film under the answer: {lines:?}"));
    assert_eq!(line["text"], "Вот оно.");
    assert!(line["results"][0].to_string().contains("видео"), "{line}");
    gateway.stop().await;
}

#[tokio::test]
async fn a_long_text_is_cut_to_the_budget_with_a_note() {
    let llm = ChatStub::start().await;
    llm.set_reply("Длинный.");
    let (gateway, admin) = with_brain(&llm).await;
    let long = "щ".repeat(40_000);
    let held = upload(&gateway, &admin, "длинный.txt", long.into_bytes()).await;
    let id = held["id"].as_str().expect("a held id").to_string();
    message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Прочитай", "files": [id] })),
        StatusCode::OK,
    )
    .await;
    let asked = last_asked(&llm);
    let kept = asked.chars().filter(|letter| *letter == 'щ').count();
    assert_eq!(kept, 30_000, "the budget is 30 000 characters");
    assert!(asked.contains("дальше не показано"), "{}", &asked[asked.len().saturating_sub(300)..]);
    gateway.stop().await;
}

#[tokio::test]
async fn files_over_the_limits_and_unknown_ids_are_refused() {
    let llm = ChatStub::start().await;
    let (gateway, admin) = with_brain(&llm).await;
    let six: Vec<String> = (0..6).map(|n| format!("a-{n:012x}")).collect();
    let (status, _) =
        support::send(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "x", "files": six }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "at most 5 files a message");
    let (status, _) = support::send(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "x", "files": ["a-000000000000"] })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "a file that is not held");
    let (status, _) = support::send(gateway.delete("/api/v1/talk/files/..%2Fsecrets").signed(&admin)).await;
    assert!(status.is_client_error(), "an id is never a path: {status}");
    gateway.stop().await;
}

#[tokio::test]
async fn a_stations_own_gateway_takes_no_files() {
    let gateway = Gateway::start(&[("DUOWAVE_ROLE", "station")]).await;
    let admin = signed_in(&gateway).await;
    let (status, _) =
        support::send(gateway.post("/api/v1/talk/files?name=a.txt").signed(&admin).body("слово".as_bytes().to_vec()))
            .await;
    assert_eq!(status, StatusCode::CONFLICT);
    gateway.stop().await;
}
