//! OS-neutral host configuration shared by target host adapters.
//!
//! Only plain data lives here so an ordinary adapter can consume it without
//! knowing any target-native toolkit type.

/// Configuration for starting the application's native host window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostConfig {
    /// The application identifier used by the host.
    pub app_id: String,
    /// The initial window title.
    pub title: String,
    /// The initial window size in points: `(width, height)`.
    pub size: (u32, u32),
}
