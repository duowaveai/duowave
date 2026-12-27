//! The history over a disk of a test's own: steps, versions, a rename, a removed file, the limits and their order, a
//! stop in the middle of a run, a big step; what is put into a folder and what never is.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::*;
use crate::storage::Db;

struct Bench {
    dir: tempfile::TempDir,
    db: Arc<Db>,
    files: Arc<History>,
}

const TASK: &str = "files/home/Agent/План";

fn bench_within(limits: Limits) -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::memory());
    let files = History::within(db.clone(), Some(dir.path().join("data")), limits);
    Bench { dir, db, files }
}

fn bench() -> Bench {
    bench_within(Limits::default())
}

fn run(key: &str) -> Step {
    Step::new(what::RUN, "agent-light", How::Seen).key(key).label(Some("task:1".into()))
}

fn read(place: &Path) -> String {
    std::fs::read_to_string(place).unwrap()
}

impl Bench {
    fn at(&self, address: &str) -> PathBuf {
        self.dir.path().join(address)
    }

    fn put(&self, address: &str, text: &str) -> PathBuf {
        let place = self.at(address);
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        std::fs::write(&place, text).unwrap();
        place
    }

    fn parts(&self, address: &str) -> Parts {
        vec![(self.at(address), address.rsplit('/').next().unwrap().to_string())]
    }

    fn keep(&self, address: &str, step: &Step) -> Option<Kept> {
        self.files.keep(&Coming { file: None, address, parts: &self.parts(address), placed: true, over: None }, step)
    }

    fn read(&self, file: &str, version: u32) -> String {
        read(&self.files.open(file, version).unwrap()[0].0)
    }

    fn before(&self, key: &str) {
        self.files.before(key, TASK, &self.at(TASK), &[]);
    }

    fn after(&self, key: &str) -> Option<usize> {
        self.files.after(key, &run(key), &HashSet::new())
    }

    fn changes(&self, file: &str) -> Vec<(String, Option<u32>, Option<u32>)> {
        self.files.read(|c| {
            let mut asked = c.prepare(
                "SELECT c.what, c.from_version, c.to_version FROM file_history_changes c
                 JOIN file_history_steps s ON s.id = c.step WHERE c.file = ?1 ORDER BY s.rowid, c.rowid",
            )?;
            let rows = asked.query_map([file], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?.collect();
            rows
        })
    }

    fn count(&self, table: &str) -> i64 {
        self.db.with(|c| c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))).unwrap()
    }
}

/// A run changes a file nobody had kept: what was there is the version before it. A new file has no version before.
#[test]
fn the_first_change_has_the_original_before_it() {
    let bench = bench();
    let (plan, new) = (format!("{TASK}/план.md"), format!("{TASK}/новый.md"));
    bench.put(&plan, "было");
    bench.put(&format!("{TASK}/тихо.md"), "никто не трогал");
    bench.before("work-1");
    bench.put(&plan, "стало");
    let kept = bench.keep(&plan, &run("work-1")).unwrap();
    bench.put(&new, "новый");
    assert_eq!(bench.after("work-1"), Some(2));
    assert_eq!(kept.version, 2);
    assert_eq!((bench.read(&kept.file, 1), bench.read(&kept.file, 2)), ("было".into(), "стало".into()));
    assert_eq!(bench.changes(&kept.file), [("changed".to_string(), Some(1), Some(2))]);
    let new = bench.files.of_address(&new).unwrap();
    assert_eq!((new.head, bench.changes(&new.id)), (1, vec![("made".into(), None, Some(1))]));
    assert!(bench.files.of_address(&format!("{TASK}/тихо.md")).is_none(), "what did not change has no row");
    assert_eq!((bench.count("file_history_steps"), bench.files.set_aside().len()), (1, 0));
}

/// One run writes a file several times: one version, one step. The next run is the next version.
#[test]
fn a_run_is_one_version() {
    let bench = bench();
    let plan = format!("{TASK}/план.md");
    bench.put(&plan, "0");
    bench.before("work-1");
    let mut last = 0;
    for text in ["1", "12", "123"] {
        bench.put(&plan, text);
        let over = (last > 0).then_some(last);
        let coming = Coming { file: None, address: &plan, parts: &bench.parts(&plan), placed: true, over };
        last = bench.files.keep(&coming, &run("work-1")).unwrap().version;
    }
    bench.put(&plan, "1234");
    bench.after("work-1");
    let file = bench.files.of_address(&plan).unwrap();
    assert_eq!((file.head, bench.read(&file.id, 1), bench.read(&file.id, 2)), (2, "0".into(), "1234".into()));
    bench.put(&plan, "дальше");
    assert_eq!(bench.keep(&plan, &run("work-2")).unwrap().version, 3);
    assert!(!bench.keep(&plan, &run("work-3")).unwrap().new, "the same content again is no new version");
}

/// The hub stopped in the middle of a run: what was set aside is on the disk, and a second look changes nothing of it.
#[test]
fn a_stop_in_the_middle_loses_nothing() {
    let bench = bench();
    let plan = format!("{TASK}/план.md");
    bench.put(&plan, "до");
    bench.before("work-7");
    bench.put(&plan, "посередине");
    let files = History::new(bench.db.clone(), Some(bench.dir.path().join("data")));
    assert_eq!(files.set_aside(), ["work-7"]);
    files.before("work-7", TASK, &bench.at(TASK), &[]);
    bench.put(&plan, "после");
    files.after("work-7", &run("work-7"), &HashSet::new());
    let file = files.of_address(&plan).unwrap();
    assert_eq!((bench.read(&file.id, 1), bench.read(&file.id, 2)), ("до".into(), "после".into()));
}

/// A file moved by a run is the same file; one that is gone keeps what it was; a folder that is gone removed nothing.
#[test]
fn moved_and_removed() {
    let bench = bench();
    let (from, to, gone) = (format!("{TASK}/а.md"), format!("{TASK}/б/а.md"), format!("{TASK}/в.md"));
    bench.put(&from, "а");
    bench.put(&gone, "в");
    let file = bench.keep(&from, &Step::hand()).unwrap().file;
    bench.before("work-1");
    std::fs::create_dir_all(bench.at(&format!("{TASK}/б"))).unwrap();
    std::fs::rename(bench.at(&from), bench.at(&to)).unwrap();
    std::fs::remove_file(bench.at(&gone)).unwrap();
    bench.after("work-1");
    #[cfg(unix)]
    {
        assert_eq!(bench.files.file(&file).unwrap().address, to);
        assert!(bench.files.of_address(&from).is_none());
    }
    let gone = bench.files.of_address(&gone).unwrap();
    assert!(gone.removed_at.is_some() && gone.placed.is_none() && bench.read(&gone.id, 1) == "в");
    let _ = file;

    bench.before("work-2");
    std::fs::rename(bench.at(TASK), bench.at("files/home/Agent/Другое")).unwrap();
    assert_eq!(bench.after("work-2"), Some(0));
}

/// What a program brought is not looked into, and a step holds so many files.
#[test]
fn a_big_step_says_what_it_left_out() {
    let bench = bench_within(Limits { step_files: 5, ..Limits::default() });
    bench.put(&format!("{TASK}/начало.md"), "1");
    bench.before("work-1");
    for n in 0..8 {
        bench.put(&format!("{TASK}/{n}.md"), &n.to_string());
        bench.put(&format!("{TASK}/node_modules/{n}.js"), "x");
        bench.put(&format!("{TASK}/.git/{n}"), "x");
    }
    assert_eq!(bench.after("work-1"), Some(5));
    let left: i64 = bench
        .db
        .with(|c| c.query_row("SELECT left_out FROM file_history_steps WHERE key = 'work-1'", [], |row| row.get(0)))
        .unwrap();
    assert_eq!((left, bench.count("file_history_files")), (3, 5));
}

/// The rules of what stays: so many light ones, so many heavy ones, never the newest nor a young heavy one.
#[test]
fn the_oldest_go_and_their_rows_stay() {
    let limits = Limits { light: 10, light_versions: 3, heavy_versions: 2, young: 0, ..Limits::default() };
    let bench = bench_within(limits.clone());
    for n in 0..5 {
        bench.put("files/home/Agent/счёт.txt", &n.to_string());
        bench.put("files/home/Agent/кино.mp4", &format!("долгое кино номер {n}"));
        bench.keep("files/home/Agent/счёт.txt", &Step::hand()).unwrap();
        bench.keep("files/home/Agent/кино.mp4", &Step::hand()).unwrap();
        std::thread::sleep(Duration::from_millis(3));
    }
    let kept = |address: &str| {
        let file = bench.files.of_address(address).unwrap();
        let versions = bench.files.versions(&file.id);
        assert_eq!(versions.len(), 5, "the rows stay");
        versions.iter().filter(|version| version.is_kept()).map(|version| version.version).collect::<Vec<_>>()
    };
    assert_eq!((kept("files/home/Agent/счёт.txt"), kept("files/home/Agent/кино.mp4")), (vec![5, 4, 3], vec![5, 4]));

    // No room: the heavy ones go first, and the newest of each stays whatever its size.
    let tight = Limits { room: 5, ..limits };
    let files = History::within(bench.db.clone(), Some(bench.dir.path().join("data")), tight);
    assert!(files.clean(&|_| true) > 0);
    assert_eq!((kept("files/home/Agent/счёт.txt"), kept("files/home/Agent/кино.mp4")), (vec![5], vec![5]));
}

/// A heavy version of a minute ago stays, whatever the number.
#[test]
fn a_young_heavy_one_stays() {
    let bench = bench_within(Limits { light: 1, heavy_versions: 1, ..Limits::default() });
    for n in 0..4 {
        bench.put("files/home/Agent/кино.mp4", &format!("кино {n}"));
        bench.keep("files/home/Agent/кино.mp4", &Step::hand()).unwrap();
    }
    let file = bench.files.of_address("files/home/Agent/кино.mp4").unwrap();
    assert!(bench.files.versions(&file.id).iter().all(Version::is_kept));
}

/// A person's document: the work gets a copy, saves over it, and the folder has the old one until a press.
#[test]
fn a_persons_file_waits_for_a_press_and_goes_back() {
    let bench = bench();
    let address = "files/home/Documents/Договор.docx";
    let place = bench.put(address, "50 000");
    let chat = bench.at("files/home/Agent/Chat");
    let copy = bench.files.lend(address, &place, &chat, Some("work-1"), true).unwrap();
    assert_eq!((read(&copy), copy.file_name().unwrap().to_str()), ("50 000".into(), Some("Договор.docx")));
    let file = bench.files.of_address(address).unwrap();
    assert_eq!((file.head, file.placed), (1, Some(1)), "the original is kept before anybody writes");
    assert!(bench.files.changed_copies("work-1").is_empty());

    std::fs::write(&copy, "55 000").unwrap();
    assert_eq!(bench.files.changed_copies("work-1").len(), 1);
    let parts = [(copy.clone(), "Договор.docx".to_string())];
    let coming = Coming { file: Some(&file.id), address, parts: &parts, placed: false, over: None };
    let kept = bench.files.keep(&coming, &run("work-1")).unwrap();
    bench.files.copy_is(&copy, &kept.file, kept.version, Some("work-1"));
    let file = bench.files.file(&file.id).unwrap();
    assert!(bench.files.waits(&file, file.head) && (file.head, file.placed) == (2, Some(1)));
    assert_eq!(read(&place), "50 000", "the folder has the old one");

    // The next work goes on from what waits, not from the folder.
    bench.files.given_back("work-1");
    let again = bench.files.lend(address, &place, &chat, Some("work-2"), true).unwrap();
    assert_eq!((read(&again), again == copy), ("55 000".into(), true));

    let going = Going { file: file.id.clone(), version: 2, place: place.clone() };
    let press = Step::new(what::PUT, "person-1", How::Said);
    assert_eq!(bench.files.put(std::slice::from_ref(&going), false, &press), Ok(vec![2]));
    let file = bench.files.file(&file.id).unwrap();
    assert!(!bench.files.waits(&file, file.head) && bench.files.before_put(&file) == Some(1));
    assert_eq!(read(&place), "55 000");

    bench.files.put_back(&[(file.id.clone(), place.clone())], &press).unwrap();
    let file = bench.files.file(&file.id).unwrap();
    assert_eq!(
        (read(&place), bench.files.waits(&file, file.head), bench.files.before_put(&file)),
        ("50 000".into(), true, None)
    );
}

/// The person changed the file meanwhile: nothing is replaced, and with their word what they changed is kept first.
#[test]
fn a_file_changed_meanwhile_is_not_lost() {
    let bench = bench();
    let address = "files/home/Documents/Договор.docx";
    let place = bench.put(address, "было");
    let copy = bench.files.lend(address, &place, &bench.at("chat"), None, true).unwrap();
    std::fs::write(&copy, "агент").unwrap();
    let file = bench.files.copy_at(&copy).unwrap().file;
    let parts = [(copy, "Договор.docx".to_string())];
    let coming = Coming { file: Some(&file), address, parts: &parts, placed: false, over: None };
    bench.files.keep(&coming, &run("work-1")).unwrap();
    std::fs::write(&place, "сам поправил").unwrap();

    let going = [Going { file: file.clone(), version: 2, place: place.clone() }];
    let press = Step::new(what::PUT, "person-1", How::Said);
    assert_eq!(bench.files.put(&going, false, &press), Err((0, No::Changed)));
    assert_eq!(read(&place), "сам поправил");
    assert_eq!(bench.files.put(&going, true, &press), Ok(vec![4]));
    assert_eq!((read(&place), bench.read(&file, 3)), ("агент".into(), "сам поправил".into()));
    bench.files.put_back(&[(file, place.clone())], &press).unwrap();
    assert_eq!(read(&place), "сам поправил");
}

/// Twenty files and the tenth cannot go: the nine before it are as they were.
#[test]
fn several_go_all_or_none() {
    let bench = bench();
    let mut goings = Vec::new();
    for n in 0..20 {
        let address = format!("files/home/Photos/Дом/{n}/фото.jpg");
        let place = bench.put(&address, &format!("старое {n}"));
        let copy = bench.files.lend(&address, &place, &bench.at("chat"), None, true).unwrap();
        std::fs::write(&copy, format!("новое {n}")).unwrap();
        let file = bench.files.copy_at(&copy).unwrap().file;
        let parts = [(copy, "фото.jpg".to_string())];
        let coming = Coming { file: Some(&file), address: &address, parts: &parts, placed: false, over: None };
        bench.files.keep(&coming, &run("work-1")).unwrap();
        goings.push(Going { file, version: 2, place });
    }
    let press = Step::new(what::PUT, "person-1", How::Said);
    let old = |bench: &Bench| {
        (0..20).all(|n| read(&bench.at(&format!("files/home/Photos/Дом/{n}/фото.jpg"))) == format!("старое {n}"))
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let tenth = bench.at("files/home/Photos/Дом/9");
        std::fs::set_permissions(&tenth, std::fs::Permissions::from_mode(0o555)).unwrap();
        assert_eq!(bench.files.put(&goings, false, &press), Err((9, No::Closed)));
        std::fs::set_permissions(&tenth, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(old(&bench));
        assert!(goings.iter().all(|going| bench.files.waits(&bench.files.file(&going.file).unwrap(), 2)));
    }
    assert_eq!(bench.files.put(&goings, false, &press).unwrap().len(), 20);
    assert_eq!(read(&bench.at("files/home/Photos/Дом/19/фото.jpg")), "новое 19");
    let back: Vec<(String, PathBuf)> = goings.iter().map(|going| (going.file.clone(), going.place.clone())).collect();
    bench.files.put_back(&back, &press).unwrap();
    assert!(old(&bench));
}

/// Beside: a free name, a history of its own, and nothing waits any more. Another kind of file goes only so.
#[test]
fn beside_is_a_file_of_its_own() {
    let bench = bench();
    let address = "files/home/Pictures/дом.png";
    let place = bench.put(address, "png");
    let file = bench.keep(address, &Step::hand()).unwrap().file;
    let made = bench.put("files/home/Agent/План/дом.jpg", "jpg");
    let parts = [(made, "дом.jpg".to_string())];
    let coming = Coming { file: Some(&file), address, parts: &parts, placed: false, over: None };
    bench.files.keep(&coming, &run("work-1")).unwrap();
    let going = Going { file: file.clone(), version: 2, place: place.clone() };
    let press = Step::new(what::BESIDE, "person-1", How::Said);
    assert_eq!(bench.files.put(std::slice::from_ref(&going), false, &press), Err((0, No::Other)));
    let beside = bench.files.beside(std::slice::from_ref(&going), "", &press).unwrap().remove(0);
    assert_eq!((beside.file_name().unwrap().to_str(), read(&beside)), (Some("дом.jpg"), "jpg".into()));
    assert!(!bench.files.waits(&bench.files.file(&file).unwrap(), 2) && read(&place) == "png");
    let copy = bench.files.is_copy_of("files/home/Pictures/дом.jpg", &beside, &going, &press).unwrap();
    assert_eq!(bench.files.file(&copy).unwrap().made_from, Some(format!("{file}:2")));
    let once_more = bench.files.beside(&[going], "", &press).unwrap().remove(0);
    assert_eq!(once_more.file_name().unwrap().to_str(), Some("дом (2).jpg"));
}

/// The rights and the tags of the file stay on what takes its place.
#[cfg(unix)]
#[test]
fn what_takes_a_place_has_its_rights() {
    use std::os::unix::fs::PermissionsExt;
    let bench = bench();
    let (old, new) = (bench.put("a/old.txt", "old"), bench.put("b/new.txt", "new"));
    std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o640)).unwrap();
    #[cfg(target_os = "macos")]
    std::process::Command::new("xattr").args(["-w", "user.tag", "red"]).arg(&old).status().unwrap();
    clone::put_over(&new, &old).unwrap();
    assert_eq!((read(&old), std::fs::metadata(&old).unwrap().permissions().mode() & 0o777), ("new".into(), 0o640));
    #[cfg(target_os = "macos")]
    {
        let tag = std::process::Command::new("xattr").args(["-p", "user.tag"]).arg(&old).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&tag.stdout).trim(), "red");
    }
    assert_eq!(std::fs::read_dir(bench.at("a")).unwrap().count(), 1, "nothing is left beside it");
}

/// A version's hash is that of its bytes, counted aside; written anew it is counted anew, and it outlives the bytes.
#[test]
fn a_version_has_the_hash_of_its_bytes() {
    let bench = bench();
    let hash = |file: &str, version: u32| {
        bench.files.count_hashes();
        bench.files.version(file, version).unwrap().hash.unwrap()
    };
    let address = format!("{TASK}/план.md");
    bench.put(&address, "abc");
    let file = bench.keep(&address, &run("work-1")).unwrap().file;
    // As `shasum -a 256` says it.
    assert_eq!(hash(&file, 1), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    bench.put(&address, "abd");
    let coming = Coming { file: None, address: &address, parts: &bench.parts(&address), placed: true, over: Some(1) };
    assert!(bench.files.keep(&coming, &run("work-1")).unwrap().new);
    let second = hash(&file, 1);
    assert_eq!(second, "a52d159f262b2c6ddb724a61840befc36eb30c88877a4030b65cbe86298449c9");

    // A page: another picture is another hash, and what a system left in the folder is no part of it.
    let page = |cover: &str| {
        let (first, picture) = (bench.put("a/index.html", "<p>"), bench.put("a/b.png", cover));
        let parts = [(first, "index.html".to_string()), (picture, "b.png".to_string())];
        let coming = Coming { file: None, address: "a/index.html", parts: &parts, placed: true, over: None };
        bench.files.keep(&coming, &Step::hand()).unwrap()
    };
    let (one, two) = (page("1"), page("2"));
    assert!(one.file == two.file && hash(&one.file, 1) != hash(&one.file, 2));
    std::fs::write(bench.files.folder(&one.file, 1).unwrap().join(".DS_Store"), "x").unwrap();
    assert!(!bench.files.is_spoilt(&one.file, 1) && bench.files.open(&one.file, 1).unwrap().len() == 2);

    // Kept before there were hashes: the night's pass finds it.
    bench.files.write("UPDATE file_history_versions SET hash = NULL", &[]);
    bench.files.clean(&|_| true);
    assert_eq!(hash(&file, 1), second);
}

/// Bytes spoilt on the disk go nowhere: not into the folder, not beside, not back. The folder is as it was.
#[test]
fn what_is_spoilt_never_takes_a_place() {
    let bench = bench();
    let address = "files/home/Documents/Договор.docx";
    let place = bench.put(address, "50 000");
    let file = bench.keep(address, &Step::hand()).unwrap().file;
    let parts = [(bench.put("chat/Договор.docx", "55 000"), "Договор.docx".to_string())];
    let coming = Coming { file: Some(&file), address, parts: &parts, placed: false, over: None };
    bench.files.keep(&coming, &run("work-1")).unwrap();
    bench.files.count_hashes();
    let spoil = |version: u32, text: &str| {
        std::fs::write(&bench.files.open(&file, version).unwrap()[0].0, text).unwrap();
    };

    let going = [Going { file: file.clone(), version: 2, place: place.clone() }];
    let press = Step::new(what::PUT, "person-1", How::Said);
    spoil(2, "55 0x0");
    assert_eq!(bench.files.put(&going, false, &press), Err((0, No::Spoilt)));
    assert_eq!(bench.files.beside(&going, "", &press), Err((0, No::Spoilt)));
    assert_eq!((read(&place), std::fs::read_dir(place.parent().unwrap()).unwrap().count()), ("50 000".into(), 1));

    spoil(2, "55 000");
    assert_eq!(bench.files.put(&going, false, &press), Ok(vec![2]));
    spoil(1, "50 0x0");
    assert_eq!(bench.files.put_back(&[(file.clone(), place.clone())], &press), Err((0, No::Spoilt)));
    assert_eq!(read(&place), "55 000");
}

/// A page is all its files, before a change and after it.
#[test]
fn a_page_is_all_its_files() {
    let bench = bench();
    let page = format!("{TASK}/сайт/index.html");
    let (style, cover) = (format!("{TASK}/сайт/css/a.css"), format!("{TASK}/сайт/b.png"));
    bench.put(&page, "<p>1");
    bench.put(&style, "red");
    bench.before("work-1");
    bench.put(&style, "blue");
    bench.put(&cover, "png");
    let parts = [
        (bench.at(&page), "index.html".to_string()),
        (bench.at(&style), "css/a.css".to_string()),
        (bench.at(&cover), "b.png".to_string()),
    ];
    let coming = Coming { file: None, address: &page, parts: &parts, placed: true, over: None };
    let kept = bench.files.keep(&coming, &run("work-1")).unwrap();
    let inside: HashSet<String> = [style, cover].into();
    assert_eq!(bench.files.after("work-1", &run("work-1"), &inside), Some(2));
    let names = |version: u32| {
        let parts = bench.files.open(&kept.file, version).unwrap();
        parts.iter().map(|(place, name)| format!("{name}={}", read(place))).collect::<Vec<_>>()
    };
    assert_eq!(names(1), ["index.html=<p>1", "css/a.css=red"]);
    assert_eq!(names(2), ["index.html=<p>1", "b.png=png", "css/a.css=blue"]);
    assert_eq!(bench.count("file_history_files"), 1, "a page's parts are the page's");
}

/// With no folder of its own nothing is kept, and nobody is told otherwise.
#[test]
fn a_station_keeps_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let files = History::new(Arc::new(Db::memory()), None);
    let place = dir.path().join("a.md");
    std::fs::write(&place, "a").unwrap();
    let parts = [(place, "a.md".to_string())];
    let coming = Coming { file: None, address: "files/home/Agent/a.md", parts: &parts, placed: true, over: None };
    assert_eq!(files.keep(&coming, &Step::hand()), None);
    files.before("work-1", TASK, dir.path(), &[]);
    assert!(files.set_aside().is_empty() && !files.keeps() && files.clean(&|_| false) == 0);
}

#[test]
fn what_changed_is_said_in_a_few_words() {
    let was = "Договор аренды\nСрок до 01.03.2027\nПлата 50 000 ₽ в месяц, не позже 5 числа\nКонец";
    let now = "Договор аренды\nСрок до 01.06.2027\nПлата 55 000 ₽ в месяц, не позже 5 числа\nЗалог 10 000 ₽\nКонец";
    let (rows, all) = diff::rows(was, now, 3);
    let rows: Vec<(&str, &str)> = rows.iter().map(|row| (row.was.as_str(), row.now.as_str())).collect();
    assert_eq!(all, 3);
    assert_eq!(rows[0], ("Срок до 01.03.2027", "Срок до 01.06.2027"));
    assert_eq!(rows[1], ("Плата 50 000 ₽ …", "Плата 55 000 ₽ …"));
    assert_eq!(rows[2], ("", "Залог 10 000 ₽"));
    assert_eq!(diff::rows(was, was, 3).1, 0);
}

use std::time::Duration;
