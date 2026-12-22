//! Where Bientôt keeps the user's data on a Mac.

use std::path::{Path, PathBuf};

/// The folder that holds the data folder: `~/Library/Application Support`, Foundation's
/// application support directory for an app outside the App Sandbox (research.md, R12).
pub fn application_support(home: &Path) -> PathBuf {
    home.join("Library").join("Application Support")
}

#[cfg(test)]
mod tests;
