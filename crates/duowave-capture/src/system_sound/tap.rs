//! What a Mac plays, through a Core Audio process tap of our own: every program's sound but this one's, mixed to
//! stereo, read through a private aggregate device.
//!
//! The tap is global (`initStereoGlobalTapButExcludeProcesses`): it takes what the programs play whatever output the
//! sound goes to, so a call heard on AirPods or a USB headset is meant to come through as well as one on the speakers.
//! This process is left out of it, so that what the program itself plays does not come back as the other side.
//!
//! The aggregate device that reads the tap is built as Apple's sample «Capturing system audio with Core Audio taps»
//! builds it: private to this process, the tap in its tap list with drift compensation, its start waiting for the
//! tap's first sound, and the default output as its main sub-device, the time source it runs on (Core Audio's «clock»
//! key is for clock devices, which an output is not). An output with an input of its own (AirPods, a USB headset) is
//! left out of the aggregate device: its microphone would come along as an input, and starting the device would open
//! it (AirPods drop to their call mode for that). Without it the tap runs on its own clock, as cpal's loopback does.
//! The default output is the one of the moment the tap opens: a later change of output is not followed.
//!
//! The aggregate device is read by an IOProc of our own rather than through cpal: cpal sets a physical stream format
//! on any device it opens for input, which on this device could reach the output inside it. The buffers go through
//! the same [`Intake`] as cpal's, timed by Core Audio's host time.
//!
//! Dropping the [`Tap`] stops the IOProc and removes it, then removes the aggregate device, then the tap.

use std::ffi::{c_void, CStr};
use std::mem::size_of;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::{null, null_mut, NonNull};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::PoisonError;
use std::time::Instant;

use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_core_audio::{
    kAudioAggregateDeviceIsPrivateKey, kAudioAggregateDeviceIsStackedKey, kAudioAggregateDeviceMainSubDeviceKey,
    kAudioAggregateDeviceNameKey, kAudioAggregateDeviceSubDeviceListKey, kAudioAggregateDeviceTapAutoStartKey,
    kAudioAggregateDeviceTapListKey, kAudioAggregateDeviceUIDKey, kAudioDevicePropertyDeviceUID,
    kAudioDevicePropertyNominalSampleRate, kAudioDevicePropertyStreams, kAudioHardwarePropertyDefaultOutputDevice,
    kAudioHardwarePropertyTranslatePIDToProcessObject, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeInput, kAudioObjectSystemObject, kAudioObjectUnknown,
    kAudioSubDeviceUIDKey, kAudioSubTapDriftCompensationKey, kAudioSubTapUIDKey, kAudioTapPropertyFormat,
    AudioConvertHostTimeToNanos, AudioDeviceCreateIOProcID, AudioDeviceDestroyIOProcID, AudioDeviceIOProcID,
    AudioDeviceStart, AudioDeviceStop, AudioHardwareCreateAggregateDevice, AudioHardwareCreateProcessTap,
    AudioHardwareDestroyAggregateDevice, AudioHardwareDestroyProcessTap, AudioObjectGetPropertyData,
    AudioObjectGetPropertyDataSize, AudioObjectID, AudioObjectPropertyAddress, AudioObjectPropertySelector,
    CATapDescription, CATapMuteBehavior,
};
use objc2_core_audio_types::{
    kAudioFormatFlagIsFloat, kAudioFormatLinearPCM, AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp,
    AudioTimeStampFlags,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_foundation::{NSArray, NSNumber, NSString};

use crate::failure::CaptureError;
use crate::intake::{Failure, Intake};
use crate::tracks::Frame;

/// The tap's name and the aggregate device's, where the system shows them: both are private to this process.
const NAME: &str = "DuoWave system sound";

/// Tells this process's aggregate devices apart, as their UIDs must be.
static INSTANCE: AtomicU32 = AtomicU32::new(0);

/// A running tap: the tap, the aggregate device that reads it and the IOProc on that. Whatever was made is undone on
/// drop, in the reverse order, also when opening failed half way.
pub(in crate::system_sound) struct Tap {
    tap: AudioObjectID,
    aggregate: AudioObjectID,
    io_proc: AudioDeviceIOProcID,
    running: bool,
    /// What the IOProc hands the buffers to: a box of ours, freed once the IOProc is gone.
    reader: *mut Reader,
}

// SAFETY: the ids are numbers any thread may hand back to Core Audio, and `reader` is touched by the IOProc's thread
// alone until `drop` has stopped and removed the IOProc, wherever the handle went meanwhile.
unsafe impl Send for Tap {}

impl Tap {
    /// Makes the tap and its aggregate device and starts reading it; its frames go to `sink`, timed from `origin`.
    /// The failure kept is the reader's.
    pub(in crate::system_sound) fn open(
        origin: Instant,
        sink: Box<dyn FnMut(Frame) + Send>,
    ) -> Result<(Tap, Failure), CaptureError> {
        let mut made = Tap {
            tap: kAudioObjectUnknown,
            aggregate: kAudioObjectUnknown,
            io_proc: None,
            running: false,
            reader: null_mut(),
        };

        let description = tap_description(own_process());
        made.tap = create_tap(&description)?;
        // SAFETY: the description is alive, and its UUID is the tap's UID.
        let tap_uid = unsafe { description.UUID() }.UUIDString().to_string();

        let output = clock_output();
        if let Err(why) = &output {
            tracing::info!(target: "capture", "system sound: the tap runs on its own clock: {why}");
        }
        let mut on_output = output.is_ok();
        made.aggregate = match create_aggregate(&tap_uid, output.as_deref().ok()) {
            Ok(aggregate) => aggregate,
            Err(why) if on_output => {
                tracing::info!(target: "capture", "system sound: the tap runs on its own clock: {why}");
                on_output = false;
                create_aggregate(&tap_uid, None)?
            }
            Err(why) => return Err(why),
        };
        // The aggregate device's one input is the tap's. Should the output have brought an input after all, the device
        // is made again without it before anything starts, so that no microphone is opened.
        if on_output && input_streams(made.aggregate).is_some_and(|inputs| inputs > 1) {
            tracing::info!(target: "capture", "system sound: the tap runs on its own clock: the output has an input");
            // SAFETY: the device is ours, and nothing reads it yet.
            unsafe { AudioHardwareDestroyAggregateDevice(made.aggregate) };
            made.aggregate = kAudioObjectUnknown;
            on_output = false;
            made.aggregate = create_aggregate(&tap_uid, None)?;
        }

        let format = tap_format(made.tap);
        if let Some(format) = format.filter(|format| !is_float32(format)) {
            return Err(CaptureError::Unsupported(format!(
                "the tap's samples are not 32-bit floats (format {:#x}, flags {:#x}, {} bits)",
                format.mFormatID, format.mFormatFlags, format.mBitsPerChannel
            )));
        }
        let rate = nominal_rate(made.aggregate)
            .or_else(|| format.map(|format| format.mSampleRate))
            .filter(|rate| rate.is_finite() && *rate >= 1.0)
            .map(|rate| rate.round() as u32)
            .ok_or_else(|| CaptureError::Unsupported("the tap's sample rate is unknown".into()))?;
        let channels = format.map_or(2, |format| format.mChannelsPerFrame as usize);
        let intake = Intake::new(rate, channels, origin, sink)
            .ok_or_else(|| CaptureError::Unsupported("the tap's sample rate is zero".into()))?;
        let failure = Failure::default();
        made.reader = Box::into_raw(Box::new(Reader { intake, failure: failure.clone(), stopped: false }));

        let mut io_proc: AudioDeviceIOProcID = None;
        // SAFETY: `read` takes the reader it is given, alive until the IOProc is destroyed (drop); the id is ours.
        let status = unsafe {
            AudioDeviceCreateIOProcID(made.aggregate, Some(read), made.reader.cast(), NonNull::from(&mut io_proc))
        };
        check(status, "reading the aggregate device")?;
        made.io_proc = io_proc;
        // SAFETY: the IOProc was made on this device.
        check(unsafe { AudioDeviceStart(made.aggregate, made.io_proc) }, "starting the aggregate device")?;
        made.running = true;
        let clock = if on_output { "on the default output's clock" } else { "on its own clock" };
        tracing::info!(target: "capture", "system sound: a process tap, {rate} Hz, {channels} channels, {clock}");
        Ok((made, failure))
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        // SAFETY: each id is one this handle made and has not undone. Stopped and destroyed from a thread of ours, the
        // IOProc is not called again, so the reader is freed after that.
        unsafe {
            if self.running {
                AudioDeviceStop(self.aggregate, self.io_proc);
            }
            if self.io_proc.is_some() {
                AudioDeviceDestroyIOProcID(self.aggregate, self.io_proc);
            }
            if !self.reader.is_null() {
                drop(Box::from_raw(self.reader));
            }
            if self.aggregate != kAudioObjectUnknown {
                AudioHardwareDestroyAggregateDevice(self.aggregate);
            }
            if self.tap != kAudioObjectUnknown {
                AudioHardwareDestroyProcessTap(self.tap);
            }
        }
    }
}

/// What the IOProc hands each buffer to.
struct Reader {
    intake: Intake<Box<dyn FnMut(Frame) + Send>>,
    failure: Failure,
    /// Set once the reader gave up: no more frames.
    stopped: bool,
}

impl Reader {
    /// One IO cycle's input: `now` is when the cycle began, `first` when the input's first sample was taken.
    fn take(&mut self, input: &AudioBufferList, now: &AudioTimeStamp, first: &AudioTimeStamp) {
        if self.stopped || input.mNumberBuffers == 0 {
            return;
        }
        if input.mNumberBuffers > 1 {
            // The device's one input is the tap's; anything more is not recorded.
            self.stop(format!("the aggregate device brought {} inputs instead of the tap's one", input.mNumberBuffers));
            return;
        }
        let buffer = input.mBuffers[0];
        if buffer.mData.is_null() || buffer.mNumberChannels == 0 {
            return;
        }
        let samples = buffer.mDataByteSize as usize / size_of::<f32>();
        // SAFETY: Core Audio hands the tap's input as 32-bit floats (the tap's format was checked when it opened),
        // `mDataByteSize` bytes of them, valid through this call.
        let data = unsafe { std::slice::from_raw_parts(buffer.mData.cast::<f32>(), samples) };
        self.intake.take_timed(data, buffer.mNumberChannels as usize, host_nanos(now), host_nanos(first));
    }

    /// No more frames: `why` is kept as the stream's failure, unless one was kept before.
    fn stop(&mut self, why: String) {
        self.stopped = true;
        tracing::warn!(target: "capture", "system sound: {why}");
        let mut kept = self.failure.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.is_none() {
            *kept = Some(CaptureError::Device(why));
        }
    }
}

/// The IOProc, on Core Audio's IO thread: the aggregate device's input to the reader. A panic in the program's sink
/// stops the reader instead of unwinding into Core Audio.
unsafe extern "C-unwind" fn read(
    _device: AudioObjectID,
    now: NonNull<AudioTimeStamp>,
    input: NonNull<AudioBufferList>,
    input_time: NonNull<AudioTimeStamp>,
    _output: NonNull<AudioBufferList>,
    _output_time: NonNull<AudioTimeStamp>,
    reader: *mut c_void,
) -> i32 {
    // SAFETY: the client data is the reader the IOProc was made with, alive until the IOProc is destroyed and touched
    // by this thread alone; the buffer list and the times are Core Audio's for this call.
    let (reader, input, now, input_time) =
        unsafe { (&mut *reader.cast::<Reader>(), input.as_ref(), now.as_ref(), input_time.as_ref()) };
    if catch_unwind(AssertUnwindSafe(|| reader.take(input, now, input_time))).is_err() {
        reader.stop("the program's sink panicked".into());
    }
    0
}

/// A time stamp's host time in ns; zero when it has none, which the placement takes for a clock that stands still.
fn host_nanos(time: &AudioTimeStamp) -> i64 {
    if time.mFlags.0 & AudioTimeStampFlags::HostTimeValid.0 == 0 {
        return 0;
    }
    // SAFETY: a conversion of a number.
    let nanos = unsafe { AudioConvertHostTimeToNanos(time.mHostTime) };
    i64::try_from(nanos).unwrap_or(i64::MAX)
}

/// What the tap takes: every program's sound mixed to stereo, but `own`'s (this process's), still sent to the
/// outputs as well, the tap private to this process.
fn tap_description(own: Option<AudioObjectID>) -> Retained<CATapDescription> {
    let excluded: Vec<Retained<NSNumber>> = own.into_iter().map(NSNumber::new_u32).collect();
    let excluded = NSArray::from_retained_slice(&excluded);
    // SAFETY: the initialiser takes an array of NSNumbers that hold process objects; the setters take plain values.
    unsafe {
        let description =
            CATapDescription::initStereoGlobalTapButExcludeProcesses(CATapDescription::alloc(), &excluded);
        description.setName(&NSString::from_str(NAME));
        description.setPrivate(true);
        description.setMuteBehavior(CATapMuteBehavior::Unmuted);
        description
    }
}

/// This process's Core Audio process object, for the tap to leave out; None when Core Audio does not know it.
fn own_process() -> Option<AudioObjectID> {
    let pid = libc::pid_t::try_from(std::process::id()).ok()?;
    let mut process = kAudioObjectUnknown;
    // SAFETY: the property takes a pid_t as its qualifier and gives an AudioObjectID.
    let found = unsafe {
        property(
            system(),
            kAudioHardwarePropertyTranslatePIDToProcessObject,
            std::ptr::from_ref(&pid).cast(),
            size_of::<libc::pid_t>() as u32,
            &mut process,
        )
    };
    (found && process != kAudioObjectUnknown).then_some(process)
}

fn create_tap(description: &CATapDescription) -> Result<AudioObjectID, CaptureError> {
    let mut tap = kAudioObjectUnknown;
    // SAFETY: the description is a whole CATapDescription, and the id this function's own.
    check(unsafe { AudioHardwareCreateProcessTap(Some(description), &mut tap) }, "making the process tap")?;
    if tap == kAudioObjectUnknown {
        return Err(CaptureError::Device("making the process tap: Core Audio gave no tap".into()));
    }
    Ok(tap)
}

/// The UID of the default output, to be the aggregate device's main sub-device: an output without an input of its
/// own. Otherwise why not.
fn clock_output() -> Result<String, &'static str> {
    let mut device = kAudioObjectUnknown;
    // SAFETY: the property takes no qualifier and gives an AudioObjectID.
    let found = unsafe { property(system(), kAudioHardwarePropertyDefaultOutputDevice, null(), 0, &mut device) };
    if !found || device == kAudioObjectUnknown {
        return Err("there is no default output");
    }
    if input_streams(device) != Some(0) {
        return Err("the default output has an input of its own");
    }
    device_uid(device).ok_or("the default output has no UID")
}

/// Makes the private aggregate device that reads the tap `tap_uid`, on `output`'s clock or on the tap's own.
fn create_aggregate(tap_uid: &str, output: Option<&str>) -> Result<AudioObjectID, CaptureError> {
    let instance = INSTANCE.fetch_add(1, Ordering::Relaxed);
    let uid = format!("{}.{}.{instance}", super::AGGREGATE_UID, std::process::id());
    let description = cf_dictionary(&aggregate_description(&uid, tap_uid, output));
    let mut device = kAudioObjectUnknown;
    // SAFETY: the description is a CFDictionary of the keys the call reads, and the id this function's own.
    let status = unsafe { AudioHardwareCreateAggregateDevice(description.as_opaque(), NonNull::from(&mut device)) };
    check(status, "making the aggregate device")?;
    if device == kAudioObjectUnknown {
        return Err(CaptureError::Device("making the aggregate device: Core Audio gave no device".into()));
    }
    Ok(device)
}

/// A CFDictionary as Core Audio is told it, key by key.
type Description = Vec<(&'static CStr, Value)>;

/// A value of a [`Description`].
#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    /// A CFString.
    Text(String),
    /// A CFNumber.
    Number(i32),
    /// A CFArray of CFDictionaries.
    List(Vec<Description>),
}

/// The aggregate device named `uid`: private to this process, not stacked, started once the tap hears sound, the tap
/// `tap_uid` in it with drift compensation, and `output` (a UID) its main sub-device, the time source it runs on.
fn aggregate_description(uid: &str, tap_uid: &str, output: Option<&str>) -> Description {
    let mut description = vec![
        (kAudioAggregateDeviceNameKey, Value::Text(NAME.into())),
        (kAudioAggregateDeviceUIDKey, Value::Text(uid.into())),
        (kAudioAggregateDeviceIsPrivateKey, Value::Number(1)),
        (kAudioAggregateDeviceIsStackedKey, Value::Number(0)),
        (kAudioAggregateDeviceTapAutoStartKey, Value::Number(1)),
        (
            kAudioAggregateDeviceTapListKey,
            Value::List(vec![vec![
                (kAudioSubTapUIDKey, Value::Text(tap_uid.into())),
                (kAudioSubTapDriftCompensationKey, Value::Number(1)),
            ]]),
        ),
    ];
    if let Some(output) = output {
        description.push((kAudioAggregateDeviceMainSubDeviceKey, Value::Text(output.into())));
        description.push((
            kAudioAggregateDeviceSubDeviceListKey,
            Value::List(vec![vec![(kAudioSubDeviceUIDKey, Value::Text(output.into()))]]),
        ));
    }
    description
}

/// A description as the CFDictionary Core Audio takes.
fn cf_dictionary(description: &Description) -> CFRetained<CFDictionary<CFString, CFType>> {
    let keys: Vec<CFRetained<CFString>> =
        description.iter().map(|(key, _)| CFString::from_str(&key.to_string_lossy())).collect();
    let values: Vec<CFRetained<CFType>> = description.iter().map(|(_, value)| value.to_cf()).collect();
    let keys: Vec<&CFString> = keys.iter().map(|key| &**key).collect();
    let values: Vec<&CFType> = values.iter().map(|value| &**value).collect();
    CFDictionary::from_slices(&keys, &values)
}

impl Value {
    fn to_cf(&self) -> CFRetained<CFType> {
        match self {
            Value::Text(text) => CFRetained::from(&*CFString::from_str(text)),
            Value::Number(number) => CFRetained::from(&*CFNumber::new_i32(*number)),
            Value::List(list) => {
                let dictionaries: Vec<CFRetained<CFDictionary<CFString, CFType>>> =
                    list.iter().map(cf_dictionary).collect();
                CFRetained::from(&*CFArray::from_retained_objects(&dictionaries))
            }
        }
    }
}

/// How many input streams a device has; None when it does not say.
fn input_streams(device: AudioObjectID) -> Option<usize> {
    let address = AudioObjectPropertyAddress {
        mSelector: kAudioDevicePropertyStreams,
        mScope: kAudioObjectPropertyScopeInput,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut size = 0u32;
    // SAFETY: the property takes no qualifier; the size is a UInt32 of ours.
    let status =
        unsafe { AudioObjectGetPropertyDataSize(device, NonNull::from(&address), 0, null(), NonNull::from(&mut size)) };
    (status == 0).then(|| size as usize / size_of::<AudioObjectID>())
}

/// A device's UID.
fn device_uid(device: AudioObjectID) -> Option<String> {
    let mut uid: *const CFString = null();
    // SAFETY: the property takes no qualifier and gives a CFStringRef, which the caller releases.
    if !unsafe { property(device, kAudioDevicePropertyDeviceUID, null(), 0, &mut uid) } {
        return None;
    }
    // SAFETY: the string came retained for us.
    let uid = unsafe { CFRetained::from_raw(NonNull::new(uid.cast_mut())?) };
    Some(uid.to_string())
}

/// A device's sample rate.
fn nominal_rate(device: AudioObjectID) -> Option<f64> {
    let mut rate = 0.0_f64;
    // SAFETY: the property takes no qualifier and gives a Float64.
    unsafe { property(device, kAudioDevicePropertyNominalSampleRate, null(), 0, &mut rate) }.then_some(rate)
}

/// The format of the tap's stream.
fn tap_format(tap: AudioObjectID) -> Option<AudioStreamBasicDescription> {
    let mut format = AudioStreamBasicDescription {
        mSampleRate: 0.0,
        mFormatID: 0,
        mFormatFlags: 0,
        mBytesPerPacket: 0,
        mFramesPerPacket: 0,
        mBytesPerFrame: 0,
        mChannelsPerFrame: 0,
        mBitsPerChannel: 0,
        mReserved: 0,
    };
    // SAFETY: the property takes no qualifier and gives an AudioStreamBasicDescription.
    unsafe { property(tap, kAudioTapPropertyFormat, null(), 0, &mut format) }.then_some(format)
}

/// Linear PCM in 32-bit floats: what the IOProc reads.
fn is_float32(format: &AudioStreamBasicDescription) -> bool {
    format.mFormatID == kAudioFormatLinearPCM
        && format.mFormatFlags & kAudioFormatFlagIsFloat != 0
        && format.mBitsPerChannel == 32
}

/// Core Audio's system object, whose properties are the computer's.
fn system() -> AudioObjectID {
    kAudioObjectSystemObject as AudioObjectID
}

/// One global property of a Core Audio object into `data`; whether it was read whole.
///
/// # Safety
///
/// The property's value must be a `T`, and `qualifier` the `qualifier_size` bytes the property takes (null for none).
unsafe fn property<T>(
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
    qualifier: *const c_void,
    qualifier_size: u32,
    data: &mut T,
) -> bool {
    let address = AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut size = size_of::<T>() as u32;
    let status = AudioObjectGetPropertyData(
        object,
        NonNull::from(&address),
        qualifier_size,
        qualifier,
        NonNull::from(&mut size),
        NonNull::from(data).cast(),
    );
    status == 0 && size as usize == size_of::<T>()
}

/// A Core Audio status as a result: `what` failed, with the status's four letters or its number.
fn check(status: i32, what: &str) -> Result<(), CaptureError> {
    if status == 0 {
        Ok(())
    } else {
        Err(CaptureError::Device(format!("{what}: {}", four_letters(status))))
    }
}

/// 'nope' for a status that spells four letters, the number otherwise.
fn four_letters(status: i32) -> String {
    let bytes = status.to_be_bytes();
    if bytes.iter().all(|byte| byte.is_ascii_graphic() || *byte == b' ') {
        format!("'{}'", String::from_utf8_lossy(&bytes))
    } else {
        status.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value<'a>(description: &'a Description, key: &CStr) -> Option<&'a Value> {
        description.iter().find(|(named, _)| *named == key).map(|(_, value)| value)
    }

    fn text(text: &str) -> Value {
        Value::Text(text.into())
    }

    #[test]
    fn the_aggregate_device_runs_on_the_output_s_clock_or_on_the_tap_s_own() {
        let on_output = aggregate_description("app.duowave.capture.system-sound.7.0", "TAP-UUID", Some("OUTPUT-UID"));
        assert_eq!(value(&on_output, kAudioAggregateDeviceUIDKey), Some(&text("app.duowave.capture.system-sound.7.0")));
        assert_eq!(value(&on_output, kAudioAggregateDeviceNameKey), Some(&text(NAME)));
        assert_eq!(value(&on_output, kAudioAggregateDeviceIsPrivateKey), Some(&Value::Number(1)));
        assert_eq!(value(&on_output, kAudioAggregateDeviceIsStackedKey), Some(&Value::Number(0)));
        assert_eq!(value(&on_output, kAudioAggregateDeviceTapAutoStartKey), Some(&Value::Number(1)));
        let taps = Value::List(vec![vec![
            (kAudioSubTapUIDKey, text("TAP-UUID")),
            (kAudioSubTapDriftCompensationKey, Value::Number(1)),
        ]]);
        assert_eq!(value(&on_output, kAudioAggregateDeviceTapListKey), Some(&taps));
        assert_eq!(value(&on_output, kAudioAggregateDeviceMainSubDeviceKey), Some(&text("OUTPUT-UID")));
        assert_eq!(
            value(&on_output, kAudioAggregateDeviceSubDeviceListKey),
            Some(&Value::List(vec![vec![(kAudioSubDeviceUIDKey, text("OUTPUT-UID"))]]))
        );

        // An output with an input of its own stays out: the tap alone, on its own clock.
        let tap_alone = aggregate_description("app.duowave.capture.system-sound.7.1", "TAP-UUID", None);
        assert_eq!(value(&tap_alone, kAudioAggregateDeviceMainSubDeviceKey), None);
        assert_eq!(value(&tap_alone, kAudioAggregateDeviceSubDeviceListKey), None);
        assert_eq!(value(&tap_alone, kAudioAggregateDeviceTapListKey), Some(&taps));
        assert_eq!(value(&tap_alone, kAudioAggregateDeviceIsPrivateKey), Some(&Value::Number(1)));

        // Each key once.
        for description in [&on_output, &tap_alone] {
            let mut keys: Vec<&CStr> = description.iter().map(|(key, _)| *key).collect();
            keys.sort();
            keys.dedup();
            assert_eq!(keys.len(), description.len());
        }
    }

    #[test]
    fn the_description_reaches_core_audio_as_a_dictionary() {
        let description = aggregate_description("uid", "TAP-UUID", Some("OUTPUT-UID"));
        let dictionary = cf_dictionary(&description);
        assert_eq!(dictionary.len(), description.len());
        let get = |key: &CStr| dictionary.get(&CFString::from_str(key.to_str().unwrap())).expect("the key is there");
        let uid = get(kAudioAggregateDeviceUIDKey);
        assert_eq!(uid.downcast_ref::<CFString>().map(|uid| uid.to_string()).as_deref(), Some("uid"));
        let private = get(kAudioAggregateDeviceIsPrivateKey);
        assert_eq!(private.downcast_ref::<CFNumber>().and_then(|number| number.as_i32()), Some(1));
        let taps = get(kAudioAggregateDeviceTapListKey);
        assert_eq!(taps.downcast_ref::<CFArray>().map(|taps| taps.len()), Some(1));
        let devices = get(kAudioAggregateDeviceSubDeviceListKey);
        assert_eq!(devices.downcast_ref::<CFArray>().map(|devices| devices.len()), Some(1));
    }

    #[test]
    fn the_tap_takes_every_program_but_this_one() {
        // CATapDescription is a plain description: making one opens nothing. Macs without it are skipped.
        if !super::super::macos_version().is_some_and(super::super::taps_work) {
            return;
        }
        let description = tap_description(Some(77));
        // SAFETY: getters of a whole description.
        unsafe {
            assert!(description.isExclusive(), "the processes listed are left out");
            assert!(!description.isMono());
            assert!(description.isPrivate());
            assert_eq!(description.isMuted(), CATapMuteBehavior::Unmuted);
            let processes: Vec<u32> = description.processes().to_vec().iter().map(|process| process.as_u32()).collect();
            assert_eq!(processes, [77]);
            assert_eq!(description.name().to_string(), NAME);
        }
        // SAFETY: as above.
        let nobody_left_out = unsafe { tap_description(None).processes() };
        assert!(nobody_left_out.is_empty());
    }

    #[test]
    fn only_32_bit_floats_are_read() {
        let mut format = AudioStreamBasicDescription {
            mSampleRate: 48_000.0,
            mFormatID: kAudioFormatLinearPCM,
            mFormatFlags: kAudioFormatFlagIsFloat,
            mBytesPerPacket: 8,
            mFramesPerPacket: 1,
            mBytesPerFrame: 8,
            mChannelsPerFrame: 2,
            mBitsPerChannel: 32,
            mReserved: 0,
        };
        assert!(is_float32(&format));
        format.mBitsPerChannel = 64;
        assert!(!is_float32(&format));
        format.mBitsPerChannel = 32;
        format.mFormatFlags = 0;
        assert!(!is_float32(&format));
    }

    #[test]
    fn statuses_read_as_their_four_letters() {
        assert_eq!(four_letters(i32::from_be_bytes(*b"nope")), "'nope'");
        assert_eq!(four_letters(i32::from_be_bytes(*b"!dev")), "'!dev'");
        assert_eq!(four_letters(-50), "-50");
        assert_eq!(check(0, "x"), Ok(()));
        assert_eq!(check(-50, "making the tap"), Err(CaptureError::Device("making the tap: -50".into())));
    }
}
