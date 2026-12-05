//! The computer's own sound muted while the person dictates, as Handy's «Mute while recording» does: the default
//! output's mute switch, the same one the keyboard's mute key turns. Sound that was muted already is left alone, and
//! only a mute made here is taken back.
//!
//! - macOS: Core Audio's mute of the default output device; AppleScript's `set volume` for a device whose mute Core
//!   Audio cannot set.
//! - Windows: the default render endpoint's volume (IAudioEndpointVolume).
//! - Linux: PipeWire's `wpctl`, else PulseAudio's `pactl`.

use std::sync::Mutex;

/// Whether the sound is muted by this program now, so that it gives back only its own mute.
pub struct OutputMute {
    ours: Mutex<bool>,
}

impl Default for OutputMute {
    fn default() -> Self {
        OutputMute::new()
    }
}

impl OutputMute {
    pub const fn new() -> OutputMute {
        OutputMute { ours: Mutex::new(false) }
    }

    /// Mutes the default output, unless it is muted already or the system cannot tell.
    pub fn mute(&self) {
        let mut ours = self.ours.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if *ours {
            return;
        }
        match system::muted() {
            Some(false) => match system::set_muted(true) {
                Ok(()) => *ours = true,
                Err(problem) => tracing::warn!(target: "dictation", "the sound was not muted: {problem}"),
            },
            Some(true) => {}
            None => tracing::info!(target: "dictation", "the sound cannot be muted on this computer"),
        }
    }

    /// Gives the sound back, if it was muted here.
    pub fn restore(&self) {
        let mut ours = self.ours.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !std::mem::take(&mut *ours) {
            return;
        }
        if let Err(problem) = system::set_muted(false) {
            tracing::warn!(target: "dictation", "the sound was not given back: {problem}");
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::process::Command;
    use std::ptr::{null, NonNull};

    use objc2_core_audio::{
        kAudioDevicePropertyMute, kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyElementMain,
        kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject,
        kAudioObjectUnknown, AudioObjectGetPropertyData, AudioObjectHasProperty, AudioObjectID,
        AudioObjectIsPropertySettable, AudioObjectPropertyAddress, AudioObjectSetPropertyData,
    };

    fn default_output() -> Option<AudioObjectID> {
        let address = AudioObjectPropertyAddress {
            mSelector: kAudioHardwarePropertyDefaultOutputDevice,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain,
        };
        let mut device: AudioObjectID = kAudioObjectUnknown;
        let mut size = size_of::<AudioObjectID>() as u32;
        // SAFETY: the property takes no qualifier and gives an AudioObjectID, which `device` holds.
        let status = unsafe {
            AudioObjectGetPropertyData(
                kAudioObjectSystemObject as AudioObjectID,
                NonNull::from(&address),
                0,
                null(),
                NonNull::from(&mut size),
                NonNull::from(&mut device).cast(),
            )
        };
        (status == 0 && device != kAudioObjectUnknown).then_some(device)
    }

    const MUTE: AudioObjectPropertyAddress = AudioObjectPropertyAddress {
        mSelector: kAudioDevicePropertyMute,
        mScope: kAudioObjectPropertyScopeOutput,
        mElement: kAudioObjectPropertyElementMain,
    };

    /// The default output, when Core Audio can set its mute.
    fn mutable_output() -> Option<AudioObjectID> {
        let device = default_output()?;
        // SAFETY: plain questions about a property of a device id; a gone device answers with an error.
        let has = unsafe { AudioObjectHasProperty(device, NonNull::from(&MUTE)) };
        let mut settable: u8 = 0;
        let status =
            unsafe { AudioObjectIsPropertySettable(device, NonNull::from(&MUTE), NonNull::from(&mut settable)) };
        (has && status == 0 && settable != 0).then_some(device)
    }

    pub fn muted() -> Option<bool> {
        let Some(device) = mutable_output() else { return script_muted() };
        let mut muted: u32 = 0;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: the mute property gives a UInt32.
        let status = unsafe {
            AudioObjectGetPropertyData(
                device,
                NonNull::from(&MUTE),
                0,
                null(),
                NonNull::from(&mut size),
                NonNull::from(&mut muted).cast(),
            )
        };
        (status == 0).then_some(muted != 0)
    }

    pub fn set_muted(on: bool) -> Result<(), String> {
        let Some(device) = mutable_output() else { return script_set_muted(on) };
        let value: u32 = on.into();
        // SAFETY: the mute property takes a UInt32, which `value` holds through the call.
        let status = unsafe {
            AudioObjectSetPropertyData(
                device,
                NonNull::from(&MUTE),
                0,
                null(),
                size_of::<u32>() as u32,
                NonNull::from(&value).cast::<c_void>(),
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err(format!("Core Audio answered {status}"))
        }
    }

    fn script(line: &str) -> Option<String> {
        let output = Command::new("osascript").args(["-e", line]).output().ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn script_muted() -> Option<bool> {
        match script("output muted of (get volume settings)")?.as_str() {
            "true" => Some(true),
            "false" => Some(false),
            // "missing value": the device has no mute at all.
            _ => None,
        }
    }

    fn script_set_muted(on: bool) -> Result<(), String> {
        script(if on { "set volume output muted true" } else { "set volume output muted false" })
            .map(drop)
            .ok_or_else(|| "AppleScript could not set the mute".to_string())
    }
}

#[cfg(windows)]
mod system {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    /// Runs `work` with the default render endpoint's volume on a thread of its own, so that COM is set up there the
    /// way it needs and the caller's thread is left as it was.
    fn with_endpoint<T: Send + 'static>(
        work: impl FnOnce(&IAudioEndpointVolume) -> windows::core::Result<T> + Send + 'static,
    ) -> Result<T, String> {
        std::thread::spawn(move || {
            // SAFETY: COM is started and ended on this thread, and the interfaces are dropped before it ends.
            unsafe {
                let started = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                let result = (|| {
                    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                    let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
                    let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
                    work(&volume)
                })();
                if started {
                    CoUninitialize();
                }
                result.map_err(|error| error.to_string())
            }
        })
        .join()
        .map_err(|_| "the mute's thread failed".to_string())?
    }

    pub fn muted() -> Option<bool> {
        // SAFETY: a plain call on a live interface.
        with_endpoint(|volume| unsafe { volume.GetMute() }.map(|muted| muted.as_bool())).ok()
    }

    pub fn set_muted(on: bool) -> Result<(), String> {
        // SAFETY: a plain call on a live interface, with no event context.
        with_endpoint(move |volume| unsafe { volume.SetMute(on, std::ptr::null()) })
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::process::Command;

    fn run(program: &str, args: &[&str]) -> Option<String> {
        let output = Command::new(program).args(args).output().ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    }

    pub fn muted() -> Option<bool> {
        if let Some(volume) = run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
            return Some(volume.contains("[MUTED]"));
        }
        let mute = run("pactl", &["get-sink-mute", "@DEFAULT_SINK@"])?;
        Some(mute.trim().ends_with("yes"))
    }

    pub fn set_muted(on: bool) -> Result<(), String> {
        let flag = if on { "1" } else { "0" };
        run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", flag])
            .or_else(|| run("pactl", &["set-sink-mute", "@DEFAULT_SINK@", flag]))
            .map(drop)
            .ok_or_else(|| "neither wpctl nor pactl set the mute".to_string())
    }
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
mod system {
    pub fn muted() -> Option<bool> {
        None
    }

    pub fn set_muted(_on: bool) -> Result<(), String> {
        Err("this system has no mute the program knows".to_string())
    }
}
