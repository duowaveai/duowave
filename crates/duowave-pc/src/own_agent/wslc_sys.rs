//! The WSL container kit's C calls (docs/plans/own-agent/agent-on-windows-linux.md, stage 3.3), declared by hand from
//! `wslcsdk.h` of the kit 3.1.0 (the package `Microsoft.WSL.Containers`, MIT). `wslcsdk.dll` lies beside the program
//! (scripts/release/fetch-wslc.py) and is loaded from there by its whole path, never from the system's search. The kit
//! itself reaches WSL on the computer by COM, and its sessions, containers and processes are COM's objects between the
//! calls too. So COM stays open from the kit's loading to the program's end (`Kit::load`): the last thread to leave it
//! would close it, and the next call would go into a library that is no longer there.
//!
//! Here is only what the machine needs, each call as one safe function. What a session is for DuoWave: machine_wslc.rs.

use std::ffi::{c_char, c_void, CString, OsStr};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use windows_sys::core::HRESULT;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Com::{
    CoIncrementMTAUsage, CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};

use super::setup::WindowsSaid;

/// The library's file name, beside the program.
pub const LIBRARY: &str = "wslcsdk.dll";

// What the kit answers.
pub const IMAGE_NOT_FOUND: HRESULT = 0x8004_0601_u32 as HRESULT;
pub const CONTAINER_NOT_FOUND: HRESULT = 0x8004_0603_u32 as HRESULT;
const SDK_UPDATE_NEEDED: HRESULT = 0x8004_060B_u32 as HRESULT;
const CONTAINER_DISABLED: HRESULT = 0x8004_060C_u32 as HRESULT;
const RUNTIME_UPDATE_NEEDED: HRESULT = 0x8004_0615_u32 as HRESULT;
/// HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS): a session of this name is open.
pub const ALREADY_EXISTS: HRESULT = 0x8007_00B7_u32 as HRESULT;
/// HRESULT_FROM_WIN32(ERROR_NOT_SUPPORTED): WSL here has no containers.
const NOT_SUPPORTED: HRESULT = 0x8007_0032_u32 as HRESULT;

/// A call the kit refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub code: HRESULT,
    pub what: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (0x{:08X})", self.what, self.code as u32)
    }
}

// The kit's settings are closed structs of a fixed size, 8 bytes aligned.
#[repr(C, align(8))]
struct SessionSettings([u8; 80]);
#[repr(C, align(8))]
struct ContainerSettings([u8; 152]);
#[repr(C, align(8))]
struct ProcessSettings([u8; 72]);

type Raw = *mut c_void;
type Wide = *const u16;
type Narrow = *const c_char;
type Said = *mut *mut u16;

#[repr(C)]
struct RawVolume {
    windows_path: Wide,
    container_path: Narrow,
    read_only: i32,
}

/// The calls, each by its name in the library.
macro_rules! kit {
    ($($field:ident = $name:literal: fn($($argument:ty),*);)+) => {
        struct Calls { $($field: unsafe extern "system" fn($($argument),*) -> HRESULT,)+ }

        impl Calls {
            /// SAFETY: `library` is the kit's, whose functions have these signatures (wslcsdk.h 3.1.0).
            unsafe fn of(library: HANDLE) -> Result<Calls, String> {
                Ok(Calls { $($field: {
                    let found = GetProcAddress(library, concat!($name, "\0").as_ptr())
                        .ok_or_else(|| format!("{LIBRARY} has no {}", $name))?;
                    std::mem::transmute::<
                        unsafe extern "system" fn() -> isize,
                        unsafe extern "system" fn($($argument),*) -> HRESULT,
                    >(found)
                },)+ })
            }
        }
    };
}

kit! {
    missing = "WslcGetMissingComponents": fn(*mut i32);
    init_session = "WslcInitSessionSettings": fn(Wide, Wide, *mut SessionSettings);
    session_cpus = "WslcSetSessionSettingsCpuCount": fn(*mut SessionSettings, u32);
    session_memory = "WslcSetSessionSettingsMemory": fn(*mut SessionSettings, u32);
    create_session = "WslcCreateSession": fn(*mut SessionSettings, *mut Raw, Said);
    session_ended = "WslcGetSessionTerminationEvent": fn(Raw, *mut HANDLE);
    terminate_session = "WslcTerminateSession": fn(Raw);
    release_session = "WslcReleaseSession": fn(Raw);
    load_image = "WslcLoadSessionImageFromFile": fn(Raw, Wide, *const c_void, Said);
    delete_image = "WslcDeleteSessionImage": fn(Raw, Narrow, Said);
    init_container = "WslcInitContainerSettings": fn(Narrow, *mut ContainerSettings);
    container_name = "WslcSetContainerSettingsName": fn(*mut ContainerSettings, Narrow);
    container_init = "WslcSetContainerSettingsInitProcess": fn(*mut ContainerSettings, *mut ProcessSettings);
    container_network = "WslcSetContainerSettingsNetworkingMode": fn(*mut ContainerSettings, i32);
    container_volumes = "WslcSetContainerSettingsVolumes": fn(*mut ContainerSettings, *const RawVolume, u32);
    create_container = "WslcCreateContainer": fn(Raw, *const ContainerSettings, *mut Raw, Said);
    open_container = "WslcOpenContainer": fn(Raw, Narrow, *mut Raw, Said);
    start_container = "WslcStartContainer": fn(Raw, i32, Said);
    container_state = "WslcGetContainerState": fn(Raw, *mut i32);
    delete_container = "WslcDeleteContainer": fn(Raw, i32, Said);
    release_container = "WslcReleaseContainer": fn(Raw);
    init_process_of = "WslcGetContainerInitProcess": fn(Raw, *mut Raw);
    init_process = "WslcInitProcessSettings": fn(*mut ProcessSettings);
    process_command = "WslcSetProcessSettingsCmdLine": fn(*mut ProcessSettings, *const Narrow, usize);
    process_environment = "WslcSetProcessSettingsEnvVariables": fn(*mut ProcessSettings, *const Narrow, usize);
    process_flags = "WslcSetProcessSettingsFlags": fn(*mut ProcessSettings, i32);
    create_process = "WslcCreateContainerProcess": fn(Raw, *mut ProcessSettings, *mut Raw, Said);
    process_handle = "WslcGetProcessIOHandle": fn(Raw, i32, *mut HANDLE);
    release_process = "WslcReleaseProcess": fn(Raw);
}

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

fn narrow(text: &str) -> Result<CString, Refused> {
    CString::new(text).map_err(|_| Refused { code: 0, what: format!("a zero inside «{text}»") })
}

/// COM on this thread, for as long as it is held.
struct Com {
    entered: bool,
}

impl Com {
    fn enter() -> Com {
        // SAFETY: a thread of ours. One that is in COM in its other way stays as it is, and is not ours to leave.
        Com { entered: unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) } >= 0 }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.entered {
            // SAFETY: the pair of `enter`.
            unsafe { CoUninitialize() };
        }
    }
}

/// The kit, loaded once for the program's life.
pub struct Kit {
    calls: Calls,
}

impl Kit {
    pub fn load() -> Result<&'static Kit, String> {
        static KIT: OnceLock<Result<Kit, String>> = OnceLock::new();
        KIT.get_or_init(|| {
            let exe = std::env::current_exe().map_err(|error| error.to_string())?;
            let path = exe.with_file_name(LIBRARY);
            if !path.is_file() {
                return Err(format!("{} is not there", path.display()));
            }
            let name = wide(&path);
            let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
            // SAFETY: a whole path; what the library itself needs is taken from its folder and the system's only.
            let library = unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), flags) };
            if library.is_null() {
                return Err(format!("{}: {}", path.display(), io::Error::last_os_error()));
            }
            // COM's free apartment for as long as the program lives, whichever threads come and go: the kit's objects
            // are in it. Never given back, as the library is never unloaded.
            let mut kept = null_mut();
            // SAFETY: a place for the answer.
            let answer = unsafe { CoIncrementMTAUsage(&mut kept) };
            if answer < 0 {
                return Err(format!("COM does not open: 0x{:08X}", answer as u32));
            }
            // SAFETY: the kit's library, never unloaded.
            Ok(Kit { calls: unsafe { Calls::of(library)? } })
        })
        .as_ref()
        .map_err(Clone::clone)
    }

    /// One call: its answer, with the kit's own words when it gave some.
    fn call(&self, name: &str, call: impl FnOnce(&Calls, Said) -> HRESULT) -> Result<(), Refused> {
        let _com = Com::enter();
        tracing::trace!(target: "own_agent", "{name}");
        let mut words: *mut u16 = null_mut();
        let code = call(&self.calls, &mut words);
        let mut what = name.to_string();
        if !words.is_null() {
            // SAFETY: the kit gives a string that ends with a zero, ours to free.
            unsafe {
                let len = (0..).take_while(|at| *words.add(*at) != 0).count();
                what = format!("{name}: {}", String::from_utf16_lossy(std::slice::from_raw_parts(words, len)).trim());
                CoTaskMemFree(words.cast());
            }
        }
        if code < 0 {
            Err(Refused { code, what })
        } else {
            Ok(())
        }
    }

    /// What the computer lacks, as the kit sees it.
    pub fn missing(&self, said: &mut WindowsSaid) {
        const PLATFORM: i32 = 1;
        const PACKAGE: i32 = 2;
        const KIT: i32 = 4;
        let mut flags = 0;
        // SAFETY: a number to write to.
        match self.call("WslcGetMissingComponents", |kit, _| unsafe { (kit.missing)(&mut flags) }) {
            Ok(()) => {
                said.no_platform = flags & PLATFORM != 0;
                said.old_kit = flags & KIT != 0;
                if flags & PACKAGE != 0 {
                    // The kit says the same of no WSL at all and of one from before its containers.
                    let installed = package_version().is_some();
                    said.old_package = installed;
                    said.no_package = !installed;
                }
            }
            Err(refused) => match refused.code {
                CONTAINER_DISABLED => said.forbidden = true,
                SDK_UPDATE_NEEDED => said.old_kit = true,
                RUNTIME_UPDATE_NEEDED | NOT_SUPPORTED => said.old_package = true,
                _ => {
                    tracing::warn!(target: "own_agent", "WSL does not say what is missing: {refused}");
                    said.no_package = package_version().is_none();
                    said.no_kit = !said.no_package;
                }
            },
        }
    }

    /// A virtual machine of our own, with its disk in `storage`. It ends with this program at the latest.
    pub fn session(&'static self, name: &str, storage: &Path, cpus: u32, memory_mb: u32) -> Result<Session, Refused> {
        let (name, storage) = (wide(name), wide(storage));
        let mut settings = SessionSettings([0; 80]);
        // SAFETY: each struct is the kit's size, and the strings live until the session is made.
        unsafe {
            self.call("WslcInitSessionSettings", |kit, _| {
                (kit.init_session)(name.as_ptr(), storage.as_ptr(), &mut settings)
            })?;
            self.call("WslcSetSessionSettingsCpuCount", |kit, _| (kit.session_cpus)(&mut settings, cpus))?;
            self.call("WslcSetSessionSettingsMemory", |kit, _| (kit.session_memory)(&mut settings, memory_mb))?;
            let mut raw = null_mut();
            self.call("WslcCreateSession", |kit, words| (kit.create_session)(&mut settings, &mut raw, words))?;
            Ok(Session { kit: self, held: Arc::new(Held { kit: self, raw }) })
        }
    }
}

/// A session, ended with its last use.
pub struct Session {
    kit: &'static Kit,
    held: Arc<Held>,
}

/// The kit's handle to a session, given back when nobody uses it: a call that has not come back uses it still.
struct Held {
    kit: &'static Kit,
    raw: Raw,
}

// SAFETY: the kit's handles are for any thread in COM's free apartment, which stays open (`Kit::load`).
unsafe impl Send for Held {}
// SAFETY: as above; the kit locks its own state.
unsafe impl Sync for Held {}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: the last use of it.
        let _ = self.kit.call("WslcReleaseSession", |kit, _| unsafe { (kit.release_session)(self.raw) });
    }
}

impl Session {
    /// Whether Windows ended it.
    pub fn ended(&self) -> bool {
        let mut event: HANDLE = null_mut();
        // SAFETY: each answer is a handle of our own to the session's event, closed here.
        unsafe {
            let asked = self
                .kit
                .call("WslcGetSessionTerminationEvent", |kit, _| (kit.session_ended)(self.held.raw, &mut event));
            if asked.is_err() || event.is_null() {
                return true;
            }
            let event = OwnedHandle::from_raw_handle(event.cast());
            WaitForSingleObject(event.as_raw_handle().cast(), 0) == WAIT_OBJECT_0
        }
    }

    /// Its virtual machine off at once. WSL 3.1.0 was seen never to answer this (24.12.2026): it is waited for so long
    /// and no longer, on a thread of its own.
    pub fn terminate(&self) -> Result<(), Refused> {
        const NAME: &str = "WslcTerminateSession";
        const WAIT: Duration = Duration::from_secs(30);
        let (say, said) = std::sync::mpsc::channel();
        let held = self.held.clone();
        std::thread::spawn(move || {
            // SAFETY: a session of ours, held through the call.
            let _ = say.send(held.kit.call(NAME, |kit, _| unsafe { (kit.terminate_session)(held.raw) }));
        });
        said.recv_timeout(WAIT).unwrap_or_else(|_| {
            tracing::warn!(target: "own_agent", "{NAME}: no answer in {} s", WAIT.as_secs());
            Err(Refused { code: 0, what: format!("{NAME}: no answer") })
        })
    }

    /// An image as `docker save` writes it, into the session's store.
    pub fn load_image(&self, file: &Path) -> Result<(), Refused> {
        let file = wide(file);
        // SAFETY: a path that lives through the call, no options.
        self.kit.call("WslcLoadSessionImageFromFile", |kit, words| unsafe {
            (kit.load_image)(self.held.raw, file.as_ptr(), null(), words)
        })
    }

    pub fn delete_image(&self, name: &str) -> Result<(), Refused> {
        let name = narrow(name)?;
        // SAFETY: a name that lives through the call.
        self.kit.call("WslcDeleteSessionImage", |kit, words| unsafe {
            (kit.delete_image)(self.held.raw, name.as_ptr(), words)
        })
    }

    /// A container of `image` with no network: its folders and its environment, and nothing else of the computer's.
    pub fn container(
        self: &Arc<Self>,
        image: &str,
        name: &str,
        volumes: &[Volume],
        environment: &[String],
    ) -> Result<Container, Refused> {
        const NO_NETWORK: i32 = 0;
        let (image, name) = (narrow(image)?, narrow(name)?);
        let places: Vec<(Vec<u16>, CString)> = volumes
            .iter()
            .map(|volume| Ok((wide(&volume.windows), narrow(&volume.inside)?)))
            .collect::<Result<_, Refused>>()?;
        let raw_volumes: Vec<RawVolume> = places
            .iter()
            .zip(volumes)
            .map(|((windows, inside), volume)| RawVolume {
                windows_path: windows.as_ptr(),
                container_path: inside.as_ptr(),
                read_only: volume.read_only.into(),
            })
            .collect();
        let environment = environment.iter().map(|pair| narrow(pair)).collect::<Result<Vec<_>, _>>()?;
        let pairs: Vec<Narrow> = environment.iter().map(|pair| pair.as_ptr()).collect();
        let mut settings = ContainerSettings([0; 152]);
        let mut first = ProcessSettings([0; 72]);
        let mut raw = null_mut();
        let kit = self.kit;
        // SAFETY: the kit's structs of the kit's sizes; all they point to lives until the container is made.
        unsafe {
            kit.call("WslcInitProcessSettings", |kit, _| (kit.init_process)(&mut first))?;
            // The kit refuses a list of nothing (E_INVALIDARG): what is empty is not set at all.
            if !pairs.is_empty() {
                kit.call("WslcSetProcessSettingsEnvVariables", |kit, _| {
                    (kit.process_environment)(&mut first, pairs.as_ptr(), pairs.len())
                })?;
            }
            kit.call("WslcInitContainerSettings", |kit, _| (kit.init_container)(image.as_ptr(), &mut settings))?;
            kit.call("WslcSetContainerSettingsName", |kit, _| (kit.container_name)(&mut settings, name.as_ptr()))?;
            kit.call("WslcSetContainerSettingsInitProcess", |kit, _| (kit.container_init)(&mut settings, &mut first))?;
            kit.call("WslcSetContainerSettingsNetworkingMode", |kit, _| {
                (kit.container_network)(&mut settings, NO_NETWORK)
            })?;
            if !raw_volumes.is_empty() {
                kit.call("WslcSetContainerSettingsVolumes", |kit, _| {
                    (kit.container_volumes)(&mut settings, raw_volumes.as_ptr(), raw_volumes.len() as u32)
                })?;
            }
            kit.call("WslcCreateContainer", |kit, words| {
                (kit.create_container)(self.held.raw, &settings, &mut raw, words)
            })?;
        }
        Ok(Container { session: self.clone(), raw })
    }

    /// A container made before, by its name.
    pub fn open(self: &Arc<Self>, name: &str) -> Result<Container, Refused> {
        let name = narrow(name)?;
        let mut raw = null_mut();
        // SAFETY: a name that lives through the call.
        self.kit.call("WslcOpenContainer", |kit, words| unsafe {
            (kit.open_container)(self.held.raw, name.as_ptr(), &mut raw, words)
        })?;
        Ok(Container { session: self.clone(), raw })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.terminate();
    }
}

/// A folder of the computer the container sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub windows: std::path::PathBuf,
    pub inside: String,
    pub read_only: bool,
}

pub struct Container {
    session: Arc<Session>,
    raw: Raw,
}

// SAFETY: as `Session`.
unsafe impl Send for Container {}
// SAFETY: as `Session`.
unsafe impl Sync for Container {}

impl Container {
    pub fn start(&self) -> Result<(), Refused> {
        /// Its output is kept for whoever takes it.
        const ATTACH: i32 = 1;
        // SAFETY: a container of ours.
        self.session
            .kit
            .call("WslcStartContainer", |kit, words| unsafe { (kit.start_container)(self.raw, ATTACH, words) })
    }

    pub fn runs(&self) -> Result<bool, Refused> {
        const RUNNING: i32 = 2;
        let mut state = 0;
        // SAFETY: a number to write to.
        self.session
            .kit
            .call("WslcGetContainerState", |kit, _| unsafe { (kit.container_state)(self.raw, &mut state) })?;
        Ok(state == RUNNING)
    }

    /// The container and its own disk gone, running or not.
    pub fn delete(&self) -> Result<(), Refused> {
        const FORCE: i32 = 1;
        // SAFETY: a container of ours.
        self.session
            .kit
            .call("WslcDeleteContainer", |kit, words| unsafe { (kit.delete_container)(self.raw, FORCE, words) })
    }

    /// What the container's first process says: its output and its errors.
    pub fn console(&self) -> Result<Vec<Pipe>, Refused> {
        let mut raw = null_mut();
        // SAFETY: a container of ours.
        self.session
            .kit
            .call("WslcGetContainerInitProcess", |kit, _| unsafe { (kit.init_process_of)(self.raw, &mut raw) })?;
        let process = Process { session: self.session.clone(), raw };
        Ok(vec![process.pipe(STDOUT)?, process.pipe(STDERR)?])
    }

    /// Another process in it, its input open.
    pub fn run(&self, command: &[&str]) -> Result<Process, Refused> {
        const STDIN_OPEN: i32 = 1;
        let words = command.iter().map(|word| narrow(word)).collect::<Result<Vec<_>, _>>()?;
        let pointers: Vec<Narrow> = words.iter().map(|word| word.as_ptr()).collect();
        let mut settings = ProcessSettings([0; 72]);
        let mut raw = null_mut();
        let kit = self.session.kit;
        // SAFETY: the kit's struct of the kit's size; the words live until the process is made.
        unsafe {
            kit.call("WslcInitProcessSettings", |kit, _| (kit.init_process)(&mut settings))?;
            kit.call("WslcSetProcessSettingsCmdLine", |kit, _| {
                (kit.process_command)(&mut settings, pointers.as_ptr(), pointers.len())
            })?;
            kit.call("WslcSetProcessSettingsFlags", |kit, _| (kit.process_flags)(&mut settings, STDIN_OPEN))?;
            kit.call("WslcCreateContainerProcess", |kit, words| {
                (kit.create_process)(self.raw, &mut settings, &mut raw, words)
            })?;
        }
        Ok(Process { session: self.session.clone(), raw })
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        // SAFETY: the last use of it. The container itself stays in the session.
        let _ = self.session.kit.call("WslcReleaseContainer", |kit, _| unsafe { (kit.release_container)(self.raw) });
    }
}

const STDIN: i32 = 0;
const STDOUT: i32 = 1;
const STDERR: i32 = 2;

/// A process in the container.
pub struct Process {
    session: Arc<Session>,
    raw: Raw,
}

// SAFETY: as `Session`.
unsafe impl Send for Process {}

impl Process {
    /// Its input, its output and its errors, each taken once. All three are to be read: what nobody reads fills its
    /// pipe, and then the whole process waits.
    pub fn pipes(&self) -> Result<(Pipe, Pipe, Pipe), Refused> {
        Ok((self.pipe(STDIN)?, self.pipe(STDOUT)?, self.pipe(STDERR)?))
    }

    fn pipe(&self, which: i32) -> Result<Pipe, Refused> {
        let mut handle: HANDLE = null_mut();
        // SAFETY: a process of ours; the handle becomes ours to close.
        unsafe {
            self.session
                .kit
                .call("WslcGetProcessIOHandle", |kit, _| (kit.process_handle)(self.raw, which, &mut handle))?;
            Ok(Pipe(OwnedHandle::from_raw_handle(handle.cast())))
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: the last use of it. The process goes on in the container.
        let _ = self.session.kit.call("WslcReleaseProcess", |kit, _| unsafe { (kit.release_process)(self.raw) });
    }
}

/// One end of a pipe of the kit's. It is opened for overlapped calls, so each read and write waits for its own event.
pub struct Pipe(OwnedHandle);

impl Pipe {
    fn wait(
        &self,
        start: impl FnOnce(HANDLE, *mut windows_sys::Win32::System::IO::OVERLAPPED) -> i32,
    ) -> io::Result<usize> {
        use windows_sys::Win32::Foundation::{ERROR_BROKEN_PIPE, ERROR_HANDLE_EOF, ERROR_IO_PENDING, ERROR_NO_DATA};
        use windows_sys::Win32::System::Threading::CreateEventW;
        use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
        // SAFETY: the event and the struct live until the call has ended (`GetOverlappedResult` waits for it).
        unsafe {
            let event = CreateEventW(null(), 1, 0, null());
            if event.is_null() {
                return Err(io::Error::last_os_error());
            }
            let event = OwnedHandle::from_raw_handle(event.cast());
            let mut call: OVERLAPPED = std::mem::zeroed();
            call.hEvent = event.as_raw_handle().cast();
            let handle: HANDLE = self.0.as_raw_handle().cast();
            let mut done = 0u32;
            let mut ended = start(handle, &mut call) != 0;
            if ended || io::Error::last_os_error().raw_os_error() == Some(ERROR_IO_PENDING as i32) {
                ended = GetOverlappedResult(handle, &call, &mut done, 1) != 0;
            }
            if ended {
                return Ok(done as usize);
            }
            let error = io::Error::last_os_error();
            match error.raw_os_error().map(|code| code as u32) {
                // The other end closed.
                Some(ERROR_BROKEN_PIPE | ERROR_HANDLE_EOF | ERROR_NO_DATA) => Ok(0),
                _ => Err(error),
            }
        }
    }
}

impl io::Read for Pipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        use windows_sys::Win32::Storage::FileSystem::ReadFile;
        let (at, len) = (buf.as_mut_ptr(), buf.len().min(u32::MAX as usize) as u32);
        // SAFETY: the buffer lives until the call has ended (`wait`).
        self.wait(|handle, call| unsafe { ReadFile(handle, at, len, null_mut(), call) })
    }
}

impl io::Write for Pipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        use windows_sys::Win32::Storage::FileSystem::WriteFile;
        let (at, len) = (buf.as_ptr(), buf.len().min(u32::MAX as usize) as u32);
        // SAFETY: as `read`.
        self.wait(|handle, call| unsafe { WriteFile(handle, at, len, null_mut(), call) })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The WSL package's version, as its installer wrote it; none when WSL is not installed from its package.
fn package_version() -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let key = wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Lxss\Msi");
    let name = wide("Version");
    let mut text = [0u16; 64];
    let mut bytes = std::mem::size_of_val(&text) as u32;
    // SAFETY: a buffer with its size.
    let answer = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            text.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    let end = text.iter().position(|unit| *unit == 0)?;
    (answer == 0 && end > 0).then(|| String::from_utf16_lossy(&text[..end]))
}

/// Whether the processor's virtualization can be used: Windows runs on it already, or the firmware left it on.
pub fn virtualization_on() -> bool {
    use windows_sys::Win32::System::Threading::{IsProcessorFeaturePresent, PF_VIRT_FIRMWARE_ENABLED};
    #[cfg(target_arch = "x86_64")]
    let under_hypervisor = std::arch::x86_64::__cpuid(1).ecx & (1 << 31) != 0;
    #[cfg(not(target_arch = "x86_64"))]
    let under_hypervisor = false;
    // SAFETY: a question with a number.
    under_hypervisor || unsafe { IsProcessorFeaturePresent(PF_VIRT_FIRMWARE_ENABLED) != 0 }
}

/// When this Windows started, in seconds: the same number until the next restart, give or take its clock's setting.
pub fn started_at() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|now| now.as_secs()).unwrap_or(0);
    // SAFETY: a plain getter.
    now.saturating_sub(unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() } / 1000)
}

/// One of Windows's own programs with the administrator's prompt, until it has ended.
pub fn elevated(program: &str, arguments: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let _com = Com::enter();
    // By its whole path in the system's folder, never by a search.
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let program = wide(Path::new(&system).join("System32").join(program));
    let (verb, arguments) = (wide("runas"), wide(arguments));
    // SAFETY: the struct of its size; the strings live through the call; the process's handle is closed here.
    unsafe {
        let mut call: SHELLEXECUTEINFOW = std::mem::zeroed();
        call.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        call.fMask = SEE_MASK_NOCLOSEPROCESS;
        call.lpVerb = verb.as_ptr();
        call.lpFile = program.as_ptr();
        call.lpParameters = arguments.as_ptr();
        call.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut call) == 0 {
            let error = io::Error::last_os_error();
            return Err(if error.raw_os_error() == Some(ERROR_CANCELLED as i32) {
                "the administrator's prompt was refused".into()
            } else {
                error.to_string()
            });
        }
        let mut code = 1;
        WaitForSingleObject(call.hProcess, INFINITE);
        GetExitCodeProcess(call.hProcess, &mut code);
        CloseHandle(call.hProcess);
        /// ERROR_SUCCESS_REBOOT_REQUIRED.
        const RESTART: u32 = 3010;
        match code {
            0 | RESTART => Ok(()),
            code => Err(format!("it ended with {code}")),
        }
    }
}
