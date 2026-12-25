//! The events of the diagnostic log. The app logs only a [`DiagnosticEvent`], and the export
//! keeps every one of them by name, so an event added here reaches the archive.

macro_rules! diagnostic_events {
    ($($(#[$meta:meta])* $variant:ident = $name:literal,)+) => {
        /// An event the app writes to the diagnostic log, by its name there.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum DiagnosticEvent {
            $($(#[$meta])* $variant,)+
        }

        impl DiagnosticEvent {
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name),+
                }
            }
        }
    };
}

diagnostic_events! {
    // The .NET app's events.
    NotificationActivated = "notification.activated",
    /// Logged by the .NET app only, whose logs the export still reads.
    NotificationSmokeRegistered = "notification.smoke_registered",
    /// Logged by the .NET app only, whose logs the export still reads.
    NotificationSmokeAccepted = "notification.smoke_accepted",
    NotificationFailed = "notification.failed",
    /// Logged by the .NET app only, whose logs the export still reads.
    NotificationSmokeFailed = "notification.smoke_failed",
    NotificationRegistrationFailed = "notification.registration_failed",
    TrackingRefreshFailed = "tracking_refresh.failed",
    TrayCommandFailed = "tray_command.failed",
    WindowCommandFailed = "window_command.failed",
    PeriodicRefreshFailed = "periodic_refresh.failed",
    LifecycleCurrentProbeUnavailable = "lifecycle.current_probe_unavailable",
    PowerHistoryRecoveryUnavailable = "power_history.recovery_unavailable",
    SessionHistoryRecoveryUnavailable = "session_history.recovery_unavailable",
    UpdateCheckFailed = "update_check.failed",
    UpdateCheckUnavailable = "update_check.unavailable",
    StartupTrayReady = "startup.tray_ready",
    FlyoutOpenFailed = "flyout.open_failed",
    WeekOpenFailed = "week.open_failed",
    WeekReadFailed = "week.read_failed",
    SettingsOpenFailed = "settings.open_failed",
    SettingsSaveFailed = "settings.save_failed",
    AdjustmentOpenFailed = "adjustment.open_failed",
    AppStateReadFailed = "app_state.read_failed",
    LifecycleRecordFailed = "lifecycle.record_failed",
    ImportApplyFailed = "import.apply_failed",
    TrayCreateFailed = "tray.create_failed",
    TrayUpdateFailed = "tray.update_failed",
    LauncherEntryFailed = "launcher_entry.failed",
    LifecycleWatchFailed = "lifecycle.watch_failed",
    // The events only this app logs.
    ActivitySamplingFailed = "activity_sampling.failed",
    AdjustmentFailed = "adjustment.failed",
    AppStateSaveFailed = "app_state.save_failed",
    AutomaticCountFailed = "automatic_count.failed",
    HistoryCommandFailed = "history_command.failed",
    ShutdownRefreshFailed = "shutdown_refresh.failed",
    DataMigrationMoved = "data_migration.moved",
    DataMigrationBothPresent = "data_migration.both_present",
    DataMigrationFailed = "data_migration.failed",
    UsagePingSent = "usage_ping.sent",
    UsagePingFailed = "usage_ping.failed",
    InstanceRedirected = "instance.redirected",
    InstanceStaleSocketKept = "instance.stale_socket_kept",
    InstanceListenFailed = "instance.listen_failed",
    InstanceAcceptFailed = "instance.accept_failed",
    GraphicsFailed = "graphics.failed",
    TrayBackend = "tray.backend",
    TrayHost = "tray.host",
    IdleBackend = "idle.backend",
    IdleBackendChanged = "idle.backend_changed",
    IdleInhibitorBlind = "idle.inhibitor_blind",
    LifecycleLockReporting = "lifecycle.lock_reporting",
    PluginsStateUnreadable = "plugins.state_unreadable",
    PluginsSafeMode = "plugins.safe_mode",
    PluginsResumed = "plugins.resumed",
    PluginsNoThread = "plugins.no_thread",
    PluginsStaysOff = "plugins.stays_off",
    PluginsRevocationsUnavailable = "plugins.revocations.unavailable",
    PluginsFailed = "plugins.failed",
}

impl DiagnosticEvent {
    /// The event named `name` in a log record, if the app knows it.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|event| event.name() == name)
    }
}
