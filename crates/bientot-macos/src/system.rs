//! The Mac this process runs on, as « À propos » and the diagnostic export describe it.

#[cfg(target_os = "macos")]
mod native;

use bientot_platform::system::SystemDescription;

#[cfg(target_os = "macos")]
pub use native::{ThisSystem, version};

/// The name the export gives the system: the fields of [`SystemDescription`] are named after
/// Linux, and renaming them is not worth a migration of the export (data-model.md).
pub const DISTRIBUTION: &str = "macos";

/// The system of `version`, `[major, minor, patch]`: `macos` and `major.minor.patch`, with no
/// desktop and no session type, which only Linux names.
pub fn describe(version: [u32; 3]) -> SystemDescription {
    let [major, minor, patch] = version;
    SystemDescription {
        distribution: DISTRIBUTION.to_owned(),
        distribution_version: Some(format!("{major}.{minor}.{patch}")),
        desktops: Vec::new(),
        session_type: None,
    }
}

#[cfg(test)]
mod tests;
