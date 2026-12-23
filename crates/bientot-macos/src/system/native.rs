use bientot_platform::system::{InstallKind, SystemDescription, SystemInfo};
use objc2::rc::autoreleasepool;
use objc2_foundation::NSProcessInfo;

use super::describe;

/// This Mac.
pub struct ThisSystem;

impl SystemInfo for ThisSystem {
    /// A build run where it was made, the only kind until the app bundle: T060 tells the bundle
    /// apart.
    fn install_kind(&self) -> InstallKind {
        InstallKind::Development
    }

    fn describe(&self) -> SystemDescription {
        describe(version())
    }
}

/// The version of macOS, `[major, minor, patch]`, from `NSProcessInfo`, as GPUI's `os_version`
/// reads it.
pub fn version() -> [u32; 3] {
    let version = autoreleasepool(|_| NSProcessInfo::processInfo().operatingSystemVersion());
    [
        version.majorVersion,
        version.minorVersion,
        version.patchVersion,
    ]
    .map(|part| u32::try_from(part).unwrap_or(0))
}
