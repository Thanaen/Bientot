//! Where Bientôt keeps the user's data on a Mac.

use std::path::{Component, Path, PathBuf};

/// The folder that holds the data folder: `~/Library/Application Support`, Foundation's
/// application support directory for an app outside the App Sandbox (research.md, R12).
pub fn application_support(home: &Path) -> PathBuf {
    home.join("Library").join("Application Support")
}

/// The folders at the root that macOS makes links to their copy in `/private`.
const SYSTEM_LINKS: [&str; 3] = ["etc", "tmp", "var"];

/// `path` with a leading `/tmp`, `/var` or `/etc`, links of macOS itself, spelled as the folder
/// in `/private` it leads to. Every other link stays, so that the diagnostic export still refuses
/// a link the user made.
pub fn without_system_links(path: &Path) -> PathBuf {
    let mut components = path.components();
    match (components.next(), components.next()) {
        (Some(Component::RootDir), Some(Component::Normal(first)))
            if SYSTEM_LINKS.iter().any(|link| first == *link) =>
        {
            Path::new("/private").join(first).join(components.as_path())
        }
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests;
