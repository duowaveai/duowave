//! What holds the machine's worker on Linux (docs/plans/own-agent/agent-on-windows-linux.md, stage 2). The shared
//! folders are served by the worker itself, and libkrun's own pages say that is no wall: a machine that broke the
//! sharing would have the worker's hands, which are the person's. So the worker takes away from itself, before the
//! machine starts, all it does not need:
//!
//! 1. it gains no rights later;
//! 2. where the system allows a user namespace: a view of the disk with nothing in it but the machine's own things, and
//!    no network of its own;
//! 3. Landlock over that, as far as this kernel has it: files only under those things, no TCP, no signals to others.
//!
//! One of the two last is enough to start. With neither the machine does not start: it would be no fence at all.
//! Ubuntu 24.04 and newer refuse the namespace to a program without an AppArmor profile (an AppImage). The `.deb`
//! brings one (desktop/src-tauri/linux).

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use landlock::{
    Access, AccessFs, AccessNet, CompatLevel, Compatible, PathBeneath, PathFd, Ruleset, RulesetAttr,
    RulesetCreatedAttr, RulesetStatus, Scope, ABI,
};

use super::machine_krun::MachineSpec;

const KVM: &str = "/dev/kvm";
/// Where the worker's own open files are named: libkrun's sharing opens a file again by it.
const OPEN_FILES: &str = "/proc/self/fd";

/// The fence on; what stands (`namespace`, `landlock`). The process has one thread: `main` checks the worker's flag
/// before it starts another.
pub fn close(spec: &MachineSpec) -> Result<Vec<String>, String> {
    no_new_rights().map_err(|error| format!("the worker keeps its rights: {error}"))?;
    let mut fences = Vec::new();
    match namespace(spec) {
        Ok(()) => fences.push("namespace".to_string()),
        Err(Refused::Before(error)) => eprintln!("no namespace on this system: {error}"),
        // Halfway into it the worker sees neither the old disk nor the whole new one.
        Err(Refused::Halfway(error)) => return Err(format!("the worker's own view of the disk: {error}")),
    }
    match landlock(spec) {
        Ok(true) => fences.push("landlock".to_string()),
        Ok(false) => eprintln!("no Landlock in this kernel"),
        Err(error) => eprintln!("no Landlock: {error}"),
    }
    if fences.is_empty() {
        return Err(crate::tr!(own_agent::no_fence_here));
    }
    Ok(fences)
}

fn done(result: libc::c_int) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn text(path: impl AsRef<Path>) -> io::Result<CString> {
    CString::new(path.as_ref().as_os_str().as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
}

/// No program the worker could start gives it more rights.
fn no_new_rights() -> io::Result<()> {
    // SAFETY: prctl with plain numbers.
    done(unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1 as libc::c_ulong, 0, 0, 0) })
}

/// What the machine is made of, as the worker may see it: the path, and whether it may write there.
fn things(spec: &MachineSpec) -> Vec<(PathBuf, bool)> {
    let mut things: Vec<(PathBuf, bool)> =
        spec.shares.iter().map(|share| (share.path.clone(), !share.read_only)).collect();
    things.push((spec.kernel.clone(), false));
    things.push((spec.disk.clone(), true));
    things.push((spec.sockets.clone(), true));
    things.push((KVM.into(), true));
    things
}

enum Refused {
    /// Nothing changed: the worker goes on without it.
    Before(io::Error),
    Halfway(io::Error),
}

/// Whether this system lets the worker into namespaces of its own, asked in a child: Ubuntu lets one be made and then
/// allows nothing in it, and there is no way back out for whoever tried.
fn namespace_works(uid: libc::uid_t, gid: libc::gid_t) -> io::Result<()> {
    // SAFETY: one thread, so the child is a whole process and may do anything the parent may.
    let child = unsafe { libc::fork() };
    if child == 0 {
        let code = match enter(uid, gid) {
            Ok(()) => 0,
            Err(error) => error.raw_os_error().unwrap_or(libc::EPERM),
        };
        // SAFETY: ends the child at once, with nothing of the parent's run at its exit.
        unsafe { libc::_exit(code) }
    }
    if child < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut status = 0;
    // SAFETY: our own child, and a number for its end.
    if unsafe { libc::waitpid(child, &mut status, 0) } != child {
        return Err(io::Error::last_os_error());
    }
    match (libc::WIFEXITED(status), libc::WEXITSTATUS(status)) {
        (true, 0) => Ok(()),
        (true, code) => Err(io::Error::from_raw_os_error(code)),
        _ => Err(io::Error::other("the try ended by a signal")),
    }
}

/// Into a user, a mount and a network namespace of its own, as the same person, with the mounts apart from the outside.
fn enter(uid: libc::uid_t, gid: libc::gid_t) -> io::Result<()> {
    let flags = libc::CLONE_NEWUSER | libc::CLONE_NEWNS | libc::CLONE_NEWNET | libc::CLONE_NEWIPC;
    // SAFETY: one thread, and flags only.
    done(unsafe { libc::unshare(flags) })?;
    std::fs::write("/proc/self/setgroups", "deny")?;
    std::fs::write("/proc/self/uid_map", format!("{uid} {uid} 1"))?;
    std::fs::write("/proc/self/gid_map", format!("{gid} {gid} 1"))?;
    // Nothing mounted from here on is seen outside, nor the other way.
    mount(None, Path::new("/"), None, libc::MS_REC | libc::MS_PRIVATE, None)
}

/// The namespaces, and in them a disk made only of the machine's things, each at its own path.
fn namespace(spec: &MachineSpec) -> Result<(), Refused> {
    // SAFETY: plain getters, before the namespace changes what they say.
    let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
    namespace_works(uid, gid).map_err(Refused::Before)?;
    enter(uid, gid).map_err(Refused::Halfway)?;
    let view = spec.sockets.join("view");
    std::fs::create_dir_all(&view).map_err(Refused::Halfway)?;
    let mode = Some("mode=0700,size=1m");
    mount(Some(Path::new("tmpfs")), &view, Some("tmpfs"), libc::MS_NOSUID | libc::MS_NODEV, mode)
        .map_err(Refused::Halfway)?;
    disk_of(spec, &view).map_err(Refused::Halfway)
}

fn disk_of(spec: &MachineSpec, view: &Path) -> io::Result<()> {
    for (path, writes) in things(spec) {
        // The machine's own folder of sockets holds the view: without what is mounted in it, or it would hold itself.
        bind(&path, view, writes, path != spec.sockets)?;
    }
    // Only this process's own open files, never the list of the others.
    let own = std::fs::canonicalize(OPEN_FILES)?;
    let place = inside(view, Path::new(OPEN_FILES));
    std::fs::create_dir_all(&place)?;
    mount(Some(&own), &place, None, libc::MS_BIND, None)?;

    let old = view.join("old");
    std::fs::create_dir(&old)?;
    let (new_root, put_old) = (text(view)?, text(&old)?);
    // SAFETY: two paths that live through the call.
    done(unsafe { libc::syscall(libc::SYS_pivot_root, new_root.as_ptr(), put_old.as_ptr()) } as libc::c_int)?;
    std::env::set_current_dir("/")?;
    let old = text("/old")?;
    // SAFETY: a path that lives through the call. Lazy: the old disk goes as a whole.
    done(unsafe { libc::umount2(old.as_ptr(), libc::MNT_DETACH) })?;
    std::fs::remove_dir("/old")?;
    // The view itself takes no new files.
    let shut = libc::MS_REMOUNT | libc::MS_BIND | libc::MS_RDONLY | libc::MS_NOSUID | libc::MS_NODEV;
    mount(None, Path::new("/"), None, shut, None)?;
    drop_rights()
}

/// `path` under the view, at the same place as outside.
fn inside(view: &Path, path: &Path) -> PathBuf {
    view.join(path.strip_prefix("/").unwrap_or(path))
}

fn bind(path: &Path, view: &Path, writes: bool, deep: bool) -> io::Result<()> {
    let name = |error: io::Error| io::Error::new(error.kind(), format!("{}: {error}", path.display()));
    let place = inside(view, path);
    if std::fs::metadata(path).map_err(name)?.is_dir() {
        std::fs::create_dir_all(&place).map_err(name)?;
    } else {
        if let Some(parent) = place.parent() {
            std::fs::create_dir_all(parent).map_err(name)?;
        }
        std::fs::File::create(&place).map_err(name)?;
    }
    let deep = if deep { libc::MS_REC } else { 0 };
    mount(Some(path), &place, None, libc::MS_BIND | deep, None).map_err(name)?;
    if !writes {
        // A mount's flags from outside may not be taken off here: they are given again with the new one.
        let kept = flags_of(&place).map_err(name)?;
        mount(None, &place, None, libc::MS_REMOUNT | libc::MS_BIND | libc::MS_RDONLY | kept, None).map_err(name)?;
    }
    Ok(())
}

fn flags_of(path: &Path) -> io::Result<libc::c_ulong> {
    /// `ST_RELATIME`, which the `libc` crate does not name for musl.
    const RELATIME: libc::c_ulong = 4096;
    let path = text(path)?;
    // SAFETY: a zeroed struct for the call to fill, and a path that lives through it.
    let said = unsafe {
        let mut said: libc::statvfs = std::mem::zeroed();
        done(libc::statvfs(path.as_ptr(), &mut said))?;
        said
    };
    let pairs = [
        (libc::ST_NOSUID, libc::MS_NOSUID),
        (libc::ST_NODEV, libc::MS_NODEV),
        (libc::ST_NOEXEC, libc::MS_NOEXEC),
        (libc::ST_NOATIME, libc::MS_NOATIME),
        (libc::ST_NODIRATIME, libc::MS_NODIRATIME),
        (RELATIME, libc::MS_RELATIME),
    ];
    Ok(pairs.iter().filter(|(is, _)| said.f_flag & is != 0).fold(0, |all, (_, flag)| all | flag))
}

fn mount(
    from: Option<&Path>,
    to: &Path,
    kind: Option<&str>,
    flags: libc::c_ulong,
    options: Option<&str>,
) -> io::Result<()> {
    let from = from.map(text).transpose()?;
    let to = text(to)?;
    let kind = kind.map(text).transpose()?;
    let options = options.map(text).transpose()?;
    let pointer = |text: &Option<CString>| text.as_ref().map_or(std::ptr::null(), |text| text.as_ptr());
    // SAFETY: each pointer is null or a string that lives through the call.
    done(unsafe { libc::mount(pointer(&from), to.as_ptr(), pointer(&kind), flags, pointer(&options).cast()) })
}

/// The rights a new user namespace gave the worker over it: made the view, not needed again.
fn drop_rights() -> io::Result<()> {
    #[repr(C)]
    struct Header {
        version: u32,
        pid: i32,
    }
    /// _LINUX_CAPABILITY_VERSION_3: two sets of 32.
    const VERSION: u32 = 0x2008_0522;
    let header = Header { version: VERSION, pid: 0 };
    let none = [0u32; 6];
    // SAFETY: the kernel's own layout, for this thread, the only one.
    done(unsafe { libc::syscall(libc::SYS_capset, &header, none.as_ptr()) } as libc::c_int)
}

/// Landlock as far as this kernel has it; false when it has none.
fn landlock(spec: &MachineSpec) -> Result<bool, String> {
    let said = |error: &dyn std::fmt::Display| error.to_string();
    let abi = ABI::V6;
    let mut rules = Ruleset::default()
        .set_compatibility(CompatLevel::BestEffort)
        .handle_access(AccessFs::from_all(abi))
        .map_err(|error| said(&error))?
        // None is allowed below: the worker opens no TCP.
        .handle_access(AccessNet::from_all(abi))
        .map_err(|error| said(&error))?
        .scope(Scope::from_all(abi))
        .map_err(|error| said(&error))?
        .create()
        .map_err(|error| said(&error))?;
    let mut allowed = things(spec);
    allowed.push((OPEN_FILES.into(), false));
    for (path, writes) in allowed {
        let place = PathFd::new(&path).map_err(|error| said(&error))?;
        let all = if writes { AccessFs::from_all(abi) } else { AccessFs::from_read(abi) };
        // What only a folder has is nothing on a file.
        let access = if path.is_dir() { all } else { all & AccessFs::from_file(abi) };
        rules = rules.add_rule(PathBeneath::new(place, access)).map_err(|error| said(&error))?;
    }
    let status = rules.restrict_self().map_err(|error| said(&error))?;
    Ok(status.ruleset != RulesetStatus::NotEnforced)
}
