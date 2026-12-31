//! The shared vocabulary of things a device can do. The app and CLI draw controls from these
//! and never see a protocol.

use serde::{Deserialize, Serialize};

/// The current state of one capability, with what may be chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CapabilityState {
    Battery {
        /// Estimated charge, if the device reports enough to estimate it.
        percent: Option<u8>,
        charging: bool,
    },
    Dpi {
        value: u16,
        /// Every DPI the device accepts, ascending.
        choices: Vec<u16>,
        /// False while onboard memory controls DPI.
        changeable: bool,
    },
    PollingRate {
        /// `None` when the device can't report it and AnyGear hasn't set it.
        hz: Option<u16>,
        choices: Vec<u16>,
        changeable: bool,
    },
    OnboardMemory {
        enabled: bool,
    },
    /// How loud a headset plays your own voice back to you, 0 to 100. `None` when the headset
    /// can't report it and AnyGear hasn't set it.
    Sidetone {
        percent: Option<u8>,
        /// How many levels above off the headset has, evenly spread; 0 when it takes any percent.
        #[serde(default, skip_serializing_if = "is_zero")]
        levels: u8,
    },
    /// A headset's equaliser: one gain per band, in dB, between `min` and `max`.
    Equalizer {
        bands: Vec<EqBand>,
        min: i8,
        max: i8,
    },
    /// Minutes without use before a headset turns itself off, 0 for never.
    AutoOff {
        /// `None` when the headset can't report it and AnyGear hasn't set it.
        minutes: Option<u8>,
        /// The only values the headset takes; empty when it takes any.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        choices: Vec<u8>,
    },
    /// Lock-to-lock rotation in degrees. `None` until AnyGear has set it, because the wheel
    /// can't report it.
    WheelRange {
        degrees: Option<u16>,
        min: u16,
        max: u16,
    },
    /// A wheel's overall force feedback strength, 0 to 100.
    FfbStrength {
        percent: u8,
    },
    /// A wheel base's own settings, each a number (an on/off one is 0 or 1). Which there are
    /// depends on the base; `moza::TUNING` names them.
    WheelTuning {
        settings: Vec<TuningSetting>,
    },
    /// How strongly a wheel base pushes, in percent, when a game asks for 20, 40, 60, 80 and
    /// 100 percent.
    FfbCurve {
        points: Vec<u8>,
    },
    /// Which part of each pedal's travel counts, kept in the pedals.
    PedalRanges {
        pedals: Vec<PedalRange>,
    },
    /// How a steering wheel's rev lights look, kept in the wheel.
    RimLights {
        lights: RimLights,
        brightness_max: u8,
    },
    /// Centring spring strength, 0 (off) to 100. `None` until AnyGear has set it.
    WheelCentering {
        percent: Option<u8>,
    },
    /// How far each key of a Hall effect keyboard goes down before it counts as pressed.
    /// Distances are in micrometres (1000 = 1 mm).
    Actuation {
        keys: Vec<KeyDepth>,
        min: u16,
        max: u16,
    },
    /// Rapid trigger: a key lets go as soon as it starts rising and presses again as soon as it
    /// moves down, instead of at a fixed point. `press` and `release` are how far it must move.
    RapidTrigger {
        keys: Vec<KeyRapid>,
        min: u16,
        max: u16,
    },
    /// Travel ignored at the very top and bottom of every key, in micrometres.
    DeadZone {
        top: u16,
        bottom: u16,
        max: u16,
    },
    /// Pairs of opposite keys (A and D, say) that never count as held together. Also called
    /// SOCD or snap tap.
    KeyPairs {
        pairs: Vec<KeyPair>,
        /// How many pairs the keyboard can hold.
        slots: u8,
    },
    /// Keys that do one thing when tapped and another when held (mod-tap), or that latch on
    /// when tapped (toggle).
    TapHold {
        keys: Vec<TapHoldKey>,
        /// How many of each kind the keyboard can hold.
        slots: u8,
    },
    /// Dynamic keystroke: up to four actions on one key, each firing or held at chosen points
    /// of the key's travel.
    Dks {
        keys: Vec<DksKey>,
        slots: u8,
    },
    /// Lighting, one entry per zone: a keyboard's keys, its logo, its side strip.
    Lighting {
        zones: Vec<LightZone>,
    },
    /// Each key's own colour, shown by the per-key ("Custom") effect.
    KeyColors {
        keys: Vec<KeyColor>,
    },
    /// A keyboard's switches: layout, protection against mistakes, sleep.
    KeyboardOptions(KeyboardOptions),
    /// A filter against keys that chatter: one press read as two. Costs a little delay.
    Debounce {
        enabled: bool,
    },
    /// The device can show its live state (a wheel's steering and pedals): ask with
    /// `device.inputs`. Lists the pedals by name.
    LiveInput {
        pedals: Vec<String>,
    },
    /// A wheel's rev lights, which games light as the engine revs. AnyGear only lights them to
    /// test them, through `device.lights`; the wheel can't say which are lit.
    RevLights {
        leds: u8,
    },
    /// The wheel's force feedback response can be measured, to make a correction file (LUT)
    /// for racing games: `device.ffb_begin`, a `device.ffb_step` per force level,
    /// `device.ffb_end`, then `ffb.lut`.
    FfbLut,
    /// A small screen that shows a picture, one bit per dot: `device.screen`. The device can't
    /// say what it shows.
    Screen {
        width: u16,
        height: u16,
    },
    /// What every key does on each layer. Codes follow QMK's numbering (see `keycodes`).
    KeyMap {
        layers: Vec<KeyLayer>,
        /// What each key is on the factory first layer: how to draw it, whatever it does now.
        layout: Vec<KeyCode>,
        /// For a VIA keyboard, which of its layout choices are in use (split backspace, the
        /// bottom row and so on), packed as VIA packs them. The app draws keys from this.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layout_options: Option<u32>,
    },
    /// The DPI steps a mouse moves through, saved in its onboard memory: the one it starts at,
    /// and the one it drops to while a DPI shift button is held. Used while onboard memory is on.
    /// No steps: the mouse can't report them and AnyGear hasn't set them.
    DpiStages {
        stages: Vec<u16>,
        /// Index into `stages`.
        default: u8,
        /// Index into `stages`.
        shift: u8,
        min: u16,
        max: u16,
        step: u16,
        /// The only DPIs the mouse takes, when they aren't evenly spaced; else empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        choices: Vec<u16>,
        /// The number of steps can't change, and which one is in use is up to the mouse.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fixed: bool,
    },
    /// What each mouse button does, saved in its onboard memory. Used while onboard memory is on.
    MouseButtons {
        buttons: Vec<MouseButton>,
    },
    /// Analog main buttons: when they click, their rapid trigger and how the click feels, each
    /// in the mouse's own levels from 1 (haptics from 0, off) to its maximum.
    ClickFeel {
        buttons: Vec<ClickButton>,
        actuation_max: u8,
        rapid_trigger_max: u8,
        haptics_max: u8,
    },
}

/// One of a wheel base's own settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TuningSetting {
    pub id: String,
    pub value: u16,
    pub min: u16,
    pub max: u16,
    pub step: u16,
}

/// The part of a pedal's travel that counts, in percent: up to `start` reads as not pressed,
/// from `end` on as fully pressed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedalRange {
    pub pedal: String,
    pub start: u8,
    pub end: u8,
    /// Pressed reads as let go and the other way round.
    pub reversed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RimMode {
    Off,
    /// Lit by the game as the engine revs.
    Revs,
    /// Always lit.
    On,
}

/// A steering wheel's rev lights, first to last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RimLights {
    pub mode: RimMode,
    pub brightness: u8,
    pub colors: Vec<[u8; 3]>,
    /// How far up the rev range each light comes on, in percent; empty when the wheel leaves
    /// that to the game.
    #[serde(default)]
    pub shift_points: Vec<u8>,
}

/// One analog mouse button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClickButton {
    pub name: String,
    /// How far it goes down before it clicks; 1 is the shortest.
    pub actuation: u8,
    /// How far it moves back up to let go; 1 is the shortest.
    pub rapid_trigger: u8,
    /// How strong the click feels; 0 is off.
    pub haptics: u8,
}

/// One mouse button and what it does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouseButton {
    /// From the device's definition ("Left", "Back", ...).
    pub name: String,
    pub action: ButtonAction,
}

/// What a mouse button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ButtonAction {
    /// A mouse button: 1 left, 2 right, 3 middle, 4 back, 5 forward.
    Mouse { button: u8 },
    /// A keyboard key (a HID usage, the same numbers as QMK's basic keys), held with modifiers:
    /// bits 0-3 left Ctrl, Shift, Alt and Windows, bits 4-7 the right-hand ones. `key` may be 0
    /// when only modifiers are sent.
    Key { modifiers: u8, key: u8 },
    /// A media or system key (a HID consumer usage).
    Media { usage: u16 },
    /// Moves between DPI steps.
    Dpi { action: DpiAction },
    /// Does nothing.
    Off,
    /// Something AnyGear doesn't change, such as a macro or a profile switch. Kept as it is.
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DpiAction {
    /// The next step up.
    Up,
    /// The next step down.
    Down,
    /// Up through the steps, then back to the first.
    Cycle,
    /// Back to the step it starts at.
    Default,
    /// The shift step while the button is held (a "sniper" button).
    Shift,
}

/// One layer of a keymap, named by the device's definition ("Windows", "Windows Fn", ...).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyLayer {
    pub name: String,
    pub keys: Vec<KeyCode>,
}

/// What one key does on a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyCode {
    pub row: u8,
    pub col: u8,
    pub code: u16,
}

/// A controller's state right now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveInputs {
    /// -1 (full left) to 1 (full right).
    pub steering: Option<f32>,
    pub pedals: Vec<PedalReading>,
    /// The buttons held, numbered from 1.
    pub buttons: Vec<u16>,
    /// How many buttons the controller has, numbered 1 to this.
    #[serde(default)]
    pub button_count: u16,
    /// The hat switch: 0 up, then clockwise in eighths; `None` when centred.
    pub hat: Option<u8>,
}

/// One pedal: 0 up, 1 fully pressed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PedalReading {
    pub name: String,
    pub value: f32,
}

/// The level a percentage stands for on a device with `max` levels above off. Anything above 0%
/// is at least the first level, so it never turns off by rounding.
pub fn level_of(percent: u8, max: u8) -> u8 {
    let level = (u16::from(percent.min(100)) * u16::from(max) + 50) / 100;
    (level as u8).max(u8::from(percent > 0 && max > 0))
}

/// The percentage a level is shown as.
pub fn percent_of(level: u8, max: u8) -> u8 {
    ((u16::from(level.min(max)) * 100 + u16::from(max) / 2) / u16::from(max.max(1))) as u8
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// One equaliser band: its centre frequency and gain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EqBand {
    pub hz: u16,
    /// `None` when the headset can't report it and AnyGear hasn't set it.
    pub db: Option<i8>,
}

/// The lighting of one zone. Brightness and speed run from 0 to their maximum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightZone {
    /// "keys", "logo" or "side".
    pub id: String,
    pub effect: u8,
    pub effects: Vec<LightEffect>,
    pub brightness: u8,
    pub brightness_max: u8,
    pub speed: u8,
    pub speed_max: u8,
    pub color: [u8; 3],
    /// Full colour: the effect cycles through every colour instead of using `color`.
    pub colorful: bool,
}

/// One lighting effect and which settings it uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightEffect {
    pub id: u8,
    pub name: String,
    pub color: bool,
    pub speed: bool,
    pub colorful: bool,
    /// Shows each key's own colour (see `KeyColors`).
    pub per_key: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyColor {
    pub row: u8,
    pub col: u8,
    pub color: [u8; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyboardOptions {
    /// Mac layout: Option and Command where Alt and Windows are.
    pub mac: bool,
    /// WASD and the arrow keys swap places.
    pub swap_wasd: bool,
    /// The Windows key does nothing.
    pub win_lock: bool,
    /// 0 force 6-key, 1 detect automatically, 2 force every key.
    pub anti_ghosting: u8,
    /// Ignores presses caused by a shaking desk or switch tolerances.
    pub anti_accidental: bool,
    /// Adjusts for switch tolerances automatically.
    pub ai_match: bool,
    /// Minutes before the lights turn off when idle; 0 never.
    pub sleep: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TapHoldKind {
    /// Tapped: types `tap`. Held longer than `term`: holds `hold`.
    ModTap,
    /// Tapped: `tap` latches on until tapped again. Held: works as a normal key.
    Toggle,
}

/// Key codes here are USB HID usages (0x04 to 0xE7). `term` is in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TapHoldKey {
    pub row: u8,
    pub col: u8,
    pub kind: TapHoldKind,
    pub tap: u16,
    pub hold: u16,
    pub term: u16,
}

/// One DKS action. `status` is a 10-bit timeline over the four DKS points (pressed past the
/// top point, pressed past the bottom point, rising past the bottom point, rising past the top
/// point): bits 0, 3, 6 and 9 fire the action at points 1 to 4; bits 1, 4 and 7 keep it held
/// through the gap after points 1 to 3; bits 2 and 5 carry that hold on past points 2 and 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DksAction {
    pub code: u16,
    pub status: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DksKey {
    pub row: u8,
    pub col: u8,
    pub actions: Vec<DksAction>,
    /// The two travel points, in micrometres. 0 means the keyboard's own points (the RS7 Air
    /// always uses its own).
    pub top: u16,
    pub bottom: u16,
}

/// Where a key sits in the keyboard's matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyPos {
    pub row: u8,
    pub col: u8,
}

/// One key's actuation point, with what it types (a USB HID usage; above 0xFF for the
/// keyboard's own keys such as Fn) so it can be labelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyDepth {
    pub row: u8,
    pub col: u8,
    pub code: u16,
    pub depth: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyRapid {
    pub row: u8,
    pub col: u8,
    pub enabled: bool,
    pub press: u16,
    pub release: u16,
}

/// What happens when both keys of a pair are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairMode {
    /// The key pressed last wins (snap tap).
    LastPressed,
    /// The first key of the pair always wins.
    FirstWins,
    /// The second key of the pair always wins.
    SecondWins,
    /// Neither counts while both are held.
    Neither,
    /// Whichever key is pressed further down wins.
    Deeper,
    /// A mode AnyGear doesn't offer yet, set in the maker's app. Shown, never written.
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyPair {
    pub slot: u8,
    pub first: KeyPos,
    pub second: KeyPos,
    pub mode: PairMode,
}

/// A change to make.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum CapabilityValue {
    Dpi(u16),
    PollingRate(u16),
    OnboardMemory(bool),
    Sidetone(u8),
    /// Every band's gain in dB, in the headset's order.
    Equalizer(Vec<i8>),
    AutoOff(u8),
    WheelRange(u16),
    WheelCentering(u8),
    FfbStrength(u8),
    WheelTuning {
        id: String,
        value: u16,
    },
    FfbCurve(Vec<u8>),
    PedalRange(PedalRange),
    RimLights(RimLights),
    /// Sets the actuation point of these keys.
    Actuation {
        keys: Vec<KeyPos>,
        depth: u16,
    },
    /// Sets rapid trigger for these keys.
    RapidTrigger {
        keys: Vec<KeyPos>,
        enabled: bool,
        press: u16,
        release: u16,
    },
    DeadZone {
        top: u16,
        bottom: u16,
    },
    /// Puts a pair in a slot (`Other` is refused).
    KeyPair(KeyPair),
    /// Empties a pair slot.
    ClearKeyPair(u8),
    /// Makes a key a mod-tap or toggle key.
    TapHold {
        key: KeyPos,
        kind: TapHoldKind,
        tap: u16,
        hold: u16,
        term: u16,
    },
    /// Gives a key dynamic keystroke actions, at the keyboard's own travel points.
    Dks {
        key: KeyPos,
        actions: Vec<DksAction>,
    },
    /// Turns a mod-tap, toggle or DKS key back into a plain key that types `code`.
    PlainKey {
        key: KeyPos,
        code: u16,
    },
    /// Sets one zone's lighting.
    Lighting {
        zone: String,
        effect: u8,
        brightness: u8,
        speed: u8,
        color: [u8; 3],
        colorful: bool,
    },
    /// Sets these keys' own colours.
    KeyColors(Vec<KeyColor>),
    KeyboardOptions(KeyboardOptions),
    /// Turns the keyboard's debounce filter on or off.
    Debounce(bool),
    /// Which of a VIA keyboard's layout choices are in use (split backspace, the bottom row and
    /// so on), packed as VIA packs them. Only changes how the keyboard is drawn.
    LayoutOptions(u32),
    /// Sets what these keys do on one layer. A mod-tap, toggle or DKS key changed on the first
    /// layer becomes a plain key and its entry is emptied.
    KeyMap {
        layer: u8,
        keys: Vec<KeyCode>,
    },
    /// Sets a mouse's DPI steps (1 to 5), the one it starts at and the shift step.
    DpiStages {
        stages: Vec<u16>,
        default: u8,
        shift: u8,
    },
    /// Sets what one mouse button does (`button` counts from 0). `Other` is refused.
    MouseButton {
        button: u8,
        action: ButtonAction,
    },
    /// Sets one analog mouse button's levels (`button` counts from 0).
    ClickFeel {
        button: u8,
        actuation: u8,
        rapid_trigger: u8,
        haptics: u8,
    },
}

/// What the app shows in a device's Settings panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceControls {
    /// The device's own name from its definition (a receiver shows the paired mouse's name).
    pub name: String,
    pub definition: String,
    /// What the device is, from its definition: "mouse", "keyboard", "wheel", ...
    #[serde(default)]
    pub kind: String,
    /// True for definitions not yet confirmed by several people.
    pub experimental: bool,
    /// True when nobody has tried AnyGear with this model yet (added from public facts).
    #[serde(default)]
    pub untested: bool,
    /// True when the device is reached through a wireless receiver.
    #[serde(default)]
    pub through_receiver: bool,
    /// True while a wireless device sleeps and these are its last known settings.
    #[serde(default)]
    pub asleep: bool,
    /// Changes made while it slept, applied when it next answers.
    #[serde(default)]
    pub pending: Vec<CapabilityValue>,
    /// What people's reports in the evidence library say about this model, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Evidence>,
    /// Why some of the device's settings are missing, and what to do about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
    pub state: ControlsState,
}

/// What the reports in the repository's `evidence/` folder add up to for one definition, as
/// `scripts/evidence.mjs` writes it to `definitions/evidence-status.tsv`. Facts about the model,
/// never about anyone's own device.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    /// Capabilities someone saw working, or read and found sensible.
    pub verified: Vec<String>,
    /// Capabilities AnyGear changed and read back without anyone watching the device.
    #[serde(default)]
    pub read_back: Vec<String>,
    /// The connections that verified something: `usb:<product id>` or `wireless:<id>`.
    #[serde(default)]
    pub verified_matches: Vec<String>,
    /// How many people's reports count.
    #[serde(default)]
    pub reporters: u32,
    /// Capabilities someone saw not working.
    #[serde(default)]
    pub known_issues: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ControlsState {
    Ready {
        capabilities: Vec<CapabilityState>,
    },
    /// A wireless device that is asleep or switched off.
    NotResponding,
}
