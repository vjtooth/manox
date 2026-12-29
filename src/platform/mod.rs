//! OS-specific code. Everything else stays platform-neutral.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
pub use windows::*;

/// What a file takes up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Space {
    /// On this disk.
    pub disk: u64,
    /// Only in the cloud.
    pub cloud: u64,
}
