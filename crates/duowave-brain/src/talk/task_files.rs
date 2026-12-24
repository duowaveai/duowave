//! A task that becomes a project takes its files along (docs/plans/task-threads-fixes.md, item 72): by the button «Сделать
//! проектом», by words, and by the agent's `project_start`, all through `Chat::promote_titled`.
//!
//! Whose a file is, nobody guesses by its name. A task's files are:
//! - its own folder in `Agent`, whole: the base has kept the folder's name since the task was told of it
//!   (`talk_task_folders`);
//! - what the task's results and runs name among the things of other tasks: loose in `Agent`, as before tasks had folders
//!   of their own, or in the folder of a run, where DuoWave keeps what a card gave. With the files a page is made of. A
//!   thing another task made or changed too stays, and the project gets a copy of a file both need.
//!
//! Files elsewhere stay: the person's folders, a program's own working folder.
//!
//! On the disk and in the base together: every address and path of them still used says where they are now
//! (`folder_moves::HELD`); the journals tell what was. While a run writes them they wait for its end, a restart in
//! between too (`moved_at` none), and a next run is told of the project only when they are there.

use rusqlite::params;
use serde_json::json;

use super::attach::{Goes, Loose, Place, Went};
use super::chat::{Chat, PROJECTS};
use super::folder_moves::{moved_in_column, of_home, HELD};
use super::threads::{self, TaskFolder, Thread};
use super::works::{made, Work};
use super::{folder_names, results, search_sources};
use crate::course::{self, kinds, Event, How};
use crate::storage::db::Db;
use crate::utils::time::now_ms;

/// The agent's folder in the home folder, where the tasks in no project have theirs.
const AGENT: &str = "Agent";

impl Chat {
    /// The task became this project: its files go to the project's folder, now or at the end of the run that writes
    /// them. `but`: the run that asks for it itself, and is told where they are.
    pub(super) fn files_go(&self, task: &str, project: &Thread, but: Option<&str>) {
        if self.files().is_none() {
            return;
        }
        let works = self.talk().works();
        let Some(first) = works.in_task(task).into_iter().next() else { return };
        let name = folder_names::of_task(&works.name_of_task(&first), task);
        let kept = threads::folder_of_task(self.db(), task, &name)
            .and_then(|_| threads::files_go_to(self.db(), task, Some(&project.id)));
        if let Err(error) = kept {
            tracing::warn!(target: "chat", "the files of task {task} stay where they are: {error}");
            return;
        }
        self.files_follow(task, but);
    }

    /// Whether the files of a task that became a project are not there yet.
    pub fn files_wait(&self, task: &str) -> bool {
        self.files_wait_in(task).is_some()
    }

    /// The task's own folder while its files wait to go to the project.
    pub(super) fn files_wait_in(&self, task: &str) -> Option<String> {
        threads::task_folder(self.db(), task).ok().flatten().filter(waits).map(|own| own.folder)
    }

    /// A run of the task begins in the project the task became: the files are there first. The folder they were in.
    pub(super) fn files_before(&self, run: &Work, project: &Thread) -> Option<String> {
        self.files_follow(&run.task, Some(&run.id));
        let own = threads::task_folder(self.db(), &run.task).ok().flatten()?;
        (own.moved_at.is_some() && own.project.as_deref() == Some(project.id.as_str())).then_some(own.folder)
    }

    /// The hub begins: what waited for the end of a run that is no more.
    pub(super) fn all_files_follow(&self) {
        for folder in threads::task_folders(self.db()).unwrap_or_default().into_iter().filter(waits) {
            self.files_follow(&folder.task, None);
        }
    }

    /// The files that wait go, unless a run of the task that writes them is under way.
    pub(super) fn files_follow(&self, task: &str, but: Option<&str>) {
        if !self.files_wait(task) || !self.files_moved(task, but) {
            return;
        }
        if let Some(results) = self.talk().results() {
            results.readdressed(task);
        }
        for run in self.talk().works().in_task(task) {
            self.talk().redrawn(&run, "moved");
        }
        if let Some(thread) = self.thread_of_task(task) {
            self.changed(&thread.id);
        }
    }

    fn files_moved(&self, task: &str, but: Option<&str>) -> bool {
        let _one = self.moving.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(files) = self.files() else { return false };
        let Some(own) = threads::task_folder(self.db(), task).ok().flatten().filter(waits) else { return false };
        let runs = self.talk().works().in_task(task);
        if runs.iter().any(|run| run.under_way() && but != Some(run.id.as_str())) {
            return false;
        }
        let project = own.project.as_deref().and_then(|id| threads::thread(self.db(), id).ok().flatten());
        let Some(folder) = project.as_ref().and_then(Thread::folder_name) else {
            // The project is deleted since, or has no folder: they stay the task's.
            let _ = threads::files_go_to(self.db(), task, None);
            return false;
        };
        let place = Place::Project(folder.clone());
        let before = files.snapshot(&place);
        let goes = Goes { project: folder, own: own.folder.clone(), things: self.things_elsewhere(&own, &runs) };
        let taken = match files.take_to_project(&goes) {
            Ok(taken) => taken,
            Err(error) => {
                tracing::warn!(target: "chat", "the files of task {task} do not go to its project yet: {error}");
                return false;
            }
        };
        let changed = match readdressed(self.db(), task, &taken.went) {
            Ok(changed) => changed,
            Err(error) => {
                tracing::warn!(target: "chat", "the files of task {task} are put back: {error}");
                files.put_back(&taken);
                return false;
            }
        };
        self.talk().works().reread(&changed);
        self.sheets_say_where(&runs, &taken.went);
        // A run at the project's folder already found them there: they are not what it made.
        if let (Some(before), Some(after)) = (before, files.snapshot(&place)) {
            let new = after.files.into_iter().filter(|(path, _)| !before.files.contains_key(path)).collect::<Vec<_>>();
            self.found_there(&place, &new);
        }
        tracing::info!(target: "chat", "the files of task {task} are in {PROJECTS}/{} now", goes.project);
        let of = runs.first().and_then(|run| run.course.clone()).unwrap_or_else(|| course::NONE.into());
        self.db().course().write(Event::new(of, kinds::WORK_FILES, course::DUOWAVE, How::Seen).work(task).data(
            json!({
                "project": own.project,
                "from": own.folder,
                "to": goes.project,
                "moved": taken.steps.len(),
            }),
        ));
        true
    }

    /// What the task made that lies among the things of other tasks, each with the files it is made of.
    fn things_elsewhere(&self, own: &TaskFolder, runs: &[Work]) -> Vec<Vec<Loose>> {
        let Some(results) = self.talk().results() else { return Vec::new() };
        let top = format!("files/home/{AGENT}/");
        let folders: Vec<String> =
            threads::task_folders(self.db()).unwrap_or_default().into_iter().map(|folder| folder.folder).collect();
        let others = results.of_others(&own.task, &top);
        let others_need: Vec<String> = others.iter().flat_map(|address| results.addresses_of(address)).collect();
        let to = |address: &str| -> Option<String> {
            if let Some(rest) = address.strip_prefix(&top) {
                let in_a_tasks =
                    rest.split_once('/').is_some_and(|(folder, _)| folders.iter().any(|own| own == folder));
                return (!in_a_tasks).then(|| rest.to_string());
            }
            let (run, rest) = address.strip_prefix("files/work/")?.split_once('/')?;
            runs.iter().any(|work| work.id == run).then(|| format!("output/{rest}"))
        };
        let kept =
            results.of_task(&own.task).into_iter().filter(|kept| results::is_file(&kept.kind)).map(|kept| kept.of.id);
        let named = runs.iter().flat_map(|run| &run.made).filter(|thing| thing.kind == made::FILE);
        let mut all: Vec<String> = Vec::new();
        for address in kept.chain(named.map(|thing| thing.id.clone())) {
            if !all.contains(&address) && !others.contains(&address) && to(&address).is_some() {
                all.push(address);
            }
        }
        let loose =
            |address: String| Some(Loose { to: to(&address)?, shared: others_need.contains(&address), address });
        all.iter().map(|address| results.addresses_of(address).into_iter().filter_map(loose).collect()).collect()
    }

    /// The sheets «Открыть» of files that went by themselves: the folder each names.
    fn sheets_say_where(&self, runs: &[Work], went: &[Went]) {
        let Some(files) = self.files() else { return };
        for line in runs.iter().flat_map(|run| threads::sheet_lines(self.db(), &run.id).unwrap_or_default()) {
            let Some(mut card) = line.card else { continue };
            let path = card.pointer("/sheet/file/path").and_then(|path| path.as_str()).map(str::to_string);
            let Some(glance) =
                path.filter(|path| went.iter().any(|went| went.to == *path)).and_then(|path| files.glance(&path))
            else {
                continue;
            };
            card["sheet"]["file"]["folder"] = json!(glance.folder);
            if let Some(fact) = card.pointer_mut("/sheet/facts/0/1") {
                *fact = json!(glance.folder);
            }
            let _ = threads::set_card(self.db(), line.id, &card);
        }
    }
}

fn waits(folder: &TaskFolder) -> bool {
    folder.project.is_some() && folder.moved_at.is_none()
}

/// The base at one: every address and path of what went that is still used, and that the task's files are there. The
/// rows of the works it changed.
fn readdressed(db: &Db, task: &str, went: &[Went]) -> rusqlite::Result<Vec<i64>> {
    let mut works = Vec::new();
    db.transaction(|t| {
        for went in went {
            for (table, columns) in HELD {
                for column in *columns {
                    let changed = moved_in_column(t, table, column, |text| told_anew(text, went), path_of(&went.from))?;
                    match *table {
                        "works" => works.extend(changed),
                        "talk_messages" => changed.into_iter().for_each(|line| search_sources::index_line(t, line)),
                        _ => {}
                    }
                }
            }
        }
        t.execute("UPDATE talk_task_folders SET moved_at = ?2 WHERE task = ?1", params![task, now_ms() as i64])
    })?;
    works.sort_unstable();
    works.dedup();
    Ok(works)
}

/// An address as a path from the home folder's top: `Agent/a.md`, `Projects/<name>/a.md`. One that is not in the home
/// folder stays as it is.
fn path_of(address: &str) -> &str {
    address.strip_prefix("files/home/").unwrap_or(address)
}

/// A text with the addresses and paths of what went as they are now; none when it has none.
fn told_anew(text: &str, went: &Went) -> Option<String> {
    let by_address = replaced(text, &went.from, &went.to, |_| true);
    let path = path_of(&went.from);
    let by_path = (path != went.from)
        .then(|| {
            let to = match went.to.strip_prefix("files/project/") {
                Some(rest) => format!("{PROJECTS}/{rest}"),
                None => path_of(&went.to).to_string(),
            };
            replaced(by_address.as_deref().unwrap_or(text), path, &to, of_home)
        })
        .flatten();
    by_path.or(by_address)
}

/// `from` as `to` wherever it stands whole after words that let it; none when it stands nowhere.
fn replaced(text: &str, from: &str, to: &str, after: impl Fn(&str) -> bool) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let (mut at, mut found) = (0, false);
    while let Some(here) = text[at..].find(from).map(|here| at + here) {
        let end = here + from.len();
        out.push_str(&text[at..here]);
        if after(&text[..here]) && ends(&text[end..]) {
            out.push_str(to);
            found = true;
        } else {
            out.push_str(from);
        }
        at = end;
    }
    out.push_str(&text[at..]);
    found.then_some(out)
}

/// Whether a name ends before these words: «a.md.» at the end of a sentence is «a.md», «a.md.bak» is another file.
fn ends(rest: &str) -> bool {
    let of_name = |next: char| next.is_alphanumeric() || matches!(next, '_' | '-');
    let mut next = rest.chars();
    match next.next() {
        None => true,
        Some('.') => !next.next().is_some_and(of_name),
        Some(next) => !of_name(next),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_told_anew_only_where_it_is_this_things() {
        let went = |from: &str, to: &str| Went { from: from.into(), to: to.into() };
        let own = went("files/home/Agent/trip_w7", "files/project/trip_a1b2c3");
        for (before, after) in [
            (r#"{"id":"files/home/Agent/trip_w7/a.md"}"#, r#"{"id":"files/project/trip_a1b2c3/a.md"}"#),
            (r#"{"folder":"Agent/trip_w7"}"#, r#"{"folder":"Projects/trip_a1b2c3"}"#),
            (
                "Готово: /opt/data/DuoWave/Agent/trip_w7/a.md и ~/DuoWave/Agent/trip_w7.",
                "Готово: /opt/data/DuoWave/Projects/trip_a1b2c3/a.md и ~/DuoWave/Projects/trip_a1b2c3.",
            ),
        ] {
            assert_eq!(told_anew(before, &own).as_deref(), Some(after));
        }
        for other in ["files/home/Agent/trip_w70/a.md", "~/Agent/trip_w7", "Agent/trip_w7-old", "Agent"] {
            assert_eq!(told_anew(other, &own), None, "{other}");
        }
        let file = went("files/home/Agent/a.md", "files/project/trip_a1b2c3/a.md");
        assert_eq!(
            told_anew("в Agent/a.md. И Agent/a.md.bak", &file).as_deref(),
            Some("в Projects/trip_a1b2c3/a.md. И Agent/a.md.bak")
        );
        let given = went("files/work/7/a.md", "files/project/trip_a1b2c3/output/a.md");
        assert_eq!(told_anew("files/work/7/a.md", &given).as_deref(), Some("files/project/trip_a1b2c3/output/a.md"));
        assert_eq!(told_anew("files/work/17/a.md", &given), None);
    }
}
