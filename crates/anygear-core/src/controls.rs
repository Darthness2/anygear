//! Turning a connected device into the controls the app shows, and applying changes.
//!
//! The service writes only to devices that match a bundled definition, and only changes that
//! definition allows.

use crate::capability::{
    CapabilityState, CapabilityValue, ControlsState, DeviceControls, LiveInputs, MouseButton,
};
use crate::definitions::{self, Definition, Status};
use crate::device::PhysicalDevice;
use crate::hidpp::{self, Hidpp, HidppError};
use crate::moza;
use crate::profiles::{self, Profile, Profiles};
use crate::store::{self, Store};
use crate::transport::{HidTransport, Transport};
use crate::{
    atk, aula, aula_hero, aula_hfd, blackshark, corsair, evision, ffb, glorious, headsets,
    keycodes, logitech, logitech_buttons, logitech_wheel, razer, royuan, steelseries,
    steelseries_mouse, via, wooting,
};

pub trait Controls: Send + Sync {
    /// The device's controls, or `None` when AnyGear has no definition for it.
    fn controls(&self, device: &PhysicalDevice) -> Result<Option<DeviceControls>, String>;
    /// Applies a change and returns the controls as they are afterwards.
    fn set(
        &self,
        device: &PhysicalDevice,
        value: CapabilityValue,
    ) -> Result<DeviceControls, String>;
    /// The device's live state (a wheel's steering and pedals), when its definition allows it.
    fn inputs(&self, _device: &PhysicalDevice) -> Result<Option<LiveInputs>, String> {
        Ok(None)
    }
    /// Applies several changes in order and returns the controls once, afterwards. Used to
    /// apply a profile.
    fn set_many(
        &self,
        device: &PhysicalDevice,
        values: Vec<CapabilityValue>,
    ) -> Result<DeviceControls, String> {
        let mut last = None;
        for value in values {
            last = Some(self.set(device, value)?);
        }
        match last {
            Some(controls) => Ok(controls),
            None => self
                .controls(device)?
                .ok_or_else(|| "AnyGear can't change settings on this device yet.".to_string()),
        }
    }
    /// Whether making this change restarts the device, so that it drops off USB for a moment.
    fn restarts(&self, _device: &PhysicalDevice, _value: &CapabilityValue) -> bool {
        false
    }
    /// Whether every change would be allowed on this device, without making any.
    fn check(&self, _device: &PhysicalDevice, _values: &[CapabilityValue]) -> Result<(), String> {
        Ok(())
    }
    /// Lights a wheel's first `count` rev lights, to test them. Not a setting: the wheel forgets
    /// it and games take the lights over, so it never touches profiles.
    fn lights(&self, _device: &PhysicalDevice, _count: u8) -> Result<(), String> {
        Err("This device has no lights AnyGear can test.".into())
    }
    /// Shows a picture on a keyboard's screen: one bit per dot, row by row, the leftmost dot in
    /// the high bit. Not a setting: the keyboard can't say what it shows, so it never touches
    /// profiles.
    fn screen(&self, _device: &PhysicalDevice, _picture: &[u8]) -> Result<(), String> {
        Err(NO_SCREEN.into())
    }
    /// Has a wheel base do something once, such as take where the wheel is now as its centre.
    /// Not a setting, so it never touches profiles.
    fn wheel_action(&self, _device: &PhysicalDevice, _action: moza::Action) -> Result<(), String> {
        Err(NO_WHEEL_ACTION.into())
    }
    /// Gets a wheel ready to measure its force feedback: no force, the widest range.
    fn ffb_begin(&self, _device: &PhysicalDevice) -> Result<(), String> {
        Err(NO_FFB.into())
    }
    /// Measures one force level (see `ffb::measure_step`). The wheel moves by itself.
    fn ffb_step(&self, _device: &PhysicalDevice, _level: f32) -> Result<ffb::Step, String> {
        Err(NO_FFB.into())
    }
    /// Stops any force, puts the range and centring back to what AnyGear last set, and leaves
    /// the force slot as the wheel's drivers expect it. Then has the wheel reconnect, so that the
    /// system's driver and games start afresh with it. Returns whether it did; if not, the person
    /// has to turn it off and on before playing.
    fn ffb_end(&self, _device: &PhysicalDevice) -> Result<bool, String> {
        Err(NO_FFB.into())
    }
}

const NO_WHEEL_ACTION: &str = "This device can't be centred or restarted from AnyGear.";
const NO_SCREEN: &str = "This device has no screen AnyGear can draw on.";
const NO_FFB: &str = "AnyGear can't measure this wheel's force feedback.";

/// A Logitech wheel being measured: forces and the spring go out as reports, the steering is
/// read back as the live view reads it.
struct LogitechFfb<'a> {
    transport: HidTransport,
    device: &'a PhysicalDevice,
    live: definitions::LiveInputDef,
    /// Degrees from the centre to either end, at the range set by `ffb_begin`.
    half_range: f32,
}

impl ffb::WheelIo for LogitechFfb<'_> {
    fn force(&mut self, level: f32) -> Result<(), String> {
        self.transport
            .write(&logitech_wheel::constant_force_report(level))
            .map_err(|e| format!("The wheel didn't accept the force: {e}"))
    }
    fn spring(&mut self, percent: u8) -> Result<(), String> {
        logitech_wheel::set_centering(&self.transport, percent)
            .map_err(|e| format!("The wheel didn't accept the change: {e}"))
    }
    fn position(&mut self) -> Result<f32, String> {
        let live = crate::joystick::read(self.device, &self.live)?;
        live.steering
            .map(|s| s * self.half_range)
            .ok_or_else(|| "AnyGear couldn't read where the wheel is.".to_string())
    }
    fn limit(&self) -> f32 {
        self.half_range
    }
    fn wait(&mut self, duration: std::time::Duration) {
        crate::clock::sleep(duration);
    }
}

const LOGITECH: u16 = 0x046d;

/// The real implementation, talking to hardware.
pub struct HidControls {
    store: Store,
    profiles: Option<Profiles>,
}

impl HidControls {
    /// `store` remembers settings devices can't report themselves.
    pub fn new(store: Store) -> Self {
        Self {
            store,
            profiles: None,
        }
    }

    /// Keeps each device's original settings here before AnyGear first changes it.
    pub fn with_profiles(mut self, profiles: Profiles) -> Self {
        self.profiles = Some(profiles);
        self
    }
}

const NOT_ALLOWED: &str = "That setting or value isn't allowed for this device.";

/// Where a device's definition was found.
enum Resolved {
    /// A device plugged in directly.
    Wired(Definition),
    /// A HID++ or Corsair device behind a receiver, at this slot.
    Paired(Definition, u8),
}

/// A wired wheel whose definition lets its force feedback be measured, opened.
fn ffb_wheel(device: &PhysicalDevice) -> Result<(Definition, HidTransport), String> {
    let Some(Resolved::Wired(def)) = resolve(device)? else {
        return Err(NO_FFB.into());
    };
    if def.family != "logitech-wheel" || !def.allows_ffb() {
        return Err(NO_FFB.into());
    }
    let t = HidTransport::open(device, &logitech_wheel::COLLECTION)
        .map_err(|e| format!("Could not open the wheel: {e}"))?;
    Ok((def, t))
}

/// Has the wheel drop off USB and come back, and waits for it. False when it didn't.
#[cfg(not(target_arch = "wasm32"))]
fn reconnect_wheel(device: &PhysicalDevice, t: HidTransport) -> bool {
    use crate::discovery::{Discovery, HidDiscovery};
    let Some(reports) = logitech_wheel::reconnect_reports(device.product_id) else {
        return false;
    };
    for r in reports {
        // The wheel may go before it confirms the last one; whether it went is watched below.
        let _ = t.write(&r);
    }
    // An open handle could hold on to the wheel that is leaving.
    drop(t);
    let present = || {
        HidDiscovery.enumerate().is_ok_and(|all| {
            all.iter()
                .any(|i| (i.vendor_id, i.product_id) == (device.vendor_id, device.product_id))
        })
    };
    ffb::reconnected(present, crate::clock::sleep)
}

/// In the browser the wheel stays: a site loses its permission for a device without a serial
/// number when that disconnects, and the person would have to add it again.
#[cfg(target_arch = "wasm32")]
fn reconnect_wheel(_: &PhysicalDevice, _: HidTransport) -> bool {
    false
}

/// Makes a change on a wheel that has just come back, trying for a few seconds: it is listed
/// before it can be opened, and the driver sets it up first. Its path may be a new one.
fn after_reconnect(
    device: &PhysicalDevice,
    change: impl Fn(&HidTransport) -> std::io::Result<()>,
) -> Result<(), String> {
    use crate::discovery::{Discovery, HidDiscovery};
    let mut problem = String::new();
    for _ in 0..6 {
        crate::clock::sleep(std::time::Duration::from_millis(500));
        let found = HidDiscovery
            .enumerate()
            .map(|all| crate::device::group_devices(&all))
            .unwrap_or_default()
            .into_iter()
            .find(|d| (d.vendor_id, d.product_id) == (device.vendor_id, device.product_id));
        let Some(found) = found else {
            problem = "it isn't connected".into();
            continue;
        };
        match HidTransport::open(&found, &logitech_wheel::COLLECTION).and_then(|t| change(&t)) {
            Ok(()) => return Ok(()),
            Err(e) => problem = e.to_string(),
        }
    }
    Err(format!(
        "The wheel didn't take its settings back: {problem}"
    ))
}

fn has_hidpp(device: &PhysicalDevice) -> bool {
    device
        .interfaces
        .iter()
        .any(|i| i.usage_page == 0xff00 && (i.usage == 1 || i.usage == 2))
}

fn resolve(device: &PhysicalDevice) -> Result<Option<Resolved>, String> {
    if let Some(def) = definitions::for_wired(device.vendor_id, device.product_id) {
        return Ok(Some(Resolved::Wired(def)));
    }
    if device.vendor_id == corsair::VENDOR && corsair::is_receiver(device.product_id) {
        return resolve_corsair(device);
    }
    // Only receivers are asked what is paired to them. A Logitech mouse AnyGear has no
    // definition for (a G Pro 2 or Superlight 2 by cable, say) also has HID++ collections; it
    // gets no requests at all, rather than a receiver's, every few seconds while it is open.
    if device.vendor_id != LOGITECH || !hidpp::is_receiver(device.product_id) || !has_hidpp(device)
    {
        return Ok(None);
    }
    // Perhaps a receiver: look at what is paired to it (register reads only).
    let transport = HidTransport::open(device, &hidpp::COLLECTIONS).map_err(|e| e.to_string())?;
    let bolt = device.product_id == hidpp::BOLT_RECEIVER;
    let paired = hidpp::receiver_paired_wpids(&transport, bolt).map_err(|e| e.to_string())?;
    for (slot, wpid) in paired {
        if let Some(def) = definitions::for_wireless(device.vendor_id, wpid) {
            return Ok(Some(Resolved::Paired(def, slot)));
        }
    }
    Ok(None)
}

/// What a Corsair receiver has paired, when AnyGear knows it.
fn resolve_corsair(device: &PhysicalDevice) -> Result<Option<Resolved>, String> {
    let failed = |e: corsair::CorsairError| capitalise(&e.to_string());
    let receiver = corsair::find(
        &device.interfaces,
        corsair::Shape::Mouse,
        device.product_id,
        HidTransport::open_one,
    )
    .map_err(failed)?;
    match corsair::paired(&receiver).map_err(failed)? {
        corsair::Paired::Device { slot, product_id } => {
            Ok(definitions::for_wireless(device.vendor_id, product_id)
                .map(|def| Resolved::Paired(def, slot)))
        }
        corsair::Paired::Silent => Err(
            "Nothing paired to this receiver answered. Move the mouse to wake it, then look again."
                .into(),
        ),
    }
}

/// `slot` is 0 by cable.
fn open_corsair(
    def: &Definition,
    device: &PhysicalDevice,
    slot: u8,
) -> Result<corsair::Corsair<HidTransport>, String> {
    let shape = if def.kind == "keyboard" {
        corsair::Shape::Vanguard
    } else {
        corsair::Shape::Mouse
    };
    corsair::find(
        &device.interfaces,
        shape,
        device.product_id,
        HidTransport::open_one,
    )
    .map(|c| c.through(slot))
    .map_err(|e| capitalise(&e.to_string()))
}

fn corsair_controls(
    def: &Definition,
    device: &PhysicalDevice,
    slot: u8,
) -> Result<DeviceControls, String> {
    let wireless = slot != 0;
    match corsair::read_all(&open_corsair(def, device, slot)?) {
        Ok((caps, notice)) => Ok(DeviceControls {
            notice: notice.map(str::to_string),
            ..wrap(
                def,
                wireless,
                ControlsState::Ready {
                    capabilities: caps
                        .into_iter()
                        .filter(|c| def.allows_state(c))
                        .map(|c| narrow(def, c))
                        .collect(),
                },
            )
        }),
        Err(corsair::CorsairError::NoReply) if wireless => {
            Ok(wrap(def, true, ControlsState::NotResponding))
        }
        Err(e) => Err(capitalise(&e.to_string())),
    }
}

fn wrap(def: &Definition, through_receiver: bool, state: ControlsState) -> DeviceControls {
    DeviceControls {
        name: def.name.clone(),
        definition: def.id.clone(),
        kind: def.kind.clone(),
        experimental: def.status != Status::Confirmed,
        untested: def.status == Status::Untested,
        through_receiver,
        asleep: false,
        pending: Vec::new(),
        evidence: def.evidence.clone(),
        notice: None,
        state,
    }
}

fn hidpp_state(def: &Definition, dev: &mut Hidpp<HidTransport>) -> Result<ControlsState, String> {
    let mut read = logitech::read_all(dev);
    // Only mice known to have analog buttons are asked about them.
    if let (Ok(caps), true) = (&mut read, def.allows_name("click_feel")) {
        match logitech_buttons::read(dev) {
            Ok(clicks) => caps.extend(clicks),
            Err(e) => read = Err(e),
        }
    }
    match read {
        Ok(caps) => Ok(ControlsState::Ready {
            capabilities: caps
                .into_iter()
                .filter(|c| def.allows_state(c))
                .map(|c| narrow(def, c))
                .collect(),
        }),
        Err(HidppError::NotResponding) => Ok(ControlsState::NotResponding),
        Err(e) => Err(capitalise(&e.to_string())),
    }
}

/// Lets the definition narrow what the keyboard says it can do.
fn narrow(def: &Definition, cap: CapabilityState) -> CapabilityState {
    let clamp = |min: u16, max: u16, range: &Option<definitions::Range>| match range {
        Some(r) => (min.max(r.min), max.min(r.max)),
        None => (min, max),
    };
    match cap {
        CapabilityState::Actuation { keys, min, max } => {
            let (min, max) = clamp(min, max, &def.actuation);
            CapabilityState::Actuation { keys, min, max }
        }
        CapabilityState::RapidTrigger { keys, min, max } => {
            let (min, max) = clamp(min, max, &def.rapid_trigger);
            CapabilityState::RapidTrigger { keys, min, max }
        }
        CapabilityState::DeadZone { top, bottom, .. } => CapabilityState::DeadZone {
            top,
            bottom,
            max: def.dead_zone.as_ref().map_or(0, |r| r.max),
        },
        CapabilityState::DpiStages {
            stages,
            default,
            shift,
            min,
            max,
            step,
            choices,
            fixed,
        } => {
            let (min, max) = clamp(min, max, &def.dpi);
            CapabilityState::DpiStages {
                stages,
                default,
                shift,
                min,
                max,
                step,
                choices,
                fixed,
            }
        }
        // Only the buttons the definition names, by those names.
        CapabilityState::MouseButtons { buttons } => CapabilityState::MouseButtons {
            buttons: buttons
                .into_iter()
                .zip(def.buttons.iter().flatten())
                .map(|(b, name)| MouseButton {
                    name: name.clone(),
                    ..b
                })
                .collect(),
        },
        other => other,
    }
}

fn open_atk(device: &PhysicalDevice) -> Result<atk::Atk<HidTransport>, String> {
    HidTransport::open(device, &atk::COLLECTION)
        .map(atk::Atk::new)
        .map_err(|e| format!("Could not open the keyboard: {e}"))
}

/// What the definition lets AnyGear read and show for an ATK keyboard.
fn atk_features(def: &Definition) -> atk::Features {
    let allows = |name: &str| def.capabilities.iter().any(|c| c == name);
    atk::Features {
        layers: if allows("key_map") {
            def.layers.clone().unwrap_or_default()
        } else {
            Vec::new()
        },
        layout: def
            .matrix
            .as_ref()
            .map(|m| m.layout_codes())
            .unwrap_or_default(),
        pair_slots: if allows("key_pairs") {
            def.key_pair_slots.unwrap_or(0)
        } else {
            0
        },
        zones: if allows("lighting") {
            def.light_zones
                .iter()
                .flatten()
                .filter_map(|z| atk::Zone::from_id(z))
                .collect()
        } else {
            Vec::new()
        },
        key_colors: allows("key_colors"),
        options: allows("keyboard_options"),
        polling: allows("polling_rate"),
    }
}

/// Whether making this change restarts the device.
fn restarts(def: &Definition, value: &CapabilityValue) -> bool {
    matches!(value, CapabilityValue::PollingRate(_))
        && matches!(def.family.as_str(), "atk-he" | "corsair")
}

fn is_rapid(value: &CapabilityValue) -> bool {
    matches!(value, CapabilityValue::RapidTrigger { .. })
}

/// Sets every rapid trigger change in `values` on an ATK keyboard with one write.
fn apply_atk_rapid(
    def: &Definition,
    device: &PhysicalDevice,
    values: &[CapabilityValue],
) -> Result<(), String> {
    let groups: Vec<atk::RapidGroup> = values
        .iter()
        .filter_map(|v| match v {
            CapabilityValue::RapidTrigger {
                keys,
                enabled,
                press,
                release,
            } => Some(atk::RapidGroup {
                keys,
                enabled: *enabled,
                press: *press,
                release: *release,
            }),
            _ => None,
        })
        .collect();
    atk::apply_rapid(
        &open_atk(device)?,
        atk_matrix(def)?,
        atk_features(def).pair_slots,
        &groups,
    )
    .map_err(|e| format!("{} Nothing else was changed.", capitalise(&e.to_string())))
}

fn atk_matrix(def: &Definition) -> Result<atk::Matrix, String> {
    let m = def
        .matrix
        .as_ref()
        .ok_or("This keyboard's definition has no key matrix.")?;
    Ok(atk::Matrix {
        rows: m.rows,
        cols: m.cols,
    })
}

/// Whether the definition allows a change. A key may also go back to what it did when AnyGear
/// first saw the keyboard, even to one of the keyboard's own functions.
fn allowed(def: &Definition, original: Option<&Profile>, value: &CapabilityValue) -> bool {
    match value {
        CapabilityValue::KeyMap { layer, keys } => def.keymap_ok(*layer, keys, |k| {
            original.and_then(|p| profiles::original_code(p, *layer, k))
        }),
        other => def.allows_value(other),
    }
}

fn open_via(device: &PhysicalDevice) -> Result<via::Via<HidTransport>, String> {
    HidTransport::open(device, &via::COLLECTION)
        .map(via::Via::new)
        .map_err(|e| format!("Could not open the keyboard: {e}"))
}

fn via_state(def: &Definition, device: &PhysicalDevice) -> Result<ControlsState, String> {
    let matrix = atk_matrix(def)?;
    let spec = def.via.clone().unwrap_or_default();
    let caps = via::read_all(&open_via(device)?, matrix.rows, matrix.cols, &spec)
        .map_err(|e| capitalise(&e.to_string()))?;
    Ok(ControlsState::Ready {
        capabilities: caps.into_iter().filter(|c| def.allows_state(c)).collect(),
    })
}

/// Which collection of a Razer mouse answered, and to which transaction ID, by the device's first
/// path: finding out can take a second, and the app asks every few seconds.
type RazerFound = std::collections::HashMap<String, (String, u8)>;
static RAZER_FOUND: std::sync::Mutex<Option<RazerFound>> = std::sync::Mutex::new(None);
/// When each Razer mouse (by first path) last answered on none of its collections. Asking every
/// collection takes many requests, so a mouse that didn't answer is left alone for a while
/// instead of being asked all over again on every refresh.
type RazerMissed = std::collections::HashMap<String, crate::clock::Instant>;
static RAZER_MISSED: std::sync::Mutex<Option<RazerMissed>> = std::sync::Mutex::new(None);
#[cfg(not(target_arch = "wasm32"))]
const RAZER_RETRY: std::time::Duration = std::time::Duration::from_secs(20);
/// In a browser a mouse that didn't answer almost always can't be reached from a web page at
/// all, so it is asked again only after the page is reloaded (or ten minutes on).
#[cfg(target_arch = "wasm32")]
const RAZER_RETRY: std::time::Duration = std::time::Duration::from_secs(600);

/// Opens the collection of a Razer mouse that answers Razer's commands. Which one it is differs
/// between models (and the browser hides some), so each is asked for the firmware version, a
/// read, until one answers.
fn open_razer(
    device: &PhysicalDevice,
    spec: &razer::Spec,
) -> Result<razer::Razer<HidTransport>, String> {
    let key = device
        .interfaces
        .first()
        .map(|i| i.path.clone())
        .unwrap_or_default();
    let known = RAZER_FOUND
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Default::default)
        .get(&key)
        .cloned();
    if let Some((path, tid)) = known {
        if let Some(interface) = device.interfaces.iter().find(|i| i.path == path) {
            if let Ok(t) = HidTransport::open_one(interface) {
                return Ok(razer::Razer::new(t, tid));
            }
        }
    }
    let recently_missed = RAZER_MISSED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Default::default)
        .get(&key)
        .is_some_and(|at| at.elapsed() < RAZER_RETRY);
    if recently_missed {
        return Err(RAZER_SILENT.into());
    }
    // Razer's software uses the first interface (the fourth on a few models), the mouse's own
    // collection first.
    let mut candidates: Vec<_> = device
        .interfaces
        .iter()
        .filter(|i| razer_may_ask(i))
        .collect();
    candidates.sort_by_key(|i| {
        let interface = match i.interface_number {
            0 => 0,
            3 => 1,
            -1 => 2,
            _ => 3,
        };
        let usage = match (i.usage_page, i.usage) {
            (0x01, 0x02) => 0,
            (page, _) if page >= 0xff00 => 1,
            _ => 2,
        };
        (interface, usage)
    });
    for interface in candidates {
        let Ok(t) = HidTransport::open_one(interface) else {
            continue;
        };
        let mouse = razer::Razer::new(t, spec.transaction_id);
        if mouse.firmware().is_ok() {
            RAZER_FOUND
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_or_insert_with(Default::default)
                .insert(key, (interface.path.clone(), mouse.transaction_id()));
            return Ok(mouse);
        }
    }
    RAZER_MISSED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Default::default)
        .insert(key, crate::clock::Instant::now());
    Err(RAZER_SILENT.into())
}

/// Which collections may be sent Razer's commands. On a computer, every one: models differ. In a
/// browser only the mouse's own collection and Razer's own (vendor) ones: the others are the
/// mouse's keyboard and media keys, which never take Razer's commands, and a mouse that was
/// sent them over and over while the website was open misbehaved until the page was closed.
fn razer_may_ask(i: &crate::device::DeviceInterface) -> bool {
    cfg!(not(target_arch = "wasm32"))
        || (i.usage_page, i.usage) == (0x01, 0x02)
        || i.usage_page >= 0xff00
}

/// Browsers guard a mouse's own collection, which is where Razer's settings go on many models,
/// so in a browser the likely cause is the browser, not the mouse.
#[cfg(target_arch = "wasm32")]
const RAZER_SILENT: &str = "Your browser doesn't let websites reach this mouse's settings: Chrome and Edge keep web pages away from most Razer mice. Use the AnyGear app instead, from anygear.app/download. (If the mouse is wireless and asleep, moving it and trying again can also help.)";
#[cfg(not(target_arch = "wasm32"))]
const RAZER_SILENT: &str = "The mouse didn't answer. If it's wireless, move it to wake it; if Razer Synapse is running, close it and try again.";

fn razer_state(
    def: &Definition,
    device: &PhysicalDevice,
    remembered: &store::Remembered,
) -> Result<ControlsState, String> {
    let spec = def.razer.as_ref().ok_or(NOT_ALLOWED)?;
    let mouse = open_razer(device, spec)?;
    match razer::read_all(&mouse, spec, remembered) {
        Ok(caps) => Ok(ControlsState::Ready {
            capabilities: caps.into_iter().filter(|c| def.allows_state(c)).collect(),
        }),
        Err(razer::RazerError::NoReply) => Ok(ControlsState::NotResponding),
        Err(e) => Err(capitalise(&e.to_string())),
    }
}

/// Changes a Razer mouse. Returns what to remember: a lighting effect can't be read back.
fn apply_razer(
    def: &Definition,
    device: &PhysicalDevice,
    value: CapabilityValue,
) -> Result<Vec<(String, u16)>, String> {
    let spec = def.razer.as_ref().ok_or(NOT_ALLOWED)?;
    let mouse = open_razer(device, spec)?;
    let result = match value {
        CapabilityValue::Lighting {
            zone,
            effect,
            brightness,
            color,
            ..
        } => {
            let light = spec.lighting.as_ref().ok_or(NOT_ALLOWED)?;
            mouse
                .set_light(light, &zone, effect, brightness, color)
                .map_err(|e| capitalise(&e.to_string()))?;
            return Ok(razer::remember(&zone, effect, brightness, color));
        }
        CapabilityValue::Dpi(dpi) => mouse.set_dpi(dpi),
        CapabilityValue::DpiStages {
            stages, default, ..
        } => match spec.stages {
            Some(tid) => mouse.set_stages(tid, &stages, default),
            None => return Err(NOT_ALLOWED.into()),
        },
        CapabilityValue::PollingRate(hz) => match &spec.polling {
            Some((command, _)) => mouse.set_polling_rate(*command, hz),
            None => return Err(NOT_ALLOWED.into()),
        },
        _ => return Err("That setting isn't available on this mouse.".into()),
    };
    result.map_err(|e| capitalise(&e.to_string()))?;
    Ok(Vec::new())
}

fn open_blackshark(
    device: &PhysicalDevice,
) -> Result<blackshark::Blackshark<HidTransport>, String> {
    HidTransport::open(device, &blackshark::COLLECTION)
        .map(blackshark::Blackshark::new)
        .map_err(|e| format!("Could not open the headset: {e}"))
}

fn blackshark_state(def: &Definition, device: &PhysicalDevice) -> Result<ControlsState, String> {
    match blackshark::read_all(&open_blackshark(device)?) {
        Ok(caps) => Ok(ControlsState::Ready {
            capabilities: caps.into_iter().filter(|c| def.allows_state(c)).collect(),
        }),
        Err(blackshark::BlacksharkError::NoReply) => Ok(ControlsState::NotResponding),
        Err(e) => Err(capitalise(&e.to_string())),
    }
}

fn open_steelseries(
    device: &PhysicalDevice,
    protocol: &steelseries_mouse::Protocol,
) -> Result<HidTransport, String> {
    let Some(interface) = steelseries_mouse::collection(&device.interfaces, protocol) else {
        return Err(if cfg!(target_arch = "wasm32") {
            NEEDS_APP.into()
        } else {
            "Could not find the mouse's settings. Unplug it and plug it back in.".into()
        });
    };
    HidTransport::open_one(interface).map_err(|e| format!("Could not open the mouse: {e}"))
}

fn steelseries_state(
    def: &Definition,
    device: &PhysicalDevice,
    remembered: &store::Remembered,
) -> Result<ControlsState, String> {
    let protocol = def.steelseries.ok_or(NOT_ALLOWED)?;
    let t = open_steelseries(device, protocol)?;
    match steelseries_mouse::read_all(&t, protocol, remembered) {
        Ok(caps) => Ok(ControlsState::Ready {
            capabilities: caps.into_iter().filter(|c| def.allows_state(c)).collect(),
        }),
        Err(steelseries_mouse::MouseError::NoReply) => Ok(ControlsState::NotResponding),
        Err(e) => Err(capitalise(&e.to_string())),
    }
}

/// Opens a headset that answers. `Ok(None)` when it is off.
fn open_headset(
    def: &Definition,
    device: &PhysicalDevice,
) -> Result<Option<headsets::Headset<HidTransport>>, String> {
    let protocol = def
        .protocol
        .as_deref()
        .and_then(headsets::Protocol::named)
        .ok_or(NOT_ALLOWED)?;
    match headsets::Headset::find(&device.interfaces, protocol, HidTransport::open_one) {
        Ok(Some(headset)) => Ok(Some(headset)),
        Ok(None) if cfg!(target_arch = "wasm32") => Err(NEEDS_APP.into()),
        Ok(None) => {
            Err("Could not find the headset's settings. Unplug it and plug it back in.".into())
        }
        Err(headsets::HeadsetError::NoReply) => Ok(None),
        Err(e) => Err(capitalise(&e.to_string())),
    }
}

fn headset_state(
    def: &Definition,
    device: &PhysicalDevice,
    remembered: &store::Remembered,
) -> Result<ControlsState, String> {
    Ok(match open_headset(def, device)? {
        Some(headset) => ControlsState::Ready {
            capabilities: headset
                .state(remembered)
                .into_iter()
                .filter(|c| def.allows_state(c))
                .collect(),
        },
        None => ControlsState::NotResponding,
    })
}

fn open_aula(device: &PhysicalDevice) -> Result<aula::Aula<HidTransport>, String> {
    aula::find(&device.interfaces, HidTransport::open_one).map_err(|e| capitalise(&e.to_string()))
}

fn aula_state(def: &Definition, device: &PhysicalDevice) -> Result<ControlsState, String> {
    let caps = aula::read_all(&open_aula(device)?).map_err(|e| capitalise(&e.to_string()))?;
    Ok(ControlsState::Ready {
        capabilities: caps.into_iter().filter(|c| def.allows_state(c)).collect(),
    })
}

fn open_aula_hero(device: &PhysicalDevice) -> Result<aula_hero::Hero<HidTransport>, String> {
    HidTransport::open(device, &aula_hero::COLLECTION)
        .map(aula_hero::Hero::new)
        .map_err(|e| format!("Could not open the keyboard: {e}"))
}

fn aula_hero_state(def: &Definition, device: &PhysicalDevice) -> Result<ControlsState, String> {
    let caps = aula_hero::read_all(&open_aula_hero(device)?, def.allows_name("debounce"))
        .map_err(|e| capitalise(&e.to_string()))?;
    Ok(ControlsState::Ready {
        capabilities: caps.into_iter().filter(|c| def.allows_state(c)).collect(),
    })
}

fn open_aula_hfd(device: &PhysicalDevice) -> Result<aula_hfd::Hfd<HidTransport>, String> {
    HidTransport::open(device, &aula_hfd::COLLECTION)
        .map(aula_hfd::Hfd::new)
        .map_err(|e| format!("Could not open the keyboard: {e}"))
}

fn aula_hfd_state(def: &Definition, device: &PhysicalDevice) -> Result<ControlsState, String> {
    let caps =
        aula_hfd::read_all(&open_aula_hfd(device)?).map_err(|e| capitalise(&e.to_string()))?;
    Ok(ControlsState::Ready {
        capabilities: caps.into_iter().filter(|c| def.allows_state(c)).collect(),
    })
}

fn open_evision(device: &PhysicalDevice) -> Result<evision::Evision<HidTransport>, String> {
    HidTransport::open(device, &evision::COLLECTION)
        .map(evision::Evision::new)
        .map_err(|e| format!("Could not open the keyboard: {e}"))
}

fn evision_state(def: &Definition, device: &PhysicalDevice) -> Result<ControlsState, String> {
    match evision::read_all(&open_evision(device)?) {
        Ok(caps) => Ok(ControlsState::Ready {
            capabilities: caps.into_iter().filter(|c| def.allows_state(c)).collect(),
        }),
        Err(evision::EvisionError::Unreached) => Ok(ControlsState::NotResponding),
        // Nobody has recorded what the receiver says while the keyboard sleeps; it may be nothing.
        Err(evision::EvisionError::NoReply) if evision::through_receiver(device) => {
            Ok(ControlsState::NotResponding)
        }
        Err(e) => Err(capitalise(&e.to_string())),
    }
}

fn open_glorious(device: &PhysicalDevice) -> Result<glorious::Glorious<HidTransport>, String> {
    glorious::find(&device.interfaces, HidTransport::open_one)
        .map_err(|e| capitalise(&e.to_string()))
}

fn glorious_state(def: &Definition, device: &PhysicalDevice) -> Result<ControlsState, String> {
    let caps =
        glorious::read_all(&open_glorious(device)?).map_err(|e| capitalise(&e.to_string()))?;
    Ok(ControlsState::Ready {
        capabilities: caps.into_iter().filter(|c| def.allows_state(c)).collect(),
    })
}

fn open_royuan(device: &PhysicalDevice) -> Result<royuan::Royuan<HidTransport>, String> {
    let Some(interface) = royuan::collection(&device.interfaces) else {
        return Err(if cfg!(target_arch = "wasm32") {
            NEEDS_APP.into()
        } else {
            "Could not find the keyboard's settings; plug it in with its cable.".into()
        });
    };
    HidTransport::open_one(interface)
        .map(royuan::Royuan::new)
        .map_err(|e| format!("Could not open the keyboard: {e}"))
}

fn royuan_state(def: &Definition, device: &PhysicalDevice) -> Result<ControlsState, String> {
    let caps = royuan::read_all(&open_royuan(device)?).map_err(|e| capitalise(&e.to_string()))?;
    Ok(ControlsState::Ready {
        capabilities: caps.into_iter().filter(|c| def.allows_state(c)).collect(),
    })
}

const NEEDS_APP: &str = "Websites can't reach this device's settings. Use the AnyGear app instead, from anygear.app/download.";

/// Opens a base's settings port, with what is remembered about that base between requests.
#[cfg(not(target_arch = "wasm32"))]
fn with_moza<T>(
    device: &PhysicalDevice,
    work: impl FnOnce(&mut moza::Port, &mut moza::Memory) -> Result<T, moza::MozaError>,
) -> Result<T, String> {
    static MEMORY: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<(u16, u16), moza::Memory>>,
    > = std::sync::LazyLock::new(Default::default);
    let ids = (device.vendor_id, device.product_id);
    let mut all = MEMORY.lock().unwrap_or_else(|e| e.into_inner());
    moza::open(ids.0, ids.1)
        .and_then(|mut base| work(&mut base, all.entry(ids).or_default()))
        .map_err(|e| capitalise(&e.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
fn moza_settings(device: &PhysicalDevice) -> Result<Vec<CapabilityState>, String> {
    with_moza(device, moza::read_all)
}

/// The settings need the serial port, which MOZA Pit House keeps to itself while it's open. The
/// live view doesn't, so the wheel still shows without them, with a notice saying why.
fn moza_controls(
    def: &Definition,
    settings: Result<Vec<CapabilityState>, String>,
) -> DeviceControls {
    let (mut capabilities, notice) = match settings {
        Ok(caps) => (caps, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    if let Some(live) = &def.live_input {
        capabilities.push(CapabilityState::LiveInput {
            pedals: live.pedals.iter().map(|p| p.name.clone()).collect(),
        });
    }
    let state = ControlsState::Ready {
        capabilities: capabilities
            .into_iter()
            .filter(|c| def.allows_state(c))
            .collect(),
    };
    DeviceControls {
        notice,
        ..wrap(def, false, state)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn apply_moza(device: &PhysicalDevice, value: &CapabilityValue) -> Result<(), String> {
    with_moza(device, |base, memory| moza::apply(base, memory, value))
}

#[cfg(not(target_arch = "wasm32"))]
fn act_on_moza(device: &PhysicalDevice, action: moza::Action) -> Result<(), String> {
    with_moza(device, |base, _| moza::act(base, action))
}

#[cfg(target_arch = "wasm32")]
fn act_on_moza(_: &PhysicalDevice, _: moza::Action) -> Result<(), String> {
    Err(NEEDS_APP.into())
}

#[cfg(target_arch = "wasm32")]
fn moza_settings(_: &PhysicalDevice) -> Result<Vec<CapabilityState>, String> {
    Err(NEEDS_APP.into())
}

#[cfg(target_arch = "wasm32")]
fn apply_moza(_: &PhysicalDevice, _: &CapabilityValue) -> Result<(), String> {
    Err(NEEDS_APP.into())
}

fn open_wooting(device: &PhysicalDevice) -> Result<wooting::Wooting<HidTransport>, String> {
    HidTransport::open(device, &wooting::COLLECTION)
        .map(wooting::Wooting::new)
        .map_err(|e| format!("Could not open the keyboard: {e}"))
}

/// A Wooting keyboard's keys, from its definition.
fn wooting_layout(def: &Definition) -> Result<wooting::Layout, String> {
    let m = def
        .matrix
        .as_ref()
        .ok_or("This keyboard's definition has no key matrix.")?;
    let pos = |row: u8, col: u8| crate::capability::KeyPos { row, col };
    let mut keys = Vec::new();
    for (r, row) in m.layout.iter().enumerate() {
        for (c, code) in row.iter().enumerate() {
            if *code != 0 {
                keys.push((pos(r as u8, c as u8), *code));
            }
        }
    }
    let linked = def
        .linked_keys
        .iter()
        .flatten()
        .map(|[r, c, tr, tc]| (pos(*r, *c), pos(*tr, *tc)))
        .collect();
    Ok(wooting::Layout { keys, linked })
}

fn wooting_state(def: &Definition, device: &PhysicalDevice) -> Result<ControlsState, String> {
    let debounce = def.capabilities.iter().any(|c| c == "debounce");
    let caps = wooting::read_all(&open_wooting(device)?, &wooting_layout(def)?, debounce)
        .map_err(|e| capitalise(&e.to_string()))?;
    Ok(ControlsState::Ready {
        capabilities: caps
            .into_iter()
            .filter(|c| def.allows_state(c))
            .map(|c| narrow(def, c))
            .collect(),
    })
}

fn atk_state(def: &Definition, device: &PhysicalDevice) -> Result<ControlsState, String> {
    let matrix = atk_matrix(def)?;
    let caps = atk::read_all(&open_atk(device)?, matrix, &atk_features(def))
        .map_err(|e| capitalise(&e.to_string()))?;
    Ok(ControlsState::Ready {
        capabilities: caps
            .into_iter()
            .filter(|c| def.allows_state(c))
            .map(|c| narrow(def, c))
            .collect(),
    })
}

impl HidControls {
    fn wheel_state(&self, def: &Definition, device: &PhysicalDevice) -> ControlsState {
        let remembered = self
            .store
            .get(&store::device_key(device.vendor_id, device.product_id));
        let mut capabilities = Vec::new();
        if let Some(range) = &def.wheel_range {
            capabilities.push(CapabilityState::WheelRange {
                degrees: remembered.get("wheel_range").copied(),
                min: range.min,
                max: range.max,
            });
        }
        capabilities.push(CapabilityState::WheelCentering {
            percent: remembered
                .get("wheel_centering")
                .map(|v| (*v).min(100) as u8),
        });
        if let Some(live) = &def.live_input {
            capabilities.push(CapabilityState::LiveInput {
                pedals: live.pedals.iter().map(|p| p.name.clone()).collect(),
            });
        }
        if let Some(leds) = def.rev_lights {
            capabilities.push(CapabilityState::RevLights { leds });
        }
        capabilities.push(CapabilityState::FfbLut);
        ControlsState::Ready {
            capabilities: capabilities
                .into_iter()
                .filter(|c| def.allows_state(c))
                .collect(),
        }
    }

    fn state(
        &self,
        resolved: &Resolved,
        device: &PhysicalDevice,
    ) -> Result<DeviceControls, String> {
        match resolved {
            Resolved::Wired(def) if def.family == "logitech-wheel" => {
                Ok(wrap(def, false, self.wheel_state(def, device)))
            }
            Resolved::Wired(def) if def.family == "atk-he" => {
                Ok(wrap(def, false, atk_state(def, device)?))
            }
            Resolved::Wired(def) if def.family == "via" => {
                Ok(wrap(def, false, via_state(def, device)?))
            }
            Resolved::Wired(def) if def.family == "wooting" => {
                Ok(wrap(def, false, wooting_state(def, device)?))
            }
            Resolved::Wired(def) if def.family == "aula-f75" => {
                Ok(wrap(def, false, aula_state(def, device)?))
            }
            Resolved::Wired(def) if def.family == "aula-hero" => {
                Ok(wrap(def, false, aula_hero_state(def, device)?))
            }
            Resolved::Wired(def) if def.family == "aula-hfd" => {
                Ok(wrap(def, false, aula_hfd_state(def, device)?))
            }
            Resolved::Wired(def) if def.family == "evision" => Ok(wrap(
                def,
                evision::through_receiver(device),
                evision_state(def, device)?,
            )),
            Resolved::Wired(def) if def.family == "corsair" => corsair_controls(def, device, 0),
            Resolved::Paired(def, slot) if def.family == "corsair" => {
                corsair_controls(def, device, *slot)
            }
            Resolved::Wired(def) if def.family == "glorious" => {
                Ok(wrap(def, false, glorious_state(def, device)?))
            }
            Resolved::Wired(def) if def.family == "royuan" => {
                Ok(wrap(def, false, royuan_state(def, device)?))
            }
            Resolved::Wired(def) if def.family == "moza" => {
                Ok(moza_controls(def, moza_settings(device)))
            }
            Resolved::Wired(def) if def.family == "razer-headset" => {
                Ok(wrap(def, false, blackshark_state(def, device)?))
            }
            Resolved::Wired(def) if def.family == "steelseries-mouse" => {
                let remembered = self
                    .store
                    .get(&store::device_key(device.vendor_id, device.product_id));
                Ok(wrap(
                    def,
                    false,
                    steelseries_state(def, device, &remembered)?,
                ))
            }
            Resolved::Wired(def) if def.family == "headset" => {
                let remembered = self
                    .store
                    .get(&store::device_key(device.vendor_id, device.product_id));
                Ok(wrap(def, false, headset_state(def, device, &remembered)?))
            }
            // Nothing to read: the screen only takes pictures.
            Resolved::Wired(def) if def.family == "steelseries" => Ok(wrap(
                def,
                false,
                ControlsState::Ready {
                    capabilities: vec![CapabilityState::Screen {
                        width: steelseries::WIDTH,
                        height: steelseries::HEIGHT,
                    }],
                },
            )),
            Resolved::Wired(def) if def.family == "razer" => {
                let remembered = self
                    .store
                    .get(&store::device_key(device.vendor_id, device.product_id));
                Ok(wrap(def, false, razer_state(def, device, &remembered)?))
            }
            Resolved::Wired(def) => {
                let t = HidTransport::open(device, &hidpp::collections(device))
                    .map_err(|e| e.to_string())?;
                Ok(wrap(
                    def,
                    false,
                    hidpp_state(def, &mut Hidpp::new(t, hidpp::WIRED))?,
                ))
            }
            Resolved::Paired(def, slot) => {
                let t =
                    HidTransport::open(device, &hidpp::COLLECTIONS).map_err(|e| e.to_string())?;
                Ok(wrap(
                    def,
                    true,
                    hidpp_state(def, &mut Hidpp::new(t, *slot))?,
                ))
            }
        }
    }
}

impl Controls for HidControls {
    fn restarts(&self, device: &PhysicalDevice, value: &CapabilityValue) -> bool {
        // By cable only: nothing behind a receiver can change a rate that restarts it.
        definitions::for_wired(device.vendor_id, device.product_id)
            .is_some_and(|def| restarts(&def, value))
    }

    fn inputs(&self, device: &PhysicalDevice) -> Result<Option<LiveInputs>, String> {
        let Some(Resolved::Wired(def)) = resolve(device)? else {
            return Ok(None);
        };
        match (
            &def.live_input,
            def.capabilities.iter().any(|c| c == "live_input"),
        ) {
            (Some(live), true) => crate::joystick::read(device, live).map(Some),
            _ => Ok(None),
        }
    }

    fn controls(&self, device: &PhysicalDevice) -> Result<Option<DeviceControls>, String> {
        let Some(resolved) = resolve(device)? else {
            return Ok(None);
        };
        self.state(&resolved, device).map(Some)
    }

    fn lights(&self, device: &PhysicalDevice, count: u8) -> Result<(), String> {
        let Some(Resolved::Wired(def)) = resolve(device)? else {
            return Err("This device has no lights AnyGear can test.".into());
        };
        if def.family != "logitech-wheel" || !def.allows_lights(count) {
            return Err(NOT_ALLOWED.into());
        }
        let t = HidTransport::open(device, &logitech_wheel::COLLECTION)
            .map_err(|e| format!("Could not open the wheel: {e}"))?;
        logitech_wheel::set_lights(&t, count)
            .map_err(|e| format!("The wheel didn't accept the change: {e}"))
    }

    fn wheel_action(&self, device: &PhysicalDevice, action: moza::Action) -> Result<(), String> {
        match resolve(device)? {
            Some(Resolved::Wired(def))
                if def.family == "moza" && def.allows_name("wheel_tuning") =>
            {
                act_on_moza(device, action)
            }
            _ => Err(NO_WHEEL_ACTION.into()),
        }
    }

    fn screen(&self, device: &PhysicalDevice, picture: &[u8]) -> Result<(), String> {
        let Some(Resolved::Wired(def)) = resolve(device)? else {
            return Err(NO_SCREEN.into());
        };
        let Some(packing) = def.screen.filter(|_| def.allows_name("screen")) else {
            return Err(NO_SCREEN.into());
        };
        if picture.len() != steelseries::BYTES {
            return Err(NOT_ALLOWED.into());
        }
        let interface = steelseries::collection(&device.interfaces)
            .ok_or("AnyGear couldn't find this keyboard's screen.")?;
        let t = HidTransport::open_one(interface)
            .map_err(|e| format!("Could not open the keyboard: {e}"))?;
        steelseries::draw(&t, packing, picture)
            .map_err(|e| format!("The keyboard didn't take the picture: {e}"))
    }

    fn set(
        &self,
        device: &PhysicalDevice,
        value: CapabilityValue,
    ) -> Result<DeviceControls, String> {
        self.set_many(device, vec![value])
    }

    fn ffb_begin(&self, device: &PhysicalDevice) -> Result<(), String> {
        let (def, t) = ffb_wheel(device)?;
        t.write(&logitech_wheel::stop_force_report())
            .map_err(|e| format!("The wheel didn't accept the change: {e}"))?;
        let range = def.wheel_range.as_ref().map_or(900, |r| r.max);
        logitech_wheel::set_range(&t, range)
            .map_err(|e| format!("The wheel didn't accept the change: {e}"))
    }

    fn ffb_step(&self, device: &PhysicalDevice, level: f32) -> Result<ffb::Step, String> {
        if !level.is_finite() || level == 0.0 || level.abs() > 1.0 {
            return Err(NOT_ALLOWED.into());
        }
        let (def, transport) = ffb_wheel(device)?;
        let mut io = LogitechFfb {
            transport,
            device,
            live: def.live_input.clone().ok_or(NO_FFB)?,
            half_range: f32::from(def.wheel_range.as_ref().map_or(900, |r| r.max)) / 2.0,
        };
        ffb::measure_step(&mut io, level)
    }

    fn ffb_end(&self, device: &PhysicalDevice) -> Result<bool, String> {
        let (def, t) = ffb_wheel(device)?;
        let stopped = t.write(&logitech_wheel::stop_force_report());
        let remembered = self
            .store
            .get(&store::device_key(device.vendor_id, device.product_id));
        let range = remembered
            .get("wheel_range")
            .copied()
            .or(def.wheel_range.as_ref().map(|r| r.max))
            .unwrap_or(900);
        // Without a remembered spring, off, as the wheel's drivers leave it.
        let centering = remembered
            .get("wheel_centering")
            .map_or(0, |v| (*v).min(100) as u8);
        stopped.map_err(|e| format!("The wheel didn't stop: {e}"))?;
        // Last, slot 1 goes back to playing a zero force as the drivers left it; stopped, a
        // game's forces would vanish until the wheel was turned off and on.
        logitech_wheel::set_range(&t, range)
            .and_then(|_| logitech_wheel::set_centering(&t, centering))
            .and_then(|_| t.write(&logitech_wheel::idle_force_report()))
            .map_err(|e| format!("The wheel didn't take its settings back: {e}"))?;
        // That alone wasn't enough on a real G29: BeamNG still felt wrong until the wheel was
        // turned off and on. The test talks to the wheel behind its driver's back, and only a
        // reconnect makes the driver set it up again.
        if !reconnect_wheel(device, t) {
            return Ok(false);
        }
        // What the person set in AnyGear goes back on; anything else is the driver's to choose.
        if let Some(degrees) = remembered.get("wheel_range") {
            after_reconnect(device, |t| logitech_wheel::set_range(t, *degrees))?;
        }
        if remembered.contains_key("wheel_centering") {
            after_reconnect(device, |t| logitech_wheel::set_centering(t, centering))?;
        }
        Ok(true)
    }

    fn check(&self, device: &PhysicalDevice, values: &[CapabilityValue]) -> Result<(), String> {
        let Some(resolved) = resolve(device)? else {
            return Err("AnyGear can't change settings on this device yet.".into());
        };
        let (Resolved::Wired(def) | Resolved::Paired(def, _)) = &resolved;
        let original = self.original(device);
        if values.iter().all(|v| allowed(def, original.as_ref(), v)) {
            Ok(())
        } else {
            Err(NOT_ALLOWED.into())
        }
    }

    fn set_many(
        &self,
        device: &PhysicalDevice,
        values: Vec<CapabilityValue>,
    ) -> Result<DeviceControls, String> {
        let Some(resolved) = resolve(device)? else {
            return Err("AnyGear can't change settings on this device yet.".into());
        };
        let (Resolved::Wired(def) | Resolved::Paired(def, _)) = &resolved;
        let original = self.original(device);
        // Check everything first, so a refused value never leaves a half-applied profile.
        if !values.iter().all(|v| allowed(def, original.as_ref(), v)) {
            return Err(NOT_ALLOWED.into());
        }
        if values.is_empty() {
            return self.state(&resolved, device);
        }
        // What a write-only device had before can't be known, so there is no original to keep.
        // An original from before AnyGear could change one of these gets it added.
        let incomplete = match &original {
            None => true,
            Some(o) => values.iter().any(|v| profiles::lacks(o, v)),
        };
        if incomplete && !def.write_only() {
            self.keep_original(&resolved, device);
        }
        let total = values.len();
        let mut restarted = None;
        let mut values = values.into_iter().enumerate().peekable();
        while let Some((i, value)) = values.next() {
            let restarts = restarts(def, &value);
            // Rapid trigger groups in a row go to an ATK keyboard as one write, not one each.
            let result = if def.family == "atk-he" && is_rapid(&value) {
                let mut run = vec![value];
                while let Some((_, next)) = values.next_if(|(_, v)| is_rapid(v)) {
                    run.push(next);
                }
                apply_atk_rapid(def, device, &run)
            } else {
                self.apply_one(&resolved, device, value)
            };
            result.map_err(|e| match (total, i) {
                (1, _) => e,
                (_, 0) => format!("{e} Nothing was changed."),
                _ => format!("{e} The {i} changes before it were applied."),
            })?;
            if restarts {
                // The device restarts to apply it; wait until it answers again.
                restarted = Some(self.wait_for_restart(&resolved, device)?);
            }
        }
        match restarted {
            Some(state) if total == 1 => Ok(state),
            _ => self.state(&resolved, device),
        }
    }
}

impl HidControls {
    fn original(&self, device: &PhysicalDevice) -> Option<Profile> {
        self.profiles
            .as_ref()?
            .original(&store::device_key(device.vendor_id, device.product_id))
    }

    /// Saves how the device is now as its "Original" profile. A failure here never stops the
    /// change itself.
    fn keep_original(&self, resolved: &Resolved, device: &PhysicalDevice) {
        let Some(profiles) = &self.profiles else {
            return;
        };
        let Ok(DeviceControls {
            state: ControlsState::Ready { capabilities },
            ..
        }) = self.state(resolved, device)
        else {
            return;
        };
        let original = Profile {
            format: profiles::FORMAT,
            name: profiles::ORIGINAL.to_string(),
            device: store::device_key(device.vendor_id, device.product_id),
            saved_at: profiles::now(),
            values: profiles::snapshot(&capabilities),
        };
        if let Err(e) = profiles.keep_original(&original) {
            eprintln!("anygear: couldn't keep the original settings: {e}");
        }
    }

    /// Remembers settings the device can't report.
    fn remember(&self, device: &PhysicalDevice, values: Vec<(String, u16)>) -> Result<(), String> {
        let key = store::device_key(device.vendor_id, device.product_id);
        for (name, stored) in values {
            self.store
                .set(&key, &name, stored)
                .map_err(|e| format!("Applied, but AnyGear couldn't remember it: {e}"))?;
        }
        Ok(())
    }

    fn wait_for_restart(
        &self,
        resolved: &Resolved,
        device: &PhysicalDevice,
    ) -> Result<DeviceControls, String> {
        for _ in 0..12 {
            crate::clock::sleep(std::time::Duration::from_millis(500));
            if let Ok(state) = self.state(resolved, device) {
                return Ok(state);
            }
        }
        Err("The polling rate was sent, but the device hasn't come back yet. Unplug it and plug it back in if it doesn't reappear.".into())
    }

    /// Makes one change the definition has already allowed.
    fn apply_one(
        &self,
        resolved: &Resolved,
        device: &PhysicalDevice,
        value: CapabilityValue,
    ) -> Result<(), String> {
        match (resolved, value) {
            (Resolved::Wired(def), value) if def.family == "logitech-wheel" => {
                let t = HidTransport::open(device, &logitech_wheel::COLLECTION)
                    .map_err(|e| format!("Could not open the wheel: {e}"))?;
                let key = store::device_key(device.vendor_id, device.product_id);
                let (name, stored) = match value {
                    CapabilityValue::WheelRange(degrees) => {
                        logitech_wheel::set_range(&t, degrees)
                            .map_err(|e| format!("The wheel didn't accept the change: {e}"))?;
                        ("wheel_range", degrees)
                    }
                    CapabilityValue::WheelCentering(percent) => {
                        logitech_wheel::set_centering(&t, percent)
                            .map_err(|e| format!("The wheel didn't accept the change: {e}"))?;
                        ("wheel_centering", u16::from(percent))
                    }
                    _ => return Err("That setting isn't available on this wheel.".into()),
                };
                self.store
                    .set(&key, name, stored)
                    .map_err(|e| format!("Applied, but AnyGear couldn't remember it: {e}"))?;
            }
            (Resolved::Wired(def), value) if def.family == "via" => {
                self.apply_via(def, device, value)?;
            }
            (Resolved::Wired(def), value) if def.family == "razer" => {
                self.remember(device, apply_razer(def, device, value)?)?;
            }
            (Resolved::Wired(def), value) if def.family == "razer-headset" => {
                blackshark::apply(&open_blackshark(device)?, &value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
            (Resolved::Wired(def), value) if def.family == "steelseries-mouse" => {
                let protocol = def.steelseries.ok_or(NOT_ALLOWED)?;
                let t = open_steelseries(device, protocol)?;
                let changed = steelseries_mouse::apply(&t, protocol, &value)
                    .map_err(|e| capitalise(&e.to_string()))?;
                self.remember(device, changed)?;
            }
            (Resolved::Wired(def), value) if def.family == "headset" => {
                let changed = open_headset(def, device)?
                    .ok_or(headsets::HeadsetError::NoReply)
                    .and_then(|h| h.apply(&value))
                    .map_err(|e| capitalise(&e.to_string()))?;
                self.remember(device, changed)?;
            }
            (Resolved::Wired(def), value) if def.family == "aula-f75" => {
                aula::apply(&open_aula(device)?, &value).map_err(|e| capitalise(&e.to_string()))?;
            }
            (Resolved::Wired(def), value) if def.family == "aula-hero" => {
                aula_hero::apply(&open_aula_hero(device)?, &value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
            (Resolved::Wired(def), value) if def.family == "aula-hfd" => {
                aula_hfd::apply(&open_aula_hfd(device)?, &value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
            (Resolved::Wired(def), value) if def.family == "evision" => {
                evision::apply(&open_evision(device)?, &value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
            (Resolved::Wired(def), value) if def.family == "corsair" => {
                corsair::apply(&open_corsair(def, device, 0)?, &value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
            (Resolved::Paired(def, slot), value) if def.family == "corsair" => {
                corsair::apply(&open_corsair(def, device, *slot)?, &value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
            (Resolved::Wired(def), value) if def.family == "glorious" => {
                glorious::apply(&open_glorious(device)?, &value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
            (Resolved::Wired(def), value) if def.family == "royuan" => {
                royuan::apply(&open_royuan(device)?, &value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
            (Resolved::Wired(def), value) if def.family == "moza" => {
                apply_moza(device, &value)?;
            }
            (Resolved::Wired(def), value) if def.family == "wooting" => {
                wooting::apply(&open_wooting(device)?, &wooting_layout(def)?, &value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
            (Resolved::Wired(def), value) if def.family == "atk-he" => {
                let pair_slots = atk_features(def).pair_slots;
                // Actuation goes key by key, so keys before a refused one have already moved.
                let partly =
                    matches!(&value, CapabilityValue::Actuation { keys, .. } if keys.len() > 1);
                atk::apply(&open_atk(device)?, atk_matrix(def)?, pair_slots, &value).map_err(
                    |e| {
                        let e = capitalise(&e.to_string());
                        if partly {
                            format!("{e} Some of the keys may already have changed; the page shows each key as it is now.")
                        } else {
                            format!("{e} Nothing else was changed.")
                        }
                    },
                )?;
            }
            (Resolved::Wired(_), value) => {
                let t = HidTransport::open(device, &hidpp::collections(device))
                    .map_err(|e| e.to_string())?;
                logitech::apply(&mut Hidpp::new(t, hidpp::WIRED), value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
            (Resolved::Paired(_, slot), value) => {
                let t =
                    HidTransport::open(device, &hidpp::COLLECTIONS).map_err(|e| e.to_string())?;
                logitech::apply(&mut Hidpp::new(t, *slot), value)
                    .map_err(|e| capitalise(&e.to_string()))?;
            }
        }
        Ok(())
    }
}

impl HidControls {
    /// Sets keys on a VIA keyboard, within what its firmware says it has: its own layer count,
    /// and on firmware from before QMK 0.19 only the keycodes both numberings share. A key may
    /// still go back to what it was when AnyGear first saw the keyboard.
    fn apply_via(
        &self,
        def: &Definition,
        device: &PhysicalDevice,
        value: CapabilityValue,
    ) -> Result<(), String> {
        let keyboard = open_via(device)?;
        let info = keyboard.info().map_err(|e| capitalise(&e.to_string()))?;
        let failed =
            |e: via::ViaError| format!("{} Nothing else was changed.", capitalise(&e.to_string()));
        let (layer, keys) = match value {
            CapabilityValue::KeyMap { layer, keys } => (layer, keys),
            CapabilityValue::LayoutOptions(options) => {
                return keyboard.set_layout_options(options).map_err(failed);
            }
            CapabilityValue::Lighting {
                zone,
                effect,
                brightness,
                speed,
                color,
                ..
            } => {
                if info.legacy {
                    return Err("This keyboard's firmware is older than QMK 0.19, so AnyGear can't change its lighting.".into());
                }
                let spec = def
                    .via
                    .as_ref()
                    .and_then(|v| v.zone(&zone))
                    .ok_or(NOT_ALLOWED)?;
                return keyboard
                    .set_light(spec, effect, brightness, speed, color)
                    .map_err(failed);
            }
            _ => return Err("That setting isn't available on this keyboard.".into()),
        };
        if layer >= info.layers {
            return Err(format!(
                "This keyboard has {} layers, so there is no {}.",
                info.layers,
                via::layer_name(layer)
            ));
        }
        let original = self.original(device);
        let fits = |k: &crate::capability::KeyCode| {
            let usable = if info.legacy {
                keycodes::assignable_legacy(k.code, layer)
            } else {
                keycodes::assignable(k.code, layer, info.layers)
            };
            usable
                || original.as_ref().and_then(|p| {
                    profiles::original_code(
                        p,
                        layer,
                        crate::capability::KeyPos {
                            row: k.row,
                            col: k.col,
                        },
                    )
                }) == Some(k.code)
        };
        if !keys.iter().all(fits) {
            return Err(if info.legacy {
                "This keyboard's firmware is older than QMK 0.19, so AnyGear can only give its keys letters, symbols, media keys and shortcuts.".into()
            } else {
                NOT_ALLOWED.into()
            });
        }
        via::set_keys(&keyboard, layer, &keys).map_err(|e| {
            let e = capitalise(&e.to_string());
            if keys.len() > 1 {
                format!("{e} Keys before it may already have changed; the page shows each key as it is now.")
            } else {
                e
            }
        })
    }
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

/// Fixed answers, for testing clients and the service without hardware.
pub struct MockControls {
    pub controls: Option<DeviceControls>,
    pub set_result: Result<DeviceControls, String>,
}

impl Controls for MockControls {
    fn controls(&self, _device: &PhysicalDevice) -> Result<Option<DeviceControls>, String> {
        Ok(self.controls.clone())
    }
    fn set(
        &self,
        _device: &PhysicalDevice,
        _value: CapabilityValue,
    ) -> Result<DeviceControls, String> {
        self.set_result.clone()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn kinds(c: &DeviceControls) -> Vec<bool> {
        let ControlsState::Ready { capabilities } = &c.state else {
            panic!("not ready");
        };
        capabilities
            .iter()
            .map(|c| matches!(c, CapabilityState::LiveInput { pedals } if pedals.len() == 3))
            .collect()
    }

    #[test]
    fn only_a_restarting_devices_polling_rate_counts_as_a_restart() {
        let rate = CapabilityValue::PollingRate(1000);
        let keyboard = definitions::by_id("atk-rs7-air").unwrap();
        assert!(restarts(&keyboard, &rate));
        let dead_zone = CapabilityValue::DeadZone { top: 0, bottom: 0 };
        assert!(!restarts(&keyboard, &dead_zone));
        let mouse = definitions::by_id("logitech-g-pro-x-superlight").unwrap();
        assert!(!restarts(&mouse, &rate));
    }

    #[test]
    fn a_moza_base_shows_its_live_view_when_its_settings_cannot_be_reached() {
        let def = definitions::by_id("moza-r5").unwrap();
        let busy = capitalise(&moza::MozaError::Busy.to_string());
        let c = moza_controls(&def, Err(busy));
        assert_eq!(kinds(&c), [true]);
        assert!(c.notice.unwrap().contains("close MOZA Pit House"));

        let strength = CapabilityState::FfbStrength { percent: 70 };
        let c = moza_controls(&def, Ok(vec![strength]));
        assert_eq!(kinds(&c), [false, true]);
        assert_eq!(c.notice, None);
    }
}
