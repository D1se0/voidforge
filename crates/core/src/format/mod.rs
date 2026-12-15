//! Partitioning and formatting: a pure, validated plan + per-OS command builders and verification.
pub mod apply;
pub mod linux;
pub mod mount;
pub mod plan;
pub mod windows;

pub use apply::*;
pub use mount::{AfterFormat, MountAs, MountedVolume};
pub use plan::*;
