//! Whether another program of this computer plays a sound now, on Windows and Linux (docs/plans/dangerous-yes.md, «When
//! it counts»): a film may say «да», so a yes by voice to the most dangerous counts only in the quiet. A Mac asks Core
//! Audio (audio_port.rs). None — the computer cannot tell, and then such a yes never counts.

/// Windows: its audio sessions on the output in use. The system's own sounds are a session too: they are not speech.
#[cfg(windows)]
pub fn others() -> Option<bool> {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

    let own = std::process::id();
    let sounding = move || -> windows::core::Result<bool> {
        // SAFETY: COM calls on interfaces this closure made and drops itself, in a thread where COM is on.
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let output = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let manager: IAudioSessionManager2 = output.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for at in 0..sessions.GetCount()? {
                let session = sessions.GetSession(at)?;
                if session.GetState()? != AudioSessionStateActive {
                    continue;
                }
                let session: IAudioSessionControl2 = session.cast()?;
                // S_OK: the system's own sounds.
                if session.IsSystemSoundsSession().0 != 0 && session.GetProcessId()? != own {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    };
    // A thread of its own: COM is set up per thread, and the caller's may have another kind of it.
    std::thread::spawn(move || {
        // SAFETY: the first COM call of a new thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().ok()?;
        sounding().ok()
    })
    .join()
    .ok()
    .flatten()
}

/// Linux: the sound server's streams (PulseAudio, or PipeWire that answers as it). No `pactl`: it cannot tell.
#[cfg(not(windows))]
pub fn others() -> Option<bool> {
    let told = duowave::utils::process::quiet_std("pactl")
        .args(["list", "sink-inputs"])
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    told.status
        .success()
        .then(|| plays(&String::from_utf8_lossy(&told.stdout), std::process::id()))
}

/// Whether a stream of another program plays: not corked, by its process.
#[cfg(any(test, not(windows)))]
fn plays(streams: &str, own: u32) -> bool {
    let own = format!("application.process.id = \"{own}\"");
    streams
        .split("Sink Input #")
        .skip(1)
        .any(|stream| stream.contains("Corked: no") && !stream.contains(&own))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_programs_stream_plays_unless_it_is_paused_or_ours() {
        let stream = |corked: &str, pid: u32| {
            format!(
                "Sink Input #{pid}\n\tDriver: PipeWire\n\tCorked: {corked}\n\tMute: no\n\tProperties:\n\t\t\
                 application.name = \"Firefox\"\n\t\tapplication.process.id = \"{pid}\"\n\n"
            )
        };
        assert!(!plays("", 7));
        assert!(plays(&stream("no", 41), 7));
        assert!(!plays(&stream("yes", 41), 7), "paused");
        assert!(
            !plays(&stream("no", 7), 7),
            "our own voice is told apart by the channel"
        );
        assert!(plays(&format!("{}{}", stream("no", 7), stream("no", 41)), 7));
    }
}
