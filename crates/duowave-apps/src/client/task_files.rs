//! A task became a project: its files on the disk go into the project's folder (talk/task_files.rs decides which and
//! writes their new addresses down). By renames, nothing there is written over, and all of them go or none.
//!
//! - The task's own folder in `Agent` goes whole: what is in it lies at the top of the project's folder, or, when a name
//!   there is taken, in a folder of its own inside it. A page and its files stay beside each other either way.
//! - A thing that lay among other tasks' keeps its path in the project's folder with the files it is made of, or takes a
//!   free folder there.
//!
//! A start cut short after the disk is finished by the same call: what is in its new place already only says so.

use std::path::{Path, PathBuf};

use crate::bus::address::Address;
use crate::bus::providers::files::{path, Places};
use crate::mcp::agent_media::AGENT_FOLDER;
use crate::talk::attach::{Goes, Loose, Place, Taken, Went};

/// What a Mac writes into a folder it showed: no file of anybody's.
const LEFT_BY_FINDER: &str = ".DS_Store";

pub(super) fn take(places: &Places, goes: &Goes) -> Result<Taken, String> {
    let project = super::attach::folder_of(places, &Place::Project(goes.project.clone())).ok_or("no such folder")?;
    let mut taken = Taken::default();
    let all = take_own(places, goes, &project, &mut taken)
        .and_then(|()| goes.things.iter().try_for_each(|thing| take_thing(places, goes, thing, &project, &mut taken)));
    if let Err(error) = all {
        put_back(&taken);
        return Err(error);
    }
    Ok(taken)
}

/// The renames undone, the last first. A copy made for the project stays: it is in nobody's way.
pub(super) fn put_back(taken: &Taken) {
    for (from, to) in taken.steps.iter().rev() {
        if let Err(error) = carry(to, from) {
            tracing::warn!(target: "chat", "{} is not put back: {error}", from.display());
        }
    }
}

fn there(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

fn take_own(places: &Places, goes: &Goes, project: &Path, taken: &mut Taken) -> Result<(), String> {
    let from = super::attach::folder_of(places, &Place::Task(goes.own.clone())).ok_or("no such folder")?;
    let address = format!("files/home/{AGENT_FOLDER}/{}", goes.own);
    let top = format!("files/project/{}", goes.project);
    if !from.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        // Never made, or gone before a restart: then it lies where it went.
        let inside = project.join(&goes.own).is_dir();
        let to = if inside { format!("{top}/{}", goes.own) } else { top };
        taken.went.push(Went { from: address, to });
        return Ok(());
    }
    let mut names = Vec::new();
    for entry in std::fs::read_dir(&from).map_err(words)? {
        names.push(entry.map_err(words)?.file_name());
    }
    names.retain(|name| name != LEFT_BY_FINDER);
    names.sort();
    if names.iter().any(|name| there(&project.join(name))) {
        let inside = (1..100)
            .map(|n| if n == 1 { goes.own.clone() } else { format!("{}_{n}", goes.own) })
            .find(|name| !there(&project.join(name)))
            .ok_or("every name is taken")?;
        step(&from, &project.join(&inside), taken)?;
        taken.went.push(Went { from: address, to: format!("{top}/{inside}") });
        return Ok(());
    }
    for name in &names {
        step(&from.join(name), &project.join(name), taken)?;
    }
    // Empty now: a folder that something has come into since stays.
    let _ = std::fs::remove_file(from.join(LEFT_BY_FINDER));
    let _ = std::fs::remove_dir(&from);
    taken.went.push(Went { from: address, to: top });
    Ok(())
}

/// A thing with the files it is made of, itself first: together, so it finds them.
fn take_thing(places: &Places, goes: &Goes, thing: &[Loose], project: &Path, taken: &mut Taken) -> Result<(), String> {
    let Some(first) = thing.first() else { return Ok(()) };
    let mut lies = Vec::new();
    for file in thing {
        if taken.went.iter().any(|went| went.from == file.address) {
            continue;
        }
        match lies_at(places, &file.address) {
            Some(from) => lies.push((file, from)),
            // Gone before a restart: it lies where it went. Gone for good: nothing to take.
            None if project.join(&file.to).is_file() => taken.went.push(went(goes, file, &file.to)),
            None => {}
        }
    }
    let stem = Path::new(&first.to).file_stem().unwrap_or_default().to_string_lossy().to_string();
    let within = (1..100).map(|n| if n == 1 { String::new() } else { format!("{stem}_{n}/") });
    let within = { within }
        .find(|within| lies.iter().all(|(file, _)| !there(&project.join(format!("{within}{}", file.to)))))
        .ok_or("every name is taken")?;
    for (file, from) in lies {
        let to = format!("{within}{}", file.to);
        let place = project.join(&to);
        if file.shared {
            std::fs::create_dir_all(place.parent().unwrap_or(project)).map_err(words)?;
            std::fs::copy(&from, &place).map_err(words)?;
            continue;
        }
        step(&from, &place, taken)?;
        taken.went.push(went(goes, file, &to));
    }
    Ok(())
}

fn went(goes: &Goes, file: &Loose, to: &str) -> Went {
    Went { from: file.address.clone(), to: format!("files/project/{}/{to}", goes.project) }
}

/// Where a file lies: itself, not what a link of that name leads to.
fn lies_at(places: &Places, address: &str) -> Option<PathBuf> {
    let spot = places.spot(&Address::parse(address).ok()?)?;
    let real = path::existing(&spot.root, &spot.rest).ok()?;
    let named = spot.rest.iter().fold(spot.root, |at, name| at.join(name));
    named.symlink_metadata().is_ok_and(|meta| meta.is_file()).then_some(real)
}

fn step(from: &Path, to: &Path, taken: &mut Taken) -> Result<(), String> {
    carry(from, to).map_err(words)?;
    taken.steps.push((from.to_path_buf(), to.to_path_buf()));
    Ok(())
}

/// A rename; a file on another disk, where the gateway's own data may be, is copied and removed.
fn carry(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    match std::fs::rename(from, to) {
        Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices && from.is_file() => {
            std::fs::copy(from, to)?;
            std::fs::remove_file(from)
        }
        done => done,
    }
}

fn words(error: std::io::Error) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> (tempfile::TempDir, Places) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), false);
        std::fs::create_dir_all(places.projects().join("trip_a1b2c3")).unwrap();
        (dir, places)
    }

    fn write(at: PathBuf, text: &str) {
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }

    /// Every file below a folder with its words.
    fn files(below: &Path) -> Vec<(String, String)> {
        fn walk(at: &Path, name: &str, out: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(at).into_iter().flatten().flatten() {
                let name = format!("{name}{}", entry.file_name().to_string_lossy());
                match entry.path().is_dir() {
                    true => walk(&entry.path(), &format!("{name}/"), out),
                    false => out.push((name, std::fs::read_to_string(entry.path()).unwrap())),
                }
            }
        }
        let mut out = Vec::new();
        walk(below, "", &mut out);
        out.sort();
        out
    }

    fn goes(things: Vec<Vec<Loose>>) -> Goes {
        Goes { project: "trip_a1b2c3".into(), own: "trip_w7".into(), things }
    }

    fn loose(address: &str, to: &str, shared: bool) -> Loose {
        Loose { address: address.into(), to: to.into(), shared }
    }

    fn pairs(taken: &Taken) -> Vec<(&str, &str)> {
        taken.went.iter().map(|went| (went.from.as_str(), went.to.as_str())).collect()
    }

    #[test]
    fn a_tasks_own_folder_goes_whole_and_comes_back() {
        let (_dir, places) = home();
        let (own, project) = (places.home.join("Agent/trip_w7"), places.projects().join("trip_a1b2c3"));
        for name in ["index.html", "img/a.txt", ".git/HEAD", ".DS_Store"] {
            write(own.join(name), name);
        }
        let taken = take(&places, &goes(Vec::new())).unwrap();
        assert_eq!(pairs(&taken), [("files/home/Agent/trip_w7", "files/project/trip_a1b2c3")]);
        let names: Vec<String> = files(&project).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, [".git/HEAD", "img/a.txt", "index.html"]);
        assert!(!own.exists());
        // A start cut short after the disk: the same call says the same.
        assert_eq!(pairs(&take(&places, &goes(Vec::new())).unwrap()), pairs(&taken));
        put_back(&taken);
        assert_eq!(files(&own).len(), 3);
        assert!(files(&project).is_empty());
    }

    /// The person put a file of that name into the project while the task went.
    #[test]
    fn nothing_in_the_project_is_written_over() {
        let (_dir, places) = home();
        let (own, project) = (places.home.join("Agent/trip_w7"), places.projects().join("trip_a1b2c3"));
        write(project.join("plan.md"), "the person's");
        write(own.join("plan.md"), "the agent's");
        write(own.join("a.css"), "a");
        write(places.home.join("Agent/plan.md"), "older");
        let thing = vec![loose("files/home/Agent/plan.md", "plan.md", false)];
        let taken = take(&places, &goes(vec![thing])).unwrap();
        assert_eq!(
            pairs(&taken),
            [
                ("files/home/Agent/trip_w7", "files/project/trip_a1b2c3/trip_w7"),
                ("files/home/Agent/plan.md", "files/project/trip_a1b2c3/plan_2/plan.md"),
            ]
        );
        let at = |name: &str, text: &str| (name.to_string(), text.to_string());
        assert_eq!(
            files(&project),
            [
                at("plan.md", "the person's"),
                at("plan_2/plan.md", "older"),
                at("trip_w7/a.css", "a"),
                at("trip_w7/plan.md", "the agent's")
            ]
        );
        // Inside the project's folder already: the next call finds it there.
        assert_eq!(pairs(&take(&places, &goes(Vec::new())).unwrap())[0], pairs(&taken)[0]);
    }

    #[test]
    fn a_thing_among_others_goes_with_its_files_and_leaves_a_shared_one() {
        let (_dir, places) = home();
        write(places.home.join("Agent/lisbon.html"), "page");
        write(places.home.join("Agent/style.css"), "both");
        write(places.home.join("Agent/other.md"), "another task's");
        write(places.work("12").unwrap().join("table.csv"), "a;b");
        let page = vec![
            loose("files/home/Agent/lisbon.html", "lisbon.html", false),
            loose("files/home/Agent/style.css", "style.css", true),
        ];
        let table = vec![loose("files/work/12/table.csv", "output/table.csv", false)];
        let gone = vec![loose("files/work/12/gone.csv", "output/gone.csv", false)];
        let taken = take(&places, &goes(vec![page, table, gone])).unwrap();
        assert_eq!(
            pairs(&taken)[1..],
            [
                ("files/home/Agent/lisbon.html", "files/project/trip_a1b2c3/lisbon.html"),
                ("files/work/12/table.csv", "files/project/trip_a1b2c3/output/table.csv"),
            ]
        );
        let names = |below: PathBuf| files(&below).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        assert_eq!(names(places.projects().join("trip_a1b2c3")), ["lisbon.html", "output/table.csv", "style.css"]);
        assert_eq!(names(places.home.join("Agent")), ["other.md", "style.css"]);
    }
}
