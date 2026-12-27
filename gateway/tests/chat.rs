//! The chat end to end (docs/plans/own-agent/home-agent.md, stages 6, 8 and 11): a typed phrase and its answer land in
//! the person's general chat, and a widget asked for there brings its work's card; a project made by voice has its
//! folder and takes the phrases that name it; «Сейчас» gives each card one verb. No «done» without a receipt (agent-first,
//! stage 6): a claim no call backs is taken back under the answer, a hand-over is not checked, and what the computer
//! cannot do points to the speaker. Each test starts its own gateway with a fake brain and signs in from scratch.

mod fakes;
mod support;

use fakes::gateway_yandex::GatewayYandex;
use fakes::{ChatStub, StationClient};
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
async fn a_typed_phrase_and_its_answer_come_into_the_general_chat() {
    let llm = ChatStub::start().await;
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
    gateway.stop().await;
}

/// The owner's decision of 19.12 (variant В): an answer on a screen is said by its first part and shown whole. The
/// stream gives the said piece as `phrase` and the details as `details`; `done` says the voice and the text apart; the
/// chat's line keeps the text with its Markdown, and beside it `voice`; the course's `answer` names the voice too.
#[tokio::test]
async fn an_answer_on_a_screen_keeps_its_voice_apart_from_its_text() {
    const ANSWER: &str = "Нашла три рейса, дешевле всего во вторник.\n\n[details]\n\n- **Вт**, 8:10\n- Ср, 9:30";
    const SHOWN: &str = "Нашла три рейса, дешевле всего во вторник.\n\n\n- **Вт**, 8:10\n- Ср, 9:30";
    const VOICE: &str = "Нашла три рейса, дешевле всего во вторник. Подробности в чате.";
    let llm = ChatStub::start().await;
    llm.set_reply(ANSWER);
    let (gateway, admin) = with_brain(&llm).await;
    let main = threads(&gateway, &admin).await["main"]["id"].as_str().expect("a general chat").to_string();
    let events =
        streamed(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Найди рейсы", "voice": true })))
            .await;
    let said: Vec<&str> =
        events.iter().filter(|event| event["type"] == "phrase").filter_map(|event| event["text"].as_str()).collect();
    assert_eq!(said.join(" "), VOICE, "{events:?}");
    assert!(events.iter().any(|event| event["type"] == "details"), "{events:?}");
    let done = events.iter().find(|event| event["type"] == "done").expect("done");
    assert_eq!((done["said"].as_str(), done["written"].as_str()), (Some(VOICE), Some(SHOWN)), "{done}");
    let lines = lines_when(&gateway, &admin, &main, |lines| lines.len() >= 2).await;
    assert_eq!((lines[1]["text"].as_str(), lines[1]["voice"].as_str()), (Some(SHOWN), Some(VOICE)), "{lines:?}");
    assert!(lines[1]["thought"].get("voice").is_none(), "{lines:?}");
    let answer = course_event(&gateway, &admin, "answer").await.expect("the answer in the course");
    assert_eq!(answer["data"]["voice"].as_str(), Some(VOICE), "{answer}");
    // The check of its claims reads the answer as the chat has it, without the voice's own line (fix 36 of
    // docs/plans/continuous-talk-b9-fixes.md: «Никаких подробностей я в чат не отправляла»).
    let checked = llm.checked().first().expect("the check of the answer").to_string();
    assert!(checked.contains("Ср, 9:30") && !checked.contains("Подробности в чате"), "{checked}");
    gateway.stop().await;
}

/// Finding 10 of the hand check of 09.12 (stage 6 of docs/plans/agent-first-decisions.md): the face said «Запускаю…»
/// with no `work_start`. «Чутьё»'s check reads the answer with the turn's receipts — no call — and the face takes the
/// claim back right after the answer, once: said, written under the answer marked as a correction, kept in the talk's
/// history, and `receipt.missing` in the course. An answer that claims nothing is checked and left as it is.
#[tokio::test]
async fn a_claim_no_call_backs_is_taken_back_right_after_the_answer() {
    const CLAIMED: &str = "Запускаю: агент подберёт три фильма на вечер.";
    const TAKEN_BACK: &str = "Нет, я ничего не запустила: скажите, и запущу.";
    let llm = ChatStub::start().await;
    llm.set_reply(CLAIMED);
    llm.set_check(|prompt| {
        if prompt.contains("Запускаю") && prompt.contains("- none: no tool was called in this turn") {
            json!({ "claims": true, "what": "a task was started", "backed": false })
        } else {
            json!({ "claims": false, "what": "", "backed": true })
        }
    });
    // The face asked once more: DuoWave's note, after the talk.
    llm.set_responder(|request| {
        let last = request["messages"].as_array().and_then(|messages| messages.last()).cloned().unwrap_or_default();
        let note = last["content"].as_str().unwrap_or_default();
        note.starts_with("DuoWave's check, not the person").then(|| fakes::Scripted::reply(TAKEN_BACK))
    });
    let (gateway, admin) = with_brain(&llm).await;
    let main = threads(&gateway, &admin).await["main"]["id"].as_str().expect("a general chat").to_string();

    let answered = message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Подбери три фильма на вечер" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(answered["said"], format!("{CLAIMED} {TAKEN_BACK}"), "said right after the answer: {answered}");
    assert_eq!(llm.checked().len(), 1, "one check of the answer");
    let asked_again: Vec<Value> = llm
        .requests()
        .into_iter()
        .filter(|request| request.to_string().contains("DuoWave's check, not the person"))
        .collect();
    assert_eq!(asked_again.len(), 1, "once, never a loop");
    let note = asked_again[0]["messages"].as_array().and_then(|messages| messages.last()).unwrap()["content"].clone();
    let note = note.as_str().unwrap_or_default();
    assert!(note.contains("says a task was started") && note.contains("in Russian"), "{note}");
    assert!(asked_again[0]["tools"].as_array().is_none_or(Vec::is_empty), "no tools for the sentence");

    let said = lines_when(&gateway, &admin, &main, |lines| lines.len() >= 3).await;
    assert_eq!(texts(&said), ["Подбери три фильма на вечер", CLAIMED, TAKEN_BACK]);
    assert_eq!(
        (said[2]["who"].clone(), said[2]["card"].clone()),
        (json!("character"), json!({ "kind": "correction" }))
    );

    // The course keeps it: the claim, the receipts (none), live.
    let request = gateway.app.requests.recent_views(1)[0].id.clone();
    let mut missing = None;
    for _ in 0..100 {
        let story =
            message(gateway.get(&format!("/api/v1/courses?request={request}")).signed(&admin), StatusCode::OK).await;
        missing =
            story["events"].as_array().into_iter().flatten().find(|event| event["kind"] == "receipt.missing").cloned();
        if missing.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let missing = missing.expect("receipt.missing in the request's course");
    assert_eq!((missing["who"].clone(), missing["how"].clone()), (json!("duowave"), json!("guessed")), "{missing}");
    let data = &missing["data"];
    assert_eq!(
        (data["claim"].clone(), data["mode"].clone()),
        (json!("a task was started"), json!("live")),
        "{missing}"
    );
    assert_eq!((data["receipts"].clone(), data["said"].clone()), (json!([]), json!(TAKEN_BACK)), "{missing}");

    // The next answer sees the claim taken back in the talk's history; it claims nothing and is left as it is.
    llm.set_reply("Хорошо.");
    let next = message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Ладно" })), StatusCode::OK);
    assert_eq!(next.await["said"], "Хорошо.");
    assert_eq!(llm.checked().len(), 2, "every answer of the face is checked");
    let last = llm.requests().last().cloned().expect("the face's request");
    let history = last["messages"].to_string();
    assert!(history.contains(&format!("{CLAIMED} {TAKEN_BACK}")), "{history}");
    gateway.stop().await;
}

/// The re-check of 11.12, N48: the face named three dinners on the computer, then an agent's work showed three games
/// in the chat, and «расскажи подробнее о второй» was answered about the second dinner: the face's history held only
/// its own answers. The games shown after the dinners are in the history now, after that answer and before the
/// question, so the list said last is the games'. They are kept with the question the dinners answered, never in the
/// answer: the face copies its own turns (the owner's check of 19.12).
#[tokio::test]
async fn a_result_shown_after_the_answer_comes_before_the_next_question_in_the_faces_history() {
    use duowave::talk::works::{NewWork, WorkCard, WorkResult, WorkState};
    use duowave::talk::{Activator, Origin};
    const DINNERS: &str = "Паста с курицей, запечённый лосось или ризотто с грибами.";
    let llm = ChatStub::start().await;
    llm.set_reply(DINNERS);
    let (gateway, admin) = with_brain(&llm).await;
    let talk = |text: &str| gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": text }));
    message(talk("составь три варианта ужина на пятницу"), StatusCode::OK).await;

    let works = gateway.app.talk.works();
    let games = works.create(NewWork {
        kind: duowave::talk::works::SYSTEM,
        face: None,
        executor: "system".into(),
        target: None,
        title: "Подбери три настольные игры".into(),
        brief: "Подбери три настольные игры для вечера".into(),
        origin: Origin::computer(Activator::Text),
        again: false,
    });
    let ended = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64 + 1;
    works.update(&games.id, |work| {
        work.state = WorkState::Done;
        work.ended_at = Some(ended);
        work.result =
            Some(WorkResult { line: "Три игры на вечер: готово.".into(), ..WorkResult::default() });
        work.card = Some(WorkCard {
            parts: json!({ "items": [
                { "title": "Билет на поезд" }, { "title": "7 чудес" }, { "title": "Кодовые имена" }
            ]}),
            ..WorkCard::default()
        });
    });

    llm.set_reply("«7 чудес» — про древние цивилизации.");
    message(talk("расскажи подробнее о второй"), StatusCode::OK).await;
    let asked = llm
        .requests()
        .into_iter()
        .rfind(|request| {
            let messages = request["messages"].as_array().cloned().unwrap_or_default();
            messages.last().is_some_and(|last| last["content"] == "расскажи подробнее о второй")
        })
        .expect("the face's request");
    let messages = asked["messages"].as_array().unwrap();
    let answer = &messages[messages.len() - 2];
    assert_eq!(answer["role"], "assistant", "{messages:?}");
    assert_eq!(answer["content"], DINNERS, "the answer as it was said");
    let asked_before = &messages[messages.len() - 3];
    assert_eq!(asked_before["role"], "user", "{messages:?}");
    let asked_before = asked_before["content"].as_str().unwrap_or_default();
    assert!(asked_before.starts_with("составь три варианта ужина на пятницу"), "{asked_before}");
    assert!(
        asked_before.contains(&format!(
            "shown in the chat: [р{}] «Подбери три настольные игры», done: «Три игры на вечер: готово.». Its items, in \
             order: 1 «Билет на поезд», 2 «7 чудес», 3 «Кодовые имена».",
            games.id
        )),
        "the games after the dinners: {asked_before}"
    );
    gateway.stop().await;
}

/// The re-check of 11.12, N47: «…потом спроси меня выбором, какой взять…» — the face called `show_card` with buttons
/// twice, was refused with «no «buttons» here» and no reason, the receipt said ok, and the face told the person
/// «Карточка с выбором здесь не открылась — пульт не даёт мне обработать нажатие». The refusal is a refusal now (the
/// receipt `refused`), its words say why and what to do instead, and the check of the face's words gets it to weigh a
/// failure the answer gives with a cause of its own. Since the buttons of docs/plans/chat-flow.md only those that would
/// answer a question are refused.
#[tokio::test]
async fn a_card_refused_says_why_and_what_to_do_and_its_receipt_is_a_refusal() {
    const INVENTED: &str = "Карточка с выбором здесь не открылась — пульт не даёт мне обработать нажатие.";
    const TRUE: &str = "Скажите словами, какой ужин взять.";
    let llm = ChatStub::start().await;
    llm.set_check(|prompt| {
        if prompt.contains("пульт не даёт") {
            json!({ "claims": true, "what": "the panel cannot take a press", "backed": false })
        } else {
            json!({ "claims": false, "what": "", "backed": true })
        }
    });
    llm.set_responder(|request| {
        let last = request["messages"].as_array().and_then(|messages| messages.last()).cloned().unwrap_or_default();
        if last["content"].as_str().unwrap_or_default().starts_with("DuoWave's check, not the person") {
            return Some(fakes::Scripted::reply(TRUE));
        }
        let tools = request["tools"].as_array().cloned().unwrap_or_default();
        if !tools.iter().any(|tool| tool["function"]["name"] == "show_card") {
            return None;
        }
        Some(match fakes::tool_answers(request).is_empty() {
            true => fakes::Scripted::call(
                "show_card",
                json!({ "title": "Ужин на пятницу", "items": [{ "title": "Паста" }, { "title": "Лосось" }],
                        "file": { "url": "https://example.org/a.pdf" },
                        "buttons": [{ "text": "Паста" }, { "text": "Да" }] }),
            ),
            false => fakes::Scripted::reply(INVENTED),
        })
    });
    let (gateway, admin) = with_brain(&llm).await;
    let text = "составь три варианта ужина на пятницу, потом спроси меня выбором, какой взять";
    let answered =
        message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": text })), StatusCode::OK).await;
    let face = llm
        .requests()
        .into_iter()
        .find(|request| !fakes::tool_answers(request).is_empty())
        .expect("the face's round after show_card");
    let refusal = fakes::tool_answers(&face).join("\n");
    assert!(refusal.starts_with("The card was not shown:"), "{refusal}");
    assert!(refusal.contains("buttons[1]: «Да»") && !refusal.contains("«Паста»"), "{refusal}");
    for way in ["does not ask", "nothing is broken", "ask in words", "show_in_chat", "work_start"] {
        assert!(refusal.contains(way), "the refusal says why and what to do instead ({way}): {refusal}");
    }
    let checked = llm.checked();
    assert_eq!(checked.len(), 1, "the face's words are checked");
    let question = checked[0].to_string();
    assert!(question.contains(": err (refused), The card was not shown:"), "the receipt is a refusal: {question}");
    assert!(question.contains("a cause made up is not backed"), "{question}");
    assert_eq!(answered["said"], format!("{INVENTED} {TRUE}"), "the made-up cause is taken back: {answered}");
    gateway.stop().await;
}

const FILMS: &str = "Нашла три фильма:\n1. Тихий берег, 8,1\n2. Звёздный почтальон, 7,6\n3. Последний рейс, 7,2";

/// Whether a request is the hub's question about a card nobody showed (talk/card_check.rs).
fn lays_out(request: &Value) -> bool {
    request["messages"][0]["content"].as_str().unwrap_or_default().starts_with("You lay an answer")
}

/// The chat's `result` cards, once there are `count` of them.
async fn cards_when(gateway: &Gateway, admin: &str, thread: &str, count: usize) -> Vec<Value> {
    let cards = |lines: &[Value]| -> Vec<Value> {
        lines.iter().filter(|line| line["card"]["kind"] == "result").map(|line| line["card"].clone()).collect()
    };
    cards(&lines_when(gateway, admin, thread, |lines| cards(lines).len() >= count).await)
}

/// docs/plans/chat-flow.md, section 2: a quick answer that came as a list with nothing shown is read at once; its card
/// is laid out of its own words after it and stands under it, `card.check` in the course. A card the face showed itself
/// asks nothing more, and its buttons say the person's next phrase. Words are no card; nor is anything in a home with
/// cards switched off.
#[tokio::test]
async fn a_card_nobody_showed_comes_under_the_answer_a_little_later() {
    let llm = ChatStub::start().await;
    llm.set_responder(|request| {
        if lays_out(request) {
            let items = json!([{ "title": "Тихий берег", "value": "8,1", "link": "https://made-up.example/?q=дом" },
                { "title": "Звёздный почтальон", "value": "7,6" }, { "title": "Последний рейс", "value": "7,2" }]);
            let card = json!({ "card": { "title": "Кино", "items": items } });
            return Some(fakes::Scripted::reply(&card.to_string()).after(300));
        }
        let messages = request["messages"].as_array().cloned().unwrap_or_default();
        let asked = fakes::agent_asked(request);
        let after_card = messages.last().is_some_and(|message| message["role"] == "tool");
        Some(match (asked.contains("сериалы"), after_card) {
            (true, false) => fakes::Scripted::call(
                "show_card",
                json!({ "title": "Сериалы", "items": [{ "title": "Маяк", "button": "Серии" }, { "title": "Порт" },
                        { "title": "Дюны" }], "buttons": ["Только новые"] }),
            ),
            _ if asked.contains("совет") => fakes::Scripted::reply("Сходите на «Тихий берег», он лучше всех."),
            _ => fakes::Scripted::reply(FILMS),
        })
    });
    let (gateway, admin) = with_brain(&llm).await;
    let main = threads(&gateway, &admin).await["main"]["id"].as_str().expect("a general chat").to_string();
    let say = |text: &'static str| {
        let request = gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": text }));
        async move { message(request, StatusCode::OK).await["said"].as_str().unwrap_or_default().to_string() }
    };
    let laid = || llm.requests().iter().filter(|request| lays_out(request)).count();

    say("Что идёт в кино?").await;
    let first = lines_when(&gateway, &admin, &main, |lines| texts(lines).iter().any(|text| text == FILMS)).await;
    assert!(texts(&first).iter().any(|text| text == FILMS), "the words are whole: {first:?}");
    assert!(cards_when(&gateway, &admin, &main, 0).await.is_empty(), "and do not wait for the card");
    let cards = cards_when(&gateway, &admin, &main, 1).await;
    assert_eq!(cards.len(), 1, "one card under the answer");
    assert_eq!((&cards[0]["title"], &cards[0]["parts"]["items"][1]["value"]), (&json!("Кино"), &json!("7,6")));
    assert!(!cards[0].to_string().contains("made-up"), "an address nobody gave: {}", cards[0]);
    let checked = course_event(&gateway, &admin, "card.check").await.expect("card.check in the request's course");
    assert_eq!((&checked["data"]["came"], &checked["data"]["by"]), (&json!("made"), &json!("quick")), "{checked}");
    assert_eq!((&checked["data"]["form"], laid()), (&json!("list"), 1), "{checked}");

    // Its own card: asked nothing, and a press says the words that stand on it.
    say("А сериалы?").await;
    let cards = cards_when(&gateway, &admin, &main, 2).await;
    let own = cards.last().expect("the face's own card");
    assert_eq!(own["parts"]["items"][0]["button"]["with"]["text"], "Серии: Маяк", "{own}");
    assert_eq!(
        own["parts"]["buttons"][0],
        json!({ "text": "Только новые", "tap": "say", "with": { "text": "Только новые" } })
    );
    say("Дай совет").await;
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    assert_eq!((laid(), cards_when(&gateway, &admin, &main, 2).await.len()), (1, 2), "nothing more was asked");

    // The home switched «Карточка» off: the words are words.
    let off = gateway.put("/api/v1/skills/duowave-cards").signed(&admin).json(&json!({ "on": false }));
    let off = off.send().await.unwrap();
    assert!(off.status().is_success(), "{}", off.status());
    say("Что ещё идёт в кино?").await;
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    assert_eq!((laid(), cards_when(&gateway, &admin, &main, 2).await.len()), (1, 2), "cards are off");
    gateway.stop().await;
}

/// The same with an agent: its task is ready with its words, then the agent is asked once more, quietly, and the card
/// it shows lands on the task. A question of the person's while that goes is answered as ever.
#[tokio::test]
async fn an_agent_is_asked_for_the_card_it_did_not_show() {
    const TASK: &str = "Найди мне три хороших фильма на вечер";
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("Найди") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        if !fakes::by_simple_agent(request) {
            return Some(fakes::Scripted::reply("Около восьми."));
        }
        let asked = fakes::agent_asked(request);
        if !asked.starts_with("[DuoWave, not the person]") {
            return Some(fakes::Scripted::reply(FILMS));
        }
        let shown = fakes::tool_answers(request).iter().any(|answer| answer.contains("shown"));
        Some(match shown {
            true => fakes::Scripted::reply("done"),
            false => fakes::Scripted::call(
                "show_card",
                json!({ "task": fakes::task_of(request), "title": "Фильмы на вечер",
                        "items": [{ "title": "Тихий берег", "value": "8,1" }, { "title": "Последний рейс" }] }),
            )
            .after(700),
        })
    });
    let (gateway, admin) = with_brain(&llm).await;
    let main = threads(&gateway, &admin).await["main"]["id"].as_str().expect("a general chat").to_string();
    let handed =
        message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": TASK })), StatusCode::OK).await;
    let work = handed["work"].as_str().expect("handed to the agent").to_string();
    let the_work = || gateway.app.talk.works().get(&work).unwrap();
    // `ready` for a moment first: the run has ended, and its whole answer is written with `done`.
    assert!(support::until(10_000, || the_work().state.as_str() == "done").await, "the task ends");
    assert!(the_work().card.is_none(), "its words came first");
    let whole = the_work().result.and_then(|result| result.data).unwrap_or_default();
    assert_eq!(whole, FILMS, "the simple agent's answer keeps its lines");
    let ended_at = the_work().ended_at;
    let asked = gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Во сколько закат?" }));
    assert_eq!(message(asked, StatusCode::OK).await["said"], "Около восьми.");
    assert!(support::until(10_000, || the_work().card.is_some()).await, "the card lands on the task");
    let done = the_work();
    assert_eq!(done.card.as_ref().and_then(|card| card.title.as_deref()), Some("Фильмы на вечер"));
    assert_eq!((done.state.as_str(), done.ended_at), ("done", ended_at), "it ended once");
    let checked = |events: &Value| {
        let events = events["events"].as_array().cloned().unwrap_or_default();
        events.into_iter().find(|event| event["kind"] == "card.check")
    };
    let mut noted = None;
    for _ in 0..100 {
        let story = gateway.get(&format!("/api/v1/courses?work={work}")).signed(&admin);
        noted = checked(&message(story, StatusCode::OK).await);
        if noted.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let noted = noted.expect("card.check in the work's course");
    assert_eq!((&noted["data"]["came"], &noted["work"]), (&json!("shown"), &json!(work)), "{noted}");
    let said = lines(&gateway, &admin, &main).await;
    let all = texts(&said).join("\n");
    assert!(!all.contains("DuoWave, not the person") && !texts(&said).iter().any(|text| text == "done"), "{all}");
    let finished =
        said.iter().filter(|line| line["card"]["kind"] == "work" && line["card"]["work"] == json!(work)).count();
    assert!(finished <= 2, "the card draws again on the task's line, no line of its own: {said:?}");
    gateway.stop().await;
}

/// The same words with the hand-over itself (stage 6 of docs/plans/agent-first-decisions.md): the face writes
/// «Запускаю…» and calls `work_start` in one round. A turn that handed its words to a work is not checked.
#[tokio::test]
async fn an_answer_that_handed_over_is_not_checked() {
    const CLAIMED: &str = "Запускаю: агент подберёт три фильма на вечер.";
    let llm = ChatStub::start().await;
    // Were it asked, the check would take the words back.
    llm.set_check(|_| json!({ "claims": true, "what": "a task was started", "backed": false }));
    llm.set_responder(|request| {
        if fakes::by_simple_agent(request) {
            return Some(fakes::Scripted::reply("Готово: три фильма."));
        }
        let tools = request["tools"].as_array().cloned().unwrap_or_default();
        let offered = tools.iter().any(|tool| tool["function"]["name"] == "work_start");
        (offered && fakes::tool_answers(request).is_empty()).then(|| {
            fakes::Scripted::call("work_start", json!({ "brief": "Подбери три фильма на вечер" })).saying(CLAIMED)
        })
    });
    let (gateway, admin) = with_brain(&llm).await;
    let answered = message(
        gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Подбери три фильма на вечер" })),
        StatusCode::OK,
    )
    .await;
    let said = answered["said"].as_str().unwrap_or_default().to_string();
    assert!(said.starts_with(CLAIMED), "the face's own words are said: {answered}");
    assert!(gateway.app.talk.works().get("1").is_some(), "the work began");
    assert!(llm.checked().is_empty(), "a hand-over is not checked: {said}");
    gateway.stop().await;
}

/// The hand check of 11.12 (docs/reviews/2026-12-11-stage-hand-check.md, finding 10): «как там рецепты?» — the face
/// retold the result of a work done before from its picture, with no call, and the check took it for a thing done now:
/// a false «Поправка». The check gets what the face was shown — the picture's works with their state and result as
/// their records had them before the turn — so a retelling stands: no correction, no `receipt.missing`.
#[tokio::test]
async fn a_done_works_result_retold_with_no_call_stands() {
    const FOUND: &str = "Три рецепта ужина: паста с томатами, курица с рисом и овощной суп.";
    const RETOLD: &str = "Рецепты уже в карточке: паста с томатами, курица с рисом и овощной суп.";
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("Найди") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_reply(RETOLD);
    llm.set_responder(|request| {
        if fakes::by_simple_agent(request) {
            return Some(fakes::Scripted::reply(FOUND));
        }
        fakes::reads(request).then(|| fakes::read_as(json!({ "act": "talk" })))
    });
    // «Чутьё» as the model reads the check: a work shown done with these recipes makes the answer a retelling, which
    // claims nothing; with nothing shown, «уже в карточке» is things found now, with no call.
    llm.set_check(|prompt| {
        let shown = prompt.split_once("The works shown before this turn").map_or("", |(_, rest)| rest);
        let shown = shown.split_once("Receipts of this turn").map_or("", |(shown, _)| shown);
        let retold = shown.contains("[р1]") && shown.contains(": done") && shown.contains("курица с рисом");
        if retold {
            json!({ "claims": false, "what": "", "backed": false })
        } else {
            json!({ "claims": true, "what": "recipes found", "backed": false })
        }
    });
    let (gateway, admin) = with_brain(&llm).await;
    let talk = |text: &'static str| {
        let request = gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": text }));
        async move { message(request, StatusCode::OK).await }
    };

    assert_eq!(talk("Найди три рецепта ужина").await["said"], "Работаю над этим.");
    let done = || gateway.app.talk.works().get("1").is_some_and(|work| work.state.as_str() == "done");
    assert!(support::until(10_000, done).await, "{:?}", gateway.app.talk.works().get("1"));

    let answered = talk("Как там рецепты?").await;
    assert_eq!(answered["said"], RETOLD, "no correction: {answered}");
    let checked = llm.checked();
    assert_eq!(checked.len(), 1, "the face's own words are checked");
    let asked = checked[0]["messages"].to_string();
    assert!(asked.contains("[р1]") && asked.contains(": done"), "the check sees the work shown: {asked}");

    let request = gateway.app.requests.recent_views(1)[0].id.clone();
    let story = message(gateway.get(&format!("/api/v1/courses?request={request}")).signed(&admin), StatusCode::OK);
    let events = story.await["events"].as_array().cloned().unwrap_or_default();
    assert!(!events.iter().any(|event| event["kind"] == "receipt.missing"), "{events:?}");
    gateway.stop().await;
}

/// Finding 26 of the hand check of 09.12 (stage 6 of docs/plans/agent-first-decisions.md): the computer has no alarms
/// (its timers it keeps since the stage's second half: tests/computer_timers.rs). The face's picture says to tell
/// plainly that it cannot be done here — and, once a speaker of the home is on the line, that they can ask on the
/// speaker.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_the_computer_cannot_do_points_to_the_speaker_on_the_line() {
    let llm = ChatStub::start().await;
    llm.set_reply("Здесь не могу.");
    let yandex = GatewayYandex::start().await;
    let yandex_url = yandex.url();
    let gateway = Gateway::start(&[
        ("UNIPROXY_MODE", "gateway"),
        ("DIALOG_PROVIDER", "openai"),
        ("LLM_BASE_URL", &llm.url),
        ("LLM_MODEL", "test-llm"),
        ("YANDEX_UNIPROXY_URL", &yandex_url),
        ("STATION_PAIRING", "open"),
    ])
    .await;
    let setup = message(
        gateway.post("/api/v1/auth/setup").json(&json!({ "password": "admin-password-1" })),
        StatusCode::CREATED,
    );
    let admin = setup.await["token"].as_str().expect("a token").to_string();
    let asked = |text: &'static str| {
        let request = gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": text }));
        async move { message(request, StatusCode::OK).await }
    };
    let picture = || {
        let last = llm.requests().last().cloned().expect("the face's request");
        last["messages"][0]["content"].as_str().unwrap_or_default().to_string()
    };

    asked("Поставь будильник на семь утра").await;
    let alone = picture();
    assert!(alone.contains("- Not here, the speaker's only:") && alone.contains("alarms"), "{alone}");
    assert!(alone.contains("say plainly that it cannot be done here; never say it is done"), "{alone}");

    let headers: &[(&str, &str)] =
        &[("user-agent", "WebSocket++/0.8.2"), ("x-uprx-oauth-token", "y0_test-secret"), ("x-uprx-uid", "123456")];
    let station = StationClient::connect(&format!("ws://127.0.0.1:{}/uni.ws", gateway.port), headers)
        .await
        .expect("the station connects");
    station.synchronize("sync-picture").await;
    asked("Поставь будильник на семь утра").await;
    let beside = picture();
    assert!(
        beside.contains("say plainly that it cannot be done here and that they can ask you on the speaker"),
        "{beside}"
    );
    station.close();
    gateway.stop().await;
}

/// The hand check of 11.12 (docs/reviews/2026-12-11-stage-hand-check.md, finding 3): «Чутьё» said `think`, the fast
/// model was stopped and the smart one answered, yet the line under the answer named the fast one: the stopped one's
/// deal, with no round, named the request first (or its round, when it ended before the verdict came). The line names
/// the model that answered, and so does the request's step.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_line_under_an_answer_thought_again_names_the_smart_model() {
    // The fast model has begun by the verdict; the verdict is there before the fast model's first word.
    for late in [300, 0] {
        thought_again(late).await;
    }
}

async fn thought_again(late: u64) {
    let llm = ChatStub::start().await;
    *llm.state.sense_ms.lock().unwrap() = late;
    llm.set_sense(|_| ("think", 0.95));
    llm.set_responder(|request| {
        let smart = request["model"] == "test-smart";
        let reply = if smart { "Гибрид практичнее." } else { "Электромобиль." };
        Some(fakes::Scripted::reply(reply))
    });
    let vars = [
        ("DIALOG_PROVIDER", "openai"),
        ("LLM_BASE_URL", llm.url.as_str()),
        ("LLM_MODEL", "test-llm"),
        ("LLM_MODEL_SMART", "test-smart"),
    ];
    let gateway = Gateway::start(&vars).await;
    let setup = message(
        gateway.post("/api/v1/auth/setup").json(&json!({ "password": "admin-password-1" })),
        StatusCode::CREATED,
    );
    let admin = setup.await["token"].as_str().expect("a token").to_string();
    let main = threads(&gateway, &admin).await["main"]["id"].as_str().expect("a general chat").to_string();

    let text = "Сравни электромобиль и гибрид для загородных поездок";
    let answered = message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": text })), StatusCode::OK);
    let said = answered.await["said"].as_str().unwrap_or_default().to_string();
    assert_eq!(said, "Гибрид практичнее.");
    let models: Vec<Value> = llm.requests().iter().map(|request| request["model"].clone()).collect();
    assert!(models.contains(&json!("test-smart")), "{models:?}");
    assert!(late == 0 || models.contains(&json!("test-llm")), "the fast one was stopped on its way: {models:?}");

    let answer = |lines: &[Value]| lines.iter().find(|line| line["who"] == "character").cloned();
    let lines = lines_when(&gateway, &admin, &main, |lines| answer(lines).is_some()).await;
    let line = answer(&lines).expect("the answer's line");
    let thought = (line["thought"]["kind"].clone(), line["thought"]["name"].clone());
    assert_eq!(thought, (json!("model"), json!("test-smart")), "{line}");
    let request = gateway.app.requests.recent_views(1).remove(0);
    assert_eq!(request.tokens.as_ref().map(|tokens| tokens.model.as_str()), Some("test-smart"));
    let steps: Vec<&str> = request.steps.iter().filter_map(|step| step.what.as_deref()).collect();
    assert_eq!(steps.last(), Some(&"test-smart"), "{steps:?}");
    gateway.stop().await;
}

/// The hand check of 11.12 (docs/reviews/2026-12-11-stage-hand-check.md, finding 2; check LC18 of
/// docs/plans/landing-chat-tasks-checks.md): typed, a reminder the face set with its tool had no card under the
/// answer — the skill's card stood on the quick path only. It stands now, as an alarm's does: the time large, the
/// reminder's words and when under it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reminder_the_face_sets_has_its_card_under_the_answer() {
    let llm = ChatStub::start().await;
    llm.set_responder(|request| {
        let tools = request["tools"].as_array().cloned().unwrap_or_default();
        if !tools.iter().any(|tool| tool["function"]["name"] == "set_reminder") {
            return None;
        }
        let messages = request["messages"].as_array().cloned().unwrap_or_default();
        if let Some(answer) = messages.last().filter(|message| message["role"] == "tool") {
            return Some(fakes::Scripted::reply(answer["content"].as_str().unwrap_or_default()));
        }
        // A time the quick rule does not read: the model's, with its tool.
        let asked = fakes::agent_asked(request).to_lowercase();
        asked
            .contains("к обеду купить хлеб")
            .then(|| fakes::Scripted::call("set_reminder", json!({ "text": "купить хлеб", "at": "13:00" })))
    });
    let (gateway, admin) = with_brain(&llm).await;
    let main = threads(&gateway, &admin).await["main"]["id"].as_str().expect("a general chat").to_string();

    let asked = gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Напомни к обеду купить хлеб" }));
    message(asked, StatusCode::OK).await;
    let called = llm.requests().iter().any(|request| fakes::agent_asked(request).contains("к обеду"));
    assert!(called, "the face was asked");
    let card = |lines: &[Value]| lines.iter().find(|line| line["card"]["kind"] == "result").cloned();
    let lines = lines_when(&gateway, &admin, &main, |lines| card(lines).is_some()).await;
    let line = card(&lines).unwrap_or_else(|| panic!("no card under the answer: {}", texts(&lines).join(" | ")));
    assert_eq!(line["card"]["parts"]["big"], "13:00", "{line}");
    let cap = line["card"]["parts"]["cap"].as_str().unwrap_or_default();
    assert!(cap.starts_with("купить хлеб · "), "{line}");
    gateway.stop().await;
}

/// A widget asked in the chat brings its work's card (agent-first, stage 3 of docs/plans/agent-first-decisions.md):
/// «Чутьё» gives the wish to the home's agent, the hand-over's line carries the work's card, drawn as «Сейчас» draws it;
/// the agent builds the widget at the bench with its task, and the card shows the draft — its try-on and «На стол» —
/// whoever made it.
#[tokio::test]
async fn a_widget_asked_in_the_chat_brings_its_works_card() {
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("часы") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_responder(|request| {
        fakes::by_simple_agent(request).then(|| fakes::agent_built(request, "widget", "Часы с секундами", "Сделано."))
    });
    let (gateway, admin) = with_brain(&llm).await;
    let main = threads(&gateway, &admin).await["main"]["id"].as_str().expect("a general chat").to_string();

    // The old template's words go to the agent: the answer carries the work's card, drawn as «Сейчас» draws it.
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
    assert!(carried["card"]["card"]["id"].as_str().is_some_and(|id| id == format!("work:{work}")), "{carried}");

    // Once the draft is checked, the work's card shows it, named as the agent named it.
    let ready = || gateway.app.talk.works().get(&work).is_some_and(|work| work.question.is_some());
    assert!(support::until(10_000, ready).await);
    let said = lines_when(&gateway, &admin, &main, |lines| {
        lines.iter().any(|line| line["card"]["kind"] == "work" && line["card"]["title"] == "Часы с секундами")
    })
    .await;
    let carried = said.iter().rev().find(|line| line["card"]["kind"] == "work").expect("the work's card");
    assert_eq!(carried["card"]["title"], "Часы с секундами", "{carried}");
    let draft = gateway.app.workshop.drafts()[0].id.clone();
    assert_eq!(carried["card"]["draft"]["id"], draft.as_str(), "the card shows the agent's draft: {carried}");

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
    let id = project["id"].as_str().expect("an id").to_string();
    // The title in Latin letters and a piece of the project's id (talk/folder_names.rs).
    let name = duowave::talk::folder_names::of_project("Переезд", &id)[0].clone();
    assert!(name.starts_with("pereezd_"), "{name}");
    let kept = json!(format!("Projects/{name}"));
    assert_eq!((project["title"].clone(), project["folder"].clone()), (json!("Переезд"), kept.clone()));
    let browse = format!("/api/v1/folders/browse?address=files/project/{name}");
    let folder = message(gateway.get(&browse).signed(&admin), StatusCode::OK).await;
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
    assert_eq!((renamed["title"].clone(), renamed["folder"].clone()), (json!("Переезд в Тбилиси"), kept));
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

/// The events of a talk's stream, read to its end.
async fn streamed(request: reqwest::RequestBuilder) -> Vec<Value> {
    let response = request.header("accept", "text/event-stream").send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();
    body.split("\n\n")
        .filter_map(|chunk| chunk.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}

/// The event of `kind` in the course of the journal's latest request, once it is written.
async fn course_event(gateway: &Gateway, admin: &str, kind: &str) -> Option<Value> {
    let request = gateway.app.requests.recent_views(1)[0].id.clone();
    for _ in 0..100 {
        let story =
            message(gateway.get(&format!("/api/v1/courses?request={request}")).signed(admin), StatusCode::OK).await;
        let found = story["events"].as_array().into_iter().flatten().find(|event| event["kind"] == kind).cloned();
        if found.is_some() {
            return found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    None
}

/// The status of the journal's latest request.
async fn last_status(gateway: &Gateway, admin: &str) -> Value {
    let journal = message(gateway.get("/api/v1/requests?device=computer").signed(admin), StatusCode::OK).await;
    journal["requests"][0]["status"].clone()
}

/// The hand check of 11.12 (docs/reviews/2026-12-11-stage-hand-check.md, finding 13): the face's tool failed on every
/// round, its words-only round sent the call anyway, and the turn ended with nothing said — `silent`. A turn never ends
/// in silence: the words-only round that sent a call and no words is asked once more, words only; the face that still
/// said nothing is asked with no tools and the turn's receipts to say in a sentence what happened, and the history
/// keeps it; when no sentence comes either, the pack's failure words are said. `answer.empty` in the course.
#[tokio::test]
async fn a_turn_never_ends_in_silence() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    const PHRASE: &str = "Запиши в заметки: купить хлеб";
    const SAID: &str = "Не получилось записать: такого инструмента здесь нет.";
    let llm = ChatStub::start().await;
    // The face calls a tool that fails on every round, even when told to answer in words; `stubborn`: even with no
    // tools offered at all.
    let stubborn = Arc::new(AtomicBool::new(false));
    let calls = stubborn.clone();
    llm.set_responder(move |request| {
        let offered = request["tools"].as_array().is_some_and(|tools| !tools.is_empty());
        let last = request["messages"].as_array().and_then(|messages| messages.last()).cloned().unwrap_or_default();
        let note = last["content"].as_str().unwrap_or_default().starts_with("DuoWave, not the person");
        if offered || (note && calls.load(Ordering::SeqCst)) {
            return Some(fakes::Scripted::call("notes_write", json!({ "text": "купить хлеб" })));
        }
        note.then(|| fakes::Scripted::reply(SAID))
    });
    let (gateway, admin) = with_brain(&llm).await;

    let answered =
        message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": PHRASE })), StatusCode::OK).await;
    assert_eq!(answered["said"], SAID, "{answered}");
    assert_eq!(last_status(&gateway, &admin).await, "answered");
    let requests = llm.requests();
    let words_only: Vec<&Value> = requests.iter().filter(|request| request["tool_choice"] == "none").collect();
    assert_eq!(words_only.len(), 2, "the words-only round that sent a call is asked once more, once");
    let again = words_only[1]["messages"].as_array().cloned().unwrap_or_default();
    let not_run = again.iter().rev().find(|message| message["role"] == "tool").expect("its call answered");
    assert!(
        not_run["content"].as_str().is_some_and(|content| content.contains("not run: the answer had to end in words")),
        "{not_run}"
    );
    let asked: Vec<&Value> =
        requests.iter().filter(|request| request.to_string().contains("DuoWave, not the person")).collect();
    assert_eq!(asked.len(), 1, "the sentence is asked once");
    assert!(asked[0]["tools"].as_array().is_none_or(Vec::is_empty), "no tools for the sentence");
    let note = asked[0]["messages"].as_array().and_then(|messages| messages.last()).unwrap()["content"].clone();
    let note = note.as_str().unwrap_or_default();
    assert!(
        note.contains(PHRASE)
            && note.contains("- notes_write {")
            && note.contains(": err (")
            && note.contains("in Russian"),
        "{note}"
    );
    let empty = course_event(&gateway, &admin, "answer.empty").await.expect("answer.empty in the request's course");
    assert_eq!(
        (empty["who"].clone(), empty["how"].clone(), empty["text"].clone()),
        (json!("duowave"), json!("seen"), json!(PHRASE))
    );
    assert_eq!(
        (empty["data"]["said"].clone(), empty["data"]["failed"].clone()),
        (json!(SAID), json!(false)),
        "{empty}"
    );
    assert_eq!(empty["data"]["receipts"][0]["call"], "notes_write", "{empty}");

    // The next turn's history has the phrase and the sentence.
    llm.set_responder(|_| None);
    llm.set_reply("Хорошо.");
    message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": "Ладно" })), StatusCode::OK).await;
    let history = llm.requests().last().cloned().expect("the face's request")["messages"].to_string();
    assert!(history.contains(PHRASE) && history.contains(SAID), "{history}");

    // No sentence comes either: the pack's failure words are said, and the request failed, never silent.
    let calls = stubborn.clone();
    llm.set_responder(move |request| {
        let offered = request["tools"].as_array().is_some_and(|tools| !tools.is_empty());
        let last = request["messages"].as_array().and_then(|messages| messages.last()).cloned().unwrap_or_default();
        let note = last["content"].as_str().unwrap_or_default().starts_with("DuoWave, not the person");
        (offered || (note && calls.load(Ordering::SeqCst)))
            .then(|| fakes::Scripted::call("notes_write", json!({ "text": "купить хлеб" })))
    });
    stubborn.store(true, Ordering::SeqCst);
    let events = streamed(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": PHRASE }))).await;
    let phrases: Vec<&str> =
        events.iter().filter(|event| event["type"] == "phrase").filter_map(|event| event["text"].as_str()).collect();
    assert_eq!(phrases, ["Не получилось ответить. Подробности в чате."], "{events:?}");
    assert_eq!(events.last().map(|event| event["type"].clone()), Some(json!("error")), "{events:?}");
    assert_eq!(last_status(&gateway, &admin).await, "failed");
    let empty = course_event(&gateway, &admin, "answer.empty").await.expect("answer.empty in the request's course");
    assert_eq!((empty["data"]["said"].clone(), empty["data"]["failed"].clone()), (json!(null), json!(true)), "{empty}");
    gateway.stop().await;
}

/// The hand check of 11.12 (docs/reviews/2026-12-11-stage-hand-check.md, finding 14): after «Ответить быстро» the
/// face said «Задачу взял агент — работа [р358] начата», and a correction followed. Nothing told it up front: its
/// picture offered the work as the hot result and its toolbox had the works' tools. Now its first request on the phrase
/// given back says the person pressed «Ответить быстро» on that work, has no works' tool, and no correction follows.
#[tokio::test]
async fn answer_quickly_is_told_up_front_and_offers_no_works() {
    const TICKETS: &str = "Найди мне билеты подешевле на следующую неделю";
    const QUICK: &str = "Дешевле всего обычно во вторник утром.";
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("билеты") { ("agent", 0.95) } else { ("self", 0.95) });
    // The agent takes long; the face hands over whenever it may, else answers.
    llm.set_responder(|request| {
        if fakes::by_simple_agent(request) {
            return Some(fakes::Scripted::reply("Нашёл три варианта.").after(20_000));
        }
        let tools = request["tools"].as_array().cloned().unwrap_or_default();
        let offered = tools.iter().any(|tool| tool["function"]["name"] == "work_start");
        Some(match offered && fakes::tool_answers(request).is_empty() {
            true => fakes::Scripted::call("work_start", json!({ "brief": TICKETS })).saying("Задачу взял агент."),
            false => fakes::Scripted::reply(QUICK),
        })
    });
    let (gateway, admin) = with_brain(&llm).await;
    let main = threads(&gateway, &admin).await["main"]["id"].as_str().expect("a general chat").to_string();

    let handed =
        message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": TICKETS })), StatusCode::OK).await;
    let work = handed["work"].as_str().expect("handed to the agent").to_string();
    let tap = json!({ "card": format!("work:{work}"), "tap": "fast" });
    let tapped = message(gateway.post("/api/v1/client/tap").signed(&admin).json(&tap), StatusCode::OK).await;
    assert_eq!(tapped["again"], TICKETS, "{tapped}");

    let before = llm.requests().len();
    let answered =
        message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": TICKETS })), StatusCode::OK).await;
    assert_eq!(answered["said"], QUICK, "{answered}");
    assert!(answered["work"].is_null(), "no work begins: {answered}");
    let face = llm.requests()[before..]
        .iter()
        .find(|request| !fakes::by_simple_agent(request))
        .cloned()
        .expect("the face's request");
    let names: Vec<String> = face["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_string))
        .collect();
    assert!(!names.is_empty() && !names.iter().any(|name| name.starts_with("work_")), "{names:?}");
    let picture = face["messages"][0]["content"].as_str().unwrap_or_default().to_string();
    let line =
        format!("- Человек нажал «Ответить быстро» на [р{work}]: на эту фразу ответь здесь же, коротко и без агента");
    assert!(picture.contains(&line), "{picture}");
    assert!(!picture.contains("The result said here last"), "the work given back is no hot result: {picture}");

    let said = lines_when(&gateway, &admin, &main, |lines| texts(lines).iter().any(|text| text == QUICK)).await;
    assert!(texts(&said).iter().any(|text| text == QUICK), "{said:?}");
    assert!(!said.iter().any(|line| line["card"]["kind"] == "correction"), "no correction: {said:?}");
    gateway.stop().await;
}

/// The hand check of 11.12 (docs/reviews/2026-12-11-stage-hand-check.md, finding 15): after «Ответить быстро» the
/// chat showed «Остановлено.» twice — a bubble and the card — before the answer. A work given back ends `stopped` with
/// `result.end` `handback` and a neutral line of the packs, the hub posts no stop line for it, and its card says
/// `end: handback`. «Отменить» stays a stop: its line «Остановлено: …», and no end.
#[tokio::test]
async fn a_work_given_back_ends_as_a_quick_answer_and_cancel_as_a_stop() {
    const TICKETS: &str = "Найди мне билеты подешевле на следующую неделю";
    const HOTEL: &str = "Найди мне отель подешевле на следующую неделю";
    let llm = ChatStub::start().await;
    llm.set_sense(|text| if text.contains("подешевле") { ("agent", 0.95) } else { ("self", 0.95) });
    llm.set_reply("Дешевле всего обычно во вторник утром.");
    llm.set_responder(|request| {
        fakes::by_simple_agent(request).then(|| fakes::Scripted::reply("Нашёл три варианта.").after(20_000))
    });
    let (gateway, admin) = with_brain(&llm).await;
    let main = threads(&gateway, &admin).await["main"]["id"].as_str().expect("a general chat").to_string();
    let hand = |text: &'static str| {
        let request = gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": text }));
        async move { message(request, StatusCode::OK).await["work"].as_str().expect("handed").to_string() }
    };
    let tap = |work: &str, tap: &'static str| {
        let body = json!({ "card": format!("work:{work}"), "tap": tap });
        let request = gateway.post("/api/v1/client/tap").signed(&admin).json(&body);
        async move { message(request, StatusCode::OK).await }
    };
    let stopped = |work: &str| {
        let work = work.to_string();
        let works = gateway.app.talk.works();
        support::until(10_000, move || works.get(&work).is_some_and(|work| work.state.as_str() == "stopped"))
    };
    let card_of = |lines: &[Value], work: &str| {
        lines.iter().rev().find(|line| line["card"]["kind"] == "work" && line["card"]["work"] == work).cloned()
    };

    // «Ответить быстро»: the work ends given back, with no stop line.
    let given = hand(TICKETS).await;
    let tapped = tap(&given, "fast").await;
    assert_eq!((tapped["said"].clone(), tapped["again"].clone()), (json!(""), json!(TICKETS)), "{tapped}");
    assert!(stopped(&given).await, "the work stops");
    let result = serde_json::to_value(gateway.app.talk.works().get(&given).unwrap().result).unwrap();
    assert_eq!(result, json!({ "line": "Ответ — здесь, без агента.", "end": "handback" }));
    message(gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": TICKETS })), StatusCode::OK).await;
    let said = lines_when(&gateway, &admin, &main, |lines| {
        texts(lines).iter().any(|text| text == "Дешевле всего обычно во вторник утром.")
    })
    .await;
    assert!(!texts(&said).iter().any(|text| text.contains("Остановлено")), "no stop line: {:?}", texts(&said));
    let card = card_of(&said, &given).expect("the work's card in the chat");
    assert_eq!(
        (card["card"]["card"]["state"].clone(), card["card"]["card"]["end"].clone()),
        (json!("stopped"), json!("handback")),
        "{card}"
    );
    let rows = card["card"]["card"]["card"]["rows"].to_string();
    assert!(rows.contains("Ответ — здесь, без агента.") && !rows.contains("Остановлено"), "{rows}");

    // «Отменить»: a stop, said as one.
    let cancelled = hand(HOTEL).await;
    tap(&cancelled, "cancel").await;
    assert!(stopped(&cancelled).await, "the work stops");
    assert_eq!(gateway.app.talk.works().get(&cancelled).unwrap().result.and_then(|result| result.end), None);
    let said =
        lines_when(&gateway, &admin, &main, |lines| texts(lines).iter().any(|text| text.starts_with("Остановлено")))
            .await;
    assert!(texts(&said).iter().any(|text| text.starts_with("Остановлено")), "{:?}", texts(&said));
    let card = card_of(&said, &cancelled).expect("the work's card in the chat");
    assert_eq!(card["card"]["card"]["state"], "stopped", "{card}");
    assert!(card["card"]["card"]["end"].is_null(), "no end of a person's: {card}");
    gateway.stop().await;
}

/// The hand check of 11.12, finding 31: «отмени напоминание про пианино» took the works tool, and with no work going its
/// fixed line «Сейчас в работе ничего нет.» was the whole answer; the timer stayed. A works tool that finds nothing to act
/// on gives the face a result to go on from, and the conversation's picture names the timers set in it: the face finds
/// «Пианино» there and cancels it by its id.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reminder_is_cancelled_when_no_work_fits_the_words() {
    use duowave::clock::rhythm::{Days, When};
    use duowave::clock::{NewTimer, TimerKind};
    const PHRASE: &str = "отмени напоминание про пианино";
    let llm = ChatStub::start().await;
    llm.set_responder(|request| {
        if fakes::is_sense_agent(request) || fakes::is_receipt_check(request) || fakes::agent_asked(request) != PHRASE {
            return None;
        }
        let offered: Vec<String> = request["tools"]
            .as_array()
            .map(|tools| {
                tools.iter().filter_map(|tool| tool["function"]["name"].as_str().map(str::to_string)).collect()
            })
            .unwrap_or_default();
        let messages = request["messages"].as_array().cloned().unwrap_or_default();
        let results: Vec<String> = messages
            .iter()
            .filter(|message| message["role"] == "tool")
            .map(|message| message["content"].as_str().unwrap_or_default().to_string())
            .collect();
        let picture = request["messages"].to_string();
        // The timer's id as the picture names it: «Пианино» (…), id <id>.
        let id = picture.split("«Пианино» (").nth(1).and_then(|rest| rest.split(", id ").nth(1)).map(|rest| {
            rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect::<String>()
        });
        let cancelled = messages.iter().any(|message| {
            message["tool_calls"]
                .as_array()
                .is_some_and(|calls| calls.iter().any(|call| call["function"]["name"] == "cancel_timer"))
        });
        match results.len() {
            0 => {
                Some(fakes::Scripted::call("work_do", json!({ "action": "stop", "thing": "напоминание про пианино" })))
            }
            _ if cancelled => Some(fakes::Scripted::reply("Отменила напоминание «Пианино».")),
            _ => match (id, offered.iter().any(|tool| tool == "cancel_timer")) {
                (Some(id), true) => Some(fakes::Scripted::call("cancel_timer", json!({ "id": id }))),
                (Some(_), false) => Some(fakes::Scripted::call("open", json!({ "groups": ["wake"] }))),
                (None, _) => Some(fakes::Scripted::reply("Не нашла такого напоминания.")),
            },
        }
    });
    let (gateway, admin) = with_brain(&llm).await;
    let main = threads(&gateway, &admin).await["main"]["id"].as_str().expect("a general chat").to_string();
    let daily = When::At { at: "08:00".into(), days: Days::Daily };
    let piano = NewTimer::every("thinking", &format!("thread-{main}"), TimerKind::Every, daily, "Пианино");
    let timer = gateway.app.clock.set(piano).expect("the timer is set");

    let asked = gateway.post("/api/v1/talk").signed(&admin).json(&json!({ "text": PHRASE, "thread": main }));
    let answer = message(asked, StatusCode::OK).await;
    let called: Vec<Value> =
        llm.requests().into_iter().filter(|request| fakes::agent_asked(request) == PHRASE).collect();
    let rounds: Vec<String> = called.iter().map(|request| request["messages"].to_string()).collect();
    assert!(
        rounds.iter().any(|round| round.contains("Nothing was done: no work of DuoWave's")),
        "the works tool's nothing is a result the face goes on from: {answer}"
    );
    assert!(gateway.app.clock.get(&timer.id).is_none(), "the timer is cancelled: {answer}");
    let cancels = called.iter().filter(|request| request["messages"].to_string().contains("\"cancel_timer\"")).count();
    assert_eq!(cancels, 1, "cancelled once, then said: {answer}");
    gateway.stop().await;
}

/// The owner's word of 12.12: what a thing of the workshop waits for — keys and plain settings its manifest marks
/// required — is filled in by one form in the chat. Its card lists the fields; an empty value or a field it does not
/// need is refused and nothing is kept; the keys go into the safe and the plain ones among the apps' settings, the chat
/// line names what was saved and never a value, the course has `app.filled`, and a field filled in leaves the form.
#[tokio::test]
async fn what_a_thing_waits_for_is_filled_in_by_one_form_and_no_value_reaches_the_chat() {
    let llm = ChatStub::start().await;
    let (gateway, admin) = with_brain(&llm).await;
    let main = threads(&gateway, &admin).await["main"]["id"].as_str().expect("a general chat").to_string();
    let workshop = &gateway.app.workshop;
    let draft = workshop.new_draft_id(None).unwrap();
    workshop.create(&draft, Some("plugin"), Some("Серверы"), None).unwrap();
    let text = workshop.read(&draft, "manifest.json").unwrap();
    let mut manifest: Value = serde_json::from_str(&text).unwrap();
    manifest["settings"] = json!([
        { "key": "token", "type": "string", "title": "API-токен", "secret": true, "where": "Консоль → Security" },
        { "key": "project", "type": "string", "title": "Проект", "required": true },
        { "key": "count", "type": "number", "title": "Сколько показывать", "default": 3 }
    ]);
    workshop.write(&draft, "manifest.json", &serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
    let waits = |id: &str| {
        workshop
            .draft(id)
            .unwrap()
            .needs
            .into_iter()
            .filter(|need| need.required)
            .map(|need| need.key)
            .collect::<Vec<_>>()
    };
    assert_eq!(waits(&draft), ["token", "project"], "a key and a field marked required; a default fills the third");

    let fill = |values: Value| {
        gateway
            .post(&format!("/api/v1/talk/threads/{main}/settings"))
            .signed(&admin)
            .json(&json!({ "draft": draft, "values": values }))
    };
    let (status, _) = support::send(fill(json!({ "token": "  ", "project": "web" }))).await;
    assert!(status.is_client_error(), "an empty key is refused");
    let (status, _) = support::send(fill(json!({ "region": "fsn1" }))).await;
    assert!(status.is_client_error(), "a field the thing does not need is refused");
    assert_eq!(waits(&draft), ["token", "project"], "nothing kept from a refused form");

    let saved = message(fill(json!({ "project": "web" })), StatusCode::OK).await;
    assert_eq!(saved["waits"], 1);
    assert_eq!(waits(&draft), ["token"]);
    let saved = message(fill(json!({ "token": "hz-secret-123456" })), StatusCode::OK).await;
    assert_eq!(saved["waits"], 0);
    assert!(waits(&draft).is_empty());
    assert!(gateway.app.plugins.private_set(&draft, "token"), "the key is in the safe");

    let said =
        lines_when(&gateway, &admin, &main, |lines| texts(lines).iter().any(|text| text.contains("API-токен"))).await;
    let all = serde_json::to_string(&said).unwrap();
    assert!(!all.contains("hz-secret-123456"), "no key in the chat: {all}");
    assert!(texts(&said).iter().any(|text| text == "Сохранено: Проект."), "{:?}", texts(&said));
    assert!(texts(&said).iter().any(|text| text == "Ключ «API-токен» сохранён."), "{:?}", texts(&said));
    duowave::course::flush(&gateway.app.db);
    let filter = duowave::course::Filter { kinds: vec!["app.filled".into()], ..duowave::course::Filter::default() };
    let filled = duowave::course::read(&gateway.app.db, &filter).unwrap();
    assert_eq!(filled.len(), 2);
    assert!(!serde_json::to_string(&filled[0].event).unwrap().contains("hz-secret"), "no value in the course");
    gateway.stop().await;
}

/// The owner's word of 13.12: «не проект-ключ, а вообще item-ключ». A thing that needs a list of items, each with its
/// own keys, is filled in by the same form: the items come back as they are (keys as dots), a new item is added to
/// them, and a key of each item lives in the safe, never in the chat.
#[tokio::test]
async fn a_list_of_items_each_with_its_keys_is_filled_in_by_the_form() {
    let llm = ChatStub::start().await;
    let (gateway, admin) = with_brain(&llm).await;
    let main = threads(&gateway, &admin).await["main"]["id"].as_str().expect("a general chat").to_string();
    let workshop = &gateway.app.workshop;
    let draft = workshop.new_draft_id(None).unwrap();
    workshop.create(&draft, Some("plugin"), Some("Облака"), None).unwrap();
    let mut manifest: Value = serde_json::from_str(&workshop.read(&draft, "manifest.json").unwrap()).unwrap();
    manifest["settings"] = json!([{ "key": "projects", "type": "list", "title": "Проекты", "required": true, "fields": [
        { "key": "name", "type": "string", "title": "Название", "required": true },
        { "key": "token", "type": "string", "title": "API-токен", "secret": true }
    ] }]);
    workshop.write(&draft, "manifest.json", &serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
    let need = |id: &str| workshop.draft(id).unwrap().needs.into_iter().find(|need| need.key == "projects").unwrap();
    assert!(need(&draft).required, "a required list with no item waits");
    assert_eq!(need(&draft).fields.len(), 2);

    let fill = |values: Value| {
        gateway
            .post(&format!("/api/v1/talk/threads/{main}/settings"))
            .signed(&admin)
            .json(&json!({ "draft": draft, "values": values }))
    };
    let (status, _) = support::send(fill(json!({ "projects": [] }))).await;
    assert!(status.is_client_error(), "an empty list is refused");
    let saved =
        message(fill(json!({ "projects": [{ "name": "Прод", "token": "tok-prod-123456" }] })), StatusCode::OK).await;
    assert_eq!(saved["waits"], 0);
    let shown = need(&draft).value.unwrap();
    assert_eq!(shown[0]["token"], "••••••", "{shown}");
    let first = shown[0]["id"].as_str().unwrap().to_string();

    // The form sends back what it shows, with one more item still without its key: the thing waits for it.
    let more = json!({ "projects": [{ "id": first, "name": "Прод", "token": "••••••" }, { "name": "Тест" }] });
    let saved = message(fill(more), StatusCode::OK).await;
    assert_eq!(saved["waits"], 1);
    assert!(need(&draft).required);
    assert!(gateway.app.plugins.private_set(&draft, &format!("projects.{first}.token")), "the first key stays");

    let said =
        lines_when(&gateway, &admin, &main, |lines| texts(lines).iter().any(|text| text.contains("Проекты"))).await;
    let all = serde_json::to_string(&said).unwrap();
    assert!(!all.contains("tok-prod-123456"), "no key in the chat: {all}");
    gateway.stop().await;
}
