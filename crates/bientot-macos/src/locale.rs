//! The languages the user set their Mac to (System Settings › General › Language & Region), most
//! preferred first, as Foundation lists them in `NSLocale.preferredLanguages` (research.md, R12).
//! The app applies the rule of the other systems to them: the first French or English language,
//! else English. Whether a language set for Bientôt alone reaches the list is A-19.

#[cfg(target_os = "macos")]
mod native;

#[cfg(target_os = "macos")]
pub use native::PreferredLanguages;
