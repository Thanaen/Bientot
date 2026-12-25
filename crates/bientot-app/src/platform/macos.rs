//! The macOS backend (specs/006-macos-support): the data folder in `~/Library/Application
//! Support`, the preferred languages of the Mac, and the system, its version and its machine that
//! « À propos » and the diagnostic export describe. The other ports answer « unknown » or do
//! nothing, as on a system without a backend, until their lots wire them.

#[path = "null.rs"]
mod null;

use std::path::{Path, PathBuf};

use anyhow::Context as _;

// null's `build` names them through this module, as through `linux.rs`.
use super::{Platform, PlatformContext};
use crate::strings::Wording;

// `local_app_data`, `system_locale`, `system`, `operating_system_version`, `native_machine` and
// the constants below take the place of null's.
pub use null::*;

/// The `.Mac` texts, and the base where a key has none yet.
pub const WORDING: Wording = Wording::Mac;

/// Every Mac Bientôt supports draws with Metal, which has no software fallback: a window that
/// does not open means that none will, and Bientôt has no menu bar item yet to run behind.
pub const NO_WINDOW_MEANS_NO_GRAPHICS: bool = true;

/// GPUI waits for the screen only for the windows it shows.
pub const HOLDS_GRAPHICS_WITHOUT_WINDOWS: bool = false;

/// GPUI reports server-side decorations on macOS, while the transparent title bar of its windows
/// leaves the app to draw the caption, as on Windows.
pub const DECORATIONS_AS_REPORTED: bool = false;

/// GPUI ignores the caption area on macOS, and hands a press to AppKit's window drag.
pub const MOVE_ON_PRESS: bool = true;

/// `~/Library/Application Support`: the data folder is its `Bientot`.
pub fn local_app_data() -> anyhow::Result<PathBuf> {
    std::env::home_dir()
        .map(|home| bientot_macos::paths::application_support(&home))
        .context("no home folder for the application data")
}

/// The chosen data folder, with a leading `/tmp` or `/var`, links of macOS itself, spelled as the
/// folder in `/private` it leads to.
pub fn without_system_links(path: &Path) -> PathBuf {
    bientot_macos::paths::without_system_links(path)
}

/// The preferred languages of the Mac.
pub fn system_locale() -> bientot_macos::locale::PreferredLanguages {
    bientot_macos::locale::PreferredLanguages
}

/// macOS and its version.
pub fn system() -> Option<bientot_macos::system::ThisSystem> {
    Some(bientot_macos::system::ThisSystem)
}

/// The major, minor and patch versions of macOS, then zero.
pub fn operating_system_version() -> [u32; 4] {
    let [major, minor, patch] = bientot_macos::system::version();
    [major, minor, patch, 0]
}

/// `IMAGE_FILE_MACHINE_ARM64`: Bientôt is built for Apple silicon only (Q2), so an arm64 build
/// runs on nothing else.
pub fn native_machine() -> Option<u16> {
    const IMAGE_FILE_MACHINE_ARM64: u16 = 0xAA64;
    cfg!(target_arch = "aarch64").then_some(IMAGE_FILE_MACHINE_ARM64)
}

#[cfg(test)]
mod tests {
    use bientot_platform::locale::SystemLocale as _;
    use bientot_platform::system::SystemInfo as _;
    use bientot_store::data_directory::DataDirectory;

    use super::*;

    #[test]
    fn the_data_folder_is_in_the_application_support_of_the_home_folder() {
        let home = std::env::home_dir().unwrap();
        let directory = DataDirectory::user(&local_app_data().unwrap());
        assert_eq!(
            directory.path(),
            home.join("Library/Application Support/Bientot")
        );
    }

    /// The runner of `Rust on macOS` runs macOS 15, the oldest release Bientôt supports.
    #[test]
    fn the_system_is_macos_15_or_later() {
        let [major, _, _, build] = operating_system_version();
        assert!(major >= 15, "{:?}", operating_system_version());
        assert_eq!(build, 0);
        let description = system().unwrap().describe();
        assert_eq!(description.distribution, "macos");
        assert!(
            description
                .distribution_version
                .as_deref()
                .is_some_and(|version| version.starts_with(&format!("{major}.")))
        );
    }

    #[test]
    fn the_languages_are_tags() {
        let languages = system_locale().languages();
        assert!(
            languages
                .iter()
                .all(|tag| !tag.is_empty() && tag.is_ascii()),
            "{languages:?}"
        );
    }
}
