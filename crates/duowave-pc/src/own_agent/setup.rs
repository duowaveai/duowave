//! What this computer lacks before its machine can run, as steps a person does once (docs/plans/own-agent/
//! agent-on-windows-linux.md, stage 1): WSL and a restart on Windows, the processor's virtualization, the right to use
//! it on Linux. The card shows a step's words and, where the system has an installer of its own, its button.
//!
//! Which steps a kind of machine needs is the kind's answer (machine.rs, `Backend::standing`). Here is how each is
//! read from the system, and how the system's installer is started. The reading is apart from the asking, so the tests
//! read canned answers on any system.

use serde::Serialize;

/// Where a kind of machine stands on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// It can run.
    Ready,
    /// The person does these first, in this order.
    Steps(Vec<Lack>),
    /// Not here, and why.
    No(String),
}

impl Standing {
    pub fn is_ready(&self) -> bool {
        *self == Standing::Ready
    }

    /// Why it cannot run now, in words; none when it can.
    pub fn why(&self) -> Option<String> {
        match self {
            Standing::Ready => None,
            Standing::Steps(steps) => steps.first().map(|step| step.words()),
            Standing::No(why) => Some(why.clone()),
        }
    }

    pub fn steps(&self) -> &[Lack] {
        match self {
            Standing::Steps(steps) => steps,
            _ => &[],
        }
    }
}

/// One thing the computer lacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lack {
    /// Windows has no WSL, or its part for virtual machines is off.
    WslMissing,
    /// WSL here is older than its containers.
    WslOld,
    /// WSL was installed, and Windows waits for a restart.
    Restart,
    /// The processor's virtualization is off.
    VirtualizationOff,
    /// The person may not open /dev/kvm.
    NoRight,
    /// An organisation's rules forbid WSL containers.
    Forbidden,
}

/// What gives a person on Linux the right to the virtualization.
const GIVE_RIGHT: &str = "sudo usermod -aG kvm $USER";

impl Lack {
    pub const ALL: [Lack; 6] =
        [Lack::WslMissing, Lack::WslOld, Lack::Restart, Lack::VirtualizationOff, Lack::NoRight, Lack::Forbidden];

    pub fn id(self) -> &'static str {
        match self {
            Lack::WslMissing => "wsl-install",
            Lack::WslOld => "wsl-update",
            Lack::Restart => "restart",
            Lack::VirtualizationOff => "virtualization",
            Lack::NoRight => "kvm-group",
            Lack::Forbidden => "forbidden",
        }
    }

    pub fn words(self) -> String {
        match self {
            Lack::WslMissing => crate::tr!(own_agent::step_wsl_missing),
            Lack::WslOld => crate::tr!(own_agent::step_wsl_old),
            Lack::Restart => crate::tr!(own_agent::step_restart),
            Lack::VirtualizationOff => crate::tr!(own_agent::step_virtualization),
            Lack::NoRight => crate::tr!(own_agent::step_no_right),
            Lack::Forbidden => crate::tr!(own_agent::step_forbidden),
        }
    }

    /// The button that starts the system's own installer.
    fn button(self) -> Option<String> {
        match self {
            Lack::WslMissing => Some(crate::tr!(own_agent::button_wsl_install)),
            Lack::WslOld => Some(crate::tr!(own_agent::button_wsl_update)),
            _ => None,
        }
    }

    /// The command the person runs themselves.
    fn command(self) -> Option<&'static str> {
        (self == Lack::NoRight).then_some(GIVE_RIGHT)
    }

    /// What the system's installer is started with.
    pub fn installer(self) -> Option<&'static [&'static str]> {
        match self {
            // No Linux of the person's own is put in with it.
            Lack::WslMissing => Some(&["--install", "--no-distribution"]),
            Lack::WslOld => Some(&["--update"]),
            _ => None,
        }
    }

    /// The step as the panel reads it. `running`: its installer is at work.
    pub fn view(self, running: bool) -> StepView {
        StepView {
            id: self.id(),
            text: self.words(),
            button: self.button(),
            command: self.command().map(str::to_string),
            running,
        }
    }
}

/// `GET /api/v1/own-agent`, `setup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    pub id: &'static str,
    pub text: String,
    /// Its button: `POST /api/v1/own-agent/setup {"step": id}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button: Option<String>,
    /// A command to copy into a terminal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub running: bool,
}

/// How /dev/kvm answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum Kvm {
    Works,
    NotThere,
    Refused,
}

/// What a computer with Linux lacks, by that answer.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn of_kvm(kvm: Kvm) -> Standing {
    match kvm {
        Kvm::Works => Standing::Ready,
        Kvm::NotThere => Standing::Steps(vec![Lack::VirtualizationOff]),
        Kvm::Refused => Standing::Steps(vec![Lack::NoRight]),
    }
}

/// /dev/kvm opened and asked its version.
#[cfg(target_os = "linux")]
pub fn kvm() -> Kvm {
    use std::os::fd::AsRawFd;
    /// KVM_GET_API_VERSION, and the one answer there has been since 2007.
    const API_VERSION: libc::c_ulong = 0xAE00;
    match std::fs::OpenOptions::new().read(true).write(true).open("/dev/kvm") {
        // SAFETY: the open device; the call takes no argument.
        Ok(device) if unsafe { libc::ioctl(device.as_raw_fd(), API_VERSION as _, 0) } == 12 => Kvm::Works,
        Ok(_) => Kvm::NotThere,
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => Kvm::Refused,
        Err(_) => Kvm::NotThere,
    }
}

/// What Windows and the WSL container kit said (wslc_sys.rs asks them).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct WindowsSaid {
    /// The processor is ARM.
    pub arm: bool,
    /// The processor's virtualization is on, or Windows itself already runs on it.
    pub virtualization: bool,
    /// Windows's part «Virtual Machine Platform» is not there.
    pub no_platform: bool,
    /// The WSL package is not there.
    pub no_package: bool,
    /// WSL is there and older than its containers.
    pub old_package: bool,
    /// WSL is newer than the kit in this DuoWave.
    pub old_kit: bool,
    /// An organisation's rules forbid it.
    pub forbidden: bool,
    /// The installer has run and Windows was not restarted since.
    pub installed_since_start: bool,
    /// The kit's library is not beside the program, or it did not answer.
    pub no_kit: bool,
}

/// Windows and the kit asked, now.
#[cfg(windows)]
pub fn windows(installed_since_start: bool) -> WindowsSaid {
    let mut said = WindowsSaid {
        arm: super::release::this_arch() != "x86_64",
        virtualization: super::wslc_sys::virtualization_on(),
        installed_since_start,
        ..Default::default()
    };
    match super::wslc_sys::Kit::load() {
        Ok(kit) => kit.missing(&mut said),
        Err(why) => {
            tracing::warn!(target: "own_agent", "the WSL container kit is not here: {why}");
            said.no_kit = true;
        }
    }
    said
}

/// What a computer with Windows lacks for a WSL container session.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn of_windows(said: WindowsSaid) -> Standing {
    if said.arm {
        return Standing::No(crate::tr!(own_agent::no_agent_on_arm));
    }
    if said.no_kit {
        return Standing::No(crate::tr!(own_agent::built_in_agent_is));
    }
    if said.forbidden {
        return Standing::Steps(vec![Lack::Forbidden]);
    }
    if said.old_kit {
        return Standing::No(crate::tr!(own_agent::update_duowave_for_wsl));
    }
    if !said.virtualization {
        return Standing::Steps(vec![Lack::VirtualizationOff]);
    }
    if said.no_platform && said.installed_since_start {
        return Standing::Steps(vec![Lack::Restart]);
    }
    if said.no_platform || said.no_package {
        return Standing::Steps(vec![Lack::WslMissing]);
    }
    if said.old_package {
        return Standing::Steps(vec![Lack::WslOld]);
    }
    Standing::Ready
}

/// A step by its id.
pub fn by_id(id: &str) -> Option<Lack> {
    Lack::ALL.into_iter().find(|step| step.id() == id)
}

/// The mark an installer leaves: when this system had started then. The same start is one the person has not restarted
/// since.
pub fn leave_mark(mark: &std::path::Path) {
    if let Err(error) = std::fs::write(mark, started_at().to_string()) {
        tracing::warn!(target: "own_agent", "{}: {error}", mark.display());
    }
}

/// Whether an installer ran since this system started. A mark from before a restart goes.
pub fn installed_since_start(mark: &std::path::Path) -> bool {
    /// The start is reckoned from the clock, which may be set in between.
    const NEAR: u64 = 120;
    let Some(then) = std::fs::read_to_string(mark).ok().and_then(|text| text.trim().parse::<u64>().ok()) else {
        return false;
    };
    let same = then.abs_diff(started_at()) < NEAR;
    if !same {
        let _ = std::fs::remove_file(mark);
    }
    same
}

#[cfg(windows)]
use super::wslc_sys::started_at;

/// Only Windows has a step that waits for a restart.
#[cfg(not(windows))]
fn started_at() -> u64 {
    0
}

/// The step's installer: Windows's own `wsl.exe`, with the administrator's prompt. It is Microsoft's signed program, so
/// the prompt names Microsoft. Waits until it has ended; Err when the person refused or it failed.
#[cfg(windows)]
pub fn install(step: Lack) -> Result<(), String> {
    let arguments = step.installer().ok_or("this step has no installer")?;
    super::wslc_sys::elevated("wsl.exe", &arguments.join(" "))
}

#[cfg(not(windows))]
pub fn install(_step: Lack) -> Result<(), String> {
    Err("no installer for this system".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linux_computer_says_what_its_kvm_answers() {
        assert_eq!(of_kvm(Kvm::Works), Standing::Ready);
        assert_eq!(of_kvm(Kvm::NotThere).steps(), [Lack::VirtualizationOff]);
        let refused = of_kvm(Kvm::Refused);
        assert_eq!(refused.steps(), [Lack::NoRight]);
        assert_eq!(refused.why(), Some(Lack::NoRight.words()));
        let view = Lack::NoRight.view(false);
        assert_eq!((view.command.as_deref(), view.button), (Some(GIVE_RIGHT), None));
    }

    #[test]
    fn a_windows_computer_goes_from_step_to_step() {
        let whole = WindowsSaid { virtualization: true, ..Default::default() };
        assert_eq!(of_windows(whole), Standing::Ready);
        let bare = WindowsSaid { no_platform: true, no_package: true, ..whole };
        assert_eq!(of_windows(bare).steps(), [Lack::WslMissing]);
        assert_eq!(of_windows(WindowsSaid { no_package: true, ..whole }).steps(), [Lack::WslMissing]);
        // Installed, and Windows turns its part on at the next start.
        let installed = WindowsSaid { no_platform: true, installed_since_start: true, ..whole };
        assert_eq!(of_windows(installed).steps(), [Lack::Restart]);
        // The mark of an installer that ran does not hide a WSL that works.
        assert_eq!(of_windows(WindowsSaid { installed_since_start: true, ..whole }), Standing::Ready);
        assert_eq!(of_windows(WindowsSaid { old_package: true, ..whole }).steps(), [Lack::WslOld]);
        assert_eq!(
            of_windows(WindowsSaid { virtualization: false, no_package: true, ..whole }).steps(),
            [Lack::VirtualizationOff]
        );
        assert_eq!(of_windows(WindowsSaid { forbidden: true, ..bare }).steps(), [Lack::Forbidden]);
        for never in [
            WindowsSaid { arm: true, ..whole },
            WindowsSaid { old_kit: true, ..whole },
            WindowsSaid { no_kit: true, ..whole },
        ] {
            assert!(matches!(of_windows(never), Standing::No(why) if !why.is_empty()), "{never:?}");
        }
    }

    #[test]
    fn an_installers_mark_stands_until_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("setup-restart");
        assert!(!installed_since_start(&mark));
        leave_mark(&mark);
        assert!(installed_since_start(&mark));
        std::fs::write(&mark, (started_at() + 100_000).to_string()).unwrap();
        assert!(!installed_since_start(&mark), "another start");
        assert!(!mark.exists());
        assert_eq!(by_id("wsl-install"), Some(Lack::WslMissing));
        assert_eq!(by_id("anything"), None);
    }

    #[test]
    fn a_step_has_a_button_when_the_system_has_an_installer() {
        for step in Lack::ALL {
            let view = step.view(false);
            assert!(!view.text.is_empty());
            assert_eq!(view.button.is_some(), step.installer().is_some(), "{}", view.id);
        }
    }
}
