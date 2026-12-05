//! The computer's microphones, and which one hears.
//!
//! [`input_devices`] lists them for a setting; [`choose`] picks one for a [`Choice`]. The automatic choice is the
//! system's default input, except a Bluetooth one while the computer has a microphone of its own: a Bluetooth
//! headset's microphone switches the headset to its call profile, and whatever the person listens to drops to call
//! quality for as long as the microphone is open. The computer's own microphone hears well enough and leaves the music
//! alone. A microphone chosen by name that is gone gives way to the automatic one, and the microphone says so
//! ([`crate::microphone::Microphone::fell_back`]).
//!
//! cpal 0.18 tells how a device is attached only in part, so the system is asked as well:
//!
//! - macOS: cpal names no attachment but an aggregate device's, so the transport type comes from Core Audio
//!   (`devices/core_audio.rs`): built in, Bluetooth, Bluetooth LE.
//! - Windows: cpal takes HD Audio for built in and BTHENUM for Bluetooth, but a Bluetooth hands-free microphone
//!   (BTHHFENUM) and the microphones of Intel's Smart Sound (INTELAUDIO) come out unknown, so the endpoint's bus is
//!   read here as well (`devices/wasapi.rs`).
//! - Linux (ALSA): nothing is known, so the automatic choice is the default.

use cpal::traits::{DeviceTrait, HostTrait};
use cpal::InterfaceType;

use crate::failure::{from_cpal, CaptureError};
use crate::system_sound::AGGREGATE_UID;

#[cfg(target_os = "macos")]
mod core_audio;
#[cfg(windows)]
mod wasapi;

/// Core Audio's transport types, written out so that the choice is tested on every system.
const TRANSPORT_BUILT_IN: u32 = u32::from_be_bytes(*b"bltn");
const TRANSPORT_BLUETOOTH: u32 = u32::from_be_bytes(*b"blue");
const TRANSPORT_BLUETOOTH_LE: u32 = u32::from_be_bytes(*b"blea");

/// The start of the UID of cpal's own device for recording what a Mac plays, should anything in the program use cpal's
/// loopback: a private aggregate device with an input, which this process sees among its microphones while it runs.
const CPAL_LOOPBACK: &str = "com.cpal.LoopbackRecordAggregateDevice";

/// The aggregate devices that read what a Mac plays, ours (system_sound/tap.rs) and cpal's: inputs this process sees
/// while they run, and no microphones.
fn left_out(id: &str) -> bool {
    id.starts_with(AGGREGATE_UID) || id.starts_with(CPAL_LOOPBACK)
}

/// A microphone, as a setting lists it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InputDevice {
    /// The system's id for it, the same from run to run where the system keeps one (a Mac's device UID, a Windows
    /// endpoint's id, an ALSA name), with cpal's host in front: what a setting keeps ([`Choice::Named`]).
    pub id: String,
    /// Its name as the system shows it.
    pub name: String,
    /// Part of the computer: a laptop's microphones, a desktop's own jacks.
    pub built_in: bool,
    /// Bluetooth earbuds or a headset.
    pub bluetooth: bool,
    /// The system's default input.
    pub default: bool,
}

/// Which microphone to record.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum Choice {
    /// The system's default input; the computer's own microphone instead of a Bluetooth one.
    #[default]
    Automatic,
    /// The microphone with this [`InputDevice::id`]; the automatic one while it is not there.
    Named(String),
}

/// What [`choose`] picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chosen {
    /// The microphone's place in the list.
    pub index: usize,
    /// The microphone named was not there: the automatic one was taken.
    pub fell_back: bool,
}

/// The microphone `choice` means among `devices`: the one named if it is there, else the automatic one (the default,
/// or the computer's own while the default is Bluetooth; with no default, the computer's own, else the first that is
/// not Bluetooth, else the first). None only for an empty list.
pub fn choose(choice: &Choice, devices: &[InputDevice]) -> Option<Chosen> {
    if let Choice::Named(id) = choice {
        if let Some(index) = devices.iter().position(|device| device.id == *id) {
            return Some(Chosen { index, fell_back: false });
        }
    }
    let own = devices.iter().position(|device| device.built_in && !device.bluetooth);
    let index = match devices.iter().position(|device| device.default) {
        Some(default) if devices[default].bluetooth => own.unwrap_or(default),
        Some(default) => default,
        None => own.or_else(|| devices.iter().position(|device| !device.bluetooth)).or_else(|| {
            // Only Bluetooth microphones, or none at all.
            (!devices.is_empty()).then_some(0)
        })?,
    };
    Some(Chosen { index, fell_back: matches!(choice, Choice::Named(_)) })
}

/// The computer's microphones, the default among them. Listing does not open them, and asks for no permission.
pub fn input_devices() -> Result<Vec<InputDevice>, CaptureError> {
    Ok(listed(&cpal::default_host())?.into_iter().map(|(device, _)| device).collect())
}

/// The microphones with cpal's handles to open them.
pub(crate) fn listed(host: &cpal::Host) -> Result<Vec<(InputDevice, cpal::Device)>, CaptureError> {
    let devices: Vec<cpal::Device> = host.input_devices().map_err(from_cpal)?.collect();
    let default = host.default_input_device();
    let default_id = default.as_ref().and_then(|device| device.id().ok());
    // Made after cpal has listed the devices: on Windows it shares the thread's COM, which cpal readies.
    let probe = Probe::new();
    let mut listed: Vec<(InputDevice, cpal::Device)> = devices
        .into_iter()
        .filter_map(|device| {
            // A device without an id went away since it was listed.
            let id = device.id().ok()?;
            if left_out(id.id()) {
                return None;
            }
            let is_default = default_id.as_ref() == Some(&id);
            Some((probe.describe(&device, id, is_default), device))
        })
        .collect();
    // A host that leaves its default out of the list (ALSA's "default" is a hint some systems lack) gets it first.
    if let (Some(device), Some(id)) = (default, default_id) {
        if !listed.iter().any(|(listed, _)| listed.default) {
            listed.insert(0, (probe.describe(&device, id, true), device));
        }
    }
    Ok(listed)
}

/// How a device is attached, as far as anything tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Attached {
    built_in: bool,
    bluetooth: bool,
}

/// Puts together what cpal tells (`interface`), a Mac's transport type and a Windows endpoint's bus. Bluetooth wins:
/// a headset is never taken for the computer's own microphone.
fn attached(interface: InterfaceType, transport: Option<u32>, bus: Option<&str>) -> Attached {
    let bus = bus.map(str::to_ascii_uppercase);
    let bus = bus.as_deref();
    let bluetooth = interface == InterfaceType::Bluetooth
        || matches!(transport, Some(TRANSPORT_BLUETOOTH | TRANSPORT_BLUETOOTH_LE))
        // BTHENUM, BTHHFENUM (hands-free), BTHLEDEVICE…
        || bus.is_some_and(|bus| bus.starts_with("BTH"));
    let built_in = !bluetooth
        && (interface == InterfaceType::BuiltIn
            || transport == Some(TRANSPORT_BUILT_IN)
            || matches!(bus, Some("HDAUDIO" | "INTELAUDIO")));
    Attached { built_in, bluetooth }
}

/// What the system tells of a device beyond cpal.
struct Probe {
    #[cfg(windows)]
    buses: Option<wasapi::Buses>,
}

impl Probe {
    fn new() -> Probe {
        Probe {
            #[cfg(windows)]
            buses: wasapi::Buses::new(),
        }
    }

    fn describe(&self, device: &cpal::Device, id: cpal::DeviceId, default: bool) -> InputDevice {
        let description = device.description().ok();
        let name = description.as_ref().map_or_else(|| id.id().to_owned(), |description| description.name().to_owned());
        let interface = description.as_ref().map_or(InterfaceType::Unknown, |description| description.interface_type());
        let how = attached(interface, self.transport(&id), self.bus(&id).as_deref());
        InputDevice { id: id.to_string(), name, built_in: how.built_in, bluetooth: how.bluetooth, default }
    }

    #[cfg(target_os = "macos")]
    fn transport(&self, id: &cpal::DeviceId) -> Option<u32> {
        core_audio::transport(id.id())
    }

    #[cfg(not(target_os = "macos"))]
    fn transport(&self, _id: &cpal::DeviceId) -> Option<u32> {
        None
    }

    #[cfg(windows)]
    fn bus(&self, id: &cpal::DeviceId) -> Option<String> {
        self.buses.as_ref().and_then(|buses| buses.of(id.id()))
    }

    #[cfg(not(windows))]
    fn bus(&self, _id: &cpal::DeviceId) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, built_in: bool, bluetooth: bool, default: bool) -> InputDevice {
        InputDevice { id: id.into(), name: id.into(), built_in, bluetooth, default }
    }

    /// The id of the microphone picked, and whether it fell back.
    fn picked<'a>(choice: &Choice, devices: &'a [InputDevice]) -> Option<(&'a str, bool)> {
        choose(choice, devices).map(|chosen| (devices[chosen.index].id.as_str(), chosen.fell_back))
    }

    fn named(id: &str) -> Choice {
        Choice::Named(id.into())
    }

    #[test]
    fn automatic_is_the_default_but_not_a_bluetooth_one_while_the_computer_has_its_own() {
        let laptop = device("laptop", true, false, false);
        let usb = device("usb", false, false, false);
        let airpods = |default| device("airpods", false, true, default);

        let devices = [laptop.clone(), airpods(false), device("usb", false, false, true)];
        assert_eq!(picked(&Choice::Automatic, &devices), Some(("usb", false)), "the default");

        let devices = [laptop.clone(), airpods(true), usb.clone()];
        assert_eq!(picked(&Choice::Automatic, &devices), Some(("laptop", false)), "not the earbuds");

        let devices = [usb.clone(), airpods(true)];
        assert_eq!(picked(&Choice::Automatic, &devices), Some(("airpods", false)), "no microphone of its own");

        let devices = [airpods(false), usb.clone(), laptop.clone()];
        assert_eq!(picked(&Choice::Automatic, &devices), Some(("laptop", false)), "no default: its own");
        let devices = [airpods(false), usb];
        assert_eq!(picked(&Choice::Automatic, &devices), Some(("usb", false)), "no default: not Bluetooth");
        let devices = [airpods(false)];
        assert_eq!(picked(&Choice::Automatic, &devices), Some(("airpods", false)), "no default: what there is");

        assert_eq!(choose(&Choice::Automatic, &[]), None);
        assert_eq!(Choice::default(), Choice::Automatic);
    }

    #[test]
    fn a_named_microphone_is_taken_while_it_is_there() {
        let devices = [device("laptop", true, false, true), device("airpods", false, true, false)];
        assert_eq!(picked(&named("airpods"), &devices), Some(("airpods", false)), "Bluetooth when asked for");
        assert_eq!(picked(&named("usb"), &devices), Some(("laptop", true)), "gone: the automatic one, and it says so");
        assert_eq!(choose(&named("usb"), &[]), None, "nothing at all");
    }

    #[test]
    fn how_a_device_is_attached_is_put_together_from_what_tells_it() {
        let both = |built_in, bluetooth| Attached { built_in, bluetooth };
        // What cpal tells.
        assert_eq!(attached(InterfaceType::BuiltIn, None, None), both(true, false));
        assert_eq!(attached(InterfaceType::Bluetooth, None, None), both(false, true));
        assert_eq!(attached(InterfaceType::Usb, None, None), both(false, false));
        // A Mac's transport types.
        assert_eq!(attached(InterfaceType::Unknown, Some(TRANSPORT_BUILT_IN), None), both(true, false));
        assert_eq!(attached(InterfaceType::Unknown, Some(TRANSPORT_BLUETOOTH), None), both(false, true));
        assert_eq!(attached(InterfaceType::Unknown, Some(TRANSPORT_BLUETOOTH_LE), None), both(false, true));
        assert_eq!(attached(InterfaceType::Unknown, Some(u32::from_be_bytes(*b"usb ")), None), both(false, false));
        // Windows' buses.
        for bus in ["HDAUDIO", "INTELAUDIO", "IntelAudio"] {
            assert_eq!(attached(InterfaceType::Unknown, None, Some(bus)), both(true, false), "{bus}");
        }
        for bus in ["BTHENUM", "BTHHFENUM", "bthhfenum", "BTHLEDEVICE"] {
            assert_eq!(attached(InterfaceType::Unknown, None, Some(bus)), both(false, true), "{bus}");
        }
        assert_eq!(attached(InterfaceType::Unknown, None, Some("USB")), both(false, false));
        // Linux: nothing known.
        assert_eq!(attached(InterfaceType::Unknown, None, None), both(false, false));
        // A headset is never the computer's own.
        assert_eq!(attached(InterfaceType::BuiltIn, None, Some("BTHHFENUM")), both(false, true));
    }

    #[test]
    fn the_aggregate_devices_that_read_what_a_mac_plays_are_no_microphones() {
        assert!(left_out("app.duowave.capture.system-sound.4242.0"));
        assert!(left_out("com.cpal.LoopbackRecordAggregateDevice.4242.0"));
        assert!(!left_out("BuiltInMicrophoneDevice"));
        assert!(!left_out("app.duowave.other"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_transport_types_are_core_audio_s() {
        assert_eq!(TRANSPORT_BUILT_IN, objc2_core_audio::kAudioDeviceTransportTypeBuiltIn);
        assert_eq!(TRANSPORT_BLUETOOTH, objc2_core_audio::kAudioDeviceTransportTypeBluetooth);
        assert_eq!(TRANSPORT_BLUETOOTH_LE, objc2_core_audio::kAudioDeviceTransportTypeBluetoothLE);
    }
}
