use std::io;

use bientot_core::settings::SettingsPort;
use bientot_domain::configuration::Settings;
use bientot_domain::usage_ping::{Desktop, LinuxDesktop, Session};
use bientot_platform::lifecycle::LockReporting;
use bientot_store::settings::SaveSettingsError;
use jiff::SignedDuration;
use jiff::civil::Date;

use super::*;
use crate::platform::Backends;

/// Records the saves; fails them while `fail`, and the recalculations while `stale`.
#[derive(Default)]
struct Port {
    saved: Vec<Settings>,
    fail: bool,
    stale: bool,
}

impl SettingsPort for Port {
    fn save(&mut self, settings: &Settings) -> Result<(), SaveSettingsError> {
        if self.fail {
            return Err(SaveSettingsError::Io(io::Error::other("disk unavailable")));
        }
        self.saved.push(settings.clone());
        Ok(())
    }

    fn refresh(&mut self) -> bool {
        !self.stale
    }
}

const TODAY: Date = jiff::civil::date(2026, 10, 13);

fn usage_ping(last_sent: Option<Date>, channel: Channel) -> UsagePingFacts {
    UsagePingFacts {
        build: Build::new("1.0.0", channel).unwrap(),
        released: None,
        today: TODAY,
        last_sent,
        install_kind: None,
        do_not_track: false,
    }
}

/// The settings an onboarding saves: the built-in detection selected.
fn built_in() -> Settings {
    Settings {
        activity_source: Some(ActivitySourceKind::BuiltIn),
        ..Settings::default()
    }
}

const STARTUP_APPS: SystemPage = SystemPage {
    uri: "ms-settings:startupapps",
};

/// A form on a system that has a page of startup apps, as Windows has.
fn form(language: Language) -> SettingsForm {
    let mut form = SettingsForm::new(
        built_in(),
        usage_ping(Some(TODAY), Channel::Store),
        language,
    );
    form.show_startup_page(STARTUP_APPS);
    form
}

fn on_page(page: Page, language: Language) -> SettingsForm {
    let mut form = form(language);
    assert!(form.go_to(page));
    form
}

fn run(form: &mut SettingsForm, pending: Option<Pending>, port: &mut Port) {
    form.run(pending.expect("the change is accepted"), port);
}

fn titles(view: &PageView) -> Vec<(Option<&'static str>, Vec<&'static str>)> {
    view.sections
        .iter()
        .map(|section| {
            (
                section.heading,
                section.rows.iter().map(|row| row.title).collect(),
            )
        })
        .collect()
}

fn row(view: &PageView, setting: Setting) -> &RowView {
    view.sections
        .iter()
        .flat_map(|section| &section.rows)
        .find(|row| row.setting == setting)
        .expect("the page shows the setting")
}

#[test]
fn the_pages_are_named_as_the_dotnet_navigation() {
    let labels = |language| Page::ALL.map(|page| page.label(language));
    assert_eq!(
        labels(Language::French),
        ["Général", "Horaires", "Comptabilisation", "Notifications"]
    );
    assert_eq!(
        labels(Language::English),
        ["General", "Schedule", "Accounting", "Notifications"]
    );
    assert_eq!(
        Page::ALL.map(Page::icon),
        ["house", "clock", "sigma", "bell"]
    );
}

#[test]
fn the_schedule_shows_the_saved_settings_in_two_groups() {
    let form = on_page(Page::Schedule, Language::French);
    let view = form.view();

    assert_eq!(view.title, "Horaires");
    assert_eq!(view.status, Some("Paramètres enregistrés."));
    assert!(!view.saving);
    assert_eq!(
        titles(&view),
        [
            (
                Some("Objectifs"),
                vec!["Objectif quotidien", "Objectif minimum"]
            ),
            (
                Some("Journée"),
                vec![
                    "Pause déjeuner",
                    "Heure limite de départ souhaitée",
                    "Marge d’alerte"
                ]
            ),
        ]
    );
    assert_eq!(
        row(&view, Setting::Departure).description,
        "Bientôt vous prévient quand votre départ prévu approche de cette heure ou la dépasse."
    );
    assert_eq!(
        row(&view, Setting::Margin).control,
        Control::Number {
            field: Field::Margin,
            unit: "min",
            invalid: false,
            enabled: true,
        }
    );
    assert_eq!(
        [Field::Target, Field::Minimum, Field::Margin].map(|field| form.text(field)),
        ["7:00", "6:00", "15"]
    );
    assert_eq!(
        [Clock::LunchStart, Clock::LunchEnd, Clock::Departure].map(|clock| form.time(clock).text()),
        ["12:00", "14:00", "18:30"]
    );
}

#[test]
fn the_pages_read_in_english() {
    let view = on_page(Page::Schedule, Language::English).view();
    assert_eq!(view.status, Some("Settings saved."));
    assert_eq!(
        titles(&view),
        [
            (Some("Targets"), vec!["Daily target", "Minimum target"]),
            (
                Some("Workday"),
                vec![
                    "Lunch window",
                    "Preferred latest departure",
                    "Warning margin"
                ]
            ),
        ]
    );
    assert_eq!(
        row(&view, Setting::Departure).description,
        "Bientôt warns you when your projected departure gets close to or passes this time."
    );

    let view = on_page(Page::Notifications, Language::English).view();
    assert_eq!(
        titles(&view),
        [(
            None,
            vec![
                "Daily target approaching",
                "Preferred departure approaching",
                "Daily target complete"
            ]
        )]
    );
    assert_eq!(
        row(&view, Setting::Completion).description,
        "Notify this many minutes before you reach the daily target."
    );
    assert_eq!(
        row(&view, Setting::DepartureNotification).description,
        "Notify this many minutes before your preferred latest departure."
    );
}

#[test]
fn general_has_the_application_the_detection_and_the_internet_connections() {
    let form = form(Language::French);
    let view = form.view();
    assert_eq!(view.title, "Général");
    assert_eq!(view.source, None);
    assert_eq!(
        titles(&view),
        [
            (Some("Application"), vec!["Langue", "Démarrage Windows"]),
            (Some("Détection de l’activité"), vec!["Seuil d’inactivité"]),
            (
                Some("Connexions à Internet"),
                vec![
                    "Rechercher les mises à jour",
                    "Envoyer un signal d’utilisation anonyme"
                ]
            ),
        ]
    );
    assert_eq!(
        row(&view, Setting::Language).description,
        "Langue de Bientôt, appliquée au prochain démarrage."
    );
    assert_eq!(
        row(&view, Setting::IdleThreshold).description,
        "Sans clavier ni souris pendant ce délai, en secondes, Bientôt compte une absence \
         depuis votre dernière saisie. De 30 secondes à 30 minutes."
    );
    assert_eq!(
        row(&view, Setting::IdleThreshold).control,
        Control::Number {
            field: Field::IdleThreshold,
            unit: "s",
            invalid: false,
            enabled: true,
        }
    );
    assert_eq!(form.text(Field::IdleThreshold), "180");
    assert_eq!(
        row(&view, Setting::UsagePing).control,
        Control::Switch {
            switch: Switch::UsagePing,
            name: "Signal d’utilisation anonyme",
            on: true,
            enabled: true,
        }
    );
    assert_eq!(
        LanguageChoice::ALL.map(|choice| choice.label(Language::French)),
        ["Système", "Français", "English"]
    );

    let view = self::form(Language::English).view();
    assert_eq!(
        titles(&view),
        [
            (Some("App"), vec!["Language", "Windows startup"]),
            (Some("Activity detection"), vec!["Idle threshold"]),
            (
                Some("Internet connections"),
                vec!["Check for updates", "Send an anonymous usage signal"]
            ),
        ]
    );
    assert_eq!(
        row(&view, Setting::Language).description,
        "Bientôt’s language, applied at next start."
    );
}

#[test]
fn general_ends_with_the_version_and_the_day_it_was_published() {
    let facts = UsagePingFacts {
        build: Build::new("0.1.0-alpha.242", Channel::Direct).unwrap(),
        released: Some(jiff::civil::date(2026, 10, 21)),
        ..usage_ping(None, Channel::Direct)
    };
    let form = SettingsForm::new(built_in(), facts, Language::French);
    assert_eq!(
        form.view().about,
        Some(AboutView {
            heading: "À propos",
            title: "Version",
            version: "0.1.0-alpha.242",
            label: "Version 0.1.0-alpha.242".to_owned(),
            released: Some("Publiée le 21\u{a0}octobre\u{a0}2026".to_owned()),
            install: None,
        })
    );

    let english = on_page(Page::General, Language::English)
        .view()
        .about
        .unwrap();
    assert_eq!(
        (english.heading, english.version, english.released),
        ("About", "1.0.0", None)
    );

    for page in [Page::Schedule, Page::Accounting, Page::Notifications] {
        assert_eq!(on_page(page, Language::French).view().about, None);
    }
}

#[test]
fn a_flatpak_or_an_appimage_names_itself_under_the_version() {
    let about = |install_kind, language| {
        let facts = UsagePingFacts {
            install_kind,
            ..usage_ping(None, Channel::Zip)
        };
        let form = SettingsForm::new(built_in(), facts, language);
        form.view().about.unwrap().install
    };
    let row = |title, value| Some(AboutRow { title, value });
    assert_eq!(
        about(Some(InstallKind::Flatpak), Language::French),
        row("Type d’installation", "Flatpak")
    );
    assert_eq!(
        about(Some(InstallKind::AppImage), Language::English),
        row("Installation type", "AppImage")
    );
    for install_kind in [
        None,
        Some(InstallKind::Development),
        Some(InstallKind::Store),
        Some(InstallKind::Direct),
        Some(InstallKind::Portable),
    ] {
        assert_eq!(
            about(install_kind, Language::French),
            None,
            "{install_kind:?}"
        );
    }
}

fn diagnostic(backends: Backends, language: Language) -> Option<DiagnosticView> {
    let mut form = SettingsForm::new(built_in(), usage_ping(None, Channel::Zip), language);
    form.show_backends(backends);
    form.view().diagnostic
}

fn diagnostic_row(
    title: &'static str,
    value: &'static str,
    description: Option<&'static str>,
) -> Option<DiagnosticRow> {
    Some(DiagnosticRow {
        title,
        value,
        description,
    })
}

#[test]
fn diagnostic_names_the_idle_backend_in_use_and_whether_locks_are_reported() {
    let backends = Backends {
        idle: Some("ext-idle-notify-v1"),
        lifecycle: Some("logind"),
        lock_reporting: Some(LockReporting::Unavailable),
        ..Backends::default()
    };
    assert_eq!(
        diagnostic(backends, Language::French),
        Some(DiagnosticView {
            heading: "Diagnostic",
            activity: diagnostic_row("Méthode de détection", "ext-idle-notify-v1", None),
            locks: diagnostic_row(
                "Verrouillage de l’écran",
                "Non signalé",
                Some(
                    "Ce bureau ne signale pas le verrouillage de l’écran. \
                     Bientôt se fie à votre activité."
                ),
            ),
        })
    );
    assert_eq!(
        diagnostic(backends, Language::English),
        Some(DiagnosticView {
            heading: "Diagnostics",
            activity: diagnostic_row("Detection method", "ext-idle-notify-v1", None),
            locks: diagnostic_row(
                "Screen lock",
                "Not reported",
                Some("This desktop does not report screen locks. Bientôt relies on your activity."),
            ),
        })
    );
    let undetectable = Backends {
        idle: Some("none"),
        activity_undetectable: true,
        lock_reporting: Some(LockReporting::Live),
        ..backends
    };
    assert_eq!(
        diagnostic(undetectable, Language::French),
        Some(DiagnosticView {
            heading: "Diagnostic",
            activity: diagnostic_row(
                "Méthode de détection",
                "Aucune",
                Some("Rien n’est compté automatiquement."),
            ),
            locks: diagnostic_row("Verrouillage de l’écran", "Signalé", None),
        })
    );
    assert_eq!(
        diagnostic(undetectable, Language::English),
        Some(DiagnosticView {
            heading: "Diagnostics",
            activity: diagnostic_row(
                "Detection method",
                "None",
                Some("Nothing is counted automatically."),
            ),
            locks: diagnostic_row("Screen lock", "Reported", None),
        })
    );
    let demo = Backends {
        idle: Some("none"),
        activity_undetectable: false,
        ..backends
    };
    assert_eq!(
        diagnostic(demo, Language::French).and_then(|diagnostic| diagnostic.activity),
        diagnostic_row("Méthode de détection", "Aucune", None),
        "a demo reads no input but counts its scenario"
    );
    let unknown = Backends {
        lock_reporting: None,
        ..backends
    };
    assert_eq!(
        diagnostic(unknown, Language::French).and_then(|diagnostic| diagnostic.locks),
        None,
        "no lock row until lock reporting is known"
    );
}

#[test]
fn diagnostic_shows_nowhere_the_backends_tell_nothing() {
    assert_eq!(
        diagnostic(Backends::default(), Language::French),
        None,
        "Windows"
    );
    let backends = Backends {
        idle: Some("MIT-SCREEN-SAVER"),
        ..Backends::default()
    };
    let mut form = SettingsForm::new(built_in(), usage_ping(None, Channel::Zip), Language::French);
    form.show_backends(backends);
    form.go_to(Page::Schedule);
    assert_eq!(form.view().diagnostic, None, "only « Général » shows it");
}

/// « Menu des applications » on each group of « Général », by heading.
fn launchers(form: &SettingsForm) -> Vec<(Option<&'static str>, Option<LauncherView>)> {
    form.view()
        .sections
        .into_iter()
        .map(|section| (section.heading, section.launcher))
        .collect()
}

fn launcher(form: &SettingsForm) -> Option<LauncherView> {
    launchers(form)
        .into_iter()
        .find_map(|(_, launcher)| launcher)
}

#[test]
fn only_a_copy_that_writes_its_own_entry_shows_the_app_menu_under_application() {
    let mut form = form(Language::French);
    assert!(
        launchers(&form)
            .iter()
            .all(|(_, launcher)| launcher.is_none()),
        "no row before the entry is read, nor where the copy writes none"
    );

    form.show_launcher(true);

    let shown: Vec<_> = launchers(&form)
        .into_iter()
        .filter_map(|(heading, launcher)| Some((heading, launcher?)))
        .collect();
    assert_eq!(
        shown,
        [(
            Some("Application"),
            LauncherView {
                title: "Menu des applications",
                description: "Afficher Bientôt dans le menu de votre bureau, \
                              pour l’ouvrir sans chercher le fichier AppImage.",
                name: "Afficher Bientôt dans le menu des applications",
                on: true,
                enabled: true,
                error: None,
            }
        )]
    );
    assert!(form.go_to(Page::Schedule));
    assert_eq!(launcher(&form), None);
}

/// The switch of « Menu des applications »: on, enabled, and its error line.
fn launcher_switch(form: &SettingsForm) -> (bool, bool, Option<&'static str>) {
    let launcher = launcher(form).expect("the row shows");
    (launcher.on, launcher.enabled, launcher.error)
}

#[test]
fn the_app_menu_switch_shows_the_change_and_waits_while_it_runs() {
    let mut form = form(Language::English);
    assert_eq!(form.change_launcher(), None, "no row yet");
    form.show_launcher(true);
    assert_eq!(
        launcher(&form).unwrap().name,
        "Show Bientôt in the app menu"
    );

    assert_eq!(form.change_launcher(), Some(false));
    assert_eq!(launcher_switch(&form), (false, false, None));
    assert_eq!(form.change_launcher(), None, "one change at a time");

    form.finish_launcher(false, true);
    assert_eq!(launcher_switch(&form), (false, true, None));

    assert_eq!(form.change_launcher(), Some(true));
    assert_eq!(launcher_switch(&form), (true, false, None));
    form.finish_launcher(true, true);
    assert_eq!(launcher_switch(&form), (true, true, None));
}

#[test]
fn a_refused_app_menu_change_puts_the_switch_back_and_says_so_until_the_next_one_is_made() {
    let mut form = form(Language::English);
    form.show_launcher(false);
    let failed = Some("The app menu could not be changed. Try again.");

    assert_eq!(form.change_launcher(), Some(true));
    form.finish_launcher(false, false);
    assert_eq!(
        launcher_switch(&form),
        (false, true, failed),
        "back to the menu as read, and switching again tries again"
    );

    assert_eq!(form.change_launcher(), Some(true));
    assert_eq!(launcher_switch(&form), (true, false, None));
    form.finish_launcher(true, true);
    assert_eq!(launcher_switch(&form), (true, true, None));
}

fn startup_switch(form: &SettingsForm) -> (Control, Option<&'static str>) {
    let view = form.view();
    let row = row(&view, Setting::Startup);
    (row.control.clone(), row.status)
}

fn startup_control(on: bool, enabled: bool) -> Control {
    Control::Switch {
        switch: Switch::Startup,
        name: "Démarrer Bientôt avec Windows",
        on,
        enabled,
    }
}

#[test]
fn the_startup_switch_waits_for_the_registration() {
    let mut form = form(Language::French);
    assert_eq!(
        row(&form.view(), Setting::Startup).description,
        "Démarrer Bientôt à l’ouverture de session."
    );
    assert_eq!(startup_switch(&form), (startup_control(false, false), None));
    assert_eq!(form.toggle(Switch::Startup), None);

    form.show_startup(StartupRegistrationState::DisabledByUser);
    assert_eq!(startup_switch(&form), (startup_control(false, false), None));
    assert_eq!(
        startup_apps(&form),
        Some(StartupAppsView {
            message: "Bientôt est désactivé dans les applications de démarrage. \
                      Réactivez-le\u{a0}dans\u{a0}Windows.",
            action: "Applications de démarrage",
            url: "ms-settings:startupapps",
        })
    );
    assert_eq!(form.toggle(Switch::Startup), None);
}

#[test]
fn without_a_page_of_startup_apps_the_startup_row_says_what_the_system_does() {
    let mut form = SettingsForm::new(
        built_in(),
        usage_ping(Some(TODAY), Channel::Store),
        Language::French,
    );

    form.show_startup(StartupRegistrationState::DisabledByUser);
    assert_eq!(
        startup_switch(&form),
        (
            startup_control(false, false),
            Some(
                "Bientôt est désactivé dans les applications de démarrage. \
                 Réactivez-le\u{a0}dans\u{a0}Windows."
            )
        )
    );
    assert_eq!(startup_apps(&form), None);

    form.show_startup(StartupRegistrationState::Enabled);
    form.show_other_copy(true);
    assert_eq!(startup_apps(&form), None);
}

#[test]
fn turning_startup_off_saves_once_windows_settled_on_it() {
    let mut form = form(Language::French);
    let mut port = Port::default();
    form.show_startup(StartupRegistrationState::Enabled);
    assert_eq!(
        startup_switch(&form),
        (
            startup_control(true, true),
            Some("Bientôt démarrera à la prochaine ouverture de session.")
        )
    );

    let pending = form.toggle(Switch::Startup).expect("the switch can change");
    assert_eq!(pending.startup(), Some(false));
    assert_eq!(form.view().status, Some("Enregistrement des paramètres…"));
    assert_eq!(startup_switch(&form).0, startup_control(false, false));
    assert!(port.saved.is_empty());

    form.finish_startup(pending, StartupRegistrationState::Disabled, &mut port);
    assert_eq!(
        startup_switch(&form),
        (
            startup_control(false, true),
            Some("Bientôt ne démarrera pas à l’ouverture de session.")
        )
    );
    assert!(!port.saved[0].start_with_windows);
    assert_eq!(form.view().status, Some("Paramètres enregistrés."));
}

fn repair(form: &SettingsForm) -> Option<StartupRepairView> {
    row(&form.view(), Setting::Startup).repair
}

#[test]
fn an_entry_of_a_moved_appimage_offers_to_repair_it_in_place_of_the_status() {
    for (language, message, action) in [
        (
            Language::French,
            "L’entrée de démarrage pointe vers un autre emplacement. Le fichier a peut-être été \
             déplacé.",
            "Corriger",
        ),
        (
            Language::English,
            "The startup entry points to another location. The file may have been moved.",
            "Fix",
        ),
    ] {
        let mut form = form(language);
        form.show_startup(StartupRegistrationState::RegistrationMoved);
        assert_eq!(repair(&form), Some(StartupRepairView { message, action }));
        assert_eq!(startup_switch(&form).1, None);

        // The Flatpak's entry, which turning the switch on replaces, is no file to repair.
        form.show_startup(StartupRegistrationState::RegistrationMismatch);
        assert_eq!(repair(&form), None);
    }
}

#[test]
fn repairing_the_entry_of_a_moved_appimage_turns_the_switch_on() {
    let mut form = form(Language::French);
    let mut port = Port::default();
    form.show_startup(StartupRegistrationState::RegistrationMoved);
    assert_eq!(startup_switch(&form).0, startup_control(false, true));

    let pending = form.toggle(Switch::Startup).expect("the switch can change");
    assert_eq!(pending.startup(), Some(true));
    assert_eq!(repair(&form), None);

    form.finish_startup(pending, StartupRegistrationState::Enabled, &mut port);
    assert_eq!(
        startup_switch(&form),
        (
            startup_control(true, true),
            Some("Bientôt démarrera à la prochaine ouverture de session.")
        )
    );
    assert_eq!(repair(&form), None);
    assert!(form.current().start_with_windows);
}

#[test]
fn a_startup_change_windows_refused_shows_a_callout_and_retries() {
    for (language, message, retry) in [
        (
            Language::French,
            "Windows n’a pas modifié le démarrage. Vérifiez l’état ci-dessus et réessayez.",
            "Réessayer",
        ),
        (
            Language::English,
            "Windows did not apply the startup change. Check the status above and try again.",
            "Retry",
        ),
    ] {
        let mut form = form(language);
        let mut port = Port::default();
        form.show_startup(StartupRegistrationState::Disabled);
        let pending = form.toggle(Switch::Startup).expect("the switch can change");
        assert_eq!(pending.startup(), Some(true));
        // Windows answered without enabling the task.
        form.finish_startup(pending, StartupRegistrationState::Disabled, &mut port);

        let view = form.view();
        assert_eq!(view.status, None);
        assert_eq!(
            view.sections[0].callouts,
            [CalloutView {
                group: EditGroup::Startup,
                tone: Tone::Error,
                message,
                retry,
            }]
        );
        let row = row(&view, Setting::Startup);
        assert_eq!(
            (row.control.clone(), row.status),
            (
                Control::Switch {
                    switch: Switch::Startup,
                    name: Switch::Startup.name(language),
                    on: false,
                    enabled: true,
                },
                Some(language.text(Key::StartupDisabled))
            )
        );
        assert!(port.saved.is_empty());
        assert!(!form.may_close());
        form.keep_editing();

        let pending = form.retry(EditGroup::Startup).expect("the change failed");
        assert_eq!(pending.startup(), Some(true));
        form.finish_startup(pending, StartupRegistrationState::Enabled, &mut port);
        assert!(form.view().sections[0].callouts.is_empty());
        assert!(
            port.saved.is_empty(),
            "the settings already start with Windows"
        );
        assert!(form.current().start_with_windows);
    }
}

#[test]
fn a_startup_change_only_windows_can_allow_leaves_nothing_to_retry() {
    for (settled, requested) in [
        (StartupRegistrationState::DisabledByUser, true),
        (StartupRegistrationState::DisabledByPolicy, true),
        (StartupRegistrationState::EnabledByPolicy, false),
    ] {
        let mut form = form(Language::French);
        let mut port = Port::default();
        form.show_startup(if requested {
            StartupRegistrationState::Disabled
        } else {
            StartupRegistrationState::Enabled
        });
        let pending = form.toggle(Switch::Startup).expect("the switch can change");
        form.finish_startup(pending, settled, &mut port);

        let view = form.view();
        assert_eq!(view.sections[0].callouts, [], "{settled:?}");
        assert_eq!(form.retry(EditGroup::Startup), None);
        assert!(form.may_close());
        assert_eq!(form.current().start_with_windows, !requested);
        assert_eq!(
            row(&view, Setting::Startup).control,
            Control::Switch {
                switch: Switch::Startup,
                name: Switch::Startup.name(Language::French),
                on: !requested,
                enabled: false,
            }
        );
    }
}

fn startup_apps(form: &SettingsForm) -> Option<StartupAppsView> {
    row(&form.view(), Setting::Startup).startup_apps
}

#[test]
fn another_copy_that_also_starts_shows_under_the_startup_switch() {
    for (language, message, action) in [
        (
            Language::French,
            "Une autre copie de Bientôt démarre aussi avec Windows. Désactivez-la\u{a0}: elle peut \
             s’appeler WorkTime ou Bientôt.",
            "Applications de démarrage",
        ),
        (
            Language::English,
            "Another copy of Bientôt also starts with Windows. Turn it off. It may be listed as \
             WorkTime or Bientôt.",
            "Open Startup apps",
        ),
    ] {
        let mut form = form(language);
        assert_eq!(startup_apps(&form), None);

        for state in [
            StartupRegistrationState::Enabled,
            StartupRegistrationState::EnabledByPolicy,
        ] {
            form.show_startup(state);
            form.show_other_copy(true);
            assert_eq!(
                startup_apps(&form),
                Some(StartupAppsView {
                    message,
                    action,
                    url: "ms-settings:startupapps",
                })
            );
        }

        form.show_other_copy(false);
        assert_eq!(startup_apps(&form), None);
    }
}

#[test]
fn reading_the_registration_again_shows_what_windows_now_does() {
    let mut form = form(Language::French);
    form.show_startup(StartupRegistrationState::DisabledByUser);

    let read = form.startup_read().expect("the switch is settled");
    form.refresh_startup(read, StartupRegistrationState::Enabled, true);
    assert_eq!(
        startup_switch(&form),
        (
            startup_control(true, true),
            Some("Bientôt démarrera à la prochaine ouverture de session.")
        )
    );
    assert_eq!(
        startup_apps(&form).map(|view| view.action),
        Some("Applications de démarrage")
    );
}

#[test]
fn a_read_begun_before_the_switch_changed_is_dropped() {
    let mut form = form(Language::English);
    let mut port = Port::default();
    form.show_startup(StartupRegistrationState::Enabled);
    let stale = form.startup_read().expect("the switch is settled");

    let pending = form.toggle(Switch::Startup).expect("the switch can change");
    assert_eq!(form.startup_read(), None, "the switch waits for Windows");
    form.refresh_startup(stale, StartupRegistrationState::Enabled, true);
    form.finish_startup(pending, StartupRegistrationState::Disabled, &mut port);

    form.refresh_startup(stale, StartupRegistrationState::Enabled, true);
    assert_eq!(form.startup(), Some(StartupRegistrationState::Disabled));
    assert_eq!(startup_apps(&form), None);
}

#[test]
fn turning_startup_off_hides_the_other_copy() {
    let mut form = form(Language::English);
    let mut port = Port::default();
    form.show_startup(StartupRegistrationState::Enabled);
    form.show_other_copy(true);

    let pending = form.toggle(Switch::Startup).expect("the switch can change");
    assert_eq!(startup_apps(&form), None);

    form.show_other_copy(false);
    form.finish_startup(pending, StartupRegistrationState::Disabled, &mut port);
    assert_eq!(startup_apps(&form), None);
}

#[test]
fn the_idle_threshold_is_saved_in_seconds_within_30_seconds_and_30_minutes() {
    let mut form = form(Language::French);
    let mut port = Port::default();

    let pending = form.spin(Field::IdleThreshold, 1);
    run(&mut form, pending, &mut port);
    assert_eq!(form.text(Field::IdleThreshold), "210");
    assert_eq!(
        port.saved[0].built_in_activity.idle_threshold,
        SignedDuration::from_secs(210)
    );
    form.set_text(Field::IdleThreshold, "45");
    let pending = form.spin(Field::IdleThreshold, -1);
    run(&mut form, pending, &mut port);
    assert_eq!(form.text(Field::IdleThreshold), "30");

    form.set_text(Field::IdleThreshold, "1801");
    assert_eq!(form.commit(EditGroup::IdleThreshold), None);
    assert_eq!(
        row(&form.view(), Setting::IdleThreshold).error,
        Some("Saisissez un nombre entier compris dans la plage affichée.")
    );
    form.set_text(Field::IdleThreshold, "2 min");
    assert_eq!(form.commit(EditGroup::IdleThreshold), None);
    assert_eq!(
        row(&form.view(), Setting::IdleThreshold).error,
        Some("Saisissez un nombre entier de secondes.")
    );
    assert_eq!(
        form.current().built_in_activity.idle_threshold,
        SignedDuration::from_secs(30)
    );
}

#[test]
fn the_updates_and_the_usage_signal_switch_off_on_their_own() {
    let mut form = form(Language::French);
    let mut port = Port::default();

    let pending = form.toggle(Switch::Updates);
    run(&mut form, pending, &mut port);
    let pending = form.toggle(Switch::UsagePing);
    run(&mut form, pending, &mut port);

    assert!(!port.saved[0].updates.check_for_updates);
    assert!(port.saved[0].usage_ping);
    assert!(!port.saved[1].updates.check_for_updates);
    assert!(!port.saved[1].usage_ping);
}

#[test]
fn do_not_track_greys_the_signal_off_without_changing_its_setting() {
    let mut form = SettingsForm::new(
        built_in(),
        UsagePingFacts {
            do_not_track: true,
            ..usage_ping(Some(TODAY), Channel::Store)
        },
        Language::English,
    );
    form.toggle_details();

    assert!(form.toggle(Switch::UsagePing).is_none());
    assert_eq!(
        row(&form.view(), Setting::UsagePing),
        &RowView {
            setting: Setting::UsagePing,
            title: "Send an anonymous usage signal",
            description: Language::English.text(Key::SettingsUsagePingDoNotTrackText),
            tone: RowTone::Unavailable,
            link: Some(DO_NOT_TRACK_LINK),
            status: None,
            error: None,
            control: Control::Switch {
                switch: Switch::UsagePing,
                name: "Anonymous usage signal",
                on: false,
                enabled: false,
            },
            details: None,
            startup_apps: None,
            repair: None,
        }
    );
    assert!(form.current().usage_ping);
}

#[test]
fn the_do_not_track_text_names_its_link_once() {
    for language in [Language::French, Language::English] {
        let text = language.text(Key::SettingsUsagePingDoNotTrackText);
        assert_eq!(text.matches(DO_NOT_TRACK_LINK.label).count(), 1, "{text}");
    }
}

#[test]
fn the_zip_build_greys_the_updates_and_links_to_github() {
    let mut form = SettingsForm::new(
        built_in(),
        usage_ping(None, Channel::Zip),
        Language::English,
    );

    assert!(form.toggle(Switch::Updates).is_none());
    assert_eq!(
        row(&form.view(), Setting::Updates),
        &RowView {
            setting: Setting::Updates,
            title: "Check for updates",
            description: "The ZIP version doesn’t check for updates. Get new versions from GitHub.",
            tone: RowTone::Unavailable,
            link: Some(Link {
                label: "GitHub",
                url: "https://github.com/Thanaen/Bientot/releases",
            }),
            status: None,
            error: None,
            control: Control::Switch {
                switch: Switch::Updates,
                name: "Check for updates",
                on: false,
                enabled: false,
            },
            details: None,
            startup_apps: None,
            repair: None,
        }
    );
    assert!(form.current().updates.check_for_updates);
}

#[test]
fn the_zip_build_says_so_in_french() {
    let form = SettingsForm::new(built_in(), usage_ping(None, Channel::Zip), Language::French);

    assert_eq!(
        row(&form.view(), Setting::Updates).description,
        "La version ZIP ne recherche pas les mises à jour. Téléchargez les nouvelles versions \
         sur GitHub."
    );
}

#[test]
fn the_installed_build_checks_downloads_and_says_so() {
    let mut form = SettingsForm::new(
        built_in(),
        usage_ping(None, Channel::Direct),
        Language::English,
    );

    let updates = row(&form.view(), Setting::Updates).clone();
    assert_eq!(updates.tone, RowTone::Normal);
    assert_eq!(
        updates.description,
        "Downloads any new version once a day. It installs the next time Bientôt starts."
    );
    assert!(form.toggle(Switch::Updates).is_some());
}

#[test]
fn the_flatpak_has_no_update_row() {
    let form = SettingsForm::new(
        built_in(),
        usage_ping(None, Channel::Flatpak),
        Language::English,
    );

    let connections: Vec<Setting> = form
        .view()
        .sections
        .iter()
        .flat_map(|section| &section.rows)
        .map(|row| row.setting)
        .filter(|setting| matches!(setting, Setting::Updates | Setting::UsagePing))
        .collect();
    assert_eq!(connections, [Setting::UsagePing]);
}

#[test]
fn the_appimage_checks_downloads_and_says_so_as_the_installed_build() {
    let form = SettingsForm::new(
        built_in(),
        usage_ping(None, Channel::AppImage),
        Language::English,
    );

    assert_eq!(
        row(&form.view(), Setting::Updates).description,
        "Downloads any new version once a day. It installs the next time Bientôt starts."
    );
}

/// The signal's details on a Linux build that runs on KDE Plasma under X11.
fn linux_details(channel: Channel, language: Language) -> (String, String) {
    let facts = UsagePingFacts {
        build: Build::new("1.0.300", channel)
            .unwrap()
            .on_desktop(LinuxDesktop {
                desktop: Desktop::Kde,
                session: Session::X11,
            }),
        ..usage_ping(Some(TODAY), channel)
    };
    let mut form = SettingsForm::new(built_in(), facts, language);
    form.toggle_details();
    match details(&form).shown {
        Some(PingDetails::On { body, fields, .. }) => (body, fields),
        shown => panic!("the signal is on: {shown:?}"),
    }
}

#[test]
fn a_linux_signal_shows_its_desktop_and_session_and_says_what_they_are() {
    assert_eq!(
        linux_details(Channel::AppImage, Language::English),
        (
            "{\n  \"version\": \"1.0.300\",\n  \"channel\": \"appimage\",\n  \
             \"first_this_month\": false,\n  \"desktop\": \"kde\",\n  \"session\": \"x11\"\n}"
                .to_owned(),
            "That’s everything that gets sent. “channel” says where you installed Bientôt (here, \
             the AppImage) and “first_this_month” is true for the first signal of the month. \
             “desktop” and “session” say which kind of desktop and display Bientôt runs on \
             (“other” for a desktop not on the list)."
                .to_owned()
        )
    );
    assert_eq!(
        linux_details(Channel::Flatpak, Language::French).1,
        "C’est tout ce qui est envoyé. «\u{a0}channel\u{a0}» indique où vous avez installé \
         Bientôt (ici, Flathub) et «\u{a0}first_this_month\u{a0}» vaut true pour le premier \
         envoi du mois. «\u{a0}desktop\u{a0}» et «\u{a0}session\u{a0}» indiquent votre type de \
         bureau et d’affichage, «\u{a0}other\u{a0}» désignant un bureau hors de la liste."
    );
}

fn details(form: &SettingsForm) -> Details {
    row(&form.view(), Setting::UsagePing)
        .details
        .clone()
        .expect("the usage signal has details")
}

#[test]
fn see_what_is_sent_shows_the_next_signal_and_the_last_send() {
    let mut form = form(Language::French);
    assert_eq!(
        details(&form),
        Details {
            label: "Voir ce qui est envoyé",
            shown: None,
        }
    );

    form.toggle_details();

    assert_eq!(
        details(&form).shown,
        Some(PingDetails::On {
            body: "{\n  \"version\": \"1.0.0\",\n  \"channel\": \"store\",\n  \
                   \"first_this_month\": false\n}"
                .to_owned(),
            fields: "C’est tout ce qui est envoyé. «\u{a0}channel\u{a0}» indique où vous avez \
                     installé Bientôt (ici, le Microsoft\u{a0}Store) et «\u{a0}first_this_month\u{a0}» \
                     vaut true pour le premier envoi du mois."
                .to_owned(),
            server: "Le serveur ne garde rien et transmet ce signal à PostHog, hébergé dans \
                     l’Union européenne, sans votre adresse IP ni rien qui permette de vous \
                     reconnaître.",
            last_sent: "Dernier envoi\u{a0}: aujourd’hui".to_owned(),
        })
    );
    let mut port = Port::default();
    let pending = form.toggle(Switch::UsagePing);
    run(&mut form, pending, &mut port);
    assert_eq!(
        details(&form).shown,
        Some(PingDetails::Off(
            "Désactivé\u{a0}: Bientôt n’envoie aucun signal."
        ))
    );
    form.toggle_details();
    assert_eq!(details(&form).shown, None);
}

#[test]
fn the_last_send_reads_never_yesterday_or_its_date() {
    let shown = |last_sent: Option<Date>, channel: Channel, language: Language| {
        let mut form = SettingsForm::new(built_in(), usage_ping(last_sent, channel), language);
        form.toggle_details();
        match details(&form).shown {
            Some(PingDetails::On {
                body, last_sent, ..
            }) => (body.contains("\"first_this_month\": true"), last_sent),
            shown => panic!("the signal is on: {shown:?}"),
        }
    };

    assert_eq!(
        shown(None, Channel::Store, Language::French),
        (true, "Dernier envoi\u{a0}: jamais".to_owned())
    );
    assert_eq!(
        shown(
            Some(jiff::civil::date(2026, 10, 12)),
            Channel::Store,
            Language::French
        ),
        (false, "Dernier envoi\u{a0}: hier".to_owned())
    );
    assert_eq!(
        shown(
            Some(jiff::civil::date(2026, 9, 30)),
            Channel::Store,
            Language::French
        ),
        (true, "Dernier envoi\u{a0}: 30\u{a0}septembre".to_owned())
    );
    assert_eq!(
        shown(
            Some(jiff::civil::date(2026, 9, 30)),
            Channel::Zip,
            Language::English
        ),
        (true, "Last sent: September\u{a0}30".to_owned())
    );

    let mut form = SettingsForm::new(
        built_in(),
        usage_ping(None, Channel::Zip),
        Language::English,
    );
    form.toggle_details();
    let Some(PingDetails::On { body, fields, .. }) = details(&form).shown else {
        panic!("the signal is on");
    };
    assert!(body.contains("\"channel\": \"zip\""), "{body}");
    assert_eq!(
        fields,
        "That’s everything that gets sent. “channel” says where you installed Bientôt (here, the ZIP \
         download) and “first_this_month” is true for the first signal of the month."
    );
}

#[test]
fn settings_naming_activitywatch_offer_the_built_in_detection_on_general() {
    let settings = Settings {
        activity_source: Some(ActivitySourceKind::ActivityWatch),
        ..Settings::default()
    };
    let mut form = SettingsForm::new(settings, usage_ping(None, Channel::Store), Language::French);
    let mut port = Port::default();

    assert_eq!(
        form.view().source,
        Some(SourceCallout {
            title: "ActivityWatch n’est plus pris en charge",
            message: "Bientôt détecte désormais l’activité lui-même. Passez à la détection \
                      intégrée pour que votre temps continue d’être compté.",
            action: "Utiliser la détection intégrée",
            failure: None,
        })
    );
    assert_eq!(
        Page::ALL.map(|page| form.warns(page)),
        [true, false, false, false]
    );
    assert!(form.go_to(Page::Schedule));
    assert_eq!(form.view().source, None);
    assert!(form.go_to(Page::General));

    port.fail = true;
    let pending = form.use_built_in();
    run(&mut form, pending, &mut port);
    let failure = form.view().source.unwrap().failure.unwrap();
    assert_eq!(
        failure.message,
        "Impossible de passer à la détection intégrée. Vérifiez l’accès au disque et réessayez."
    );

    port.fail = false;
    let pending = form.retry(failure.group);
    run(&mut form, pending, &mut port);
    assert_eq!(
        port.saved[0].activity_source,
        Some(ActivitySourceKind::BuiltIn)
    );
    assert_eq!(form.view().source, None);
    assert!(!form.warns(Page::General));
}

#[test]
fn settings_without_a_source_name_activitywatch() {
    let form = SettingsForm::new(
        Settings::default(),
        usage_ping(None, Channel::Store),
        Language::English,
    );
    assert_eq!(
        form.view().source.map(|callout| callout.title),
        Some("ActivityWatch is no longer supported")
    );
}

#[test]
fn the_file_is_the_last_navigation_item() {
    let mut form = form(Language::French);

    assert!(form.go_to(Page::Json));

    assert_eq!(Page::Json.label(Language::French), "settings.json");
    assert_eq!(Page::Json.icon(), "braces");
    let view = form.view();
    assert_eq!(view.title, "settings.json");
    assert!(view.sections.is_empty());
    assert_eq!(view.source, None);
}

#[test]
fn a_language_is_saved_for_the_next_start() {
    let mut form = form(Language::French);
    let mut port = Port::default();

    let pending = form.choose_language(LanguageChoice::English);
    run(&mut form, pending, &mut port);

    assert_eq!(port.saved[0].language_override.as_deref(), Some("en-US"));
    assert_eq!(form.choose_language(LanguageChoice::English), None);
    let pending = form.choose_language(LanguageChoice::System);
    run(&mut form, pending, &mut port);
    assert_eq!(port.saved[1].language_override, None);
    assert_eq!(
        row(&form.view(), Setting::Language).control,
        Control::Language {
            name: "Langue de l’application",
            value: LanguageChoice::System,
        }
    );
}

#[test]
fn a_target_out_of_range_shows_its_message_under_its_field() {
    for (language, message) in [
        (
            Language::French,
            "Saisissez une durée comprise entre 0:01 et 24:00.",
        ),
        (Language::English, "Enter a duration from 0:01 to 24:00."),
    ] {
        let mut form = on_page(Page::Schedule, language);
        form.set_text(Field::Target, "25:00");

        assert_eq!(form.commit(EditGroup::Targets), None);

        let view = form.view();
        assert_eq!(view.status, None);
        let target = row(&view, Setting::Target);
        assert_eq!(target.error, Some(message));
        assert_eq!(
            target.control,
            Control::Text {
                field: Field::Target,
                invalid: true,
                enabled: true,
            }
        );
        assert_eq!(row(&view, Setting::Minimum).error, None);
    }
}

#[test]
fn a_minimum_above_the_target_is_refused_under_the_minimum() {
    let mut form = on_page(Page::Schedule, Language::French);
    let mut port = Port::default();
    form.set_text(Field::Minimum, "8:00");

    assert_eq!(form.commit(EditGroup::Targets), None);
    assert_eq!(
        row(&form.view(), Setting::Minimum).error,
        Some("L’objectif minimum doit être positif et ne pas dépasser l’objectif quotidien.")
    );
    assert_eq!(row(&form.view(), Setting::Target).error, None);

    form.set_text(Field::Target, "8:30");
    let pending = form.commit(EditGroup::Targets);
    run(&mut form, pending, &mut port);
    assert_eq!(
        port.saved[0].nominal_daily_target,
        SignedDuration::from_mins(510)
    );
    assert_eq!(
        port.saved[0].minimum_effective_target,
        SignedDuration::from_mins(480)
    );
    assert_eq!(form.view().status, Some("Paramètres enregistrés."));
}

#[test]
fn a_lunch_ending_before_it_starts_is_refused_on_the_lunch_row() {
    let mut form = on_page(Page::Schedule, Language::English);
    form.time_mut(Clock::LunchEnd)
        .step(crate::adjust::TimePart::Hours, -3);

    assert_eq!(form.commit(EditGroup::DayTimes), None);

    let view = form.view();
    assert_eq!(
        row(&view, Setting::Lunch).error,
        Some("Lunch must end after it starts.")
    );
    assert_eq!(
        row(&view, Setting::Lunch).control,
        Control::lunch(Language::English, true)
    );
}

#[test]
fn a_save_shows_saving_until_it_runs() {
    let mut form = on_page(Page::Schedule, Language::French);
    form.set_text(Field::Target, "7:24");

    let pending = form.commit(EditGroup::Targets);

    let view = form.view();
    assert_eq!(view.status, Some("Enregistrement des paramètres…"));
    assert!(view.saving);
    assert!(form.is_saving());
    run(&mut form, pending, &mut Port::default());
    assert_eq!(form.view().status, Some("Paramètres enregistrés."));
    assert_eq!(
        form.current().nominal_daily_target,
        SignedDuration::from_mins(444)
    );
}

#[test]
fn a_failed_save_shows_a_callout_under_its_group_until_retried() {
    for (language, message, retry) in [
        (
            Language::French,
            "Impossible d’enregistrer les paramètres. Vérifiez l’accès au disque et réessayez.",
            "Réessayer",
        ),
        (
            Language::English,
            "Settings could not be saved. Check disk access and try again.",
            "Retry",
        ),
    ] {
        let mut form = on_page(Page::Schedule, language);
        let mut port = Port {
            fail: true,
            ..Port::default()
        };
        form.time_mut(Clock::Departure)
            .step(crate::adjust::TimePart::Hours, 1);
        let pending = form.commit(EditGroup::DayTimes);
        run(&mut form, pending, &mut port);

        let view = form.view();
        assert_eq!(view.status, None);
        assert!(view.sections[0].callouts.is_empty());
        assert_eq!(
            view.sections[1].callouts,
            [CalloutView {
                group: EditGroup::DayTimes,
                tone: Tone::Error,
                message,
                retry,
            }]
        );

        port.fail = false;
        let pending = form.retry(EditGroup::DayTimes);
        run(&mut form, pending, &mut port);
        assert!(form.view().sections[1].callouts.is_empty());
        assert_eq!(
            port.saved[0].preferred_latest_departure,
            jiff::civil::time(19, 30, 0, 0)
        );
    }
}

#[test]
fn a_day_left_to_recalculate_shows_a_warning_with_retry() {
    let mut form = on_page(Page::Accounting, Language::French);
    let mut port = Port {
        stale: true,
        ..Port::default()
    };

    let pending = form.toggle(Switch::Credit);
    run(&mut form, pending, &mut port);

    assert_eq!(
        form.view().sections[0].callouts,
        [CalloutView {
            group: EditGroup::Credit,
            tone: Tone::Warning,
            message: "Réglages enregistrés. Actualisez pour mettre à jour votre journée.",
            retry: "Réessayer",
        }]
    );
    port.stale = false;
    let pending = form.retry(EditGroup::Credit);
    run(&mut form, pending, &mut port);
    assert!(form.view().sections[0].callouts.is_empty());
    assert_eq!(port.saved.len(), 1);
}

#[test]
fn debt_follows_weekly_credit_and_its_limit_follows_debt() {
    let mut form = on_page(Page::Accounting, Language::French);
    let mut port = Port::default();
    let view = form.view();
    assert_eq!(
        titles(&view),
        [(
            None,
            vec![
                "Crédit hebdomadaire",
                "Dette hebdomadaire",
                "Limite de dette",
                "Vérification des verrouillages longs"
            ]
        )]
    );
    assert_eq!(row(&view, Setting::Debt).tone, RowTone::Normal);
    assert_eq!(row(&view, Setting::DebtLimit).tone, RowTone::Disabled);
    assert_eq!(
        Field::DebtLimit.placeholder(Language::French),
        "Aucune limite"
    );
    assert_eq!(Field::DebtLimit.placeholder(Language::English), "No limit");

    let pending = form.toggle(Switch::Debt);
    run(&mut form, pending, &mut port);
    assert_eq!(row(&form.view(), Setting::DebtLimit).tone, RowTone::Normal);
    form.set_text(Field::DebtLimit, "2:30");
    let pending = form.commit(EditGroup::Debt);
    run(&mut form, pending, &mut port);
    assert_eq!(
        port.saved[1].maximum_weekly_debt,
        Some(SignedDuration::from_mins(150))
    );

    let pending = form.toggle(Switch::Credit);
    run(&mut form, pending, &mut port);
    let view = form.view();
    assert_eq!(row(&view, Setting::Debt).tone, RowTone::Disabled);
    assert_eq!(row(&view, Setting::DebtLimit).tone, RowTone::Disabled);
    assert_eq!(
        row(&view, Setting::Debt).control,
        Control::Switch {
            switch: Switch::Debt,
            name: "Dette hebdomadaire",
            on: true,
            enabled: false,
        }
    );
    assert_eq!(form.toggle(Switch::Debt), None);
}

#[test]
fn a_debt_limit_that_is_not_a_duration_is_refused() {
    let mut form = on_page(Page::Accounting, Language::English);
    form.toggle(Switch::Debt);
    form.set_text(Field::DebtLimit, "2h");

    assert_eq!(form.commit(EditGroup::Debt), None);
    assert_eq!(
        row(&form.view(), Setting::DebtLimit).error,
        Some("Use the H:mm format.")
    );
}

#[test]
fn a_lead_time_is_enabled_with_its_rule() {
    let mut form = on_page(Page::Notifications, Language::French);
    let mut port = Port::default();
    let view = form.view();
    assert_eq!(
        row(&view, Setting::Completion).description,
        "Prévenir ce nombre de minutes avant d’atteindre l’objectif."
    );
    assert_eq!(
        row(&view, Setting::DepartureNotification).description,
        "Prévenir ce nombre de minutes avant l’heure limite de départ."
    );
    assert_eq!(
        row(&view, Setting::DayComplete).description,
        "Prévenir lorsque l’objectif quotidien est atteint."
    );
    assert_eq!(
        row(&view, Setting::Completion).control,
        Control::Rule {
            field: Field::CompletionLead,
            unit: "min",
            invalid: false,
            switch: Switch::Completion,
            name: "Notification d’approche de l’objectif quotidien",
            on: true,
        }
    );
    assert!(form.is_field_enabled(Field::CompletionLead));

    let pending = form.toggle(Switch::Completion);
    run(&mut form, pending, &mut port);
    assert!(!form.is_field_enabled(Field::CompletionLead));
    assert_eq!(form.spin(Field::CompletionLead, 1), None);
    assert_eq!(
        port.saved[0].notifications.completion_approach,
        NotificationRule::new(false, SignedDuration::from_mins(15))
    );
}

#[test]
fn spin_buttons_step_by_the_dotnet_change_within_the_range() {
    let mut form = form(Language::French);
    let mut port = Port::default();

    let pending = form.spin(Field::Margin, 1);
    run(&mut form, pending, &mut port);
    assert_eq!(form.text(Field::Margin), "20");
    let pending = form.spin(Field::LongLock, -1);
    run(&mut form, pending, &mut port);
    assert_eq!(form.text(Field::LongLock), "75");
    form.set_text(Field::DepartureLead, "3");
    let pending = form.spin(Field::DepartureLead, -1);
    run(&mut form, pending, &mut port);
    assert_eq!(form.text(Field::DepartureLead), "0");
    form.set_text(Field::Margin, "abc");
    let pending = form.spin(Field::Margin, 1);
    run(&mut form, pending, &mut port);
    assert_eq!(form.text(Field::Margin), "0");
    assert_eq!(form.spin(Field::Target, 1), None);

    assert_eq!(form.current().orange_warning_margin, SignedDuration::ZERO);
    assert_eq!(
        form.current().long_lock_review_threshold,
        SignedDuration::from_mins(75)
    );
}

#[test]
fn a_number_that_is_not_whole_is_refused() {
    let mut form = on_page(Page::Schedule, Language::French);
    form.set_text(Field::Margin, "7,5");

    assert_eq!(form.commit(EditGroup::Margin), None);
    assert_eq!(
        row(&form.view(), Setting::Margin).error,
        Some("Saisissez un nombre entier de minutes.")
    );
    form.set_text(Field::Margin, "2000");
    assert_eq!(form.commit(EditGroup::Margin), None);
    assert_eq!(
        row(&form.view(), Setting::Margin).error,
        Some("Saisissez un nombre entier compris dans la plage affichée.")
    );
}

#[test]
fn leaving_with_an_invalid_draft_asks_first() {
    let mut form = on_page(Page::Schedule, Language::French);
    form.set_text(Field::Target, "25:00");
    form.commit(EditGroup::Targets);

    assert!(!form.may_close());
    assert_eq!(
        form.dialog(),
        Some(DialogView {
            title: "Paramètres non enregistrés",
            message: "Certains paramètres sont invalides ou n’ont pas pu être enregistrés. Continuez la modification ou ignorez ces changements.",
            discard: "Ignorer les changements",
            keep_editing: "Continuer la modification",
        })
    );
    form.keep_editing();
    assert_eq!(form.dialog(), None);

    assert!(!form.go_to(Page::Notifications));
    assert_eq!(form.page(), Page::Schedule);
    assert_eq!(form.discard(), Some(Leaving::Page(Page::Notifications)));
    assert_eq!(form.page(), Page::Notifications);
    assert_eq!(form.text(Field::Target), "7:00");
    assert_eq!(form.dialog(), None);
    assert!(form.may_close());
}

#[test]
fn the_dialog_holds_its_page_while_the_window_behind_it_is_ignored() {
    let mut form = on_page(Page::Schedule, Language::French);
    form.set_text(Field::Target, "25:00");
    form.commit(EditGroup::Targets);
    assert!(!form.go_to(Page::Notifications));
    let credit = form.is_on(Switch::Credit);

    assert!(!form.go_to(Page::General));
    assert_eq!(form.toggle(Switch::Credit), None);
    assert_eq!(form.spin(Field::Margin, 1), None);
    assert_eq!(form.choose_language(LanguageChoice::English), None);
    assert_eq!(form.commit(EditGroup::Margin), None);
    assert_eq!(form.retry(EditGroup::Targets), None);

    assert_eq!(form.page(), Page::Schedule);
    assert_eq!(form.is_on(Switch::Credit), credit);
    assert_eq!(form.language(), LanguageChoice::System);
    assert_eq!(form.current(), &built_in());
    assert_eq!(form.use_built_in(), None);
    assert_eq!(form.discard(), Some(Leaving::Page(Page::Notifications)));
    assert_eq!(form.page(), Page::Notifications);
}

#[test]
fn closing_while_the_dialog_holds_a_page_closes_after_discarding() {
    let mut form = on_page(Page::Schedule, Language::French);
    form.set_text(Field::Target, "25:00");
    form.commit(EditGroup::Targets);
    assert!(!form.go_to(Page::Notifications));

    assert!(!form.may_close());
    assert_eq!(form.discard(), Some(Leaving::Window));
}

#[test]
fn the_dialog_reads_in_english_and_discards_only_the_unsaved_groups() {
    let mut form = on_page(Page::Schedule, Language::English);
    let mut port = Port::default();
    form.set_text(Field::Margin, "30");
    let pending = form.commit(EditGroup::Margin);
    form.set_text(Field::Target, "0:00");
    form.commit(EditGroup::Targets);

    assert!(!form.may_close());
    assert_eq!(
        form.dialog(),
        Some(DialogView {
            title: "Unsaved settings",
            message: "Some settings are invalid or could not be saved. Keep editing, or discard those changes.",
            discard: "Discard unsaved changes",
            keep_editing: "Keep editing",
        })
    );
    assert_eq!(form.discard(), Some(Leaving::Window));
    assert_eq!(form.text(Field::Target), "7:00");
    assert_eq!(form.text(Field::Margin), "30");
    run(&mut form, pending, &mut port);
    assert_eq!(
        form.current().orange_warning_margin,
        SignedDuration::from_mins(30)
    );
}
