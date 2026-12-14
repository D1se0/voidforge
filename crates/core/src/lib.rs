//! VoidForge core: devices, safety layer, audit log.
pub mod audit;
pub mod device;
pub mod format;
pub mod health;
pub mod hwreport;
pub mod inspect;
pub mod ipc;
pub mod mock;
pub mod platform;
pub mod profile;
pub mod recover;
pub mod safety;
pub mod watch;
pub mod wipe;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
