//! Privileged helper: the only component that touches disks. The GUI talks to it over a local socket
//! with the protocol in `voidforge_core::ipc`. See SECURITY.md ("Privileged helper") for the threat model.
pub mod jobs;
#[cfg(unix)]
pub mod launch;
pub mod paths;
pub mod server;
pub mod transport;

pub use server::{HelperConfig, Services, Shared};
