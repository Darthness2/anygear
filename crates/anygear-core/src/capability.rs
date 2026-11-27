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
        hz: u16,
        choices: Vec<u16>,
        changeable: bool,
    },
    OnboardMemory {
        enabled: bool,
    },
    /// Lock-to-lock rotation in degrees. `None` until AnyGear has set it, because the wheel
    /// can't report it.
    WheelRange {
        degrees: Option<u16>,
        min: u16,
        max: u16,
    },
    /// Centring spring strength, 0 (off) to 100. `None` until AnyGear has set it.
    WheelCentering {
        percent: Option<u8>,
    },
}

/// A change to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum CapabilityValue {
    Dpi(u16),
    PollingRate(u16),
    OnboardMemory(bool),
    WheelRange(u16),
    WheelCentering(u8),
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
    /// True when the device is reached through a wireless receiver.
    #[serde(default)]
    pub through_receiver: bool,
    /// True while a wireless device sleeps and these are its last known settings.
    #[serde(default)]
    pub asleep: bool,
    /// Changes made while it slept, applied when it next answers.
    #[serde(default)]
    pub pending: Vec<CapabilityValue>,
    pub state: ControlsState,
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
