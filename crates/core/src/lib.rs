//! VoidForge core: devices, safety layer, audit log.
pub mod audit;
pub mod device;
pub mod mock;
pub mod safety;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
