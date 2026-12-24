//! The machine's worker (docs/plans/own-agent/agent-on-windows-linux.md, stage 2): this same program started with
//! `--agent-machine <file>`. It reads what the machine is made of (machine_krun.rs, `MachineSpec`), puts its fence on
//! (fence_linux.rs), says so in one line, and becomes the machine: libkrun never gives the process back. Its exit is
//! the machine's switch-off.
//!
//! Checked for first thing in `main`, before a thread starts: the fence holds a process of one thread.
//!
//! On a Mac it runs too, through Apple's hypervisor, for trying the machine without a Linux computer
//! (AGENT_MACHINE=krun in a build with the feature `agent-machine`, signed with com.apple.security.hypervisor). There
//! it has no fence, so it is no way for people.

use std::fs::File;
use std::io::Write;
use std::os::fd::AsFd;
use std::path::Path;

use krun::DeviceManager as _;
use krun::{
    BalloonDevice, BlockDevice, ConsoleDevice, DiskFormat, FsDevice, KernelFormat, MmioDeviceManager, Payload,
    PermissionSemantics, RngDevice, TermSize, TsiFlags, VmmBuilder, VsockDevice,
};

use super::machine_krun::{socket, MachineSpec, Said, DUOWAVE_CALLS, MACHINE_CALLS};

/// The machine's own number on its line; 2 is this computer's.
const CID: u64 = 3;
/// What the machine keeps of a shared folder's names and sizes: a file DuoWave wrote is seen inside within a second.
const CACHE_MS: u32 = 1000;

/// Becomes the machine in `file`; the exit code when it did not.
pub fn run(file: &Path) -> i32 {
    match machine(file) {
        Ok(()) => 0,
        Err(why) => {
            // The last line of the worker's log is what DuoWave says to the person.
            eprintln!("{why}");
            1
        }
    }
}

fn machine(file: &Path) -> Result<(), String> {
    let text = std::fs::read(file).map_err(|error| format!("{}: {error}", file.display()))?;
    let spec: MachineSpec = serde_json::from_slice(&text).map_err(|error| format!("{}: {error}", file.display()))?;
    // Opened before the fence: it is outside of what the machine's worker sees after.
    let console = File::create(&spec.console).map_err(|error| format!("{}: {error}", spec.console.display()))?;
    #[cfg(target_os = "linux")]
    let fences = super::fence_linux::close(&spec)?;
    #[cfg(not(target_os = "linux"))]
    let fences: Vec<String> = Vec::new();

    let devices = devices(&spec, &console)?;
    // arm64 takes the plain `Image`; x86_64 a `bzImage`, whose kernel is packed with gzip (agent-box/kernel).
    let format = if cfg!(target_arch = "aarch64") { KernelFormat::Raw } else { KernelFormat::ImageGz };
    let payload = Payload::load_external(&spec.kernel, format, None, &spec.command_line)
        .map_err(|error| format!("the machine's kernel: {error}"))?;
    let mut builder = VmmBuilder::new();
    builder.vcpus(spec.cpus).map_err(said)?.ram_mib(spec.memory_mb).map_err(said)?;
    builder.payload(payload).devices(devices);
    let machine = builder.build().map_err(said)?;
    end_with_duowave();

    let mut out = std::io::stdout();
    let line = serde_json::to_string(&Said { fences }).map_err(|error| error.to_string())?;
    writeln!(out, "{line}").and_then(|()| out.flush()).map_err(|error| format!("DuoWave does not listen: {error}"))?;
    // It never comes back but with a failure: the machine's end is this process's.
    let Err(error) = machine.run_and_exit();
    Err(format!("the machine did not start: {error}"))
}

/// DuoWave holds the worker's input and writes nothing there: its end is DuoWave's end, however that came, and the
/// machine goes with it. Not by the kernel's own signal for it (PR_SET_PDEATHSIG): that one follows the thread that
/// started the worker, not the program.
fn end_with_duowave() {
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        std::process::exit(0);
    });
}

fn said(error: impl std::fmt::Display) -> String {
    format!("the machine cannot be made: {error}")
}

fn devices<'a>(spec: &'a MachineSpec, console: &'a File) -> Result<MmioDeviceManager<'a>, String> {
    let mut all = MmioDeviceManager::new();
    let size = TermSize { cols: 120, rows: 40 };
    let mut port = ConsoleDevice::builder();
    // Nobody types into it.
    port.add_inout_port("console", None, Some(console.as_fd()), Some(&size)).map_err(said)?;
    all.add(port.build().map_err(said)?);

    all.add(BlockDevice::new("root", &spec.disk, DiskFormat::Raw).map_err(said)?);
    for share in &spec.shares {
        let made = if share.read_only { FsDevice::new_read_only } else { FsDevice::new };
        let mut folder = made(&share.tag, &share.path).map_err(|error| format!("{}: {error}", share.path.display()))?;
        // Every file is the person's, inside and here, and a new one is made as the person: as the Mac's share does.
        folder.set_permission_semantics(PermissionSemantics::LinuxSimplifiedFixedOwner).map_err(said)?;
        folder.set_fixed_owner(spec.uid, spec.gid).map_err(said)?;
        folder.set_cache_timeouts(CACHE_MS, CACHE_MS).map_err(said)?;
        all.add(folder);
    }

    // The line, and no more of a network: no card, and none of libkrun's own passing of the machine's sockets.
    let mut line = VsockDevice::new(CID, TsiFlags::empty()).map_err(said)?;
    for port in MACHINE_CALLS {
        line.add_unix_port(port, &socket(&spec.sockets, port), false);
    }
    for port in DUOWAVE_CALLS {
        line.add_unix_port(port, &socket(&spec.sockets, port), true);
    }
    all.add(line);
    all.add(RngDevice::new().map_err(said)?);
    // Memory the machine no longer uses goes back to the computer.
    all.add(BalloonDevice::new().map_err(said)?);
    Ok(all)
}
