//! How a Mac's device is attached, which cpal 0.18 does not tell: Core Audio's transport type, found by the device's
//! UID (cpal's device id).

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, NonNull};

use objc2_core_audio::{
    kAudioDevicePropertyTransportType, kAudioHardwarePropertyTranslateUIDToDevice, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject, kAudioObjectUnknown, AudioObjectGetPropertyData,
    AudioObjectID, AudioObjectPropertyAddress, AudioObjectPropertySelector,
};
use objc2_core_foundation::CFString;

/// The transport type of the device with this UID ('bltn' built in, 'blue' Bluetooth, 'usb ' USB…); None when no
/// device has the UID any more.
pub(super) fn transport(uid: &str) -> Option<u32> {
    let uid = CFString::from_str(uid);
    let qualifier: *const CFString = &*uid;
    let mut device: AudioObjectID = kAudioObjectUnknown;
    // SAFETY: the property takes a CFStringRef as its qualifier, which `uid` keeps alive through the call, and gives
    // an AudioObjectID.
    let found = unsafe {
        property(
            kAudioObjectSystemObject as AudioObjectID,
            kAudioHardwarePropertyTranslateUIDToDevice,
            (&qualifier as *const *const CFString).cast(),
            size_of::<*const CFString>() as u32,
            &mut device,
        )
    };
    if !found || device == kAudioObjectUnknown {
        return None;
    }
    let mut transport = 0u32;
    // SAFETY: the property takes no qualifier and gives a UInt32.
    unsafe { property(device, kAudioDevicePropertyTransportType, null(), 0, &mut transport) }.then_some(transport)
}

/// One global property of a Core Audio object into `data`; whether it was read whole.
///
/// # Safety
///
/// The property's value must be a `T`, and the qualifier what the property takes.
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
