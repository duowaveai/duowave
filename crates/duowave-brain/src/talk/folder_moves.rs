//! The projects' folders of before `folder_names`: `Projects/<title>`. Two projects of one title, or of titles alike
//! but for what a folder cannot bear, had one folder, and a new project took over the folder a deleted one had left. At
//! its start the hub names each anew, on the disk and in the base together, before anyone reads either.
//!
//! What is worked with goes along: the project itself, its results, its works, the lines of its chat, the household's
//! word on the folder. What only tells what was stays as it was: the journals, the course of events.
use rusqlite::{params, Transaction};
use serde_json::json;

use crate::course::{self, kinds, Event, How};
use crate::storage::db::Db;

use super::chat::{ProjectFolders, PROJECTS};
use super::threads::{self, Thread};
use super::{folder_names, search_sources, works};

/// Where the base holds a project's address or path that is still used.
pub(super) const HELD: &[(&str, &[&str])] = &[
    ("works", &["brief", "notes", "result", "question", "card", "origin", "asked", "made", "lines", "plan"]),
    ("talk_messages", &["text", "card", "about"]),
    ("talk_results", &["ref"]),
    ("file_history_files", &["address"]),
    ("folders", &["address"]),
    ("agent_timers", &["task", "data"]),
    ("desk_pinned_cards", &["card", "origin"]),
];

/// Names the projects' folders anew; how many. One stays as it is, and is asked about again at the next start:
/// - two projects have it: whose a file there is, nobody can say;
/// - an app's rights or a setting name it (`named`, and the settings' own words);
/// - it is not there, or the disk refuses.
pub fn name_anew(db: &Db, folders: &dyn ProjectFolders, named: &dyn Fn(&str) -> bool) -> usize {
    let projects = match threads::all_projects(db) {
        Ok(projects) => projects,
        Err(error) => {
            tracing::warn!(target: "chat", "the projects' folders are not named anew: {error}");
            return 0;
        }
    };
    let there = folders.names();
    let mut done = 0;
    for project in &projects {
        let Some(old) = project.folder_name() else { continue };
        if folder_names::is_of_project(&old, &project.id) {
            continue;
        }
        let shared = projects.iter().filter(|other| other.folder == project.folder).count() > 1;
        if shared || named(&old) || in_settings(db, &old) {
            tracing::info!(target: "chat", "the folder of project {} keeps its name: others name it too", project.id);
            continue;
        }
        let was_there = there.contains(&old);
        let new = if was_there {
            let names = folder_names::of_project(&project.title, &project.id);
            names.into_iter().find(|name| match folders.rename(&old, name) {
                Ok(()) => true,
                Err(error) => {
                    tracing::warn!(target: "chat", "the folder of project {} is not renamed: {error}", project.id);
                    false
                }
            })
        } else {
            // A start cut short between the disk and the base: the folder has its new name already.
            there.iter().find(|name| folder_names::is_of_project(name, &project.id)).cloned()
        };
        let Some(new) = new else { continue };
        if let Err(error) = moved_in_base(db, project, &old, &new, &there) {
            tracing::warn!(target: "chat", "the folder of project {} is not renamed in the base: {error}", project.id);
            if was_there {
                let _ = folders.rename(&new, &old);
            }
            continue;
        }
        tracing::info!(target: "chat", "the folder of project {} is {PROJECTS}/{new} now", project.id);
        db.course().write(Event::new(course::new_course(), kinds::PROJECT_CHANGE, course::DUOWAVE, How::Seen).data(
            json!({
                "thread": project.id,
                "field": "folder",
                "from": old,
                "to": new,
            }),
        ));
        done += 1;
    }
    done
}

/// Whether a setting names the folder: a working folder of a program inside it, what an app keeps of it.
fn in_settings(db: &Db, folder: &str) -> bool {
    let found = db.with(|c| {
        c.query_row(
            "SELECT EXISTS (
                 SELECT 1 FROM (
                     SELECT value FROM settings
                     UNION ALL SELECT value FROM user_settings
                     UNION ALL SELECT value FROM app_settings
                     UNION ALL SELECT value FROM plugin_kv
                 )
                 WHERE instr(value, 'Projects/' || ?1) > 0 OR instr(value, 'files/project/' || ?1) > 0
             )",
            [folder],
            |row| row.get::<_, bool>(0),
        )
    });
    // Not known is not free to rename.
    found.unwrap_or(true)
}

/// The base at one: the project's folder, and every address and path of it that is still used.
fn moved_in_base(db: &Db, project: &Thread, old: &str, new: &str, there: &[String]) -> rusqlite::Result<()> {
    // «План (2)» begins with «План»: a path into it is none of the other's.
    let longer: Vec<&str> =
        there.iter().map(String::as_str).filter(|name| name.len() > old.len() && name.starts_with(old)).collect();
    let mut works = Vec::new();
    db.transaction(|t| {
        t.execute(
            "UPDATE talk_threads SET folder = ?2 WHERE id = ?1",
            params![project.id, format!("{PROJECTS}/{new}")],
        )?;
        for (table, columns) in HELD {
            for column in *columns {
                let changed = moved_in_column(t, table, column, |text| moved(text, old, new, &longer), old)?;
                match *table {
                    "works" => works.extend(changed),
                    "talk_messages" => changed.into_iter().for_each(|line| search_sources::index_line(t, line)),
                    _ => {}
                }
            }
        }
        Ok(())
    })?;
    works.sort_unstable();
    works.dedup();
    works::index_again(db, &works);
    Ok(())
}

/// The rows of a column that `change` changed, of those that have `old` in them. What must be one of its kind stays as
/// it is where the new name has it already: the household's word on a folder.
pub(super) fn moved_in_column(
    t: &Transaction,
    table: &str,
    column: &str,
    change: impl Fn(&str) -> Option<String>,
    old: &str,
) -> rusqlite::Result<Vec<i64>> {
    let mut statement = t.prepare(&format!("SELECT rowid, {column} FROM {table} WHERE instr({column}, ?1) > 0"))?;
    let rows = statement
        .query_map([old], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut changed = Vec::new();
    for (row, text) in rows {
        if let Some(text) = change(&text) {
            t.execute(&format!("UPDATE OR IGNORE {table} SET {column} = ?2 WHERE rowid = ?1"), params![row, text])?;
            changed.push(row);
        }
    }
    Ok(changed)
}

/// A text with the folder's addresses and paths under its new name; none when it has none. Only what is surely this
/// folder: the bus's address, a path in the home folder, a path from its top. `~/Projects/<name>` is the person's own.
fn moved(text: &str, old: &str, new: &str, longer: &[&str]) -> Option<String> {
    const ADDRESS: &str = "files/project/";
    const PATH: &str = "Projects/";
    let ends = |rest: &str| rest.chars().next().is_none_or(|next| "/\\\"'`»”)]}<>,;\n".contains(next));
    let mut out = String::with_capacity(text.len());
    let (mut from, mut found) = (0, false);
    while let Some((at, head)) =
        [ADDRESS, PATH].iter().filter_map(|head| text[from..].find(head).map(|at| (from + at, *head))).min()
    {
        let name = at + head.len();
        out.push_str(&text[from..name]);
        from = name;
        let another = longer.iter().any(|other| text[name..].strip_prefix(other).is_some_and(ends));
        let here = text[name..].strip_prefix(old).is_some_and(ends);
        if here && !another && (head == ADDRESS || of_home(&text[..at])) {
            out.push_str(new);
            from = name + old.len();
            found = true;
        }
    }
    out.push_str(&text[from..]);
    found.then_some(out)
}

/// Whether a path that follows these words is one from the home folder's top.
pub(super) fn of_home(before: &str) -> bool {
    before.ends_with("DuoWave/")
        || before.ends_with("files/home/")
        || !before.ends_with(|last: char| last == '/' || last == '\\' || last.is_alphanumeric())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::talk::threads::create_project;

    /// The folders by name.
    #[derive(Default)]
    struct Disk(Mutex<Vec<String>>);

    impl Disk {
        fn with(names: &[&str]) -> Disk {
            Disk(Mutex::new(names.iter().map(|name| name.to_string()).collect()))
        }
    }

    impl ProjectFolders for Disk {
        fn make(&self, _: &[String]) -> Result<String, String> {
            Err("not asked for".into())
        }

        fn names(&self) -> Vec<String> {
            let mut names = self.0.lock().unwrap().clone();
            names.sort();
            names
        }

        fn rename(&self, from: &str, to: &str) -> Result<(), String> {
            let mut names = self.0.lock().unwrap();
            if names.iter().any(|name| name == to) {
                return Err("taken".into());
            }
            let at = names.iter().position(|name| name == from).ok_or("not there")?;
            names[at] = to.to_string();
            Ok(())
        }
    }

    fn folder_of(db: &Db, id: &str) -> String {
        threads::thread(db, id).unwrap().unwrap().folder_name().unwrap()
    }

    fn text_of(db: &Db, question: &str) -> String {
        db.with(|c| c.query_row(question, [], |row| row.get(0))).unwrap()
    }

    #[test]
    fn a_path_is_moved_only_where_it_is_this_folders() {
        let to = |text: &str| moved(text, "План", "plan_a1b2c3", &["План (2)", "План, черновик"]);
        for (before, after) in [
            ("files/project/План/a.md", "files/project/plan_a1b2c3/a.md"),
            (r#"{"id":"files/project/План"}"#, r#"{"id":"files/project/plan_a1b2c3"}"#),
            ("Projects/План/a.md", "Projects/plan_a1b2c3/a.md"),
            (
                "в ~/DuoWave/Projects/План/a и «Projects/План»",
                "в ~/DuoWave/Projects/plan_a1b2c3/a и «Projects/plan_a1b2c3»",
            ),
            ("/opt/data/DuoWave/Projects/План\nещё", "/opt/data/DuoWave/Projects/plan_a1b2c3\nещё"),
        ] {
            assert_eq!(to(before).as_deref(), Some(after));
        }
        for other in [
            "files/project/План (2)/a.md",
            "Projects/План, черновик/a.md",
            "files/project/Планы/a.md",
            "~/Projects/План/a.md",
            "План на 4 дня",
        ] {
            assert_eq!(to(other), None, "{other}");
        }
    }

    #[test]
    fn a_projects_folder_is_named_anew_with_all_that_names_it() {
        let db = Db::memory();
        let trip = create_project(&db, "u-1", "План", Some("Projects/План"), 10).unwrap().id;
        let second = create_project(&db, "u-1", "План (2)", Some("Projects/План (2)"), 20).unwrap().id;
        db.with(|c| {
            c.execute(
                "INSERT INTO talk_messages (thread_id, at, who, text) VALUES (?1, 5, 'character', ?2)",
                params![trip, "Готово: Projects/План/a.md и Projects/План (2)/b.md"],
            )?;
            c.execute(
                "INSERT INTO talk_results (id, kind, title, owner, ref, created_at, updated_at)
                 VALUES ('r-1', 'file', 'a.md', 'u-1', '{\"id\":\"files/project/План/a.md\"}', 5, 5)",
                [],
            )
        })
        .unwrap();
        let disk = Disk::with(&["План", "План (2)", "Чужая"]);
        assert_eq!(name_anew(&db, &disk, &|_| false), 2);
        let (first, other) = (folder_of(&db, &trip), folder_of(&db, &second));
        assert!(first.starts_with("plan_") && other.starts_with("plan_2_") && first != other, "{first} {other}");
        let mut now = vec![first.clone(), other.clone(), "Чужая".to_string()];
        now.sort();
        assert_eq!(disk.names(), now);
        assert_eq!(text_of(&db, "SELECT ref FROM talk_results"), format!(r#"{{"id":"files/project/{first}/a.md"}}"#));
        assert_eq!(
            text_of(&db, "SELECT text FROM talk_messages"),
            format!("Готово: Projects/{first}/a.md и Projects/{other}/b.md")
        );
        assert_eq!(name_anew(&db, &disk, &|_| false), 0, "once");
    }

    #[test]
    fn a_folder_others_name_too_keeps_its_name() {
        let db = Db::memory();
        let one = create_project(&db, "u-1", "Дача", Some("Projects/Дача"), 10).unwrap().id;
        let two = create_project(&db, "u-2", "Дача", Some("Projects/Дача"), 20).unwrap().id;
        let menu = create_project(&db, "u-1", "Меню", Some("Projects/Меню"), 30).unwrap().id;
        let site = create_project(&db, "u-1", "Сайт", Some("Projects/Сайт"), 40).unwrap().id;
        let gone = create_project(&db, "u-1", "Старый", Some("Projects/Старый"), 50).unwrap().id;
        db.with(|c| {
            c.execute(
                "INSERT INTO settings (key, value, updated_at) VALUES ('work_folders', '[\"~/DuoWave/Projects/Сайт\"]', '')",
                [],
            )
        })
        .unwrap();
        let disk = Disk::with(&["Дача", "Меню", "Сайт"]);
        assert_eq!(name_anew(&db, &disk, &|name| name == "Меню"), 0);
        for (id, name) in [(&one, "Дача"), (&two, "Дача"), (&menu, "Меню"), (&site, "Сайт"), (&gone, "Старый")]
        {
            assert_eq!(folder_of(&db, id), name);
        }
    }

    /// The disk was renamed and the hub fell before the base was.
    #[test]
    fn a_start_cut_short_is_finished_at_the_next() {
        let db = Db::memory();
        let trip = create_project(&db, "u-1", "План", Some("Projects/План"), 10).unwrap().id;
        let [new, _] = folder_names::of_project("План", &trip);
        assert_eq!(name_anew(&db, &Disk::with(&[&new]), &|_| false), 1);
        assert_eq!(folder_of(&db, &trip), new);
    }
}
