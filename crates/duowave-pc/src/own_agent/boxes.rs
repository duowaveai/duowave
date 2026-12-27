//! The built-in agent's boxes (docs/plans/own-agent/light-box-build.md, stage 2): one descriptor each, and nothing
//! else names a box. A new box is an image folder in agent-box/ and one descriptor here.
//!
//! - **hermes**: Hermes, the default. Its folders stay where the first built-in agent put them (`agent/box`,
//!   `agent/machine`, `agent/hermes/home`): no move, no migration.
//! - **light**: FreeHand behind a small door (agent-box/light): smaller, commands only, no approvals, and it reads its
//!   MCP list at each call. It works well only with a strong cloud model.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::release::{BoxFile, Form};
use crate::core::settings::{SettingDefinition, SettingScope};

/// One box.
#[derive(Debug, PartialEq, Eq)]
pub struct BoxKind {
    /// `hermes`, `light`: the folder in agent-box/, the release's tag and the setting's value.
    pub id: &'static str,
    /// The agent inside, for the logs and the panel.
    pub agent: &'static str,
    /// The agent's version in this build's box (agent-box/<id>/Dockerfile, `AGENT_VERSION`).
    pub agent_version: &'static str,
    /// The box's number this build runs (agent-box/<id>/VERSION).
    pub number: &'static str,
    /// The release's files of that number, one per processor; none until it is released.
    pub files: &'static [BoxFile],
    /// The same number as a container image, one per processor (a WSL container session takes this form); none until
    /// it is released.
    pub images: &'static [BoxFile],
    /// The first number whose kernel knows libkrun's devices (agent-box/kernel): an older one does not start there.
    pub krun_from: u32,
    /// RAM given to its machine, in MB.
    pub ram_mb: u64,
    /// What it takes on the disk when its release is not known yet, in MB.
    pub disk_mb: u64,
    /// Under `DATA_DIR/agent`: its unpacked boxes (`<folder>/<number>`), the disk its machine runs on, its home
    /// (shared with the machine as `hermes-home`, /opt/data inside), and what «Удалить» without its notes takes.
    pub boxes: &'static str,
    pub machine: &'static str,
    pub home: &'static str,
    pub notes: &'static str,
    /// Where DuoWave's cards skill goes in its home (config.rs, `CARDS_SKILL`); «Рецепты» go in the folder beside it.
    pub skill: &'static str,
    /// Its agent asks DuoWave before a dangerous command (Hermes's approvals); the light box does not (D1).
    pub approvals: bool,
    /// Its agent reads DuoWave's servers only at its start, so it restarts when they change (Hermes).
    pub restarts_for_servers: bool,
    /// It works well only with a strong cloud model: the panel says so before the choice.
    pub needs_strong_model: bool,
    /// What its tasks' note adds for its agent, in English as the rest of the note; empty — nothing.
    pub note: &'static str,
}

/// Hermes's box: the release `agent-box-<n>`.
pub const HERMES: BoxKind = BoxKind {
    id: "hermes",
    agent: "Hermes",
    agent_version: "0.23.5",
    number: "3",
    // The files of `agent-box-3` (agent-box/README.md, «Release»; built 24.12.2026). Of its images only
    // x86_64's is here: Windows on ARM is not offered the agent.
    files: &[
        BoxFile {
            arch: "aarch64",
            size: 881_643_520,
            sha256: "8d1bf3edb5a453a19865bd169f684608ea21ffa3e171a3b282573ab4eacc812c",
        },
        BoxFile {
            arch: "x86_64",
            size: 888_944_640,
            sha256: "6f40ec42eed4d5b3aab57b756b780a094c25385b9e974d2e5a6d5a9b629912dc",
        },
    ],
    images: &[BoxFile {
        arch: "x86_64",
        size: 924_846_080,
        sha256: "390538d19bb81dd8f3efe831b4d7e6342f6d6540ca75e8485385999302aa79a4",
    }],
    krun_from: 3,
    // The Mac keeps every page the machine once touched (the balloon gives nothing back), so this is what the agent
    // can take from it at most; Hermes with its browser peaked under 1.5 GB (docs/plans/own-agent/hermes-slim.md).
    ram_mb: 2048,
    disk_mb: 3600,
    boxes: "box",
    machine: "machine",
    home: "hermes/home",
    notes: "hermes",
    skill: "skills/duowave/duowave-cards/SKILL.md",
    approvals: true,
    restarts_for_servers: true,
    needs_strong_model: false,
    note: "",
};

/// The light box: the release `agent-box-light-<n>` (D3). The trial's peak was 367 MB (D4: 700 MB for now).
pub const LIGHT: BoxKind = BoxKind {
    id: "light",
    agent: "FreeHand",
    agent_version: "freehand-024c3fa4",
    number: "3",
    // The files of `agent-box-light-3` (agent-box/README.md, «Release»; built 26.12.2026), its images as above.
    files: &[
        BoxFile {
            arch: "aarch64",
            size: 286_842_880,
            sha256: "8a0ef0be74de955c28c9e96844a1de85291b13cb2e281c5291032aceac062f9c",
        },
        BoxFile {
            arch: "x86_64",
            size: 266_260_480,
            sha256: "2e9fd68982a707a6da523dd7a90f85b3d3e954ed4fec07ca2b991a7f52d682e5",
        },
    ],
    images: &[BoxFile {
        arch: "x86_64",
        size: 252_610_560,
        sha256: "642e744ec1277ae4c66e50002137217749c045a93f5cd7dd6d92c987fd77ea38",
    }],
    krun_from: 2,
    ram_mb: 700,
    disk_mb: 1000,
    boxes: "light/box",
    machine: "light/machine",
    home: "light/home",
    notes: "light/home",
    skill: ".freehand/skills/duowave-cards/SKILL.md",
    approvals: false,
    restarts_for_servers: false,
    needs_strong_model: true,
    note: "Your machine is a small Debian with Python and ffmpeg: install what else a task needs yourself (apt-get, \
           pip). What you install goes when DuoWave updates the machine, while your home stays: keep your own tools in ~/.local and \
           note there what you installed.",
};

/// Every box, the default first.
pub const ALL: [&BoxKind; 2] = [&HERMES, &LIGHT];

/// A box by its id.
pub fn by_id(id: &str) -> Option<&'static BoxKind> {
    ALL.into_iter().find(|kind| kind.id == id)
}

/// The box the person chose, as stored: Hermes's unless another this build knows is chosen.
pub fn chosen(settings: &crate::settings::SettingsService) -> &'static BoxKind {
    settings.get(&OWN_AGENT_BOX, None).and_then(|id| by_id(&id)).unwrap_or(&HERMES)
}

/// Which box the person chose: `hermes` by default. A box this build does not know reads as the default.
pub const OWN_AGENT_BOX: SettingDefinition<String> = SettingDefinition {
    key: "own_agent_box",
    scope: SettingScope::Global,
    description: "Машина встроенного агента",
    sensitive: false,
    parse: |value| value.as_str().map(str::to_string),
};

impl BoxKind {
    /// Its unpacked boxes: `<agent>/<boxes>/<number>`.
    pub fn boxes_in(&self, agent: &Path) -> PathBuf {
        agent.join(self.boxes)
    }
    pub fn machine_in(&self, agent: &Path) -> PathBuf {
        agent.join(self.machine)
    }
    pub fn home_in(&self, agent: &Path) -> PathBuf {
        agent.join(self.home)
    }

    /// The release's file of this form for this computer, when there is one.
    pub fn file_here(&self, form: Form) -> Option<&'static BoxFile> {
        let files = match form {
            Form::Disk => self.files,
            Form::Image => self.images,
        };
        files.iter().find(|file| file.arch == super::release::this_arch())
    }

    /// What it takes on the disk: the release's file, unpacked; the descriptor's guess before its release.
    pub fn disk_mb_here(&self, form: Form) -> u64 {
        self.file_here(form).map(|file| file.size * 4 / (1024 * 1024)).unwrap_or(self.disk_mb)
    }
}

/// A box as the panel shows it for the choice (`GET /api/v1/own-agent`, `boxes`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoxView {
    pub id: String,
    pub agent: String,
    pub version: String,
    /// The download, in MB; 0 when there is no file for this computer.
    pub download_mb: u64,
    pub disk_mb: u64,
    pub ram_mb: u64,
    /// Its files are on this computer: switching to it downloads nothing.
    pub downloaded: bool,
    /// A file for it: released for this computer, or built here (AGENT_BOX_FILE).
    pub available: bool,
    pub needs_strong_model: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_box_has_its_own_folders_and_hermes_keeps_its_old_ones() {
        assert_eq!(ALL[0], &HERMES, "the default first");
        assert_eq!((HERMES.boxes, HERMES.machine, HERMES.home), ("box", "machine", "hermes/home"));
        for (at, one) in ALL.iter().enumerate() {
            assert_eq!(by_id(one.id), Some(*one));
            for other in &ALL[at + 1..] {
                assert_ne!(one.id, other.id);
                for folder in [one.boxes, one.machine, one.home] {
                    for theirs in [other.boxes, other.machine, other.home] {
                        assert!(
                            !folder.starts_with(theirs) && !theirs.starts_with(folder),
                            "{folder} and {theirs} overlap"
                        );
                    }
                }
            }
            assert!(one.home.starts_with(one.notes), "the notes «Удалить» takes hold its home");
            assert!(one.ram_mb >= 512 && one.number.parse::<u32>().is_ok());
        }
        assert_eq!(by_id("other"), None);
    }

    #[test]
    fn the_light_box_is_small_and_runs_without_approvals() {
        assert_eq!(LIGHT.ram_mb, 700);
        const { assert!(!LIGHT.approvals && !LIGHT.restarts_for_servers && LIGHT.needs_strong_model) };
        const { assert!(HERMES.approvals && HERMES.restarts_for_servers && !HERMES.needs_strong_model) };
    }
}
