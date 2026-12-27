//! The computer's own ear and voice on a Mac (docs/plans/audio-interface-3.md, «К3»): the audio port the gateway's
//! voice channel stands on (`duowave::ear::port::AudioPort`).
//!
//! - One `AVAudioEngine`: the capture is a tap on its input node, the speech goes through its `AVAudioPlayerNode`, so
//!   the system's voice processing — the echo cancelling, noise suppression and gain FaceTime and Zoom use — knows
//!   what we play and takes it out of what we hear.
//! - A microphone chosen by name has no voice processing; neither has a Mac that refuses it. There the app cancels the echo
//!   itself (duowave-hearing's `echo::OwnEcho`, docs/plans/echo-canceller.md): a second tap, on the main mixer, tells it
//!   what is played, and the microphone's sound goes to the channel through it. While the system cancels, it stands
//!   aside.
//! - The capture comes in the input's own format; its first channel is taken and brought to 16 kHz mono here.
//! - With the word on (К10) the capture runs all the time, plain, without voice processing: switched on all the time
//!   it would hush other programs' music, and there is nothing to cancel while the computer is silent. It is switched
//!   on when the channel asks for it (we listen or speak) and off after. Each switch is a short gap in the sound.
//! - The engine runs only while there is something to hear or to play, and stops 3 seconds after.
//! - «The microphone is held by another program»: a process other than ours runs input (Core Audio's process objects,
//!   macOS 14 and later). An older macOS tells only that the default input runs somewhere
//!   (`kAudioDevicePropertyDeviceIsRunningSomewhere`); there our own engine running counts as ours, not a call.
//! - A notification goes through the app's notifications plugin.
//!
//! What this does on a real Mac — the formats voice processing gives, the gaps, the echo — is checked by hand.

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use block2::RcBlock;
use duowave::ear::port::{Access, AudioPort, Canceller, Echo, Frames, RATE};
use duowave_capture::Resampler;
use duowave_hearing::echo::OwnEcho;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, NSObjectProtocol};
use objc2::{sel, AllocAnyThread};
use objc2_avf_audio::{
    AVAudioApplication, AVAudioApplicationRecordPermission, AVAudioEngine, AVAudioFormat, AVAudioPCMBuffer,
    AVAudioPlayerNode, AVAudioTime, AVAudioVoiceProcessingOtherAudioDuckingConfiguration,
    AVAudioVoiceProcessingOtherAudioDuckingLevel,
};
use objc2_core_audio::{
    kAudioDevicePropertyDeviceIsRunningSomewhere, kAudioDevicePropertyStreams,
    kAudioHardwarePropertyDefaultInputDevice, kAudioHardwarePropertyDevices, kAudioHardwarePropertyProcessObjectList,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyScopeInput, kAudioObjectSystemObject, kAudioProcessPropertyBundleID,
    kAudioProcessPropertyIsRunningInput, kAudioProcessPropertyIsRunningOutput, kAudioProcessPropertyPID,
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID, AudioObjectPropertyAddress,
};
use objc2_foundation::NSString;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{mpsc, oneshot};

/// What the player plays: everything is brought to this rate first, so the player keeps one connection.
const PLAY_RATE: f64 = 48_000.0;

/// Audio Toolbox's `kAudioOutputUnitProperty_CurrentDevice` and `kAudioUnitScope_Global`: which device an I/O unit
/// hears with.
const CURRENT_DEVICE: u32 = 2000;
const SCOPE_GLOBAL: u32 = 0;

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioUnitSetProperty(
        unit: *mut std::ffi::c_void,
        id: u32,
        scope: u32,
        element: u32,
        data: *const std::ffi::c_void,
        size: u32,
    ) -> i32;
}
/// The engine stops this long after nothing is heard or played — counted from the end of the last sound.
const IDLE: Duration = Duration::from_secs(3);
/// A capture that has given no sound at all this long starts over (and again after as long, until sound comes).
const SILENT_CAPTURE: Duration = Duration::from_millis(1500);
/// Silence before the first sound of an engine just started: the output wakes up meanwhile (27.11, the trial of main:
/// a phrase played at the start was heard «from the middle»).
const LEAD_IN: Duration = Duration::from_millis(200);

/// A call into AVFAudio, its Objective-C exception caught: an error that names the call and gives AVFAudio's reason.
/// AVAudioEngine raises one instead of returning an error when a call does not fit its state (a second tap, a format
/// that no longer fits the input after it changed under the engine), and Rust cannot unwind through it: on a gateway
/// task the app aborted with «Rust cannot catch foreign exceptions» (04.12, the trial notch-wings-0412b, while macOS
/// asked about the microphone and the capture kept starting over).
fn guarded<R>(what: &str, call: impl FnOnce() -> R) -> Result<R, String> {
    objc2::exception::catch(AssertUnwindSafe(call)).map_err(|exception| match exception {
        Some(exception) => format!("{what}: {exception}"),
        None => format!("{what}: an exception without a reason"),
    })
}

/// The buffers the taps ask for; macOS gives them as long as it likes, up to 100 ms.
const TAPPED: u32 = 1024;

unsafe extern "C" {
    /// The host's clock now, the one a tap's times are told by.
    fn mach_absolute_time() -> u64;
}

/// When a tap's buffer began; `len`: how long it is, for one whose time is not told.
fn moment(when: &AVAudioTime, len: Duration) -> Instant {
    let now = Instant::now();
    // SAFETY: reads of the time's own properties, and of the host's clock.
    unsafe {
        if !when.isHostTimeValid() {
            return now.checked_sub(len).unwrap_or(now);
        }
        let (then, host) = (when.hostTime(), mach_absolute_time());
        let apart = Duration::try_from_secs_f64(AVAudioTime::secondsForHostTime(then.abs_diff(host)));
        let apart = apart.unwrap_or_default();
        if then > host {
            now + apart
        } else {
            now.checked_sub(apart).unwrap_or(now)
        }
    }
}

/// A tap's sound at 16 kHz for the canceller, with no sample lost between its buffers: `to_16k` leaves out a part of a
/// sample at each, and the canceller would hear that as a clock gone wrong.
#[derive(Default)]
struct Brought(Option<(u32, Resampler)>);

impl Brought {
    fn bring(&mut self, samples: &[f32], rate: f64) -> Vec<i16> {
        let rate = rate.round() as u32;
        if self.0.as_ref().is_none_or(|(was, _)| *was != rate) {
            self.0 = Resampler::new(rate).map(|resampler| (rate, resampler));
        }
        let mut brought = Vec::new();
        if let Some((_, resampler)) = self.0.as_mut() {
            resampler.push(samples, &mut brought);
        }
        brought
            .iter()
            .map(|sample| (sample.clamp(-1.0, 1.0) * 32767.0) as i16)
            .collect()
    }
}

/// One buffer less given to the player and not done yet; never below none.
fn one_less(playing: &AtomicUsize) {
    let mut now = playing.load(Ordering::SeqCst);
    while now > 0 {
        match playing.compare_exchange(now, now - 1, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => break,
            Err(seen) => now = seen,
        }
    }
}

/// The engine and its nodes. Objective-C objects are not `Send`; they are touched under the port's lock only.
struct Engine {
    engine: Retained<AVAudioEngine>,
    player: Retained<AVAudioPlayerNode>,
    format: Retained<AVAudioFormat>,
    voice: bool,
    tapped: bool,
    /// The tap on what is played, for the app's own canceller.
    told: bool,
    /// The input node was taken before the engine last started: only then does the engine open the microphone.
    input: bool,
}

// SAFETY: AVAudioEngine and its nodes may be used from any thread, one call at a time; every call is under the lock.
unsafe impl Send for Engine {}

/// The Mac's audio port.
pub struct MacPort {
    engine: Mutex<Option<Engine>>,
    /// Where the tap sends the captured frames: None — nobody listens.
    capture: Arc<Mutex<Option<mpsc::UnboundedSender<Vec<i16>>>>>,
    /// Bumped by every stop: a buffer that ends after it was not played to its end.
    stops: Arc<AtomicU64>,
    /// Buffers given to the player and not done yet.
    playing: Arc<AtomicUsize>,
    /// Voice processing switched on and working: the system cancels the echo.
    cancels: Arc<AtomicBool>,
    /// The app's own canceller, where the system does not, and whether it is switched on. None: its thread did not start.
    own: Option<Arc<OwnEcho>>,
    own_on: Arc<AtomicBool>,
    /// The last sound heard or played: a buffer's end counts too.
    last_use: Arc<Mutex<Instant>>,
    /// A capture began before the person answered macOS's question about the microphone: once they allow it, the
    /// capture starts over (27.11, the trial of main: «Слушаю» stayed on and nothing came after «Разрешить»).
    awaiting_access: AtomicBool,
    /// When the tap last gave a frame.
    frame_at: Arc<Mutex<Option<Instant>>>,
    /// When the capture going on began; None — no capture.
    capture_at: Mutex<Option<Instant>>,
    /// When a silent capture was last started over, and whether the log has said so for this capture.
    revived_at: Mutex<Option<Instant>>,
    revived_told: AtomicBool,
    /// The microphone chosen to listen with, by name (the first steps, «Слух»); None — the system's. Another one is
    /// heard without voice processing: Apple's echo cancelling takes the system's devices, and set on another one it
    /// may move the sound out too (28.11). The app's own canceller works there.
    input: Mutex<Option<String>>,
    /// The chosen microphone the engine refused: the system's listens until another is chosen (07.12: a refused one
    /// left the engine unable to start, and the capture tried again twice a second, deaf).
    refused: Mutex<Option<String>>,
    /// The chosen microphone changed while the engine ran: it is built anew once it rests.
    stale: AtomicBool,
    /// Who the log last said has the microphone (`mic_busy`): another program's bundle id, empty — unnamed.
    holder: Mutex<Option<String>>,
    app: AppHandle,
}

impl MacPort {
    /// The port, with its watch that stops the engine when it is idle.
    pub fn new(app: AppHandle) -> Arc<MacPort> {
        let capture: Arc<Mutex<Option<mpsc::UnboundedSender<Vec<i16>>>>> = Arc::new(Mutex::new(None));
        let to = capture.clone();
        let own = OwnEcho::new(move |pcm| {
            if let Some(sender) = to.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref() {
                let _ = sender.send(pcm);
            }
        });
        let port = Arc::new(MacPort {
            engine: Mutex::new(None),
            capture,
            stops: Arc::new(AtomicU64::new(0)),
            playing: Arc::new(AtomicUsize::new(0)),
            cancels: Arc::new(AtomicBool::new(true)),
            own: own.ok().map(Arc::new),
            own_on: Arc::new(AtomicBool::new(true)),
            last_use: Arc::new(Mutex::new(Instant::now())),
            awaiting_access: AtomicBool::new(false),
            frame_at: Arc::new(Mutex::new(None)),
            capture_at: Mutex::new(None),
            revived_at: Mutex::new(None),
            revived_told: AtomicBool::new(false),
            input: Mutex::new(None),
            refused: Mutex::new(None),
            stale: AtomicBool::new(false),
            holder: Mutex::new(None),
            app,
        });
        let watched = Arc::downgrade(&port);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let Some(port) = watched.upgrade() else { return };
            port.after_access();
            port.revive_capture();
            port.stop_when_idle();
        });
        port
    }

    /// macOS has not asked about the microphone yet (macOS 14 and later can tell).
    fn asking_access(&self) -> bool {
        AnyClass::get(c"AVAudioApplication").is_some()
            // SAFETY: the shared instance's read-only property.
            && unsafe { AVAudioApplication::sharedInstance().recordPermission() }
                == AVAudioApplicationRecordPermission::Undetermined
    }

    /// The person answered macOS's question: on «Разрешить» a capture going on starts over with a fresh engine — the
    /// one made before the answer gives nothing — as if the key were pressed again.
    fn after_access(&self) {
        if !self.awaiting_access.load(Ordering::SeqCst) || self.asking_access() {
            return;
        }
        self.awaiting_access.store(false, Ordering::SeqCst);
        // Not waiting for what plays: without the microphone the engine never played the «слушаю» tone, and its end
        // never came (27.11, the trial of main: the start over waited for it and never happened).
        if self.access() != Access::Granted || !self.capturing() {
            return;
        }
        self.restart_capture(Some("the microphone was allowed: the capture started over"));
    }

    /// A capture that gives no sound at all: macOS held it while it asked about the microphone, and a capture begun
    /// before the answer stays silent after «Разрешить» (27.11, the trial of main: macOS did not tell at once that the
    /// microphone was allowed). It starts over every `SILENT_CAPTURE` until sound comes.
    fn revive_capture(&self) {
        let began = *self.capture_at.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(began) = began else { return };
        if began.elapsed() < SILENT_CAPTURE || self.access() == Access::Denied {
            return;
        }
        let heard = self
            .frame_at
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_some_and(|at| at >= began);
        if heard {
            if self.revived_told.swap(false, Ordering::SeqCst) {
                self.note("the microphone gives sound now");
            }
            return;
        }
        {
            let mut revived = self.revived_at.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if revived.is_some_and(|at| at.elapsed() < SILENT_CAPTURE) {
                return;
            }
            *revived = Some(Instant::now());
        }
        let first = !self.revived_told.swap(true, Ordering::SeqCst);
        self.restart_capture(
            first.then_some("the microphone gives no sound (macOS asking?): the capture starts over until it does"),
        );
    }

    /// The capture going on starts over with a fresh engine; what played is ended as cut. `why` — for the log.
    fn restart_capture(&self, why: Option<&str>) {
        let mut slot = self.lock();
        let voice = slot.as_ref().is_some_and(|engine| engine.voice);
        self.discard(&mut slot);
        // The voice processing first, the tap after it: switching it on changes the input, and a tap put on before
        // gave nothing (27.11, the trial of main: every start over stayed silent after «Разрешить»).
        let restarted = self.engine(&mut slot).and_then(|engine| {
            let started = self.run(engine, voice, true);
            let tapped = self.tap(engine).and_then(|()| self.tap_played(engine));
            started.and_then(|started| tapped.map(|()| started))
        });
        if restarted.is_err() {
            // The next start over builds a fresh engine: AVFAudio may have raised in this one half way.
            self.discard(&mut slot);
        }
        drop(slot);
        match (restarted, why) {
            (Ok(_), Some(why)) => self.note(why),
            (Ok(_), None) => {}
            (Err(error), why) => self.note(&format!(
                "{}: the capture did not start over: {error}",
                why.unwrap_or("the microphone")
            )),
        }
    }

    /// The engine is left: what its player held ends as cut (stopping calls the buffers' handlers), its tap comes off,
    /// and the next use builds a fresh engine with the input as it is then. Also after AVFAudio raised: an engine that
    /// raised half way is not used again.
    fn discard(&self, slot: &mut Option<Engine>) {
        let Some(engine) = slot.take() else { return };
        self.stops.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the engine's calls, under the lock.
        let left = guarded("the audio engine left", || unsafe {
            engine.player.stop();
            if engine.tapped {
                engine.engine.inputNode().removeTapOnBus(0);
            }
            if engine.told {
                engine.engine.mainMixerNode().removeTapOnBus(0);
            }
            if engine.engine.isRunning() {
                engine.engine.stop();
            }
        });
        if let Err(error) = left {
            // The player's handlers may never be called now: nothing it held plays any more.
            self.playing.store(0, Ordering::SeqCst);
            if let Some(own) = &self.own {
                own.sounds(false);
            }
            self.note(&error);
        }
    }

    /// A line of the port's own in the gateway's log (the app's `[app …]` lines).
    fn note(&self, line: &str) {
        if let Some(gateway) = self.app.try_state::<Arc<crate::engine::Gateway>>() {
            gateway.note(line);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Engine>> {
        self.engine.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn used(&self) {
        *self.last_use.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Instant::now();
    }

    fn capturing(&self) -> bool {
        self.capture
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_some()
    }

    /// The engine, made the first time: the player attached and connected to the main mixer at PLAY_RATE.
    fn engine<'a>(&self, slot: &'a mut Option<Engine>) -> Result<&'a mut Engine, String> {
        // Another microphone was chosen: a resting engine is built anew with it (a running one finishes first).
        // SAFETY: the engine's read-only call, under the lock.
        if self.stale.load(Ordering::SeqCst)
            && slot
                .as_ref()
                .is_some_and(|engine| unsafe { !engine.engine.isRunning() })
        {
            *slot = None;
            self.stale.store(false, Ordering::SeqCst);
        }
        if slot.is_none() {
            // SAFETY: plain Objective-C object creation and graph building, under the lock.
            let made = guarded("the audio engine made", || unsafe {
                let engine = AVAudioEngine::new();
                let player = AVAudioPlayerNode::new();
                engine.attachNode(&player);
                let format =
                    AVAudioFormat::initStandardFormatWithSampleRate_channels(AVAudioFormat::alloc(), PLAY_RATE, 1)
                        .ok_or_else(|| "no audio format for the player".to_string())?;
                engine.connect_to_format(&player, &engine.mainMixerNode(), Some(&format));
                Ok::<Engine, String>(Engine {
                    engine,
                    player,
                    format,
                    voice: false,
                    tapped: false,
                    told: false,
                    input: false,
                })
            })??;
            *slot = Some(made);
        }
        slot.as_mut().ok_or_else(|| "no audio engine".to_string())
    }

    /// The engine runs, with voice processing as asked: switching it stops the engine for a moment. True — it was
    /// started now: the player is reset then (after the engine stopped, a player kept its old timeline: a buffer given
    /// to it did not sound, or sounded «from the middle», and its end never came — 27.11, the trial of main).
    fn run(&self, engine: &mut Engine, voice: bool, listen: bool) -> Result<bool, String> {
        let chosen = self.chosen_device();
        // A chosen microphone is heard plainly, with no voice processing: the app cancels the echo there itself.
        let voice = voice && chosen.is_none();
        if chosen.is_some() {
            self.cancels.store(false, Ordering::Relaxed);
        }
        // SAFETY: the engine's calls, under the lock.
        let started = guarded("the audio engine started", || unsafe {
            let mut started = false;
            if engine.voice != voice {
                if engine.engine.isRunning() {
                    // Before the stop: it may end what plays at once, and that is cut, not said to its end.
                    self.stops.fetch_add(1, Ordering::SeqCst);
                    engine.engine.stop();
                }
                let input = engine.engine.inputNode();
                engine.input = true;
                match input.setVoiceProcessingEnabled_error(voice) {
                    Ok(()) => {
                        engine.voice = voice;
                        if voice {
                            self.cancels.store(true, Ordering::Relaxed);
                            // As little hush of other programs' sound as the system gives (macOS 14 and later).
                            if input.respondsToSelector(sel!(setVoiceProcessingOtherAudioDuckingConfiguration:)) {
                                input.setVoiceProcessingOtherAudioDuckingConfiguration(
                                    AVAudioVoiceProcessingOtherAudioDuckingConfiguration {
                                        enableAdvancedDucking: objc2::runtime::Bool::YES,
                                        duckingLevel: AVAudioVoiceProcessingOtherAudioDuckingLevel::Min,
                                    },
                                );
                            }
                        }
                    }
                    Err(error) => {
                        // Without it the port still hears and speaks, and the app cancels the echo itself.
                        if voice {
                            self.cancels.store(false, Ordering::Relaxed);
                        }
                        eprintln!("voice processing: {}", error.localizedDescription());
                    }
                }
            }
            if listen && !engine.input {
                // The input node taken before the start: an engine started without it never opens the microphone, and
                // a tap put on it later gets nothing (07.12, «Слушать слово»: the capture without voice processing,
                // on an engine built fresh, stayed silent; the voice processing's switch had always taken it).
                if engine.engine.isRunning() {
                    self.stops.fetch_add(1, Ordering::SeqCst);
                    engine.engine.stop();
                }
                let _ = engine.engine.inputNode();
                engine.input = true;
            }
            if !engine.engine.isRunning() {
                if let Some((device, name)) = &chosen {
                    let unit = engine.engine.inputNode().audioUnit();
                    let status = AudioUnitSetProperty(
                        unit.cast(),
                        CURRENT_DEVICE,
                        SCOPE_GLOBAL,
                        0,
                        NonNull::from(device).cast().as_ptr(),
                        std::mem::size_of::<AudioObjectID>() as u32,
                    );
                    if status != 0 {
                        // The engine cannot start after this: the next one is built without the choice.
                        *self.refused.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(name.clone());
                        self.note(&format!(
                            "the microphone «{name}» was not taken ({status}): the system's one listens until another is chosen"
                        ));
                        return Err(format!("the microphone «{name}» was not taken ({status})"));
                    }
                }
                engine.engine.prepare();
                engine
                    .engine
                    .startAndReturnError()
                    .map_err(|error| error.localizedDescription().to_string())?;
                started = true;
                // What the player held from before ends here, as cut.
                self.stops.fetch_add(1, Ordering::SeqCst);
                engine.player.stop();
            }
            Ok::<bool, String>(started)
        })??;
        self.used();
        Ok(started)
    }

    /// The tap on the input: its first channel, at 16 kHz, to whoever listens.
    fn tap(&self, engine: &mut Engine) -> Result<(), String> {
        if engine.tapped {
            return Ok(());
        }
        let (capture, frame_at) = (self.capture.clone(), self.frame_at.clone());
        let (cancels, own, own_on) = (self.cancels.clone(), self.own.clone(), self.own_on.clone());
        if let Some(own) = &own {
            own.begins();
        }
        let brought = Mutex::new(Brought::default());
        let block = RcBlock::new(move |buffer: NonNull<AVAudioPCMBuffer>, when: NonNull<AVAudioTime>| {
            *frame_at.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Instant::now());
            // SAFETY: the buffer and its time are valid for the call.
            let Some((samples, rate, at)) = (unsafe { first_channel(buffer.as_ref(), when.as_ref()) }) else {
                return;
            };
            if let Some(own) = own.as_ref().filter(|_| at_work(&cancels, &own_on)) {
                let mut brought = brought.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                return own.heard(at, brought.bring(samples, rate));
            }
            let samples = to_16k(samples, rate);
            let sender = capture.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
            if let Some(sender) = sender {
                let _ = sender.send(samples);
            }
        });
        // SAFETY: the engine's calls, under the lock; the block is retained by the node.
        guarded("the microphone's tap", || unsafe {
            let input = engine.engine.inputNode();
            input.installTapOnBus_bufferSize_format_block(0, TAPPED, None, RcBlock::as_ptr(&block));
        })?;
        engine.tapped = true;
        Ok(())
    }

    /// The tap on the main mixer, where the app cancels the echo itself: what is played, pauses too, with its time.
    fn tap_played(&self, engine: &mut Engine) -> Result<(), String> {
        if engine.told || !at_work(&self.cancels, &self.own_on) {
            return Ok(());
        }
        let Some(own) = self.own.clone() else { return Ok(()) };
        let (cancels, own_on) = (self.cancels.clone(), self.own_on.clone());
        let brought = Mutex::new(Brought::default());
        let block = RcBlock::new(move |buffer: NonNull<AVAudioPCMBuffer>, when: NonNull<AVAudioTime>| {
            if !at_work(&cancels, &own_on) {
                return;
            }
            // SAFETY: the buffer and its time are valid for the call.
            if let Some((samples, rate, at)) = unsafe { first_channel(buffer.as_ref(), when.as_ref()) } {
                let mut brought = brought.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                own.played(0, at, brought.bring(samples, rate));
            }
        });
        // SAFETY: the engine's calls, under the lock; the block is retained by the node.
        let tapped = guarded("the tap on the computer's voice", || unsafe {
            let mixer = engine.engine.mainMixerNode();
            mixer.installTapOnBus_bufferSize_format_block(0, TAPPED, None, RcBlock::as_ptr(&block));
        });
        if let Err(error) = tapped {
            // This engine is left, and the next capture does without the canceller: a voice does not cut the answer, and
            // the computer is not deaf.
            self.own_on.store(false, Ordering::Relaxed);
            return Err(error);
        }
        engine.told = true;
        Ok(())
    }

    /// Nothing heard and nothing played for a while: the engine stops (the orange dot goes out).
    fn stop_when_idle(&self) {
        if self.capturing() || self.playing.load(Ordering::Relaxed) > 0 {
            self.used();
            return;
        }
        if self
            .last_use
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .elapsed()
            < IDLE
        {
            return;
        }
        let mut slot = self.lock();
        // Once more under the lock: a phrase given to the player between the look above and the lock (27.11, the trial
        // of main) would never be played and never end — the channel said «Отвечаю» for good.
        if self.capturing()
            || self.playing.load(Ordering::SeqCst) > 0
            || self
                .last_use
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .elapsed()
                < IDLE
        {
            return;
        }
        let stopped = match slot.as_ref() {
            // SAFETY: the engine's calls, under the lock.
            Some(engine) => guarded("the idle audio engine stopped", || unsafe {
                if engine.engine.isRunning() {
                    engine.engine.stop();
                }
            }),
            None => Ok(()),
        };
        if let Err(error) = stopped {
            self.note(&error);
            self.discard(&mut slot);
        }
    }

    /// The chosen microphone if it is here now, with its name; None — the system's one, or the chosen one is gone
    /// (unplugged): the system's one listens then, with voice processing again.
    fn chosen_device(&self) -> Option<(AudioObjectID, String)> {
        let name = self
            .input
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()?;
        if self
            .refused
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_deref()
            == Some(name.as_str())
        {
            return None;
        }
        input_devices().into_iter().find(|(_, found)| *found == name)
    }

    /// DuoWave's own engine runs with the microphone open.
    fn own_input_runs(&self) -> bool {
        let slot = self.lock();
        // SAFETY: a read of the engine's state, under the lock.
        slot.as_ref()
            .is_some_and(|engine| engine.input && unsafe { engine.engine.isRunning() })
    }

    /// The log says once who took the microphone and once that it is free again, not at every look.
    fn tell_holder(&self, holder: Option<&str>) {
        let mut told = self.holder.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if told.as_deref() == holder {
            return;
        }
        *told = holder.map(str::to_string);
        match holder {
            Some("") => self.note("the microphone is busy: another program runs it"),
            Some(holder) => self.note(&format!("the microphone is busy: {holder} runs it")),
            None => self.note("the microphone is free again"),
        }
    }

    /// The default input device: whether it runs somewhere — a call, a recorder.
    fn input_runs_somewhere() -> bool {
        let mut device: AudioObjectID = 0;
        let mut size = std::mem::size_of::<AudioObjectID>() as u32;
        let mut address = AudioObjectPropertyAddress {
            mSelector: kAudioHardwarePropertyDefaultInputDevice,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain,
        };
        // SAFETY: Core Audio's property read into a local of the size given.
        let found = unsafe {
            AudioObjectGetPropertyData(
                kAudioObjectSystemObject as AudioObjectID,
                NonNull::from(&mut address),
                0,
                std::ptr::null(),
                NonNull::from(&mut size),
                NonNull::from(&mut device).cast(),
            )
        };
        if found != 0 || device == 0 {
            return false;
        }
        let mut running: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        address.mSelector = kAudioDevicePropertyDeviceIsRunningSomewhere;
        // SAFETY: as above.
        let read = unsafe {
            AudioObjectGetPropertyData(
                device,
                NonNull::from(&mut address),
                0,
                std::ptr::null(),
                NonNull::from(&mut size),
                NonNull::from(&mut running).cast(),
            )
        };
        read == 0 && running != 0
    }
}

/// The app's own canceller is the one to work: it is switched on, and the system does not cancel.
fn at_work(cancels: &AtomicBool, own_on: &AtomicBool) -> bool {
    own_on.load(Ordering::Relaxed) && !cancels.load(Ordering::Relaxed)
}

/// A tap's buffer: its first channel, its rate and when it began; None — an empty one.
///
/// # Safety
/// The buffer's data is read for as long as the buffer is borrowed: nothing may write to it meanwhile.
unsafe fn first_channel<'a>(buffer: &'a AVAudioPCMBuffer, when: &AVAudioTime) -> Option<(&'a [f32], f64, Instant)> {
    let frames = buffer.frameLength() as usize;
    let rate = buffer.format().sampleRate();
    let channels = buffer.floatChannelData();
    if channels.is_null() || frames == 0 || rate <= 0.0 {
        return None;
    }
    let first = (*channels).as_ptr();
    let at = moment(when, Duration::from_secs_f64(frames as f64 / rate));
    Some((std::slice::from_raw_parts(first, frames), rate, at))
}

/// The programs other than DuoWave that run input now (`kAudioProcessPropertyIsRunningInput`) or output, by their bundle id (empty when Core Audio names none); None —
/// this macOS does not list the processes that use audio (Core Audio's process objects came with macOS 14).
fn others_on(running: u32) -> Option<Vec<String>> {
    let mut address = AudioObjectPropertyAddress {
        mSelector: kAudioHardwarePropertyProcessObjectList,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut size: u32 = 0;
    // SAFETY: Core Audio's size read into a local.
    let sized = unsafe {
        AudioObjectGetPropertyDataSize(
            kAudioObjectSystemObject as AudioObjectID,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
        )
    };
    if sized != 0 {
        return None;
    }
    let count = size as usize / std::mem::size_of::<AudioObjectID>();
    let mut processes: Vec<AudioObjectID> = vec![0; count];
    if count > 0 {
        // SAFETY: the read fills the vector, of the size given.
        let read = unsafe {
            AudioObjectGetPropertyData(
                kAudioObjectSystemObject as AudioObjectID,
                NonNull::from(&mut address),
                0,
                std::ptr::null(),
                NonNull::from(&mut size),
                NonNull::from(processes.as_mut_slice()).cast(),
            )
        };
        if read != 0 {
            return None;
        }
        processes.truncate(size as usize / std::mem::size_of::<AudioObjectID>());
    }
    let own = std::process::id() as i32;
    Some(
        processes
            .into_iter()
            .filter(|process| process_u32(*process, running) == Some(1))
            .filter(|process| process_u32(*process, kAudioProcessPropertyPID).map(|pid| pid as i32) != Some(own))
            .map(|process| object_string(process, kAudioProcessPropertyBundleID).unwrap_or_default())
            .collect(),
    )
}

/// A 32-bit property of an audio object (a process's pid is a pid_t, read the same way).
fn process_u32(object: AudioObjectID, selector: u32) -> Option<u32> {
    let mut address = AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: Core Audio's property read into a local of the size given.
    let read = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (read == 0).then_some(value)
}

/// The microphones: Core Audio's devices that have an input stream, with their names.
fn input_devices() -> Vec<(AudioObjectID, String)> {
    let mut address = AudioObjectPropertyAddress {
        mSelector: kAudioHardwarePropertyDevices,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut size: u32 = 0;
    // SAFETY: Core Audio's size read into a local.
    let sized = unsafe {
        AudioObjectGetPropertyDataSize(
            kAudioObjectSystemObject as AudioObjectID,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
        )
    };
    let count = size as usize / std::mem::size_of::<AudioObjectID>();
    if sized != 0 || count == 0 {
        return Vec::new();
    }
    let mut devices: Vec<AudioObjectID> = vec![0; count];
    // SAFETY: the read fills the vector, of the size given.
    let read = unsafe {
        AudioObjectGetPropertyData(
            kAudioObjectSystemObject as AudioObjectID,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(devices.as_mut_slice()).cast(),
        )
    };
    if read != 0 {
        return Vec::new();
    }
    devices.truncate(size as usize / std::mem::size_of::<AudioObjectID>());
    devices
        .into_iter()
        .filter(|device| has_input(*device))
        .filter_map(|device| device_name(device).map(|name| (device, name)))
        .collect()
}

/// Whether a device has an input stream: a microphone, not only speakers.
fn has_input(device: AudioObjectID) -> bool {
    let mut address = AudioObjectPropertyAddress {
        mSelector: kAudioDevicePropertyStreams,
        mScope: kAudioObjectPropertyScopeInput,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut size: u32 = 0;
    // SAFETY: Core Audio's size read into a local.
    let read = unsafe {
        AudioObjectGetPropertyDataSize(
            device,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
        )
    };
    read == 0 && size > 0
}

/// A device's name, as macOS shows it in «Звук» (the browser gives the same name to the panel's microphone list).
fn device_name(device: AudioObjectID) -> Option<String> {
    object_string(device, kAudioObjectPropertyName)
}

/// A string property of an audio object: a device's name, a process's bundle id.
fn object_string(object: AudioObjectID, selector: u32) -> Option<String> {
    let mut address = AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut name: *mut NSString = std::ptr::null_mut();
    let mut size = std::mem::size_of::<*mut NSString>() as u32;
    // SAFETY: Core Audio writes a CFString reference the caller owns into a local of the size given.
    let read = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut name).cast(),
        )
    };
    if read != 0 || name.is_null() {
        return None;
    }
    // SAFETY: the CFString is the same object as an NSString (toll-free bridged) and is ours to release.
    let name = unsafe { Retained::from_raw(name) }?;
    Some(name.to_string())
}

/// The first channel of a capture, from its rate to 16 kHz, as 16-bit samples.
fn to_16k(samples: &[f32], rate: f64) -> Vec<i16> {
    let step = rate / f64::from(RATE);
    let count = (samples.len() as f64 / step).floor() as usize;
    (0..count)
        .map(|i| {
            let at = i as f64 * step;
            let low = at.floor() as usize;
            let high = (low + 1).min(samples.len() - 1);
            let part = (at - low as f64) as f32;
            let value = samples[low] * (1.0 - part) + samples[high] * part;
            (value.clamp(-1.0, 1.0) * 32767.0) as i16
        })
        .collect()
}

/// Samples of a voice at its rate, brought to the player's rate as floats.
fn to_play(samples: &[i16], rate: u32) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    let step = f64::from(rate.max(1)) / PLAY_RATE;
    let count = (samples.len() as f64 / step).floor() as usize;
    (0..count)
        .map(|i| {
            let at = i as f64 * step;
            let low = at.floor() as usize;
            let high = (low + 1).min(samples.len() - 1);
            let part = at - low as f64;
            ((f64::from(samples[low]) * (1.0 - part) + f64::from(samples[high]) * part) / 32768.0) as f32
        })
        .collect()
}

impl AudioPort for MacPort {
    fn inputs(&self) -> Vec<String> {
        input_devices().into_iter().map(|(_, name)| name).collect()
    }

    fn set_input(&self, name: Option<&str>) {
        let name = name.map(str::to_string);
        {
            let mut chosen = self.input.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if *chosen == name {
                return;
            }
            // Known before the first capture with it: whether a voice may cut the answer is asked earlier.
            self.cancels.store(name.is_none(), Ordering::Relaxed);
            *chosen = name;
        }
        if let Some(own) = &self.own {
            own.devices();
        }
        *self.refused.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        // The engine is built anew with it: at its next use if it rests, after it stops if it runs.
        self.stale.store(true, Ordering::SeqCst);
        self.note("another microphone was chosen: the next capture takes it");
    }

    fn start_capture(&self, voice: bool) -> Result<Frames, String> {
        // A chosen microphone is heard plainly (`run`): the tap is not moved for a voice processing that stays off.
        let voice = voice && self.chosen_device().is_none();
        if self.asking_access() {
            self.awaiting_access.store(true, Ordering::SeqCst);
        }
        let (sender, receiver) = mpsc::unbounded_channel();
        *self.capture.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(sender);
        *self.capture_at.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Instant::now());
        let mut slot = self.lock();
        // From voice processing to the plain capture («Слушать слово» after a talk): a fresh engine, not the switch —
        // the input switched off on a running engine gave no sound (07.12). Not while something plays: it would be cut.
        if !voice && slot.as_ref().is_some_and(|engine| engine.voice) && self.playing.load(Ordering::SeqCst) == 0 {
            self.discard(&mut slot);
        }
        let started = self.engine(&mut slot).and_then(|engine| {
            // The voice processing switched first, the tap after it: a tap put on before the switch gives nothing.
            if engine.voice != voice && engine.tapped {
                // SAFETY: the engine's calls, under the lock.
                guarded("the microphone's tap taken off", || unsafe {
                    engine.engine.inputNode().removeTapOnBus(0)
                })?;
                engine.tapped = false;
            }
            self.run(engine, voice, true)?;
            self.tap(engine)?;
            self.tap_played(engine)
        });
        if let Err(error) = started {
            *self.capture.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
            *self.capture_at.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
            // The next capture builds a fresh engine: AVFAudio may have raised in this one half way.
            self.discard(&mut slot);
            return Err(error);
        }
        Ok(receiver)
    }

    fn stop_capture(&self) {
        *self.capture.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        *self.capture_at.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        let mut slot = self.lock();
        let off = match slot.as_mut() {
            Some(engine) if engine.tapped => {
                engine.tapped = false;
                // SAFETY: the engine's calls, under the lock.
                guarded("the microphone's tap taken off", || unsafe {
                    engine.engine.inputNode().removeTapOnBus(0)
                })
            }
            _ => Ok(()),
        };
        if let Err(error) = off {
            self.note(&error);
            self.discard(&mut slot);
        }
        self.used();
    }

    fn play(&self, samples: Vec<i16>, rate: u32) -> Pin<Box<dyn Future<Output = bool> + Send + 'static>> {
        let played = to_play(&samples, rate);
        if played.is_empty() {
            return Box::pin(async { true });
        }
        let (done_by, done) = oneshot::channel::<()>();
        let generation;
        let scheduled = {
            let mut slot = self.lock();
            let voice = slot.as_ref().is_some_and(|engine| engine.voice);
            let started = match self.engine(&mut slot).and_then(|engine| self.run(engine, voice, false)) {
                Ok(started) => started,
                Err(error) => {
                    self.note(&format!("the computer's voice: {error}"));
                    // A fresh engine for the next phrase: AVFAudio may have raised in this one half way.
                    self.discard(&mut slot);
                    return Box::pin(async { false });
                }
            };
            let Some(engine) = slot.as_mut() else {
                return Box::pin(async { false });
            };
            // A start (and its player's reset) counts from here.
            generation = self.stops.load(Ordering::SeqCst);
            let lead = if started {
                (LEAD_IN.as_secs_f64() * PLAY_RATE) as usize
            } else {
                0
            };
            let frames = lead + played.len();
            // SAFETY: a buffer of the player's format, filled within its capacity.
            let buffer = unsafe {
                let Some(buffer) = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(
                    AVAudioPCMBuffer::alloc(),
                    &engine.format,
                    frames as u32,
                ) else {
                    return Box::pin(async { false });
                };
                buffer.setFrameLength(frames as u32);
                let channels = buffer.floatChannelData();
                if channels.is_null() {
                    return Box::pin(async { false });
                }
                let first = (*channels).as_ptr();
                std::ptr::write_bytes(first, 0, lead);
                std::ptr::copy_nonoverlapping(played.as_ptr(), first.add(lead), played.len());
                buffer
            };
            let done_by = Mutex::new(Some(done_by));
            let (playing, last_use) = (self.playing.clone(), self.last_use.clone());
            playing.fetch_add(1, Ordering::SeqCst);
            let own = self.own.clone();
            if let Some(own) = &own {
                own.sounds(true);
            }
            let finished = RcBlock::new(move || {
                if let Some(done_by) = done_by.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
                    one_less(&playing);
                    if let Some(own) = own.as_ref().filter(|_| playing.load(Ordering::SeqCst) == 0) {
                        own.sounds(false);
                    }
                    // The idle stop counts from the end of the sound, not from its start: between two phrases the
                    // engine is not stopped under the next one.
                    *last_use.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Instant::now();
                    let _ = done_by.send(());
                }
            });
            let mut handed = false;
            // SAFETY: the engine's calls, under the lock.
            let given = guarded("the computer's voice", || unsafe {
                engine
                    .player
                    .scheduleBuffer_completionHandler(&buffer, RcBlock::as_ptr(&finished));
                handed = true;
                if !engine.player.isPlaying() {
                    engine.player.play();
                }
            });
            if let Err(error) = given {
                if !handed {
                    // Never given to the player: its handler is never called.
                    one_less(&self.playing);
                    if let Some(own) = self.own.as_ref().filter(|_| self.playing.load(Ordering::SeqCst) == 0) {
                        own.sounds(false);
                    }
                }
                self.note(&error);
                self.discard(&mut slot);
                return Box::pin(async { false });
            }
            true
        };
        let stops = self.stops.clone();
        Box::pin(async move { scheduled && done.await.is_ok() && stops.load(Ordering::SeqCst) == generation })
    }

    fn pause(&self) {
        let mut slot = self.lock();
        let paused = match slot.as_ref() {
            // SAFETY: the engine's calls, under the lock.
            Some(engine) => guarded("the computer's voice paused", || unsafe { engine.player.pause() }),
            None => Ok(()),
        };
        if let Err(error) = paused {
            self.note(&error);
            self.discard(&mut slot);
        }
    }

    fn resume(&self) {
        let mut slot = self.lock();
        let resumed = match slot.as_ref() {
            // SAFETY: the engine's calls, under the lock.
            Some(engine) => guarded("the computer's voice resumed", || unsafe { engine.player.play() }),
            None => Ok(()),
        };
        if let Err(error) = resumed {
            self.note(&error);
            self.discard(&mut slot);
        }
    }

    fn stop_playing(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        let mut slot = self.lock();
        let stopped = match slot.as_ref() {
            // SAFETY: the engine's calls, under the lock; stopping calls the buffers' completion handlers.
            Some(engine) => guarded("the computer's voice stopped", || unsafe { engine.player.stop() }),
            None => Ok(()),
        };
        if let Err(error) = stopped {
            self.note(&error);
            self.discard(&mut slot);
        }
    }

    fn echo(&self) -> Echo {
        if self.cancels.load(Ordering::Relaxed) {
            Echo::System
        } else if self.own.is_some() && self.own_on.load(Ordering::Relaxed) {
            Echo::Software
        } else {
            Echo::Nobody
        }
    }

    fn canceller(&self) -> Option<Canceller> {
        // A Mac on Intel has no Silero in its build (Cargo.toml): with nothing to tell a voice by, the scraps of the
        // computer's own speech stop its answer now and then, so there it is on trial.
        let trusted = if cfg!(target_arch = "aarch64") {
            Canceller::Working
        } else {
            Canceller::Trial
        };
        self.own.as_ref().map(|_| trusted)
    }

    fn set_canceller(&self, on: bool) {
        // The tap on what is played comes with the next capture.
        self.own_on.store(on, Ordering::Relaxed);
        if let Some(own) = &self.own {
            own.begins();
        }
    }

    fn echo_taken(&self) -> Option<i32> {
        let own = self.own.as_ref().filter(|_| self.echo() == Echo::Software)?;
        own.taken()
    }

    /// Another program has the microphone: a call, a recorder. DuoWave's own engine is not one (17.12: it runs on for
    /// `IDLE` after it played, and the device's «runs somewhere» took it for a call and ended the screen's session).
    fn mic_busy(&self) -> bool {
        if self.capturing() {
            return false;
        }
        let holder = match others_on(kAudioProcessPropertyIsRunningInput) {
            Some(others) => others.into_iter().next(),
            // An older macOS tells only the device: while DuoWave's own engine holds it, the microphone is ours.
            None => (!self.own_input_runs() && MacPort::input_runs_somewhere()).then(String::new),
        };
        self.tell_holder(holder.as_deref());
        holder.is_some()
    }

    fn others_sound(&self) -> Option<bool> {
        others_on(kAudioProcessPropertyIsRunningOutput).map(|others| !others.is_empty())
    }

    fn access(&self) -> Access {
        // AVAudioApplication is there from macOS 14; on 13 the first capture asks, and a refusal fails it.
        if AnyClass::get(c"AVAudioApplication").is_none() {
            return Access::Unknown;
        }
        // SAFETY: the shared instance's read-only property.
        let permission = unsafe { AVAudioApplication::sharedInstance().recordPermission() };
        match permission {
            AVAudioApplicationRecordPermission::Granted => Access::Granted,
            AVAudioApplicationRecordPermission::Denied => Access::Denied,
            _ => Access::Unknown,
        }
    }

    fn notify(&self, title: &str, body: &str) {
        let (app, title, body) = (self.app.clone(), title.to_string(), body.to_string());
        let _ = self.app.run_on_main_thread(move || {
            let _ = app.notification().builder().title(title).body(body).show();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_avfaudio_exception_becomes_an_error() {
        // A second tap on one bus: AVFAudio raises instead of returning an error. On a gateway task such an exception
        // aborted the app (04.12).
        // SAFETY: the test's own engine, on this thread.
        let failed = unsafe {
            let engine = AVAudioEngine::new();
            let mixer = engine.mainMixerNode();
            let block = RcBlock::new(|_: NonNull<AVAudioPCMBuffer>, _: NonNull<AVAudioTime>| {});
            mixer.installTapOnBus_bufferSize_format_block(0, 1024, None, RcBlock::as_ptr(&block));
            guarded("the second tap", || {
                mixer.installTapOnBus_bufferSize_format_block(0, 1024, None, RcBlock::as_ptr(&block))
            })
        };
        let error = failed.expect_err("AVFAudio raises on a second tap");
        assert!(
            error.starts_with("the second tap: required condition is false"),
            "{error}"
        );
    }

    #[test]
    fn a_tap_s_sound_loses_no_sample_between_its_buffers_and_keeps_its_moment() {
        let mut brought = Brought::default();
        let count: usize = (0..480).map(|_| brought.bring(&[0.1; 1000], 48_000.0).len()).sum();
        assert!((159_900..=160_000).contains(&count), "{count} of ten seconds");

        // SAFETY: a time made of the host's clock.
        let (early, late, none) = unsafe {
            let host = mach_absolute_time();
            let ticks = AVAudioTime::hostTimeForSeconds(0.25);
            let made = |host| AVAudioTime::initWithHostTime(AVAudioTime::alloc(), host);
            let none = AVAudioTime::initWithSampleTime_atRate(AVAudioTime::alloc(), 0, 48_000.0);
            (made(host - ticks), made(host + ticks), none)
        };
        let now = Instant::now();
        let block = Duration::from_millis(100);
        let close = |at: Instant, wanted: Instant| at.max(wanted) - at.min(wanted) < Duration::from_millis(50);
        assert!(close(moment(&early, block), now - Duration::from_millis(250)));
        assert!(close(moment(&late, block), now + Duration::from_millis(250)));
        assert!(
            close(moment(&none, block), now - block),
            "no host time: it has just ended"
        );
    }

    #[test]
    fn a_capture_comes_to_16_khz_and_a_voice_to_the_player_s_rate() {
        let second: Vec<f32> = (0..48_000).map(|i| ((i as f32) / 48.0).sin() * 0.5).collect();
        assert_eq!(to_16k(&second, 48_000.0).len(), 16_000);
        assert_eq!(to_16k(&second[..44_100], 44_100.0).len(), 16_000);
        let voice = vec![1000i16; 24_000];
        let played = to_play(&voice, 24_000);
        assert_eq!(played.len(), 48_000);
        assert!((played[100] - 1000.0 / 32768.0).abs() < 1e-6);
    }
}
