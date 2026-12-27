//! Files of the person's own folders for the agent of this home (docs/plans/file-marks.md, section 10): «сожми фото в
//! папке „Фото дома“» needs what lies there, and its machine sees only `Agent` and `Projects`.
//!
//! - `files_take` with a folder alone gives its list, with `names` or `all` working copies in `Agent/Chat`
//!   (`files/lend.rs`). What the agent saves over a copy is the file's next version, and it waits for the person's press:
//!   nothing here writes into their folder.
//! - **Offered** to the agent of the home's own machine alone: another one has no way to these copies.
//! - **The folder's rule holds.** Whoever gave the task sees the folder; one closed to a model in the cloud is asked for
//!   by a tap, once for a task.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Map, Value};
use unicode_normalization::UnicodeNormalization;

use super::agent_media::MACHINE_HOME;
use super::home_line::HomeLine;
use crate::bus::address::Address;
use crate::bus::providers::files::places::{self, ATTACHED, HOME_FOLDERS};
use crate::bus::providers::files::{find, natural, path, Files};
use crate::core::identity::roles::Role;
use crate::core::identity::Principal;
use crate::talk::works::Work;

pub const TAKE: &str = "files_take";
/// Files of one call, listed or taken.
const MOST: usize = 200;
/// The bytes of one call: copies cost no room on a disk that can clone, and room elsewhere.
const BYTES: u64 = 10 * 1024 * 1024 * 1024;

pub fn tool() -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    json!({ "name": TAKE,
        "description": "Files of the person's own folders (Documents, Photos, Pictures, Videos, Downloads, and those they \
connected), which your machine does not see. A folder alone: what lies in it. With names, or all: working copies, each \
with its path on your machine. Save your change over the copy, under the same name: that is the file's new version, and the \
person puts it into their folder by a press. A file named in the task is a copy already.",
        "inputSchema": { "type": "object", "required": ["task"], "properties": {
            "task": text("The task: DuoWave's id from the task line (dw-…)."),
            "folder": text("The folder as the person names it, or its path, as Photos/Дом. None: the folders there are."),
            "names": { "type": "array", "maxItems": MOST, "items": { "type": "string" },
                "description": "The files to take, by their names in that folder." },
            "all": { "type": "boolean", "description": "Take every file of the folder." } } } })
}

/// A folder of a person's, found.
struct Found {
    /// The folder the household's rules are about.
    rule: Address,
    /// Its path for the agent and the person: `Photos/Дом`.
    named: String,
    root: PathBuf,
    place: PathBuf,
}

impl HomeLine {
    pub(super) async fn files_take(&self, principal: &Principal, args: &Map<String, Value>) -> Result<String, String> {
        let text = |key: &str| args.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
        let task = text("task").ok_or_else(|| crate::tr!(works::field_field_is, field = "task"))?;
        let talk = self.talk().ok_or_else(|| crate::tr!(own_agent::duowave_is_not))?;
        let work = talk
            .system_work(&format!("agent-{}/{task}", principal.id))
            .ok_or_else(|| crate::tr!(own_agent::there_is_no_such, task = task))?;
        let files = self.files().ok_or("this home has no folders")?;
        // Read back after a restart nobody knows the role: no more than the family's.
        let role = work.origin.role.unwrap_or(Role::Member);
        let Some(folder) = text("folder") else { return Ok(tops(&files, role).join("\n")) };
        let found = {
            let (files, folder) = (files.clone(), folder.to_string());
            aside(move || find_folder(&files, role, &folder)).await?
        };
        let found = found.ok_or_else(|| {
            format!("there is no folder «{folder}» for this person; there are:\n{}", tops(&files, role).join("\n"))
        })?;
        if !files.may_model(&found.rule) {
            self.folder_allowed(principal, task, &work, &found.named, TAKE).await?;
        }
        let names: Vec<String> = args.get("names").and_then(Value::as_array).into_iter().flatten().map(named).collect();
        let all = args.get("all").and_then(Value::as_bool).unwrap_or_default();
        let results = talk.results().cloned().ok_or("results are not ready yet")?;
        aside(move || match all || !names.is_empty() {
            false => Ok(listed(&found)),
            true => take(&files, &results, &work, &found, &names),
        })
        .await?
    }
}

fn named(name: &Value) -> String {
    name.as_str().unwrap_or_default().trim().to_string()
}

async fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(work).await.map_err(|error| error.to_string())
}

/// The folders a person of this role has, each by its path and the name they read.
fn tops(files: &Files, role: Role) -> Vec<String> {
    let home = HOME_FOLDERS.iter().filter(|name| **name != "Chat").map(|name| name.to_string());
    let attached = files.places().attached().into_iter().map(|folder| format!("{ATTACHED}/{}", folder.name));
    home.chain(attached)
        .filter(|name| {
            let address = Address::parse(&format!("files/home/{name}"));
            address.is_ok_and(|address| files.rule(&address).sees(role))
        })
        .map(|name| match places::label(&name) {
            Some(label) if label != name => format!("{name} («{label}»)"),
            _ => name,
        })
        .collect()
}

fn same(one: &str, two: &str) -> bool {
    one.nfc().flat_map(char::to_lowercase).eq(two.nfc().flat_map(char::to_lowercase))
}

/// A folder by its path from the home folder's top, by the name people read, or by its own name wherever it lies in
/// one.
fn find_folder(files: &Files, role: Role, asked: &str) -> Option<Found> {
    let asked = asked.strip_prefix("files/home/").unwrap_or(asked).trim_matches(['/', '«', '»', '"', '“', '”', ' ']);
    let parts: Vec<&str> = asked.split('/').filter(|part| !part.is_empty()).collect();
    let attached = files.places().attached().into_iter().map(|folder| format!("{ATTACHED}/{}", folder.name));
    let home = HOME_FOLDERS.iter().filter(|name| **name != "Chat").map(|name| name.to_string());
    let tops: Vec<(String, Address, PathBuf)> = home
        .chain(attached)
        .filter_map(|name| {
            let address = Address::parse(&format!("files/home/{name}")).ok()?;
            let spot = files.places().spot(&address).filter(|_| files.rule(&address).sees(role))?;
            Some((name, address, path::root(&spot.root).ok()?))
        })
        .collect();
    let found = |(name, rule, root): &(String, Address, PathBuf), rest: &[String]| {
        let place = path::existing(root, rest).ok().filter(|place| place.is_dir())?;
        let named = std::iter::once(name.clone()).chain(rest.iter().cloned()).collect::<Vec<_>>().join("/");
        Some(Found { rule: rule.clone(), named, root: root.clone(), place })
    };
    // By its path: the top by its own name or the one people read, with or without `Connected`.
    for top in &tops {
        let own = top.0.rsplit('/').next().unwrap_or(&top.0);
        let label = places::label(own).unwrap_or_default();
        let skipped = usize::from(top.0.contains('/') && parts.first().is_some_and(|first| same(first, ATTACHED)));
        let is = parts.get(skipped).is_some_and(|part| same(part, own) || same(part, &label));
        if is {
            let rest: Vec<String> = parts[skipped + 1..].iter().map(|part| part.to_string()).collect();
            if let Some(found) = found(top, &rest) {
                return Some(found);
            }
        }
    }
    let last = parts.last()?;
    tops.iter().find_map(|top| {
        let mut hit: Option<String> = None;
        find::each_below(&top.2, |path, name, meta| {
            let nearer = hit.as_ref().is_none_or(|hit| hit.matches('/').count() > path.matches('/').count());
            if meta.is_dir() && same(name, last) && nearer {
                hit = Some(path.to_string());
            }
        });
        found(top, &hit?.split('/').map(str::to_string).collect::<Vec<_>>())
    })
}

/// What a folder shows: its files, and the folders in it.
fn inside(found: &Found) -> (Vec<(String, u64)>, Vec<String>) {
    let (mut all, mut folders) = (Vec::new(), Vec::new());
    for entry in std::fs::read_dir(&found.place).into_iter().flatten().flatten() {
        let place = entry.path();
        let Some(meta) = std::fs::metadata(&place).ok().filter(|_| path::shown(&found.root, &place)) else { continue };
        let name = entry.file_name().to_string_lossy().to_string();
        match meta.is_dir() {
            true => folders.push(name),
            false => all.push((name, meta.len())),
        }
    }
    all.sort_by(|one, two| natural(&one.0, &two.0));
    folders.sort_by(|one, two| natural(one, two));
    (all, folders)
}

fn listed(found: &Found) -> String {
    let (all, folders) = inside(found);
    let mut lines = vec![format!("{}: {} files", found.named, all.len())];
    lines.extend(folders.iter().take(MOST).map(|name| format!("{name}/")));
    lines.extend(all.iter().take(MOST).map(|(name, bytes)| format!("{name} ({bytes} bytes)")));
    if all.len() > MOST {
        lines.push(format!("and {} more: ask for them by name", all.len() - MOST));
    }
    lines.join("\n")
}

fn take(
    files: &Files,
    results: &crate::talk::results::Results,
    work: &Work,
    found: &Found,
    names: &[String],
) -> Result<String, String> {
    let (all, _) = inside(found);
    let wanted: Vec<&(String, u64)> = match names.is_empty() {
        true => all.iter().collect(),
        false => {
            let named = |name: &String| {
                let file = all.iter().find(|(file, _)| same(file, name));
                file.ok_or_else(|| format!("there is no file «{name}» in {}", found.named))
            };
            names.iter().map(named).collect::<Result<_, _>>()?
        }
    };
    if wanted.len() > MOST {
        return Err(format!("{} files are more than {MOST}: take them in parts, by name", wanted.len()));
    }
    if wanted.iter().map(|(_, bytes)| bytes).sum::<u64>() > BYTES {
        return Err("these are more than 10 GB: take them in parts, by name".into());
    }
    let machine = |copy: &Path| {
        let inside = copy.strip_prefix(&files.places().home).ok()?;
        // Its machine is Linux: on Windows the hub's own path has backslashes.
        let parts: Vec<_> = inside.components().map(|part| part.as_os_str().to_string_lossy()).collect();
        Some(format!("{MACHINE_HOME}/{}", parts.join("/")))
    };
    let mut lines = vec![format!("{} files of {}, copies to change in place:", wanted.len(), found.named)];
    for (name, _) in wanted {
        let copy = results.copy_for(work, &found.place.join(name)).and_then(|copy| machine(&copy));
        lines.push(match copy {
            Some(copy) => format!("- {copy}"),
            None => format!("«{name}» could not be copied"),
        });
    }
    Ok(lines.join("\n"))
}

/// The files' folders for the home line.
pub type Folders = Arc<Files>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::providers::files::places::{AttachedPlace, Places};

    fn home() -> (tempfile::TempDir, Files) {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["files/home/Photos/Лето/Дом", "files/home/Documents", "disk/Съёмка"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        let places = Places::new(dir.path(), &dir.path().join("content"), false);
        places
            .set_attached(vec![AttachedPlace { name: "Диск".into(), path: dir.path().join("disk"), write: false }]);
        (dir, Files::new(places, Arc::new(|_| 1024 * 1024)))
    }

    #[test]
    fn a_folder_is_found_as_people_name_it() {
        let (dir, files) = home();
        let named = |asked: &str| find_folder(&files, Role::Member, asked).map(|found| found.named);
        assert_eq!(named("Photos/Лето").as_deref(), Some("Photos/Лето"));
        assert_eq!(named("files/home/Photos/Лето/").as_deref(), Some("Photos/Лето"));
        assert_eq!(named("«дом»").as_deref(), Some("Photos/Лето/Дом"), "by its own name, wherever it lies");
        assert!(named("диск/съёмка").is_some(), "whatever the case");
        assert_eq!(named("Диск/Съёмка").as_deref(), Some("Connected/Диск/Съёмка"));
        assert_eq!(named("Connected/Диск").as_deref(), Some("Connected/Диск"));
        for no in ["Agent", "Chat", "../disk", "нет такой"] {
            assert_eq!(named(no), None, "{no}");
        }
        assert!(find_folder(&files, Role::Guest, "Photos").is_none(), "closed to a guest");
        for (name, text) in [("2.jpg", "два"), ("10.jpg", "10"), (".скрыт", "x")] {
            std::fs::write(dir.path().join("files/home/Photos/Лето").join(name), text).unwrap();
        }
        let summer = find_folder(&files, Role::Member, "Лето").unwrap();
        assert_eq!(listed(&summer), "Photos/Лето: 2 files\nДом/\n2.jpg (6 bytes)\n10.jpg (2 bytes)");
    }

    /// The list, the copies, and a folder closed to a model in the cloud asked for by a tap once for a task.
    #[tokio::test]
    async fn files_go_as_copies_and_a_closed_folder_is_asked_for_once() {
        let bench = super::super::agent_pages::tests::bench();
        let photos = bench.dir.path().join("DuoWave/Photos/Дом");
        std::fs::create_dir_all(&photos).unwrap();
        for name in ["1.jpg", "2.jpg"] {
            std::fs::write(photos.join(name), name).unwrap();
        }
        bench.line.set_files(bench.files.clone());
        let work = bench.task("t1", None).await;
        let asks = |more: Value| {
            let mut given = json!({ "task": "t1", "folder": "Дом" });
            given.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap());
            given
        };
        assert!(bench.call(TAKE, asks(json!({}))).await.is_err(), "an agent elsewhere has no way to the copies");
        let line = bench.line.line_for(&bench.agent.id, "");
        line.set_own(true);
        bench.line.set_shared_home("~/DuoWave".into());
        assert!(bench.line.tools(&bench.agent).iter().any(|tool| tool["name"] == TAKE));
        assert_eq!(
            bench.call(TAKE, asks(json!({}))).await.unwrap(),
            "Photos/Дом: 2 files\n1.jpg (5 bytes)\n2.jpg (5 bytes)"
        );
        let copy = |name: &str| bench.dir.path().join("DuoWave/Agent/Chat").join(name);
        let said = bench.call(TAKE, asks(json!({ "names": ["2.jpg"] }))).await.unwrap();
        assert!(said.ends_with("\n- /opt/data/DuoWave/Agent/Chat/2.jpg"), "{said}");
        assert!(copy("2.jpg").is_file() && !copy("1.jpg").exists());
        assert!(bench.call(TAKE, asks(json!({ "names": ["3.jpg"] }))).await.unwrap_err().contains("3.jpg"));

        // What it saves over a copy is the file's next version, and the folder waits for a person.
        std::fs::write(copy("2.jpg"), "светлее").unwrap();
        let results = bench.layer.results().unwrap();
        results.run_over(&work);
        let kept = results.of_task(&work.task).pop().unwrap();
        assert!(results.waits(&kept) && kept.of.id == "files/home/Photos/Дом/2.jpg", "{kept:?}");
        assert_eq!(std::fs::read_to_string(photos.join("2.jpg")).unwrap(), "2.jpg");

        bench.files.set_leaving(Arc::new(|| true), Arc::new(|| true));
        let whole = asks(json!({ "all": true })).as_object().cloned().unwrap();
        let (line, agent) = (bench.line.clone(), bench.agent.clone());
        let asked = tokio::spawn(async move { line.call(&agent, TAKE, &whole).await });
        let waiting = || bench.layer.works.get(&work.id).is_some_and(|work| work.question.is_some());
        for _ in 0..300 {
            if waiting() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let question = bench.layer.works.get(&work.id).unwrap().question.unwrap();
        assert!(question.text.contains("Photos/Дом"), "{question:?}");
        assert_eq!(question.danger, Some(crate::core::danger::Danger::Access), "the most dangerous: a face on a phone");
        let mut tap = work.origin.clone().from_place(crate::core::danger::Place::Window);
        (tap.role, tap.via) = (Some(Role::Admin), crate::talk::origin::Via::Text);
        bench.layer.reply_work(tap, &work.id, crate::talk::system::Reply::Yes).await;
        assert!(asked.await.unwrap().unwrap().starts_with("2 files"));
        assert!(bench.call(TAKE, asks(json!({ "all": true }))).await.is_ok(), "once for a task");
    }
}
