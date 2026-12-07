//! Who gets a work (docs/plans/work-systems.md, «Who gets a work», owner decision 8): a plain task goes by the setup,
//! as a default browser does; a system's name in the phrase is the exception, for one work. The order: named in the
//! phrase; the work folder's own system; the home's default; ours (`duowave`). Nothing is guessed from the task's
//! content.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::core::settings::{SettingDefinition, SettingScope};
use crate::talk::system::DUOWAVE;

/// The setup: the home's default system and a folder's own, by the folder's id.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkSystemsSetup {
    /// The home's default; none — ours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: BTreeMap<String, String>,
    /// «Кто строит» (docs/plans/widgets-apps.md, §10): the builder picked for things; none — «Автоматически».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builds: Option<String>,
    /// The answer to «Что поручать …?» per builder: all apps or only big ones; a builder not here builds only when
    /// named.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub build_modes: BTreeMap<String, BuildMode>,
    /// «Сколько строек сразу» per builder, 1 to 4; a builder not here has one. The Workshop's own is not kept here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub build_places: BTreeMap<String, u8>,
    /// The builder picked that went away: said once at the next build, then cleared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builds_gone: Option<GoneBuilder>,
}

/// What a builder is given when nobody names one (`build_modes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BuildMode {
    /// «Все приложения».
    All,
    /// «Только большие»: an app, a service, a desk.
    Big,
}

/// A picked builder that is gone, by its id and its last title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoneBuilder {
    pub id: String,
    pub title: String,
}

/// The Workshop's own builder: always there, last in the automatic order.
pub const WORKSHOP_BUILDER: &str = "workshop";
/// The built-in «Агент» as a builder: a stable id, its link's system id changes as it reconnects.
pub const AGENT_BUILDER: &str = "agent";
/// The most builds a builder takes at once.
pub const PLACES_MOST: u8 = 4;

/// What a builder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BuilderKind {
    Workshop,
    Agent,
    Harness,
    System,
}

/// A builder now: its id, title, the names it is said by (its system's id too), what it is, whether it takes a build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuilderNow {
    pub id: String,
    pub title: String,
    pub names: Vec<String>,
    pub kind: BuilderKind,
    pub ready: bool,
    pub why: Option<String>,
}

/// The builders in the automatic order, the Workshop last. `loaded`: every source has answered; until then nothing
/// that left the list is reset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildersNow {
    pub loaded: bool,
    pub list: Vec<BuilderNow>,
}

impl BuildersNow {
    pub fn get(&self, id: &str) -> Option<&BuilderNow> {
        self.list.iter().find(|builder| builder.id == id)
    }
}

/// Why a build went to its builder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildWhy {
    Named,
    Project,
    Setting,
    Auto,
}

impl BuildWhy {
    pub fn as_str(self) -> &'static str {
        match self {
            BuildWhy::Named => "named",
            BuildWhy::Project => "project",
            BuildWhy::Setting => "setting",
            BuildWhy::Auto => "auto",
        }
    }
}

/// Where a build goes: it starts with a builder, waits for one bound to it, or waits in the queue for whoever frees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildTo {
    Start(String, BuildWhy),
    Wait(String, BuildWhy),
    Queue,
}

/// How many builds a builder other than the Workshop takes at once: its setting, 1 when none, 1 to 4.
pub fn places_of(setup: &WorkSystemsSetup, builder: &str) -> usize {
    usize::from(setup.build_places.get(builder).copied().unwrap_or(1).clamp(1, PLACES_MOST))
}

/// Whether a build of this shape is big: an app, a service, a desk, or a widget of a desk's set.
pub fn is_big(shape: Option<&str>, in_set: bool) -> bool {
    in_set || matches!(shape, Some("app" | "service" | "desk"))
}

/// Who builds a thing (docs/plans/widgets-apps.md, §10). `builders` are the builders now in the automatic order, the
/// Workshop last, each with whether it is free (ready and a place left). The name said, the project's own system and
/// the builder picked bind the build to their builder: it starts there, or waits for it. Else the first free builder
/// that takes it: the Workshop always, one with «Все приложения», one with «Только большие» for a big build. None
/// free: the queue.
pub fn who_builds(
    setup: &WorkSystemsSetup,
    named: Option<&str>,
    project: Option<&str>,
    big: bool,
    builders: &[(&str, bool)],
) -> BuildTo {
    let known = |id: &str| builders.iter().find(|(known, _)| *known == id).map(|(_, free)| *free);
    let bound = [(named, BuildWhy::Named), (project, BuildWhy::Project), (setup.builds.as_deref(), BuildWhy::Setting)];
    for (id, why) in bound {
        let Some(id) = id else { continue };
        match known(id) {
            Some(true) => return BuildTo::Start(id.to_string(), why),
            Some(false) => return BuildTo::Wait(id.to_string(), why),
            None => continue,
        }
    }
    for (id, free) in builders {
        if !free {
            continue;
        }
        let takes = *id == WORKSHOP_BUILDER
            || match setup.build_modes.get(*id) {
                Some(BuildMode::All) => true,
                Some(BuildMode::Big) => big,
                None => false,
            };
        if takes {
            return BuildTo::Start(id.to_string(), BuildWhy::Auto);
        }
    }
    BuildTo::Queue
}

/// Who gets the works: the home's default and the folders' own. Travels with the settings package.
pub const WORK_SYSTEMS: SettingDefinition<WorkSystemsSetup> = SettingDefinition {
    key: "work_systems",
    scope: SettingScope::Global,
    description: "Кому поручать работы",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// The system for a work: the one named, else the folder's, else the home's, else ours.
pub fn who_gets<'a>(setup: &'a WorkSystemsSetup, named: Option<&'a str>, folder: Option<&str>) -> &'a str {
    named
        .or_else(|| folder.and_then(|folder| setup.folders.get(folder)).map(String::as_str))
        .or(setup.default.as_deref())
        .unwrap_or(DUOWAVE)
}

/// The answer to «Что поручать …?» when a system is connected (D8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assign {
    /// «Все работы»: the home's default.
    All,
    /// «Работы в его проектах»: the system of these work folders (its places).
    Places(Vec<String>),
    /// «Только когда назову»: the defaults are not its.
    Named,
}

impl Assign {
    pub fn parse(mode: &str, folders: Vec<String>) -> Option<Assign> {
        match mode {
            "all" => Some(Assign::All),
            "places" => Some(Assign::Places(folders)),
            "named" => Some(Assign::Named),
            _ => None,
        }
    }
}

/// The setup with a system's answer taken: what was the system's before goes, what is asked comes.
pub fn assign(setup: &mut WorkSystemsSetup, system: &str, assign: &Assign) {
    if setup.default.as_deref() == Some(system) {
        setup.default = None;
    }
    setup.folders.retain(|_, own| own != system);
    match assign {
        Assign::All => setup.default = (system != DUOWAVE).then(|| system.to_string()),
        Assign::Places(folders) => {
            for folder in folders {
                setup.folders.insert(folder.clone(), system.to_string());
            }
        }
        Assign::Named => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_goes_by_the_name_the_project_the_pick_then_the_first_free() {
        let mut setup = WorkSystemsSetup::default();
        let all = [("codex", true), (WORKSHOP_BUILDER, true)];
        // Nobody answered «Что поручать?»: only the Workshop builds by itself.
        assert_eq!(who_builds(&setup, None, None, true, &all), BuildTo::Start("workshop".into(), BuildWhy::Auto));
        setup.build_modes.insert("codex".into(), BuildMode::Big);
        assert_eq!(who_builds(&setup, None, None, false, &all), BuildTo::Start("workshop".into(), BuildWhy::Auto));
        assert_eq!(who_builds(&setup, None, None, true, &all), BuildTo::Start("codex".into(), BuildWhy::Auto));
        setup.build_modes.insert("codex".into(), BuildMode::All);
        let busy = [("codex", false), (WORKSHOP_BUILDER, true)];
        assert_eq!(who_builds(&setup, None, None, false, &busy), BuildTo::Start("workshop".into(), BuildWhy::Auto));
        assert_eq!(
            who_builds(&setup, None, None, false, &[("codex", false), (WORKSHOP_BUILDER, false)]),
            BuildTo::Queue
        );
        // A name binds: it waits for a busy one while the Workshop is free.
        assert_eq!(
            who_builds(&setup, Some("codex"), None, false, &busy),
            BuildTo::Wait("codex".into(), BuildWhy::Named)
        );
        assert_eq!(
            who_builds(&setup, Some("workshop"), Some("codex"), false, &all),
            BuildTo::Start("workshop".into(), BuildWhy::Named)
        );
        // The project's own system, then the pick; a project system that is not a builder is skipped.
        setup.builds = Some("codex".into());
        assert_eq!(
            who_builds(&setup, None, Some("bb"), false, &all),
            BuildTo::Start("codex".into(), BuildWhy::Setting)
        );
        assert_eq!(
            who_builds(&setup, None, Some("workshop"), false, &all),
            BuildTo::Start("workshop".into(), BuildWhy::Project)
        );
        assert_eq!(who_builds(&setup, None, None, false, &busy), BuildTo::Wait("codex".into(), BuildWhy::Setting));
    }

    #[test]
    fn places_and_size() {
        let mut setup = WorkSystemsSetup::default();
        assert_eq!(places_of(&setup, "codex"), 1);
        setup.build_places.insert("codex".into(), 9);
        assert_eq!(places_of(&setup, "codex"), 4);
        assert!(is_big(Some("app"), false) && is_big(Some("desk"), false) && is_big(Some("widget"), true));
        assert!(!is_big(Some("widget"), false) && !is_big(None, false));
    }

    #[test]
    fn the_name_said_goes_over_the_folder_over_the_home_over_ours() {
        let mut setup = WorkSystemsSetup::default();
        assert_eq!(who_gets(&setup, None, Some("site")), DUOWAVE);
        assign(&mut setup, "bb", &Assign::All);
        assert_eq!(who_gets(&setup, None, Some("site")), "bb");
        assign(&mut setup, "t3code", &Assign::Places(vec!["site".into()]));
        assert_eq!(who_gets(&setup, None, Some("site")), "t3code");
        assert_eq!(who_gets(&setup, None, Some("blog")), "bb");
        assert_eq!(who_gets(&setup, Some("claude-code"), Some("site")), "claude-code");
        // «Только когда назову»: its defaults go.
        assign(&mut setup, "bb", &Assign::Named);
        assert_eq!(who_gets(&setup, None, Some("blog")), DUOWAVE);
        assign(&mut setup, "t3code", &Assign::Named);
        assert_eq!(setup, WorkSystemsSetup::default());
    }
}
