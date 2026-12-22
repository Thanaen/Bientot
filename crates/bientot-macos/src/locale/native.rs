use bientot_platform::locale::SystemLocale;
use objc2::rc::autoreleasepool;
use objc2_foundation::NSLocale;

/// The preferred languages of the user, as tags such as `fr-FR`, read at each call.
pub struct PreferredLanguages;

impl SystemLocale for PreferredLanguages {
    fn languages(&self) -> Vec<String> {
        // The app reads them before AppKit runs, so in a pool of their own.
        autoreleasepool(|_| {
            NSLocale::preferredLanguages()
                .iter()
                .map(|language| language.to_string())
                .collect()
        })
    }
}
