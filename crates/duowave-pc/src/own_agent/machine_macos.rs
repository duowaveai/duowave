//! The agent's Linux machine on a Mac (docs/plans/own-agent/home-agent.md, decision 12, stage 1): Apple's
//! Virtualization.framework from the engine's own process. No network card: one vsock line to DuoWave
//! (agent-box/README.md, «The machine's line»), the shared folders, a console written to a file. The machine ends
//! with this process: the framework does not keep a machine whose owner is gone.
//!
//! Every call on the machine happens on its own serial queue; the framework's objects never leave it, but for the
//! file descriptors of its connections, copied (`dup`) and handed out with the object that owns the original.
//! The signature that runs this needs `com.apple.security.virtualization` (desktop/src-tauri/entitlements.plist).

use std::os::fd::{FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass, Message};
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_virtualization::{
    VZDiskImageStorageDeviceAttachment, VZFileSerialPortAttachment, VZGenericPlatformConfiguration, VZLinuxBootLoader,
    VZSharedDirectory, VZSingleDirectoryShare, VZVirtioBlockDeviceConfiguration,
    VZVirtioConsoleDeviceSerialPortConfiguration, VZVirtioEntropyDeviceConfiguration,
    VZVirtioFileSystemDeviceConfiguration, VZVirtioSocketConnection, VZVirtioSocketDevice,
    VZVirtioSocketDeviceConfiguration, VZVirtioSocketListener, VZVirtioSocketListenerDelegate,
    VZVirtioTraditionalMemoryBalloonDeviceConfiguration, VZVirtualMachine, VZVirtualMachineConfiguration,
    VZVirtualMachineState,
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{mpsc, oneshot};

/// What the machine is made of.
#[derive(Debug, Clone)]
pub struct MachineSpec {
    pub kernel: PathBuf,
    pub disk: PathBuf,
    /// The console's file, written again at each start.
    pub console: PathBuf,
    /// The shared folders: (tag, folder, read only).
    pub shares: Vec<(String, PathBuf, bool)>,
    pub cpus: usize,
    pub memory_mb: u64,
    pub command_line: String,
    /// DuoWave's ports the machine connects to.
    pub listen: Vec<u32>,
}

/// The machine's state, as the framework says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineState {
    Stopped,
    Running,
    Paused,
    Error,
    Starting,
    Stopping,
    Other,
}

fn state_of(state: VZVirtualMachineState) -> MachineState {
    match state {
        VZVirtualMachineState::Stopped => MachineState::Stopped,
        VZVirtualMachineState::Running => MachineState::Running,
        VZVirtualMachineState::Paused => MachineState::Paused,
        VZVirtualMachineState::Error => MachineState::Error,
        VZVirtualMachineState::Starting => MachineState::Starting,
        VZVirtualMachineState::Stopping => MachineState::Stopping,
        _ => MachineState::Other,
    }
}

/// A framework object kept for the queue only.
struct OnQueue<T>(T);
// SAFETY: the objects inside are touched on the machine's serial queue only, or released, which the framework allows
// from any thread.
unsafe impl<T> Send for OnQueue<T> {}
unsafe impl<T> Sync for OnQueue<T> {}

/// A vsock connection as it comes off the queue: a copy of its descriptor, and the object that owns the original
/// (released when the connection is done).
pub struct RawConnection {
    pub port: u32,
    fd: OwnedFd,
    keep: OnQueue<Retained<VZVirtioSocketConnection>>,
}

impl RawConnection {
    /// The connection as a stream (in a Tokio runtime).
    pub fn into_stream(self) -> std::io::Result<VsockStream> {
        let std = std::os::unix::net::UnixStream::from(self.fd);
        std.set_nonblocking(true)?;
        Ok(VsockStream { inner: tokio::net::UnixStream::from_std(std)?, _keep: self.keep })
    }
}

/// One connection over vsock.
pub struct VsockStream {
    inner: tokio::net::UnixStream,
    _keep: OnQueue<Retained<VZVirtioSocketConnection>>,
}

impl AsyncRead for VsockStream {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for VsockStream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.get_mut().inner).poll_write(cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_shutdown(cx)
    }
}

/// The connection's descriptor copied, with its owner kept.
fn raw_of(connection: &VZVirtioSocketConnection, port: u32) -> Option<RawConnection> {
    // SAFETY: the descriptor is the connection's for as long as it lives; the copy is ours to close.
    unsafe {
        let fd = connection.fileDescriptor();
        if fd < 0 {
            return None;
        }
        let copy = libc::dup(fd);
        if copy < 0 {
            return None;
        }
        libc::fcntl(copy, libc::F_SETFD, libc::FD_CLOEXEC);
        Some(RawConnection { port, fd: OwnedFd::from_raw_fd(copy), keep: OnQueue(connection.retain()) })
    }
}

fn words_of(error: *mut NSError) -> String {
    // SAFETY: a pointer the framework gave with the call, null or an NSError.
    unsafe { error.as_ref() }
        .map(|error| error.localizedDescription().to_string())
        .unwrap_or_else(|| "the framework gave no reason".into())
}

fn text_of(error: Retained<NSError>) -> String {
    error.localizedDescription().to_string()
}

pub struct ListenerIvars {
    incoming: mpsc::UnboundedSender<RawConnection>,
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses; this one has no Drop of its own.
    #[unsafe(super(NSObject))]
    #[name = "DuoWaveAgentSocketListener"]
    #[ivars = ListenerIvars]
    struct ListenerDelegate;

    unsafe impl NSObjectProtocol for ListenerDelegate {}

    unsafe impl VZVirtioSocketListenerDelegate for ListenerDelegate {
        #[unsafe(method(listener:shouldAcceptNewConnection:fromSocketDevice:))]
        fn should_accept(
            &self,
            _listener: &VZVirtioSocketListener,
            connection: &VZVirtioSocketConnection,
            _device: &VZVirtioSocketDevice,
        ) -> bool {
            // SAFETY: called on the machine's queue with a live connection.
            let port = unsafe { connection.destinationPort() };
            match raw_of(connection, port) {
                Some(raw) => self.ivars().incoming.send(raw).is_ok(),
                None => false,
            }
        }
    }
);

impl ListenerDelegate {
    fn new(incoming: mpsc::UnboundedSender<RawConnection>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(ListenerIvars { incoming });
        // SAFETY: NSObject's init on a fresh allocation.
        unsafe { msg_send![super(this), init] }
    }
}

fn url_of(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

/// The machine's configuration, checked by the framework (a missing entitlement is said here).
///
/// # Safety
/// Framework calls: made on one thread, the objects handed on to the queue whole.
unsafe fn configuration(spec: &MachineSpec) -> Result<Retained<VZVirtualMachineConfiguration>, String> {
    let config = VZVirtualMachineConfiguration::new();
    let cpus = spec.cpus.clamp(
        VZVirtualMachineConfiguration::minimumAllowedCPUCount(),
        VZVirtualMachineConfiguration::maximumAllowedCPUCount(),
    );
    config.setCPUCount(cpus);
    let memory = (spec.memory_mb * 1024 * 1024).clamp(
        VZVirtualMachineConfiguration::minimumAllowedMemorySize(),
        VZVirtualMachineConfiguration::maximumAllowedMemorySize(),
    );
    config.setMemorySize(memory);
    config.setPlatform(&VZGenericPlatformConfiguration::new());

    let boot = VZLinuxBootLoader::initWithKernelURL(VZLinuxBootLoader::alloc(), &url_of(&spec.kernel));
    boot.setCommandLine(&NSString::from_str(&spec.command_line));
    config.setBootLoader(Some(&boot));

    let disk = VZDiskImageStorageDeviceAttachment::initWithURL_readOnly_error(
        VZDiskImageStorageDeviceAttachment::alloc(),
        &url_of(&spec.disk),
        false,
    )
    .map_err(text_of)?;
    let block = VZVirtioBlockDeviceConfiguration::initWithAttachment(VZVirtioBlockDeviceConfiguration::alloc(), &disk);
    config.setStorageDevices(&NSArray::from_retained_slice(&[Retained::into_super(block)]));

    let mut shares = Vec::new();
    for (tag, folder, read_only) in &spec.shares {
        let directory =
            VZSharedDirectory::initWithURL_readOnly(VZSharedDirectory::alloc(), &url_of(folder), *read_only);
        let share = VZSingleDirectoryShare::initWithDirectory(VZSingleDirectoryShare::alloc(), &directory);
        let device = VZVirtioFileSystemDeviceConfiguration::initWithTag(
            VZVirtioFileSystemDeviceConfiguration::alloc(),
            &NSString::from_str(tag),
        );
        device.setShare(Some(&share));
        shares.push(Retained::into_super(device));
    }
    config.setDirectorySharingDevices(&NSArray::from_retained_slice(&shares));

    config.setSocketDevices(&NSArray::from_retained_slice(&[Retained::into_super(
        VZVirtioSocketDeviceConfiguration::new(),
    )]));

    let console = VZFileSerialPortAttachment::initWithURL_append_error(
        VZFileSerialPortAttachment::alloc(),
        &url_of(&spec.console),
        false,
    )
    .map_err(text_of)?;
    let serial = VZVirtioConsoleDeviceSerialPortConfiguration::new();
    serial.setAttachment(Some(&console));
    config.setSerialPorts(&NSArray::from_retained_slice(&[Retained::into_super(serial)]));

    config.setEntropyDevices(&NSArray::from_retained_slice(&[Retained::into_super(
        VZVirtioEntropyDeviceConfiguration::new(),
    )]));
    config.setMemoryBalloonDevices(&NSArray::from_retained_slice(&[Retained::into_super(
        VZVirtioTraditionalMemoryBalloonDeviceConfiguration::new(),
    )]));

    config.validateWithError().map_err(text_of)?;
    Ok(config)
}

/// The machine's vsock device.
///
/// # Safety
/// On the machine's queue.
unsafe fn socket_device(vm: &VZVirtualMachine) -> Option<Retained<VZVirtioSocketDevice>> {
    let devices = vm.socketDevices();
    let device = devices.firstObject()?;
    // The only socket device a machine can have is a Virtio one.
    Some(Retained::cast_unchecked::<VZVirtioSocketDevice>(device))
}

/// A machine that runs.
pub struct Machine {
    queue: DispatchRetained<DispatchQueue>,
    vm: Arc<OnQueue<Retained<VZVirtualMachine>>>,
    _listener: Arc<OnQueue<(Retained<VZVirtioSocketListener>, Retained<ListenerDelegate>)>>,
}

impl Machine {
    /// Makes the machine and starts it. The machine's connections to `spec.listen` come to `incoming`.
    pub async fn start(spec: MachineSpec, incoming: mpsc::UnboundedSender<RawConnection>) -> Result<Machine, String> {
        let _ = std::fs::write(&spec.console, b"");
        let queue = DispatchQueue::new("app.duowave.agent-machine", None);
        let (made_tx, made_rx) = oneshot::channel::<Result<Machine, String>>();
        let (started_tx, started_rx) = oneshot::channel::<Result<(), String>>();
        let on = queue.clone();
        let made_tx = OnQueue(Mutex::new(Some(made_tx)));
        let started = OnQueue(Mutex::new(Some(started_tx)));
        queue.exec_async(move || {
            let made = made_tx;
            let started = started;
            let send_made = |result: Result<Machine, String>| {
                if let Some(tx) = made.0.lock().ok().and_then(|mut tx| tx.take()) {
                    let _ = tx.send(result);
                }
            };
            // SAFETY: on the machine's queue, which the machine is made with.
            unsafe {
                let config = match configuration(&spec) {
                    Ok(config) => config,
                    Err(why) => return send_made(Err(why)),
                };
                let vm = VZVirtualMachine::initWithConfiguration_queue(VZVirtualMachine::alloc(), &config, &on);
                let delegate = ListenerDelegate::new(incoming);
                let listener = VZVirtioSocketListener::new();
                listener.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
                let Some(device) = socket_device(&vm) else {
                    return send_made(Err("the machine has no vsock device".into()));
                };
                for port in &spec.listen {
                    device.setSocketListener_forPort(&listener, *port);
                }
                if !vm.canStart() {
                    return send_made(Err("the machine cannot start now".into()));
                }
                let tx = started.0;
                let block = RcBlock::new(move |error: *mut NSError| {
                    let result = if error.is_null() { Ok(()) } else { Err(words_of(error)) };
                    if let Some(tx) = tx.lock().ok().and_then(|mut tx| tx.take()) {
                        let _ = tx.send(result);
                    }
                });
                vm.startWithCompletionHandler(&block);
                send_made(Ok(Machine {
                    queue: on.clone(),
                    vm: Arc::new(OnQueue(vm)),
                    _listener: Arc::new(OnQueue((listener, delegate))),
                }));
            }
        });
        let machine = made_rx.await.map_err(|_| "the machine's queue ended".to_string())??;
        match tokio::time::timeout(Duration::from_secs(60), started_rx).await {
            Ok(Ok(Ok(()))) => Ok(machine),
            Ok(Ok(Err(why))) => Err(why),
            Ok(Err(_)) => Err("the machine did not say whether it started".into()),
            Err(_) => Err("the machine did not start in a minute".into()),
        }
    }

    /// A connection to the machine's `port`.
    pub async fn connect(&self, port: u32) -> Result<RawConnection, String> {
        let (tx, rx) = oneshot::channel::<Result<RawConnection, String>>();
        let tx = OnQueue(Mutex::new(Some(tx)));
        let vm = self.vm.clone();
        self.queue.exec_async(move || {
            let tx = Arc::new(tx);
            let send = {
                let tx = tx.clone();
                move |result: Result<RawConnection, String>| {
                    if let Some(tx) = tx.0.lock().ok().and_then(|mut tx| tx.take()) {
                        let _ = tx.send(result);
                    }
                }
            };
            // SAFETY: on the machine's queue.
            unsafe {
                let Some(device) = socket_device(&vm.0) else {
                    return send(Err("the machine has no vsock device".into()));
                };
                let send = OnQueue(send);
                let block = RcBlock::new(move |connection: *mut VZVirtioSocketConnection, error: *mut NSError| {
                    let result = match connection.as_ref() {
                        Some(connection) => raw_of(connection, port).ok_or_else(|| "no descriptor".to_string()),
                        None => Err(words_of(error)),
                    };
                    (send.0)(result);
                });
                device.connectToPort_completionHandler(port, &block);
            }
        });
        match tokio::time::timeout(Duration::from_secs(10), rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err("the machine's queue ended".into()),
            Err(_) => Err(format!("the machine did not answer on port {port}")),
        }
    }

    /// Its state now.
    pub async fn state(&self) -> MachineState {
        let vm = self.vm.clone();
        let queue = self.queue.clone();
        tokio::task::spawn_blocking(move || {
            let mut state = MachineState::Other;
            // SAFETY: on the machine's queue.
            queue.exec_sync(|| state = state_of(unsafe { vm.0.state() }));
            state
        })
        .await
        .unwrap_or(MachineState::Other)
    }

    /// Off at once, as a power cord pulled: after the machine was asked to stop and did not.
    pub async fn stop(&self) -> Result<(), String> {
        let (tx, rx) = oneshot::channel::<Result<(), String>>();
        let tx = OnQueue(Mutex::new(Some(tx)));
        let vm = self.vm.clone();
        self.queue.exec_async(move || {
            let tx = Arc::new(tx);
            let send = move |result: Result<(), String>| {
                if let Some(tx) = tx.0.lock().ok().and_then(|mut tx| tx.take()) {
                    let _ = tx.send(result);
                }
            };
            // SAFETY: on the machine's queue; `canStop` first, the framework throws otherwise.
            unsafe {
                if !vm.0.canStop() {
                    return send(Ok(()));
                }
                let send = OnQueue(send);
                let block = RcBlock::new(move |error: *mut NSError| {
                    (send.0)(if error.is_null() { Ok(()) } else { Err(words_of(error)) });
                });
                vm.0.stopWithCompletionHandler(&block);
            }
        });
        tokio::time::timeout(Duration::from_secs(10), rx)
            .await
            .map_err(|_| "the machine did not stop".to_string())?
            .map_err(|_| "the machine's queue ended".to_string())?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// By hand only, on a Mac, with the test binary signed with com.apple.security.virtualization
    /// (`codesign -s - -f --entitlements desktop/src-tauri/entitlements.plist <binary>`): a kernel (Docker Desktop's
    /// by default, MACHINE_TEST_KERNEL another) boots with an empty disk, writes to its console, and is switched off.
    #[tokio::test]
    #[ignore]
    async fn a_machine_starts_writes_its_console_and_is_switched_off() {
        let kernel = std::env::var("MACHINE_TEST_KERNEL")
            .unwrap_or_else(|_| "/Applications/Docker.app/Contents/Resources/linuxkit/kernel".into());
        let dir = tempfile::tempdir().unwrap();
        let disk = dir.path().join("disk.img");
        std::fs::File::create(&disk).unwrap().set_len(64 << 20).unwrap();
        let console = dir.path().join("console.log");
        let spec = MachineSpec {
            kernel: kernel.into(),
            disk,
            console: console.clone(),
            shares: vec![("probe".into(), dir.path().to_path_buf(), true)],
            cpus: 1,
            memory_mb: 512,
            command_line: "console=hvc0 loglevel=7".into(),
            listen: vec![7781],
        };
        let (tx, _rx) = mpsc::unbounded_channel();
        let machine = Machine::start(spec, tx).await.unwrap();
        let mut said = String::new();
        for _ in 0..100 {
            said = std::fs::read_to_string(&console).unwrap_or_default();
            // The console takes over after the kernel's first lines: the disk seen is the sign it runs.
            if said.contains("[vda]") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        assert!(said.contains("[vda]"), "the console said: {said}");
        let state = machine.state().await;
        assert!(matches!(state, MachineState::Running | MachineState::Stopped | MachineState::Error), "{state:?}");
        assert!(machine.connect(1024).await.is_err(), "nobody listens on 1024 in this machine");
        machine.stop().await.unwrap();
        assert_ne!(machine.state().await, MachineState::Running);
    }
}
