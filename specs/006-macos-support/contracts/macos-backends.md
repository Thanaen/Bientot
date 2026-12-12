# Contract: macOS backends

What each port does on macOS, the API it calls, the states it reports and
what happens when the API fails. Sources are in `research.md`; the
assumption each row rests on is named. The first task of each lot that
proves an assumption wrong amends this contract in the same pull request.

All AppKit observers run on the main thread, inside GPUI's run loop. A
backend that must be called from another thread hands its work to the main
thread through GPUI's executor.

## Idle time (`LastInputProbe`)

| Item | Value |
| --- | --- |
| Call | `CGEventSourceSecondsSinceLastEventType(kCGEventSourceStateHIDSystemState, kCGAnyInputEventType)`; `CombinedSessionState` if T030 finds the HID table wrong (A-6) |
| Conversion | `reading_from_idle(uptime, idle)` of `crates/bientot-platform/src/activity.rs`, with `idle` clamped to `uptime` |
| Uptime clock | The one T030 picks so that the golden ledger matches Windows (`research.md`, R5) |
| Permission | None. The backend never calls `AXIsProcessTrusted`, `IOHIDRequestAccess` or `CGPreflightListenEventAccess` |
| Failure | A non-finite or negative value: no reading (`None`), the flyout says activity cannot be detected (FR-011), the diagnostic log writes `idle.unavailable` once |
| Backend name | `cg-hid` (or `cg-session`), in `Backends::idle` |

## Lifecycle (`LifecycleSource`)

| Event | Source | `LifecycleChange` |
| --- | --- | --- |
| Screen locked | `com.apple.screenIsLocked` on `NSDistributedNotificationCenter.defaultCenter`, object `nil` (A-7) | `Session(Locked)` |
| Screen unlocked | `com.apple.screenIsUnlocked`, same center | `Session(Unlocked)` |
| Session switched out | `NSWorkspace.sessionDidResignActiveNotification` on `NSWorkspace.shared.notificationCenter` (A-8) | `Session(Locked)` |
| Session switched in | `NSWorkspace.sessionDidBecomeActiveNotification`, same center | `Session(Unlocked)` |
| Going to sleep | `NSWorkspace.willSleepNotification` (A-9) | `Power(Suspended)` |
| Woken | `NSWorkspace.didWakeNotification` | `Power(Active)` |
| Display asleep or awake | `screensDidSleepNotification`, `screensDidWakeNotification` | None; written to the diagnostic log only |

Snapshot at start: `session` from `CGSessionCopyCurrentDictionary()`
(`kCGSessionOnConsoleKey` false means inactive; the undocumented
`CGSSessionScreenIsLocked` key, if present, gives the lock, T031).
`lock_reporting` starts `Unavailable` and becomes `Live` at the first lock
or unlock notification of the launch; the listener's `lock_reporting` hook
tells the app. A screen locked and a session switched out at once give one
`Locked`; the state machine in the portable half drops duplicates, as the
Windows decoder does.

Failure: an observer that cannot be added makes `watch` return an error;
the app records the lifecycle backend as missing, as on Linux.

Backend name: `nsworkspace`, in `Backends::lifecycle`.

## Power history (`PowerBoundaryLog`)

| Item | Value |
| --- | --- |
| Source | `/usr/bin/pmset -g log`, run with a 10 s timeout, standard output read as UTF-8 (A-11) |
| Lines read | Those whose event column is `Sleep`, `Wake` or `Start`; `DarkWake` and every other kind skipped. Each line starts `YYYY-MM-DD HH:MM:SS ±HHMM` |
| Boundaries | `Sleep` → `Suspend`; `Wake` → `Resume`; a boot from `sysctl kern.boottime` → `Boot`. No shutdown record is read: a boot after a sleep with no wake pairs as Windows pairs an unexpected restart |
| `source_key` | `pmset:` followed by the timestamp and the kind |
| Origin | `macos-power-history` |
| Without a readable log | `HistoryUnavailable` from `read`, then the boot boundary alone with origin `macos-boot-time` and `misses_sleep() = true` |
| Parser | Portable, in `crates/bientot-macos/src/power_log.rs`, tested with fixture logs captured on real Macs (T034) |

## Session history (`SessionBoundaryLog`)

| Item | Value |
| --- | --- |
| Source | The `USER_PROCESS` record of the current user on `console` (`getutxent`), else the start time of the user's `loginwindow` process (A-12) |
| Boundary | One `Logon` |
| `lock_history()` | `LockHistory::NotRecorded`: the recovery follows D-027 |
| Origin | `macos-session-history` |
| Failure | `HistoryUnavailable`: nothing is rebuilt (US7, scenario 4) |

## Notifications (`Notifier`, `NotificationClicks`)

| Item | Value |
| --- | --- |
| Show | GPUI's system notification API (`gpui-pre-macos`, `system_notifications.rs`), title and body from the existing `NotificationRequest` |
| Authorization | Asked at the reminders step of the onboarding (plan D6), else by GPUI at the first show |
| Refused | `getNotificationSettings` reports denied: `build` returns `notifier: Some(Err(NotificationsRefused::Denied))`; the flyout shows `NotificationRegistrationFailed.Mac` with a button that opens the notification settings (URL fixed by T043) |
| No bundle | `notifier: None`, backend name `none`, as in development |
| Clicks | GPUI's response callback feeds `QueuedClicks`; a click opens the flyout |
| Backend name | `usernotifications` |

## Start at sign-in (`StartupPort`)

| `SMAppService.mainApp.status` | `state()` |
| --- | --- |
| `.enabled` | `Enabled` |
| `.notRegistered` | `Disabled` |
| `.requiresApproval` | `DisabledByUser` |
| `.notFound` | `Disabled` when running from a bundle (the state before the first `register()`, to confirm in T041); `Unavailable` only for a binary run outside a bundle |

| Call | Effect |
| --- | --- |
| `set_enabled(true)` | `register()`; `kSMErrorAlreadyRegistered` is success; `kSMErrorLaunchDeniedByUser` gives `DisabledByUser`. From a translocated or read-only copy, refused before the call with `Unavailable` and the move offer (T041) |
| `set_enabled(false)` | `unregister()` |
| `system_page()` | `Some`, opening Login Items with `SMAppService.openSystemSettingsLoginItems()` |
| `other_copy_starts()` | `false`: one bundle identifier, one registration |

Managed states under an MDM profile are recorded by T041 (A-14) and map to
`EnabledByPolicy` or `DisabledByPolicy` only if the API reports them.

Sign-in launch: `LaunchIntent::SignIn` when the open-application Apple
event carries the launch-as-login-item parameter (A-14). Backend name:
`smappservice`.

## Single instance (`InstanceLock`)

The protocol of spec 005 (one byte each way on a stream socket, an
`flock` held for the owner's life), from
`crates/bientot-app/src/platform/unix_instance.rs` (plan D3).

| Item | Value |
| --- | --- |
| Lock | `<data folder>/run/<stem>.lock`, folder mode 0700. Never in `$TMPDIR`: macOS deletes files there that nobody has accessed for 3 days, and a deleted lock lets the next launch take a new one beside a running owner |
| Socket | `$TMPDIR/bientot/<stem>.sock`, folder mode 0700; `<data folder>/run` when `$TMPDIR` is unset |
| Stem | The instance key's first 41 characters |
| Lost socket | The owner checks at each refresh that its socket file still exists and binds it again when it does not. A second launch that cannot take the lock and cannot connect retries for 2 s, then exits without starting a second owner |
| Path limit | 103 bytes plus the terminating zero (`sun_path` is 104 bytes on macOS). A longer path falls back to the data folder's `run/`, then to a stem cut to fit; a test covers each (A-15) |
| Reopen | GPUI's `on_reopen` (the Finder reopening the running app) opens the flyout too |

## Menu bar item (`Tray`)

| Item | Value |
| --- | --- |
| Crate | `tray-icon` 0.27, through `crates/bientot-app/src/platform/tray_icon.rs` (plan D2) |
| Created | In the first `publish` from the app, inside GPUI's run loop (A-1) |
| Icon | RGBA from `tray_art::rgba` at the menu bar's height in pixels (22 points times the item's backing scale), for the `Taskbar` of the button's appearance (A-5) |
| Tooltip | The Windows tooltip text |
| Menu | The `MenuEntry` list of the app; shown on secondary click and Control-click |
| Primary click | `TrayEvent` with the item's rect; `with_menu_on_left_click(false)` |
| Autosave name | `dev.bientot.Bientot.status` (A-22) |
| Host | Always `TrayHost::Present` |
| Backend name | `nsstatusitem` |

## Flyout placement (`Desktop`)

| Item | Value |
| --- | --- |
| `flyout_placement(click, _)` | `Below { anchor, work_area }`: anchor the item's rect, work area the GPUI display containing the anchor's centre, its `visible_bounds()` in physical pixels and its scale. With no rect: `Below` with an empty anchor at the top right of the main display's visible frame |
| `usable_height` | The work area's height minus 2 × 12 px |
| `frame` | `Frame::App` |
| Window | GPUI `WindowKind::PopUp` (non-activating `NSPanel`, pop-up level, all Spaces, full-screen auxiliary) |

## Reduced motion, locale, system

| Port | Call |
| --- | --- |
| `ReducedMotion` | `NSWorkspace.shared.accessibilityDisplayShouldReduceMotion`; watch `accessibilityDisplayOptionsDidChangeNotification` |
| `SystemLocale` | `NSLocale.preferredLanguages`, in order (A-19) |
| `SystemInfo` | `install_kind()`: `MacApp` when the executable is inside a `.app` bundle with Velopack's `UpdateMac` beside it, else `Development`. `describe()`: `distribution = "macos"`, version from `operatingSystemVersion` |
