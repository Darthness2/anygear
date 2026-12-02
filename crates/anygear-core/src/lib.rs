//! Device discovery and the device model shared by the AnyGear service and its clients.

pub mod atk;
pub mod audio;
pub mod capability;
pub mod controls;
pub mod definitions;
pub mod device;
pub mod discovery;
pub mod hidpp;
pub mod joystick;
pub mod logitech;
pub mod logitech_wheel;
pub mod remembering;
pub mod store;
pub mod transport;

pub use capability::{
    CapabilityState, CapabilityValue, ControlsState, DeviceControls, DksAction, DksKey, KeyColor,
    KeyDepth, KeyPair, KeyPos, KeyRapid, KeyboardOptions, LightEffect, LightZone, LiveInputs,
    PairMode, PedalReading, TapHoldKey, TapHoldKind,
};
pub use controls::{Controls, HidControls, MockControls};
pub use device::{group_devices, DeviceInterface, InterfaceInfo, PhysicalDevice};
pub use discovery::{Discovery, DiscoveryError, HidDiscovery, MockDiscovery};
