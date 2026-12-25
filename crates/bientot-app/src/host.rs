//! The day the shell shows, from a demo or from the user's data, and what keeps it current:
//! the 30 s refresh, the built-in source's sampling, F5 and the tracking actions. It shows the
//! day in the tray, and runs what the tray's menu offers.

use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use bientot_core::diagnostics::{
    DiagnosticEvent, DiagnosticInitializationState, DiagnosticLogLevel, DiagnosticRuntimeSnapshot,
    DiagnosticSnapshot, DiagnosticValue, create_snapshot,
};
use bientot_domain::accounting::{AdjustmentId, TrackingState};
use bientot_domain::adjustments::{ManualAdjustment, ManualClassification};
use bientot_domain::configuration::{AppointmentProposal, DismissedProposal, Settings};
use bientot_domain::intervals::UtcInterval;
use bientot_domain::sources::{ActivitySourceKind, IdleStateTracker};
use bientot_domain::time::{LocalWorkday, TimeZoneProvider, WorkdayCalendar};
use bientot_platform::tray::{self, Tray, TrayEvent, TrayHost, TrayIcon, TrayState};
use bientot_store::data_directory::DataDirectory;
use bientot_store::settings::SaveSettingsError;
use futures::StreamExt as _;
use gpui::{App, Global};
use jiff::Timestamp;
use jiff::civil::Date;

use crate::adjust::window::Opener;
use crate::adjust::{Editable, Seed, Target};
use crate::adjust_view;
use crate::demo::DemoHost;
use crate::flyout::{
    AdjustTime, Alerts, CountAutomatically, CountUnrecorded, DeclareTime, DismissWindowModeNotice,
    ExportDiagnostics, FinishDay, HideCount, HideTrustOffer, OpenGeneralSettings, OpenSettings,
    OpenSettingsJson, OpenWeek, Quit, Refresh, ResolveReview, ShowIconHelp, ShowUnrecorded,
    TogglePause, UndoCount, UndoNotice, UseBuiltInDetection,
};
use crate::live::{Announcement, LiveHost, Tracking, TrackingCommand};
use crate::platform::{BackendNotes, Backends, NO_BACKEND, TrayEvents};
use crate::settings::Page;
use crate::strings::{Key, Language};
use crate::time_text::minutes_text;
use crate::tray_art::{self, Taskbar};
use crate::tray_model::{self, MenuCommand, MenuEntry, MenuState, ReviewCommand};
use crate::week::{Recorded, WeekCommand, WeekTimeline};
use crate::widgets::Notice;
use crate::workday::{self, DayView, SourceHint};
use crate::{settings_view, shell, week_view};

/// The period of `PeriodicRefreshService` in `App.xaml.cs`.
const REFRESH_INTERVAL: Duration = Duration::from_secs(30);

pub enum Source {
    Demo(Box<DemoHost>),
    Live(Box<LiveHost<'static>>),
}

pub struct Today {
    source: Source,
    language: Language,
    view: DayView,
    tracking: TrackingState,
    /// The last refresh recalculated the week, see [`Self::recalculated`].
    recalculated: bool,
    /// What went wrong while WorkTime started, until a flyout told it.
    announcements: Vec<Announcement>,
    refresh_failed: bool,
}

impl Global for Today {}

impl Today {
    /// Refreshes `source` once to have a day to show.
    pub fn open(mut source: Source, language: Language) -> anyhow::Result<Self> {
        let (view, tracking, recalculated, announcements, refresh_failed) = match &mut source {
            Source::Demo(host) => (
                host.refresh(language)?,
                TrackingState::Running,
                true,
                Vec::new(),
                false,
            ),
            Source::Live(host) => {
                host.refresh();
                (
                    host.view(language),
                    host.tracking(),
                    host.recalculated(),
                    host.announcements().to_vec(),
                    host.refresh_failed(),
                )
            }
        };
        Ok(Self {
            source,
            language,
            view,
            tracking,
            recalculated,
            announcements,
            refresh_failed,
        })
    }

    /// What a flyout that opens now tells besides the answer to an action. What went wrong
    /// while WorkTime started is told until a flyout [`announced`](Self::announced) it.
    pub fn opening_alerts(&self) -> Alerts {
        Alerts {
            announcements: self
                .announcements
                .iter()
                .map(|announcement| announcement.notice(self.language))
                .collect(),
            refresh_failure: self.refresh_failure(),
        }
    }

    /// A flyout opened on the [`opening_alerts`](Self::opening_alerts): the next ones tell
    /// nothing of the start.
    pub fn announced(&mut self) {
        self.announcements.clear();
    }

    /// The notice of the last refresh, while it failed.
    pub fn refresh_failure(&self) -> Option<Notice> {
        self.refresh_failed
            .then(|| Notice::refresh_pending(self.language.text(Key::PeriodicRefreshErrorMessage)))
    }

    pub fn view(&self) -> &DayView {
        &self.view
    }

    /// The tracking state, on a working day or not by the calendar now, as `App.xaml.cs`
    /// reads it at every refresh: a published summary can be a day old when the source fails.
    pub fn tracking(&self) -> Tracking {
        Tracking::new(self.tracking, self.workday().is_working_day())
    }

    /// Today's workday by the calendar now.
    fn workday(&self) -> LocalWorkday {
        WorkdayCalendar::new(self.zones()).workday(match &self.source {
            Source::Demo(host) => host.now(),
            Source::Live(host) => host.now(),
        })
    }

    fn zones(&self) -> &dyn TimeZoneProvider {
        match &self.source {
            Source::Demo(host) => host.zones(),
            Source::Live(host) => host.zones(),
        }
    }

    /// The tray menu of the day. A demo has no review nor latest adjustment.
    pub fn menu(&self) -> Vec<MenuEntry> {
        let reviews = match &self.source {
            Source::Live(host) => host.closed_reviews(),
            Source::Demo(_) => Vec::new(),
        };
        tray_model::menu(
            &MenuState {
                tracking: self.tracking(),
                reviews,
                has_latest_adjustment: self.latest_correction().is_some(),
            },
            self.language,
        )
    }

    pub fn live(&mut self) -> Option<&mut LiveHost<'static>> {
        match &mut self.source {
            Source::Live(host) => Some(host.as_mut()),
            Source::Demo(_) => None,
        }
    }

    /// Runs `change` on the user's data, if this is not a demo, then reads the day again.
    pub fn with_live(&mut self, change: impl FnOnce(&mut LiveHost<'static>)) {
        if let Some(host) = self.live() {
            change(host);
        }
        self.read_live();
    }

    pub fn refresh(&mut self) {
        match &mut self.source {
            Source::Demo(host) => {
                let refreshed = host.refresh(self.language);
                self.recalculated = refreshed.is_ok();
                self.refresh_failed = refreshed.is_err();
                if let Ok(view) = refreshed {
                    self.view = view;
                }
            }
            Source::Live(host) => host.refresh(),
        }
        self.read_live();
    }

    pub fn settings(&self) -> &Settings {
        match &self.source {
            Source::Demo(host) => host.settings(),
            Source::Live(host) => host.settings(),
        }
    }

    /// The `settings.json` in use. A demo keeps its settings in memory.
    pub fn settings_file(&self) -> Option<&Path> {
        match &self.source {
            Source::Demo(_) => None,
            Source::Live(host) => Some(host.settings_file()),
        }
    }

    /// The folder of the user's data. A demo has none to export or import into.
    pub fn data_directory(&self) -> Option<&DataDirectory> {
        match &self.source {
            Source::Demo(_) => None,
            Source::Live(host) => Some(host.data_directory()),
        }
    }

    /// The local date, and that of the last usage signal sent. A demo never sends one.
    pub fn usage_ping_dates(&self) -> (Date, Option<Date>) {
        match &self.source {
            Source::Demo(host) => (host.today(), None),
            Source::Live(host) => (host.today(), host.usage_ping_last_sent()),
        }
    }

    /// The diagnostic snapshot of the day now, as `ExportDiagnosticsAsync` takes it. The shell
    /// installs the day only once it opened, so it is always `Ready`.
    pub fn diagnostic_snapshot(&self, runtime: DiagnosticRuntimeSnapshot) -> DiagnosticSnapshot {
        let (refresh_state, now, today) = match &self.source {
            Source::Demo(host) => (host.refresh_state(), host.now(), host.today()),
            Source::Live(host) => (host.refresh_state(), host.now(), host.today()),
        };
        create_snapshot(
            DiagnosticInitializationState::Ready,
            Some(self.settings()),
            refresh_state,
            Some(today),
            now,
            runtime,
        )
    }

    /// The diagnostic log the export reads. A demo writes none.
    pub fn log_directory(&self) -> Option<&Path> {
        match &self.source {
            Source::Demo(_) => None,
            Source::Live(host) => Some(host.log_directory()),
        }
    }

    /// Saves the settings of « Paramètres ». The caller refreshes, so that the day shows them.
    pub fn save_settings(&mut self, settings: &Settings) -> Result<(), SaveSettingsError> {
        match &mut self.source {
            Source::Demo(host) => host.save_settings(settings),
            Source::Live(host) => host.save_settings(settings),
        }
    }

    /// Saves `at` as the last Store check, as `StoreUpdateService` records it.
    pub fn record_update_check(&mut self, at: Timestamp) -> Result<(), SaveSettingsError> {
        let mut settings = self.settings().clone();
        settings.updates.last_checked_at = Some(at);
        self.save_settings(&settings)
    }

    /// « Utiliser la détection intégrée » while « Paramètres » is closed: saves the built-in
    /// source, then refreshes. A failed save answers the notice the flyout shows, in the words
    /// of the settings page's ActivityWatch callout; the day still offers the switch to retry.
    pub fn use_built_in_detection(&mut self) -> Option<Notice> {
        let settings = Settings {
            activity_source: Some(ActivitySourceKind::BuiltIn),
            ..self.settings().clone()
        };
        let saved = self.save_settings(&settings);
        self.refresh();
        saved.err().map(|_| {
            Notice::source_switch_failed(self.language.text(Key::ActivitySourceSwitchFailed))
        })
    }

    /// « Compter automatiquement à l’avenir » while « Paramètres » is closed. False when the
    /// appointment is gone or the save failed, which only logs: the offer then stays.
    pub fn count_automatically(&mut self, appointment_id: &str) -> bool {
        let mut settings = self.settings().clone();
        let Some(appointment) = settings
            .recurring_appointments
            .iter_mut()
            .find(|appointment| appointment.id == appointment_id)
        else {
            return false;
        };
        appointment.automatic = true;
        let saved = self.save_settings(&settings);
        self.refresh();
        saved.is_ok()
    }

    /// Whether the user closed the notice of window mode. A demo keeps nothing.
    pub fn window_mode_notice_dismissed(&self) -> bool {
        match &self.source {
            Source::Live(host) => host.window_mode_notice_dismissed(),
            Source::Demo(_) => false,
        }
    }

    /// « Compris » on the notice of window mode, kept for the next launches.
    pub fn dismiss_window_mode_notice(&mut self) {
        if let Some(host) = self.live() {
            host.dismiss_window_mode_notice();
        }
    }

    /// Records a refusal of a proposal; a failed save only logs, as the proposal comes back.
    pub fn dismiss_proposal(&mut self, dismissal: DismissedProposal) {
        let mut settings = self.settings().clone();
        let (today, _) = self.usage_ping_dates();
        settings.appointment_proposals.dismiss(dismissal, today);
        let _ = self.save_settings(&settings);
    }

    /// Whether the last refresh recalculated the week, so that the stored week shows every
    /// correction recorded before it.
    pub fn recalculated(&self) -> bool {
        self.recalculated
    }

    /// The current week, as the last refresh stored it.
    pub fn week(&self) -> anyhow::Result<WeekTimeline> {
        match &self.source {
            Source::Demo(host) => host.week(),
            Source::Live(host) => host.week(),
        }
    }

    /// [`Self::week`], or `None` when it cannot be read, which the user's own day logs.
    pub fn read_week(&mut self) -> Option<WeekTimeline> {
        let week = self.week();
        if week.is_err()
            && let Some(host) = self.live()
        {
            host.log(
                DiagnosticLogLevel::Error,
                DiagnosticEvent::WeekReadFailed,
                &[],
            );
        }
        week.ok()
    }

    /// Records a correction of the week, then refreshes so that the week and the day show it.
    pub fn run_week(&mut self, command: &WeekCommand) -> Result<Recorded, Key> {
        let result = match &mut self.source {
            Source::Demo(host) => host.run_week_command(command),
            Source::Live(host) => host.run_week_command(command),
        };
        self.refresh();
        let proposal = command
            .counted_workday()
            .and_then(|workday| self.proposal(workday));
        result.map(|saved| Recorded {
            saved,
            recalculated: self.recalculated,
            proposal,
        })
    }

    /// « Oui, compter N min » of the flyout: counts as work what the day, refreshed, still leaves
    /// unrecorded of the time `count` showed, all at once, as the week counts a range. The
    /// notice says how much was counted, with « Annuler » while withdrawing undoes it.
    pub fn count_unrecorded(&mut self, count: &CountUnrecorded) -> Notice {
        self.refresh();
        let still: Vec<UtcInterval> = match &self.view.source_hint {
            Some(SourceHint::Unrecorded {
                workday, intervals, ..
            }) if *workday == count.workday => count
                .intervals
                .iter()
                .flat_map(|shown| intervals.iter().filter_map(|now| shown.intersect(*now)))
                .collect(),
            _ => Vec::new(),
        };
        if still.is_empty() {
            return Notice::warning(self.language.text(Key::HistoryPeriodResolved));
        }
        let counted = still.iter().map(|interval| interval.duration()).sum();
        let command = WeekCommand::Range {
            workday: count.workday.clone(),
            ranges: still,
            classification: ManualClassification::Credited,
        };
        match self.run_week(&command) {
            Ok(recorded) if !recorded.recalculated => Notice::refresh_pending(
                self.language
                    .text(Key::AdjustmentSavedRefreshPendingMessage),
            ),
            Ok(recorded) => Notice::success(self.language.format(
                Key::FlyoutUnrecordedCountedFormat,
                &[&minutes_text(counted, self.language)],
            ))
            .with_undo((!recorded.saved.is_empty()).then(|| WeekCommand::Revoke {
                workday: count.workday.clone(),
                adjustments: recorded.saved,
            })),
            Err(key) => Notice::warning(self.language.text(key)),
        }
    }

    /// « Annuler » of a notice: runs `command`, which withdraws what the notice told of.
    pub fn undo(&mut self, command: &WeekCommand) -> Notice {
        match self.run_week(command) {
            Ok(_) => Notice::success(self.language.text(Key::HistoryResultUndone)),
            Err(key) => Notice::warning(self.language.text(key)),
        }
    }

    /// « Compter chaque jeudi… » after a correction of `workday` counted time; never in a demo.
    fn proposal(&self, workday: &LocalWorkday) -> Option<AppointmentProposal> {
        match &self.source {
            Source::Live(host) => host.proposal(workday),
            Source::Demo(_) => None,
        }
    }

    /// The day « Corriger le temps… » corrects: `workday` when the week names one, else today
    /// by the calendar, as `AddTimeAsync` of the .NET app opens it. `None` on a day off.
    pub fn adjust_target(&self, workday: Option<LocalWorkday>) -> Option<Target> {
        let workday = workday.unwrap_or_else(|| self.workday());
        let zone = self.zones().get(&workday.time_zone_id).ok()?;
        workday.is_working_day().then_some(Target { workday, zone })
    }

    /// « Déclarer du temps travaillé » of today, on what the week's « Déclarer du temps
    /// travaillé… » would open it.
    pub fn declaration(&mut self) -> Seed {
        self.read_week().map_or(Seed::DeclareWork(None), |week| {
            week.declaration(&self.workday())
        })
    }

    /// The time a correction opened now is recorded at.
    pub fn adjustment_time(&self) -> Timestamp {
        match &self.source {
            Source::Demo(host) => host.correction_time(),
            Source::Live(host) => host.now(),
        }
    }

    /// The correction `id` of `workday` « Modifier… » of the week opens, refused once another
    /// replaced or withdrew it, and for a long-lock confirmation, which the form cannot replace.
    pub fn editable(&mut self, workday: &LocalWorkday, id: &AdjustmentId) -> Result<Editable, Key> {
        let active = match &mut self.source {
            Source::Demo(host) => host.active_adjustment(workday, id),
            Source::Live(host) => host.active_adjustment(workday, id),
        }?
        .ok_or(Key::HistoryAdjustmentStale)?;
        Editable::new(active).ok_or(Key::HistoryCorrectionFailed)
    }

    /// The latest correction of the published day, unless the form cannot replace it. None in a
    /// demo, whose tray has no latest adjustment, see [`Self::menu`].
    fn latest_correction(&self) -> Option<Editable> {
        let Source::Live(host) = &self.source else {
            return None;
        };
        host.latest_adjustment().cloned().and_then(Editable::new)
    }

    /// « Modifier le dernier ajustement… » of the tray: the latest correction, only on a working
    /// day by the calendar, as `EditTimeAsync` of the .NET app checks `CanAddTime`.
    fn latest_editable(&self) -> Option<Editable> {
        self.tracking()
            .can_correct_time()
            .then(|| self.latest_correction())
            .flatten()
    }

    /// Records a correction of « Corriger le temps… », then refreshes so that the week and the
    /// day show it.
    pub fn save_adjustment(&mut self, adjustment: &ManualAdjustment) -> Result<Recorded, Key> {
        let result = match &mut self.source {
            Source::Demo(host) => host.save_adjustment(adjustment),
            Source::Live(host) => host.save_adjustment(adjustment),
        };
        self.refresh();
        result.map(|saved| Recorded {
            saved: vec![saved],
            recalculated: self.recalculated,
            proposal: None,
        })
    }

    /// Brings the tracking state up to now before anything reads it, see
    /// [`LiveHost::catch_up`]. True when what the day shows changed.
    pub fn catch_up(&mut self) -> bool {
        let caught_up = self.live().is_some_and(|host| host.catch_up());
        if caught_up {
            self.read_live();
        }
        caught_up
    }

    /// Toggles from the state the user saw: the tray menu, the flyout and the palette can show a
    /// day that has since rolled over, and a Resume read as a Pause would pause the new day.
    fn toggle_pause(&mut self) {
        let seen = TrackingCommand::toggling(self.tracking);
        self.catch_up();
        if self.tracking().can_toggle() && TrackingCommand::toggling(self.tracking) == seen {
            self.command(seen);
        }
    }

    fn finish(&mut self) {
        self.catch_up();
        if self.tracking().can_finish() {
            self.command(TrackingCommand::Finish);
        }
    }

    fn resolve_review(&mut self, command: &ReviewCommand) {
        self.with_live(|host| host.resolve_review(command));
    }

    fn undo_count(&mut self, id: &AdjustmentId) {
        self.with_live(|host| host.undo_count(id));
    }

    fn hide_count(&mut self, id: &AdjustmentId) {
        self.with_live(|host| host.hide_count(id));
    }

    fn hide_offer(&mut self, appointment_id: &str) {
        self.with_live(|host| host.hide_offer(appointment_id));
    }

    /// A demo has no ledger to record the command in: it only shows its outcome.
    fn command(&mut self, command: TrackingCommand) {
        match self.live() {
            Some(host) => host.command(command),
            None => self.tracking = command.outcome(),
        }
        self.read_live();
    }

    fn read_live(&mut self) {
        let language = self.language;
        if let Source::Live(host) = &self.source {
            self.view = host.view(language);
            self.tracking = host.tracking();
            self.recalculated = host.recalculated();
            self.refresh_failed = host.refresh_failed();
        }
    }
}

/// Makes `today` the shell's day: the flyout's actions and the timers act on it from now on.
pub fn install(today: Today, cx: &mut App) {
    if today.window_mode_notice_dismissed() {
        shell::close_window_mode_notice(cx);
    }
    cx.set_global(today);
    cx.on_action(|_: &Refresh, cx| change(cx, Today::refresh));
    cx.on_action(|_: &TogglePause, cx| change(cx, Today::toggle_pause));
    cx.on_action(|_: &FinishDay, cx| change(cx, Today::finish));
    cx.on_action(|_: &OpenWeek, cx| week_view::open(cx));
    cx.on_action(|_: &AdjustTime, cx| {
        let _ = adjust_view::window::open(None, Seed::Blank, Opener::Flyout, cx);
    });
    cx.on_action(|_: &DeclareTime, cx| {
        let seed = cx.global_mut::<Today>().declaration();
        let _ = adjust_view::window::open(None, seed, Opener::Flyout, cx);
    });
    cx.on_action(|count: &CountUnrecorded, cx| {
        let mut notice = None;
        change(cx, |today| notice = Some(today.count_unrecorded(count)));
        shell::open_flyout_with(notice.expect("the count answers"), cx);
    });
    cx.on_action(|ShowUnrecorded { date, intervals }: &ShowUnrecorded, cx| {
        week_view::open_on(*date, intervals, cx)
    });
    cx.on_action(|UndoNotice(command): &UndoNotice, cx| {
        let mut notice = None;
        change(cx, |today| notice = Some(today.undo(command)));
        shell::open_flyout_with(notice.expect("the undo answers"), cx);
    });
    cx.on_action(|ResolveReview(command): &ResolveReview, cx| {
        change(cx, |today| today.resolve_review(command))
    });
    cx.on_action(|UndoCount(id): &UndoCount, cx| change(cx, |today| today.undo_count(id)));
    cx.on_action(|HideCount(id): &HideCount, cx| change(cx, |today| today.hide_count(id)));
    cx.on_action(|CountAutomatically(id): &CountAutomatically, cx| {
        if settings_view::count_automatically(id, cx) {
            change(cx, |today| today.hide_offer(id));
        }
    });
    cx.on_action(|HideTrustOffer(id): &HideTrustOffer, cx| {
        change(cx, |today| today.hide_offer(id))
    });
    cx.on_action(|_: &ShowIconHelp, cx| {
        let language = cx.try_global::<Language>().copied().unwrap_or_default();
        cx.open_url(shell::icon_help_url(language));
    });
    cx.on_action(|_: &DismissWindowModeNotice, cx| {
        shell::close_window_mode_notice(cx);
        change(cx, Today::dismiss_window_mode_notice);
    });
    cx.on_action(|_: &OpenSettings, cx| settings_view::open(cx));
    cx.on_action(|_: &OpenSettingsJson, cx| settings_view::open_on(Page::Json, cx));
    // The .NET app opens its activity source page; here the detection settings are on « Général ».
    cx.on_action(|_: &OpenGeneralSettings, cx| settings_view::open_on(Page::General, cx));
    cx.on_action(|_: &ExportDiagnostics, cx| crate::diagnostics::export(cx));
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &UseBuiltInDetection, cx| settings_view::use_built_in_detection(cx));
    cx.spawn(async |cx| {
        loop {
            crate::timer::after(cx.background_executor(), REFRESH_INTERVAL).await;
            cx.update(|cx| change(cx, Today::refresh));
        }
    })
    .detach();
    if cx.global_mut::<Today>().live().is_none() {
        return;
    }
    watch_rollover(cx);
    let sampling = IdleStateTracker::DEFAULT_POLL_INTERVAL.unsigned_abs();
    cx.spawn(async move |cx| {
        loop {
            crate::timer::after(cx.background_executor(), sampling).await;
            cx.update(|cx| {
                if let Some(host) = cx.global_mut::<Today>().live() {
                    host.poll();
                }
            });
        }
    })
    .detach();
    cx.on_app_quit(|cx| {
        if let Some(host) = cx.global_mut::<Today>().live() {
            host.shut_down();
        }
        async {}
    })
    .detach();
}

/// Applies `change` to the day, then shows the result in the flyout and the tray.
pub fn change(cx: &mut App, change: impl FnOnce(&mut Today)) {
    change(cx.global_mut::<Today>());
    publish(cx);
}

/// Catches the day up, see [`Today::catch_up`], and shows it where it changed.
pub fn catch_up(cx: &mut App) {
    if cx.global_mut::<Today>().catch_up() {
        publish(cx);
    }
}

/// Catches the day up at each midnight, so the tray menu offers the new day's commands from the
/// rollover.
fn watch_rollover(cx: &mut App) {
    // `tray-icon` opens the menu built ahead with no hook, so the 30 s refresh could show the old day.
    cx.spawn(async |cx| {
        loop {
            let rollover = cx.update(|cx| {
                cx.global_mut::<Today>()
                    .live()
                    .and_then(|host| host.until_rollover())
            });
            crate::timer::after(
                cx.background_executor(),
                rollover.unwrap_or(REFRESH_INTERVAL),
            )
            .await;
            cx.update(catch_up);
        }
    })
    .detach();
}

/// The tray the day shows in, and what it was last given.
pub struct ShownTray {
    tray: Rc<dyn Tray<MenuCommand>>,
    drawn: Option<Drawn>,
    menu: Vec<MenuEntry>,
    /// Each menu shown gets a new generation, which prefixes the ids of its items: a click on an
    /// item of a menu since replaced runs nothing, see [`tray::item_id`].
    generation: u64,
}

impl Global for ShownTray {}

/// The day's icon at the sizes the tray wants and for its panel, which change with the display
/// scale and the colour mode, and its drawing at each size.
struct Drawn {
    icon: workday::TrayIcon,
    sizes: Vec<u32>,
    taskbar: Taskbar,
    pixmaps: Vec<(u32, Vec<u8>)>,
}

impl Drawn {
    fn new(icon: workday::TrayIcon, sizes: Vec<u32>, taskbar: Taskbar) -> anyhow::Result<Self> {
        let pixmaps = sizes
            .iter()
            .map(|&size| Ok((size, tray_art::rgba(icon, size, taskbar)?)))
            .collect::<anyhow::Result<_>>()?;
        Ok(Self {
            icon,
            sizes,
            taskbar,
            pixmaps,
        })
    }

    fn shows(&self, icon: workday::TrayIcon, sizes: &[u32], taskbar: Taskbar) -> bool {
        (self.icon, self.sizes.as_slice(), self.taskbar) == (icon, sizes, taskbar)
    }
}

impl ShownTray {
    /// `tray`, which shows `menu` first.
    pub fn new(tray: Rc<dyn Tray<MenuCommand>>, menu: Vec<MenuEntry>) -> Self {
        Self {
            tray,
            drawn: None,
            menu,
            generation: 0,
        }
    }

    /// Shows the icon and the tooltip of `day`, and `menu`. Draws the icon again only when it
    /// changed, and gives the menu a new generation only when it changed.
    pub fn show(&mut self, day: &DayView, menu: Vec<MenuEntry>) -> anyhow::Result<()> {
        let (sizes, taskbar) = (self.tray.icon_sizes(), self.taskbar());
        let drawn = match self.drawn.take() {
            Some(drawn) if drawn.shows(day.tray_icon, &sizes, taskbar) => drawn,
            _ => Drawn::new(day.tray_icon, sizes, taskbar)?,
        };
        if self.menu != menu {
            self.menu = menu;
            self.generation += 1;
        }
        let pixmaps: Vec<(u32, &[u8])> = drawn
            .pixmaps
            .iter()
            .map(|(size, rgba)| (*size, rgba.as_slice()))
            .collect();
        self.tray.publish(TrayState {
            icon: TrayIcon { pixmaps: &pixmaps },
            tooltip: &day.tray_tooltip,
            menu: &self.menu,
            generation: self.generation,
        });
        self.drawn = Some(drawn);
        Ok(())
    }

    /// The panel's colour, when the system says it; Linux does not.
    fn taskbar(&self) -> Taskbar {
        match self.tray.panel_is_dark() {
            Some(false) => Taskbar::Light,
            Some(true) => Taskbar::Dark,
            None => Taskbar::Unknown,
        }
    }

    /// What the item `id` of the menu shown runs, when it names an enabled item.
    pub fn chosen(&self, id: &str) -> Option<MenuCommand> {
        tray::chosen(&self.menu, self.generation, id)
    }
}

/// Shows the day in `tray` from now on: opens the flyout on a click on the icon, and runs the
/// item chosen in its menu. The log names the tray's `backend`, when given, and whether a host
/// shows the icon, then each change of the host.
pub fn install_tray(
    tray: Rc<dyn Tray<MenuCommand>>,
    backend: Option<&'static str>,
    mut events: TrayEvents,
    cx: &mut App,
) {
    if let Some(backend) = backend {
        log_tray(DiagnosticEvent::TrayBackend, ("name", backend), cx);
        log_tray(
            DiagnosticEvent::TrayHost,
            ("state", host_name(tray.host())),
            cx,
        );
    }
    let menu = cx.global::<Today>().menu();
    cx.set_global(ShownTray::new(tray, menu));
    show_tray(cx);
    cx.spawn(async move |cx| {
        while let Some(event) = events.next().await {
            cx.update(|cx| match event {
                TrayEvent::Hovered => crate::graphics::prepare(cx),
                TrayEvent::Activated { at } => shell::tray_clicked(at, cx),
                TrayEvent::MenuChosen { id } => {
                    if let Some(command) = cx.global::<ShownTray>().chosen(&id) {
                        run(&command, cx);
                    }
                }
                TrayEvent::HostChanged(host) => {
                    log_tray(DiagnosticEvent::TrayHost, ("state", host_name(host)), cx);
                    shell::tray_changed(host, cx);
                }
            });
        }
    })
    .detach();
}

/// Writes each line the backends send to the diagnostic log of the user's own day, as it comes,
/// and names in the export the idle or lifecycle backend a line says is in use, and whether the
/// desktop reports locks.
pub fn log_backend_notes(mut notes: BackendNotes, cx: &mut App) {
    cx.spawn(async move |cx| {
        while let Some(note) = notes.next().await {
            cx.update(|cx| {
                let backends = cx.default_global::<Backends>();
                if let Some(idle) = note.idle {
                    backends.idle = Some(idle);
                    backends.activity_undetectable = idle == NO_BACKEND;
                }
                backends.lifecycle = note.lifecycle.or(backends.lifecycle);
                backends.lock_reporting = note.lock_reporting.or(backends.lock_reporting);
                if let Some(host) = cx.global_mut::<Today>().live() {
                    host.log(note.level, note.event, &note.properties);
                }
            });
        }
    })
    .detach();
}

fn host_name(host: TrayHost) -> &'static str {
    match host {
        TrayHost::Present => "present",
        TrayHost::Absent => "absent",
    }
}

/// Logs `event` with its one property, in the user's own day: a demo has no log.
fn log_tray(event: DiagnosticEvent, (name, value): (&str, &'static str), cx: &mut App) {
    log(
        DiagnosticLogLevel::Information,
        event,
        &[(name, value.into())],
        cx,
    );
}

/// Writes `event` to the diagnostic log of the user's own day, once it is open: a demo, the
/// onboarding and a start that failed have none.
pub fn log(
    level: DiagnosticLogLevel,
    event: DiagnosticEvent,
    properties: &[(&str, DiagnosticValue)],
    cx: &mut App,
) {
    if cx.has_global::<Today>()
        && let Some(host) = cx.global_mut::<Today>().live()
    {
        host.log(level, event, properties);
    }
}

/// Shows the day in the tray, once it was installed.
fn show_tray(cx: &mut App) {
    if !cx.has_global::<ShownTray>() {
        return;
    }
    let today = cx.global::<Today>();
    let (day, menu) = (today.view().clone(), today.menu());
    if cx.global_mut::<ShownTray>().show(&day, menu).is_err() {
        log(
            DiagnosticLogLevel::Warning,
            DiagnosticEvent::TrayUpdateFailed,
            &[],
            cx,
        );
    }
}

/// Shows the day in the tray menu, the flyout and the week.
fn publish(cx: &mut App) {
    show_tray(cx);
    let today = cx.global::<Today>();
    let (view, tracking, recalculated) = (today.view.clone(), today.tracking(), today.recalculated);
    let refresh_failure = today.refresh_failure();
    shell::show_day(view, tracking, recalculated, refresh_failure, cx);
    week_view::reload(cx);
    #[cfg(feature = "plugins")]
    crate::plugins::day_changed(cx);
}

/// Runs a command of the tray menu. The greyed ones never reach here.
pub fn run(command: &MenuCommand, cx: &mut App) {
    match command {
        MenuCommand::Open => shell::open_flyout(cx),
        MenuCommand::TogglePause => change(cx, Today::toggle_pause),
        MenuCommand::Finish => change(cx, Today::finish),
        MenuCommand::Review(review) => change(cx, |today| today.resolve_review(review)),
        MenuCommand::Quit => cx.quit(),
        MenuCommand::CorrectTime => {
            let _ = adjust_view::window::open(None, Seed::Blank, Opener::Tray, cx);
        }
        MenuCommand::ExportDiagnostics => crate::diagnostics::export(cx),
        MenuCommand::EditLatestAdjustment => {
            if let Some(edited) = cx.global::<Today>().latest_editable() {
                let workday = edited.workday().clone();
                let _ =
                    adjust_view::window::open(Some(workday), Seed::Edit(edited), Opener::Tray, cx);
            }
        }
    }
}

#[cfg(test)]
mod tests;
