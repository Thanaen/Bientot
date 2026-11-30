//! The anonymous daily usage signal: whether one is due today, and what it holds. Its contract
//! with the service is `services/bientot/src/ping.ts`.

use std::ffi::OsStr;

use jiff::civil::Date;

/// Where Bientôt was installed from: fixed at build time on Windows, told by the system on Linux.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Store,
    /// Installed by the Velopack `Setup.exe`, which updates itself from WorkTime's feed.
    Direct,
    Zip,
    /// Installed from Flathub.
    Flatpak,
    /// The AppImage, which Velopack updates from the same feed as `Setup.exe`.
    AppImage,
}

impl Channel {
    /// The value the service accepts.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Store => "store",
            Self::Direct => "direct",
            Self::Zip => "zip",
            Self::Flatpak => "flatpak",
            Self::AppImage => "appimage",
        }
    }
}

/// The desktop a Linux build runs on, from a closed list, so that the signal never carries a
/// desktop's own name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    Gnome,
    Kde,
    Cinnamon,
    Xfce,
    Other,
}

impl Desktop {
    /// The first desktop of the list that `XDG_CURRENT_DESKTOP` names, lower-cased and most
    /// specific first (`ubuntu:GNOME` gives `["ubuntu", "gnome"]`); `Other` when none is.
    pub fn of(desktops: &[impl AsRef<str>]) -> Self {
        desktops
            .iter()
            .find_map(|name| match name.as_ref() {
                "gnome" => Some(Self::Gnome),
                "kde" => Some(Self::Kde),
                "x-cinnamon" | "cinnamon" => Some(Self::Cinnamon),
                "xfce" => Some(Self::Xfce),
                _ => None,
            })
            .unwrap_or(Self::Other)
    }

    /// The value the service accepts.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gnome => "gnome",
            Self::Kde => "kde",
            Self::Cinnamon => "cinnamon",
            Self::Xfce => "xfce",
            Self::Other => "other",
        }
    }
}

/// The display protocol Bientôt uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Wayland,
    X11,
}

impl Session {
    /// The value the service accepts.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wayland => "wayland",
            Self::X11 => "x11",
        }
    }
}

/// The two fields a Linux build adds to the signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinuxDesktop {
    pub desktop: Desktop,
    pub session: Session,
}

/// The build that sends the signal. The version is one the service accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Build {
    version: &'static str,
    channel: Channel,
    desktop: Option<LinuxDesktop>,
}

impl Build {
    /// `None` unless `version` matches `^\d{1,3}\.\d{1,3}\.\d{1,5}(-[0-9A-Za-z.]{1,20})?$`, the
    /// only versions the service records, so the signal never carries free text. The patch number
    /// of a direct release is main's commit count, so it gets five digits.
    pub fn new(version: &'static str, channel: Channel) -> Option<Self> {
        let (release, prerelease) = match version.split_once('-') {
            Some((release, prerelease)) => (release, Some(prerelease)),
            None => (version, None),
        };
        let numbers: Vec<&str> = release.split('.').collect();
        let release_ok = numbers.len() == 3
            && numbers.iter().zip([3, 3, 5]).all(|(number, digits)| {
                (1..=digits).contains(&number.len())
                    && number.bytes().all(|byte| byte.is_ascii_digit())
            });
        let prerelease_ok = prerelease.is_none_or(|prerelease| {
            (1..=20).contains(&prerelease.len())
                && prerelease
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.')
        });
        (release_ok && prerelease_ok).then_some(Self {
            version,
            channel,
            desktop: None,
        })
    }

    /// The build with the desktop and session it runs on. Only the Flatpak and the AppImage send
    /// them: any other build stays as it is, so that a Windows signal never changes.
    pub fn on_desktop(self, desktop: LinuxDesktop) -> Self {
        match self.channel {
            Channel::Flatpak | Channel::AppImage => Self {
                desktop: Some(desktop),
                ..self
            },
            Channel::Store | Channel::Direct | Channel::Zip => self,
        }
    }

    pub fn version(self) -> &'static str {
        self.version
    }

    pub fn channel(self) -> Channel {
        self.channel
    }

    pub fn desktop(self) -> Option<LinuxDesktop> {
        self.desktop
    }
}

/// The whole signal. Nothing else is ever sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsagePing {
    pub version: &'static str,
    pub channel: Channel,
    pub first_this_month: bool,
    /// Only from the Flatpak and the AppImage.
    pub desktop: Option<LinuxDesktop>,
}

/// The signal to send today, or `None` when it is turned off, was already sent today, or the
/// clock went back before the last send. `today` and `last_sent` are local dates; the first
/// signal of a calendar month says so.
pub fn usage_ping_due(
    enabled: bool,
    last_sent: Option<Date>,
    today: Date,
    build: Build,
) -> Option<UsagePing> {
    if !enabled || last_sent.is_some_and(|last_sent| last_sent >= today) {
        return None;
    }
    let first_this_month = last_sent.is_none_or(|last_sent| {
        (last_sent.year(), last_sent.month()) != (today.year(), today.month())
    });
    Some(UsagePing {
        version: build.version,
        channel: build.channel,
        first_this_month,
        desktop: build.desktop,
    })
}

/// Whether the `DO_NOT_TRACK` environment variable, holding `value`, asks every app to send no
/// telemetry (<https://consoledonottrack.com>). Any value asks, `1` as the convention writes it,
/// except an empty one and those that clearly mean no: `0`, `false`, `no` and `off`, in any
/// case and around spaces.
pub fn do_not_track(value: Option<&OsStr>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let Some(value) = value.to_str() else {
        return true;
    };
    let value = value.trim();
    !(value.is_empty()
        || ["0", "false", "no", "off"]
            .iter()
            .any(|no| value.eq_ignore_ascii_case(no)))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    const TODAY: Date = date(2026, 10, 13);

    fn build() -> Build {
        Build::new("1.0.0", Channel::Store).unwrap()
    }

    fn due(enabled: bool, last_sent: Option<Date>) -> Option<UsagePing> {
        usage_ping_due(enabled, last_sent, TODAY, build())
    }

    fn ping(first_this_month: bool) -> Option<UsagePing> {
        Some(UsagePing {
            version: "1.0.0",
            channel: Channel::Store,
            first_this_month,
            desktop: None,
        })
    }

    #[test]
    fn a_build_that_never_sent_sends_the_first_signal_of_the_month() {
        assert_eq!(due(true, None), ping(true));
    }

    #[test]
    fn nothing_is_due_once_sent_today() {
        assert_eq!(due(true, Some(TODAY)), None);
    }

    #[test]
    fn a_signal_sent_yesterday_in_the_same_month_makes_today_an_ordinary_day() {
        assert_eq!(due(true, Some(date(2026, 10, 12))), ping(false));
    }

    #[test]
    fn a_signal_sent_last_month_makes_today_the_first_of_the_month() {
        assert_eq!(due(true, Some(date(2026, 9, 30))), ping(true));
    }

    #[test]
    fn a_signal_sent_in_the_same_month_of_last_year_makes_today_the_first_of_the_month() {
        assert_eq!(due(true, Some(date(2025, 10, 13))), ping(true));
    }

    #[test]
    fn a_signal_sent_last_december_makes_january_the_first_of_the_month() {
        let today = date(2027, 1, 2);

        assert_eq!(
            usage_ping_due(true, Some(date(2026, 12, 31)), today, build()),
            ping(true)
        );
    }

    #[test]
    fn nothing_is_due_when_the_setting_is_off() {
        assert_eq!(due(false, None), None);
        assert_eq!(due(false, Some(date(2026, 10, 12))), None);
    }

    #[test]
    fn nothing_is_due_when_the_clock_went_back_before_the_last_send() {
        assert_eq!(due(true, Some(date(2026, 10, 14))), None);
    }

    #[test]
    fn the_signal_carries_the_build_version_and_channel() {
        let build = Build::new("1.2.3-alpha.4", Channel::Zip).unwrap();

        assert_eq!(
            usage_ping_due(true, None, TODAY, build),
            Some(UsagePing {
                version: "1.2.3-alpha.4",
                channel: Channel::Zip,
                first_this_month: true,
                desktop: None,
            })
        );
    }

    const GNOME_ON_WAYLAND: LinuxDesktop = LinuxDesktop {
        desktop: Desktop::Gnome,
        session: Session::Wayland,
    };

    #[test]
    fn the_flatpak_and_the_appimage_carry_their_desktop_and_session() {
        for channel in [Channel::Flatpak, Channel::AppImage] {
            let build = Build::new("1.0.0", channel)
                .unwrap()
                .on_desktop(GNOME_ON_WAYLAND);

            assert_eq!(
                usage_ping_due(true, None, TODAY, build).unwrap().desktop,
                Some(GNOME_ON_WAYLAND)
            );
        }
    }

    #[test]
    fn a_windows_build_never_carries_a_desktop() {
        for channel in [Channel::Store, Channel::Direct, Channel::Zip] {
            let build = Build::new("1.0.0", channel).unwrap();

            assert_eq!(build.on_desktop(GNOME_ON_WAYLAND), build);
        }
    }

    #[test]
    fn the_desktop_is_the_first_known_one_xdg_current_desktop_names() {
        let cases: [(&[&str], Desktop); 8] = [
            (&["ubuntu", "gnome"], Desktop::Gnome),
            (&["kde"], Desktop::Kde),
            (&["x-cinnamon"], Desktop::Cinnamon),
            (&["xfce"], Desktop::Xfce),
            (&["sway"], Desktop::Other),
            (&["budgie", "gnome"], Desktop::Gnome),
            (&["gnome-classic", "gnome"], Desktop::Gnome),
            (&[], Desktop::Other),
        ];
        for (desktops, desktop) in cases {
            assert_eq!(Desktop::of(desktops), desktop, "{desktops:?}");
        }
    }

    #[test]
    fn do_not_track_asks_with_any_value_but_one_that_means_no() {
        for asks in ["1", "true", "yes", "TRUE", " 1 ", "2", "on"] {
            assert!(do_not_track(Some(OsStr::new(asks))), "{asks:?}");
        }
        for does_not in ["", "  ", "0", "false", "False", "no", "NO", "off", " 0 "] {
            assert!(!do_not_track(Some(OsStr::new(does_not))), "{does_not:?}");
        }
        assert!(!do_not_track(None));
    }

    #[cfg(unix)]
    #[test]
    fn do_not_track_asks_with_a_value_that_is_not_unicode() {
        use std::os::unix::ffi::OsStrExt;

        assert!(do_not_track(Some(OsStr::from_bytes(b"\xff"))));
    }

    #[test]
    fn only_versions_the_service_accepts_make_a_build() {
        for accepted in [
            "0.1.0",
            "1.0.0",
            "999.999.999",
            "1.0.102",
            "1.0.65535",
            "1.0.0-a",
            "1.0.0-alpha.3",
            "1.0.0-12345678901234567890",
        ] {
            assert!(Build::new(accepted, Channel::Store).is_some(), "{accepted}");
        }
        for rejected in [
            "",
            "1.0",
            "1.0.0.0",
            "1000.0.0",
            "1.1000.0",
            "1.0.123456",
            "1..0",
            "a.0.0",
            "1.0.0-",
            "1.0.0-123456789012345678901",
            "1.0.0-alpha_3",
            "1.0.0-a-b",
            "1.0.0+build",
            "1.0.0-a\"b",
            "１.0.0",
        ] {
            assert_eq!(Build::new(rejected, Channel::Store), None, "{rejected}");
        }
    }

    #[test]
    fn channels_use_the_service_spelling() {
        assert_eq!(Channel::Store.as_str(), "store");
        assert_eq!(Channel::Direct.as_str(), "direct");
        assert_eq!(Channel::Zip.as_str(), "zip");
    }
}
