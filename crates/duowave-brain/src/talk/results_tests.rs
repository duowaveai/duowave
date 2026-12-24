//! The results' store (docs/plans/task-threads.md, section 5) over a folder of a test's own: what becomes a result, what
//! is a version of one, and what is never touched.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::attach::{AttachedFile, Held, TalkFiles};
use super::origin::{About, Activator, Origin};
use super::results::{Asked, Kept, Results, Shown, Whose, Windows, MESSAGE, PAGE, VERSIONS, WINDOW};
use super::threads::{self, NewMessage, Thread, Who};
use super::works::{made, Made, NewWork, Work, WorkCard, Works, SYSTEM};
use crate::core::events::EventBus;
use crate::core::identity::principal::user_principal;
use crate::core::identity::{Principal, Role};
use crate::platform::http::ApiError;
use crate::storage::Db;
use crate::utils::time::now_ms;

/// The home's folders in a test's own: `files/work/1/a.md` is `<it>/files/work/1/a.md`.
pub(super) struct Disk(pub(super) PathBuf);

impl TalkFiles for Disk {
    fn hold(&self, _: &Principal, _: &str, _: &[u8]) -> Result<Held, ApiError> {
        unimplemented!()
    }
    fn hold_paths(&self, _: &[PathBuf]) -> Vec<Held> {
        Vec::new()
    }
    fn held(&self, _: &Principal, _: &[String]) -> Vec<Held> {
        Vec::new()
    }
    fn forget(&self, _: &Principal, _: &str) -> Result<(), ApiError> {
        Ok(())
    }
    fn preview(&self, _: &Principal, _: &str) -> Result<Vec<u8>, ApiError> {
        unimplemented!()
    }
    fn take(&self, _: &Principal, _: &Thread, _: &[String], _: &[String]) -> Result<Vec<AttachedFile>, ApiError> {
        Ok(Vec::new())
    }
    fn file_at(&self, address: &str) -> Option<PathBuf> {
        Some(self.0.join(address)).filter(|file| file.is_file())
    }
    fn text_at(&self, file: &Path) -> Option<String> {
        std::fs::read_to_string(file).ok()
    }
}

/// One window is open, of a tool that only reads.
struct Open;

impl Windows for Open {
    fn shown(&self, view: &str) -> Option<Shown> {
        let data = json!({ "server": "flights", "tool": "search", "arguments": { "to": "Porto" }, "readOnly": true });
        (view == "v-1").then(|| Shown { page: "<p>4</p>".into(), data, from: Some("Авиабилеты".into()) })
    }
}

struct Bench {
    dir: tempfile::TempDir,
    db: Arc<Db>,
    works: Works,
    results: Arc<Results>,
}

fn bench() -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::memory());
    let results = Results::new(db.clone(), EventBus::new(), Some(dir.path().join("results")));
    results.set_files(Arc::new(Disk(dir.path().to_path_buf())));
    results.set_windows(Arc::new(Open));
    Bench { works: Works::open(Some(db.clone())), dir, db, results }
}

fn person(id: &str) -> Principal {
    user_principal(id, "Аня", Role::Member, None)
}

impl Bench {
    /// A run of `task`, or of a task of its own.
    fn run(&self, task: Option<&Work>, words: &str, who: &str) -> Work {
        let mine = threads::main_of(&self.db, who, now_ms()).unwrap();
        self.run_pointing(task, words, &mine, None)
    }

    fn run_pointing(&self, task: Option<&Work>, words: &str, chat: &Thread, about: Option<About>) -> Work {
        let origin = Origin::computer(Activator::Text).of(&person("p1")).in_thread(Some(chat.id.clone()));
        let work = self.works.create(NewWork {
            kind: SYSTEM,
            face: None,
            executor: "systems".into(),
            target: None,
            title: words.into(),
            brief: words.into(),
            origin: origin.pointing_at(about),
            again: false,
        });
        let task = task.map(|work| work.task.clone());
        self.works.update(&work.id, |work| work.task = task.unwrap_or_else(|| work.id.clone())).unwrap()
    }

    fn put(&self, address: &str, text: &str) -> PathBuf {
        let file = self.dir.path().join(address);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        file
    }

    /// A run leaves a file with these words.
    fn leaves(&self, work: &Work, address: &str, text: &str) -> Work {
        self.put(address, text);
        let thing = Made { kind: made::FILE.into(), id: address.into(), title: name(address), at: now_ms() };
        let work = self.works.made(&work.id, thing.clone()).unwrap();
        self.results.made(&work, &thing);
        work
    }

    fn shows(&self, work: &Work, card: WorkCard) {
        let work = self.works.update(&work.id, |work| work.card = Some(card)).unwrap();
        self.results.card(&work);
    }

    fn read(&self, kept: &Kept, version: u32) -> String {
        let version = self.results.version(&kept.id, version).unwrap();
        std::fs::read_to_string(self.results.file_of(kept, &version).unwrap()).unwrap()
    }

    fn copies(&self) -> usize {
        std::fs::read_dir(self.dir.path().join("results")).map(|all| all.count()).unwrap_or_default()
    }

    /// What was told of the results, oldest first: what happened and the version.
    fn told(&self) -> Vec<(String, i64)> {
        let filter = crate::course::Filter {
            kinds: vec![crate::course::kinds::RESULT_CHANGE.into()],
            ..crate::course::Filter::default()
        };
        let mut events = crate::course::read(&self.db, &filter).unwrap();
        events.sort_by_key(|stored| stored.id);
        let what = |stored: &crate::course::Stored| {
            let data = stored.event.data.clone().unwrap();
            (data["what"].as_str().unwrap().to_string(), data["version"].as_i64().unwrap())
        };
        events.iter().map(what).collect()
    }
}

fn name(address: &str) -> String {
    address.rsplit('/').next().unwrap().to_string()
}

fn titled(title: &str, parts: Value) -> WorkCard {
    WorkCard { title: Some(title.into()), parts, words: title.into(), ..WorkCard::default() }
}

/// A follow-up of a task puts its file under its own address: the same name in the same task is the same thing, and its
/// old words stay.
#[test]
fn a_changed_file_is_a_version_and_the_old_one_opens() {
    let bench = bench();
    let first = bench.run(None, "сделай план поездки", "p1");
    bench.leaves(&first, "files/work/1/план.md", "первый");
    // The same run writes it again: still its one version.
    let first = bench.leaves(&first, "files/work/1/план.md", "первый, дописан");
    let second = bench.run(Some(&first), "добавь музеи", "p1");
    bench.leaves(&second, "files/work/2/план.md", "второй");

    let of_task = bench.results.of_task(&first.task);
    assert_eq!(of_task.len(), 1, "{of_task:?}");
    let plan = &of_task[0];
    assert_eq!((plan.title.as_str(), plan.version, plan.kind.as_str()), ("план", 2, made::FILE));
    assert_eq!((bench.read(plan, 1).as_str(), bench.read(plan, 2).as_str()), ("первый, дописан", "второй"));
    let versions = bench.results.versions(&plan.id);
    assert_eq!(versions[0].words.as_deref(), Some("добавь музеи"));
    assert_eq!(versions[0].work.as_deref(), Some(second.id.as_str()));
    // The same bytes again are no version, and neither is the end of the run.
    let third = bench.run(Some(&first), "проверь ещё раз", "p1");
    let third = bench.leaves(&third, "files/work/2/план.md", "второй");
    bench.results.ended(&third);
    assert_eq!(bench.results.get(&plan.id).unwrap().version, 2);
    assert_eq!(bench.told(), [("kept".to_string(), 1), ("version".to_string(), 2)]);
    // What it wrote after it had named the file is in its version once it ends.
    bench.put("files/work/2/план.md", "третий");
    bench.results.ended(&third);
    let plan = bench.results.get(&plan.id).unwrap();
    assert_eq!((plan.version, bench.read(&plan, 3).as_str()), (3, "третий"));
}

/// A page is all its files, whichever comes first; what it only links to is both a part and a thing of its own; a
/// program's source is not a result until its agent shows it.
#[test]
fn a_page_takes_its_files_in() {
    let bench = bench();
    let work = bench.run(None, "оформи страницей", "p1");
    let at = |name: &str| format!("files/work/1/{name}");
    let work = bench.leaves(&work, &at("style.css"), "body { background: url('img/a b.png') }");
    let work = bench.leaves(&work, &at("img/a b.png"), "png");
    assert_eq!(bench.results.of_task(&work.task).len(), 1, "a picture alone is looked at");
    let page = "<title>Ночь в\nПорту &amp; рядом</title><link href=\"style.css?v=2\"><a href='смета.pdf'>pdf</a>\
                <img src=\"https://example.com/x.png\"><script src=\"../секрет.js\"></script>";
    bench.put("files/work/секрет.js", "no");
    let work = bench.leaves(&work, &at("смета.pdf"), "%PDF");
    let work = bench.leaves(&work, &at("night.html"), page);
    let work = bench.leaves(&work, &at("сборка.py"), "print()");
    let work = bench.leaves(&work, &at("script.js"), "1");

    let mut left: Vec<(String, String)> =
        bench.results.of_task(&work.task).into_iter().map(|kept| (kept.kind, kept.title)).collect();
    left.sort();
    assert_eq!(left, [(made::FILE.to_string(), "смета".to_string()), (PAGE.into(), "Ночь в Порту & рядом".into())]);
    let page = bench.results.of_task(&work.task).into_iter().find(|kept| kept.kind == PAGE).unwrap();
    let folder = bench.results.folder(&page.id, 1).unwrap();
    for held in ["night.html", "style.css", "img/a b.png", "смета.pdf"] {
        assert!(folder.join(held).is_file(), "{held}");
    }
    assert!(!folder.join("script.js").exists() && !folder.join("секрет.js").exists());
    assert_eq!(bench.results.version(&page.id, 1).unwrap().name.as_deref(), Some("night.html"));
}

/// An `index.html` in a folder of its own is that folder, the pages in it too; in a folder many things lie in it is not.
#[test]
fn a_site_is_its_folder() {
    let bench = bench();
    let work = bench.run(None, "сделай сайт", "p1");
    bench.put("files/project/Сад/output/сайт/data/list.json", "[]");
    let work = bench.leaves(&work, "files/project/Сад/output/сайт/about.html", "<p>о нас</p>");
    let work = bench.leaves(&work, "files/project/Сад/output/сайт/index.html", "<a href=\"about.html\">о нас</a>");
    bench.put("files/project/Сад/output/чужое.txt", "не его");
    let work = bench.leaves(&work, "files/project/Сад/output/index.html", "<p>обложка</p>");
    let kept = bench.results.of_task(&work.task);
    assert_eq!(kept.len(), 2, "{kept:?}");
    let site = kept.iter().find(|kept| kept.of.id.contains("сайт")).unwrap();
    let folder = bench.results.folder(&site.id, 1).unwrap();
    assert!(folder.join("data/list.json").is_file() && folder.join("about.html").is_file());
    let cover = kept.iter().find(|kept| kept.id != site.id).unwrap();
    assert!(!bench.results.folder(&cover.id, 1).unwrap().join("чужое.txt").exists());
}

/// What a person changed in the file by hand is a version, «Вернуть эту» writes the old bytes back beside it, and
/// nothing a person has is deleted: not by a version, not by «Убрать», not with the task.
#[test]
fn the_persons_file_stays_theirs() {
    let bench = bench();
    let work = bench.run(None, "запиши список", "p1");
    let work = bench.leaves(&work, "files/home/Agent/список.md", "хлеб");
    let id = bench.results.of_task(&work.task)[0].id.clone();
    let file = bench.put("files/home/Agent/список.md", "хлеб, соль");
    let list = bench.results.settled(&id).unwrap();
    assert_eq!((list.version, bench.read(&list, 2).as_str()), (2, "хлеб, соль"));
    assert_eq!(bench.results.settled(&id).unwrap().version, 2, "opened again: the same");
    let list = bench.results.restore(&id, 1, "p1").unwrap();
    assert_eq!((list.version, std::fs::read_to_string(&file).unwrap().as_str()), (3, "хлеб"));
    assert!(list.seen_by("p1") && !list.seen_by("p2"));
    assert_eq!(bench.read(&list, 2), "хлеб, соль", "what was there before stays a version");

    bench.results.remove(&id, "p1").unwrap();
    assert!(bench.results.of_task(&work.task).is_empty());
    bench.results.sweep(now_ms());
    assert!(bench.results.back(&id, "p1").is_some() && bench.copies() == 1, "«Вернуть» while the night has not come");
    bench.results.remove(&id, "p1").unwrap();
    bench.results.sweep(now_ms() + 13 * 3600 * 1000);
    assert!(bench.results.get(&id).is_none() && bench.copies() == 0);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "хлеб");
    let what: Vec<String> = bench.told().into_iter().map(|(what, _)| what).collect();
    assert_eq!(what, ["kept", "version", "restored", "removed", "back", "removed"]);
}

/// A card that only hands a file over is that file; a card of the same name in the same task is its next version, of
/// another name another result, and one the words pointed at is its version whatever its name.
#[test]
fn cards_and_windows_are_results() {
    let bench = bench();
    let work = bench.run(None, "найди три фильма", "p1");
    bench.put("files/home/Agent/films.py", "print()");
    let file =
        json!({ "file": { "address": "files/home/Agent/films.py", "title": "Поиск фильмов" }, "say": "Готово." });
    bench.shows(&work, titled("Файл", file));
    let kept = bench.results.of_task(&work.task);
    assert_eq!(kept.iter().map(|kept| kept.title.as_str()).collect::<Vec<_>>(), ["Поиск фильмов"]);

    let films =
        |names: &[&str]| json!({ "items": names.iter().map(|name| json!({ "title": name })).collect::<Vec<_>>() });
    let work = bench.run(None, "найди три фильма", "p1");
    bench.shows(&work, titled("Три фильма", films(&["Тихий берег"])));
    let next = bench.run(Some(&work), "ещё один", "p1");
    bench.shows(&next, titled("Три фильма", films(&["Тихий берег", "Последний рейс"])));
    let other = bench.run(Some(&work), "а теперь комедии", "p1");
    bench.shows(&other, titled("Три комедии", films(&["Почтальон"])));
    let kept = bench.results.of_task(&work.task);
    let of = |title: &str| kept.iter().find(|kept| kept.title == title).cloned().unwrap();
    assert_eq!((kept.len(), of("Три фильма").version, of("Три комедии").version), (2, 2, 1));
    let data = |version: u32| {
        let known = of("Три фильма");
        bench.results.data_of(&known, &bench.results.version(&known.id, version).unwrap()).unwrap()
    };
    assert_eq!(data(1)["parts"]["items"].as_array().unwrap().len(), 1);
    assert_eq!(data(2)["parts"]["items"].as_array().unwrap().len(), 2);

    // Pointed at, from another task.
    let chat = threads::main_of(&bench.db, "p1", now_ms()).unwrap();
    let about = About { result: of("Три комедии").id, version: 1, place: None, words: None };
    let there = bench.run_pointing(None, "замени вторую", &chat, Some(about));
    bench.shows(&there, titled("Две комедии", films(&["Почтальон", "Дорога"])));
    let changed = bench.results.get(&of("Три комедии").id).unwrap();
    assert_eq!((changed.title.as_str(), changed.version), ("Две комедии", 2));
    assert_eq!(bench.results.of_task(&there.task).len(), 1, "the task that changed it shows it too");

    // A window keeps its page and what it was given, and says so of itself.
    let looked = bench.run(None, "билеты в Порту", "p1");
    let window = WorkCard { view: Some("v-1".into()), words: "четыре рейса".into(), ..WorkCard::default() };
    bench.shows(&looked, window.clone());
    let kept = bench.results.of_task(&looked.task).pop().unwrap();
    assert_eq!((kept.kind.as_str(), kept.of.from.as_deref()), (WINDOW, Some("Авиабилеты")));
    let version = bench.results.version(&kept.id, 1).unwrap();
    assert_eq!(bench.read(&kept, 1), "<p>4</p>");
    assert_eq!(bench.results.data_of(&kept, &version).unwrap()["arguments"]["to"], "Porto");
    assert_eq!(bench.results.text_of(&kept, &version).as_deref(), Some("четыре рейса"));
    let fresh = Shown { page: "<p>5</p>".into(), data: json!({}), from: None };
    let kept = bench.results.refreshed(&kept.id, "p1", &fresh, "пять рейсов").unwrap();
    assert_eq!(
        (kept.version, bench.read(&kept, 1).as_str(), bench.read(&kept, 2).as_str()),
        (2, "<p>4</p>", "<p>5</p>")
    );
}

/// The same address in the chats of two people is two results: neither sees the other's.
#[test]
fn one_persons_result_is_never_anothers_version() {
    let bench = bench();
    let mine = bench.run(None, "сделай список", "p1");
    bench.leaves(&mine, "files/home/Agent/список.md", "мой");
    let theirs = bench.run(None, "сделай список", "p2");
    bench.leaves(&theirs, "files/home/Agent/список.md", "чужой");
    let list = |who: &str| {
        let chat = threads::main_of(&bench.db, who, now_ms()).unwrap();
        bench.results.page(Whose::Thread(&chat.id), &Asked { limit: 10, ..Asked::default() }).0
    };
    let (one, two) = (list("p1"), list("p2"));
    assert_eq!((one.len(), two.len()), (1, 1));
    assert_eq!((bench.read(&one[0], 1).as_str(), bench.read(&two[0], 1).as_str()), ("мой", "чужой"));
    let page = |before: Option<u64>, kinds: &[&str]| {
        let chat = threads::main_of(&bench.db, "p1", now_ms()).unwrap();
        let kinds = kinds.iter().map(|kind| kind.to_string()).collect();
        bench.results.page(Whose::Thread(&chat.id), &Asked { kinds, before, limit: 10 }).0.len()
    };
    assert_eq!((page(None, &[PAGE]), page(None, &[made::FILE, PAGE]), page(Some(one[0].updated_at), &[])), (0, 1, 0));
    let all = |who: &str| bench.results.page(Whose::Person(who), &Asked { limit: 10, ..Asked::default() }).0;
    assert_eq!((all("p1"), all("p2")), (one, two), "a person's list is of their own chats and the home's");
}

/// What changed at one moment is never cut in two by a page: the next one is asked with that moment.
#[test]
fn a_page_ends_between_moments() {
    let bench = bench();
    let work = bench.run(None, "сделай файлы", threads::HOUSEHOLD);
    for name in ["а.md", "б.md", "в.md", "г.md", "д.md"] {
        bench.leaves(&work, &format!("files/work/1/{name}"), name);
    }
    let at = |name: &str, at: i64| {
        let set = "UPDATE talk_results SET updated_at = ?2 WHERE title = ?1";
        bench.db.with(|c| c.execute(set, rusqlite::params![name, at])).unwrap();
    };
    [("а", 50), ("б", 40), ("в", 40), ("г", 40), ("д", 30)].into_iter().for_each(|(name, moment)| at(name, moment));
    let page = |before: Option<u64>, limit: usize| {
        let (found, next) = bench.results.page(Whose::Person("p1"), &Asked { before, limit, ..Asked::default() });
        let mut names: Vec<String> = found.into_iter().map(|kept| kept.title).collect();
        names.sort();
        (names.concat(), next)
    };
    assert_eq!(page(None, 1), ("а".into(), Some(50)));
    assert_eq!(page(None, 2), ("абвг".into(), Some(40)));
    assert_eq!(page(Some(50), 3), ("бвг".into(), Some(40)));
    assert_eq!(page(Some(40), 3), ("д".into(), None));
    assert_eq!(page(None, 5), ("абвгд".into(), None));
}

/// «В результаты» keeps an answer once, by its first phrase; a line with nothing to keep keeps nothing.
#[test]
fn an_answer_is_kept_by_a_tap() {
    let bench = bench();
    let chat = threads::main_of(&bench.db, "p1", now_ms()).unwrap();
    let say = |text: &str, card: Option<Value>| {
        let line = NewMessage {
            thread: chat.id.clone(),
            at: now_ms(),
            who: Some(Who::Character),
            text: text.into(),
            card,
            ..NewMessage::default()
        };
        threads::append(&bench.db, line).unwrap().unwrap()
    };
    let told = say("## **Рецепт хлеба**: мука, вода и соль.\n\nЗамесить.", None);
    let kept = bench.results.keep("p1", &chat, &told).unwrap();
    assert_eq!((kept.kind.as_str(), kept.title.as_str(), kept.seen_by("p1")), (MESSAGE, "Рецепт хлеба", true));
    assert_eq!(bench.read(&kept, 1), told.text);
    assert_eq!(bench.results.keep("p1", &chat, &told).unwrap().id, kept.id);
    bench.results.remove(&kept.id, "p1");
    assert_eq!(bench.results.keep("p1", &chat, &told).unwrap().removed_at, None, "kept again: it is back");

    let named = bench.results.rename(&kept.id, " Хлеб  бабушки ", "p1").unwrap();
    assert_eq!((named.title.as_str(), named.of.named), ("Хлеб бабушки", true));
    let card = json!({ "kind": "result", "title": "Курс", "parts": { "big": "91,2" }, "from": "Биржа" });
    let kept = bench.results.keep("p1", &chat, &say("Курс вырос.", Some(card))).unwrap();
    assert_eq!((kept.kind.as_str(), kept.title.as_str(), kept.of.from.as_deref()), (made::CARD, "Курс", Some("Биржа")));
    let window = json!({ "kind": "view", "view": "v-1", "tool": "Поиск рейсов", "text": "четыре рейса" });
    let kept = bench.results.keep("p1", &chat, &say("Нашла.", Some(window))).unwrap();
    assert_eq!((kept.kind.as_str(), kept.title.as_str()), (WINDOW, "Поиск рейсов"));
    assert!(bench.results.keep("p1", &chat, &say(" ", None)).is_none());
}

/// A thing built by us keeps its own history: a row and its runs, no copy.
#[test]
fn a_built_thing_has_a_row_and_no_copy() {
    let bench = bench();
    let work = bench.run(None, "сделай часы", "p1");
    let thing = |kind: &str, title: &str| Made { kind: kind.into(), id: "p-1".into(), title: title.into(), at: 1 };
    bench.results.made(&work, &thing(made::DRAFT, "Часы"));
    bench.results.made(&work, &thing(made::WIDGET, "Часы"));
    let next = bench.run(Some(&work), "крупнее", "p1");
    bench.results.made(&next, &thing(made::GAME, "Часы с игрой"));
    let kept = bench.results.of_task(&work.task);
    assert_eq!(kept.len(), 1, "a draft is one thing whatever its shape: {kept:?}");
    assert_eq!((kept[0].kind.as_str(), kept[0].title.as_str(), kept[0].version), (made::GAME, "Часы с игрой", 2));
    assert!(bench.results.versions(&kept[0].id).iter().all(|version| version.name.is_none()) && bench.copies() == 0);
}

#[test]
fn the_oldest_versions_go_and_a_big_file_has_no_copy() {
    let bench = bench();
    let mut work = bench.run(None, "веди счёт", "p1");
    for n in 0..VERSIONS + 3 {
        work = bench.run(Some(&work), "дальше", "p1");
        bench.leaves(&work, "files/home/Agent/счёт.txt", &n.to_string());
    }
    let kept = bench.results.of_task(&work.task).pop().unwrap();
    let versions = bench.results.versions(&kept.id);
    assert_eq!((versions.len(), versions[0].version, versions.last().unwrap().version), (VERSIONS, 23, 4));
    assert!(!bench.results.folder(&kept.id, 3).unwrap().exists());

    let big = bench.dir.path().join("files/home/Agent/кино.mp4");
    std::fs::File::create(&big).unwrap().set_len(super::results::COPY_MAX + 1).unwrap();
    let thing =
        Made { kind: made::FILE.into(), id: "files/home/Agent/кино.mp4".into(), title: "Кино".into(), at: 1 };
    let film = bench.run(None, "смонтируй", "p1");
    let film = bench.works.made(&film.id, thing.clone()).unwrap();
    bench.results.made(&film, &thing);
    let kept = bench.results.of_task(&film.task).pop().unwrap();
    let version = bench.results.version(&kept.id, 1).unwrap();
    assert_eq!((version.name.as_deref(), version.bytes), (None, 0));
    assert_eq!(bench.results.file_of(&kept, &version).as_deref(), Some(big.as_path()), "opened from where it lies");
}

/// A deleted task takes its results and our copies; a station keeps rows alone.
#[test]
fn a_task_goes_with_its_results_and_a_station_keeps_rows() {
    let bench = bench();
    let work = bench.run(None, "сделай план", "p1");
    let work = bench.leaves(&work, "files/work/1/план.md", "план");
    let other = bench.run(None, "другая", "p1");
    bench.leaves(&other, "files/work/2/план.md", "другой");
    assert_eq!((bench.results.forget_task(&work.task), bench.copies()), (1, 1));
    assert!(bench.dir.path().join("files/work/1/план.md").is_file());
    // A copy whose row is gone goes at the upkeep's pass, a folder that is not ours stays.
    std::fs::create_dir_all(bench.dir.path().join("results/r-0123456789ab/1")).unwrap();
    std::fs::create_dir_all(bench.dir.path().join("results/чужое")).unwrap();
    bench.results.sweep(now_ms());
    assert_eq!(bench.copies(), 2);

    let station = Results::new(bench.db.clone(), EventBus::new(), None);
    station.set_files(Arc::new(Disk(bench.dir.path().to_path_buf())));
    let next = bench.run(Some(&other), "ещё", "p1");
    let thing = next.clone();
    station.made(
        &thing,
        &Made { kind: made::FILE.into(), id: "files/work/3/план.md".into(), title: "план.md".into(), at: 1 },
    );
    let kept = station.of_task(&other.task).pop().unwrap();
    assert_eq!((kept.version, station.version(&kept.id, 2).unwrap().name), (2, None));
    station.sweep(now_ms() + 40 * 24 * 3600 * 1000);
    assert!(station.of_task(&other.task).is_empty(), "a month");
    assert!(Path::new(&bench.dir.path().join("files/work/2/план.md")).is_file());
}

/// An older version ran on a base that has the tasks already (`older.rs`; the owner's trial apps of 23.12, one after
/// the other): at the next start its works are tasks with their talks and results as if they had been begun here, and
/// a deleted one does not come back.
#[test]
fn what_an_older_version_began_is_a_task_like_any_other() {
    let bench = bench();
    let mine = threads::main_of(&bench.db, "p1", now_ms()).unwrap();
    let known = bench.run(None, "сделай меню", "p1");
    let made = |work: &Work, address: &str, text: &str| {
        bench.put(address, text);
        let thing = Made { kind: made::FILE.into(), id: address.into(), title: name(address), at: 1 };
        bench.works.made(&work.id, thing).unwrap()
    };
    let (menu, bikes, route) = (
        made(&bench.run(None, "меню крупнее", "p1"), "files/work/1/меню.md", "крупнее"),
        made(&bench.run(None, "велосипеды в Порту", "p1"), "files/work/2/аренда.md", "цены"),
        bench.run(None, "и маршрут", "p1"),
    );
    let say = |who: Who, text: &str, request: &str, card: Option<Value>| {
        let line = NewMessage {
            thread: mine.id.clone(),
            at: now_ms(),
            who: Some(who),
            text: text.into(),
            request: Some(request.into()),
            card,
            ..NewMessage::default()
        };
        threads::append(&bench.db, line).unwrap().unwrap();
    };
    say(Who::Person, "велосипеды в Порту", "q-1", None);
    say(Who::Character, "Передаю агенту.", "q-1", Some(json!({ "kind": "work", "work": bikes.id })));
    say(Who::Person, "а который час?", "q-2", None);
    say(Who::Character, "Десять.", "q-2", None);
    // As the older version wrote them: it knows which work one went on from, and no task.
    bench
        .db
        .with(|c| {
            for (id, from) in [(&menu.id, Some(&known.id)), (&bikes.id, None), (&route.id, Some(&bikes.id))] {
                c.execute(
                    "UPDATE works SET task = NULL, from_work = ?2, state = 'done', ended_at = 5000 WHERE id = ?1",
                    rusqlite::params![id, from],
                )?;
            }
            Ok(())
        })
        .unwrap();

    let layer = super::layer::TalkLayer::new(Some(bench.db.clone()), EventBus::new());
    layer.set_results(bench.results.clone());
    layer.keep_older();
    let task = |work: &Work| layer.works.task_of(&work.id).unwrap();
    assert_eq!((task(&menu), task(&bikes), task(&route)), (known.id.clone(), bikes.id.clone(), bikes.id.clone()));
    let talk = threads::messages_of_task(&bench.db, &bikes.id, None, 10).unwrap();
    let words: Vec<&str> = talk.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(words, ["велосипеды в Порту", "Передаю агенту."], "its phrase and its answer, no other");
    assert_eq!(threads::task_seen_at(&bench.db, &bikes.id, "p1").unwrap(), 5000, "it ended in front of the person");
    let kept = bench.results.of_task(&bikes.id).pop().unwrap();
    assert_eq!((kept.title.as_str(), kept.updated_at, kept.seen_by("p1")), ("аренда", 5000, true));
    assert_eq!(bench.read(&kept, 1), "цены");
    assert_eq!(bench.results.of_task(&known.id).len(), 1);

    // Done once; and what is deleted is gone at the next start too.
    layer.keep_older();
    assert_eq!(bench.results.versions(&kept.id).len(), 1);
    layer.works.forget_task(&bikes.id);
    let next = Works::open(Some(bench.db.clone()));
    assert!(next.take_older().is_empty());
    assert!(next.get(&route.id).is_none() && next.get(&menu.id).is_some());
}
