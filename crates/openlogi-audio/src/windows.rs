//! Windows Core Audio, and the interface its own sound settings switch with.
#![expect(unsafe_code, reason = "Windows Core Audio is a COM API")]

use std::ffi::c_void;

use openlogi_core::binding::AudioOutput;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{ERROR_NOT_FOUND, RPC_E_CHANGED_MODE};
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, ERole, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR};

use crate::AudioError;

pub(crate) const SUPPORTED: bool = true;

/// The class behind Windows' own sound settings. Microsoft documents no way to
/// change the default device; this interface has kept its identifier and layout
/// since Windows 7, and the common device switchers use it.
const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// `IPolicyConfig`, of which one method is used.
#[repr(transparent)]
#[derive(Clone)]
struct PolicyConfig(IUnknown);

#[repr(C)]
struct PolicyConfigVtbl {
    base: IUnknown_Vtbl,
    /// `GetMixFormat` to `SetPropertyValue`: ten methods with formats, periods,
    /// share modes and properties, none of them called here.
    earlier: [*const c_void; 10],
    set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
}

// SAFETY: the type is a transparent `IUnknown`, and the table is the interface's:
// `IUnknown`, ten methods, then `SetDefaultEndpoint`.
unsafe impl Interface for PolicyConfig {
    type Vtable = PolicyConfigVtbl;
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}

impl PolicyConfig {
    /// COM must be initialized on this thread.
    fn create() -> windows::core::Result<Self> {
        // SAFETY: a plain creation call; without COM it fails with an error.
        unsafe { CoCreateInstance(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL) }
    }

    fn set_default_endpoint(&self, id: &HSTRING, role: ERole) -> windows::core::Result<()> {
        let method = self.vtable().set_default_endpoint;
        // SAFETY: the object is alive, and `id` is NUL-terminated and outlives the
        // call, which only reads it.
        unsafe { method(self.as_raw(), PCWSTR(id.as_ptr()), role) }.ok()
    }
}

/// COM on this thread, for as long as the value lives.
struct Com {
    /// Whether this value initialized COM, rather than finding the thread in an
    /// apartment of another kind, which serves these interfaces just as well.
    owned: bool,
}

impl Com {
    fn enter() -> windows::core::Result<Self> {
        // SAFETY: a plain call; `Drop` balances it on this thread, because the
        // value never leaves the function that creates it.
        let entered = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if entered == RPC_E_CHANGED_MODE {
            return Ok(Self { owned: false });
        }
        entered.ok()?;
        Ok(Self { owned: true })
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: balances the successful `CoInitializeEx` in `enter`. Every
            // interface is declared after this value, so it is released first.
            unsafe { CoUninitialize() };
        }
    }
}

pub(crate) fn outputs() -> Result<Vec<AudioOutput>, AudioError> {
    let _com = Com::enter()?;
    let enumerator = enumerator()?;
    // SAFETY: COM is initialized, and the collection is owned.
    let (devices, count) = unsafe {
        let devices = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let count = devices.GetCount()?;
        (devices, count)
    };
    let mut outputs = Vec::new();
    for index in 0..count {
        // SAFETY: `index` is below the collection's count.
        let device = unsafe { devices.Item(index) }?;
        let id = device_id(&device)?;
        outputs.push(AudioOutput {
            name: friendly_name(&device).unwrap_or_else(|| id.clone()),
            id,
        });
    }
    Ok(outputs)
}

pub(crate) fn default_output_id() -> Result<Option<String>, AudioError> {
    let _com = Com::enter()?;
    let enumerator = enumerator()?;
    // SAFETY: COM is initialized, and the device is owned.
    match unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) } {
        Ok(device) => Ok(Some(device_id(&device)?)),
        // No device is the default, as when none is connected.
        Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// All three roles, as Windows' own settings do: a call would otherwise stay on
/// the device the sound just left.
pub(crate) fn set_default_output(id: &str) -> Result<(), AudioError> {
    let _com = Com::enter()?;
    let policy = PolicyConfig::create()?;
    let id = HSTRING::from(id);
    for role in [eConsole, eMultimedia, eCommunications] {
        policy.set_default_endpoint(&id, role)?;
    }
    Ok(())
}

fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    // SAFETY: the callers have initialized COM on this thread.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn device_id(device: &IMMDevice) -> windows::core::Result<String> {
    // SAFETY: `GetId` hands over a NUL-terminated string, which is copied and then
    // freed once with the allocator the API documents.
    unsafe {
        let id: PWSTR = device.GetId()?;
        let text = String::from_utf16_lossy(id.as_wide());
        CoTaskMemFree(Some(id.as_ptr().cast::<c_void>()));
        Ok(text)
    }
}

/// `None` for a device that reports no name.
fn friendly_name(device: &IMMDevice) -> Option<String> {
    // SAFETY: the property store is owned, and the returned value frees itself.
    let value = unsafe {
        let properties = device.OpenPropertyStore(STGM_READ).ok()?;
        properties.GetValue(&PKEY_Device_FriendlyName)
    }
    .ok()?;
    let name = value.to_string();
    (!name.trim().is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs no sound device: it proves that this Windows still has the
    /// undocumented interface under the identifier used here.
    #[test]
    fn windows_offers_the_policy_interface() {
        let _com = Com::enter().expect("COM starts");
        PolicyConfig::create().expect("the policy interface exists");
    }

    /// Changes the computer's default sound output and puts it back. Needs two
    /// connected outputs, so it is run by hand:
    /// `cargo test -p openlogi-audio -- --ignored --nocapture`.
    #[test]
    #[ignore = "changes the default sound output and needs two of them"]
    fn switches_between_two_outputs_and_back() {
        let connected = outputs().expect("the outputs are listed");
        println!("{connected:#?}");
        let [first, second, ..] = connected.as_slice() else {
            panic!("two connected outputs are needed");
        };
        let before = default_output_id().expect("the default is read");
        let pair = [first.clone(), second.clone()];
        set_default_output(&first.id).expect("the first is set");
        for expected in [second, first, second] {
            let switched = crate::switch_output(&pair).expect("the output switches");
            assert_eq!(&switched, expected);
            let now = default_output_id().expect("the default is read");
            assert_eq!(now.as_deref(), Some(expected.id.as_str()));
        }
        if let Some(before) = before {
            set_default_output(&before).expect("the first default is restored");
        }
    }
}
