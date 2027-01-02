//! Device definitions: data files saying which devices AnyGear may change, through which
//! protocol family, and within which limits. They can only switch on capabilities a family
//! driver implements; they can never carry raw bytes to send.
//!
//! Definitions are bundled into each release from the top-level `definitions/` directory.

use serde::Deserialize;

use crate::capability::{CapabilityState, CapabilityValue, KeyCode, KeyPos, PairMode, TapHoldKind};
use crate::keycodes;

/// Every bundled definition file. A test checks this matches the `definitions/` directory.
const BUNDLED: &[(&str, &str)] = &[
    (
        "logitech-g920.toml",
        include_str!("../../../definitions/logitech-g920.toml"),
    ),
    (
        "logitech-g923.toml",
        include_str!("../../../definitions/logitech-g923.toml"),
    ),
    (
        "logitech-g923-xbox.toml",
        include_str!("../../../definitions/logitech-g923-xbox.toml"),
    ),
    (
        "logitech-g533.toml",
        include_str!("../../../definitions/logitech-g533.toml"),
    ),
    (
        "logitech-g535.toml",
        include_str!("../../../definitions/logitech-g535.toml"),
    ),
    (
        "logitech-g935.toml",
        include_str!("../../../definitions/logitech-g935.toml"),
    ),
    (
        "logitech-g733.toml",
        include_str!("../../../definitions/logitech-g733.toml"),
    ),
    (
        "logitech-pro-x-wireless-headset.toml",
        include_str!("../../../definitions/logitech-pro-x-wireless-headset.toml"),
    ),
    (
        "logitech-g213.toml",
        include_str!("../../../definitions/logitech-g213.toml"),
    ),
    (
        "logitech-g512.toml",
        include_str!("../../../definitions/logitech-g512.toml"),
    ),
    (
        "logitech-g815.toml",
        include_str!("../../../definitions/logitech-g815.toml"),
    ),
    (
        "logitech-g915-tkl.toml",
        include_str!("../../../definitions/logitech-g915-tkl.toml"),
    ),
    (
        "atk-rs7-air.toml",
        include_str!("../../../definitions/atk-rs7-air.toml"),
    ),
    (
        "logitech-driving-force-gt.toml",
        include_str!("../../../definitions/logitech-driving-force-gt.toml"),
    ),
    (
        "logitech-g-pro.toml",
        include_str!("../../../definitions/logitech-g-pro.toml"),
    ),
    (
        "logitech-g-pro-wireless.toml",
        include_str!("../../../definitions/logitech-g-pro-wireless.toml"),
    ),
    (
        "logitech-g-pro-x-superlight-2.toml",
        include_str!("../../../definitions/logitech-g-pro-x-superlight-2.toml"),
    ),
    (
        "logitech-pro-x2-superstrike.toml",
        include_str!("../../../definitions/logitech-pro-x2-superstrike.toml"),
    ),
    (
        "logitech-g-pro-2.toml",
        include_str!("../../../definitions/logitech-g-pro-2.toml"),
    ),
    (
        "logitech-g-pro-x-superlight.toml",
        include_str!("../../../definitions/logitech-g-pro-x-superlight.toml"),
    ),
    (
        "logitech-g203.toml",
        include_str!("../../../definitions/logitech-g203.toml"),
    ),
    (
        "logitech-g25.toml",
        include_str!("../../../definitions/logitech-g25.toml"),
    ),
    (
        "logitech-g27.toml",
        include_str!("../../../definitions/logitech-g27.toml"),
    ),
    (
        "logitech-g29.toml",
        include_str!("../../../definitions/logitech-g29.toml"),
    ),
    (
        "logitech-g302.toml",
        include_str!("../../../definitions/logitech-g302.toml"),
    ),
    (
        "logitech-g303.toml",
        include_str!("../../../definitions/logitech-g303.toml"),
    ),
    (
        "logitech-g303-shroud.toml",
        include_str!("../../../definitions/logitech-g303-shroud.toml"),
    ),
    (
        "logitech-g305.toml",
        include_str!("../../../definitions/logitech-g305.toml"),
    ),
    (
        "logitech-g402.toml",
        include_str!("../../../definitions/logitech-g402.toml"),
    ),
    (
        "logitech-g403.toml",
        include_str!("../../../definitions/logitech-g403.toml"),
    ),
    (
        "logitech-g403-hero.toml",
        include_str!("../../../definitions/logitech-g403-hero.toml"),
    ),
    (
        "logitech-g403-wireless.toml",
        include_str!("../../../definitions/logitech-g403-wireless.toml"),
    ),
    (
        "logitech-g502-hero.toml",
        include_str!("../../../definitions/logitech-g502-hero.toml"),
    ),
    (
        "logitech-g502-lightspeed.toml",
        include_str!("../../../definitions/logitech-g502-lightspeed.toml"),
    ),
    (
        "logitech-g502-proteus-core.toml",
        include_str!("../../../definitions/logitech-g502-proteus-core.toml"),
    ),
    (
        "logitech-g502-proteus-spectrum.toml",
        include_str!("../../../definitions/logitech-g502-proteus-spectrum.toml"),
    ),
    (
        "logitech-g502-x.toml",
        include_str!("../../../definitions/logitech-g502-x.toml"),
    ),
    (
        "logitech-g502-x-lightspeed.toml",
        include_str!("../../../definitions/logitech-g502-x-lightspeed.toml"),
    ),
    (
        "logitech-g502-x-plus.toml",
        include_str!("../../../definitions/logitech-g502-x-plus.toml"),
    ),
    (
        "logitech-g603.toml",
        include_str!("../../../definitions/logitech-g603.toml"),
    ),
    (
        "logitech-g604.toml",
        include_str!("../../../definitions/logitech-g604.toml"),
    ),
    (
        "logitech-g703.toml",
        include_str!("../../../definitions/logitech-g703.toml"),
    ),
    (
        "logitech-g703-hero.toml",
        include_str!("../../../definitions/logitech-g703-hero.toml"),
    ),
    (
        "logitech-g705.toml",
        include_str!("../../../definitions/logitech-g705.toml"),
    ),
    (
        "logitech-g900.toml",
        include_str!("../../../definitions/logitech-g900.toml"),
    ),
    (
        "logitech-g903.toml",
        include_str!("../../../definitions/logitech-g903.toml"),
    ),
    (
        "logitech-g903-hero.toml",
        include_str!("../../../definitions/logitech-g903-hero.toml"),
    ),
    (
        "logitech-g602.toml",
        include_str!("../../../definitions/logitech-g602.toml"),
    ),
    (
        "logitech-m325.toml",
        include_str!("../../../definitions/logitech-m325.toml"),
    ),
    (
        "logitech-m500s.toml",
        include_str!("../../../definitions/logitech-m500s.toml"),
    ),
    (
        "logitech-m545.toml",
        include_str!("../../../definitions/logitech-m545.toml"),
    ),
    (
        "logitech-m585.toml",
        include_str!("../../../definitions/logitech-m585.toml"),
    ),
    (
        "logitech-m720.toml",
        include_str!("../../../definitions/logitech-m720.toml"),
    ),
    (
        "logitech-m705.toml",
        include_str!("../../../definitions/logitech-m705.toml"),
    ),
    (
        "logitech-mx-anywhere-2.toml",
        include_str!("../../../definitions/logitech-mx-anywhere-2.toml"),
    ),
    (
        "logitech-mx-anywhere-2s.toml",
        include_str!("../../../definitions/logitech-mx-anywhere-2s.toml"),
    ),
    (
        "logitech-mx-anywhere-3.toml",
        include_str!("../../../definitions/logitech-mx-anywhere-3.toml"),
    ),
    (
        "logitech-mx-ergo.toml",
        include_str!("../../../definitions/logitech-mx-ergo.toml"),
    ),
    (
        "logitech-mx-master.toml",
        include_str!("../../../definitions/logitech-mx-master.toml"),
    ),
    (
        "logitech-mx-master-2s.toml",
        include_str!("../../../definitions/logitech-mx-master-2s.toml"),
    ),
    (
        "logitech-mx-master-3.toml",
        include_str!("../../../definitions/logitech-mx-master-3.toml"),
    ),
    (
        "logitech-mx-master-3s.toml",
        include_str!("../../../definitions/logitech-mx-master-3s.toml"),
    ),
    (
        "logitech-mx-master-3s-business.toml",
        include_str!("../../../definitions/logitech-mx-master-3s-business.toml"),
    ),
    (
        "logitech-mx-master-4.toml",
        include_str!("../../../definitions/logitech-mx-master-4.toml"),
    ),
    (
        "logitech-mx-anywhere-3s.toml",
        include_str!("../../../definitions/logitech-mx-anywhere-3s.toml"),
    ),
    (
        "logitech-mx-anywhere-3b.toml",
        include_str!("../../../definitions/logitech-mx-anywhere-3b.toml"),
    ),
    (
        "logitech-mx-vertical.toml",
        include_str!("../../../definitions/logitech-mx-vertical.toml"),
    ),
    (
        "logitech-mx518.toml",
        include_str!("../../../definitions/logitech-mx518.toml"),
    ),
    (
        "aula-f75.toml",
        include_str!("../../../definitions/aula-f75.toml"),
    ),
    (
        "aula-hero-68.toml",
        include_str!("../../../definitions/aula-hero-68.toml"),
    ),
    (
        "aula-mini60he-max.toml",
        include_str!("../../../definitions/aula-mini60he-max.toml"),
    ),
    (
        "corsair-ironclaw-rgb-wireless.toml",
        include_str!("../../../definitions/corsair-ironclaw-rgb-wireless.toml"),
    ),
    (
        "corsair-vanguard-96.toml",
        include_str!("../../../definitions/corsair-vanguard-96.toml"),
    ),
    (
        "gamakay-lk67.toml",
        include_str!("../../../definitions/gamakay-lk67.toml"),
    ),
    (
        "glorious-model-o.toml",
        include_str!("../../../definitions/glorious-model-o.toml"),
    ),
    (
        "moza-r3.toml",
        include_str!("../../../definitions/moza-r3.toml"),
    ),
    (
        "moza-r5.toml",
        include_str!("../../../definitions/moza-r5.toml"),
    ),
    (
        "moza-r9.toml",
        include_str!("../../../definitions/moza-r9.toml"),
    ),
    (
        "moza-r12.toml",
        include_str!("../../../definitions/moza-r12.toml"),
    ),
    (
        "moza-r16-r21.toml",
        include_str!("../../../definitions/moza-r16-r21.toml"),
    ),
    (
        "razer-blackshark-v2-pro.toml",
        include_str!("../../../definitions/razer-blackshark-v2-pro.toml"),
    ),
    (
        "redragon-k708-pro.toml",
        include_str!("../../../definitions/redragon-k708-pro.toml"),
    ),
    (
        "steelseries-arctis-1.toml",
        include_str!("../../../definitions/steelseries-arctis-1.toml"),
    ),
    (
        "steelseries-arctis-7.toml",
        include_str!("../../../definitions/steelseries-arctis-7.toml"),
    ),
    (
        "steelseries-arctis-7-plus.toml",
        include_str!("../../../definitions/steelseries-arctis-7-plus.toml"),
    ),
    (
        "steelseries-arctis-nova-3.toml",
        include_str!("../../../definitions/steelseries-arctis-nova-3.toml"),
    ),
    (
        "steelseries-arctis-nova-5.toml",
        include_str!("../../../definitions/steelseries-arctis-nova-5.toml"),
    ),
    (
        "steelseries-arctis-nova-7.toml",
        include_str!("../../../definitions/steelseries-arctis-nova-7.toml"),
    ),
    (
        "steelseries-arctis-nova-pro-wireless.toml",
        include_str!("../../../definitions/steelseries-arctis-nova-pro-wireless.toml"),
    ),
    (
        "hyperx-cloud-alpha-wireless.toml",
        include_str!("../../../definitions/hyperx-cloud-alpha-wireless.toml"),
    ),
    (
        "hyperx-cloud-flight.toml",
        include_str!("../../../definitions/hyperx-cloud-flight.toml"),
    ),
    (
        "hyperx-cloud-3.toml",
        include_str!("../../../definitions/hyperx-cloud-3.toml"),
    ),
    (
        "audeze-maxwell.toml",
        include_str!("../../../definitions/audeze-maxwell.toml"),
    ),
    (
        "steelseries-apex-pro.toml",
        include_str!("../../../definitions/steelseries-apex-pro.toml"),
    ),
    (
        "steelseries-apex-pro-tkl.toml",
        include_str!("../../../definitions/steelseries-apex-pro-tkl.toml"),
    ),
    (
        "steelseries-apex-7.toml",
        include_str!("../../../definitions/steelseries-apex-7.toml"),
    ),
    (
        "steelseries-apex-7-tkl.toml",
        include_str!("../../../definitions/steelseries-apex-7-tkl.toml"),
    ),
    (
        "steelseries-apex-5.toml",
        include_str!("../../../definitions/steelseries-apex-5.toml"),
    ),
    (
        "steelseries-apex-pro-gen-3.toml",
        include_str!("../../../definitions/steelseries-apex-pro-gen-3.toml"),
    ),
    (
        "wooting-two-he-arm.toml",
        include_str!("../../../definitions/wooting-two-he-arm.toml"),
    ),
    (
        "wooting-60he-arm.toml",
        include_str!("../../../definitions/wooting-60he-arm.toml"),
    ),
    (
        "wooting-60he-plus.toml",
        include_str!("../../../definitions/wooting-60he-plus.toml"),
    ),
    (
        "wooting-60he-v2.toml",
        include_str!("../../../definitions/wooting-60he-v2.toml"),
    ),
    (
        "wooting-80he.toml",
        include_str!("../../../definitions/wooting-80he.toml"),
    ),
    (
        "wooting-80he-plus.toml",
        include_str!("../../../definitions/wooting-80he-plus.toml"),
    ),
    (
        "wooting-uwu.toml",
        include_str!("../../../definitions/wooting-uwu.toml"),
    ),
    (
        "wooting-uwu-rgb.toml",
        include_str!("../../../definitions/wooting-uwu-rgb.toml"),
    ),
];

pub const FAMILIES: &[&str] = &[
    "logitech-hidpp20",
    "logitech-wheel",
    "atk-he",
    "via",
    "razer",
    "razer-headset",
    "steelseries-mouse",
    "headset",
    "wooting",
    "aula-f75",
    "aula-hero",
    "aula-hfd",
    "evision",
    "corsair",
    "glorious",
    "royuan",
    "moza",
    "steelseries",
];

/// Keyboards running QMK with VIA, generated by `scripts/import-via.mjs` from VIA's own keyboard
/// list: one line each, `vvvv-pppp`, matrix rows, matrix columns and name, tab-separated.
const VIA_KEYBOARDS: &str = include_str!("../../../definitions/via/keyboards.tsv");
/// The lighting effect lists VIA keyboards name in their own menus.
const VIA_EFFECTS: &str = include_str!("../../../definitions/via/effects.tsv");

/// Razer mice, generated by `scripts/import-razer.mjs` from OpenRazer's data: one line each,
/// product ID, name, highest DPI, polling rate command and rates, transaction ID, battery.
const RAZER_MICE: &str = include_str!("../../../definitions/razer/mice.tsv");
/// Razer keyboards and keypads whose backlight AnyGear can light: product ID, name, lighting.
const RAZER_KEYBOARDS: &str = include_str!("../../../definitions/razer/keyboards.tsv");

/// SteelSeries mice, from rivalcfg's facts: product ID, name and protocol.
const STEELSERIES_MICE: &str = include_str!("../../../definitions/steelseries/mice.tsv");

/// What the reports in `evidence/` add up to, written by `scripts/evidence.mjs`: one line per
/// definition with reports, `id`, status, verified capabilities, capabilities only read back,
/// connections that verified something, reporters, latest report and known issues. Only read
/// for display and for the status of generated definitions; nothing in it is ever sent.
const EVIDENCE: &str = include_str!("../../../definitions/evidence-status.tsv");
pub const CAPABILITIES: &[&str] = &[
    "battery",
    "dpi",
    "polling_rate",
    "onboard_memory",
    "wheel_range",
    "wheel_centering",
    "actuation",
    "rapid_trigger",
    "dead_zone",
    "key_pairs",
    "tap_hold",
    "dks",
    "lighting",
    "key_colors",
    "keyboard_options",
    "live_input",
    "key_map",
    "dpi_stages",
    "mouse_buttons",
    "rev_lights",
    "layout_options",
    "ffb_lut",
    "sidetone",
    "equalizer",
    "auto_off",
    "ffb_strength",
    "wheel_tuning",
    "ffb_curve",
    "pedal_ranges",
    "rim_lights",
    "debounce",
    "click_feel",
    "screen",
];

/// Families whose devices take settings but can't report them.
const WRITE_ONLY: &[&str] = &["steelseries-mouse", "headset"];

/// Capabilities that address single keys, so need the key matrix.
const PER_KEY: &[&str] = &[
    "actuation",
    "rapid_trigger",
    "key_pairs",
    "tap_hold",
    "dks",
    "key_colors",
    "key_map",
];

/// A plain key AnyGear lets a mod-tap, toggle or DKS key type: letters, digits, symbols,
/// function and navigation keys (USB HID 0x04 to 0xA4) and modifiers (0xE0 to 0xE7).
fn plain(code: u16) -> bool {
    keycodes::basic(code)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Nobody has tried AnyGear with this device yet: added from public facts.
    Untested,
    /// Works on at least one real device, not yet confirmed by several people.
    Experimental,
    Confirmed,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Match {
    pub vendor_id: u16,
    /// For a device plugged in directly.
    pub product_id: Option<u16>,
    /// For a device reached through a wireless receiver.
    pub wireless_id: Option<u16>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Range {
    pub min: u16,
    pub max: u16,
}

/// The key matrix of a keyboard.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Matrix {
    pub rows: u8,
    pub cols: u8,
    /// What each position types on the factory first layer, row by row; 0 where there is no
    /// key. Used to draw the keyboard and to know which positions are keys, so a key set to do
    /// nothing stays a key. Never sent to a device.
    #[serde(default)]
    pub layout: Vec<Vec<u16>>,
}

impl Matrix {
    pub fn holds(&self, k: &KeyPos) -> bool {
        k.row < self.rows
            && k.col < self.cols
            && (self.layout.is_empty()
                || self
                    .layout
                    .get(usize::from(k.row))
                    .and_then(|r| r.get(usize::from(k.col)))
                    .is_some_and(|c| *c != 0))
    }

    /// The layout row by row, or nothing when the definition gives none.
    pub fn layout_codes(&self) -> Vec<u16> {
        self.layout.iter().flatten().copied().collect()
    }
}

/// Which axes of a controller are the steering and the pedals (see `joystick`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiveInputDef {
    /// "x", "y", "z", "rx", "ry", "rz", "slider" or "dial".
    pub steering: Option<String>,
    #[serde(default)]
    pub pedals: Vec<PedalDef>,
    /// The controller keeps sending its state, and that is listened to instead of asking for it:
    /// not every controller answers when asked (MOZA wheel bases).
    #[serde(default)]
    pub streamed: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PedalDef {
    pub name: String,
    pub axis: String,
    /// The axis reads highest when the pedal is up.
    #[serde(default)]
    pub inverted: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub family: String,
    pub status: Status,
    pub capabilities: Vec<String>,
    #[serde(rename = "match")]
    pub matches: Vec<Match>,
    pub dpi: Option<Range>,
    pub wheel_range: Option<Range>,
    pub matrix: Option<Matrix>,
    /// Actuation points allowed, in micrometres.
    pub actuation: Option<Range>,
    /// Rapid trigger distances allowed, in micrometres.
    pub rapid_trigger: Option<Range>,
    /// Dead zones allowed, in micrometres.
    pub dead_zone: Option<Range>,
    /// How many key pairs the keyboard holds.
    pub key_pair_slots: Option<u8>,
    /// How long a mod-tap or toggle key must be held to count as held, in milliseconds.
    pub tap_term: Option<Range>,
    /// Lighting zones: "keys", "logo", "side".
    pub light_zones: Option<Vec<String>>,
    /// The keymap's layers, by name, in the keyboard's order.
    pub layers: Option<Vec<String>>,
    /// A mouse's buttons, by name, in the order the mouse numbers them. Only these are shown
    /// and may be changed.
    pub buttons: Option<Vec<String>>,
    /// How many rev lights a wheel has.
    pub rev_lights: Option<u8>,
    pub live_input: Option<LiveInputDef>,
    /// How a SteelSeries keyboard wants its screen's dots packed.
    pub screen: Option<crate::steelseries::Packing>,
    /// Matrix positions that belong to one key (a long space bar with several sensors), as
    /// `[row, col, other row, other col]`: a change to the key goes to the other position too.
    /// The other position has no code in the layout, so it is never shown on its own.
    pub linked_keys: Option<Vec<[u8; 4]>>,
    /// For a VIA keyboard: its lighting zones and layout choices, from VIA's data.
    #[serde(skip)]
    pub via: Option<crate::via::Spec>,
    /// For a Razer mouse: which commands it answers, from OpenRazer's data.
    #[serde(skip)]
    pub razer: Option<crate::razer::Spec>,
    /// For the "headset" family: which of `headsets.rs`'s protocols it speaks, by name.
    pub protocol: Option<String>,
    /// For a SteelSeries mouse: the protocol it speaks.
    #[serde(skip)]
    pub steelseries: Option<&'static crate::steelseries_mouse::Protocol>,
    /// What people's reports say about it (`definitions/evidence-status.tsv`).
    #[serde(skip)]
    pub evidence: Option<crate::capability::Evidence>,
}

impl Definition {
    pub fn allows_name(&self, name: &str) -> bool {
        self.capabilities.iter().any(|c| c == name)
    }

    /// Whether the device takes settings but can't report them (all but its battery): AnyGear
    /// shows what it last set, and nothing it sets can be read back.
    pub fn write_only(&self) -> bool {
        WRITE_ONLY.contains(&self.family.as_str())
    }

    /// Whether this definition lets the given state be shown.
    pub fn allows_state(&self, state: &CapabilityState) -> bool {
        self.allows_name(match state {
            CapabilityState::Battery { .. } => "battery",
            CapabilityState::Dpi { .. } => "dpi",
            CapabilityState::PollingRate { .. } => "polling_rate",
            CapabilityState::OnboardMemory { .. } => "onboard_memory",
            CapabilityState::Sidetone { .. } => "sidetone",
            CapabilityState::Equalizer { .. } => "equalizer",
            CapabilityState::AutoOff { .. } => "auto_off",
            CapabilityState::WheelRange { .. } => "wheel_range",
            CapabilityState::WheelCentering { .. } => "wheel_centering",
            CapabilityState::FfbStrength { .. } => "ffb_strength",
            CapabilityState::WheelTuning { .. } => "wheel_tuning",
            CapabilityState::FfbCurve { .. } => "ffb_curve",
            CapabilityState::PedalRanges { .. } => "pedal_ranges",
            CapabilityState::RimLights { .. } => "rim_lights",
            CapabilityState::Actuation { .. } => "actuation",
            CapabilityState::RapidTrigger { .. } => "rapid_trigger",
            CapabilityState::DeadZone { .. } => "dead_zone",
            CapabilityState::KeyPairs { .. } => "key_pairs",
            CapabilityState::TapHold { .. } => "tap_hold",
            CapabilityState::Dks { .. } => "dks",
            CapabilityState::Lighting { .. } => "lighting",
            CapabilityState::KeyColors { .. } => "key_colors",
            CapabilityState::KeyboardOptions(_) => "keyboard_options",
            CapabilityState::Debounce { .. } => "debounce",
            CapabilityState::LiveInput { .. } => "live_input",
            CapabilityState::KeyMap { .. } => "key_map",
            CapabilityState::DpiStages { .. } => "dpi_stages",
            CapabilityState::MouseButtons { .. } => "mouse_buttons",
            CapabilityState::ClickFeel { .. } => "click_feel",
            CapabilityState::RevLights { .. } => "rev_lights",
            CapabilityState::FfbLut => "ffb_lut",
            CapabilityState::Screen { .. } => "screen",
        })
    }

    /// Whether the wheel's force feedback may be measured for a LUT: it needs a range to turn
    /// over and steering to read back.
    pub fn allows_ffb(&self) -> bool {
        self.allows_name("ffb_lut")
            && self.wheel_range.is_some()
            && self
                .live_input
                .as_ref()
                .is_some_and(|l| l.steering.is_some())
    }

    /// Whether the wheel's first `count` rev lights may be lit (0 turns them off).
    pub fn allows_lights(&self, count: u8) -> bool {
        self.allows_name("rev_lights") && self.rev_lights.is_some_and(|n| count <= n)
    }

    /// Whether keys on `layer` may be set to these codes. `original` gives what a key did when
    /// AnyGear first saw the keyboard: a key may always go back to that, even to one of the
    /// keyboard's own functions AnyGear doesn't offer.
    pub fn keymap_ok(
        &self,
        layer: u8,
        keys: &[KeyCode],
        original: impl Fn(KeyPos) -> Option<u16>,
    ) -> bool {
        let layers = self.layers.as_ref().map_or(0, |l| l.len()).min(16) as u8;
        let positions: Vec<KeyPos> = keys
            .iter()
            .map(|k| KeyPos {
                row: k.row,
                col: k.col,
            })
            .collect();
        self.allows_name("key_map")
            && layer < layers
            && self.keys_ok(&positions)
            && keys.iter().zip(&positions).all(|(k, pos)| {
                keycodes::assignable(k.code, layer, layers) || original(*pos) == Some(k.code)
            })
    }

    /// Every key is on the matrix, and there is at least one.
    fn keys_ok(&self, keys: &[KeyPos]) -> bool {
        !keys.is_empty()
            && self
                .matrix
                .as_ref()
                .is_some_and(|m| keys.iter().all(|k| m.holds(k)))
    }

    fn within(range: &Option<Range>, value: u16) -> bool {
        range
            .as_ref()
            .is_some_and(|r| (r.min..=r.max).contains(&value))
    }

    fn slot_ok(&self, slot: u8) -> bool {
        self.key_pair_slots.is_some_and(|n| slot < n)
    }

    /// Whether this definition lets the given change be made.
    pub fn allows_value(&self, value: &CapabilityValue) -> bool {
        match value {
            CapabilityValue::Sidetone(percent) => self.allows_name("sidetone") && *percent <= 100,
            // The headset's own band count and range are checked by the driver.
            CapabilityValue::Equalizer(gains) => {
                self.allows_name("equalizer") && !gains.is_empty() && gains.len() <= 20
            }
            CapabilityValue::AutoOff(_) => self.allows_name("auto_off"),
            // The driver checks the levels against the mouse's own.
            CapabilityValue::ClickFeel { button, .. } => {
                self.allows_name("click_feel") && *button < 2
            }
            CapabilityValue::Dpi(dpi) => {
                self.allows_name("dpi")
                    && self
                        .dpi
                        .as_ref()
                        .is_none_or(|r| (r.min..=r.max).contains(dpi))
            }
            CapabilityValue::PollingRate(hz) => {
                self.allows_name("polling_rate")
                    && self.razer.as_ref().is_none_or(|r| r.rate_ok(*hz))
                    && self.steelseries.is_none_or(|p| p.rate_ok(*hz))
            }
            CapabilityValue::OnboardMemory(_) => self.allows_name("onboard_memory"),
            CapabilityValue::WheelRange(degrees) => {
                self.allows_name("wheel_range")
                    && self
                        .wheel_range
                        .as_ref()
                        .is_some_and(|r| (r.min..=r.max).contains(degrees))
            }
            CapabilityValue::WheelCentering(percent) => {
                self.allows_name("wheel_centering") && *percent <= 100
            }
            CapabilityValue::FfbStrength(percent) => {
                self.allows_name("ffb_strength") && *percent <= 100
            }
            CapabilityValue::WheelTuning { id, value } => {
                self.allows_name("wheel_tuning") && crate::moza::tuning_ok(id, *value)
            }
            CapabilityValue::FfbCurve(points) => {
                self.allows_name("ffb_curve")
                    && points.len() == 5
                    && points.iter().all(|p| *p <= 100)
            }
            CapabilityValue::PedalRange(p) => {
                self.allows_name("pedal_ranges")
                    && p.start < p.end
                    && p.end <= 100
                    && self
                        .live_input
                        .as_ref()
                        .is_some_and(|l| l.pedals.iter().any(|d| d.name == p.pedal))
            }
            // The driver checks the number of lights and the brightness against the wheel's own.
            CapabilityValue::RimLights(l) => {
                self.allows_name("rim_lights")
                    && l.brightness <= 100
                    && (1..=25).contains(&l.colors.len())
                    && l.shift_points.iter().all(|p| *p <= 100)
            }
            CapabilityValue::Actuation { keys, depth } => {
                self.allows_name("actuation")
                    && self.keys_ok(keys)
                    && Self::within(&self.actuation, *depth)
            }
            CapabilityValue::RapidTrigger {
                keys,
                press,
                release,
                ..
            } => {
                self.allows_name("rapid_trigger")
                    && self.keys_ok(keys)
                    && Self::within(&self.rapid_trigger, *press)
                    && Self::within(&self.rapid_trigger, *release)
            }
            CapabilityValue::DeadZone { top, bottom } => {
                self.allows_name("dead_zone")
                    && Self::within(&self.dead_zone, *top)
                    && Self::within(&self.dead_zone, *bottom)
            }
            CapabilityValue::KeyPair(p) => {
                self.allows_name("key_pairs")
                    && self.slot_ok(p.slot)
                    && p.first != p.second
                    && p.mode != PairMode::Other
                    && self.keys_ok(&[p.first, p.second])
            }
            CapabilityValue::ClearKeyPair(slot) => {
                self.allows_name("key_pairs") && self.slot_ok(*slot)
            }
            CapabilityValue::TapHold {
                key,
                kind,
                tap,
                hold,
                term,
            } => {
                let hold_ok = match kind {
                    TapHoldKind::ModTap => plain(*hold),
                    TapHoldKind::Toggle => true,
                };
                self.allows_name("tap_hold")
                    && self.keys_ok(&[*key])
                    && plain(*tap)
                    && hold_ok
                    && Self::within(&self.tap_term, *term)
            }
            CapabilityValue::Dks { key, actions } => {
                self.allows_name("dks")
                    && self.keys_ok(&[*key])
                    && (1..=4).contains(&actions.len())
                    && actions
                        .iter()
                        .all(|a| plain(a.code) && a.status != 0 && a.status < 1 << 10)
            }
            CapabilityValue::Lighting {
                zone,
                effect,
                brightness,
                ..
            } => {
                self.allows_name("lighting")
                    // Logitech mice list no zones: the driver checks the mouse's own.
                    && self
                        .light_zones
                        .as_ref()
                        .map_or(self.family == "logitech-hidpp20", |zs| zs.iter().any(|z| z == zone))
                    && *brightness <= 100
                    && self.via.as_ref().is_none_or(|v| v.effect_ok(zone, *effect))
                    && self
                        .razer
                        .as_ref()
                        .is_none_or(|r| r.lighting.as_ref().is_some_and(|l| l.effect_ok(*effect)))
            }
            CapabilityValue::LayoutOptions(value) => {
                self.allows_name("layout_options")
                    && self.via.as_ref().is_some_and(|v| v.options_ok(*value))
            }
            CapabilityValue::KeyColors(keys) => {
                let positions: Vec<KeyPos> = keys
                    .iter()
                    .map(|k| KeyPos {
                        row: k.row,
                        col: k.col,
                    })
                    .collect();
                self.allows_name("key_colors") && self.keys_ok(&positions)
            }
            CapabilityValue::KeyboardOptions(o) => {
                self.allows_name("keyboard_options")
                    && o.anti_ghosting <= 2
                    && [0, 1, 3, 5, 10, 30].contains(&o.sleep)
            }
            CapabilityValue::Debounce(_) => self.allows_name("debounce"),
            CapabilityValue::PlainKey { key, code } => {
                (self.allows_name("tap_hold") || self.allows_name("dks"))
                    && self.keys_ok(&[*key])
                    && plain(*code)
            }
            CapabilityValue::KeyMap { layer, keys } => self.keymap_ok(*layer, keys, |_| None),
            CapabilityValue::DpiStages {
                stages,
                default,
                shift,
            } => {
                let n = stages.len();
                self.allows_name("dpi_stages")
                    && (1..=5).contains(&n)
                    && usize::from(*default) < n
                    && usize::from(*shift) < n
                    && stages.iter().all(|s| Self::within(&self.dpi, *s))
                    && self
                        .steelseries
                        .is_none_or(|p| p.steps_ok(stages, *default))
            }
            CapabilityValue::MouseButton { button, action } => {
                self.allows_name("mouse_buttons")
                    && usize::from(*button) < self.buttons.as_ref().map_or(0, |b| b.len())
                    && crate::logitech_onboard::action_allowed(*action)
            }
        }
    }
}

fn parse(name: &str, text: &str) -> Result<Definition, String> {
    let def: Definition = toml::from_str(text).map_err(|e| format!("{name}: {e}"))?;
    if !FAMILIES.contains(&def.family.as_str()) {
        return Err(format!("{name}: unknown family {}", def.family));
    }
    let headset = def
        .protocol
        .as_deref()
        .map(crate::headsets::Protocol::named);
    if (def.family == "headset") != headset.is_some_and(|p| p.is_some()) {
        return Err(format!(
            "{name}: a headset needs a protocol headsets.rs knows, and nothing else takes one"
        ));
    }
    if let Some(bad) = def
        .capabilities
        .iter()
        .find(|c| !CAPABILITIES.contains(&c.as_str()))
    {
        return Err(format!("{name}: unknown capability {bad}"));
    }
    if def.matrix.is_none()
        && def
            .capabilities
            .iter()
            .any(|c| PER_KEY.contains(&c.as_str()))
    {
        return Err(format!("{name}: per-key capabilities need a [matrix]"));
    }
    if let Some(m) = &def.matrix {
        if !m.layout.is_empty()
            && (m.layout.len() != usize::from(m.rows)
                || m.layout.iter().any(|r| r.len() != usize::from(m.cols)))
        {
            return Err(format!(
                "{name}: the layout must have one code per matrix position"
            ));
        }
    }
    if let (Some(links), Some(m)) = (&def.linked_keys, &def.matrix) {
        let key = |row, col| KeyPos { row, col };
        if links
            .iter()
            .any(|[r, c, tr, tc]| !m.holds(&key(*r, *c)) || *tr >= m.rows || *tc >= m.cols)
        {
            return Err(format!(
                "{name}: linked_keys must start at a key and stay on the matrix"
            ));
        }
    }
    if def.capabilities.iter().any(|c| c == "key_map")
        && !def
            .layers
            .as_ref()
            .is_some_and(|l| (1..=16).contains(&l.len()))
    {
        return Err(format!("{name}: key_map needs 1 to 16 named layers"));
    }
    if def.capabilities.iter().any(|c| c == "mouse_buttons")
        && !def
            .buttons
            .as_ref()
            .is_some_and(|b| (1..=16).contains(&b.len()))
    {
        return Err(format!("{name}: mouse_buttons needs 1 to 16 named buttons"));
    }
    if def.capabilities.iter().any(|c| c == "rev_lights")
        && !def.rev_lights.is_some_and(|n| (1..=8).contains(&n))
    {
        return Err(format!("{name}: rev_lights needs a count from 1 to 8"));
    }
    if def.allows_name("screen") != (def.family == "steelseries" && def.screen.is_some()) {
        return Err(format!(
            "{name}: screen needs the steelseries family and how its dots are packed"
        ));
    }
    if def.capabilities.iter().any(|c| c == "ffb_lut")
        && (def.family != "logitech-wheel"
            || def.wheel_range.is_none()
            || !def
                .live_input
                .as_ref()
                .is_some_and(|l| l.steering.is_some()))
    {
        return Err(format!(
            "{name}: ffb_lut needs the logitech-wheel family, a [wheel_range] and live_input steering"
        ));
    }
    if def.capabilities.iter().any(|c| c == "dpi_stages") && def.dpi.is_none() {
        return Err(format!("{name}: dpi_stages needs a [dpi] range"));
    }
    if def.capabilities.iter().any(|c| c == "live_input") {
        let Some(live) = &def.live_input else {
            return Err(format!("{name}: live_input needs a [live_input] section"));
        };
        let axes = live
            .steering
            .iter()
            .chain(live.pedals.iter().map(|p| &p.axis));
        if let Some(bad) = axes
            .into_iter()
            .find(|a| crate::joystick::axis_usage(a).is_none())
        {
            return Err(format!("{name}: unknown axis {bad}"));
        }
    }
    if def.capabilities.iter().any(|c| c == "key_pairs") && def.key_pair_slots.is_none() {
        return Err(format!("{name}: key_pairs needs key_pair_slots"));
    }
    if def.matches.is_empty()
        || def
            .matches
            .iter()
            .any(|m| m.product_id.is_none() == m.wireless_id.is_none())
    {
        return Err(format!(
            "{name}: each match needs exactly one of product_id or wireless_id"
        ));
    }
    Ok(def)
}

/// All bundled definitions, read once. An invalid file is skipped (and fails the test suite).
pub fn all() -> Vec<Definition> {
    loaded().to_vec()
}

fn loaded() -> &'static [Definition] {
    static ALL: std::sync::OnceLock<Vec<Definition>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        BUNDLED
            .iter()
            .filter_map(|(name, text)| match parse(name, text) {
                Ok(def) => Some(def),
                Err(e) => {
                    eprintln!("anygear: skipping definition {e}");
                    None
                }
            })
            .chain(VIA_KEYBOARDS.lines().filter_map(|line| {
                let def = via_keyboard(line);
                if def.is_none() && !line.starts_with('#') && !line.trim().is_empty() {
                    eprintln!("anygear: skipping VIA keyboard line {line:?}");
                }
                def
            }))
            .chain(RAZER_MICE.lines().filter_map(|line| {
                let def = razer_mouse(line);
                if def.is_none() && !line.starts_with('#') && !line.trim().is_empty() {
                    eprintln!("anygear: skipping Razer mouse line {line:?}");
                }
                def
            }))
            .chain(RAZER_KEYBOARDS.lines().filter_map(|line| {
                let def = razer_keyboard(line);
                if def.is_none() && !line.starts_with('#') && !line.trim().is_empty() {
                    eprintln!("anygear: skipping Razer keyboard line {line:?}");
                }
                def
            }))
            .chain(STEELSERIES_MICE.lines().filter_map(|line| {
                let def = steelseries_mouse(line);
                if def.is_none() && !line.starts_with('#') && !line.trim().is_empty() {
                    eprintln!("anygear: skipping SteelSeries mouse line {line:?}");
                }
                def
            }))
            .map(|mut def| {
                if let Some((status, evidence)) = evidence_for(&def.id) {
                    // TOML files carry the same status (CI checks); generated ones take it from here.
                    def.status = status;
                    def.evidence = Some(evidence);
                }
                def
            })
            .collect()
    })
}

/// A definition's line in `definitions/evidence-status.tsv`, if it has one.
fn evidence_for(id: &str) -> Option<(Status, crate::capability::Evidence)> {
    EVIDENCE
        .lines()
        .find_map(|line| parse_evidence(line).filter(|(i, ..)| i == id))
        .map(|(_, status, evidence)| (status, evidence))
}

/// One line of `definitions/evidence-status.tsv`.
fn parse_evidence(line: &str) -> Option<(String, Status, crate::capability::Evidence)> {
    if line.starts_with('#') || line.trim().is_empty() {
        return None;
    }
    let f: Vec<&str> = line.split('\t').collect();
    let list = |i: usize| -> Vec<String> {
        f.get(i)
            .map(|s| {
                s.split(',')
                    .filter(|c| !c.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let status = match *f.get(1)? {
        "untested" => Status::Untested,
        "experimental" => Status::Experimental,
        "confirmed" => Status::Confirmed,
        _ => return None,
    };
    Some((
        f[0].to_string(),
        status,
        crate::capability::Evidence {
            verified: list(2),
            read_back: list(3),
            verified_matches: list(4),
            reporters: f.get(5).and_then(|n| n.parse().ok()).unwrap_or(0),
            known_issues: list(7),
        },
    ))
}

/// A VIA keyboard from its line in `definitions/via/keyboards.tsv`: its keymap may be changed on
/// every layer the keyboard reports, any key position in its matrix. Never tried by AnyGear.
fn via_keyboard(line: &str) -> Option<Definition> {
    let mut fields = line.split('\t');
    let (vendor, product) = fields.next()?.split_once('-')?;
    let vendor_id = u16::from_str_radix(vendor, 16).ok()?;
    let product_id = u16::from_str_radix(product, 16).ok()?;
    let rows: u8 = fields.next()?.parse().ok()?;
    let cols: u8 = fields.next()?.parse().ok()?;
    let name = fields.next()?.trim();
    if name.is_empty() || !(1..=32).contains(&rows) || !(1..=32).contains(&cols) {
        return None;
    }
    static LISTS: std::sync::OnceLock<Vec<Vec<(u8, String)>>> = std::sync::OnceLock::new();
    let lists = LISTS.get_or_init(|| crate::via::effect_lists(VIA_EFFECTS));
    let zones = crate::via::parse_zones(fields.next().unwrap_or(""), lists)?;
    let options = fields
        .next()
        .unwrap_or("")
        .split(',')
        .filter(|o| !o.is_empty())
        .map(|o| o.trim().parse::<u8>().ok().filter(|n| *n >= 2))
        .collect::<Option<Vec<u8>>>()?;
    let mut capabilities = vec!["key_map".to_string()];
    if !zones.is_empty() {
        capabilities.push("lighting".into());
    }
    if !options.is_empty() {
        capabilities.push("layout_options".into());
    }
    let light_zones = (!zones.is_empty()).then(|| zones.iter().map(|z| z.zone.clone()).collect());
    Some(Definition {
        id: format!("via-{vendor}-{product}"),
        name: name.to_string(),
        kind: "keyboard".into(),
        family: "via".into(),
        status: Status::Untested,
        capabilities,
        matches: vec![Match {
            vendor_id,
            product_id: Some(product_id),
            wireless_id: None,
        }],
        dpi: None,
        wheel_range: None,
        matrix: Some(Matrix {
            rows,
            cols,
            layout: Vec::new(),
        }),
        actuation: None,
        rapid_trigger: None,
        dead_zone: None,
        key_pair_slots: None,
        tap_term: None,
        light_zones,
        // As many as VIA can address; the service checks the keyboard's own count.
        layers: Some(
            (0..crate::via::MAX_LAYERS)
                .map(crate::via::layer_name)
                .collect(),
        ),
        buttons: None,
        rev_lights: None,
        screen: None,
        live_input: None,
        linked_keys: None,
        via: Some(crate::via::Spec { zones, options }),
        razer: None,
        protocol: None,
        steelseries: None,
        evidence: None,
    })
}

/// A Razer keyboard from its line in `definitions/razer/keyboards.tsv`: its backlight only.
fn razer_keyboard(line: &str) -> Option<Definition> {
    let (product_id, name, spec) = crate::razer::parse_keyboard_line(line)?;
    Some(razer_definition(product_id, name, spec, "keyboard"))
}

/// A Razer mouse from its line in `definitions/razer/mice.tsv`: its DPI, polling rate, battery
/// and lighting, as far as OpenRazer's data says it has them. Never tried by AnyGear.
fn razer_mouse(line: &str) -> Option<Definition> {
    let (product_id, name, spec) = crate::razer::parse_line(line)?;
    Some(razer_definition(product_id, name, spec, "mouse"))
}

/// A SteelSeries mouse from its line in `definitions/steelseries/mice.tsv`: its DPI steps,
/// polling rate and battery. Never tried by AnyGear.
fn steelseries_mouse(line: &str) -> Option<Definition> {
    let (product_id, name, protocol) = crate::steelseries_mouse::parse_line(line)?;
    let mut capabilities = vec!["dpi_stages".to_string(), "polling_rate".into()];
    if protocol.has_battery() {
        capabilities.push("battery".into());
    }
    let (min, max) = protocol.dpi_range();
    Some(Definition {
        id: format!("steelseries-{product_id:04x}"),
        name,
        kind: "mouse".into(),
        family: "steelseries-mouse".into(),
        status: Status::Untested,
        capabilities,
        matches: vec![Match {
            vendor_id: crate::steelseries_mouse::VENDOR_ID,
            product_id: Some(product_id),
            wireless_id: None,
        }],
        dpi: Some(Range { min, max }),
        wheel_range: None,
        matrix: None,
        actuation: None,
        rapid_trigger: None,
        dead_zone: None,
        key_pair_slots: None,
        tap_term: None,
        light_zones: None,
        layers: None,
        buttons: None,
        rev_lights: None,
        live_input: None,
        linked_keys: None,
        via: None,
        razer: None,
        screen: None,
        protocol: None,
        steelseries: Some(protocol),
        evidence: None,
    })
}

fn razer_definition(
    product_id: u16,
    name: String,
    spec: crate::razer::Spec,
    kind: &str,
) -> Definition {
    let mut capabilities = Vec::new();
    if spec.battery {
        capabilities.push("battery".to_string());
    }
    if spec.dpi_max.is_some() {
        capabilities.push("dpi".into());
    }
    if spec.polling.is_some() {
        capabilities.push("polling_rate".into());
    }
    if spec.stages.is_some() {
        capabilities.push("dpi_stages".into());
    }
    if spec.lighting.is_some() {
        capabilities.push("lighting".into());
    }
    let light_zones = spec.lighting.as_ref().map(|l| l.zones.clone());
    Definition {
        id: format!("razer-{product_id:04x}"),
        name,
        kind: kind.into(),
        family: "razer".into(),
        status: Status::Untested,
        capabilities,
        matches: vec![Match {
            vendor_id: crate::razer::VENDOR_ID,
            product_id: Some(product_id),
            wireless_id: None,
        }],
        dpi: spec.dpi_max.map(|max| Range {
            min: crate::razer::DPI_MIN,
            max,
        }),
        wheel_range: None,
        matrix: None,
        actuation: None,
        rapid_trigger: None,
        dead_zone: None,
        key_pair_slots: None,
        tap_term: None,
        light_zones,
        layers: None,
        buttons: None,
        rev_lights: None,
        screen: None,
        live_input: None,
        linked_keys: None,
        via: None,
        razer: Some(spec),
        protocol: None,
        steelseries: None,
        evidence: None,
    }
}

/// The bundled definition with this id.
pub fn by_id(id: &str) -> Option<Definition> {
    loaded().iter().find(|d| d.id == id).cloned()
}

pub fn for_wired(vendor_id: u16, product_id: u16) -> Option<Definition> {
    loaded()
        .iter()
        .find(|d| {
            d.matches
                .iter()
                .any(|m| m.vendor_id == vendor_id && m.product_id == Some(product_id))
        })
        .cloned()
}

pub fn for_wireless(vendor_id: u16, wireless_id: u16) -> Option<Definition> {
    loaded()
        .iter()
        .find(|d| {
            d.matches
                .iter()
                .any(|m| m.vendor_id == vendor_id && m.wireless_id == Some(wireless_id))
        })
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rs7() -> Definition {
        for_wired(0x373b, 0x1220).expect("bundled RS7 Air")
    }

    fn keys(code: u16) -> Vec<KeyCode> {
        vec![KeyCode {
            row: 0,
            col: 1,
            code,
        }]
    }

    #[test]
    fn the_keymap_gate_follows_layers_gaps_and_codes() {
        let def = rs7();
        assert!(def.allows_value(&CapabilityValue::KeyMap {
            layer: 0,
            keys: keys(0x04)
        }));
        assert!(def.allows_value(&CapabilityValue::KeyMap {
            layer: 3,
            keys: keys(0x01)
        }));
        // A fifth layer, the bootloader, a gap in the matrix.
        assert!(!def.allows_value(&CapabilityValue::KeyMap {
            layer: 4,
            keys: keys(0x04)
        }));
        assert!(!def.allows_value(&CapabilityValue::KeyMap {
            layer: 0,
            keys: keys(0x7c00)
        }));
        assert!(!def.allows_value(&CapabilityValue::KeyMap {
            layer: 0,
            keys: vec![KeyCode {
                row: 5,
                col: 3,
                code: 0x04
            }],
        }));
        assert!(!def.allows_value(&CapabilityValue::KeyMap {
            layer: 0,
            keys: vec![]
        }));
        // One of the keyboard's own functions only goes back where it was.
        let original = |k: KeyPos| (k.row == 0 && k.col == 1).then_some(0x7e40);
        assert!(def.keymap_ok(1, &keys(0x7e40), original));
        assert!(!def.keymap_ok(1, &keys(0x7e41), original));
        assert!(!def.keymap_ok(
            1,
            &[KeyCode {
                row: 0,
                col: 2,
                code: 0x7e40
            }],
            original
        ));
    }

    #[test]
    fn status_and_evidence_follow_the_evidence_library() {
        let lines: Vec<_> = EVIDENCE.lines().filter_map(parse_evidence).collect();
        assert!(!lines.is_empty());
        let all = all();
        for (id, status, evidence) in &lines {
            let def = all
                .iter()
                .find(|d| &d.id == id)
                .unwrap_or_else(|| panic!("{id} is in evidence-status.tsv but not a definition"));
            assert_eq!(&def.status, status, "{id}");
            assert_eq!(def.evidence.as_ref(), Some(evidence), "{id}");
            for cap in evidence.verified.iter().chain(&evidence.known_issues) {
                assert!(def.capabilities.contains(cap), "{id} doesn't list {cap}");
            }
        }
        // A TOML file's own status must match (scripts/evidence.mjs --check says the same).
        for (name, text) in BUNDLED {
            let def = parse(name, text).unwrap();
            let derived = lines
                .iter()
                .find(|(id, ..)| *id == def.id)
                .map_or(Status::Untested, |(_, s, _)| s.clone());
            assert_eq!(
                def.status, derived,
                "{name}: run node scripts/evidence.mjs --write"
            );
        }
        // Everything without a line stays untested, including the generated definitions.
        for def in all
            .iter()
            .filter(|d| !lines.iter().any(|(id, ..)| *id == d.id))
        {
            assert_eq!(def.status, Status::Untested, "{}", def.id);
            assert!(def.evidence.is_none());
        }
        let superlight = all
            .iter()
            .find(|d| d.id == "logitech-g-pro-x-superlight")
            .unwrap();
        let evidence = superlight.evidence.as_ref().unwrap();
        assert!(evidence.verified.iter().any(|c| c == "dpi"));
        assert_eq!(evidence.verified_matches, ["wireless:4093"]);
    }

    #[test]
    fn a_generated_definition_takes_its_status_from_a_line() {
        let (id, status, evidence) = parse_evidence(
            "razer-0078\tconfirmed\tdpi,battery\tpolling_rate\tusb:0078\t3\t2027-01-02\t",
        )
        .unwrap();
        assert_eq!(id, "razer-0078");
        assert_eq!(status, Status::Confirmed);
        assert_eq!(evidence.verified, ["dpi", "battery"]);
        assert_eq!(evidence.read_back, ["polling_rate"]);
        assert_eq!(evidence.reporters, 3);
        assert!(evidence.known_issues.is_empty());
        assert!(parse_evidence("# a comment").is_none());
        assert!(parse_evidence("x\tsuper\t\t\t\t1\t\t").is_none());
    }

    #[test]
    fn every_definition_file_is_bundled_and_valid() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../definitions");
        let mut on_disk: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".toml"))
            .collect();
        on_disk.sort();
        let mut bundled: Vec<String> = BUNDLED.iter().map(|(n, _)| n.to_string()).collect();
        bundled.sort();
        assert_eq!(on_disk, bundled, "add new definition files to BUNDLED");
        for (name, text) in BUNDLED {
            let def = parse(name, text).unwrap();
            assert_eq!(
                format!("{}.toml", def.id),
                *name,
                "file name must be the id"
            );
        }
    }

    #[test]
    fn via_keyboards_change_only_their_keymap() {
        let def = for_wired(0x0007, 0x0007).expect("gg86 is a VIA keyboard");
        assert_eq!(def.family, "via");
        assert_eq!(def.status, Status::Untested);
        let key = |row, col, code| KeyCode { row, col, code };
        assert!(def.allows_value(&CapabilityValue::KeyMap {
            layer: 1,
            keys: vec![key(5, 16, 0x04)],
        }));
        // Off the matrix, beyond the layers VIA can address, or the bootloader key.
        assert!(!def.allows_value(&CapabilityValue::KeyMap {
            layer: 0,
            keys: vec![key(6, 0, 0x04)],
        }));
        assert!(!def.allows_value(&CapabilityValue::KeyMap {
            layer: 16,
            keys: vec![key(0, 0, 0x04)],
        }));
        assert!(!def.allows_value(&CapabilityValue::KeyMap {
            layer: 0,
            keys: vec![key(0, 0, 0x7c00)],
        }));
        assert!(!def.allows_value(&CapabilityValue::Lighting {
            zone: "keys".into(),
            effect: 1,
            brightness: 50,
            speed: 0,
            color: [0, 0, 0],
            colorful: false,
        }));
    }

    #[test]
    fn via_keyboards_bring_their_lighting_and_layout_choices() {
        // Jels60: underglow, four on/off layout options and one with five choices.
        let def = for_wired(0x006a, 0x0060).expect("Jels60 is a VIA keyboard");
        assert_eq!(def.light_zones, Some(vec!["underglow".to_string()]));
        let light = |zone: &str, effect: u8| CapabilityValue::Lighting {
            zone: zone.into(),
            effect,
            brightness: 80,
            speed: 128,
            color: [255, 0, 0],
            colorful: false,
        };
        assert!(def.allows_value(&light("underglow", 1)));
        assert!(!def.allows_value(&light("underglow", 43)));
        assert!(!def.allows_value(&light("keys", 1)));
        // The last option takes the lowest three bits: 4 is its last choice, 5 doesn't exist.
        // Four on/off options above it, all on.
        assert!(def.allows_value(&CapabilityValue::LayoutOptions((0b1111 << 3) | 4)));
        assert!(!def.allows_value(&CapabilityValue::LayoutOptions(5)));
        assert!(!def.allows_value(&CapabilityValue::LayoutOptions(1 << 7)));
        // Every bundled VIA line parses.
        let lines = VIA_KEYBOARDS
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty());
        for line in lines {
            assert!(via_keyboard(line).is_some(), "{line}");
        }
    }

    #[test]
    fn no_two_definitions_claim_the_same_device() {
        let mut seen = std::collections::HashMap::new();
        for def in all() {
            for m in &def.matches {
                let key = (m.vendor_id, m.product_id, m.wireless_id);
                if let Some(other) = seen.insert(key, def.id.clone()) {
                    panic!("{} and {} both match {key:04x?}", other, def.id);
                }
            }
        }
        let lines = |text: &str| {
            text.lines()
                .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
                .count()
        };
        let (via, razer) = (lines(VIA_KEYBOARDS), lines(RAZER_MICE));
        let razer_keyboards = lines(RAZER_KEYBOARDS);
        let steelseries = lines(STEELSERIES_MICE);
        assert!(steelseries > 70, "SteelSeries mice are bundled");
        assert!(via > 1000, "VIA keyboards are bundled");
        assert!(razer > 100, "Razer mice are bundled");
        assert!(razer_keyboards > 40, "Razer keyboards are bundled");
        assert_eq!(
            all().len(),
            BUNDLED.len() + via + razer + razer_keyboards + steelseries,
            "every definition is valid"
        );
    }

    #[test]
    fn razer_mice_change_only_dpi_and_the_rates_they_take() {
        let def = for_wired(0x1532, 0x007c).expect("DeathAdder V2 Pro is listed");
        assert_eq!((def.family.as_str(), def.kind.as_str()), ("razer", "mouse"));
        assert_eq!(def.status, Status::Untested);
        assert!(def.allows_value(&CapabilityValue::Dpi(20000)));
        assert!(!def.allows_value(&CapabilityValue::Dpi(20050)));
        assert!(!def.allows_value(&CapabilityValue::Dpi(50)));
        assert!(def.allows_value(&CapabilityValue::PollingRate(1000)));
        assert!(!def.allows_value(&CapabilityValue::PollingRate(2000)));
        assert!(!def.allows_value(&CapabilityValue::OnboardMemory(true)));
        // A newer one takes up to 8000 Hz.
        let v3 = for_wired(0x1532, 0x00c1).expect("Viper V3 Pro is listed");
        assert!(v3.allows_value(&CapabilityValue::PollingRate(8000)));
    }

    #[test]
    fn corsair_devices_match_by_cable_and_receiver() {
        let light = |zone: &str| CapabilityValue::Lighting {
            zone: zone.into(),
            effect: 0,
            brightness: 50,
            speed: 0,
            color: [0, 0, 0],
            colorful: false,
        };
        let mouse = for_wired(0x1b1c, 0x1b4c).unwrap();
        assert_eq!(for_wireless(0x1b1c, 0x1b4c).unwrap().id, mouse.id);
        assert!(mouse.allows_value(&light("combined")));
        assert!(mouse.allows_value(&CapabilityValue::PollingRate(1000)));
        for id in [0x2b0d, 0x2b0e, 0x2b0f] {
            let keyboard = for_wired(0x1b1c, id).unwrap();
            assert_eq!(keyboard.kind, "keyboard");
            assert!(keyboard.allows_value(&light("backlight")));
            assert!(!keyboard.allows_value(&light("combined")));
        }
        // A receiver isn't a device of its own.
        for receiver in crate::corsair::RECEIVERS {
            assert!(for_wired(0x1b1c, receiver).is_none());
        }
    }

    #[test]
    fn superlight_matches_its_wireless_id() {
        let def = for_wireless(0x046d, 0x4093).unwrap();
        assert_eq!(def.name, "Logitech G Pro X Superlight");
        assert!(for_wireless(0x046d, 0x1234).is_none());
        assert!(for_wired(0x046d, 0x4093).is_none());
    }

    #[test]
    fn limits_are_enforced() {
        let def = for_wireless(0x046d, 0x4093).unwrap();
        assert!(def.allows_value(&CapabilityValue::Dpi(800)));
        assert!(!def.allows_value(&CapabilityValue::Dpi(30000)));
        assert!(!def.allows_value(&CapabilityValue::Dpi(50)));
    }

    #[test]
    fn the_superlight_gate_checks_steps_and_buttons() {
        use crate::capability::{ButtonAction, DpiAction};
        let def = for_wireless(0x046d, 0x4093).unwrap();
        assert_eq!(def.buttons.as_ref().map(|b| b.len()), Some(5));
        let stages = |stages: Vec<u16>, default: u8, shift: u8| CapabilityValue::DpiStages {
            stages,
            default,
            shift,
        };
        assert!(def.allows_value(&stages(vec![400, 800, 1600], 1, 0)));
        assert!(def.allows_value(&stages(vec![25600], 0, 0)));
        assert!(!def.allows_value(&stages(vec![], 0, 0)));
        assert!(!def.allows_value(&stages(vec![400; 6], 0, 0)));
        assert!(!def.allows_value(&stages(vec![400, 800], 2, 0)));
        assert!(!def.allows_value(&stages(vec![400, 800], 0, 2)));
        assert!(!def.allows_value(&stages(vec![400, 30000], 0, 0)));
        let button =
            |button: u8, action: ButtonAction| CapabilityValue::MouseButton { button, action };
        assert!(def.allows_value(&button(
            4,
            ButtonAction::Dpi {
                action: DpiAction::Shift
            }
        )));
        assert!(def.allows_value(&button(
            3,
            ButtonAction::Key {
                modifiers: 1,
                key: 0x06
            }
        )));
        assert!(def.allows_value(&button(3, ButtonAction::Media { usage: 0xe9 })));
        assert!(
            !def.allows_value(&button(5, ButtonAction::Off)),
            "only five buttons"
        );
        assert!(!def.allows_value(&button(0, ButtonAction::Other)));
        assert!(!def.allows_value(&button(0, ButtonAction::Mouse { button: 8 })));
        assert!(!def.allows_value(&button(0, ButtonAction::Media { usage: 0x30 })));
        // Other devices never take them.
        let g29 = for_wired(0x046d, 0xc24f).unwrap();
        assert!(!g29.allows_value(&button(0, ButtonAction::Off)));
        assert!(!g29.allows_value(&stages(vec![800], 0, 0)));
    }

    #[test]
    fn g29_matches_and_limits_range() {
        let def = for_wired(0x046d, 0xc24f).unwrap();
        assert_eq!(def.family, "logitech-wheel");
        assert!(def.allows_value(&CapabilityValue::WheelRange(900)));
        assert!(def.allows_value(&CapabilityValue::WheelRange(40)));
        assert!(!def.allows_value(&CapabilityValue::WheelRange(1080)));
        assert!(!def.allows_value(&CapabilityValue::WheelRange(30)));
        assert!(def.allows_value(&CapabilityValue::WheelCentering(0)));
        assert!(!def.allows_value(&CapabilityValue::WheelCentering(101)));
        assert!(!def.allows_value(&CapabilityValue::Dpi(800)));
        assert_eq!(def.rev_lights, Some(5));
        assert!(def.allows_lights(0) && def.allows_lights(5));
        assert!(!def.allows_lights(6), "it has five");
        assert!(def.allows_ffb(), "the G29's force feedback can be measured");
        let mouse = for_wireless(0x046d, 0x4093).unwrap();
        assert!(!mouse.allows_lights(0), "no rev lights");
    }

    #[test]
    fn moza_bases_match_both_versions_and_limit_range_and_strength() {
        for (id, products) in [
            ("moza-r3", [0x0005, 0x0015]),
            ("moza-r5", [0x0004, 0x0014]),
            ("moza-r9", [0x0002, 0x0012]),
            ("moza-r12", [0x0006, 0x0016]),
            ("moza-r16-r21", [0x0000, 0x0010]),
        ] {
            for product in products {
                let def = for_wired(0x346e, product)
                    .unwrap_or_else(|| panic!("no definition for 346e:{product:04x}"));
                assert_eq!((def.id.as_str(), def.family.as_str()), (id, "moza"));
                assert!(def.allows_value(&CapabilityValue::WheelRange(90)));
                assert!(def.allows_value(&CapabilityValue::WheelRange(2700)));
                assert!(!def.allows_value(&CapabilityValue::WheelRange(80)));
                assert!(!def.allows_value(&CapabilityValue::WheelRange(2710)));
                assert!(def.allows_value(&CapabilityValue::FfbStrength(100)));
                assert!(!def.allows_value(&CapabilityValue::FfbStrength(101)));
                assert!(!def.allows_ffb(), "the LUT is measured on the G29 only");
            }
        }
    }

    /// The first real R5 had a still wheel and no pedals because its definition lacked these.
    #[test]
    fn every_moza_base_is_listened_to_and_has_its_pedals() {
        let bases: Vec<_> = all().into_iter().filter(|d| d.family == "moza").collect();
        assert_eq!(bases.len(), 5);
        for def in bases {
            let live = def.live_input.as_ref().expect(&def.id);
            assert_eq!(live.steering.as_deref(), Some("x"), "{}", def.id);
            assert!(live.streamed, "{} must be listened to, not asked", def.id);
            for capability in ["wheel_tuning", "ffb_curve", "pedal_ranges", "rim_lights"] {
                assert!(
                    def.capabilities.iter().any(|c| c == capability),
                    "{} lacks {capability}",
                    def.id
                );
            }
            let pedals: Vec<_> = live
                .pedals
                .iter()
                .map(|p| (p.name.as_str(), p.axis.as_str(), p.inverted))
                .collect();
            assert_eq!(
                pedals,
                [
                    ("Clutch", "slider", false),
                    ("Brake", "rz", false),
                    ("Gas", "z", false)
                ],
                "{}",
                def.id
            );
        }
    }

    #[test]
    fn rs7_air_limits_keys_and_depths() {
        let def = for_wired(0x373b, 0x1220).unwrap();
        assert_eq!(def.family, "atk-he");
        let w = KeyPos { row: 2, col: 2 };
        let off_matrix = KeyPos { row: 6, col: 0 };
        let depth = |keys: Vec<KeyPos>, depth| CapabilityValue::Actuation { keys, depth };
        assert!(def.allows_value(&depth(vec![w], 50)));
        assert!(def.allows_value(&depth(vec![w], 3300)));
        assert!(
            !def.allows_value(&depth(vec![w], 49)),
            "below the switch's range"
        );
        assert!(!def.allows_value(&depth(vec![w], 3301)));
        assert!(!def.allows_value(&depth(vec![off_matrix], 500)));
        assert!(!def.allows_value(&depth(vec![], 500)));
        let rapid = |press, release| CapabilityValue::RapidTrigger {
            keys: vec![w],
            enabled: true,
            press,
            release,
        };
        assert!(def.allows_value(&rapid(1, 1)));
        assert!(!def.allows_value(&rapid(0, 1)));
        let pair = |slot, second, mode| {
            CapabilityValue::KeyPair(crate::capability::KeyPair {
                slot,
                first: w,
                second,
                mode,
            })
        };
        let s = KeyPos { row: 3, col: 2 };
        assert!(def.allows_value(&pair(0, s, PairMode::LastPressed)));
        assert!(
            !def.allows_value(&pair(20, s, PairMode::LastPressed)),
            "slot 20 doesn't exist"
        );
        assert!(
            !def.allows_value(&pair(0, w, PairMode::LastPressed)),
            "a key can't pair with itself"
        );
        assert!(!def.allows_value(&pair(0, s, PairMode::Other)));
        assert!(def.allows_value(&CapabilityValue::DeadZone {
            top: 0,
            bottom: 300
        }));
        assert!(!def.allows_value(&CapabilityValue::DeadZone {
            top: 0,
            bottom: 1001
        }));
        assert!(!def.allows_value(&CapabilityValue::Dpi(800)));

        let insert = KeyPos { row: 0, col: 13 };
        let mt = |tap, hold, term| CapabilityValue::TapHold {
            key: insert,
            kind: TapHoldKind::ModTap,
            tap,
            hold,
            term,
        };
        assert!(def.allows_value(&mt(0x49, 0xe1, 200)));
        assert!(
            !def.allows_value(&mt(0x49, 0, 200)),
            "mod-tap needs a hold key"
        );
        assert!(!def.allows_value(&mt(0x5700, 0xe1, 200)), "only plain keys");
        assert!(!def.allows_value(&mt(0x49, 0xe1, 20)), "term too short");
        let toggle = CapabilityValue::TapHold {
            key: insert,
            kind: TapHoldKind::Toggle,
            tap: 0x49,
            hold: 0,
            term: 200,
        };
        assert!(def.allows_value(&toggle));
        let dks = |actions: Vec<crate::capability::DksAction>| CapabilityValue::Dks {
            key: insert,
            actions,
        };
        let a = |code, status| crate::capability::DksAction { code, status };
        assert!(def.allows_value(&dks(vec![a(0x49, 0xff)])));
        assert!(!def.allows_value(&dks(vec![])), "at least one action");
        assert!(
            !def.allows_value(&dks(vec![a(0x49, 0xff); 5])),
            "at most four"
        );
        assert!(!def.allows_value(&dks(vec![a(0x49, 0x400)])), "ten bits");
        assert!(
            !def.allows_value(&dks(vec![a(0x49, 0)])),
            "an action must fire somewhere"
        );
        assert!(def.allows_value(&CapabilityValue::PlainKey {
            key: insert,
            code: 0x49
        }));
        assert!(!def.allows_value(&CapabilityValue::PlainKey {
            key: insert,
            code: 0x5221
        }));
    }

    #[test]
    fn rejects_bad_files() {
        let base = "id='x'\nname='X'\nkind='mouse'\nfamily='logitech-hidpp20'\nstatus='experimental'\ncapabilities=['dpi']\n";
        assert!(parse(
            "x",
            &format!("{base}[[match]]\nvendor_id=1\nproduct_id=2\n")
        )
        .is_ok());
        assert!(parse("x", base).is_err(), "no match");
        assert!(
            parse("x", &format!("{base}[[match]]\nvendor_id=1\n")).is_err(),
            "neither id"
        );
        assert!(
            parse(
                "x",
                &format!("{base}raw_bytes=[1,2]\n[[match]]\nvendor_id=1\nproduct_id=2\n")
            )
            .is_err(),
            "raw bytes are not a field"
        );
        let lights = base.replace("['dpi']", "['rev_lights']");
        let m = "[[match]]\nvendor_id=1\nproduct_id=2\n";
        assert!(parse("x", &format!("{lights}{m}")).is_err(), "no count");
        assert!(parse("x", &format!("{lights}rev_lights=9\n{m}")).is_err());
        assert!(parse("x", &format!("{lights}rev_lights=5\n{m}")).is_ok());
        let screen = base.replace("['dpi']", "['screen']");
        assert!(parse("x", &format!("{screen}{m}")).is_err(), "no packing");
        assert!(parse("x", &format!("{screen}screen='rows'\n{m}")).is_err());
        let screen = screen.replace("logitech-hidpp20", "steelseries");
        assert!(parse("x", &format!("{screen}screen='rows'\n{m}")).is_ok());
        assert!(parse("x", &format!("{screen}screen='spiral'\n{m}")).is_err());
        let ffb = base.replace("['dpi']", "['ffb_lut']");
        assert!(parse("x", &format!("{ffb}{m}")).is_err(), "not a wheel");
        let bad_family = base.replace("logitech-hidpp20", "anything");
        assert!(parse(
            "x",
            &format!("{bad_family}[[match]]\nvendor_id=1\nproduct_id=2\n")
        )
        .is_err());
    }
}
