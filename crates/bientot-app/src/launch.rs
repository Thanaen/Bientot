//! The command line of a launch.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use bientot_core::demo::DemoScenario;
use bientot_platform::startup::AUTOSTART_ARGUMENT;
use bientot_store::data_directory::{self, DataDirectory};
use bientot_store::data_migration::Location;
use bientot_windows::notifications::{ACTIVATOR_ARGUMENT, COM_SERVER_ARGUMENT};
use bientot_windows::startup::WINDOWS_STARTUP_ARGUMENT;

use crate::strings::Language;
use crate::theme::ThemeMode;
use crate::{demo, onboarding};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    /// `None` runs on the user's data.
    pub demo: Option<DemoScenario>,
    pub data_dir: Option<PathBuf>,
    pub open_flyout: bool,
    pub theme: ThemeMode,
    /// `None` leaves the language to the settings.
    pub language: Option<Language>,
    /// `--onboarding` shows the onboarding on settings already saved.
    pub onboarding: bool,
    /// `--demo-update` has a demo offer a Store update; it does nothing without a demo.
    pub demo_update: bool,
    /// Set when a sign-in marker is present: [`AUTOSTART_ARGUMENT`], or the start-with-Windows
    /// one ([`WINDOWS_STARTUP_ARGUMENT`]) that Windows registrations keep writing.
    pub sign_in: bool,
    /// The WorkTime that restarted this one to apply an import ([`RESTARTED_FROM_ARGUMENT`]),
    /// which this one waits for.
    pub restarted_from: Option<u32>,
    pub origin: Origin,
    /// `--no-plugins` starts Bientôt without any plugin (FR-052).
    pub no_plugins: bool,
}

/// Names the process id of the WorkTime that restarted this one. An argument, unlike an
/// environment variable, is not handed down to what this WorkTime starts in turn.
pub const RESTARTED_FROM_ARGUMENT: &str = "--restarted-from";

/// Starts Bientôt without any plugin, whatever is turned on.
pub const NO_PLUGINS_ARGUMENT: &str = "--no-plugins";

/// What started this process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The user, a shortcut or the start-with-Windows registration.
    Command,
    /// COM, to deliver a click on a toast because no running WorkTime registered the toast
    /// activator. The COM server, the manifest's or the portable build's, passes
    /// [`ACTIVATOR_ARGUMENT`] and COM adds
    /// [`COM_SERVER_ARGUMENT`]; either one is enough.
    ToastActivator,
}

/// How a click on a toast reached WorkTime, as `notification.activated` logs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    /// WorkTime was running.
    Warm,
    /// COM started this process to deliver the click.
    Cold,
}

impl Activation {
    pub fn name(self) -> &'static str {
        match self {
            Self::Warm => "warm",
            Self::Cold => "cold",
        }
    }
}

/// Tells the clicks a process receives apart. COM starts WorkTime for one click, the first it
/// then delivers, and delivers any later one to the running process. The clicks arrive on COM
/// threads, hence the atomic.
#[derive(Debug)]
pub struct Activations {
    cold: AtomicBool,
}

impl Activations {
    pub fn of(origin: Origin) -> Self {
        Self {
            cold: AtomicBool::new(origin == Origin::ToastActivator),
        }
    }

    /// How the click that just arrived reached WorkTime.
    pub fn arrived(&self) -> Activation {
        if self.cold.swap(false, Ordering::Relaxed) {
            Activation::Cold
        } else {
            Activation::Warm
        }
    }
}

impl Launch {
    /// Reads the arguments after the program name, with the .NET app's flags: `--light` and
    /// `--dark` fix the theme, `--french` and `--english` the language, `--data-dir` the data
    /// folder, and `--demo`, `--demo-history-week`, `--demo-problem-periods` and
    /// `--demo-fragmented-day` the demo, `--demo-update` a demo Store update, and `--onboarding`
    /// asks for the onboarding, `--no-plugins` leaves the plugins out. `--demo` may name a scenario, as the R1 prototype's `--demo late`
    /// did. Either sign-in marker sets `sign_in`, and the toast activator's
    /// arguments set the [`Origin`]. The last flag of a kind wins.
    pub fn parse(arguments: impl IntoIterator<Item = String>) -> anyhow::Result<Self> {
        let mut launch = Self {
            demo: None,
            data_dir: None,
            open_flyout: false,
            theme: ThemeMode::System,
            language: None,
            onboarding: false,
            demo_update: false,
            sign_in: false,
            restarted_from: None,
            origin: Origin::Command,
            no_plugins: false,
        };
        let mut arguments = arguments.into_iter().peekable();
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--demo" => {
                    let mut scenario = DemoScenario::OnTrack;
                    if let Some(slug) = arguments.next_if(|next| !next.starts_with("--")) {
                        scenario = demo::from_slug(&slug)
                            .ok_or_else(|| anyhow::anyhow!("unknown demo scenario {slug:?}"))?;
                    }
                    launch.demo = Some(scenario);
                }
                "--demo-history-week" => launch.demo = Some(DemoScenario::HistoryWeek),
                "--demo-problem-periods" => launch.demo = Some(DemoScenario::ProblemPeriods),
                "--demo-fragmented-day" => launch.demo = Some(DemoScenario::FragmentedDay),
                crate::updates::DEMO_ARGUMENT => launch.demo_update = true,
                data_directory::ARGUMENT => {
                    let path = arguments
                        .next()
                        .filter(|path| !path.is_empty())
                        .ok_or_else(|| anyhow::anyhow!("--data-dir needs a folder"))?;
                    launch.data_dir = Some(path.into());
                }
                WINDOWS_STARTUP_ARGUMENT | AUTOSTART_ARGUMENT => launch.sign_in = true,
                RESTARTED_FROM_ARGUMENT => {
                    let id = arguments
                        .next()
                        .and_then(|id| id.parse().ok())
                        .ok_or_else(|| {
                            anyhow::anyhow!("{RESTARTED_FROM_ARGUMENT} needs a process id")
                        })?;
                    launch.restarted_from = Some(id);
                }
                ACTIVATOR_ARGUMENT | COM_SERVER_ARGUMENT => launch.origin = Origin::ToastActivator,
                "--open-flyout" => launch.open_flyout = true,
                NO_PLUGINS_ARGUMENT => launch.no_plugins = true,
                onboarding::ARGUMENT => launch.onboarding = true,
                "--light" => launch.theme = ThemeMode::Light,
                "--dark" => launch.theme = ThemeMode::Dark,
                "--french" => launch.language = Some(Language::French),
                "--english" => launch.language = Some(Language::English),
                other => anyhow::bail!("unknown argument {other:?}"),
            }
        }
        Ok(launch)
    }

    /// Where this launch keeps its data: the `--data-dir` folder, else a new throwaway one for a
    /// demo, each spelled through `real`, else the user's, in the folder `find_local_app_data`
    /// gives, asked only then.
    pub fn location(
        &self,
        find_local_app_data: impl FnOnce() -> anyhow::Result<PathBuf>,
        real: impl FnOnce(&Path) -> PathBuf,
    ) -> anyhow::Result<Location> {
        let chosen = |path: &Path| Location::Chosen(DataDirectory::from(real(path)));
        Ok(match (&self.data_dir, self.demo) {
            (Some(path), _) => chosen(DataDirectory::named(path)?.path()),
            (None, Some(_)) => chosen(&demo::throwaway_directory()),
            (None, None) => Location::User {
                local_app_data: find_local_app_data()?,
            },
        })
    }

    /// Whether this launch may send the usage signal at all: only on the user's own folder, never
    /// from a demo nor with `--data-dir`.
    pub fn may_send_usage_ping(&self) -> bool {
        self.demo.is_none() && self.data_dir.is_none()
    }
}

/// The arguments of this launch for the WorkTime a restart starts: never the toast activator's,
/// which no toast would follow, and the sign-in markers only when `sign_in` keeps them. A
/// restart the user asked for opens the flyout.
pub fn restart_arguments(sign_in: bool) -> Vec<String> {
    kept_on_restart(std::env::args().skip(1), sign_in)
}

fn kept_on_restart(arguments: impl IntoIterator<Item = String>, sign_in: bool) -> Vec<String> {
    let mut kept = Vec::new();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        if argument == RESTARTED_FROM_ARGUMENT {
            arguments.next();
        } else if ![ACTIVATOR_ARGUMENT, COM_SERVER_ARGUMENT].contains(&argument.as_str())
            && (sign_in
                || ![WINDOWS_STARTUP_ARGUMENT, AUTOSTART_ARGUMENT].contains(&argument.as_str()))
        {
            kept.push(argument);
        }
    }
    kept
}

/// Counts the starts with plugins that did not get through (plan, Safe mode). A start writes it
/// before it reads the plugins and removes it once they have run a while, or at a quit: a
/// marker left behind is a start that crashed.
#[cfg(feature = "plugins")]
#[derive(Debug)]
pub struct StartMarker {
    path: PathBuf,
}

#[cfg(feature = "plugins")]
impl StartMarker {
    /// After this many crashed starts in a row, the next start leaves the plugins off.
    const CRASHED_STARTS: u32 = 2;

    /// The marker of the plugins folder `folder`.
    pub fn in_folder(folder: &std::path::Path) -> Self {
        Self {
            path: folder.join("starting"),
        }
    }

    /// Counts a start with plugins, unless the last starts crashed: then `false`, and the
    /// plugins stay off until the user turns them back on.
    pub fn begin(&self) -> bool {
        let crashed = self.crashed_starts();
        if crashed >= Self::CRASHED_STARTS {
            return false;
        }
        // A marker that cannot be written only means no safe mode: the plugins still start.
        let _ = std::fs::write(&self.path, (crashed + 1).to_string());
        true
    }

    /// The plugins got through this start.
    pub fn passed(&self) {
        let _ = std::fs::remove_file(&self.path);
    }

    fn crashed_starts(&self) -> u32 {
        match std::fs::read_to_string(&self.path) {
            Ok(count) => count.trim().parse().unwrap_or(1),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
            // There, but unreadable: a start left it.
            Err(_) => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn parse(arguments: &[&str]) -> anyhow::Result<Launch> {
        Launch::parse(arguments.iter().map(|argument| argument.to_string()))
    }

    #[test]
    fn a_restart_names_the_worktime_it_waits_for_once() {
        assert_eq!(
            parse(&["--restarted-from", "4242", "--dark"])
                .unwrap()
                .restarted_from,
            Some(4242)
        );
        assert!(parse(&["--restarted-from", "me"]).is_err());
        let restarted = |arguments: &[&str]| {
            kept_on_restart(arguments.iter().map(|argument| argument.to_string()), false)
        };
        assert_eq!(
            restarted(&["--restarted-from", "4242", "--data-dir", "D:/wt"]),
            ["--data-dir", "D:/wt"]
        );
    }

    #[test]
    fn defaults_to_the_user_data_and_the_system_theme() {
        assert_eq!(
            parse(&[]).unwrap(),
            Launch {
                demo: None,
                data_dir: None,
                open_flyout: false,
                theme: ThemeMode::System,
                language: None,
                onboarding: false,
                demo_update: false,
                sign_in: false,
                restarted_from: None,
                origin: Origin::Command,
                no_plugins: false,
            }
        );
    }

    #[test]
    fn no_plugins_leaves_the_plugins_out() {
        assert!(parse(&["--no-plugins"]).unwrap().no_plugins);
        assert!(!parse(&["--dark"]).unwrap().no_plugins);
    }

    #[cfg(feature = "plugins")]
    #[test]
    fn two_crashed_starts_in_a_row_leave_the_plugins_off_until_they_are_turned_back_on() {
        let folder = tempfile::tempdir().unwrap();
        let marker = StartMarker::in_folder(folder.path());
        // Two starts that crashed before the plugins got through.
        assert!(marker.begin());
        assert!(marker.begin());
        // The third leaves them off, and so does every start after it.
        assert!(!marker.begin());
        assert!(!marker.begin());
        // « Réactiver les plugins »: they start again.
        marker.passed();
        assert!(marker.begin());
    }

    #[cfg(feature = "plugins")]
    #[test]
    fn a_start_that_got_through_clears_the_crashes_before_it() {
        let folder = tempfile::tempdir().unwrap();
        let marker = StartMarker::in_folder(folder.path());
        assert!(marker.begin());
        marker.passed();
        assert!(marker.begin());
        marker.passed();
        assert!(marker.begin());
        assert!(marker.begin());
        assert!(!marker.begin());
    }

    #[cfg(feature = "plugins")]
    #[test]
    fn a_marker_that_cannot_be_read_counts_as_one_crash() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("starting"), "garbled").unwrap();
        let marker = StartMarker::in_folder(folder.path());
        assert!(marker.begin());
        assert!(!marker.begin());
    }

    #[test]
    fn data_dir_names_the_folder() {
        let launch = parse(&["--data-dir", "C:/Temp/wt"]).unwrap();
        assert_eq!(launch.data_dir, Some(PathBuf::from("C:/Temp/wt")));
        assert_eq!(launch.demo, None);
        assert_eq!(
            parse(&["--data-dir"]).unwrap_err().to_string(),
            "--data-dir needs a folder"
        );
    }

    #[test]
    fn either_sign_in_marker_marks_a_start_at_sign_in() {
        assert!(!parse(&[]).unwrap().sign_in);
        let launch = parse(&["--worktime-windows-startup", "--data-dir", "C:/Temp/wt"]).unwrap();
        assert!(launch.sign_in);
        assert_eq!(launch.data_dir, Some(PathBuf::from("C:/Temp/wt")));
        assert!(parse(&["--autostart", "--dark"]).unwrap().sign_in);
        for marker in ["--WORKTIME-WINDOWS-STARTUP", "--Autostart"] {
            assert_eq!(
                parse(&[marker]).unwrap_err().to_string(),
                format!("unknown argument {marker:?}")
            );
        }
    }

    #[test]
    fn a_restart_keeps_the_sign_in_markers_only_when_asked() {
        let restarted = |sign_in| {
            kept_on_restart(
                ["--autostart", "--worktime-windows-startup", "--dark"].map(String::from),
                sign_in,
            )
        };
        assert_eq!(restarted(false), ["--dark"]);
        assert_eq!(
            restarted(true),
            ["--autostart", "--worktime-windows-startup", "--dark"]
        );
    }

    fn directory(arguments: &[&str]) -> PathBuf {
        let local_app_data = PathBuf::from("/home/ana/.local/share");
        assert!(!local_app_data.exists());
        parse(arguments)
            .unwrap()
            .location(|| Ok(local_app_data), Path::to_owned)
            .unwrap()
            .settle(|_, _| panic!("nothing to move"))
            .0
            .path()
            .to_owned()
    }

    #[test]
    fn data_dir_opens_the_last_folder_named_made_absolute_demo_or_not() {
        let explicit = std::env::temp_dir().join("WorkTime Data");
        let explicit_text = explicit.to_str().unwrap();
        assert_eq!(directory(&["--data-dir", explicit_text]), explicit);
        assert_eq!(
            directory(&["--demo", "--data-dir", explicit_text]),
            explicit
        );
        assert_eq!(
            directory(&["--data-dir", "portable"]),
            std::env::current_dir().unwrap().join("portable")
        );
        assert_eq!(
            directory(&["--data-dir", "first", "--data-dir", explicit_text]),
            explicit
        );
    }

    #[test]
    fn without_data_dir_a_demo_opens_a_throwaway_folder_and_a_launch_the_users() {
        assert_eq!(directory(&[]), Path::new("/home/ana/.local/share/Bientot"));
        assert!(
            directory(&["--demo-history-week"])
                .starts_with(std::env::temp_dir().join("BientotDemo"))
        );
    }

    /// A chosen folder or a demo's goes through the platform's spelling, the user's does not.
    #[test]
    fn a_chosen_folder_is_spelled_as_the_platform_says() {
        let real = |path: &Path| path.join("real");
        let directory = |arguments: &[&str]| match parse(arguments)
            .unwrap()
            .location(|| Ok(PathBuf::from("/home/ana/.local/share")), real)
            .unwrap()
        {
            Location::Chosen(directory) => Some(directory.path().to_owned()),
            Location::User { .. } => None,
        };
        let explicit = std::env::temp_dir().join("Bientot");
        assert_eq!(
            directory(&["--data-dir", explicit.to_str().unwrap()]),
            Some(explicit.join("real"))
        );
        let demo = directory(&["--demo"]).unwrap();
        assert!(demo.starts_with(std::env::temp_dir().join("BientotDemo")));
        assert!(demo.ends_with("real"));
        assert_eq!(directory(&[]), None);
    }

    #[test]
    fn only_a_launch_on_the_users_folder_moves_it_to_bientot() {
        let local_app_data = tempfile::tempdir().unwrap();
        let old = local_app_data.path().join("WorkTime");
        std::fs::create_dir(&old).unwrap();
        let chosen = local_app_data.path().join("portable");
        let settle = |arguments: &[&str]| {
            parse(arguments)
                .unwrap()
                .location(|| Ok(local_app_data.path().to_owned()), Path::to_owned)
                .unwrap()
                .settle(|from, to| std::fs::rename(from, to))
                .0
        };
        for arguments in [&["--data-dir", chosen.to_str().unwrap()][..], &["--demo"]] {
            assert_ne!(settle(arguments).path(), old, "{arguments:?}");
            assert!(old.exists(), "{arguments:?}");
        }
        assert_eq!(settle(&[]).path(), local_app_data.path().join("Bientot"));
        assert!(!old.exists());
    }

    #[test]
    fn does_not_ask_for_local_app_data_unless_it_needs_it() {
        let asked = std::cell::Cell::new(0);
        let unavailable = || -> anyhow::Result<PathBuf> {
            asked.set(asked.get() + 1);
            anyhow::bail!("no folder for the application data")
        };
        let explicit = std::env::temp_dir().join("WorkTime Data");
        for arguments in [&["--data-dir", explicit.to_str().unwrap()][..], &["--demo"]] {
            assert!(
                parse(arguments)
                    .unwrap()
                    .location(unavailable, Path::to_owned)
                    .is_ok(),
                "{arguments:?}"
            );
        }
        assert_eq!(asked.get(), 0);
        assert_eq!(
            parse(&[])
                .unwrap()
                .location(unavailable, Path::to_owned)
                .unwrap_err()
                .to_string(),
            "no folder for the application data"
        );
        assert_eq!(asked.get(), 1);
    }

    #[test]
    fn only_a_launch_on_the_users_folder_may_send_the_usage_ping() {
        let may_send = |arguments: &[&str]| parse(arguments).unwrap().may_send_usage_ping();
        assert!(may_send(&[]));
        assert!(may_send(&["--worktime-windows-startup", "--dark"]));
        assert!(may_send(&["--toast-activated", "-Embedding"]));
        for arguments in [
            &["--data-dir", "C:\\WorkTime"][..],
            &["--demo"],
            &["--demo", "late"],
            &["--demo-history-week"],
            &["--demo-problem-periods"],
            &["--demo-fragmented-day"],
            &["--data-dir", "--demo"],
            &["--demo", "--data-dir", "C:\\WorkTime"],
        ] {
            assert!(!may_send(arguments), "{arguments:?}");
        }
        assert!(parse(&["--data-dir"]).is_err());
        assert!(parse(&["--notification-smoke"]).is_err());
    }

    #[test]
    fn light_and_dark_fix_the_theme() {
        assert_eq!(parse(&["--light"]).unwrap().theme, ThemeMode::Light);
        assert_eq!(parse(&["--dark"]).unwrap().theme, ThemeMode::Dark);
        assert_eq!(
            parse(&["--light", "--dark"]).unwrap().theme,
            ThemeMode::Dark
        );
    }

    #[test]
    fn french_and_english_fix_the_language() {
        assert_eq!(
            parse(&["--english"]).unwrap().language,
            Some(Language::English)
        );
        assert_eq!(
            parse(&["--english", "--french"]).unwrap().language,
            Some(Language::French)
        );
    }

    #[test]
    fn demo_takes_the_r1_slugs_and_the_dotnet_flags() {
        let launch = parse(&["--demo", "late", "--dark", "--open-flyout"]).unwrap();
        assert_eq!(
            launch,
            Launch {
                demo: Some(DemoScenario::Late),
                data_dir: None,
                open_flyout: true,
                theme: ThemeMode::Dark,
                language: None,
                onboarding: false,
                demo_update: false,
                sign_in: false,
                restarted_from: None,
                origin: Origin::Command,
                no_plugins: false,
            }
        );
        let demo = |arguments: &[&str]| parse(arguments).unwrap().demo.unwrap();
        assert_eq!(demo(&["--demo", "--dark"]), DemoScenario::OnTrack);
        assert_eq!(demo(&["--demo", "goal-reached"]), DemoScenario::Complete);
        assert_eq!(
            demo(&["--demo", "source-unavailable"]),
            DemoScenario::Unavailable
        );
        assert_eq!(demo(&["--demo-history-week"]), DemoScenario::HistoryWeek);
        assert_eq!(
            demo(&["--demo-problem-periods"]),
            DemoScenario::ProblemPeriods
        );
        assert_eq!(
            demo(&["--demo-fragmented-day"]),
            DemoScenario::FragmentedDay
        );
    }

    #[test]
    fn demo_update_asks_the_demo_for_an_update() {
        assert!(!parse(&["--demo"]).unwrap().demo_update);
        assert!(
            parse(&["--demo", "late", "--demo-update"])
                .unwrap()
                .demo_update
        );
    }

    #[test]
    fn onboarding_asks_for_the_onboarding() {
        assert!(!parse(&[]).unwrap().onboarding);
        assert!(parse(&["--onboarding", "--demo"]).unwrap().onboarding);
    }

    #[test]
    fn the_toast_activator_arguments_mark_a_start_by_com() {
        assert_eq!(parse(&[]).unwrap().origin, Origin::Command);
        let origin = |arguments: &[&str]| parse(arguments).unwrap().origin;
        assert_eq!(
            origin(&["--toast-activated", "-Embedding"]),
            Origin::ToastActivator
        );
        assert_eq!(origin(&["--toast-activated"]), Origin::ToastActivator);
        assert_eq!(origin(&["-Embedding"]), Origin::ToastActivator);
        let launch = parse(&[
            "--data-dir",
            "C:/Temp/wt",
            "--toast-activated",
            "-Embedding",
        ])
        .unwrap();
        assert_eq!(launch.data_dir, Some(PathBuf::from("C:/Temp/wt")));
        assert_eq!(launch.origin, Origin::ToastActivator);
    }

    #[test]
    fn only_the_first_click_of_a_process_com_started_is_cold() {
        let arrivals = |origin| {
            let activations = Activations::of(origin);
            [(); 3].map(|()| activations.arrived())
        };
        assert_eq!(
            arrivals(Origin::ToastActivator).map(Activation::name),
            ["cold", "warm", "warm"]
        );
        assert_eq!(
            arrivals(Origin::Command).map(Activation::name),
            ["warm", "warm", "warm"]
        );
    }

    #[test]
    fn refuses_unknown_arguments() {
        assert_eq!(
            parse(&["--sepia"]).unwrap_err().to_string(),
            "unknown argument \"--sepia\""
        );
        assert_eq!(
            parse(&["--demo", "sunny"]).unwrap_err().to_string(),
            "unknown demo scenario \"sunny\""
        );
    }
}
