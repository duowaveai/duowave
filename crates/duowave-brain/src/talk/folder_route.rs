//! Works in the folders of a Турбо, led from the hub (docs/plans/self-host.md, stage 2, 2.2; block В of
//! docs/plans/router-and-works.md). The folder executor's port routes by the target: a work `<work>@<entry>` is the
//! Турбо's, the rest the hub's own. The folders are the hub's own and every Турбо's together: a Турбо's folder is
//! `<folder>@<entry>` by id, and by name only where another place has a folder of the same name — then it is named
//! after its Турбо too. With no Турбо the port is the hub's own, as before.

use std::sync::Arc;

use futures::future::BoxFuture;

use super::folder::{FolderDoing, FolderStart, FolderTold, PortListener, WorksPort};

/// What splits a Турбо's work or folder from its entry. The hub's own ids never have it: a work is `w` and hex
/// digits, a folder a slug, an entry `[a-z0-9-]`.
pub const AT: char = '@';

/// A Турбо's id of a work or a folder as the hub names it.
pub fn qualified(id: &str, entry: &str) -> String {
    format!("{id}{AT}{entry}")
}

/// A hub's id split: the Турбо's own id and its entry; none — the hub's own.
pub fn split(id: &str) -> (&str, Option<&str>) {
    match id.rsplit_once(AT) {
        Some((inner, entry)) if !inner.is_empty() && !entry.is_empty() => (inner, Some(entry)),
        _ => (id, None),
    }
}

/// A Турбо whose works in folders the hub leads: its entry, its name as people know it, its works.
#[derive(Clone)]
pub struct RemotePort {
    pub entry: String,
    pub name: String,
    pub port: Arc<dyn WorksPort>,
}

/// A page of a Турбо's journal of a work, as it answered: its status, its type, its file name (a raw file) and its
/// bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    pub status: u16,
    pub kind: String,
    pub disposition: Option<String>,
    pub bytes: Vec<u8>,
}

/// The Турбо's works as the hub keeps them (helpers/remote_works.rs).
pub trait RemotePorts: Send + Sync {
    /// The Турбо whose folders the hub serves now; `all` — the ones known too, away now: their works are followed
    /// still.
    fn ports(&self, all: bool) -> Vec<RemotePort>;
    /// Every Турбо's events, their targets `<work>@<entry>`.
    fn listen(&self, listener: PortListener);
    /// A page of a Турбо's journal of a work, read when someone opens it: `path` under its `/home/v1/works/runs/`.
    fn journal(&self, entry: &str, path: String) -> BoxFuture<'static, Result<Page, String>>;
}

/// A Турбо's folder as the hub knows it: which Турбо, the folder's id there, and who does its works by that
/// computer's setup — `duowave` (the folder path), else the system's id on the hub, `<system>@<entry>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteOf {
    pub entry: String,
    pub folder: String,
    pub system: String,
}

/// A folder of the union: its id and name on the hub, its Турбо (none — the hub's own).
struct Named {
    id: String,
    name: String,
    entry: Option<String>,
}

/// The hub's own works and the Турбо's behind one port.
pub(super) struct Routed {
    pub(super) own: Option<Arc<dyn WorksPort>>,
    /// Every Турбо known: a work is followed wherever it began.
    pub(super) known: Vec<RemotePort>,
    /// The Турбо that give works now: their folders are offered.
    pub(super) giving: Vec<RemotePort>,
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase().replace('ё', "е") == b.trim().to_lowercase().replace('ё', "е")
}

impl Routed {
    /// The folders of every place, named.
    fn table(&self) -> Vec<Named> {
        let mut all: Vec<Named> =
            self.own.iter().flat_map(|own| own.folders()).map(|(id, name)| Named { id, name, entry: None }).collect();
        for remote in &self.giving {
            for (id, name) in remote.port.folders() {
                all.push(Named { id: qualified(&id, &remote.entry), name, entry: Some(remote.entry.clone()) });
            }
        }
        let names: Vec<(Option<String>, String)> =
            all.iter().map(|named| (named.entry.clone(), named.name.clone())).collect();
        for named in all.iter_mut() {
            let Some(entry) = named.entry.clone() else { continue };
            let clash = names.iter().any(|(other, name)| *other != named.entry && same_name(name, &named.name));
            if clash {
                let turbo = self.giving.iter().find(|remote| remote.entry == entry).map(|remote| remote.name.clone());
                named.name = format!("{} ({})", named.name, turbo.unwrap_or(entry));
            }
        }
        all
    }

    fn remote(&self, entry: &str) -> Option<&RemotePort> {
        self.known.iter().find(|remote| remote.entry == entry)
    }

    /// A work's port and its id there.
    fn target<'a>(&self, target: &'a str) -> Option<(Arc<dyn WorksPort>, &'a str, Option<String>)> {
        match split(target) {
            (id, Some(entry)) => self.remote(entry).map(|remote| (remote.port.clone(), id, Some(entry.to_string()))),
            (id, None) => self.own.clone().map(|own| (own, id, None)),
        }
    }

    /// A folder's port and its id there.
    fn folder<'a>(&self, folder: &'a str) -> Option<(Arc<dyn WorksPort>, &'a str)> {
        match split(folder) {
            (id, Some(entry)) => self.remote(entry).map(|remote| (remote.port.clone(), id)),
            (id, None) => self.own.clone().map(|own| (own, id)),
        }
    }
}

impl WorksPort for Routed {
    fn folder_name(&self, folder: &str) -> Option<String> {
        if let Some(named) = self.table().into_iter().find(|named| named.id == folder) {
            return Some(named.name);
        }
        let (port, id) = self.folder(folder)?;
        port.folder_name(id)
    }

    fn folders(&self) -> Vec<(String, String)> {
        self.table().into_iter().map(|named| (named.id, named.name)).collect()
    }

    /// Every place's agents, each once.
    fn agents(&self) -> Vec<(String, String)> {
        let mut all: Vec<(String, String)> = self.own.iter().flat_map(|own| own.agents()).collect();
        for remote in &self.giving {
            for agent in remote.port.agents() {
                if !all.iter().any(|(id, _)| *id == agent.0) {
                    all.push(agent);
                }
            }
        }
        all
    }

    /// This hub's own: what is turned off is a setting of the hub.
    fn turned_off(&self) -> Vec<(String, String)> {
        self.own.iter().flat_map(|own| own.turned_off()).collect()
    }

    fn start(&self, start: FolderStart) -> Result<String, String> {
        match split(&start.folder) {
            (folder, Some(entry)) => {
                let remote = self.remote(entry).ok_or("the Турбо of the folder is not known")?;
                let started = remote.port.start(FolderStart { folder: folder.to_string(), ..start })?;
                Ok(qualified(&started, entry))
            }
            (_, None) => self.own.as_ref().ok_or("no folders here")?.start(start),
        }
    }

    fn add(&self, id: &str, text: &str) -> bool {
        self.target(id).is_some_and(|(port, id, _)| port.add(id, text))
    }

    fn can_again(&self, id: &str) -> Result<String, String> {
        let (port, id, _) = self.target(id).ok_or("no such work")?;
        port.can_again(id)
    }

    fn again(&self, id: &str, text: &str, resume: &str) -> Result<(), String> {
        let (port, id, _) = self.target(id).ok_or("no such work")?;
        port.again(id, text, resume)
    }

    fn doing(&self, id: &str) -> Option<FolderDoing> {
        let (port, id, _) = self.target(id)?;
        port.doing(id)
    }

    fn stop(&self, id: &str) -> bool {
        self.target(id).is_some_and(|(port, id, _)| port.stop(id))
    }

    fn nudge(&self, id: &str) -> bool {
        self.target(id).is_some_and(|(port, id, _)| port.nudge(id))
    }

    fn open_signin(&self, id: &str) -> bool {
        self.target(id).is_some_and(|(port, id, _)| port.open_signin(id))
    }

    fn told(&self, id: &str) -> Option<FolderTold> {
        let (port, id, _) = self.target(id)?;
        port.told(id)
    }

    fn dealt(&self, id: &str, n: u32, deal: i64) {
        if let Some((port, id, _)) = self.target(id) {
            port.dealt(id, n, deal);
        }
    }

    /// The listeners are the executor's own, attached once to each side.
    fn listen(&self, _listener: PortListener) {}

    fn cheaper(&self, id: &str) -> Option<String> {
        let (port, id, _) = self.target(id)?;
        port.cheaper(id)
    }

    fn switch_set(&self, id: &str, set: &str) -> Result<(), String> {
        let (port, id, _) = self.target(id).ok_or("no such work")?;
        port.switch_set(id, set)
    }

    fn folder_of(&self, id: &str) -> Option<String> {
        let (port, id, entry) = self.target(id)?;
        let folder = port.folder_of(id)?;
        Some(match entry {
            Some(entry) => qualified(&folder, &entry),
            None => folder,
        })
    }

    fn agent_of(&self, id: &str) -> Option<(String, String)> {
        let (port, id, _) = self.target(id)?;
        port.agent_of(id)
    }

    fn changed_counts(&self, id: &str) -> Vec<(String, u32, u32)> {
        self.target(id).map(|(port, id, _)| port.changed_counts(id)).unwrap_or_default()
    }

    fn has_remote(&self, id: &str) -> bool {
        self.target(id).is_some_and(|(port, id, _)| port.has_remote(id))
    }

    fn again_pushing(&self, id: &str, text: &str) -> Result<(), String> {
        let (port, id, _) = self.target(id).ok_or("no such work")?;
        port.again_pushing(id, text)
    }

    /// A work's changed files, or a folder's: a Турбо's folder by its id there.
    fn changed_files(&self, id: &str) -> Vec<String> {
        self.target(id).map(|(port, id, _)| port.changed_files(id)).unwrap_or_default()
    }

    fn other_names(&self) -> Vec<(String, String)> {
        let mut all: Vec<(String, String)> = self.own.iter().flat_map(|own| own.other_names()).collect();
        for remote in &self.giving {
            all.extend(remote.port.other_names().into_iter().map(|(id, name)| (qualified(&id, &remote.entry), name)));
        }
        all
    }

    fn is_found(&self, folder: &str) -> bool {
        self.folder(folder).is_some_and(|(port, id)| port.is_found(id))
    }

    fn confirm(&self, folder: &str, yes: bool) -> bool {
        self.folder(folder).is_some_and(|(port, id)| port.confirm(id, yes))
    }

    fn seen_places(&self, places: Vec<String>) {
        if let Some(own) = &self.own {
            own.seen_places(places);
        }
    }

    fn system_of(&self, folder: &str) -> Option<String> {
        let (port, id) = self.folder(folder)?;
        port.system_of(id)
    }

    fn remote_of(&self, folder: &str) -> Option<RemoteOf> {
        let (inner, entry) = split(folder);
        let entry = entry?;
        let remote = self.remote(entry)?;
        let system = remote.port.system_of(inner).unwrap_or_else(|| super::system::DUOWAVE.to_string());
        let system = if system == super::system::DUOWAVE { system } else { qualified(&system, entry) };
        Some(RemoteOf { entry: entry.to_string(), folder: inner.to_string(), system })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// A place's works as a test keeps them: its folders, what began and was asked.
    #[derive(Default)]
    struct Place {
        folders: Vec<(String, String)>,
        agents: Vec<(String, String)>,
        system: Option<String>,
        began: Mutex<Vec<FolderStart>>,
        asked: Mutex<Vec<String>>,
    }

    impl WorksPort for Place {
        fn folder_name(&self, folder: &str) -> Option<String> {
            self.folders.iter().find(|(id, _)| id == folder).map(|(_, name)| name.clone())
        }
        fn folders(&self) -> Vec<(String, String)> {
            self.folders.clone()
        }
        fn agents(&self) -> Vec<(String, String)> {
            self.agents.clone()
        }
        fn start(&self, start: FolderStart) -> Result<String, String> {
            let mut began = self.began.lock().unwrap();
            began.push(start);
            Ok(format!("w{}", began.len()))
        }
        fn add(&self, id: &str, text: &str) -> bool {
            self.asked.lock().unwrap().push(format!("add {id} {text}"));
            true
        }
        fn can_again(&self, id: &str) -> Result<String, String> {
            Ok(id.to_string())
        }
        fn again(&self, id: &str, text: &str, _resume: &str) -> Result<(), String> {
            self.asked.lock().unwrap().push(format!("again {id} {text}"));
            Ok(())
        }
        fn doing(&self, _id: &str) -> Option<FolderDoing> {
            Some(FolderDoing::Thinks)
        }
        fn stop(&self, id: &str) -> bool {
            self.asked.lock().unwrap().push(format!("stop {id}"));
            true
        }
        fn nudge(&self, id: &str) -> bool {
            self.asked.lock().unwrap().push(format!("nudge {id}"));
            true
        }
        fn told(&self, id: &str) -> Option<FolderTold> {
            Some(FolderTold { branch: id.to_string(), ..FolderTold::default() })
        }
        fn dealt(&self, id: &str, n: u32, deal: i64) {
            self.asked.lock().unwrap().push(format!("dealt {id} {n} {deal}"));
        }
        fn listen(&self, _listener: PortListener) {}
        fn folder_of(&self, _id: &str) -> Option<String> {
            self.folders.first().map(|(id, _)| id.clone())
        }
        fn system_of(&self, _folder: &str) -> Option<String> {
            self.system.clone()
        }
    }

    fn named(folders: &[(&str, &str)]) -> Vec<(String, String)> {
        folders.iter().map(|(id, name)| (id.to_string(), name.to_string())).collect()
    }

    fn start(folder: &str) -> FolderStart {
        FolderStart {
            folder: folder.into(),
            task: "сделай".into(),
            title: "Работа".into(),
            agent: None,
            model: None,
            resume: "дальше".into(),
            set: None,
            way: None,
        }
    }

    #[test]
    fn the_works_go_where_their_folder_is_and_a_name_two_places_share_is_told_apart() {
        let own = Arc::new(Place {
            folders: named(&[("sayt", "Сайт"), ("bot", "Бот")]),
            agents: named(&[("claude-code", "Claude Code")]),
            ..Place::default()
        });
        let mac = Arc::new(Place {
            folders: named(&[("sayt", "Сайт"), ("blog", "Блог")]),
            agents: named(&[("claude-code", "Claude Code"), ("droid", "Droid")]),
            system: Some("bb".into()),
            ..Place::default()
        });
        let turbo = RemotePort { entry: "mac-1".into(), name: "Мак".into(), port: mac.clone() };
        let routed = Routed { own: Some(own.clone()), known: vec![turbo.clone()], giving: vec![turbo] };
        assert_eq!(
            routed.folders(),
            named(&[("sayt", "Сайт"), ("bot", "Бот"), ("sayt@mac-1", "Сайт (Мак)"), ("blog@mac-1", "Блог")])
        );
        assert_eq!(routed.folder_name("blog@mac-1").as_deref(), Some("Блог"));
        assert_eq!(routed.agents().len(), 2, "Claude Code once, Droid of the Турбо");
        // A work in the Турбо's folder begins there, by its folder's id there; its target is the Турбо's.
        assert_eq!(routed.start(start("blog@mac-1")).unwrap(), "w1@mac-1");
        assert_eq!(mac.began.lock().unwrap()[0].folder, "blog");
        assert_eq!(routed.start(start("bot")).unwrap(), "w1");
        assert_eq!(own.began.lock().unwrap()[0].folder, "bot");
        // Its verbs go there by its target, without the entry.
        assert!(routed.add("w1@mac-1", "и футер") && routed.stop("w1@mac-1") && routed.nudge("w1@mac-1"));
        routed.dealt("w1@mac-1", 2, 7);
        assert_eq!(*mac.asked.lock().unwrap(), ["add w1 и футер", "stop w1", "nudge w1", "dealt w1 2 7"]);
        assert_eq!(routed.told("w1@mac-1").unwrap().branch, "w1");
        assert_eq!(routed.folder_of("w1@mac-1").as_deref(), Some("sayt@mac-1"));
        assert_eq!(routed.folder_of("w1").as_deref(), Some("sayt"));
        assert!(routed.told("w1@pi-2").is_none(), "an unknown Турбо has no works");
        // Who does a Турбо's folder's works: its own setup there.
        let remote = routed.remote_of("blog@mac-1").unwrap();
        assert_eq!(
            (remote.entry.as_str(), remote.folder.as_str(), remote.system.as_str()),
            ("mac-1", "blog", "bb@mac-1")
        );
        assert!(routed.remote_of("bot").is_none());
    }

    #[test]
    fn a_hub_without_folders_offers_only_the_turbos_and_one_away_keeps_its_works_followed() {
        let mac = Arc::new(Place { folders: named(&[("sayt", "Сайт")]), ..Place::default() });
        let turbo = RemotePort { entry: "mac-1".into(), name: "Мак".into(), port: mac };
        let routed = Routed { own: None, known: vec![turbo.clone()], giving: vec![turbo.clone()] };
        assert_eq!(routed.folders(), named(&[("sayt@mac-1", "Сайт")]), "no clash, the plain name");
        assert_eq!(routed.remote_of("sayt@mac-1").unwrap().system, "duowave");
        assert!(routed.start(start("sayt")).is_err(), "no folder of its own");
        let away = Routed { own: None, known: vec![turbo], giving: Vec::new() };
        assert!(away.folders().is_empty());
        assert_eq!(away.doing("w3@mac-1"), Some(FolderDoing::Thinks));
        assert_eq!(split("w1@mac-1"), ("w1", Some("mac-1")));
        assert_eq!(split("w1"), ("w1", None));
        assert_eq!(split("@mac"), ("@mac", None));
    }
}
