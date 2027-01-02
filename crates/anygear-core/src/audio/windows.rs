//! Windows audio through Core Audio (MMDevice API and endpoint volume), plus the policy
//! interface Windows' own sound settings use to change the default device.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Mutex;

use windows::core::{w, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_Device_ContainerId, PKEY_Device_FriendlyName,
};
use windows::Win32::Foundation::{ERROR_MORE_DATA, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, IAudioClient, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor,
    PKEY_AudioEngine_DeviceFormat, AUDCLNT_SHAREMODE_EXCLUSIVE, DEVICE_STATE_ACTIVE, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0,
};
use windows::Win32::Media::KernelStreaming::KSDATAFORMAT_SUBTYPE_PCM;
use windows::Win32::System::Com::StructuredStorage::{
    PropVariantClear, PropVariantToGUID, PropVariantToStringAlloc, PropVariantToUInt32, PROPVARIANT,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumValueW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
    RRF_RT_REG_SZ,
};
use windows::Win32::System::SystemInformation::IMAGE_FILE_MACHINE_AMD64;
use windows::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
use windows::Win32::System::Variant::VT_BLOB;

use super::equalizer::{EqualizerState, Missing, Setting, Settings};
use super::{
    balance_from, channels_for, equalizer_apo as apo, parse_wave_format, Audio, AudioDevice,
    AudioFormat, AudioLevel, AudioValue, Direction,
};

/// The sample rates Windows' Sound settings offer.
const RATES: [u32; 8] = [44100, 48000, 88200, 96000, 176400, 192000, 352800, 384000];
/// (valid bits, container bits). 24-bit audio is tried in a 32-bit container first: that is how
/// USB DACs and Windows' own format list describe it, and Windows' Settings app doesn't
/// recognise 24-bit-in-24 as one of its options (it kept showing the old format).
const DEPTHS: [(u16, u16); 4] = [(16, 16), (24, 32), (24, 24), (32, 32)];

/// Integer PCM in the extensible form Windows stores as a device's format.
fn pcm_format(channels: u16, rate: u32, valid: u16, container: u16) -> WAVEFORMATEXTENSIBLE {
    let block = channels * container / 8;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: 0xfffe, // WAVE_FORMAT_EXTENSIBLE
            nChannels: channels,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * u32::from(block),
            nBlockAlign: block,
            wBitsPerSample: container,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 {
            wValidBitsPerSample: valid,
        },
        // Front left and right for stereo; front centre for mono.
        dwChannelMask: if channels == 1 { 0x4 } else { 0x3 },
        SubFormat: KSDATAFORMAT_SUBTYPE_PCM,
    }
}

/// The device's current format from its property store.
unsafe fn current_format(device: &IMMDevice) -> Option<AudioFormat> {
    with_property(device, &PKEY_AudioEngine_DeviceFormat, |v| {
        let inner = &v.Anonymous.Anonymous;
        if inner.vt != VT_BLOB || inner.Anonymous.blob.pBlobData.is_null() {
            return None;
        }
        let blob = inner.Anonymous.blob;
        parse_wave_format(std::slice::from_raw_parts(
            blob.pBlobData,
            blob.cbSize as usize,
        ))
    })
}

/// The first container that carries `valid`-bit audio at `rate` on this device, if any. Asks the
/// device whether it accepts the format exclusively, as the Sound control panel does.
unsafe fn supported(
    client: &IAudioClient,
    channels: u16,
    rate: u32,
    valid: u16,
) -> Option<WAVEFORMATEXTENSIBLE> {
    DEPTHS
        .iter()
        .filter(|(v, _)| *v == valid)
        .map(|(v, c)| pcm_format(channels, rate, *v, *c))
        .find(|f| {
            client
                .IsFormatSupported(
                    AUDCLNT_SHAREMODE_EXCLUSIVE,
                    (f as *const WAVEFORMATEXTENSIBLE).cast(),
                    None,
                )
                .is_ok()
        })
}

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

    /// Calls `SetDeviceFormat`. Like Sunshine, an empty mix format lets Windows derive its own.
    pub unsafe fn set_format(p: &IPolicyConfig, id: PCWSTR, endpoint: *mut c_void) -> HRESULT {
        let mut mix = [0u8; 40];
        p.SetDeviceFormat(id, endpoint, mix.as_mut_ptr().cast())
    }
}
use policy::IPolicyConfig;

const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

pub struct WindowsAudio {
    settings: Settings,
    /// One equaliser change at a time, as each rewrites the same files.
    changing: Mutex<()>,
}

impl WindowsAudio {
    pub fn new(equalizers: PathBuf) -> Self {
        Self {
            settings: Settings::new(equalizers),
            changing: Mutex::new(()),
        }
    }
}

/// A text value under HKEY_LOCAL_MACHINE.
pub(super) fn local_machine_text(key: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut bytes = std::mem::size_of_val(&text) as u32;
    // SAFETY: Windows writes at most `bytes` bytes into `text`, and always ends it with a zero.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            value,
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    }
    .ok()
    .ok()?;
    let end = text.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&text[..end]))
}

/// Equalizer APO's config folder, which its installer records in the registry.
pub(super) fn apo_config() -> Option<PathBuf> {
    let dir = local_machine_text(w!("SOFTWARE\\EqualizerAPO"), w!("ConfigPath"))?;
    Some(PathBuf::from(dir)).filter(|d| d.is_dir())
}

/// Whether Windows loads Equalizer APO for this output: one of its two parts is named in the
/// output's effect settings. A driver update can take it out again.
pub(super) fn apo_on_device(guid: &str) -> bool {
    /// Its parts before and after Windows mixes the sound (read from a real installation).
    const PARTS: [&str; 2] = [
        "{EACD2258-FCAC-4FF4-B36D-419E924A6D79}",
        "{EC1CC9CE-FAED-4822-828A-82A81A6F018F}",
    ];
    let path = HSTRING::from(format!(
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\MMDevices\\Audio\\Render\\{guid}\\FxProperties"
    ));
    let mut key = HKEY::default();
    // SAFETY: the key is closed below, and Windows writes no more than each buffer's size.
    unsafe {
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, &path, None, KEY_READ, &mut key).is_err() {
            return false;
        }
        let mut found = false;
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut name_len = name.len() as u32;
            let mut data = [0u16; 2048];
            let mut bytes = std::mem::size_of_val(&data) as u32;
            let result = RegEnumValueW(
                key,
                i,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                Some(data.as_mut_ptr().cast()),
                Some(&mut bytes),
            );
            if result == ERROR_MORE_DATA {
                continue;
            }
            if result.is_err() {
                break;
            }
            let text = String::from_utf16_lossy(&data[..bytes as usize / 2]).to_ascii_uppercase();
            found |= PARTS.iter().any(|p| text.contains(p));
        }
        let _ = RegCloseKey(key);
        found
    }
}

/// What Windows calls the connected output with this `{guid}`.
pub(super) fn endpoint_name(guid: &str) -> Option<String> {
    let all = WindowsAudio::new(PathBuf::new()).list().ok()?;
    all.into_iter()
        .find(|d| {
            d.direction == Direction::Output
                && apo::guid(&d.id).is_some_and(|g| g.eq_ignore_ascii_case(guid))
        })
        .map(|d| d.name)
}

/// Equalizer APO is a 64-bit Intel and AMD program, and Windows' audio engine only loads parts
/// made for the PC's own processor.
fn apo_can_run() -> bool {
    let (mut process, mut machine) = Default::default();
    // SAFETY: a plain query about this process.
    let asked = unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, Some(&mut machine)) };
    asked.is_ok() && machine == IMAGE_FILE_MACHINE_AMD64
}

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
    let format = current_format(device);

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
        // The level meter reads above zero only while sound passes through the device.
        active: device
            .Activate::<IAudioMeterInformation>(CLSCTX_ALL, None)
            .and_then(|m| m.GetPeakValue())
            .is_ok_and(|peak| peak > 0.0001),
        container: with_property(device, &PKEY_Device_ContainerId, |v| {
            PropVariantToGUID(v).ok()
        })
        .map(|g| format!("{g:?}")),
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
            if let AudioValue::Format(wanted) = value {
                let channels = current_format(&device).map_or(2, |f| f.channels);
                let client: IAudioClient = device
                    .Activate(CLSCTX_ALL, None)
                    .map_err(err("Couldn't reach the device"))?;
                let mut format = supported(&client, channels, wanted.sample_rate, wanted.bits)
                    .ok_or("This device doesn't support that sound quality.")?;
                drop(client);
                let policy: IPolicyConfig =
                    CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
                        .map_err(err("Windows didn't allow changing the sound quality"))?;
                policy::set_format(
                    &policy,
                    PCWSTR(wide.as_ptr()),
                    (&mut format as *mut WAVEFORMATEXTENSIBLE).cast(),
                )
                .ok()
                .map_err(err("Windows didn't allow changing the sound quality"))?;
                return Ok(());
            }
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
                AudioValue::MakeDefault | AudioValue::Format(_) => unreachable!("handled above"),
            }
        }
        Ok(())
    }

    fn formats(&self, id: &str) -> Result<Vec<AudioFormat>, String> {
        let enumerator = enumerator()?;
        let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: as in `set`; each candidate format lives on the stack during its check.
        unsafe {
            let device = enumerator
                .GetDevice(PCWSTR(wide.as_ptr()))
                .map_err(|_| "That audio device isn't connected any more.".to_string())?;
            let channels = current_format(&device).map_or(2, |f| f.channels);
            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(err("Couldn't reach the device"))?;
            let mut out = Vec::new();
            for bits in [16u16, 24, 32] {
                for rate in RATES {
                    if supported(&client, channels, rate, bits).is_some() {
                        out.push(AudioFormat {
                            sample_rate: rate,
                            bits,
                            channels,
                        });
                    }
                }
            }
            Ok(out)
        }
    }

    fn levels(&self) -> Result<Vec<AudioLevel>, String> {
        let enumerator = enumerator()?;
        let mut out = Vec::new();
        // SAFETY: plain Core Audio calls on interfaces released at the end of each iteration.
        unsafe {
            for flow in [eRender, eCapture] {
                let collection = enumerator
                    .EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)
                    .map_err(err("Couldn't list audio devices"))?;
                for i in 0..collection.GetCount().unwrap_or(0) {
                    let Ok(device) = collection.Item(i) else {
                        continue;
                    };
                    let Ok(id) = device_id(&device) else { continue };
                    let peak = device
                        .Activate::<IAudioMeterInformation>(CLSCTX_ALL, None)
                        .and_then(|m| m.GetPeakValue())
                        .unwrap_or(0.0);
                    if peak > 0.0 {
                        out.push(AudioLevel { id, peak });
                    }
                }
            }
        }
        Ok(out)
    }

    fn equalizer(&self, id: &str) -> Result<EqualizerState, String> {
        let mut setting = self.settings.get(id);
        let missing = |m| Ok(EqualizerState::new(&Setting::default(), Some(m), false));
        if !apo_can_run() {
            return missing(Missing::Unsupported);
        }
        let Some(dir) = apo_config() else {
            return missing(Missing::EqualizerApo);
        };
        if !apo::guid(id).is_some_and(apo_on_device) {
            return missing(Missing::Device);
        }
        let found = apo::look(&dir)?;
        // Another app may have replaced config.txt, and AnyGear's line with it.
        setting.on &= found.included;
        Ok(EqualizerState::new(&setting, None, found.others))
    }

    fn set_equalizer(&self, id: &str, setting: &Setting) -> Result<EqualizerState, String> {
        setting.check()?;
        let dir = apo_config().ok_or("The equaliser needs Equalizer APO on Windows.")?;
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let mut all = self.settings.all();
        all.insert(id.to_string(), setting.clone());
        apo::write(&dir, &all)?;
        self.settings.save(&all)?;
        self.equalizer(id)
    }
}
