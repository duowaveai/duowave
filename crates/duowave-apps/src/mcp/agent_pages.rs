//! Pages of an agent with no computer (docs/plans/task-threads.md, section 18): the simple agent writes a page's HTML
//! in a call, and DuoWave keeps the file, since the agent has nowhere to put one.
//!
//! - `page_save` makes a page, or changes one: whole, or by replacing pieces of it (`edits`), so a small change is not
//!   the whole page written anew. `page_open` gives a page's source to change.
//! - **Where it lies:** where a card's file does (agent_media.rs, `file_place`): a project's `output`, else the run's
//!   own folder. A page that is there is changed in its place.
//! - **It is a file its task made** (`made::FILE`), so it is a result with versions, shown under the answer, as a page
//!   of an agent with a computer. What a person changed in it by hand is kept as a version first.
//! - **Which pages an agent may read and change here:** those of its task, the one the person's words point at, and
//!   those of the same chat or project. Never another's by its id alone.
//! - **Offered** to an agent inside the hub alone (`Harness::Hub`): one with a computer writes files of its own.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use super::home_line::HomeLine;
use crate::core::identity::Principal;
use crate::talk::results::{pointed_at, Kept, Results, PAGE, TITLE_CHARS};
use crate::talk::works::{made, Made, Work};
use crate::utils::time::now_ms;

pub const SAVE: &str = "page_save";
pub const OPEN: &str = "page_open";
/// A page at most, in bytes, to write and to open whole: more than a model writes in one answer.
pub const PAGE_MAX: usize = 128 * 1024;
/// The addresses that will not load, named in an answer at most.
const NAMED: usize = 5;

/// What the simple agent's task says of files, after the rule of the kinds of answers (agent_link.rs).
pub const PAGES_ALONE: &str = "You have no computer, and of files you can make only a page: page_save writes it and \
DuoWave shows it by itself, so no show_card for a page. To change a page, page_open gives its source and page_save with \
`edits` changes it. You cannot make a table file, a PDF or a file of another kind. Asked for one by name: say so in your \
answer, and give what you can, a page with the table or the text.";

pub fn is_pages(tool: &str) -> bool {
    matches!(tool, SAVE | OPEN)
}

pub fn tools() -> [Value; 2] {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let which = "The page: its address (files/…) or its ref (results:r-…).";
    [
        json!({ "name": SAVE,
            "description": "Make a page (HTML) for the person, or change one: DuoWave keeps the file and shows it under \
your answer, each change as the next version. For an answer that is to be read and is long; read the skill duowave-pages \
first. The page opens in a closed frame with no network: styles, scripts and drawings (inline SVG) are in the HTML \
itself, and a picture by its https:// address shows nothing. Links out work.",
            "inputSchema": { "type": "object", "required": ["task"], "properties": {
                "task": text("The task: DuoWave's id from the task line (dw-…)."),
                "title": text("The page's title, a few words in the person's language; needed for a new page."),
                "html": text("The whole page, from <!doctype html> to </html>."),
                "edits": { "type": "array", "description": "In place of html, to change a page: pieces of its source \
replaced, in order.",
                    "items": { "type": "object", "required": ["old", "new"], "properties": {
                        "old": text("The piece as it stands in the source, found there once."),
                        "new": text("What stands in its place; empty removes it.") } } },
                "page": text(&format!("{which} Which page to change. None: with html a new page, with edits the task's \
last one.")) } } }),
        json!({ "name": OPEN,
            "description": "The source (HTML) of a page made before, to change it with page_save.",
            "inputSchema": { "type": "object", "required": ["task"], "properties": {
                "task": text("The task: DuoWave's id from the task line (dw-…)."),
                "page": text(&format!("{which} None: the one the person's words point at, else the task's last one.")) } } }),
    ]
}

impl HomeLine {
    /// `page_save` and `page_open`.
    pub(super) async fn pages_call(
        &self,
        principal: &Principal,
        tool: &str,
        args: &Map<String, Value>,
    ) -> Result<String, String> {
        let task = field(args, "task").ok_or_else(|| crate::tr!(works::field_field_is, field = "task"))?;
        let talk = self.talk().ok_or_else(|| crate::tr!(own_agent::duowave_is_not))?;
        let work = talk
            .system_work(&format!("agent-{}/{task}", principal.id))
            .ok_or_else(|| crate::tr!(own_agent::there_is_no_such, task = task))?;
        let results = talk.results().cloned().ok_or("results are not ready yet")?;
        let named = field(args, "page");
        if tool == OPEN {
            return source(&results, &the_page(&results, &work, named)?);
        }
        let title = field(args, "title").map(|title| title.chars().take(TITLE_CHARS).collect::<String>());
        // A turn's calls run at once: two changes of one page go one after the other, or the first would be lost.
        static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _one = ONE.lock().await;
        let edits = args.get("edits").and_then(Value::as_array).filter(|edits| !edits.is_empty());
        let html = args.get("html").and_then(Value::as_str).filter(|html| !html.trim().is_empty());
        let (known, html) = match (html, edits) {
            (Some(_), Some(_)) => return Err("give html or edits, not both".into()),
            (None, None) => return Err("html is needed for a page, or edits to change one".into()),
            (None, Some(edits)) => {
                let known = the_page(&results, &work, named)?;
                let html = edited(&source(&results, &known)?, edits)?;
                (Some(known), html)
            }
            (Some(html), None) => {
                let known = match (named, &title) {
                    (Some(_), _) => Some(the_page(&results, &work, named)?),
                    // The same page written again by its title is that page, not one more beside it.
                    (None, Some(title)) => of_task(&results, &work).into_iter().find(|kept| same(&kept.title, title)),
                    (None, None) => None,
                };
                (known, html.to_string())
            }
        };
        whole(&html)?;
        let title = title
            .or_else(|| known.as_ref().map(|known| known.title.clone()))
            .ok_or_else(|| crate::tr!(works::field_field_is, field = "title"))?;
        let media = self.media().ok_or("no way to keep files here")?;
        let address = match &known {
            Some(known) if results.in_place(known) => {
                results.settled(&known.id);
                media.page_again(&known.of.id, &html).await?;
                known.of.id.clone()
            }
            // Its place is gone with its run, and our copy is left: the same name in this run's place is its next
            // version. The files beside it would stay behind.
            Some(known) if files_of(&results, known) > 1 => {
                return Err("the files of this page are no longer in their place: make a new page".into())
            }
            Some(known) => media.page(&work.id, stem(&known.of.id), &html).await?.address,
            None => media.page(&work.id, &title, &html).await?.address,
        };
        talk.made(&work.id, Made { kind: made::FILE.into(), id: address.clone(), title: title.clone(), at: now_ms() });
        let mut said =
            format!("saved «{title}» ({address}): the person sees it under your answer, no show_card for it");
        let lost = not_loaded(&html);
        if !lost.is_empty() {
            said.push_str(&format!(
                ". These will not load, the page has no network: {}. Put them into the page itself or leave them out",
                lost.join(", ")
            ));
        }
        Ok(said)
    }
}

fn field<'a>(args: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

fn same(one: &str, two: &str) -> bool {
    one.trim().to_lowercase() == two.trim().to_lowercase()
}

/// A file's name in its address, without its extension.
fn stem(address: &str) -> &str {
    let name = crate::talk::results::name_in(address);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The pages of the work's task, the newest first.
fn of_task(results: &Results, work: &Work) -> Vec<Kept> {
    let mut pages = results.of_task(&work.task);
    pages.retain(|kept| kept.kind == PAGE);
    pages
}

fn files_of(results: &Results, known: &Kept) -> usize {
    let version = results.version(&known.id, known.version);
    version.and_then(|version| results.files_of(known, &version)).map_or(0, |files| files.len())
}

/// The page a call means: the one it names, when the work may touch it; else the one the person's words point at, else
/// the task's last one.
fn the_page(results: &Results, work: &Work, named: Option<&str>) -> Result<Kept, String> {
    let pointed = pointed_at(work).and_then(|about| results.get(&about.result));
    let pointed = pointed.filter(|kept| kept.kind == PAGE && kept.removed_at.is_none());
    let mut own = of_task(results, work);
    let Some(named) = named else {
        return pointed
            .or_else(|| (!own.is_empty()).then(|| own.remove(0)))
            .ok_or_else(|| "this task has no page yet: give html and title for a new one".into());
    };
    let id = named.strip_prefix("results:").unwrap_or(named);
    let is = |kept: &Kept| kept.id == id || kept.of.id == id;
    if let Some(kept) = pointed.into_iter().chain(own).find(|kept| is(kept)) {
        return Ok(kept);
    }
    // Of the same chat or project, whichever task made it.
    let here = |kept: &Kept| kept.thread.is_some() && kept.thread == work.origin.thread;
    results
        .get(id)
        .or_else(|| results.of_file(id))
        .filter(|kept| kept.kind == PAGE && kept.removed_at.is_none() && here(kept))
        .ok_or_else(|| format!("there is no page «{named}» in this task, its chat or its project"))
}

/// A page's source as it is now.
fn source(results: &Results, known: &Kept) -> Result<String, String> {
    let known = results.settled(&known.id).unwrap_or_else(|| known.clone());
    let version = results.version(&known.id, known.version);
    let file = version.and_then(|version| results.file_of(&known, &version)).ok_or("the page's file is gone")?;
    let size = std::fs::metadata(&file).map_err(|error| error.to_string())?.len();
    if size > PAGE_MAX as u64 {
        return Err(format!("the page is too big to change here: {} KB of {} KB", size / 1024, PAGE_MAX / 1024));
    }
    std::fs::read_to_string(&file).map_err(|error| error.to_string())
}

/// The source with its pieces replaced, each found once.
fn edited(source: &str, edits: &[Value]) -> Result<String, String> {
    let mut html = source.to_string();
    for (at, edit) in edits.iter().enumerate() {
        let piece = |key: &str| edit.get(key).and_then(Value::as_str);
        let (Some(old), Some(new)) = (piece("old").filter(|old| !old.is_empty()), piece("new")) else {
            return Err(format!("edits[{at}]: old and new are needed"));
        };
        match html.matches(old).count() {
            1 => html = html.replacen(old, new, 1),
            0 => {
                return Err(format!("edits[{at}]: old is not in the page; page_open gives its source. Nothing changed"))
            }
            many => {
                return Err(format!("edits[{at}]: old is there {many} times, give more around it. Nothing changed"))
            }
        }
    }
    Ok(html)
}

/// Whether a text is a whole page: a model's answer cut by its limit has no end.
fn whole(html: &str) -> Result<(), String> {
    if html.len() > PAGE_MAX {
        return Err(format!("the page is over {} KB: make it shorter", PAGE_MAX / 1024));
    }
    let lower = html.trim().to_ascii_lowercase();
    if !(lower.starts_with("<!doctype html") || lower.starts_with("<html")) {
        return Err("html is a whole page, from <!doctype html>".into());
    }
    if !lower.ends_with("</html>") {
        return Err("the page has no end (</html>): it was cut. Write it shorter, whole".into());
    }
    if html.contains('\0') {
        return Err("html has a zero byte".into());
    }
    Ok(())
}

/// What the page asks of the network, which it has not: pictures, scripts, styles, fonts by an address.
fn not_loaded(html: &str) -> Vec<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        let asked = r#"(?i)(?:\bsrc\s*=\s*["']?|<link\b[^>]*\bhref\s*=\s*["']?|url\(\s*["']?|@import\s+["'])((?:https?:)?//[^"'\s)>]+)"#;
        Regex::new(asked).expect("a fixed expression")
    });
    let mut found: Vec<String> = Vec::new();
    for address in ASKED.captures_iter(html).map(|asked| asked[1].to_string()) {
        if !found.contains(&address) && found.len() < NAMED {
            found.push(address);
        }
    }
    found
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::Arc;

    use super::super::agent_media::AgentMedia;
    use super::super::home_line::Harness;
    use super::*;
    use crate::bus::providers::files::{Files, Places};
    use crate::bus::BusFolders;
    use crate::core::events::EventBus;
    use crate::core::identity::PrincipalKind;
    use crate::files::History;
    use crate::storage::Db;
    use crate::talk::systems::{SystemExecutor, Systems};
    use crate::talk::{threads, TalkLayer};

    const LISBON: &str = "<!doctype html><html><title>Л</title><body><h1>Лиссабон</h1><p>День 1</p></body></html>";

    pub struct Bench {
        pub dir: tempfile::TempDir,
        db: Arc<Db>,
        pub layer: Arc<TalkLayer>,
        pub line: Arc<HomeLine>,
        pub agent: Principal,
        pub files: Arc<Files>,
    }

    fn args(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    /// The home line with the results over folders of a test's own; its agent is inside the hub.
    pub fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), false)
            .with_home(Some(dir.path().join("DuoWave")));
        let (bus, _) = crate::bus::tests::bus();
        let files = Arc::new(Files::new(places.clone(), Arc::new(|_| 64)));
        bus.set_files(files.clone());
        let db = Arc::new(Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), EventBus::new());
        let results = Results::new(db.clone(), EventBus::new(), History::new(db.clone(), Some(dir.path().into())));
        results.set_files(crate::client::attach::HomeTalkFiles::new(bus, Arc::new(|| false)));
        layer.set_results(results);
        let systems = Systems::new();
        SystemExecutor::new(&layer, &systems, false);
        let line = HomeLine::new(
            systems,
            Arc::new(|_, _| Box::pin(async { true })),
            Arc::new(|_| Box::pin(async { Ok(()) })),
            Arc::new(|| false),
        );
        line.set_talk(&layer);
        let media = AgentMedia::new(places, Vec::new);
        // As `TalkLayer::output_of` finds it by the chat, which is not here.
        let (talk, base) = (layer.clone(), db.clone());
        media.set_outputs(Box::new(move |work| {
            let thread = talk.works.get(work)?.origin.thread?;
            threads::thread(&base, &thread).ok()??.folder_name()
        }));
        line.set_media(media);
        let agent = Principal {
            kind: PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Простой агент".into(),
            role: None,
            grants: vec!["agent.*".into()],
            denies: Vec::new(),
        };
        Bench { dir, db, layer, line, agent, files }
    }

    impl Bench {
        /// A task of the agent's, begun; its agent is inside the hub.
        pub async fn task(&self, task: &str, thread: Option<&str>) -> Work {
            self.call("desk_card", json!({ "task": task, "title": task })).await.unwrap();
            self.line.line_for(&self.agent.id, "Простой агент").set_harness(Harness::Hub);
            for _ in 0..300 {
                if let Some(work) = self.layer.system_work(&format!("agent-{}/{task}", self.agent.id)) {
                    let thread = thread.map(str::to_string);
                    return self.layer.works.update(&work.id, |work| work.origin.thread = thread).unwrap();
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            panic!("the task never began");
        }

        pub async fn call(&self, tool: &str, input: Value) -> Result<String, String> {
            self.line.call(&self.agent, tool, &args(input)).await
        }

        fn pages(&self, work: &Work) -> Vec<Kept> {
            of_task(self.layer.results().unwrap(), work)
        }

        fn read(&self, kept: &Kept, version: u32) -> String {
            let results = self.layer.results().unwrap();
            let version = results.version(&kept.id, version).unwrap();
            std::fs::read_to_string(results.file_of(kept, &version).unwrap()).unwrap()
        }
    }

    /// The simple agent makes a page, changes it by a piece in a later run, and the person has both versions.
    #[tokio::test]
    async fn a_page_is_kept_shown_and_changed_by_its_pieces() {
        let bench = bench();
        let work = bench.task("t-1", None).await;
        let said =
            bench.call(SAVE, json!({ "task": "t-1", "title": "Лиссабон: 4 дня?", "html": LISBON })).await.unwrap();
        assert!(said.starts_with("saved «Лиссабон: 4 дня?» (files/work/"), "{said}");
        let kept = bench.pages(&work).remove(0);
        assert_eq!((kept.title.as_str(), kept.version), ("Лиссабон: 4 дня?", 1));
        assert!(kept.of.id.ends_with("/Лиссабон 4 дня.html"), "a name every disk takes: {}", kept.of.id);

        // Written again in the same run under its title: the same page, the same version.
        let two = LISBON.replace("День 1", "День 1. Алфама");
        bench.call(SAVE, json!({ "task": "t-1", "title": "лиссабон: 4 дня?", "html": two })).await.unwrap();
        let pages = bench.pages(&work);
        assert_eq!((pages.len(), pages[0].version), (1, 1));
        assert_eq!(bench.read(&pages[0], 1), two);

        // A later run of the task names no page: its last one.
        let next = bench.task("t-2", None).await;
        let next = bench.layer.works.update(&next.id, |next| next.task = work.task.clone()).unwrap();
        assert_eq!(bench.call(OPEN, json!({ "task": "t-2" })).await.unwrap(), two);
        let edit = json!({ "old": "Алфама", "new": "Алфама и Белен" });
        bench.call(SAVE, json!({ "task": "t-2", "edits": [edit] })).await.unwrap();
        let pages = bench.pages(&next);
        assert_eq!((pages.len(), pages[0].version, pages[0].title.as_str()), (1, 2, "лиссабон: 4 дня?"));
        assert_eq!(bench.read(&pages[0], 1), two, "the version before is kept");
        assert!(bench.read(&pages[0], 2).contains("Алфама и Белен"));
    }

    /// Two changes of one page in one turn, which run at once: both are there.
    #[tokio::test]
    async fn two_changes_at_once_are_both_kept() {
        let bench = bench();
        let work = bench.task("t-1", None).await;
        bench.call(SAVE, json!({ "task": "t-1", "title": "План", "html": LISBON })).await.unwrap();
        let change = |old: &str, new: &str| json!({ "task": "t-1", "edits": [{ "old": old, "new": new }] });
        let (one, two) = tokio::join!(
            bench.call(SAVE, change("День 1", "День 1 и 2")),
            bench.call(SAVE, change("Лиссабон", "Порту"))
        );
        one.unwrap();
        two.unwrap();
        let kept = bench.pages(&work).remove(0);
        let read = bench.read(&kept, kept.version);
        assert!(read.contains("День 1 и 2") && read.contains("Порту"), "{read}");
    }

    /// What the person changed by hand is a version of its own, and a piece that is not there once changes nothing.
    #[tokio::test]
    async fn a_page_changed_by_hand_is_kept_and_a_wrong_piece_changes_nothing() {
        let bench = bench();
        let work = bench.task("t-1", None).await;
        bench.call(SAVE, json!({ "task": "t-1", "title": "План", "html": LISBON })).await.unwrap();
        let kept = bench.pages(&work).remove(0);
        let file = bench.dir.path().join("data").join(&kept.of.id);
        let by_hand = LISBON.replace("День 1", "Мой день");
        std::fs::write(&file, &by_hand).unwrap();
        for (old, why) in [("День 9", "not in the page"), ("<", "times"), ("", "old and new")] {
            let edits = json!([{ "old": "Мой день", "new": "x" }, { "old": old, "new": "y" }]);
            let refused = bench.call(SAVE, json!({ "task": "t-1", "edits": edits })).await.unwrap_err();
            assert!(refused.contains("edits[1]") && refused.contains(why), "{refused}");
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), by_hand);
        let edits = json!([{ "old": "Мой день", "new": "Наш день" }]);
        bench.call(SAVE, json!({ "task": "t-1", "page": kept.of.id, "edits": edits })).await.unwrap();
        let versions = bench.pages(&work).remove(0).version;
        assert_eq!(bench.read(&kept, versions - 1), by_hand, "the person's own change is not lost");
        assert!(bench.read(&kept, versions).contains("Наш день"));
    }

    /// A page lies in its project's `output`, another task of the project may change it, and one of elsewhere may not.
    #[tokio::test]
    async fn a_projects_page_is_changed_by_its_tasks_alone() {
        let bench = bench();
        let project = threads::create_project(&bench.db, "u-1", "Поездка", Some("Projects/trip_a1"), 1).unwrap();
        let first = bench.task("t-1", Some(&project.id)).await;
        bench.call(SAVE, json!({ "task": "t-1", "title": "План", "html": LISBON })).await.unwrap();
        let kept = bench.pages(&first).remove(0);
        assert_eq!(kept.of.id, "files/project/trip_a1/output/План.html");
        assert!(bench.dir.path().join("DuoWave/Projects/trip_a1/output/План.html").is_file());

        bench.task("t-2", Some(&project.id)).await;
        let edits = json!([{ "old": "День 1", "new": "День 2" }]);
        let named = format!("results:{}", kept.id);
        bench.call(SAVE, json!({ "task": "t-2", "page": named, "edits": edits })).await.unwrap();
        assert_eq!(bench.layer.results().unwrap().get(&kept.id).unwrap().version, 2);
        // A page of the same title of another task is another page.
        bench.call(SAVE, json!({ "task": "t-2", "title": "План", "html": LISBON })).await.unwrap();

        bench.task("t-3", None).await;
        for page in [named, kept.of.id.clone(), "files/home/Documents/x.html".into()] {
            let refused = bench.call(OPEN, json!({ "task": "t-3", "page": page })).await.unwrap_err();
            assert!(refused.contains("there is no page"), "{refused}");
        }
    }

    /// A page cut by the model's limit, too big or no page at all is refused; what the network would give is named.
    #[tokio::test]
    async fn a_page_is_whole_and_says_what_will_not_load() {
        let bench = bench();
        let work = bench.task("t-1", None).await;
        let long = format!("<!doctype html>{}</html>", "я".repeat(PAGE_MAX));
        for (html, why) in [("<!doctype html><h1>Ли", "it was cut"), ("Лиссабон", "whole page"), (&long, "over")]
        {
            let refused = bench.call(SAVE, json!({ "task": "t-1", "title": "План", "html": html })).await.unwrap_err();
            assert!(refused.contains(why), "{refused}");
        }
        assert!(bench.pages(&work).is_empty());
        let html = r#"<!doctype html><html><link rel="stylesheet" href="https://a.example/s.css"><style>
            body { background: url(//b.example/b.png) }</style><img src="https://c.example/c.jpg">
            <img src="data:image/png;base64,AA=="><a href="https://d.example/">site</a></html>"#;
        let said = bench.call(SAVE, json!({ "task": "t-1", "title": "План", "html": html })).await.unwrap();
        for address in ["https://a.example/s.css", "//b.example/b.png", "https://c.example/c.jpg"] {
            assert!(said.contains(address), "{address}: {said}");
        }
        assert!(!said.contains("d.example") && !said.contains("data:"), "a link out works: {said}");
    }

    /// An agent with a computer writes its files itself: it is not offered these, and a call of them is refused.
    #[tokio::test]
    async fn only_an_agent_inside_the_hub_has_them() {
        let bench = bench();
        bench.task("t-1", None).await;
        let offered = || {
            let tools = bench.line.tools(&bench.agent);
            tools.iter().filter(|tool| is_pages(tool["name"].as_str().unwrap_or_default())).count()
        };
        assert_eq!(offered(), 2);
        bench.line.line_for(&bench.agent.id, "").set_harness(Harness::Unknown);
        assert_eq!(offered(), 0);
        let input = json!({ "task": "t-1", "title": "План", "html": LISBON });
        assert!(bench.call(SAVE, input).await.unwrap_err().contains(SAVE));
    }
}
