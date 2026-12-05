//! The bus a Windows endpoint's device sits on (HDAUDIO, USB, BTHENUM, BTHHFENUM, INTELAUDIO…). cpal 0.18 reads it
//! too but names only HD Audio, USB and BTHENUM; a Bluetooth hands-free microphone and Intel's Smart Sound
//! microphones come out unknown there.

use windows::core::HSTRING;
use windows::Win32::Devices::Properties::DEVPKEY_Device_EnumeratorName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::System::Variant::VT_LPWSTR;

/// The system's endpoints, to look one up by its id.
pub(super) struct Buses {
    /// Taken in the Drop: the enumerator goes before COM is let go.
    enumerator: Option<IMMDeviceEnumerator>,
    /// Whether `new` counted COM up on this thread, and so the Drop counts it down.
    counted: bool,
}

impl Buses {
    /// None when the system's list cannot be had: the devices are then told by cpal alone.
    pub(super) fn new() -> Option<Buses> {
        // cpal readies COM single-threaded on the thread it lists devices from, and keeps it so. The same kind is
        // asked for here, so the call only counts up there, and the Drop counts down again. A thread readied
        // multi-threaded by someone else refuses the change: COM works there as it is, and nothing is counted.
        // SAFETY: no reserved pointer; a success (S_FALSE too) is balanced by the Drop.
        let counted = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        // SAFETY: the system's enumerator class with its own interface.
        match unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
            Ok(enumerator) => Some(Buses { enumerator: Some(enumerator), counted }),
            Err(_) => {
                if counted {
                    // SAFETY: balances the call above.
                    unsafe { CoUninitialize() };
                }
                None
            }
        }
    }

    /// The bus of the endpoint with this id (the endpoint part of cpal's device id).
    pub(super) fn of(&self, endpoint: &str) -> Option<String> {
        let enumerator = self.enumerator.as_ref()?;
        let key = PROPERTYKEY { fmtid: DEVPKEY_Device_EnumeratorName.fmtid, pid: DEVPKEY_Device_EnumeratorName.pid };
        // SAFETY: COM is ready on this thread (`new`); the value read is a PROPVARIANT owned here and cleared.
        unsafe {
            let device = enumerator.GetDevice(&HSTRING::from(endpoint)).ok()?;
            let store = device.OpenPropertyStore(STGM_READ).ok()?;
            let mut value = store.GetValue(&key).ok()?;
            let inner = &value.Anonymous.Anonymous;
            let bus = if inner.vt == VT_LPWSTR && !inner.Anonymous.pwszVal.is_null() {
                inner.Anonymous.pwszVal.to_string().ok()
            } else {
                None
            };
            let _ = PropVariantClear(&mut value);
            bus
        }
    }
}

impl Drop for Buses {
    fn drop(&mut self) {
        self.enumerator = None;
        if self.counted {
            // SAFETY: balances `new`'s successful CoInitializeEx, once nothing of COM is held here.
            unsafe { CoUninitialize() };
        }
    }
}
