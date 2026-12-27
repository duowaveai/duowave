//! Marks from a person's press to what became of each (talk/marks.rs), over the bench of the tasks.

use std::sync::Arc;

use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::handover::Why;
use super::marks::{given_of, sets_of, Count, Given, State, Told};
use super::origin::Origin;
use super::results::{Kept, Showing};
use super::results_tests::Disk;
use super::system::SystemState;
use super::task_tests::{admin, bench, typed, until, Bench};
use super::threads::{self, NewMessage, Who};
use super::work_tools::TalkConnector;
use super::works::{Work, WorkState};
use crate::dialog::connectors::{Connector, ModelWords, ToolContext};

/// The body a screen sends, as the marks it holds.
fn given(marks: Value) -> Vec<Given> {
    given_of(&json!({ "marks": marks })).unwrap()
}

fn told(n: u32, state: State, words: &str) -> Told {
    Told { n, state, words: Some(words.into()).filter(|words: &String| !words.is_empty()), at: None, options: vec![] }
}

fn mark(result: &str, at: f64, words: &str) -> Value {
    json!({ "result": result, "version": 1, "place": { "at": at }, "words": words })
}

impl Bench {
    /// A film of a task that ended.
    async fn film(&self) -> (Work, Kept) {
        let work = self.task("собери ролик про дом").await;
        self.leaves_at(&work, "files/home/Agent/Film/Ролик.mp4", "0123456789");
        self.end(&self.one, &work, "Готово.").await;
        let kept = self.talk.results().unwrap().of_task(&work.task).remove(0);
        (work, kept)
    }

    fn marked(&self, task: Option<&str>, words: &str, marks: Vec<Given>) -> Origin {
        let mut origin = typed().in_thread(Some(self.chat.main_of(&admin()).unwrap().id));
        origin = origin.in_task(task.map(str::to_string));
        let things = self.talk.marked(&admin(), &marks).unwrap();
        origin.marks = Some(self.talk.mark(&admin(), &origin, words, marks, &things).unwrap());
        origin
    }

    /// The person's line with them, as `Chat::on_request` writes it.
    fn line(&self, origin: &Origin) -> i64 {
        let (marks, set) = (self.talk.marks().unwrap(), &origin.marks.as_ref().unwrap().set);
        let written = marks.for_line(set).unwrap();
        let line = NewMessage {
            thread: origin.thread.clone().unwrap(),
            at: crate::utils::time::now_ms(),
            who: Some(Who::Person),
            text: marks.get(set).unwrap().text(4_000),
            task: origin.task.clone(),
            marks: Some(written.clone()),
            ..NewMessage::default()
        };
        let line = threads::append(self.chat.db(), line).unwrap().unwrap();
        marks.placed(set, &written);
        line.id
    }

    fn states(&self, line: i64) -> Vec<(u32, State)> {
        let set = self.talk.marks().unwrap().of_line(line).unwrap();
        set.marks.iter().map(|mark| (mark.n, mark.state)).collect()
    }
}

#[test]
fn a_message_with_marks_goes_whole_or_not_at_all() {
    let sent = |marks: Value| given_of(&json!({ "marks": marks }));
    assert!(sent(json!([])).unwrap().is_empty() && given_of(&json!({ "text": "Привет" })).unwrap().is_empty());
    assert_eq!(sent(json!(vec![mark("r-1", 1.0, "раз"); 50])).unwrap().len(), 50);
    let refused = |marks: Value| {
        let error = sent(marks).unwrap_err();
        assert_eq!(error.status.as_u16(), 400);
        error.message
    };
    assert!(refused(json!(vec![mark("r-1", 1.0, "раз"); 51])).contains("50"));
    assert!(refused(json!([mark("r-1", 1.0, "раз"), mark("r-1", 2.0, "  ")])).contains("2"), "which one has no words");
    assert!(refused(json!([mark("r-1", 1.0, &"я".repeat(1_001))])).contains("1000"));
    assert!(refused(json!(vec![mark("r-1", 1.0, &"я".repeat(1_000)); 21])).contains("20000"));
    // A place nobody knows here is no place, and the words stay.
    let odd = sent(json!([{ "result": "r-1", "place": { "orbit": 3 }, "words": "Ярче" }])).unwrap().remove(0);
    assert_eq!((odd.place, odd.words.as_str(), odd.version), (None, "Ярче", 0));
}

/// Marks on a film of a task that ended: its agent goes on with them, all at once, by the numbers of their places, with
/// the small picture and the file; what it tells stands at each.
#[tokio::test]
async fn marks_go_to_the_agent_of_the_task_and_what_became_of_them_comes_back() {
    let bench = bench();
    let (first, film) = bench.film().await;
    bench.chat.set_files(Arc::new(Disk(bench.dir.path().to_path_buf())));
    bench.chat.start();
    std::fs::create_dir_all(bench.dir.path().join("held")).unwrap();
    let mut picture = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(1600, 900, image::Rgb([20, 120, 200]))
        .write_to(&mut picture, image::ImageFormat::Jpeg)
        .unwrap();
    std::fs::write(bench.dir.path().join("held/a-1"), picture.into_inner()).unwrap();
    let marks = given(json!([
        { "result": film.id, "version": 1, "place": { "at": 28.0, "to": 34.0 }, "words": "Вырежи, тут дрожит" },
        { "result": film.id, "version": 1, "place": { "at": 6.0, "x": 0.5, "y": 0.3 }, "words": "Сюда название",
          "shot": "a-1" },
        { "result": film.id, "version": 1, "words": "И сделай тише" },
    ]));
    let origin = bench.marked(Some(&first.task), "Для Reels", marks);
    let line = bench.line(&origin);
    let kept = threads::line(bench.chat.db(), line).unwrap().unwrap();
    assert_eq!(kept.text, "Для Reels\n\n1. 0:06: Сюда название\n2. 0:28–0:34: Вырежи, тут дрожит\n3. И сделай тише");
    let marks = bench.talk.marks().unwrap().clone();
    let set = marks.of_line(line).unwrap();
    assert_eq!((set.marks[0].look.as_str(), set.marks[0].title.as_str(), set.marks[0].small), ("film", "Ролик", true));
    let small = image::open(marks.small(&set.id, 1).unwrap()).unwrap();
    assert_eq!((small.width(), small.height()), (640, 360));

    let said = bench.talk.give_marks(origin, &first, "Для Reels").await;
    assert_eq!(said, "Делаю правки: 3.");
    let next = bench.talk.works().in_task(&first.task).pop().unwrap();
    assert_ne!(next.id, first.id, "a new run of the same task");
    let next = bench.begun(&next.id).await;
    // The hub's own paths: with backslashes on Windows.
    let brief = bench.one.tasks().pop().unwrap().replace('\\', "/");
    for piece in [
        "Для Reels\n\nMarks on “Ролик”, version 1 of 1:\n1. 0:06, point 50 × 30 % from the left and the top: Сюда название\n- ",
        "/1.jpg\n2. 0:28–0:34: Вырежи, тут дрожит\n3. И сделай тише\n",
        "Ролик.mp4",
        "marks_done",
    ] {
        assert!(brief.contains(piece), "{piece}\n---\n{brief}");
    }
    assert!(!brief.contains("0:28–0:34: 0:28"));

    // It tells of two as it goes; the row counts them.
    assert_eq!(marks.count(&next), Some(Count { done: 0, of: 3 }));
    let asked = Told {
        options: vec!["Левее".into(), "По центру".into()], ..told(1, State::Asks, "Где именно?")
    };
    let unknown = bench.talk.marks_told(&next, &[told(2, State::Done, "Вырезал"), asked, told(9, State::Done, "")]);
    assert_eq!(unknown, [9]);
    assert_eq!(marks.count(&next), Some(Count { done: 2, of: 3 }));
    assert_eq!(marks.waiting(&sets_of(&next)), [3]);
    bench.leaves_at(&next, "files/home/Agent/Film/Ролик.mp4", "01234567");
    bench.end(&bench.one, &next, "Готово, вырезал и сделал тише.").await;
    until("the end is written", || bench.states(line)[2].1 != State::Wait).await;
    assert_eq!(bench.states(line), [(1, State::Asks), (2, State::Done), (3, State::Said)], "no tick on a guess");
    let set = marks.of_line(line).unwrap();
    assert_eq!(set.marks[1].now.as_ref().map(|now| now.version), Some(2));
    assert_eq!(set.marks[0].options, ["Левее", "По центру"]);

    // The answer to the question keeps its number, and the next mark goes on from the last.
    let answers = given(json!([
        { "result": film.id, "version": 2, "answer": 1, "words": "Левее" },
        { "result": film.id, "version": 2, "place": { "at": 2 }, "words": "Светлее" },
    ]));
    let origin = bench.marked(Some(&first.task), "", answers);
    let words = &origin.marks.as_ref().unwrap().words;
    assert!(words.contains("1. (the answer to “Где именно?”) Левее\n4. 0:02: Светлее"), "{words}");
    assert_eq!(bench.states(line)[0], (1, State::Wait), "the asked one waits for its agent again");
    let second = bench.line(&origin);
    assert_eq!(threads::line(bench.chat.db(), second).unwrap().unwrap().text, "1. Левее\n4. 0:02: Светлее");
    assert_eq!(bench.talk.give_marks(origin, &next, "Правки: Ролик").await, "Делаю правки: 2.");
    let last = bench.talk.works().in_task(&first.task).pop().unwrap();
    assert_eq!(last.title, "Правки: Ролик");
    let last = bench.begun(&last.id).await;
    bench.leaves_at(&last, "files/home/Agent/Film/Ролик.mp4", "0123");
    bench.end(&bench.one, &last, "Сделано:\n1. Сдвинул левее\n4) Светлее на треть. Так хорошо?").await;
    until("the end is written", || bench.states(second)[1].1 != State::Wait).await;
    assert_eq!(bench.states(second), [(1, State::Done), (4, State::Asks)], "read by the numbers of its answer");
    assert_eq!(marks.on_result(&film.id).len(), 5);
    assert_eq!(marks.next(std::slice::from_ref(&film.id), None), 5);
}

/// The first marks on files of no task begin it: the files are that task's from now on, with the talk beside them. The
/// thing of another task stays where it is.
#[tokio::test]
async fn the_first_marks_on_files_of_no_task_begin_it() {
    let bench = bench();
    let (first, film) = bench.film().await;
    bench.chat.set_files(Arc::new(Disk(bench.dir.path().to_path_buf())));
    let results = bench.talk.results().unwrap();
    let chat = bench.chat.main_of(&admin()).unwrap();
    std::fs::create_dir_all(bench.dir.path().join("files/home/Chat")).unwrap();
    let sent = ["план.md", "смета.csv"].map(|name| {
        let address = format!("files/home/Chat/{name}");
        std::fs::write(bench.dir.path().join(&address), "раз").unwrap();
        results.show(&chat, None, &Showing::File { address, title: None }).unwrap()
    });
    let marks = json!([mark(&sent[0].id, 1.0, "Раз"), mark(&sent[1].id, 1.0, "Два"), mark(&film.id, 1.0, "Три")]);
    let origin = bench.marked(None, "", given(marks));
    let (_, after) = (bench.line(&origin), || sent.clone().map(|one| results.get(&one.id).unwrap().task));
    assert_eq!(after(), [None, None]);
    let handed = bench.talk.give_to_agent(origin, "Поправь", None, None, Why::Sense, None, Default::default()).unwrap();
    let task = Some(handed.work.task.clone());
    until("both are its", || after() == [task.clone(), task.clone()]).await;
    assert_eq!(results.get(&film.id).unwrap().task, Some(first.task));
}

/// Added while the agent is at it, marks go into the run that goes, and wait for their turn like any words.
#[tokio::test]
async fn marks_added_on_the_way_go_into_the_run_there_is() {
    let bench = bench();
    let (first, film) = bench.film().await;
    let origin = bench.marked(Some(&first.task), "", given(json!([mark(&film.id, 1.0, "Раз")])));
    bench.talk.give_marks(origin, &first, "Правки: Ролик").await;
    let run = bench.talk.works().in_task(&first.task).pop().unwrap();
    let run = bench.begun(&run.id).await;
    let origin = bench.marked(Some(&first.task), "", given(json!([mark(&film.id, 9.0, "Два")])));
    assert_eq!(bench.talk.give_marks(origin, &run, "Правки: Ролик").await, "Делаю правки: 1.");
    assert_eq!(bench.talk.works().in_task(&first.task).len(), 2, "no third run");
    let run = bench.talk.works().get(&run.id).unwrap();
    assert_eq!(sets_of(&run).len(), 2);
    assert_eq!(bench.talk.marks().unwrap().count(&run), Some(Count { done: 0, of: 2 }));
    let id = run.target.as_deref().unwrap().split_once('/').unwrap().1.to_string();
    until("the words came", || bench.one.told(&id).iter().any(|words| words.contains("2. 0:09: Два"))).await;
}

/// Of many marks the hub counts the end itself; a run that failed answers none.
#[tokio::test]
async fn the_end_of_many_marks_is_counted() {
    let bench = bench();
    let (first, film) = bench.film().await;
    let many: Vec<Value> = (0..8).map(|at| mark(&film.id, f64::from(at), "Светлее")).collect();
    let origin = bench.marked(Some(&first.task), "", given(json!(many)));
    let line = bench.line(&origin);
    bench.talk.give_marks(origin, &first, "Правки: Ролик").await;
    let run = bench.talk.works().in_task(&first.task).pop().unwrap();
    let run = bench.begun(&run.id).await;
    assert_eq!(bench.talk.marks_line(&run), None, "nothing is told yet");
    let mut each: Vec<Told> = (1..=5).map(|n| told(n, State::Done, "")).collect();
    each.extend([told(6, State::Asks, "Насколько?"), told(7, State::Left, "Кадр испорчен")]);
    assert!(bench.talk.marks_told(&run, &each).is_empty());
    assert_eq!(bench.talk.marks_line(&run).as_deref(), Some("Сделано 5 из 8. Нужен ваш ответ: 1. Не сделано: 1."));
    let id = run.target.as_deref().unwrap().split_once('/').unwrap().1.to_string();
    bench.one.end(&id, SystemState::Failed, "не вышло");
    until("it failed", || bench.talk.works().get(&run.id).unwrap().state == WorkState::Failed).await;
    assert_eq!(bench.states(line)[7], (8, State::Wait), "nobody did it, and nobody says so");
}

/// Marks on what is gone, or on another person's thing, take nothing with them.
#[tokio::test]
async fn a_thing_that_is_not_there_refuses_them_all() {
    let bench = bench();
    let (_, film) = bench.film().await;
    let both = given(json!([mark(&film.id, 1.0, "Раз"), mark("r-000000000000", 1.0, "Два")]));
    assert_eq!(bench.talk.marked(&admin(), &both).unwrap_err().status.as_u16(), 404);
    let own = given(json!([mark(&film.id, 1.0, "Раз")]));
    let other =
        crate::core::identity::principal::user_principal("p2", "Боря", crate::core::identity::Role::Member, None);
    assert_eq!(bench.talk.marked(&other, &own).unwrap_err().status.as_u16(), 404);
    bench.talk.results().unwrap().remove(&film.id, "p1").unwrap();
    let refused = bench.talk.marked(&admin(), &own).unwrap_err();
    assert!(refused.message.contains("«Ролик» убрано"), "{}", refused.message);
}

/// Words that do not fit into a line are cut evenly there and stay whole in the marks.
#[tokio::test]
async fn a_line_too_short_for_them_gives_each_its_share() {
    let bench = bench();
    let (first, film) = bench.film().await;
    let long: Vec<Value> = (0..20).map(|at| mark(&film.id, f64::from(at), &"слово ".repeat(150))).collect();
    let origin = bench.marked(Some(&first.task), "Коротко", given(json!(long)));
    let set = bench.talk.marks().unwrap().get(&origin.marks.as_ref().unwrap().set).unwrap();
    let text = set.text(4_000);
    assert!((3_500..=4_000).contains(&text.chars().count()), "{}", text.chars().count());
    assert!(text.starts_with("Коротко\n\n1. 0:00: слово") && text.contains("\n20. 0:19: слово"));
    assert!(set.marks.iter().all(|mark| mark.words.chars().count() > 890));
}

/// Said in the chat with nothing opened, words name their thing by its ref: its task goes on, and its agent reads which
/// thing is meant. A ref nobody can see is no guess: the face is told so.
#[tokio::test]
async fn words_with_nothing_opened_name_their_thing() {
    let bench = bench();
    let (first, film) = bench.film().await;
    let tools = TalkConnector::new(&bench.talk).tools();
    let start = tools.iter().find(|tool| tool.tool.name == "work_start").unwrap();
    let context = ToolContext {
        principal: admin(),
        cancel: CancellationToken::new(),
        ear: None,
        origin: Some(typed().in_thread(Some(bench.chat.main_of(&admin()).unwrap().id))),
        told: Default::default(),
    };
    let input = |about: &str| {
        let input = json!({ "brief": "Сделать ролик светлее", "says": "Делаю ролик светлее", "about": about });
        input.as_object().cloned().unwrap()
    };
    let none = (start.run)(input("results:r-000000000000"), context.clone()).await.expect_err("no such thing");
    let words = &none.downcast_ref::<ModelWords>().expect("for the model").0;
    assert!(words.contains("results:r-000000000000"), "{words}");
    assert_eq!(bench.talk.works().in_task(&first.task).len(), 1);

    (start.run)(input(&format!("results:{}", film.id)), context).await.expect("given");
    let run = bench.talk.works().in_task(&first.task).pop().unwrap();
    assert_ne!(run.id, first.id, "the film's own task goes on");
    bench.begun(&run.id).await;
    let brief = bench.one.tasks().pop().unwrap();
    assert!(brief.contains("Сделать ролик светлее") && brief.contains("Ролик.mp4"), "{brief}");
}
