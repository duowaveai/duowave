//! The works of the talk end to end (docs/plans/audio-interface.md): the episodes of 12 November — A, B, C, D, E — and
//! the stage's own way («Как это будет»), with a fake brain that answers by what it is asked (the conversation's
//! model apart from the workshop's agent) and, where a station speaks, a fake station. Each test starts its own
//! gateway on a free port and signs in from scratch.

mod fakes;
mod support;

use fakes::{
    agent_asked, agent_built, agent_built_after, agent_changed, by_simple_agent, draft_in, read_as, reads, task_of,
    tool_answers, works_reading, ChatStub, Scripted,
};
use reqwest::StatusCode;
use serde_json::{json, Value};
use support::{bearer, message, until, Gateway};

/// The word said at once when words went into the only work going (step 5 of docs/plans/continuous-talk-b9.md).
fn acked(said: &str) -> bool {
    let words = duowave::talk::pack::of("ru").work;
    words.ack.contains(&said) || words.ack_more.is_some_and(|ways| ways.contains(&said))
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

/// The instructions a request of the stub carries: its system message.
fn system_of(request: &Value) -> String {
    request["messages"][0]["content"].as_str().unwrap_or_default().to_string()
}

/// The workshop's agent asks with the workshop's skill; the conversation's brain with the household's character.
fn by_agent(request: &Value) -> bool {
    system_of(request).starts_with("# The Workshop")
}

/// «Чутьё» deciding what a wish to make something becomes (`shape`): a judge's round, not the brain's.
fn by_judge(request: &Value) -> bool {
    system_of(request).starts_with("You are «Чутьё»")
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

async fn works(gateway: &Gateway, admin: &str, query: &str) -> Vec<Value> {
    let works = message(gateway.get(&format!("/api/v1/works{query}")).signed(admin), StatusCode::OK).await;
    works.as_array().cloned().unwrap_or_default()
}

/// Stage 1, agent-first (stage 3 of docs/plans/agent-first-decisions.md): a wish handed to the home's agent is a work;
/// while the agent builds its widget at the bench with its task, the draft's card names the work at `Working` (the
/// tile plays its making), the plaque «Делаю виджет» has its run, the brain's request carries the block «Сейчас» with
/// the work, and the person reads the same block. Once the agent ends, the draft is checked and the work waits for an
/// answer.
#[tokio::test]
async fn the_brain_knows_the_work_going_on() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("испанские") { ("agent", 0.95) } else { ("self", 0.95) });
    // The agent takes its time over the file; the brain answers at once.
    llm.set_responder(|request| {
        by_simple_agent(request)
            .then(|| agent_built_after(request, "widget", "Испанские слова дня", "Сделано: слова дня.", 2500))
    });
    let (gateway, admin) = with_brain(&llm).await;

    assert_eq!(talk(&gateway, &admin, "Сделай виджет: испанские слова дня").await, "Работаю над этим.");
    let going = works(&gateway, &admin, "?state=working").await;
    assert_eq!(going.len(), 1, "{going:?}");
    let work = &going[0];
    assert_eq!((work["id"].clone(), work["kind"].clone()), (json!("1"), json!("system")), "{work}");
    assert_eq!(work["origin"]["device"], "computer", "the panel's work is the computer's");

    // The draft the agent began at the bench is the work's, being made: the tile and the plaque follow it.
    assert!(until(10_000, || gateway.app.workshop.drafts().len() == 1).await);
    let draft = gateway.app.workshop.drafts()[0].clone();
    assert_eq!(draft.meta.work.as_deref(), Some("1"), "the card names its work");
    assert_eq!(format!("{:?}", draft.meta.stage), "Working");
    let plaque = message(gateway.get("/api/v1/workshop/activity").signed(&admin), StatusCode::OK).await;
    assert!(plaque["jobs"].as_array().unwrap().iter().any(|job| job["draft"] == draft.id.as_str()), "{plaque}");

    // The brain asked on the computer gets the block with the work going on.
    llm.set_reply("Ещё делаю.");
    let said = message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Расскажи, что у нас сейчас происходит" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(said["said"], "Ещё делаю.");
    let asked = llm
        .requests()
        .into_iter()
        .rev()
        .find(|request| !by_simple_agent(request) && !reads(request))
        .expect("the brain was asked");
    let system = system_of(&asked);
    assert!(system.contains("Сейчас (знай, не пересказывай без вопроса):"), "{system}");
    assert!(system.contains("[р1]"), "{system}");

    // The person reads what the brain knows.
    let now = message(gateway.get("/api/v1/talk/now").signed(&admin), StatusCode::OK).await;
    assert_eq!(now["device"], "computer");
    assert!(now["text"].as_str().unwrap().contains("[р1]"), "{now}");

    // The agent finished: the draft is checked, the work is ready, and the block says it waits for an answer.
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    let work = message(gateway.get("/api/v1/works/1").signed(&admin), StatusCode::OK).await;
    assert_eq!(work["state"], "ready", "{work}");
    assert_eq!(format!("{:?}", gateway.app.workshop.card(&draft.id).stage), "Ready");
    let now = message(gateway.get("/api/v1/talk/now").signed(&admin), StatusCode::OK).await;
    assert!(now["text"].as_str().unwrap().contains("- Ждёт ответа [р1]"), "{now}");
    let (status, _) = support::send(gateway.get("/api/v1/works/99").signed(&admin)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    gateway.stop().await;
}

/// The tools a request of the stub offers.
fn tools_of(request: &Value) -> Vec<String> {
    let tools = request["tools"].as_array().cloned().unwrap_or_default();
    tools.iter().map(|tool| tool["function"]["name"].as_str().unwrap_or("").to_string()).collect()
}

/// The last thing the person said in a request of the stub.
fn last_said(request: &Value) -> String {
    let messages = request["messages"].as_array().cloned().unwrap_or_default();
    let user = messages.iter().rev().find(|message| message["role"] == "user");
    user.and_then(|message| message["content"].as_str()).unwrap_or_default().to_string()
}

/// Whether a request carries a tool's answer already (the round after a call).
fn answered(request: &Value) -> bool {
    request["messages"].as_array().is_some_and(|messages| messages.iter().any(|message| message["role"] == "tool"))
}

async fn talk(gateway: &Gateway, admin: &str, text: &str) -> String {
    let said = message(gateway.post("/api/v1/talk").signed(admin).json(&json!({ "text": text })), StatusCode::OK).await;
    said["said"].as_str().unwrap_or_default().to_string()
}

/// Episodes A and C of 12 November, agent-first: a wish in one's own words — no «сделай виджет», nothing going on —
/// the face gives to the home's agent through `work_start`, the person's words as said; the person hears the gateway's
/// hand-over phrase, not a phrase dictated to repeat: the model is asked once, never to retell the tool's answer. The
/// agent builds at the bench with its task: one work, one draft of a widget, tied to each other. (The face's own
/// «Делаю: …» is gone with its builds: the hand-over phrase replaces it.)
#[tokio::test]
async fn a_wish_in_ones_own_words_starts_one_work_and_nothing_is_dictated() {
    let llm = ChatStub::start().await;
    llm.set_responder(|request| {
        if by_simple_agent(request) {
            return Some(agent_built_after(request, "widget", "Испанский: слова дня", "Сделано: слова дня.", 300));
        }
        let wish = last_said(request).contains("испанский") && !answered(request);
        (wish && tools_of(request).contains(&"work_start".to_string())).then(|| {
            Scripted::call(
                "work_start",
                json!({ "brief": "Я учу испанский. Хочу каждый день новые слова, и чтобы знакомые подсвечивались." }),
            )
        })
    });
    let (gateway, admin) = with_brain(&llm).await;

    let said =
        talk(&gateway, &admin, "Я учу испанский. Хочу каждый день новые слова, и чтобы знакомые подсвечивались.").await;
    assert_eq!(said, "Работаю над этим.", "the hand-over's own phrase");
    let brain: Vec<Value> = llm
        .requests()
        .into_iter()
        .filter(|request| !by_simple_agent(request) && !by_judge(request) && !reads(request))
        .collect();
    assert_eq!(brain.len(), 1, "the hand-over's phrase is said as it is: no second round");
    let system = system_of(&brain[0]);
    assert!(system.contains("никогда не диктуй человеку, какую фразу сказать"), "{system}");
    assert!(system.contains("отвечай на том языке, на котором тебя спросили"), "{system}");
    let tools = tools_of(&brain[0]);
    assert!(tools.contains(&"work_start".to_string()) && tools.contains(&"work_do".to_string()), "{tools:?}");

    // One work, one draft — of a widget, the work's, with the whole wish.
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    let all = works(&gateway, &admin, "").await;
    assert_eq!(all.len(), 1, "{all:?}");
    let work = &all[0];
    assert_eq!(work["brief"], "Я учу испанский. Хочу каждый день новые слова, и чтобы знакомые подсвечивались.");
    assert_eq!(work["title"], "Испанский: слова дня", "the thing is called what its maker named it");
    assert_eq!(
        (work["origin"]["activator"].clone(), work["origin"]["device"].clone()),
        (json!("text"), json!("computer"))
    );
    let drafts = gateway.app.workshop.drafts();
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].meta.work.as_deref(), Some("1"), "the card names its work");
    assert_eq!(
        (work["made"][0]["kind"].clone(), work["made"][0]["id"].clone()),
        (json!("widget"), json!(drafts[0].id))
    );

    // The next request remembers the exchange — as the work's line, not as a phrase of ours: a phrase of ours in the
    // history is a pattern the model said without doing anything (live 14.11).
    llm.set_reply("Пожалуйста.");
    assert_eq!(talk(&gateway, &admin, "Спасибо!").await, "Пожалуйста.");
    let last = llm.requests().into_iter().rev().find(|request| !by_simple_agent(request) && !reads(request)).unwrap();
    let remembered = last["messages"].to_string();
    assert!(remembered.contains("[р1]"), "{remembered}");
    gateway.stop().await;
}

/// A wish like the thing of the last half hour, agent-first: the layer's «Поправить … — или сделать новую?» is gone
/// with the face's builds (the reader reads no new thing, a wish goes to the home's agent whole, and the agent, who
/// sees its drafts, decides). What stays the layer's: each wish is its own work — never lost, never merged by a guess —
/// and «как там виджет?» with two going is «Какую: … или …?», while one named by its label is said from its progress.
#[tokio::test]
async fn a_wish_like_a_recent_thing_is_a_question_and_the_status_is_the_works_own() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("испан") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        if by_simple_agent(request) {
            return Some(agent_built_after(request, "widget", "Испанский", "Сделано.", 3000));
        }
        reads(request).then(|| read_as(works_reading(&last_said(request)).unwrap_or(json!({ "act": "talk" }))))
    });
    let (gateway, admin) = with_brain(&llm).await;
    assert_eq!(talk(&gateway, &admin, "Хочу виджет со словами по-испански").await, "Работаю над этим.");

    // The same wish again: a work of its own for the agent; no question of the layer, no word of the face's model.
    let brain = || {
        llm.requests()
            .iter()
            .filter(|request| !by_simple_agent(request) && !by_judge(request) && !reads(request))
            .count()
    };
    let asked = brain();
    assert_eq!(
        talk(&gateway, &admin, "Хочу ещё виджет с испанскими словами на каждый день").await,
        "Работаю над этим."
    );
    assert_eq!(brain(), asked, "the hand-over is «Чутьё»'s, not the face's");
    let all = works(&gateway, &admin, "").await;
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.iter().all(|work| work["kind"] == "system"), "{all:?}");

    // How it goes: two go on now, so the layer asks which; one named by its label, from the work's progress.
    let which = talk(&gateway, &admin, "Как там виджет?").await;
    assert!(which.starts_with("Какую: «") && which.ends_with("»?"), "{which}");
    let status = talk(&gateway, &admin, "Как там р1?").await;
    assert!(status.contains(": идёт "), "{status}");
    gateway.stop().await;
}

/// Episodes E and D of 12 November, agent-first. E: what is added while the thing is made goes into the same work —
/// the home's agent gets the words on the way; one draft, one work, one «Готово». D: a change of the finished thing
/// goes on with the agent that made it — a work of its own with the earlier talk — and the agent changes the same
/// draft with the new task: the draft's new version, not a second draft.
#[tokio::test]
async fn an_addition_goes_into_the_work_going_on_and_a_change_of_a_ready_thing_is_its_new_version() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("испанский") { ("agent", 0.95) } else { ("self", 0.95) });
    let made: std::sync::Arc<std::sync::Mutex<Option<String>>> = Default::default();
    let draft_of = made.clone();
    llm.set_responder(move |request| {
        if by_simple_agent(request) {
            // A turn that begins once its draft is there goes on with it: the words on the way, the change of the
            // ready thing.
            let known = draft_of.lock().unwrap().clone();
            match (tool_answers(request).first().and_then(|made| draft_in(made)), known) {
                (Some(draft), _) => *draft_of.lock().unwrap() = Some(draft),
                (None, Some(draft)) => {
                    return Some(agent_changed(request, &draft, "Готово: слова дня, кнопка произношения."))
                }
                (None, None) => {}
            }
            // Writes for a while, then finishes: the person's words come in between.
            return Some(agent_built_after(request, "widget", "Испанский: слова дня", "Готово: слова дня.", 1500));
        }
        if answered(request) {
            return None;
        }
        // The face names the work it adds to: its label from «Сейчас» (stage 5 of agent-first-decisions.md).
        let said = last_said(request).to_lowercase();
        let named = system_of(request).contains("[р1]");
        if said.contains("кнопк") && named {
            return Some(Scripted::call(
                "work_add",
                json!({ "text": "кнопку, чтобы слушать произношение", "work": "р1" }),
            ));
        }
        (said.contains("покрупнее") && named)
            .then(|| Scripted::call("work_add", json!({ "text": "слова покрупнее", "work": "р1" })))
    });
    let (gateway, admin) = with_brain(&llm).await;
    let mut heard = gateway.app.events.subscribe();

    assert_eq!(talk(&gateway, &admin, "Хочу виджет: испанский, слова дня").await, "Работаю над этим.");
    assert!(until(10_000, || gateway.app.workshop.drafts().len() == 1).await);
    let draft = gateway.app.workshop.drafts()[0].id.clone();
    // E: while the agent works, the brain's tool adds the words to the work going on.
    let added = talk(&gateway, &admin, "Ещё нужна кнопка, чтобы слушать произношение.").await;
    // A word at once, never an echo of the words (the hand check of 11.12, finding 18): one work goes, so it is the
    // pack's short word (step 5 of continuous-talk-b9.md).
    assert!(acked(&added), "{added}");
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    let work = message(gateway.get("/api/v1/works/1").signed(&admin), StatusCode::OK).await;
    assert_eq!(work["state"], "ready", "{work}");
    assert_eq!(work["notes"][0]["text"], "кнопку, чтобы слушать произношение");
    assert_eq!(gateway.app.workshop.drafts().len(), 1, "one draft");
    let mut readies = 0;
    while let Ok(event) = heard.try_recv() {
        if let duowave::core::events::GatewayEvent::WorkChanged { work, change, .. } = event.as_ref() {
            readies += usize::from(change == "ready" && work == "1");
        }
    }
    assert_eq!(readies, 1, "one «Готово»");

    // D: the finished thing changed — the agent's new work on the same draft, its new version.
    let changed = talk(&gateway, &admin, "А слова сделай покрупнее.").await;
    assert!(!changed.is_empty(), "{changed}");
    assert!(until(10_000, || gateway.app.talk.works().get("2").is_some_and(|work| work.result.is_some())).await);
    let again = message(gateway.get("/api/v1/works/2").signed(&admin), StatusCode::OK).await;
    assert_eq!(again["fromWork"], "1", "{again}");
    assert_eq!(
        (again["made"][0]["id"].as_str(), again["state"].as_str()),
        (Some(draft.as_str()), Some("ready")),
        "{again}"
    );
    assert_eq!(gateway.app.workshop.drafts().len(), 1, "still one draft");
    assert_eq!(gateway.app.workshop.card(&draft).work.as_deref(), Some("2"), "the draft is the new work's now");
    gateway.stop().await;
}

/// Steps 7 and 6: what the model spent is in the journal — the request's tokens, every round summed — and in the
/// work's record; an answer the panel shows asks for at most 1500 tokens (its first part said, its details shown,
/// dialog/voice_part.rs; a station's spoken one 600); the request says where its phrase came from.
#[tokio::test]
async fn the_journal_and_the_work_tell_what_the_model_spent_and_a_spoken_answer_is_short() {
    let llm = ChatStub::start().await;
    // «Чутьё» gives the wish to the home's agent (docs/plans/agent-first.md).
    llm.set_sense(|text| if text.contains("курс") { ("agent", 0.95) } else { ("self", 0.95) });
    let (gateway, admin) = with_brain(&llm).await;
    llm.set_reply("Сейчас полдень.");
    assert_eq!(talk(&gateway, &admin, "Который час?").await, "Сейчас полдень.");
    let brain = llm.requests().into_iter().find(|request| !by_agent(request)).unwrap();
    assert_eq!(brain["max_tokens"], 1500, "a screen's answer: a few sentences said, room for its details");

    assert!(until(2000, || !gateway.app.requests.recent_views(5).is_empty()).await);
    let journal = message(gateway.get("/api/v1/requests?device=computer").signed(&admin), StatusCode::OK).await;
    let request = &journal["requests"][0];
    assert_eq!(
        request["tokens"],
        json!({
            "input": 100, "output": 20, "cacheRead": 80, "cacheWrite": 0, "rounds": 1, "model": "test-llm",
            "seat": "fast", "billing": "local", "usdMicro": 0
        }),
        "{request}"
    );
    // Step 6: where the phrase came from — typed on the computer, by the person signed in.
    assert_eq!(
        (request["origin"]["activator"].clone(), request["origin"]["device"].clone()),
        (json!("text"), json!("computer"))
    );
    assert_eq!(request["origin"]["via"], "text");
    assert!(request["origin"]["who"].is_string(), "{request}");

    assert_eq!(talk(&gateway, &admin, "Найди курс доллара").await, "Работаю над этим.");
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| !work.going())).await);
    let work = message(gateway.get("/api/v1/works/1").signed(&admin), StatusCode::OK).await;
    assert_eq!(
        work["tokens"],
        json!({ "input": 100, "output": 20, "cacheRead": 80, "cacheWrite": 0, "rounds": 1 }),
        "{work}"
    );
    // The router's deals (src/router): the agent's run is a deal on the seat «agent» with its work; «Чутьё»'s questions
    // are deals of their own — «сам или агенту» on each phrase, the check of the receipts of the answer in words (the
    // hand-over is not checked); the answer to «Который час?» is on «Быстрая» with its request.
    let listed = message(gateway.get("/api/v1/router/deals").signed(&admin), StatusCode::OK).await;
    let deals = listed["deals"].as_array().unwrap();
    let agent: Vec<&Value> = deals.iter().filter(|deal| deal["seat"] == "agent").collect();
    assert_eq!(agent.len(), 1, "{listed}");
    assert_eq!((agent[0]["work"].as_str(), agent[0]["rounds"].as_u64()), (Some("1"), Some(1)), "{listed}");
    let sense = |key: &str| deals.iter().filter(|deal| deal["seat"] == "sense" && deal["key"] == key).count();
    assert_eq!((sense("sense:agent"), sense("sense:receipts")), (2, 1), "{listed}");
    assert!(deals.iter().any(|deal| deal["seat"] == "fast" && deal["request"].is_string()), "{listed}");
    gateway.stop().await;
}

/// Step 8 on the gateway's side, agent-first (stage 3 of docs/plans/agent-first-decisions.md): the panel's phrase hands
/// the wish to the home's agent and the answer names its work; «который час» stays the brain's. The agent builds the
/// widget at the bench with its task: one work, one draft, tied to each other. The computer's «Готово» is the draft's
/// line, said by the panel — once it says it to its end the question opens, and «да» said after it (`via: answer`)
/// puts the draft on the desk without the model. The old template's words go to the agent the same way: the face is
/// not asked.
#[tokio::test]
async fn the_panels_phrase_begins_a_work_and_its_yes_puts_it_on_the_desk() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| {
        if text.contains("доллар") || text.contains("часы") {
            ("agent", 0.95)
        } else {
            ("self", 0.95)
        }
    });
    llm.set_responder(|request| {
        if !by_simple_agent(request) {
            return None;
        }
        let title = if agent_asked(request).contains("часы") {
            "Часы с секундами"
        } else {
            "Курс доллара"
        };
        Some(agent_built(request, "widget", title, "Сделано."))
    });
    let (gateway, admin) = with_brain(&llm).await;
    let said = message(
        gateway
            .post("/api/v1/talk")
            .signed(&admin)
            .json(&json!({ "text": "Я хочу виджет с курсом доллара", "via": "button", "heard": "home" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!((said["said"].clone(), said["work"].clone()), (json!("Работаю над этим."), json!("1")));
    llm.set_reply("Сейчас полдень.");
    let said =
        message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Который час?" })), StatusCode::OK)
            .await;
    assert_eq!(said["said"], "Сейчас полдень.");
    assert!(said.get("work").is_none(), "no work: {said}");

    // The computer's «Готово»: the draft's line; the panel says it, then listens for the answer.
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    let work = message(gateway.get("/api/v1/works/1").signed(&admin), StatusCode::OK).await;
    assert_eq!(work["result"]["line"], "Курс доллара: готово. На стол или примерить?", "{work}");
    let drafts = gateway.app.workshop.drafts();
    assert_eq!(drafts.len(), 1, "one draft");
    assert_eq!(drafts[0].meta.work.as_deref(), Some("1"), "the card names its work");
    assert_eq!(work["made"][0]["kind"], "widget", "{work}");
    assert_eq!(work["made"][0]["id"], drafts[0].id.as_str(), "{work}");
    let asked = llm.requests().len();
    message(gateway.post("/api/v1/works/1/said").signed(&admin), StatusCode::OK).await;
    let yes = message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Да", "via": "answer", "heard": "home" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(yes["said"], "На столе.");
    assert_eq!(llm.requests().len(), asked, "the answer was the layer's, not the model's");
    assert!(gateway.app.workshop.host().installed(&drafts[0].id).is_some());
    let work = message(gateway.get("/api/v1/works/1").signed(&admin), StatusCode::OK).await;
    assert_eq!((work["state"].clone(), work["result"]["end"].clone()), (json!("done"), json!("desk")), "{work}");

    // The old template's words: a work of the agent too; the face's model never hears them.
    let said = message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Сделай виджет: часы с секундами" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!((said["said"].clone(), said["work"].clone()), (json!("Работаю над этим."), json!("2")));
    let face_heard = |words: &str| {
        llm.requests()
            .iter()
            .any(|request| !by_agent(request) && !by_simple_agent(request) && last_said(request).contains(words))
    };
    assert!(!face_heard("часы с секундами") && !face_heard("Да"), "the template and the answer were not the face's");

    // A work's actions from the panel.
    let done =
        message(gateway.post("/api/v1/works/2/do").signed(&admin).json(&json!({ "action": "status" })), StatusCode::OK)
            .await;
    assert!(done["said"].as_str().is_some_and(|said| !said.is_empty()), "{done}");
    gateway.stop().await;
}

/// Stage 3 of docs/plans/agent-first-decisions.md: a result is shown by what it is, whoever made it. A theme the home's
/// agent made at the bench asks to be applied or tried on; a skill it wrote for the person's task waits off, and the
/// end of the task says what it can do and asks «Включить?» — «да» switches it on, without the model.
#[tokio::test]
async fn an_agents_theme_asks_to_be_applied_and_its_skill_to_be_switched_on() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| {
        if text.contains("тему") || text.contains("навык") {
            ("agent", 0.95)
        } else {
            ("self", 0.95)
        }
    });
    llm.set_responder(|request| {
        if !by_simple_agent(request) {
            return None;
        }
        if agent_asked(request).contains("навык") {
            return Some(match tool_answers(request).as_slice() {
                [] => Scripted::call(
                    "skill_save",
                    json!({ "name": "coffee-orders", "description": "Как заказать кофе", "text": "Сначала размер.", "task": task_of(request) }),
                ),
                _ => Scripted::reply("Записала навык."),
            });
        }
        Some(agent_built(request, "theme", "Ночной лес", "Сделано."))
    });
    let (gateway, admin) = with_brain(&llm).await;

    assert_eq!(talk(&gateway, &admin, "Сделай тему: ночной лес").await, "Работаю над этим.");
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    let theme = message(gateway.get("/api/v1/works/1").signed(&admin), StatusCode::OK).await;
    assert_eq!(theme["made"][0]["kind"], "theme", "{theme}");
    assert_eq!(theme["result"]["line"], "Ночной лес: готово. Применить тему или пока примерить?", "{theme}");

    assert_eq!(talk(&gateway, &admin, "Запомни навык: как у нас заказывают кофе").await, "Работаю над этим.");
    assert!(until(10_000, || gateway.app.talk.works().get("2").is_some_and(|work| work.question.is_some())).await);
    let skill = message(gateway.get("/api/v1/works/2").signed(&admin), StatusCode::OK).await;
    assert_eq!(
        (skill["made"][0]["kind"].clone(), skill["made"][0]["id"].clone()),
        (json!("skill"), json!("coffee-orders"))
    );
    let line = skill["result"]["line"].as_str().unwrap_or_default().to_string();
    assert!(line.ends_with(" Умеет: как заказать кофе. Включить?"), "{line}");
    let store = gateway.app.agent_skills.clone();
    assert!(!store.info("coffee-orders").expect("written").on, "off until the person's «да»");
    let asked = llm.requests().len();
    message(gateway.post("/api/v1/works/2/said").signed(&admin), StatusCode::OK).await;
    let yes = message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Да", "via": "answer", "heard": "home" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(yes["said"], "Включила.");
    assert_eq!(llm.requests().len(), asked, "the answer was the layer's");
    assert!(store.info("coffee-orders").unwrap().on, "switched on");
    gateway.stop().await;
}

/// The event log (docs/plans/course-and-lessons.md, stage 1): the panel's phrase, the work it began and the work's end
/// are one course; the work's page and the request's line read the same story from the phrase.
#[tokio::test]
async fn a_phrase_and_the_work_it_began_are_one_course() {
    let llm = ChatStub::start().await;
    // «Чутьё» gives the wish to the home's agent (docs/plans/agent-first.md); the agent answers in one round.
    llm.set_sense(|text| if text.contains("курсом доллара") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_reply("Сделано: курс доллара.");
    let (gateway, admin) = with_brain(&llm).await;
    let said = message(
        gateway
            .post("/api/v1/talk")
            .signed(&admin)
            .json(&json!({ "text": "Я хочу виджет с курсом доллара", "via": "button", "heard": "home" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(said["work"], "1", "{said}");
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);

    // The request ends after its answer and the work after its run: read until both are in.
    let mut story = Value::Null;
    for _ in 0..100 {
        story = message(gateway.get("/api/v1/courses?work=1").signed(&admin), StatusCode::OK).await;
        let kinds = story["events"].to_string();
        if kinds.contains("\"request.end\"") && kinds.contains("\"work.end\"") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let course = story["course"].as_str().expect("the work has a course").to_string();
    assert!(course.starts_with("c-"), "{story}");
    let events = story["events"].as_array().cloned().unwrap_or_default();
    let kinds: Vec<&str> = events.iter().filter_map(|event| event["kind"].as_str()).collect();
    for kind in ["phrase", "answer", "request.end", "work.start", "work.end"] {
        assert!(kinds.contains(&kind), "{kind} in {kinds:?}");
    }
    assert!(events.iter().all(|event| event["course"] == course.as_str()), "{story}");
    assert_eq!(kinds[0], "phrase", "the story begins with the phrase: {kinds:?}");
    let phrase = &events[0];
    assert_eq!(
        (phrase["text"].clone(), phrase["how"].clone()),
        (json!("Я хочу виджет с курсом доллара"), json!("said"))
    );
    assert!(phrase["who"].as_str().is_some_and(|who| who.starts_with("person-")), "{phrase}");
    let start = events.iter().find(|event| event["kind"] == "work.start").unwrap();
    assert_eq!(start["work"], "1");
    assert_eq!(story["works"], json!(["1"]));

    // The request's line finds the same course.
    let request = phrase["ref"].as_str().and_then(|reference| reference.strip_prefix("requests:")).expect("the ref");
    let by_request =
        message(gateway.get(&format!("/api/v1/courses?request={request}")).signed(&admin), StatusCode::OK).await;
    assert_eq!(by_request["course"], course.as_str());
    let by_id = message(gateway.get(&format!("/api/v1/courses/{course}")).signed(&admin), StatusCode::OK).await;
    assert_eq!(by_id["events"].as_array().map(Vec::len), Some(events.len()));
    gateway.stop().await;
}

/// Change 4 of the hand check of 14.11, agent-first: a run that changed nothing is no «готово» — the home's agent began
/// a draft at the bench and wrote nothing into it, and the draft is «ничего не поменялось», not a template on the
/// desk; «на стол» while the thing is being made puts it there once it is ready and checked, not the template now.
#[tokio::test]
async fn a_run_that_changed_nothing_is_no_ready_and_the_desk_said_on_the_way_waits_for_it() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("Сделай виджет") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        if reads(request) {
            return works_reading(&last_said(request)).map(read_as);
        }
        if !by_simple_agent(request) {
            return None;
        }
        // The agent begins a draft for «пустышка» and writes nothing; the clock it writes, taking its time.
        if agent_asked(request).contains("пустышка") {
            return Some(match tool_answers(request).as_slice() {
                [] => Scripted::call(
                    "new_draft",
                    json!({ "kind": "widget", "title": "Пустышка", "task": task_of(request) }),
                ),
                _ => Scripted::reply("Не понял, что сделать."),
            });
        }
        Some(agent_built_after(request, "widget", "Часы", "Сделано: часы.", 1500))
    });
    let (gateway, admin) = with_brain(&llm).await;

    assert_eq!(talk(&gateway, &admin, "Сделай виджет: пустышка").await, "Работаю над этим.");
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    let work = message(gateway.get("/api/v1/works/1").signed(&admin), StatusCode::OK).await;
    assert_eq!(work["state"], "unfinished", "{work}");
    assert_eq!(work["result"]["line"], "Пустышка: ничего не поменялось. Что сделать?");
    let draft = work["made"][0]["id"].as_str().unwrap().to_string();
    assert!(gateway.app.workshop.card(&draft).unchanged, "the card says so too");

    assert_eq!(talk(&gateway, &admin, "Сделай виджет: часы").await, "Работаю над этим.");
    assert!(until(10_000, || gateway.app.workshop.drafts().len() == 2).await);
    assert_eq!(talk(&gateway, &admin, "На стол").await, "Ещё делаю — поставлю на стол, когда будет готово.");
    let clock = gateway.app.workshop.drafts().into_iter().find(|draft| draft.id != work["made"][0]["id"]).unwrap().id;
    assert!(gateway.app.workshop.host().installed(&clock).is_none(), "not the template now");
    assert!(until(10_000, || gateway.app.talk.works().get("2").is_some_and(|work| work.result.is_some())).await);
    let work = message(gateway.get("/api/v1/works/2").signed(&admin), StatusCode::OK).await;
    assert_eq!(work["result"]["line"], "Часы: готово. На столе.", "{work}");
    assert_eq!(work["state"], "done");
    assert!(gateway.app.workshop.host().installed(&clock).is_some(), "on the desk once ready");
    gateway.stop().await;
}

/// Change 5 of the hand check of 14.11, agent-first: the limits are a queue, not a refusal — «not now» retold by a
/// model once came out as «Делаю…» with nothing begun. The places are the home's agent's now (`agents.at_once`; one
/// here): the next wish is handed over, waits for a free place and is made by itself once the first is done. The
/// talk's line of a build that waits was the face's builds' queue and is gone with them.
#[tokio::test]
async fn a_wish_over_the_limit_waits_in_the_queue_and_starts_by_itself() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("Сделай виджет") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        by_simple_agent(request).then(|| {
            let title = if agent_asked(request).contains("погода") { "Погода" } else { "Часы" };
            agent_built_after(request, "widget", title, "Сделано.", 800)
        })
    });
    let (gateway, admin) = with_brain(&llm).await;
    gateway.app.settings.seed(&duowave::agents::simple::AGENTS_AT_ONCE, &1).unwrap();

    assert_eq!(talk(&gateway, &admin, "Сделай виджет: часы").await, "Работаю над этим.");
    assert!(until(10_000, || gateway.app.workshop.drafts().len() == 1).await);
    assert_eq!(talk(&gateway, &admin, "Сделай виджет: погода").await, "Работаю над этим.");
    // The second waits for the place: nothing of it is made while the first goes on.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(gateway.app.talk.works().get("2").is_some_and(|work| work.going()));
    assert_eq!(gateway.app.workshop.drafts().len(), 1, "the second waits");

    // The first is ready: the second starts by itself, and is made.
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    assert!(until(10_000, || gateway.app.talk.works().get("2").is_some_and(|work| work.result.is_some())).await);
    assert_eq!(gateway.app.workshop.drafts().len(), 2, "two things, one after the other");
    let second = message(gateway.get("/api/v1/works/2").signed(&admin), StatusCode::OK).await;
    assert_eq!(second["result"]["line"], "Погода: готово. На стол или примерить?", "{second}");
    gateway.stop().await;
}

/// A phrase of the panel's microphone: `via` — `button` (said after «Сказать») or `answer` (in the window after a
/// question).
async fn spoken(gateway: &Gateway, admin: &str, text: &str, via: &str) -> String {
    let said = message(
        gateway.post("/api/v1/talk").signed(admin).json(&json!({ "text": text, "via": via, "heard": "home" })),
        StatusCode::OK,
    )
    .await;
    said["said"].as_str().unwrap_or_default().to_string()
}

/// The owner's hand check of 14 November, phrase by phrase (docs/plans/audio-interface.md, «Доводка после проверки
/// руками 14.11»), agent-first. The brain, asked in words, claims what it never did — «Готово: слова теперь крупнее»,
/// as it did that evening; the reader reads every phrase about the works first, so that claim is never heard and the
/// works are done: the wish (the home's agent's now), the addition, «на стол», the change as the same draft's new
/// version, the scrap of speech, a second wish by voice. The face's queue «Начну через …» and the workshop's door are
/// gone with its builds: the second wish is handed over at once and the agent's places decide.
#[tokio::test]
async fn the_hand_check_of_14_november_again() {
    const LIE: &str = "Готово: слова теперь крупнее.";
    let llm = ChatStub::start().await;
    llm.set_sense(|text| {
        if text.contains("Дай мне виджет") || text.contains("курсом доллара") {
            ("agent", 0.95)
        } else {
            ("self", 0.95)
        }
    });
    let made: std::sync::Arc<std::sync::Mutex<Option<String>>> = Default::default();
    let draft_of = made.clone();
    llm.set_responder(move |request| {
        if by_simple_agent(request) {
            let draft = draft_of.lock().unwrap().clone();
            if let Some(draft) = draft.filter(|_| agent_asked(request).contains("покрупнее")) {
                return Some(agent_changed(request, &draft, "Сделано."));
            }
            let title = if agent_asked(request).contains("доллар") {
                "Курс доллара"
            } else {
                "Испанский: слова дня"
            };
            return Some(agent_built_after(request, "widget", title, "Сделано.", 1500));
        }
        let said = last_said(request);
        if reads(request) {
            let reading = if let Some(reading) = works_reading(&said) {
                reading
            } else if said.contains("кнопку") {
                // The reader names the work it adds to, from the picture (stage 5 of agent-first-decisions.md).
                json!({ "act": "add", "thing": "р1", "text": "кнопку, чтобы слушать произношение" })
            } else if said.contains("покрупнее") {
                json!({ "act": "add", "thing": "Испанский", "text": "слова покрупнее" })
            } else if said.starts_with("Ос") {
                json!({ "act": "noise" })
            } else {
                json!({ "act": "talk" })
            };
            return Some(read_as(reading));
        }
        Some(Scripted::reply(LIE))
    });
    let (gateway, admin) = with_brain(&llm).await;
    let mut heard: Vec<String> = Vec::new();
    let all = |gateway: &Gateway| gateway.app.talk.works().all(None, None);

    // 2–3: the wish, and what is added while it is made.
    let said = spoken(&gateway, &admin, "Я учу испанский. Дай мне виджет со словами дня.", "button").await;
    assert_eq!(said, "Работаю над этим.");
    heard.push(said);
    assert!(until(10_000, || gateway.app.workshop.drafts().len() == 1).await);
    let said = spoken(&gateway, &admin, "Ещё кнопку, чтобы слушать произношение, добавь.", "button").await;
    assert!(acked(&said), "{said}");
    heard.push(said);

    // 5: «Готово», and «на стол» in the window after it.
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    message(gateway.post("/api/v1/works/1/said").signed(&admin), StatusCode::OK).await;
    let said = spoken(&gateway, &admin, "На стол.", "answer").await;
    assert_eq!(said, "На столе.");
    heard.push(said);

    // 6: «покрупнее» — the agent goes on with the same draft, not «Готово» out of nothing.
    let draft = gateway.app.workshop.drafts()[0].id.clone();
    *made.lock().unwrap() = Some(draft.clone());
    let said = spoken(&gateway, &admin, "Сделай в испанском слова покрупнее.", "button").await;
    assert!(!said.is_empty() && said != LIE, "{said}");
    heard.push(said);
    let again = gateway.app.talk.works().get("2").expect("the change's work");
    assert_eq!(again.from_work.as_deref(), Some("1"), "{again:?}");
    assert!(until(10_000, || gateway.app.talk.works().get("2").is_some_and(|work| work.result.is_some())).await);
    let again = gateway.app.talk.works().get("2").unwrap();
    assert_eq!(again.bench_draft().map(|made| made.id.clone()), Some(draft), "the same draft's new version");

    // 7: a scrap of speech is asked again. The scrap came that evening in the window after an answer, without the
    // button: the closed window does not take it (docs/plans/audio-interface-2.md, «К2»; since stage 4 of
    // agent-first-decisions.md its reader reads it as noise) — no answer, no work; after the button it is asked again. The workshop's door and its exit in other words are gone
    // with the face's builds (agent-first: the talk packs' door words are out).
    assert_eq!(spoken(&gateway, &admin, "Ос.", "answer").await, "", "the window does not take a scrap");
    let said = spoken(&gateway, &admin, "Ос.", "button").await;
    assert_eq!(said, "Не разобрать. Что сделать?");
    heard.push(said);
    assert_eq!(all(&gateway).len(), 2, "no work out of a scrap: {:?}", all(&gateway));

    // 8: a new wish by voice soon after the first: handed over; how it goes is said from its progress.
    let said = spoken(&gateway, &admin, "Виджет с курсом доллара.", "button").await;
    assert_eq!(said, "Работаю над этим.");
    heard.push(said);
    let said = spoken(&gateway, &admin, "Как там р3?", "button").await;
    assert!(said.contains(": идёт ") || said.contains("готово"), "{said}");
    heard.push(said);

    assert!(!heard.iter().any(|said| said == LIE), "the brain's claim was never said: {heard:?}");
    let titles: Vec<String> = all(&gateway).into_iter().map(|work| work.title).collect();
    assert!(!titles.iter().any(|title| title == "Ос"), "{titles:?}");
    gateway.stop().await;
}

/// «Какую: … или …?» is the layer's question (live 15.11: «Первая.» answered it three times and it was asked again):
/// the action waits, and «первая» does it on the first thing named. Agent-first: the two things are the home's agent's
/// drafts, each its work's, called what the agent named them.
#[tokio::test]
async fn which_one_is_the_layers_question_and_the_first_is_the_first() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("Сделай виджет") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        if reads(request) {
            return works_reading(&last_said(request)).map(read_as);
        }
        by_simple_agent(request).then(|| {
            let title = if agent_asked(request).contains("будильник") {
                "Часы с будильником"
            } else {
                "Часы"
            };
            agent_built(request, "widget", title, "Сделано.")
        })
    });
    let (gateway, admin) = with_brain(&llm).await;
    let ready = |id: &str| {
        let id = id.to_string();
        let works = gateway.app.talk.works();
        move || works.get(&id).is_some_and(|work| work.result.is_some())
    };

    assert_eq!(talk(&gateway, &admin, "Сделай виджет: часы").await, "Работаю над этим.");
    assert!(until(10_000, ready("1")).await);
    assert_eq!(talk(&gateway, &admin, "Сделай виджет: часы с будильником").await, "Работаю над этим.");
    assert!(until(10_000, ready("2")).await);

    assert_eq!(talk(&gateway, &admin, "Как там часы?").await, "Какую: «Часы с будильником» или «Часы»?");
    let first = spoken(&gateway, &admin, "Первая", "answer").await;
    // What came of it, not only that it is done (docs/plans/voiced-results.md, rule 5).
    assert!(first.starts_with("Часы с будильником: Сделано."), "{first}");
    gateway.stop().await;
}

/// A thing removed in the panel reaches its works by its id (live 15.11: a deleted widget stayed «на столе» for the
/// brain and was still found by its name): taken off the desk — in the drafts; its draft deleted too — gone, and
/// named it asks to be made again. Agent-first: the thing is the draft the home's agent made for the work.
#[tokio::test]
async fn a_thing_removed_in_the_panel_is_gone_for_the_talk_by_its_id() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("Сделай виджет") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        if reads(request) {
            return works_reading(&last_said(request)).map(read_as);
        }
        by_simple_agent(request).then(|| agent_built(request, "widget", "Часы", "Сделано."))
    });
    let (gateway, admin) = with_brain(&llm).await;

    assert_eq!(talk(&gateway, &admin, "Сделай виджет: часы").await, "Работаю над этим.");
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    message(gateway.post("/api/v1/works/1/said").signed(&admin), StatusCode::OK).await;
    assert_eq!(spoken(&gateway, &admin, "Да", "answer").await, "На столе.");
    let id = gateway.app.talk.works().get("1").and_then(|work| work.bench_draft().map(|made| made.id.clone()));
    let id = id.expect("its id");
    let end = || gateway.app.talk.works().get("1").and_then(|work| work.result).and_then(|result| result.end);

    // Off the desk: its draft stays.
    message(gateway.delete(&format!("/api/v1/packages/{id}")).signed(&admin), StatusCode::OK).await;
    assert!(until(5_000, || end() == Some(duowave::talk::works::End::Parked)).await, "{:?}", end());
    // The draft deleted too: gone.
    let (status, _) = support::send(gateway.delete(&format!("/api/v1/workshop/drafts/{id}")).signed(&admin)).await;
    assert!(status.is_success(), "{status}");
    assert!(until(5_000, || end() == Some(duowave::talk::works::End::Removed)).await, "{:?}", end());
    let now = message(gateway.get("/api/v1/talk/now").signed(&admin), StatusCode::OK).await;
    assert!(now["text"].as_str().unwrap().contains("«Часы» — убрано"), "{now}");

    assert_eq!(talk(&gateway, &admin, "Как там часы?").await, "«Часы» больше нет — его убрали. Сделать заново?");
    let again = spoken(&gateway, &admin, "Да", "answer").await;
    assert!(!again.is_empty(), "{again}");
    gateway.stop().await;
}

/// A phrase the panel's microphone heard by itself, after `why` it opened: the closed window's.
async fn in_window(gateway: &Gateway, admin: &str, text: &str, why: &str) -> Value {
    let body = json!({ "text": text, "via": "answer", "why": why, "heard": "home", "voice": true });
    message(gateway.post("/api/v1/talk").signed(admin).json(&body), StatusCode::OK).await
}

/// Stage 2 (docs/plans/audio-interface-2.md, «Как это будет», «К2», «К3»), with a brain that behaves badly: asked in
/// words, it says «Готово: сделала.» without a single call, and its reader reads a wish into a new thing whenever it
/// can. The closed window takes «и ещё…» to the work going on and the answers to the questions — the layer's and the
/// brain's own — and lets go of what its reader reads as not said to the home: talk in the room, a new wish it cannot
/// read, never reach the journal, the history or a work. Right after a work was talked about, a phrase it reads so is
/// more for that work (layer 2 of docs/plans/continuous-talk-b9-fixes.md, the owner's check 65 of 20.12). «Хватит» declines the question; nobody's answer leaves it
/// waiting. Agent-first: the wish is the home's agent's, its widget a draft at the bench; the face's «Что-то ещё
/// добавить?» after «Делаю…» is gone with its builds, and «Работаю над этим.» asks nothing. Stage 4 of
/// docs/plans/agent-first-decisions.md: no list of what the window takes — the reader decides with the device's
/// picture, and a follow-up it reads as said to the home («А завтра?» after the brain's answer) is the face's.
#[tokio::test]
async fn the_closed_window_takes_an_answer_and_more_and_lets_go_of_the_rest() {
    const LIE: &str = "Готово: сделала.";
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("курсом валют") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        if by_simple_agent(request) {
            return Some(agent_built_after(request, "widget", "Курс валют", "Сделано.", 1500));
        }
        let said = last_said(request);
        if reads(request) {
            let reading = if said.contains("курсом валют") {
                json!({ "act": "new", "text": "виджет с курсом валют", "title": "Курс валют" })
            } else if said.contains("с погодой") && system_of(request).contains("heard in the open window") {
                // A new wish with no tie to what was just said, heard in the window: noise, as the window's reader is
                // told (a phrase it reads nothing in goes to the face, fix 13 of the recheck of 21.12).
                json!({ "act": "noise" })
            } else if said.contains("с погодой") {
                json!({ "act": "new", "text": "виджет с погодой", "title": "Погода" })
            } else if said.contains("юань") {
                json!({ "act": "add", "thing": "р1", "text": "пусть показывает юань" })
            } else if said.contains("А завтра") || !system_of(request).contains("heard in the open window") {
                json!({ "act": "talk" })
            } else {
                json!({ "act": "noise" })
            };
            return Some(read_as(reading));
        }
        Some(Scripted::reply(if said.contains("Покажи погоду") {
            "Какой город?"
        } else if said.contains("Казань") {
            "В Казани солнечно."
        } else if said.contains("А завтра") {
            "Завтра в Казани дождь."
        } else {
            LIE
        }))
    });
    let (gateway, admin) = with_brain(&llm).await;
    let journal = |gateway: &Gateway| gateway.app.requests.recent_views(100).len();
    let brain_heard = |words: &str| {
        llm.requests()
            .iter()
            .any(|request| !by_simple_agent(request) && !reads(request) && last_said(request).contains(words))
    };

    // Talk in the room and a new wish, said in the window with no work talked about: not taken — no request, no work,
    // no word of the brain.
    let before = journal(&gateway);
    for text in ["А что на ужин?", "Сделай ещё виджет с погодой"] {
        let dropped = in_window(&gateway, &admin, text, "work").await;
        assert_eq!((dropped["said"].clone(), dropped["dropped"].clone()), (json!(""), json!(true)), "{text}");
        assert!(!brain_heard(text), "{text}");
    }
    assert_eq!(journal(&gateway), before, "nothing the window did not take is in the journal");
    assert!(gateway.app.talk.works().all(None, None).is_empty(), "no work without the button");

    // The wish — after the button: a work.
    assert_eq!(spoken(&gateway, &admin, "Я хочу виджет с курсом валют", "button").await, "Работаю над этим.");
    assert!(until(10_000, || gateway.app.workshop.drafts().len() == 1).await);
    // «И ещё…» in the window after the hand-over: the work's, said by the layer; the brain is not asked.
    let added = in_window(&gateway, &admin, "И ещё пусть показывает юань", "work").await;
    assert!(acked(added["said"].as_str().unwrap_or_default()), "{added}");
    assert!(!brain_heard("юань"));
    // More right after it, which the reader reads as not said to the home: the work talked about just now takes it,
    // never let go as noise.
    let more = in_window(&gateway, &admin, "И фон потемнее", "work").await;
    assert!(acked(more["said"].as_str().unwrap_or_default()), "{more}");
    assert!(!brain_heard("фон потемнее"));
    let work = gateway.app.talk.works().get("1").unwrap();
    assert_eq!(work.notes.len(), 2, "{work:?}");
    assert_eq!(gateway.app.talk.works().all(None, None).len(), 1, "no new work without the button");

    // «Готово…»: the panel said it; in the window «какая погода» is no answer — not taken, the lie never heard.
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    message(gateway.post("/api/v1/works/1/said").signed(&admin), StatusCode::OK).await;
    let weather = in_window(&gateway, &admin, "Какая погода?", "ready").await;
    assert_eq!(weather["dropped"], true, "{weather}");
    assert!(!brain_heard("Какая погода"));
    // «Хватит» closes the window: the question is declined, nothing said; it does not wait for the person.
    let enough = in_window(&gateway, &admin, "Хватит", "ready").await;
    assert_eq!((enough["said"].clone(), enough.get("dropped").cloned()), (json!(""), None), "{enough}");
    let question = gateway.app.talk.works().get("1").unwrap().question.expect("the question stays in the record");
    assert_eq!(question.outcome, Some(duowave::talk::works::Outcome::Declined));
    assert!(works(&gateway, &admin, "?waiting=1").await.is_empty(), "declined: nothing waits");

    // The brain's own question: the answer said in the window is the brain's.
    let asked = message(
        gateway
            .post("/api/v1/talk")
            .signed(&admin)
            .json(&json!({ "text": "Покажи погоду", "via": "button", "heard": "home", "voice": true })),
        StatusCode::OK,
    )
    .await;
    assert_eq!((asked["said"].clone(), asked["asks"].clone()), (json!("Какой город?"), json!(true)));
    let answer = in_window(&gateway, &admin, "Казань", "question").await;
    assert_eq!(answer["said"], "В Казани солнечно.");
    assert!(brain_heard("Казань"));
    // Answered: a follow-up in the window is no answer any more, yet its reader reads it as said to the home — the
    // face answers it; talk in the room after it is let go of.
    let after = in_window(&gateway, &admin, "А завтра?", "question").await;
    assert_eq!(after["said"], "Завтра в Казани дождь.", "{after}");
    let room = in_window(&gateway, &admin, "Пойдём гулять", "question").await;
    assert_eq!(room["dropped"], true, "{room}");
    assert!(!brain_heard("Пойдём гулять"));
    gateway.stop().await;
}

/// Finding 20 of the hand check of 09.12 (stage 4 of docs/plans/agent-first-decisions.md): after the home's agent
/// found three comedies and the result was said, «Расскажи больше о фильме «Не смотри наверх»» in the window was let go
/// of. Now the reader decides with the device's picture — the result said here, its films by name — that it is said to
/// the home, and the face answers it with the result whole in its prompt; talk in the room is let go of with no word.
/// Both are in the event log as `window.taken` / `window.dropped`, on the work's course.
#[tokio::test]
async fn the_window_takes_a_question_about_the_result_just_said_and_lets_go_of_noise() {
    const FILMS: &str = "Не смотри наверх";
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("комедии") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        if by_simple_agent(request) {
            return Some(Scripted::reply(
                "Три комедии на вечер: «Не смотри наверх», «Мальчишник в Вегасе», «Отпуск по обмену».",
            ));
        }
        let said = last_said(request);
        if reads(request) {
            let system = system_of(request);
            // The reader sees the films said here by name: a question about one of them is said to the home.
            let about = said.contains(FILMS) && system.contains("Recent on this device") && system.contains(FILMS);
            return Some(read_as(if about { json!({ "act": "talk" }) } else { json!({ "act": "noise" }) }));
        }
        let hot = system_of(request).contains("сатира о комете");
        Some(Scripted::reply(if said.contains(FILMS) && hot {
            "Это сатира о комете, которую никто не хочет замечать."
        } else {
            "Не знаю, о каком фильме речь."
        }))
    });
    let (gateway, admin) = with_brain(&llm).await;

    assert_eq!(talk(&gateway, &admin, "Найди три комедии на вечер").await, "Работаю над этим.");
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    let items = json!({ "items": [
        { "title": FILMS, "sub": "2021" }, { "title": "Мальчишник в Вегасе" }, { "title": "Отпуск по обмену" }
    ]});
    let words = "«Не смотри наверх» — 2021, сатира о комете, которую никто не хочет замечать.\n\
                 «Мальчишник в Вегасе» — 2009.\n«Отпуск по обмену» — 2006.";
    let card = duowave::talk::works::WorkCard { parts: items, words: words.into(), ..Default::default() };
    gateway.app.talk.show_card("1", card).expect("the work");
    message(gateway.post("/api/v1/works/1/said").signed(&admin), StatusCode::OK).await;

    let more = in_window(&gateway, &admin, "Расскажи больше о фильме «Не смотри наверх»", "ready").await;
    assert_eq!(more["said"], "Это сатира о комете, которую никто не хочет замечать.", "{more}");
    let noise = in_window(&gateway, &admin, "Да выключи ты уже этот телевизор", "ready").await;
    assert_eq!((noise["said"].clone(), noise["dropped"].clone()), (json!(""), json!(true)), "{noise}");
    assert!(!llm
        .requests()
        .iter()
        .any(|request| !reads(request) && !by_simple_agent(request) && last_said(request).contains("телевизор")));

    let mut kinds = Vec::new();
    for _ in 0..50 {
        let story = message(gateway.get("/api/v1/courses?work=1").signed(&admin), StatusCode::OK).await;
        kinds = story["events"].as_array().cloned().unwrap_or_default();
        if kinds.iter().any(|event| event["kind"] == "window.dropped") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let of = |kind: &str| kinds.iter().find(|event| event["kind"] == kind).cloned().unwrap_or_default();
    let taken = of("window.taken");
    assert_eq!(
        (taken["text"].clone(), taken["data"]["to"].clone()),
        (json!("Расскажи больше о фильме «Не смотри наверх»"), json!("face")),
        "{kinds:?}"
    );
    let dropped = of("window.dropped");
    assert_eq!(dropped["data"]["why"], "noise", "{kinds:?}");
    gateway.stop().await;
}

/// A phrase sent as the screens send it, read until an event of this type and then given up: the stream is closed.
async fn given_up_at(gateway: &Gateway, admin: &str, text: &str, at: &str) {
    let request = gateway.post("/api/v1/talk").signed(admin).header("accept", "text/event-stream");
    let mut response = request.json(&json!({ "text": text, "via": "text" })).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let (wanted, mut heard) = (format!("\"type\":\"{at}\""), String::new());
    while !heard.contains(&wanted) {
        let chunk = response.chunk().await.unwrap().unwrap_or_else(|| panic!("no {at}: {heard}"));
        heard.push_str(&String::from_utf8_lossy(&chunk));
    }
}

/// «Стоп» of the chat (docs/plans/phone-tasks/README.md, section 5a) is the stream closed. An answer that had begun
/// stays with what was said of it, marked as cut. One with no word yet leaves nothing in the chat, the phrase neither.
/// A task the phrase began goes on. A phrase sent while another is answered stops nothing.
#[tokio::test]
async fn an_answer_given_up_stops_and_the_task_it_began_goes_on() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("виджет") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        if by_simple_agent(request) {
            return Some(agent_built_after(request, "widget", "Часы", "Сделано.", 2500));
        }
        let looked = !tool_answers(request).is_empty();
        match last_said(request) {
            said if said.contains("Расскажи про дождь") && looked => {
                Some(Scripted::reply("Дождь пойдёт вечером.").after(20_000))
            }
            said if said.contains("Расскажи про дождь") => {
                Some(Scripted::call("get_weather", json!({})).saying("Смотрю, что с погодой. "))
            }
            said if said.contains("Молчаливый вопрос") => {
                Some(Scripted::reply("Никто не услышит.").after(20_000))
            }
            said if said.contains("Долгий вопрос") => Some(Scripted::reply("Долгий ответ.").after(1500)),
            said if said.contains("Быстрый вопрос") => Some(Scripted::reply("Быстрый ответ.")),
            // The face is slow over a task's phrase: the task's answer does not wait for its first word.
            said if said.contains("виджет") => Some(Scripted::reply("Никто не услышит.").after(20_000)),
            _ => None,
        }
    });
    let (gateway, admin) = with_brain(&llm).await;
    let threads = message(gateway.get("/api/v1/talk/threads").signed(&admin), StatusCode::OK).await;
    let chat = format!("/api/v1/talk/threads/{}/messages", threads["main"]["id"].as_str().expect("the chat"));
    let ended = |text: &'static str| {
        let (gateway, admin) = (&gateway, &admin);
        async move {
            for _ in 0..250 {
                let journal = gateway.get("/api/v1/requests?device=computer").signed(admin);
                let journal = message(journal, StatusCode::OK).await;
                let all = journal["requests"].as_array().cloned().unwrap_or_default();
                let one = all.into_iter().find(|one| one["text"] == text).unwrap_or_default();
                if one["status"].as_str().is_some_and(|status| status != "running") {
                    return one["status"].as_str().unwrap().to_string();
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            panic!("«{text}» did not end");
        }
    };

    given_up_at(&gateway, &admin, "Расскажи про дождь", "phrase").await;
    assert_eq!(ended("Расскажи про дождь").await, "cancelled");
    given_up_at(&gateway, &admin, "Молчаливый вопрос", "start").await;
    assert_eq!(ended("Молчаливый вопрос").await, "cancelled");

    let (slow, quick) = tokio::join!(talk(&gateway, &admin, "Долгий вопрос"), talk(&gateway, &admin, "Быстрый вопрос"));
    assert_eq!((slow.as_str(), quick.as_str()), ("Долгий ответ.", "Быстрый ответ."));

    let given = std::time::Instant::now();
    given_up_at(&gateway, &admin, "Сделай виджет: часы", "phrase").await;
    assert!(given.elapsed().as_secs() < 10, "the answer came with the decision: {:?}", given.elapsed());
    assert_eq!(works(&gateway, &admin, "?state=working").await.len(), 1, "the task goes on");
    let done = || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some());
    assert!(until(10_000, done).await, "and comes to its end");

    let lines = message(gateway.get(&chat).signed(&admin), StatusCode::OK).await["lines"].to_string();
    assert!(lines.contains("Расскажи про дождь") && lines.contains("Смотрю, что с погодой."), "{lines}");
    assert!(lines.contains(" … (прервано)") && !lines.contains("Дождь пойдёт вечером."), "{lines}");
    assert!(!lines.contains("Молчаливый вопрос"), "{lines}");
    assert!(lines.contains("Долгий ответ.") && lines.contains("Быстрый ответ."), "{lines}");
    assert!(lines.contains("Сделай виджет: часы"), "the phrase that began a task stays: {lines}");
    gateway.stop().await;
}

/// Two phrases of one person in the chat stand by themselves (docs/plans/improvements.md, «Several people in a home»):
/// a task given while a question is still being answered takes neither the question's answer nor its place, and a
/// question asked beside a task gets no work of it.
#[tokio::test]
async fn a_task_given_while_a_question_is_answered_leaves_the_question_its_answer() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("виджет") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        if by_simple_agent(request) {
            return Some(agent_built_after(request, "widget", "Часы", "Сделано.", 300));
        }
        let asked = last_said(request).contains("Расскажи про дождь");
        match tool_answers(request).len() {
            0 if asked => Some(Scripted::call("get_weather", json!({})).after(700)),
            1 if asked => Some(Scripted::call("get_weather", json!({})).after(700)),
            _ if asked => Some(Scripted::reply("Дождь пойдёт вечером.").after(100)),
            _ => None,
        }
    });
    let (gateway, admin) = with_brain(&llm).await;
    let threads = message(gateway.get("/api/v1/talk/threads").signed(&admin), StatusCode::OK).await;
    let chat = format!("/api/v1/talk/threads/{}/messages", threads["main"]["id"].as_str().expect("the chat"));

    let later = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        ended_with(&gateway, &admin, "Сделай виджет: часы").await
    };
    let (question, task) = tokio::join!(ended_with(&gateway, &admin, "Расскажи про дождь"), later);
    assert_eq!(task["work"], "1", "the task began: {task}");
    let said = question["said"].as_str().unwrap_or_default();
    assert!(said.contains("Дождь пойдёт вечером."), "the question has its own answer: {question}");
    assert!(question["work"].is_null(), "and no work of the task: {question}");

    let lines = message(gateway.get(&chat).signed(&admin), StatusCode::OK).await["lines"].clone();
    let line = |text: &str| {
        let all = lines.as_array().cloned().unwrap_or_default();
        all.into_iter().find(|line| line["text"].as_str().is_some_and(|said| said.contains(text)))
    };
    let (asked, answer) =
        (line("Расскажи про дождь").expect("the question"), line("Дождь пойдёт").expect("the answer"));
    assert!(asked["task"].is_null() && answer["task"].is_null(), "said in the chat, not in the task: {asked} {answer}");
    assert_eq!(works(&gateway, &admin, "").await.len(), 1);
    gateway.stop().await;
}

/// The `done` of a phrase's answer, as the stream of the chat gives it.
async fn ended_with(gateway: &Gateway, admin: &str, text: &str) -> Value {
    let request = gateway.post("/api/v1/talk").signed(admin).header("accept", "text/event-stream");
    let response = request.json(&json!({ "text": text, "via": "text" })).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let heard = response.text().await.unwrap();
    let mut events = heard.lines().filter_map(|line| serde_json::from_str::<Value>(line.strip_prefix("data: ")?).ok());
    events.next_back().filter(|event| event["type"] == "done").unwrap_or_else(|| panic!("«{text}» has no end: {heard}"))
}

/// The page «Работы» (docs/plans/router-and-works.md, decision 17, stage 6а): the list says where each work stands —
/// going, waiting in the queue and why, asking, recent — a question is answered by a button as by voice, and a work
/// has its deals and the model that answered it. Agent-first: the works are the home's agent's; one waits for the
/// time it was asked for (stage 2, `due`) — the face's queue of builds is gone.
#[tokio::test]
async fn the_page_of_works_groups_them_says_why_one_waits_and_answers_a_question_by_a_button() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("виджет") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        by_simple_agent(request).then(|| agent_built_after(request, "widget", "Часы", "Сделано.", 1200))
    });
    let (gateway, admin) = with_brain(&llm).await;

    assert_eq!(talk(&gateway, &admin, "Сделай виджет: часы").await, "Работаю над этим.");
    let later = talk(&gateway, &admin, "Через 10 минут сделай виджет: погода").await;
    assert!(later.starts_with("Начну в "), "{later}");
    let going = works(&gateway, &admin, "?group=going").await;
    assert_eq!(going.len(), 1, "{going:?}");
    assert_eq!((going[0]["id"].clone(), going[0]["group"].clone()), (json!("1"), json!("going")));
    let queued = works(&gateway, &admin, "?group=queued").await;
    assert_eq!(queued.len(), 1, "{queued:?}");
    assert_eq!(queued[0]["id"], "2");
    assert_eq!(queued[0]["wait"]["why"], "due", "it waits for its time: {queued:?}");
    assert_eq!(works(&gateway, &admin, "?group=going,queued").await.len(), 2);
    assert_eq!(works(&gateway, &admin, "").await.len(), 2, "no group — all, as before");
    let (status, _) = support::send(gateway.get("/api/v1/works?group=soon").signed(&admin)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // The clock is ready and asks.
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    let asking = works(&gateway, &admin, "?group=asking").await;
    assert_eq!(asking.iter().map(|work| work["id"].clone()).collect::<Vec<_>>(), [json!("1")], "{asking:?}");
    assert_eq!(asking[0]["result"]["line"], "Часы: готово. На стол или примерить?");
    let (status, _) = support::send(
        gateway.post("/api/v1/works/2/do").signed(&admin).json(&json!({ "action": "answer", "answer": "yes" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "a work waiting asks nothing");
    let (status, _) = support::send(
        gateway.post("/api/v1/works/1/do").signed(&admin).json(&json!({ "action": "answer", "answer": "maybe" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // «На стол» on the page: the same as «да» said aloud, without the model.
    let asked = llm.requests().len();
    let yes = message(
        gateway.post("/api/v1/works/1/do").signed(&admin).json(&json!({ "action": "answer", "answer": "yes" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(yes["said"], "На столе.");
    let draft = gateway.app.talk.works().get("1").unwrap().bench_draft().unwrap().id.clone();
    assert!(gateway.app.workshop.host().installed(&draft).is_some(), "the thing is on the desk");
    assert_eq!(llm.requests().len(), asked, "the answer was the layer's");
    let clock = message(gateway.get("/api/v1/works/1").signed(&admin), StatusCode::OK).await;
    assert_eq!(clock["group"], "recent", "{clock}");
    assert!(works(&gateway, &admin, "?group=asking").await.is_empty());

    // The clock's deals: the agent's answers on the seat «agent», by the stub's model; the work says the same.
    let deals = message(gateway.get("/api/v1/works/1/deals").signed(&admin), StatusCode::OK).await;
    let deals = deals["deals"].as_array().cloned().unwrap_or_default();
    assert!(!deals.is_empty(), "the agent's answers are deals of the work");
    assert!(deals.iter().all(|deal| deal["work"] == "1" && deal["seat"] == "agent"), "{deals:?}");
    assert_eq!(clock["model"]["model"], "test-llm", "{clock}");
    assert_eq!(clock["spent"]["deals"], json!(deals.len()), "{clock}");
    let whole = message(gateway.get("/api/v1/works/1/deals?whole=1").signed(&admin), StatusCode::OK).await;
    assert_eq!(whole["deals"], json!(deals), "its task has this run alone");
    let recent = works(&gateway, &admin, "?group=recent").await;
    assert_eq!(recent[0]["id"], "1");
    let (status, _) = support::send(gateway.get("/api/v1/works/99/deals").signed(&admin)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    gateway.stop().await;
}

/// 27.11, a widget on GLM 5.3: the model's thinking took its whole answer four times running, six and a half minutes,
/// and the work said «ничего не поменялось» as if the agent had chosen to do nothing. Now the agent asks again once,
/// and the work says why it is not finished. Agent-first: the home's agent began the draft at the bench, then its
/// thinking took the answer; its draft says why.
#[tokio::test]
async fn a_run_the_thinking_took_whole_is_asked_again_once_and_says_why_it_is_not_finished() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("Сделай виджет") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        by_simple_agent(request).then(|| match tool_answers(request).as_slice() {
            [] => Scripted::call("new_draft", json!({ "kind": "widget", "title": "Цитата", "task": task_of(request) })),
            _ => Scripted::thought_away(),
        })
    });
    let (gateway, admin) = with_brain(&llm).await;

    assert_eq!(talk(&gateway, &admin, "Сделай виджет: цитата").await, "Работаю над этим.");
    // The agent's task ends with no word («Агент ничего не ответил»); its draft's check says why, a moment later.
    let asks = || gateway.app.talk.works().get("1").is_some_and(|work| work.question.is_some());
    assert!(until(10_000, asks).await);
    let work = message(gateway.get("/api/v1/works/1").signed(&admin), StatusCode::OK).await;
    assert_eq!(work["state"], "unfinished", "{work}");
    assert_eq!(
        work["result"]["line"],
        "Цитата: не доделано. Модель думала слишком долго и не успела написать код. Продолжить?"
    );
    let draft = work["made"][0]["id"].as_str().unwrap().to_string();
    let card = gateway.app.workshop.card(&draft);
    assert!(card.overthought && !card.unchanged, "the card says why, not «ничего не поменялось»");
    let thought = llm.requests().iter().filter(|request| by_simple_agent(request) && answered(request)).count();
    assert_eq!(thought, 2, "asked again once");
    gateway.stop().await;
}

/// The course's events of a kind (rule 4), once the writer's queue is in the table.
fn events_of(gateway: &Gateway, kind: &str) -> Vec<duowave::course::Event> {
    duowave::course::flush(&gateway.app.db);
    let filter = duowave::course::Filter { kinds: vec![kind.into()], ..duowave::course::Filter::default() };
    duowave::course::read(&gateway.app.db, &filter).unwrap().into_iter().map(|stored| stored.event).collect()
}

/// A phrase of the computer's ear through the door, as the Mac's channel sends it.
fn heard(turn: &str, text: &str, opened: duowave::door::Opened, over: Option<&str>) -> duowave::door::Phrase {
    use duowave::door::{Budget, By, Context, Kind, Phrase, Place, To, Who, V};
    Phrase {
        v: V,
        turn: turn.into(),
        text: text.into(),
        lang: None,
        lang_from: None,
        alts: Vec::new(),
        who: Who::default(),
        to: To { agent: None, by: By::Button, name: Some("app".into()), part: None },
        place: Place { device: "computer".into(), room: None, kind: Kind::Computer, screen: true, speaker: true },
        hands: Vec::new(),
        opened,
        context: Context { over: over.map(str::to_string), ..Context::default() },
        budget: Budget { voice: true, first_word_ms: Some(1500), limit_ms: None },
        heard: None,
        at: None,
    }
}

/// A turn of the door to its end: its events.
async fn heard_to_end(gateway: &Gateway, phrase: duowave::door::Phrase) -> Vec<duowave::door::Event> {
    use futures::StreamExt;
    let events = duowave::door::Thinking::phrase(&*gateway.app.thinking, phrase);
    tokio::time::timeout(std::time::Duration::from_secs(15), events.collect::<Vec<_>>()).await.expect("the turn ends")
}

/// Finding 13 of the hand check of 09.12 (stage 5 of docs/plans/agent-first-decisions.md): the smart answer to
/// «подумай, как лучше спланировать переезд», said on the Mac, was cut by «Угу.» heard over it; the face took it as a
/// yes to its offer typed 26 minutes before and added «подробный план переезда…» to the recipes' work, the only one
/// going. Now a phrase that cut the answer answers nothing said before it: the old offer is past its time and closed
/// at the cut, and a bare «угу» over the answer adds nothing, starts nothing, hands nothing over — the face is not even
/// asked. The course keeps the decision: `pick` by the rules, to nowhere, because of the cut.
#[tokio::test]
async fn a_bare_yes_over_a_cut_answer_adds_nothing_and_starts_nothing() {
    use duowave::door::{News, Opened, Outcome, StopWhy, Told, What};
    const PLAN: &str = "собери подробный план переезда по дням";
    const OFFER: &str = "Могу поручить агенту собрать подробный план по дням.";
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("рецепты") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        if by_simple_agent(request) {
            // The recipes take their time: the work goes on through the test.
            return Some(Scripted::reply("Рецепты на неделю собраны.").after(30_000));
        }
        if reads(request) {
            return Some(read_as(json!({ "act": "talk" })));
        }
        if answered(request) {
            return None;
        }
        let said = last_said(request);
        if said.contains("Напиши") {
            return Some(Scripted::call("work_start", json!({ "brief": PLAN, "offer": OFFER })));
        }
        if said.contains("спланировать переезд") {
            return Some(Scripted::reply("Начните с даты, потом коробки по комнатам, потом перевозчик."));
        }
        // What the face did that evening: «Угу» as a yes to the old offer, into the only work going.
        Some(Scripted::call("work_add", json!({ "text": PLAN, "work": "р1" })))
    });
    let (gateway, admin) = with_brain(&llm).await;

    assert_eq!(talk(&gateway, &admin, "Подбери рецепты на неделю").await, "Работаю над этим.");
    // The offer, typed long ago: past its ten minutes on the computer.
    assert_eq!(talk(&gateway, &admin, "Напиши, как спланировать переезд").await, OFFER);
    gateway.app.talk.asked.set_offer_age("computer", std::time::Duration::from_secs(11 * 60));

    // The smart answer by voice, said whole — and cut by «Угу.» heard over it.
    let answer =
        heard_to_end(&gateway, heard("t-plan", "Подумай, как лучше спланировать переезд", Opened::Button, None)).await;
    assert!(
        answer.iter().any(|event| matches!(&event.what, What::Say { text, .. } if text.contains("коробки"))),
        "{answer:?}"
    );
    duowave::door::Thinking::tell(
        &*gateway.app.thinking,
        News::new(Told::Stop { turn: "t-plan".into(), why: StopWhy::Over, heard: None }),
    );
    let cut = heard_to_end(&gateway, heard("t-cut", "Угу.", Opened::Window, Some("t-plan"))).await;
    assert!(!cut.iter().any(|event| matches!(event.what, What::Say { .. })), "nothing said: {cut:?}");
    assert!(
        cut.iter().any(|event| matches!(event.what, What::End { outcome: Outcome::Dropped, .. })),
        "let go: {cut:?}"
    );

    // Nothing added, no new work, no hand-over; the face was not asked.
    let works = gateway.app.talk.works().all(None, None);
    assert_eq!(works.len(), 1, "{works:?}");
    assert!(works[0].notes.is_empty(), "nothing added to the recipes: {:?}", works[0].notes);
    assert!(!llm
        .requests()
        .iter()
        .any(|request| !reads(request) && !by_simple_agent(request) && last_said(request).contains("Угу")));
    assert_eq!(gateway.app.talk.asked.offer_now("computer"), None, "the old offer closed at the cut");
    let picks = events_of(&gateway, "pick");
    let pick = picks.iter().find(|event| event.text.as_deref() == Some("Угу.")).expect("the decision");
    let data = pick.data.clone().unwrap_or_default();
    assert_eq!(
        (data["by"].clone(), data["to"].clone(), data["why"].clone()),
        (json!("rules"), json!("none"), json!("cut"))
    );
    assert_eq!(data["ids"], json!(["1"]), "the picture showed the recipes: {data}");

    // A later stop of the same turn — the switch's «one turn per device» at the next phrase — cuts nothing: the next
    // «Да» is no cut. Said while the recipes go, with nothing open, it is a listener's nod (Б9: «Чутьё»'s `act`), let
    // go; typed, it goes to the face, whose `work_add` on a bare yes to nothing is refused.
    duowave::door::Thinking::tell(
        &*gateway.app.thinking,
        News::new(Told::Stop { turn: "t-plan".into(), why: StopWhy::New, heard: None }),
    );
    let nod = heard_to_end(&gateway, heard("t-yes", "Да", Opened::Button, None)).await;
    assert!(!nod.iter().any(|event| matches!(event.what, What::Say { .. })), "a nod, let go: {nod:?}");
    assert!(!talk(&gateway, &admin, "Да").await.is_empty(), "typed: the face answered");
    assert!(gateway.app.talk.works().get("1").is_some_and(|work| work.notes.is_empty()), "still nothing added");
    let refused = events_of(&gateway, "pick").into_iter().filter_map(|event| event.data);
    assert!(refused.into_iter().any(|data| data["why"] == "nothing_open"), "the refused addition is a pick to nowhere");
    gateway.stop().await;
}

/// Stage 5: the face's offer waits ten minutes on the computer. «Да» within them starts what was offered, through
/// the face's `work_start`; the same «Да» past them answers nothing — the face is told nothing is open, its
/// `work_start` on a bare yes is refused, and nothing starts. Both replies are in the course (`offer.answered`).
#[tokio::test]
async fn an_offer_is_answered_only_while_it_is_open() {
    const PLAN: &str = "собери подробный план переезда по дням";
    const OFFER: &str = "Могу поручить агенту собрать подробный план по дням. Поручить?";
    let llm = ChatStub::start().await;
    llm.set_responder(|request| {
        if by_simple_agent(request) {
            return Some(Scripted::reply("План по дням готов."));
        }
        if answered(request) {
            return tool_answers(request)
                .iter()
                .any(|answer| answer.contains("bare yes answers nothing"))
                .then(|| Scripted::reply("Что именно сделать?"));
        }
        let said = last_said(request);
        if said.contains("переезд") {
            return Some(Scripted::call("work_start", json!({ "brief": PLAN, "offer": OFFER })));
        }
        // A face that takes any «да» for a yes to its offer, open or not: the gateway decides.
        (said == "Да" && system_of(request).contains("Offered here"))
            .then(|| Scripted::call("work_start", json!({ "brief": PLAN })))
    });
    let (gateway, admin) = with_brain(&llm).await;

    assert_eq!(talk(&gateway, &admin, "Как лучше спланировать переезд?").await, OFFER);
    assert!(works(&gateway, &admin, "").await.is_empty(), "only offered");
    assert_eq!(talk(&gateway, &admin, "Да").await, "Работаю над этим.");
    let begun = works(&gateway, &admin, "").await;
    assert_eq!(begun.len(), 1, "{begun:?}");
    assert_eq!(gateway.app.talk.works().get("1").map(|work| work.brief), Some(PLAN.to_string()));
    assert_eq!(gateway.app.talk.asked.offer_now("computer"), None, "answered");

    // Offered again, and the yes comes past its time.
    assert_eq!(talk(&gateway, &admin, "Как лучше спланировать переезд?").await, OFFER);
    gateway.app.talk.asked.set_offer_age("computer", std::time::Duration::from_secs(11 * 60));
    assert_eq!(talk(&gateway, &admin, "Да").await, "Что именно сделать?");
    assert_eq!(gateway.app.talk.works().all(None, None).len(), 1, "nothing started");
    let face = llm
        .requests()
        .into_iter()
        .rev()
        .find(|request| !by_simple_agent(request) && !reads(request) && last_said(request) == "Да")
        .expect("the face was asked");
    assert!(system_of(&face).contains("no longer open"), "{}", system_of(&face));

    let opened = events_of(&gateway, "offer.open");
    assert_eq!(opened.len(), 2, "{opened:?}");
    let answered: Vec<Value> =
        events_of(&gateway, "offer.answered").into_iter().map(|event| event.data.unwrap_or_default()).collect();
    let expired: Vec<Value> = answered.iter().map(|data| data["expired"].clone()).collect();
    assert_eq!(expired, [json!(false), json!(true)], "{answered:?}");
    let refused = events_of(&gateway, "pick")
        .into_iter()
        .filter_map(|event| event.data)
        .any(|data| data["why"] == "nothing_open");
    assert!(refused, "the refused start is a pick to nowhere");
    gateway.stop().await;
}

/// Stage 5: `work_add` names its work. Without one the face is asked back — never the work in focus —, and with
/// «[р2]» while two works go the words go to р2 only.
#[tokio::test]
async fn words_go_only_to_the_work_named() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.starts_with("Сделай виджет") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        if by_simple_agent(request) {
            return Some(Scripted::reply("Сделано.").after(30_000));
        }
        if reads(request) {
            return Some(read_as(json!({ "act": "talk" })));
        }
        if answered(request) {
            let asked_back = tool_answers(request).iter().any(|answer| answer.contains("name the work"));
            return asked_back.then(|| Scripted::reply("К какой работе добавить: р1 или р2?"));
        }
        let said = last_said(request);
        if !said.contains("крупный шрифт") {
            return None;
        }
        Some(if said.contains("р2") {
            Scripted::call("work_add", json!({ "text": "крупный шрифт", "work": "[р2]" }))
        } else {
            Scripted::call("work_add", json!({ "text": "крупный шрифт" }))
        })
    });
    let (gateway, admin) = with_brain(&llm).await;

    assert_eq!(talk(&gateway, &admin, "Сделай виджет: курс валют").await, "Работаю над этим.");
    assert_eq!(talk(&gateway, &admin, "Сделай виджет: погода").await, "Работаю над этим.");
    let notes = |gateway: &Gateway, id: &str| gateway.app.talk.works().get(id).map_or(0, |work| work.notes.len());

    assert_eq!(talk(&gateway, &admin, "Добавь крупный шрифт").await, "К какой работе добавить: р1 или р2?");
    assert_eq!((notes(&gateway, "1"), notes(&gateway, "2")), (0, 0), "no work guessed");
    let title = gateway.app.talk.works().get("2").unwrap().title;
    let said = talk(&gateway, &admin, "Добавь в р2 крупный шрифт").await;
    let ways = duowave::talk::pack::of("ru").work.say.noted.0;
    assert!(ways.iter().any(|way| said == way.replace("{title}", &title)), "{said}");
    assert_eq!((notes(&gateway, "1"), notes(&gateway, "2")), (0, 1), "р2 only");

    let picks: Vec<Value> = events_of(&gateway, "pick").into_iter().filter_map(|event| event.data).collect();
    assert!(
        picks.iter().any(|data| data["by"] == "face" && data["to"] == "none" && data["why"] == "no_work"),
        "{picks:?}"
    );
    assert!(picks.iter().any(|data| data["by"] == "face" && data["to"] == "2"), "{picks:?}");
    gateway.stop().await;
}

/// Stage 5: «Чутьё»'s `agent` names where the phrase goes. `to` an agent's work going on, as the device's picture
/// shows it: the words go to that work — no new work with the old task —, and the course has the pick.
#[tokio::test]
async fn sense_sends_a_phrase_that_goes_on_with_a_work_to_that_work() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| {
        if text.contains("рецепты") || text.contains("прошлым годом") {
            ("agent", 0.95)
        } else {
            ("self", 0.95)
        }
    });
    llm.set_sense_to(|text, prompt| (text.contains("прошлым годом") && prompt.contains("[р1]")).then_some("р1"));
    llm.set_responder(|request| {
        if by_simple_agent(request) {
            return Some(Scripted::reply("Рецепты собраны.").after(30_000));
        }
        reads(request).then(|| read_as(json!({ "act": "talk" })))
    });
    let (gateway, admin) = with_brain(&llm).await;

    assert_eq!(talk(&gateway, &admin, "Подбери рецепты на неделю").await, "Работаю над этим.");
    let added = talk(&gateway, &admin, "И сравни цены с прошлым годом").await;
    let all = gateway.app.talk.works().all(None, None);
    assert!(acked(&added), "{added}");
    assert_eq!(all.len(), 1, "no new work: {all:?}");
    assert_eq!(all[0].notes.len(), 1, "{:?}", all[0].notes);
    let picks: Vec<Value> = events_of(&gateway, "pick").into_iter().filter_map(|event| event.data).collect();
    let went = picks.iter().find(|data| data["by"] == "sense" && data["to"] == "1").expect("the pick");
    assert_eq!((went["why"].clone(), went["p"].clone()), (json!("continues"), json!(0.95)), "{went}");
    assert!(picks.iter().any(|data| data["by"] == "sense" && data["to"] == "new"), "the first was a new task");
    gateway.stop().await;
}

/// The hand check of 11.12 (docs/reviews/2026-12-11-stage-hand-check.md, finding 12): «расскажи больше о втором» after
/// the agent's recipes, with a session going on beside them. The reader read `details`, which named no work and took
/// the one going: «Подробностей нет.», and the history kept that work's status line as the answer. Now `details` is
/// the face's, which has the result whole in its picture and `work_open`, and the history keeps what was said.
#[tokio::test]
async fn details_are_the_faces_with_the_result_and_the_history_keeps_what_was_said() {
    const SECOND: &str = "Курица с рисом готовится сорок минут, рис лучше отварить заранее.";
    let llm = ChatStub::start().await;
    llm.set_sense(|text| {
        if text.starts_with("Найди") || text.starts_with("Следи") {
            ("agent", 0.95)
        } else {
            ("self", 0.95)
        }
    });
    llm.set_responder(|request| {
        if by_simple_agent(request) {
            if agent_asked(request).contains("рецепт") {
                return Some(Scripted::reply("Три рецепта ужина: паста, курица с рисом, овощной суп."));
            }
            return Some(Scripted::reply("Сайт в порядке.").after(30_000));
        }
        if reads(request) {
            let said = last_said(request);
            let reading = if said.contains("о втором") {
                json!({ "act": "details", "thing": "р1" })
            } else {
                works_reading(&said).unwrap_or(json!({ "act": "talk" }))
            };
            return Some(read_as(reading));
        }
        // The face: the second recipe from the card it has whole.
        let card = system_of(request).contains("рис отварить заранее");
        Some(Scripted::reply(if last_said(request).contains("о втором") && card {
            SECOND
        } else {
            "Пожалуйста."
        }))
    });
    let (gateway, admin) = with_brain(&llm).await;

    assert_eq!(talk(&gateway, &admin, "Найди три рецепта ужина").await, "Работаю над этим.");
    assert!(until(10_000, || gateway.app.talk.works().get("1").is_some_and(|work| work.result.is_some())).await);
    let items = json!({ "items": [{ "title": "Паста" }, { "title": "Курица с рисом" }, { "title": "Овощной суп" }] });
    let words = "Паста — 20 минут.\nКурица с рисом — 40 минут, рис отварить заранее.\nОвощной суп — 30 минут.";
    let card = duowave::talk::works::WorkCard { parts: items, words: words.into(), ..Default::default() };
    gateway.app.talk.show_card("1", card).expect("the work");
    assert_eq!(talk(&gateway, &admin, "Следи за сайтом").await, "Работаю над этим.");
    assert!(gateway.app.talk.works().get("2").is_some_and(|work| work.going()), "a work goes on beside the result");

    assert_eq!(talk(&gateway, &admin, "Расскажи больше о втором").await, SECOND);
    let read = llm.requests().iter().any(|request| reads(request) && last_said(request).contains("о втором"));
    assert!(read, "the reader read it first");

    // An act the layer does is kept as it was said: the status of [р2], not a line nobody said.
    let status = talk(&gateway, &admin, "Как там р2?").await;
    assert!(!status.is_empty() && !status.starts_with('('), "{status}");
    assert_eq!(talk(&gateway, &admin, "Спасибо").await, "Пожалуйста.");
    let last = llm.requests().into_iter().rev().find(|request| !by_simple_agent(request) && !reads(request)).unwrap();
    let history: Vec<String> = last["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|message| message["role"] == "assistant")
        .map(|message| message["content"].as_str().unwrap_or_default().to_string())
        .collect();
    assert!(history.contains(&SECOND.to_string()), "{history:?}");
    assert!(history.contains(&status), "the layer's words as said: {history:?}");
    assert!(!history.iter().any(|said| said.contains("Подробностей нет")), "{history:?}");
    gateway.stop().await;
}

/// The owner's checks 70 and 71 of 19.12 (docs/plans/continuous-talk-b.md, Б2): in «Разговор» «Сколько времени?» and
/// «Как ты вообще?» were said to the home, its reader read nothing of them, and the window let them go with no word.
/// Fix 13 of the recheck of 21.12: outside a talk the same — «А-а, как там статус?» after a «Готово» was dropped. A
/// phrase the window hears that nothing could read is the conversation's, in a talk or not: the face answers it; only
/// what the reader reads as noise is let go.
#[tokio::test]
async fn a_phrase_the_window_hears_that_nothing_could_read_is_answered() {
    let llm = ChatStub::start().await;
    llm.set_responder(|request| {
        if reads(request) {
            // The reader says something instead of reading: nothing is read.
            return Some(Scripted::reply("Сейчас посмотрю."));
        }
        Some(Scripted::reply(if last_said(request).contains("Сколько времени") {
            "Без двадцати семь."
        } else {
            "Хорошо."
        }))
    });
    let (gateway, admin) = with_brain(&llm).await;

    let alone = in_window(&gateway, &admin, "Сколько времени?", "ready").await;
    assert_eq!(alone["said"], "Без двадцати семь.", "{alone}");

    gateway.app.talk.talk_stands("computer", true);
    let talking = in_window(&gateway, &admin, "Сколько времени?", "ready").await;
    assert_eq!(talking["said"], "Без двадцати семь.", "{talking}");
    gateway.stop().await;
}
