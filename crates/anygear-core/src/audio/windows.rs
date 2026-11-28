//! Windows audio through Core Audio (MMDevice API and endpoint volume), plus the policy
//! interface Windows' own sound settings use to change the default device.

use std::ffi::c_void;

use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor,
    PKEY_AudioEngine_DeviceFormat, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::StructuredStorage::{
    PropVariantClear, PropVariantToStringAlloc, PropVariantToUInt32, PROPVARIANT,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Variant::VT_BLOB;

use super::{
    balance_from, channels_for, parse_wave_format, Audio, AudioDevice, AudioValue, Direction,
};

/// Windows' own policy interface for default devices, in its own module so its Windows-style
/// method names don't trip the naming lint.
mod policy {
    #![allow(non_snake_case)]
    use std::ffi::c_void;
    use windows::core::{interface, IUnknown, IUnknown_Vtbl, HRESULT, PCWSTR};

    /// Windows' own policy interface for default devices. It isn't in the published headers, but
    /// Windows' sound settings, EarTrumpet and SoundSwitch all use it. Only `SetDefaultEndpoint` is
    /// called; the other slots exist so the vtable lines up.
    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self, id: PCWSTR, format: *mut *mut c_void) -> HRESULT;
        fn GetDeviceFormat(&self, id: PCWSTR, default: i32, format: *mut *mut c_void) -> HRESULT;
        fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
        fn SetDeviceFormat(&self, id: PCWSTR, endpoint: *mut c_void, mix: *mut c_void) -> HRESULT;
        fn GetProcessingPeriod(
            &self,
            id: PCWSTR,
            default: i32,
            a: *mut i64,
            b: *mut i64,
        ) -> HRESULT;
        fn SetProcessingPeriod(&self, id: PCWSTR, period: *mut i64) -> HRESULT;
        fn GetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn SetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn GetPropertyValue(&self, id: PCWSTR, key: *const c_void, value: *mut c_void) -> HRESULT;
        fn SetPropertyValue(&self, id: PCWSTR, key: *const c_void, value: *mut c_void) -> HRESULT;
        fn SetDefaultEndpoint(&self, id: PCWSTR, role: i32) -> HRESULT;
        fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
    }

    /// Calls `SetDefaultEndpoint`, which the interface macro keeps private to this module.
    pub unsafe fn set_default(p: &IPolicyConfig, id: PCWSTR, role: i32) -> HRESULT {
        p.SetDefaultEndpoint(id, role)
    }
}
use policy::IPolicyConfig;

const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

pub struct WindowsAudio;

fn err(context: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{context}: {}", e.message())
}

fn enumerator() -> Result<IMMDeviceEnumerator, String> {
    // SAFETY: COM initialisation for this thread; a second call on the same thread is harmless.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            .map_err(err("Couldn't reach Windows audio"))
    }
}

/// Takes ownership of a COM-allocated wide string.
unsafe fn take_string(p: PWSTR) -> String {
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const c_void));
    s
}

unsafe fn device_id(device: &IMMDevice) -> Result<String, String> {
    Ok(take_string(
        device.GetId().map_err(err("Couldn't read a device ID"))?,
    ))
}

/// Reads a property, handing the PROPVARIANT to `read` and clearing it afterwards.
unsafe fn with_property<T>(
    device: &IMMDevice,
    key: &PROPERTYKEY,
    read: impl FnOnce(&PROPVARIANT) -> Option<T>,
) -> Option<T> {
    let store = device.OpenPropertyStore(STGM_READ).ok()?;
    let mut value = store.GetValue(key).ok()?;
    let out = read(&value);
    let _ = PropVariantClear(&mut value);
    out
}

fn form_factor(code: u32) -> Option<String> {
    Some(
        match code {
            1 => "speakers",
            2 => "line",
            3 => "headphones",
            4 => "microphone",
            5 => "headset",
            6 => "handset",
            8 => "spdif",
            9 => "display",
            _ => return None,
        }
        .to_string(),
    )
}

unsafe fn describe(
    device: &IMMDevice,
    direction: Direction,
    default_id: &str,
) -> Result<AudioDevice, String> {
    let id = device_id(device)?;
    let name = with_property(device, &PKEY_Device_FriendlyName, |v| {
        PropVariantToStringAlloc(v).ok().map(|p| take_string(p))
    })
    .unwrap_or_else(|| "Audio device".to_string());
    let form_factor = with_property(device, &PKEY_AudioEndpoint_FormFactor, |v| {
        PropVariantToUInt32(v).ok()
    })
    .and_then(form_factor);
    let format = with_property(device, &PKEY_AudioEngine_DeviceFormat, |v| {
        let inner = &v.Anonymous.Anonymous;
        if inner.vt != VT_BLOB {
            return None;
        }
        let blob = inner.Anonymous.blob;
        if blob.pBlobData.is_null() {
            return None;
        }
        parse_wave_format(std::slice::from_raw_parts(
            blob.pBlobData,
            blob.cbSize as usize,
        ))
    });

    let volume: IAudioEndpointVolume = device
        .Activate(CLSCTX_ALL, None)
        .map_err(err("Couldn't read the device's volume"))?;
    let level = volume
        .GetMasterVolumeLevelScalar()
        .map_err(err("Couldn't read the volume"))?;
    let muted = volume
        .GetMute()
        .map_err(err("Couldn't read mute"))?
        .as_bool();
    let balance = if volume.GetChannelCount().unwrap_or(0) == 2 {
        let left = volume.GetChannelVolumeLevelScalar(0).unwrap_or(level);
        let right = volume.GetChannelVolumeLevelScalar(1).unwrap_or(level);
        Some(balance_from(left, right))
    } else {
        None
    };

    Ok(AudioDevice {
        is_default: id == default_id,
        id,
        name,
        direction,
        form_factor,
        volume: (level * 100.0).round().clamp(0.0, 100.0) as u8,
        muted,
        balance,
        format,
    })
}

fn flow(direction: Direction) -> EDataFlow {
    match direction {
        Direction::Output => eRender,
        Direction::Input => eCapture,
    }
}

impl Audio for WindowsAudio {
    fn list(&self) -> Result<Vec<AudioDevice>, String> {
        let enumerator = enumerator()?;
        let mut out = Vec::new();
        for direction in [Direction::Output, Direction::Input] {
            // SAFETY: plain Core Audio calls on interfaces owned for the duration of the loop.
            unsafe {
                let default_id = enumerator
                    .GetDefaultAudioEndpoint(flow(direction), eConsole)
                    .ok()
                    .and_then(|d| device_id(&d).ok())
                    .unwrap_or_default();
                let collection = enumerator
                    .EnumAudioEndpoints(flow(direction), DEVICE_STATE_ACTIVE)
                    .map_err(err("Couldn't list audio devices"))?;
                for i in 0..collection.GetCount().unwrap_or(0) {
                    let Ok(device) = collection.Item(i) else {
                        continue;
                    };
                    match describe(&device, direction, &default_id) {
                        Ok(d) => out.push(d),
                        Err(e) => eprintln!("anygear: skipping an audio device: {e}"),
                    }
                }
            }
        }
        Ok(out)
    }

    fn set(&self, id: &str, value: AudioValue) -> Result<(), String> {
        let enumerator = enumerator()?;
        let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` outlives every call that borrows it; interfaces are released on drop.
        unsafe {
            let device = enumerator
                .GetDevice(PCWSTR(wide.as_ptr()))
                .map_err(|_| "That audio device isn't connected any more.".to_string())?;
            if value == AudioValue::MakeDefault {
                let policy: IPolicyConfig =
                    CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
                        .map_err(err("Windows didn't allow changing the default device"))?;
                for role in [eConsole, eMultimedia, eCommunications] {
                    policy::set_default(&policy, PCWSTR(wide.as_ptr()), role.0)
                        .ok()
                        .map_err(err("Windows didn't allow changing the default device"))?;
                }
                return Ok(());
            }
            let volume: IAudioEndpointVolume = device
                .Activate(CLSCTX_ALL, None)
                .map_err(err("Couldn't reach the device's volume"))?;
            let none = std::ptr::null();
            match value {
                AudioValue::Volume(v) => volume
                    .SetMasterVolumeLevelScalar(f32::from(v.min(100)) / 100.0, none)
                    .map_err(err("Couldn't change the volume"))?,
                AudioValue::Muted(m) => volume
                    .SetMute(m, none)
                    .map_err(err("Couldn't change mute"))?,
                AudioValue::Balance(b) => {
                    if volume.GetChannelCount().unwrap_or(0) != 2 {
                        return Err("Balance needs a device with left and right channels.".into());
                    }
                    let left = volume.GetChannelVolumeLevelScalar(0).unwrap_or(0.0);
                    let right = volume.GetChannelVolumeLevelScalar(1).unwrap_or(0.0);
                    let (l, r) = channels_for(left.max(right), b);
                    volume
                        .SetChannelVolumeLevelScalar(0, l, none)
                        .map_err(err("Couldn't change balance"))?;
                    volume
                        .SetChannelVolumeLevelScalar(1, r, none)
                        .map_err(err("Couldn't change balance"))?;
                }
                AudioValue::MakeDefault => unreachable!("handled above"),
            }
        }
        Ok(())
    }
}
