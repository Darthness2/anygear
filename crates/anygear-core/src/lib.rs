//! Device discovery and the device model shared by the AnyGear service and its clients.

pub mod device;
pub mod discovery;

pub use device::{group_devices, DeviceInterface, InterfaceInfo, PhysicalDevice};
pub use discovery::{Discovery, DiscoveryError, HidDiscovery, MockDiscovery};
