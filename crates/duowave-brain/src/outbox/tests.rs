use std::sync::Mutex;

use super::*;
use crate::core::events::EventBus;
use crate::settings::definitions::QuietHours;

/// The channels as a test sees them: what went where.
#[derive(Default)]
struct Seen {
    aloud: Mutex<Vec<String>>,
    chat: Mutex<Vec<(String, bool)>>,
    phone: Mutex<Vec<String>>,
}

#[async_trait]
impl Channels for Seen {
    async fn aloud(&self, item: &Item) -> Option<String> {
        self.aloud.lock().unwrap().push(item.text.clone());
        Some(format!("speaker:{}", item.device.as_deref().unwrap_or("*")))
    }

    async fn chat(&self, item: &Item, quiet: bool) -> bool {
        self.chat.lock().unwrap().push((item.text.clone(), quiet));
        true
    }

    async fn phone(&self, item: &Item) -> bool {
        self.phone.lock().unwrap().push(item.text.clone());
        true
    }
}

struct QuietJudge;

#[async_trait]
impl Judge for QuietJudge {
    async fn judge(&self, _item: &Item, _decided: Channel, _context: &Context) -> Option<(Verdict, String)> {
        Some((Verdict::Quiet, "цена ещё выше порога".to_string()))
    }
}

fn zone() -> Tz {
    "Europe/Moscow".parse().unwrap()
}

/// An outbox with quiet hours that hold for the next hour, or none.
fn outbox(quiet: bool) -> (Arc<Outbox>, Arc<Seen>) {
    outbox_with(quiet, Arc::new(|| None))
}

fn outbox_with(quiet: bool, dnd: Arc<dyn Fn() -> Option<u64> + Send + Sync>) -> (Arc<Outbox>, Arc<Seen>) {
    let db = Arc::new(Db::memory());
    let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
    let minute = local_minute(now_ms(), zone());
    let hours =
        if quiet { QuietHours { from: minute, to: (minute + 60) % (24 * 60) } } else { QuietHours { from: 0, to: 0 } };
    settings.set(&QUIET_HOURS, &hours, None).unwrap();
    let outbox = Outbox::new(db, settings, false, Arc::new(zone), dnd);
    let seen = Arc::new(Seen::default());
    outbox.set_channels(seen.clone());
    (outbox, seen)
}

fn news(text: &str) -> NewItem {
    NewItem::new("thread-t1", "agent-a1", Why::News, Urgency::Now, text)
}

#[tokio::test]
async fn news_goes_aloud_and_into_the_chat() {
    let (outbox, seen) = outbox(false);
    let outcome = outbox.send(news("Билет подешевел до 2900")).await;
    assert_eq!(outcome, Outcome::Sent("speaker:*".into()));
    assert_eq!(*seen.aloud.lock().unwrap(), ["Билет подешевел до 2900"]);
    assert_eq!(*seen.chat.lock().unwrap(), [("Билет подешевел до 2900".to_string(), false)]);
    assert_eq!(outbox.journal(None, 10)[0].state, states::SENT);
}

/// A stop cut a delivery after its chat line (always-on.md, section 10): the item is decided again and goes by its
/// channel, and its chat line is not written twice.
#[tokio::test]
async fn an_item_cut_while_being_sent_goes_again_without_a_second_chat_line() {
    let (outbox, seen) = outbox(false);
    assert!(outbox.send(news("Цена 2900")).await.aloud());
    // As if the stop came after the chat line and before the speaker.
    outbox
        .db
        .with(|c| c.execute("UPDATE agent_outbox SET state = 'sending', via = 'chat', sent_at = NULL", []))
        .unwrap();
    seen.aloud.lock().unwrap().clear();
    seen.chat.lock().unwrap().clear();
    assert_eq!(outbox.restart(), 1);
    let item = outbox.journal(None, 1).remove(0);
    assert_eq!(item.state, states::NEW);
    assert!(outbox.process(&item.id).await.aloud());
    assert_eq!(*seen.aloud.lock().unwrap(), ["Цена 2900"]);
    assert!(seen.chat.lock().unwrap().is_empty(), "its chat line is there already");
    assert_eq!(outbox.restart(), 0, "sent: nothing to go again");
}

#[tokio::test]
async fn in_quiet_hours_news_waits_for_the_morning_and_comes_as_one_summary() {
    let (outbox, seen) = outbox(true);
    let first = outbox.send(news("Цена 3100")).await;
    let second = outbox.send(news("Цена 2950")).await;
    assert!(matches!(first, Outcome::Held { reason: Reason::QuietHours, .. }), "{first:?}");
    assert!(matches!(second, Outcome::Held { reason: Reason::QuietHours, .. }), "{second:?}");
    assert!(seen.aloud.lock().unwrap().is_empty() && seen.chat.lock().unwrap().is_empty());
    // The morning: the quiet hours are over and both are due.
    outbox.settings.set(&QUIET_HOURS, &QuietHours { from: 0, to: 0 }, None).unwrap();
    let now = now_ms();
    outbox.db.with(|c| c.execute("UPDATE agent_outbox SET deliver_at = ?1", params![now as i64 - 1])).unwrap();
    let due = outbox.summaries(now);
    assert_eq!(due.len(), 1, "one summary for the agent");
    let outcome = outbox.process(&due[0]).await;
    assert!(outcome.aloud(), "{outcome:?}");
    let said = seen.aloud.lock().unwrap().clone();
    assert_eq!(said.len(), 1);
    assert!(said[0].contains("Цена 3100") && said[0].contains("Цена 2950"), "{said:?}");
    let merged = outbox.journal(None, 10).into_iter().filter(|item| item.state == states::MERGED).count();
    assert_eq!(merged, 2);
}

/// Switched off in the panel (28.12), «Не беспокоить» lets what waited for it go at once, not after its twelve hours.
#[tokio::test]
async fn what_waited_for_do_not_disturb_goes_once_it_is_switched_off() {
    let until = Arc::new(Mutex::new(Some(now_ms() + 12 * 3_600_000)));
    let (outbox, seen) = outbox_with(
        false,
        Arc::new({
            let until = until.clone();
            move || *until.lock().unwrap()
        }),
    );
    let held = outbox.send(news("Цена 3100")).await;
    assert!(matches!(held, Outcome::Held { reason: Reason::Dnd, .. }), "{held:?}");
    assert!(outbox.summaries(now_ms()).is_empty(), "it is still on");
    *until.lock().unwrap() = None;
    let due = outbox.summaries(now_ms());
    assert_eq!(due.len(), 1);
    assert!(outbox.process(&due[0]).await.aloud());
    assert_eq!(*seen.aloud.lock().unwrap(), ["Цена 3100"]);
}

/// The hand check of 05.12: a work's «Готово» showed over the windows while its line waited for the morning.
#[tokio::test]
async fn the_works_whose_lines_wait_are_known() {
    let (held, _seen) = outbox(true);
    held.send(news("Цена 3100").card(serde_json::json!({ "work": "231" }))).await;
    held.send(news("Без работы")).await;
    assert_eq!(held.held_works(), std::collections::HashSet::from(["231".to_string()]));
    let (open, _seen) = outbox(false);
    open.send(news("Цена 3100").card(serde_json::json!({ "work": "232" }))).await;
    assert!(open.held_works().is_empty(), "said at once: nothing waits");
}

#[tokio::test]
async fn what_the_person_asked_goes_to_the_chat_in_quiet_hours() {
    let (outbox, seen) = outbox(true);
    let asked = NewItem::new("thread-t1", "agent-a1", Why::Asked, Urgency::Now, "Нашёл три билета");
    assert_eq!(outbox.send(asked).await, Outcome::Sent("chat".into()));
    assert!(seen.aloud.lock().unwrap().is_empty());
}

#[tokio::test]
async fn only_when_asked_refuses_an_agents_own_news_and_writes_it_down() {
    let (outbox, seen) = outbox(false);
    let freedom = BTreeMap::from([("a1".to_string(), Freedom::Asked)]);
    outbox.settings.set(&AGENT_FREEDOM, &freedom, None).unwrap();
    assert_eq!(outbox.send(news("Я тут подумал")).await, Outcome::Dropped(Reason::Freedom));
    assert!(seen.aloud.lock().unwrap().is_empty());
    let written = outbox.journal(Some("agent-a1"), 10);
    assert_eq!(written[0].reason.as_deref(), Some("freedom"));
    assert_eq!(reason_words(&written[0]).unwrap(), "Только когда прошу");
}

#[tokio::test]
async fn the_same_item_twice_goes_once() {
    let (outbox, seen) = outbox(false);
    assert!(outbox.send(news("Цена 2900")).await.aloud());
    assert_eq!(outbox.send(news("Цена 2900")).await, Outcome::Dropped(Reason::Same));
    let first = outbox.send(news("Другое").idem("run-1")).await;
    assert!(first.aloud());
    assert!(matches!(outbox.send(news("Другое ещё").idem("run-1")).await, Outcome::Same(_)));
    assert_eq!(seen.aloud.lock().unwrap().len(), 2);
}

/// Hand check 05.12: of five voice messages in three minutes one was said, four were dropped as the same line.
#[tokio::test]
async fn two_voice_messages_in_a_row_both_go() {
    let (outbox, seen) = outbox(false);
    let voice = |n: &str| {
        NewItem::new("thread-t1", sources::TELEGRAM, Why::News, Urgency::Now, "Голосовое сообщение: Мама.")
            .card(serde_json::json!({ "telegram": { "from": "Мама", "file": format!("/tmp/{n}.ogg") } }))
            .idem(&format!("tg:{n}"))
    };
    assert!(outbox.send(voice("e1")).await.aloud());
    assert!(outbox.send(voice("e2")).await.aloud());
    assert_eq!(seen.aloud.lock().unwrap().len(), 2);
}

/// Hand check 05.12: the second «Это надолго. Поручить агенту?» of the evening was dropped as said already. A question is
/// about its own task, its words the same each time.
#[tokio::test]
async fn the_same_question_for_another_task_is_asked_again() {
    let (outbox, _seen) = outbox(false);
    let ask = |n: &str| {
        NewItem::new(
            "thread-t1",
            "dispatch",
            Why::Question,
            Urgency::Now,
            "Агент может заняться этим в фоне и написать, когда закончит. Поручить?",
        )
        .idem(n)
    };
    assert!(outbox.put(ask("ask:d1")).is_ok());
    assert!(outbox.put(ask("ask:d2")).is_ok());
    assert_eq!(outbox.journal(Some("dispatch"), 10).iter().filter(|line| line.state != "dropped").count(), 2);
}

#[tokio::test]
async fn a_next_talk_item_is_in_the_chat_and_said_after_the_next_talk() {
    let (outbox, seen) = outbox(false);
    let item = NewItem::new("work-w1", "work-w1", Why::Result, Urgency::NextTalk, "Отчёт готов").device(Some("st1"));
    assert_eq!(outbox.send(item).await, Outcome::NextTalk);
    assert!(seen.aloud.lock().unwrap().is_empty());
    assert_eq!(seen.chat.lock().unwrap().len(), 1);
    outbox.talked("st1");
    for _ in 0..50 {
        if !seen.aloud.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(*seen.aloud.lock().unwrap(), ["Отчёт готов"]);
}

#[tokio::test]
async fn the_judge_keeps_an_item_quiet_in_the_chat_and_it_can_be_said_after_all() {
    let (outbox, seen) = outbox(false);
    outbox.set_judge(Arc::new(QuietJudge));
    assert_eq!(outbox.send(news("Цена 3200")).await, Outcome::Quiet);
    assert!(seen.aloud.lock().unwrap().is_empty());
    assert_eq!(*seen.chat.lock().unwrap(), [("Цена 3200".to_string(), true)]);
    let item = outbox.journal(None, 1).remove(0);
    assert_eq!(state_words(&item), "Промолчал");
    assert!(item.judge.as_deref().unwrap().starts_with("quiet"));
    // What the person asked never reaches the judge.
    let asked = NewItem::new("thread-t1", "agent-a1", Why::Asked, Urgency::Now, "Вот ответ");
    assert!(outbox.send(asked).await.aloud());
    // «Это надо было сказать».
    assert!(matches!(outbox.should_have_said(&item.id).await, Outcome::Sent(_)));
    assert_eq!(seen.aloud.lock().unwrap().last().unwrap(), "Цена 3200");
}

#[tokio::test]
async fn a_watch_says_at_most_three_news_a_day_aloud_and_the_rest_in_the_chat() {
    let (outbox, seen) = outbox(false);
    for price in ["3100", "3000", "2950"] {
        let item = news(&format!("Цена {price}")).fuse(fuses::watch("t1"));
        assert!(outbox.send(item).await.aloud());
    }
    // Over the fuse: not lost, in the chat with no sound (the hand check of 05.12 lost a real news there).
    let fourth = outbox.send(news("Цена 2900").fuse(fuses::watch("t1"))).await;
    assert!(fourth.reached() && !fourth.aloud(), "{fourth:?}");
    assert_eq!(seen.aloud.lock().unwrap().len(), 3);
    assert!(seen.chat.lock().unwrap().iter().any(|(text, _)| text == "Цена 2900"));
    // The chat's line does not spend the fuse: the fifth goes there too, not further down.
    let fifth = outbox.send(news("Цена 2850").fuse(fuses::watch("t1"))).await;
    assert!(fifth.reached() && !fifth.aloud(), "{fifth:?}");
}

#[tokio::test]
async fn three_skips_in_a_row_send_the_source_to_the_chat_and_ask_once() {
    let (outbox, seen) = outbox(false);
    for n in 0..3 {
        assert!(outbox.send(news(&format!("Новость {n}"))).await.aloud());
    }
    let ids: Vec<String> = outbox.journal(Some("agent-a1"), 10).into_iter().map(|item| item.id).collect();
    for id in &ids {
        assert!(outbox.react(id, reactions::SKIPPED));
    }
    let asked: Vec<Item> = outbox.journal(Some(sources::SYSTEM), 10);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].text, "Агент пишет часто. Реже?");
    assert_eq!(outbox.send(news("Ещё новость")).await, Outcome::Sent("chat".into()));
    assert_eq!(seen.aloud.lock().unwrap().len(), 3);
}

#[test]
fn the_next_morning_is_by_the_homes_clock() {
    let at = chrono::DateTime::parse_from_rfc3339("2026-12-04T23:30:00+03:00").unwrap().timestamp_millis() as u64;
    let morning = next_local(at, zone(), 8 * 60);
    let expected = chrono::DateTime::parse_from_rfc3339("2026-12-05T08:00:00+03:00").unwrap().timestamp_millis();
    assert_eq!(morning as i64, expected);
    assert_eq!(local_minute(at, zone()), 23 * 60 + 30);
}

#[tokio::test]
async fn a_path_that_asks_for_the_phone_never_goes_aloud() {
    let (outbox, seen) = outbox(false);
    let item = news("Посылка пришла").channel(Channel::Phone);
    assert_eq!(outbox.send(item).await, Outcome::Sent("phone".into()));
    assert!(seen.aloud.lock().unwrap().is_empty());
    assert_eq!(*seen.phone.lock().unwrap(), ["Посылка пришла"]);
    // Asking for a louder way than the urgency's changes nothing: a `whenever` item stays in the chat.
    let quiet = NewItem::new("thread-t1", "agent-a1", Why::Asked, Urgency::Whenever, "Потом").channel(Channel::Aloud);
    assert!(!outbox.send(quiet).await.aloud());
    assert_eq!(seen.aloud.lock().unwrap().len(), 0);
}

#[tokio::test]
async fn a_line_said_by_its_own_path_is_written_down_as_sent() {
    let (outbox, seen) = outbox(false);
    let item = NewItem::new("agent-a1", "agent-a1", Why::Question, Urgency::Now, "Купить билет?");
    let id = outbox.record(item, "voice").unwrap();
    let line = outbox.journal(None, 1).remove(0);
    assert_eq!(
        (line.id.as_str(), line.state.as_str(), line.via.as_deref()),
        (id.as_str(), states::SENT, Some("voice"))
    );
    assert!(seen.aloud.lock().unwrap().is_empty() && seen.chat.lock().unwrap().is_empty());
    assert!(!outbox.hushed());
    let (hushed, _) = outbox_quiet();
    assert!(hushed.hushed());
}

/// An outbox in its quiet hours.
fn outbox_quiet() -> (Arc<Outbox>, Arc<Seen>) {
    outbox(true)
}

#[test]
fn a_channel_is_read_from_its_word() {
    assert_eq!(Channel::parse("phone"), Some(Channel::Phone));
    assert_eq!(Channel::parse("next_talk"), Some(Channel::NextTalk));
    assert_eq!(Channel::parse("loud"), None);
}

/// The computer's voice window says a work's line itself (the door's notice): rules A decide at once, «Журнал» shows
/// it, and in quiet hours it is not said. The same work asked twice (two Thinkings behind the door) gets one answer.
#[test]
fn a_line_the_door_says_itself_is_decided_at_once_and_written_down() {
    let door = |text: &str, source: &str| {
        NewItem::new("work-w1", source, Why::Asked, Urgency::Now, text).device(Some("computer")).idem("door").no_chat()
    };
    let (day, seen) = outbox(false);
    assert!(day.said_by(door("Готово: три билета", "work-w1"), Channel::Aloud, "door:computer").is_ok());
    let again = day.said_by(door("Готово: три билета", "work-w1"), Channel::Aloud, "door:computer");
    assert!(again.is_ok(), "the second Thinking: the same");
    let journal = day.journal(None, 10);
    assert_eq!(journal.len(), 1);
    assert_eq!((journal[0].state.as_str(), journal[0].via.as_deref()), (states::SENT, Some("door:computer")));
    assert!(seen.aloud.lock().unwrap().is_empty(), "the window says it, not the outbox's channels");

    let (quiet, _) = outbox(true);
    assert_eq!(
        quiet.said_by(door("Готово: отчёт", "work-w2"), Channel::Aloud, "door:computer"),
        Err(Reason::QuietHours)
    );
    let again = quiet.said_by(door("Готово: отчёт", "work-w2"), Channel::Aloud, "door:computer");
    assert_eq!(again, Err(Reason::QuietHours), "the same answer again");
    let kept = &quiet.journal(None, 10)[0];
    assert_eq!((kept.state.as_str(), kept.reason.as_deref()), (states::QUIET, Some(Reason::QuietHours.as_str())));
    // An agent's own news in quiet hours waits: kept quiet here, its card is in the chat.
    let news = NewItem::new("work-w3", "work-w3", Why::News, Urgency::Now, "Цена 2900").idem("door").no_chat();
    assert!(quiet.said_by(news, Channel::Aloud, "door:computer").is_err());
    // An app's offer card goes into the chat by itself: three a day per app, then its fuse.
    let (chat, _) = outbox(false);
    let offer = |n: u32| {
        NewItem::new("thread-t1", "app-p-1", Why::Offer, Urgency::Whenever, &format!("Что дальше {n}"))
            .fuse(fuses::offers("p-1"))
            .no_chat()
    };
    for n in 0..3 {
        assert_eq!(chat.said_by(offer(n), Channel::Chat, "chat:card"), Ok(()), "card {n}");
    }
    assert_eq!(chat.said_by(offer(3), Channel::Chat, "chat:card"), Err(Reason::Fuse));
}

/// Layer 5 of docs/plans/continuous-talk-b9-fixes.md: a line the door took to say and then let go as too old is
/// written as dropped with its reason; another line of the same work is an item of its own.
#[test]
fn a_door_line_let_go_is_written_as_dropped() {
    let door = |text: &str, idem: &str| {
        NewItem::new("work-w1", "work-w1", Why::Asked, Urgency::Now, text).device(Some("computer")).idem(idem).no_chat()
    };
    let (day, _) = outbox(false);
    assert!(day.said_by(door("Готово: заметка", "door:1"), Channel::Aloud, "door:computer").is_ok());
    day.let_go("work-w1", "door:1", Reason::Late);
    let journal = day.journal(None, 10);
    assert_eq!((journal[0].state.as_str(), journal[0].reason.as_deref()), (states::DROPPED, Some("late")));
    assert!(day.said_by(door("Готово: вторая заметка", "door:2"), Channel::Aloud, "door:computer").is_ok());
    assert_eq!(day.journal(None, 10).len(), 2);
}

/// docs/plans/voiced-results.md, rule 1: what the person asked for by voice and waits for is said in the quiet hours
/// too; once they wait no more, it is kept quiet as before.
#[tokio::test]
async fn an_answer_the_person_waits_for_is_said_in_quiet_hours() {
    let asked = |text: &str, waits: Option<u64>| {
        NewItem::new("work-w1", "work-w1", Why::Asked, Urgency::Now, text)
            .device(Some("kitchen"))
            .waits(waits)
            .no_chat()
    };
    let (night, seen) = outbox(true);
    assert!(night.send(asked("Борщ: полтора часа", Some(now_ms() + 60_000))).await.aloud());
    assert_eq!(*seen.aloud.lock().unwrap(), ["Борщ: полтора часа"]);
    assert!(!night.send(asked("Отчёт готов", Some(now_ms() - 1))).await.aloud(), "asked too long ago");
    assert!(!night.send(asked("Сводка готова", None)).await.aloud(), "nobody waits");
    assert_eq!(seen.aloud.lock().unwrap().len(), 1);
}

/// Rules 4 and 6 of docs/plans/voiced-results.md: a line the door took and did not say is not «said» in «Журнал», and
/// may be said once more; one a speaker said late is written as said there.
#[test]
fn a_line_that_did_not_sound_is_not_said_and_goes_once_more() {
    let door = |text: &str| {
        NewItem::new("work-w1", "work-w1", Why::Asked, Urgency::Now, text)
            .device(Some("phone:p1"))
            .idem("door:1")
            .no_chat()
    };
    let (day, _) = outbox(false);
    let first = |day: &Outbox| day.journal(None, 10).remove(0);
    assert!(day.said_by(door("Готово"), Channel::Aloud, "door:phone:p1").is_ok());
    day.not_heard("work-w1", "door:1");
    let kept = first(&day);
    assert_eq!((kept.state.as_str(), kept.reason.as_deref()), (states::QUIET, Some(Reason::Unsaid.as_str())));
    assert_eq!(kept.via.as_deref(), Some("chat"));
    assert!(day.said_by(door("Готово"), Channel::Aloud, "door:phone:p1").is_ok(), "once more");
    let said = first(&day);
    assert_eq!((said.state.as_str(), said.reason.as_deref()), (states::SENT, None));
    assert_eq!(day.journal(None, 10).len(), 1, "one result, one item");

    let (late, _) = outbox(false);
    let item = NewItem::new("work-w2", "work-w2", Why::Asked, Urgency::Now, "Готово").no_chat();
    late.record(item, "chat").unwrap();
    late.said_late("work-w2", "speaker:kitchen");
    assert_eq!(first(&late).via.as_deref(), Some("speaker:kitchen"));
}

/// A judge that answers by a word in the item's text, and keeps what it read and what it was told after.
#[derive(Default)]
struct Told {
    verdicts: Vec<(&'static str, Verdict)>,
    read: Mutex<Vec<(String, Context)>>,
    acted: Mutex<Vec<String>>,
    outcomes: Mutex<Vec<String>>,
}

#[async_trait]
impl Judge for Told {
    async fn judge(&self, item: &Item, _decided: Channel, context: &Context) -> Option<(Verdict, String)> {
        self.read.lock().unwrap().push((item.text.clone(), context.clone()));
        let verdict = self.verdicts.iter().find(|(word, _)| item.text.contains(word)).map(|(_, verdict)| *verdict)?;
        Some((verdict, "так решил судья".to_string()))
    }

    fn acted(&self, _item: &Item, acted: &str) {
        self.acted.lock().unwrap().push(acted.to_string());
    }

    fn outcome(&self, _item: &Item, outcome: &str) {
        self.outcomes.lock().unwrap().push(outcome.to_string());
    }
}

fn told(verdicts: Vec<(&'static str, Verdict)>) -> Arc<Told> {
    Arc::new(Told { verdicts, ..Told::default() })
}

/// Stage 8 of docs/plans/always-on.md: a watch for «скажи, когда дешевле 3000» that reports 3200, 3190, 3180 is kept
/// quiet; its items are in the chat with no sound, the judge reads what it said before, and «Чутьё»'s journal is told
/// what was done.
#[tokio::test]
async fn a_watch_short_of_its_price_is_kept_quiet_and_its_items_are_in_the_chat_with_no_sound() {
    let (outbox, seen) = outbox(false);
    let judge = told(vec![("Цена", Verdict::Quiet)]);
    outbox.set_judge(judge.clone());
    for price in ["3200", "3190", "3180"] {
        let item = NewItem::new("bg:timer-w1", sources::THINKING, Why::News, Urgency::Now, &format!("Цена {price}"))
            .fuse(fuses::watch("w1"));
        assert_eq!(outbox.send(item).await, Outcome::Quiet);
    }
    assert!(seen.aloud.lock().unwrap().is_empty() && seen.phone.lock().unwrap().is_empty());
    let chat = seen.chat.lock().unwrap().clone();
    assert_eq!(chat.len(), 3);
    assert!(chat.iter().all(|(_, quiet)| *quiet), "{chat:?}");
    let read = judge.read.lock().unwrap();
    assert_eq!(read[2].1.before, ["Цена 3190", "Цена 3200"], "what this source said before, newest first");
    assert!(read[2].1.morning > now_ms() && !read[2].1.local.is_empty());
    assert_eq!(*judge.acted.lock().unwrap(), ["quiet", "quiet", "quiet"]);
}

/// `later`: held until the time the judge named, then sent as rules A decided, not judged again.
#[tokio::test]
async fn a_later_item_waits_for_its_time_and_then_goes_as_rules_a_decided() {
    let (outbox, seen) = outbox(false);
    let monday = now_ms() + 2 * DAY_MS;
    let judge = told(vec![("Работа", Verdict::Later { until: monday })]);
    outbox.set_judge(judge.clone());
    let outcome = outbox.send(news("Работа «Отчёт» готова")).await;
    assert_eq!(outcome, Outcome::Held { until: monday, reason: Reason::Judge });
    assert!(seen.aloud.lock().unwrap().is_empty() && seen.chat.lock().unwrap().is_empty());
    let id = outbox.journal(None, 1)[0].id.clone();
    outbox.db.with(|c| c.execute("UPDATE agent_outbox SET deliver_at = ?1", params![now_ms() as i64 - 1])).unwrap();
    assert_eq!(outbox.summaries(now_ms()), std::slice::from_ref(&id));
    assert!(outbox.process(&id).await.aloud());
    assert_eq!(judge.read.lock().unwrap().len(), 1, "judged once");
    assert_eq!(*judge.acted.lock().unwrap(), ["held"]);
}

/// Three agents' news within 10 minutes, each merged by the judge, come as one message when the first goes.
#[tokio::test]
async fn three_agents_news_merged_within_ten_minutes_come_as_one_message() {
    let (outbox, seen) = outbox(false);
    let judge = told(vec![("Новость", Verdict::Merge)]);
    outbox.set_judge(judge.clone());
    let mut untils = Vec::new();
    for agent in ["a1", "a2", "a3"] {
        let item =
            NewItem::new("thread-t1", &sources::agent(agent), Why::News, Urgency::Now, &format!("Новость от {agent}"))
                .person(Some("u1"));
        match outbox.send(item).await {
            Outcome::Held { until, reason: Reason::Judge } => untils.push(until),
            other => panic!("{other:?}"),
        }
    }
    assert!(untils[0] >= now_ms() + judge::MERGE_MS - 5_000, "{untils:?}");
    assert!(untils.iter().all(|until| *until == untils[0]), "the later ones go with the first: {untils:?}");
    assert_eq!(judge.read.lock().unwrap()[2].1.waiting, ["Новость от a1", "Новость от a2"]);
    outbox.db.with(|c| c.execute("UPDATE agent_outbox SET deliver_at = ?1", params![now_ms() as i64 - 1])).unwrap();
    let due = outbox.summaries(now_ms());
    assert_eq!(due.len(), 1, "one message");
    assert!(outbox.process(&due[0]).await.aloud());
    let said = seen.aloud.lock().unwrap().clone();
    assert_eq!(said.len(), 1);
    assert!(["a1", "a2", "a3"].iter().all(|agent| said[0].contains(&format!("Новость от {agent}"))), "{said:?}");
    assert_eq!(judge.read.lock().unwrap().len(), 3, "the message is not judged again");
}

/// The third «Это надо было сказать» on a source suggests a wish once, with the wish on its card; each is told to the
/// judge.
#[tokio::test]
async fn three_corrections_on_a_source_suggest_a_wish_once() {
    let (outbox, _seen) = outbox(false);
    let judge = told(vec![("Цена", Verdict::Quiet)]);
    outbox.set_judge(judge.clone());
    for price in ["3200", "3190", "3180", "3170"] {
        assert_eq!(outbox.send(news(&format!("Цена {price}"))).await, Outcome::Quiet);
    }
    let ids: Vec<String> = outbox.journal(Some("agent-a1"), 10).into_iter().map(|item| item.id).collect();
    for id in &ids {
        outbox.should_have_said(id).await;
    }
    assert_eq!(judge.outcomes.lock().unwrap().len(), 4);
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
    let suggested = outbox.journal(Some(sources::SYSTEM), 10);
    assert_eq!(suggested.len(), 1, "once");
    assert_ne!(suggested[0].state, states::NEW, "decided, by rules A alone");
    assert!(suggested[0].text.contains("говорить сразу?"), "{}", suggested[0].text);
    assert_eq!(suggested[0].why, Why::Offer);
    let wish = suggested[0].card.as_ref().and_then(|card| card.get("wish")).and_then(Value::as_str).unwrap();
    assert!(wish.starts_with("Новости «") && !wish.ends_with('?'), "{wish}");
    assert_eq!(judge.read.lock().unwrap().len(), 4, "the system's own line is not judged");
}

/// A judge that never answers in time.
struct SilentJudge;

#[async_trait]
impl Judge for SilentJudge {
    async fn judge(&self, _item: &Item, _decided: Channel, _context: &Context) -> Option<(Verdict, String)> {
        None
    }
}

#[tokio::test]
async fn a_watchs_news_with_no_verdict_goes_to_the_chat_quietly_and_other_news_as_rules_a_say() {
    let (outbox, seen) = outbox(false);
    outbox.set_judge(Arc::new(SilentJudge));
    // The hand check of 05.12: a watch's «nothing to tell» went out loud on every speaker when the judge was late.
    let watch = outbox.send(news("Цена 3200").fuse(fuses::watch("t1"))).await;
    assert_eq!(watch, Outcome::Quiet);
    assert!(seen.aloud.lock().unwrap().is_empty());
    let item = outbox.journal(None, 1).remove(0);
    assert_eq!(item.judge.as_deref(), Some("none: no answer in time, kept quiet"));
    // Another source's news is not a watch's: rules A decide.
    assert!(outbox.send(news("Работа готова")).await.aloud());
}
