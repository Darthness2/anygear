//! Device discovery and the device model shared by the AnyGear service and its clients.

pub mod atk;
#[cfg(not(target_arch = "wasm32"))]
pub mod audio;
pub mod aula;
pub mod aula_hero;
pub mod aula_hfd;
pub mod blackshark;
pub mod capability;
pub mod clock;
pub mod controls;
pub mod corsair;
pub mod definitions;
pub mod device;
pub mod discovery;
pub mod evision;
pub mod ffb;
pub mod files;
pub mod ghub;
pub mod glorious;
pub mod headsets;
pub mod hidpp;
pub mod joystick;
pub mod keycodes;
pub mod logitech;
pub mod logitech_buttons;
pub mod logitech_headset;
pub mod logitech_hidpp_wheel;
pub mod logitech_lights;
pub mod logitech_onboard;
pub mod logitech_wheel;
pub mod macros;
pub mod moza;
pub mod profiles;
pub mod razer;
pub mod remembering;
pub mod report;
pub mod royuan;
pub mod service;
pub mod steelseries;
pub mod steelseries_mouse;
pub mod store;
pub mod transport;
pub mod via;
#[cfg(target_arch = "wasm32")]
pub mod web;
pub mod wooting;

pub use capability::{
    ButtonAction, CapabilityState, CapabilityValue, ControlsState, DeviceControls, DksAction,
    DksKey, DpiAction, KeyCode, KeyColor, KeyDepth, KeyLayer, KeyPair, KeyPos, KeyRapid,
    KeyboardOptions, LightEffect, LightZone, LiveInputs, MouseButton, PairMode, PedalReading,
    TapHoldKey, TapHoldKind,
};
pub use controls::{Controls, HidControls, MockControls};
pub use device::{group_devices, DeviceInterface, InterfaceInfo, PhysicalDevice};
pub use discovery::{Discovery, DiscoveryError, HidDiscovery, MockDiscovery};
