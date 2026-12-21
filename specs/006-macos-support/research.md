# Research: macOS support

How each service Bientôt needs works on macOS, what the pinned crates
already do, and what stays to be proven. Every claim cites a source read on
12 December 2026 (« Sources » at the end), the code of this repository, or a
crate's source downloaded from crates.io. A claim no source settles is an
assumption of `spec.md` (A-1 to A-22) with the task that verifies it.

Nothing here was run on a Mac. No macOS build of Bientôt exists yet.

## R1. What a macOS build would do today

Checked on `main` at `ecda64c`.

- `crates/bientot-app/src/platform/mod.rs` selects the backend with
  `cfg_attr(windows, …)`, `cfg_attr(target_os = "linux", …)` and
  `cfg_attr(not(any(windows, target_os = "linux")), path = "null.rs")`. On
  macOS that is `null.rs`: `Platform::null()` with every port answering
  « unknown », no tray, no notifications, no start at sign-in, no updates.
- `null.rs::local_app_data` reads `XDG_DATA_HOME`, else `~/.local/share`.
  A Mac build would put the data folder in `~/.local/share/Bientot`, which
  no Mac user looks in.
- `platform::WORDING` is `Wording::Linux` on Linux and `Wording::Windows`
  everywhere else, so a Mac build would show « Démarrage Windows ».
  `crates/bientot-app/src/strings.rs` has `enum Wording { Windows, Linux }`.
- `NO_WINDOW_MEANS_NO_GRAPHICS`, `DECORATIONS_AS_REPORTED` and
  `MOVE_ON_PRESS` are `false` off Linux. They need a deliberate value for
  macOS (T011).
- `system_tls()` picks rustls with the platform verifier everywhere but
  Windows. On macOS, `rustls-platform-verifier` checks certificates with
  the Security framework, so the usage signal and the update check need no
  change (T015 confirms with a real request).
- `InstallKind` (`crates/bientot-platform/src/system.rs`) has `Store`,
  `Direct`, `Portable`, `Flatpak`, `AppImage`, `Development`.
  `Channel` (`crates/bientot-domain/src/usage_ping.rs`) has the same
  channels plus their wire names. Neither knows a Mac build.
- `scripts/check-platform-cfg.sh` allows platform conditions in
  `crates/bientot-windows/`, `crates/bientot-linux/`,
  `crates/bientot-app/src/platform/`, `build.rs` files and the lines of
  `scripts/platform-cfg-allowlist.txt`. A new `crates/bientot-macos/` needs
  one line in the script. The allowlist's
  `crates/bientot-plugins/examples/hostile-corpus.rs` lines measure memory
  on Windows and Linux only.
- CI (`.github/workflows/ci.yml`) has `Rust` (Ubuntu, with a Windows
  cross-lint), `GPUI screenshots`, `Rust on Windows` and `Rust on Linux`.
  No job targets macOS. `release.yml` builds Windows and Linux only.
- `crates/bientot-app/Cargo.toml` already depends on `tray-icon` 0.27 for
  Windows only, and on `velopack` 1.2.161 behind the `updates` feature.

## R2. GPUI on macOS at the pinned revision

`gpui-pre-platform` 0.3.9 (`Cargo.toml`) depends on `gpui-pre-macos`
0.3.9 under `cfg(target_os = "macos")`, and `gpui_platform.rs` returns
`gpui_macos::MacPlatform::new(headless)` there. Read in the source of
`gpui-pre-macos` 0.3.9, downloaded from crates.io:

- **Activation policy.** `platform.rs` has `ActivationPolicy::Regular` and
  `ActivationPolicy::Accessory`, mapped to
  `NSApplicationActivationPolicyRegular` and
  `NSApplicationActivationPolicyAccessory`. An accessory policy is applied
  before the run loop « so an accessory app must not register in the Dock
  during launch ». `set_activation_policy` switches at run time. Apple's
  documentation says an accessory app « doesn't appear in the Dock and
  doesn't have a menu bar, but it may be activated programmatically or by
  clicking on one of its windows », and that this « corresponds to value of
  the `LSUIElement` key in the application's `Info.plist` being `1` ». So
  Bientôt sets `LSUIElement` in its bundle, which hides the Dock icon from
  the first frame, and GPUI's accessory policy for unbundled development
  runs.
- **Window kinds.** `window.rs` builds `WindowKind::PopUp` as an `NSPanel`
  with `NSWindowStyleMaskNonactivatingPanel`, at `NSPopUpWindowLevel`
  (101), with the collection behavior `CanJoinAllSpaces |
  FullScreenAuxiliary`. That is what a menu bar flyout needs: on every
  Space, over full-screen apps, without activating the app. Whether a
  non-activating panel still takes the keyboard for Esc and Tab is A-2.
  `WindowKind::AnchoredPopup` is refused on macOS (« Native popups are not
  implemented on macOS yet »), so the flyout positions itself.
- **Displays.** `display.rs` gives `bounds()` and `visible_bounds()`, the
  latter from `NSScreen.visibleFrame`, which excludes the menu bar and the
  Dock. That is the work area of `crates/bientot-platform/src/placement.rs`.
- **Notifications.** `system_notifications.rs` wraps
  `UNUserNotificationCenter` through `objc2-user-notifications`. It touches
  the center only on first use, asks for alert and sound authorization
  then, and disables itself when `NSBundle.mainBundle().bundleIdentifier()`
  is `None` (« not running from an app bundle »), because the framework
  aborts the process otherwise. Responses come back through a callback.
- **Appearance.** `window_appearance()` reads `NSApp.effectiveAppearance`
  and maps Aqua and Dark Aqua to GPUI's light and dark.
- **Accessibility.** The crate depends on `accesskit` 0.24 and
  `accesskit_macos` 0.26. The app already names labels for AccessKit
  (`crates/bientot-app/src/settings_view/about.rs`).
- **Other.** `on_reopen` (the Finder or a second `open` reactivating the
  app), `open_url`, `reveal_path`, `app_path`, `restart`, `os_version`
  (from `NSProcessInfo.operatingSystemVersion`), the save and open panels.
- **Minimum.** Comments in `window.rs` say GPUI targets macOS 10.15.
- **Tests.** The crate's tests that open windows are `#[ignore]`d:
  « Requires macOS main thread ». Rust's test harness runs tests on worker
  threads; AppKit aborts there. Bientôt's own GPUI tests run with
  `gpui::TestAppContext`, which does not use AppKit; whether the screenshot
  tool and a headless start can run on the CI runner is A-20.

GPUI has no status item. The menu bar item comes from another crate (R3).

## R3. Menu bar item

**AppKit.** `NSStatusBar.system` is « the system-wide status bar located in
the menu bar ». It « begins at the right side of the menu bar (to the left
of Menu Extras and the menu bar clock) and grows to the left as
`NSStatusItem` objects are added to it ». Apple warns that « because there
is limited space in which to display status items, status items are not
guaranteed to be available at all times ». `NSStatusItem.isVisible` « returns
true even if the status item is temporarily hidden due to insufficient
space in the menu bar ». So Bientôt cannot know that the notch or a full
menu bar hides its item. Apple's support article for notched MacBooks
offers « Scale to fit below built-in camera », a per-app setting for apps
whose own menus hide behind the camera; it does not apply to an accessory
app with no menus. From macOS 26, System Settings › Menu Bar has an « Allow
in the Menu Bar » list where users switch third-party items off (Apple
developer forum threads 792456 and 794920; Apple's user guide does not
describe the list).

**`tray-icon` 0.27.** Already a dependency of the Windows backend. Read in
its source (`src/platform_impl/macos/mod.rs`, `Cargo.toml`, `src/lib.rs`):

- It depends on `objc2` 0.6 and `objc2-app-kit` 0.3.2, the versions GPUI's
  macOS backend already builds, so no second Objective-C binding enters the
  tree.
- It creates the item with
  `NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength)`,
  sets the button's image (optionally as a template image), tooltip and
  title, and attaches an `NSMenu`.
- `with_menu_on_left_click(false)`, which Windows already uses, leaves the
  primary click to Bientôt and the menu to the secondary click.
- `rect()` returns the item's frame on screen; click events carry the
  icon's rect and the cursor position.
- An autosave name keeps the position the user Command-dragged it to,
  across launches (`src/lib.rs`: « A stable key for this tray icon's saved
  position in the menu bar »).
- Its README says: « On macOS, an event loop must be running on the main
  thread so you also need to create the tray icon on the main thread »,
  and the crate docs add « You must make sure that the event loop is
  already running and not just created before creating a TrayIcon to
  prevent issues with fullscreen apps ». GPUI runs `NSApp`'s run loop; the
  tray is created in the first GPUI callback after launch (A-1).

**Template image or colour.** A template image « should consist of only
black and clear colors »; macOS tints it for the menu bar. Bientôt's icon
carries state by colour and shape (`crates/bientot-app/src/tray_art.rs`:
green, orange, red, blue discs, and a badge when a source is in trouble),
which Principle III requires (« communicate the current state at a
glance », usable with colour-vision deficiencies). A template image would
drop the colour. The art already has a `Taskbar` enum (`Dark`, `Light`,
`Unknown`); the status button's `effectiveAppearance` gives the appearance
it is drawn on (A-5). The design panel decides between the coloured art
drawn per appearance and a template variant (T023). This spec proposes the
coloured art, as on Windows.

## R4. Flyout placement

Windows places the flyout in a corner of the work area of the clicked
monitor; Linux in a corner or where the compositor puts it. The macOS
convention is a panel hanging from its menu bar item. The proposal:

1. On a click, read the item's rect from `tray-icon`. Its `get_tray_rect`
   flips AppKit's bottom-left origin to a top-left one and multiplies by
   the item window's backing scale, so the rect is in physical pixels, as
   Windows's is. Mixed scales across displays make that product ambiguous;
   A-4 checks it.
2. Find the GPUI display whose `bounds()` contains the rect's centre
   (A-4).
3. Place the panel's top edge at the bottom of the menu bar (the top of
   that display's `visible_bounds()`), its right edge aligned with the
   item's right edge, then clamp it so that it stays 12 px inside the
   visible frame.
4. When the item has no usable rect (hidden, or a second launch), use the
   top right corner of the main display's visible frame.

This is a new `FlyoutPlacement` shape: `At { work_area, corner }` names a
corner, not an anchor. Data-model and contract: `FlyoutPlacement::Below {
anchor, work_area }` (`data-model.md`). The app maps it to GPUI window
bounds as it does `At`.

## R5. Idle time

`CGEventSource.secondsSinceLastEventType(_:eventType:)` (macOS 10.4 and
later) « returns the elapsed time since the last event for a Quartz event
source », taking a `CGEventSourceStateID` and an event type.
`kCGAnyInputEventType` is « a constant that specifies any input event
type ». Two state tables matter:

- `hidSystemState`: « the combined state of all hardware event sources
  posting from the HID system ».
- `combinedSessionState`: « the combined state of all event sources posting
  to the current user login session ». That includes events other
  programs post.

Chromium's `ui/base/idle/idle_mac.mm` reads idle time with
`CGEventSourceSecondsSinceLastEventType(kCGEventSourceStateCombinedSessionState,
kCGAnyInputEventType)`. Bientôt's rule is « keyboard and pointer only »;
the HID table excludes synthetic events, such as a mouse-jiggler app, which
matches it better. The spike compares both (A-6). Neither table needs a
permission prompt in Apple's documentation, which names no entitlement or
privacy key for these calls; T030 confirms on a hardened build.

The probe returns a duration. `bientot-platform::activity::reading_from_idle(uptime,
idle)` already turns « uptime, idle for d » into the
`LastInputReading` the domain uses (Linux does the same). Uptime on macOS:
`clock_gettime(CLOCK_UPTIME_RAW)`, which stops during sleep like Windows's
tick count, or `mach_continuous_time`, which does not; T030 picks the one
that gives the Windows golden ledger.

Not used: IOKit's `HIDIdleTime` property of `IOHIDSystem`. It gives the
same value through a registry lookup and a C API, with no gain.

## R6. Lock, unlock and session changes

Apple documents no screen-lock API for apps. In an Apple developer forum
thread of October 2026 (thread 850327), Apple DTS writes: « if you search
the 'net you'll find a bunch of info about screen lock and unlock
notifications. AFAICT these are all implementation details rather than
API ». DTS suggests `NSApplicationProtectedDataDidBecomeAvailable`
(macOS 12 and later) as a proxy for some cases, « not directly tied to
screen lock state but rather to the state of the keybag », and answers
« No » to whether macOS guarantees it.

What apps use in practice: `NSDistributedNotificationCenter` observers for
`com.apple.screenIsLocked` and `com.apple.screenIsUnlocked`. Chromium's
`idle_mac.mm` registers both, plus `com.apple.screensaver.didstart` and
`didstop`. Community posts from 2009 to 2021 report them across releases;
none is Apple documentation.

Options:

1. Use the two distributed notifications, and treat their absence as
   « lock state unavailable » (FR-013), as Linux treats a desktop without
   `LockedHint`. The state at start is unknown until the first
   notification, unless `CGSessionCopyCurrentDictionary()` holds the
   undocumented `CGSSessionScreenIsLocked` key, which the spike checks.
2. Use `NSApplicationProtectedData…` notifications as the lock signal.
   They fire for keybag changes, which DTS does not tie to the screen.
3. Do not detect locks; account from activity alone, as FR-013 already
   allows.

Recommendation: option 1. It gives Windows's behaviour where it works, and
the fallback is already specified and shown. The owner chose it on
2026-12-21 (Q8). The spike (T031) records which actions post the
notifications on macOS 27, the version of the owner's Mac, and is run again
on each new major version (A-7). No real Mac runs macOS 15 or 26 (Q9).

**Session switches.** `NSWorkspace.sessionDidResignActiveNotification`:
« A notification that the workspace posts before a user session switches
out »; `sessionDidBecomeActiveNotification` « after a user session switches
in ». Both are delivered through `NSWorkspace.shared.notificationCenter`
only (« If you use a different notification center to register, you won't
receive the notification »). If the app launches in an inactive session,
the resign notification comes between `willFinishLaunching` and
`didFinishLaunching`. These map to the Windows session disconnect, which
Bientôt records as a lock. `CGSessionCopyCurrentDictionary()` returns the
window server session's properties, including the documented
`kCGSessionOnConsoleKey`, which gives the state at start.

## R7. Sleep and wake

`NSWorkspace.willSleepNotification`: « posts before the device goes to
sleep. An observer of this message can delay sleep for up to 30 seconds ».
`didWakeNotification`: « posts when the device wakes from sleep ». Both go
through the workspace's notification center. `screensDidSleepNotification`
and `screensDidWakeNotification` (macOS 10.6 and later) report display
sleep, which is not system sleep. These map to Windows's
`WM_POWERBROADCAST` suspend and resume, which `bientot-platform` already
records as `PowerState::Suspended` and `Active`. The macOS backend writes
the same `LifecycleChange` values. IOKit's
`IORegisterForSystemPower` gives the same events with a C callback; it is
not needed.

App Nap may throttle an accessory app with no visible window. Foundation's
`ProcessInfo.beginActivity(options:reason:)` with
`userInitiatedAllowingIdleSystemSleep` (« performing a user-requested
action, but that the system can sleep on idle ») holds it off without
preventing sleep. Whether Bientôt needs it at all is A-10: the spike logs
the gap between samples over an hour with no window open (T033).

## R8. History before Bientôt was running

**Power.** `pmset -g log` « displays a history of sleeps, wakes, and other
power management events. This log is for admin & debugging purposes »
(`pmset(1)`). Community examples filter its ` Sleep `, ` Wake ` and
` DarkWake ` lines; each line starts with a date, time and UTC offset. The
format is not documented as stable and its readability by a standard user
is A-11. A parser in `bientot-macos` turns the lines into
`PowerBoundary` values, as `bientot-linux/src/journal.rs` does for the
journal, with fixture tests from real logs (T034). `DarkWake` lines (Power
Nap) are skipped: the display stays off and no one works. When the log is
unreadable, the current boot alone is recorded, from `sysctl
kern.boottime`, as Linux does without a journal (`linux-boot-time`).

**Sessions.** macOS keeps no readable record of past screen locks. The
unified log may hold loginwindow messages, but reading it needs `log show`,
whose messages are private by default and whose format is not an
interface. So the « Avant Bientôt » rebuild cannot follow the Windows rule
(logon, then locks and unlocks from the Winlogon log). It can follow
D-026: from the session opening to the first start, minus known sleep, as
one provisional review that says locks are unknown. That is an accounting
decision (constitution, workflow rule 2): D-027, which the owner chose on
2026-12-21 (Q7).
The session opening comes from the console login record (`getutxent`,
`USER_PROCESS` on `console`) or the start time of the user's
`loginwindow` process (A-12, T035).

## R9. Notifications

`UNUserNotificationCenter` (macOS 10.14 and later) is « the central object
for managing notification-related activities ».
`requestAuthorization(options:completionHandler:)`: « The first time your
app calls the method, the system prompts the person to authorize the
requested interactions… Subsequent calls to this method don't prompt the
person again ». « The person may change the interactions they allow at any
time in system settings », read with `getNotificationSettings`. A click
reaches `userNotificationCenter(_:didReceive:withCompletionHandler:)` on the
delegate. A notification that arrives while the app is in the foreground
is shown only if the delegate's `willPresent` returns options.

GPUI 0.3.9 already wraps this (R2), refuses to start it outside a bundle,
and asks for authorization at the first notification. For Bientôt:

- The first reminder triggers macOS's prompt, at a moment the user did not
  choose. The onboarding step about reminders should trigger it instead,
  with a sentence that says why (T043, panel review).
- A refusal leaves `Notifier::show` failing; the flyout says so, as
  `NotificationRegistrationFailed` does on Windows, with a button that
  opens the notification settings (A-13 covers the URL that opens them).
- Development runs with `cargo run` have no bundle: GPUI disables
  notifications and the `Notifier` reports « unavailable », which the
  backend names in the diagnostics.
- `bientot-platform::notifications::NotificationClicks` stays as is; the
  macOS backend feeds it from GPUI's response callback.

## R10. Start at sign-in

`SMAppService` (macOS 13 and later): « In macOS 13 and later, use
`SMAppService` to register and control `LoginItems`, `LaunchAgents`, and
`LaunchDaemons` ». `mainApp` is « an app service object that corresponds to
the main application as a login item ». `register()`: « If the service
corresponds to the main application, the application launches on
subsequent logins »; it returns `kSMErrorLaunchDeniedByUser` « if the
service isn't approved by the user ». `status` gives `enabled`,
`requiresApproval` (« successfully registered, but the user needs to take
action in System Settings… also returns this status if the user revokes
consent »), `notRegistered` and `notFound`.
`openSystemSettingsLoginItems()` « opens System Settings to the Login Items
control panel ».

Mapping to `StartupRegistrationState`
(`crates/bientot-platform/src/startup.rs`):

| `SMAppService.Status` | `StartupRegistrationState` |
| --- | --- |
| `enabled` | `Enabled` |
| `notRegistered` | `Disabled` |
| `requiresApproval` | `DisabledByUser`, with `system_page()` opening Login Items |
| `notFound` | From a bundle: `Disabled`, so the switch can call `register()`. Forum reports (threads 719862, 721737) say `mainApp` reports `notFound` before the first `register()`; Apple's documentation does not say. Only a binary run outside a bundle, as in development, gives `Unavailable`. T041 observes the status of a fresh install |

A managed state (`EnabledByPolicy`, `DisabledByPolicy`) under an MDM
profile is A-14. `register()` takes no arguments, so the Windows marker
(`--worktime-windows-startup`) and Linux's `--autostart` cannot mark a
sign-in launch. The launch-as-login-item Apple event parameter
(`keyAELaunchedAsLogInItem`) is the candidate; T041 verifies that a
`mainApp` registration sets it (A-14). Without it, every launch hides the
flyout and the user clicks the item, which is the macOS norm for menu bar
apps.

The app must run from a stable path for a login item to be meaningful.
Turning the switch on from a translocated or disk-image copy offers to
move the app to Applications first (T041).

## R11. Single instance

Launch Services already reactivates a running app when the user opens the
same bundle again from the Finder, the Dock or Spotlight, and the app
receives a reopen event (`applicationShouldHandleReopen(_:hasVisibleWindows:)`:
« sent whenever the Finder reactivates an already running application
because someone double-clicked it again »). GPUI exposes it as `on_reopen`.
It does not stop `open -n`, a launch of the executable from a terminal, or
two copies of the bundle at different paths. `LSMultipleInstancesProhibited`
is about « whether more than one user can launch the app simultaneously »,
which Bientôt must allow (fast user switching).

So the macOS backend keeps the protocol of the other platforms: a lock and
a socket per data folder. `crates/bientot-linux/src/single_instance/native.rs`
uses only the standard library (`std::os::unix::net::UnixListener`,
`File::try_lock`) and the protocol module beside it is portable. macOS
limits `sun_path` to 104 bytes, against 108 on Linux; the socket goes in
the per-user temporary folder (`$TMPDIR`, under `/var/folders`) with the
same 41-character stem, and a test checks the length (A-15). The lock does
not: the `dirhelper` cleanup deletes files in `$TMPDIR` that nobody has
accessed for 3 days, and a login item runs for longer. A deleted lock file
lets the next launch lock a new file and replace the socket, so two owners
share one data folder. The lock goes in the data folder's `run/`, and the
owner binds its socket again when the cleanup deletes it. Plan decision
D3 moves this code where both backends can use it. The reopen event also
opens the flyout, for the common Finder case.

## R12. Paths, locale, appearance, motion, screen reader, the rest

- **Data folder.** `FileManager.SearchPathDirectory.applicationSupportDirectory`:
  « Application support files (`Library/Application Support`) ». The folder
  is `~/Library/Application Support/Bientot`, through the existing
  `DataDirectory::user(local_app_data)` with `local_app_data` returning
  `~/Library/Application Support`. Logs stay in the data folder, as on the
  other platforms. Not sandboxed, so no container path.
- **Language.** `Locale.preferredLanguages` is « a list of the user's
  preferred languages »; Apple notes that `Bundle` combines it with the
  languages the app supports. The rule of Windows (first French or English
  language, else English) applies to that list. System Settings lets a user
  set a language per app, stored as the app's `AppleLanguages` default;
  whether `preferredLanguages` reflects it for an app without `.lproj`
  folders is A-19.
- **Time zone.** IANA names, as on Linux (`TimeZone.current`, or
  `/etc/localtime`, which `jiff` reads). Windows names in imported
  ledgers resolve through the CLDR table the Linux work added.
- **Appearance.** GPUI's `window_appearance()` (R2).
- **Reduced motion.** `NSWorkspace.accessibilityDisplayShouldReduceMotion`
  (macOS 10.12 and later); changes come with
  `accessibilityDisplayOptionsDidChangeNotification` on the workspace's
  center. That is the `ReducedMotion` port.
- **VoiceOver.** `NSWorkspace.isVoiceOverEnabled` tells whether it runs;
  the names come from AccessKit (R2). Validation is A-18.
- **Opening files and folders.** GPUI's `open_url` and `reveal_path`
  (`NSWorkspace`), for `open_in_editor` and « Ouvrir le dossier ».
- **Fatal message.** Without a window, `show_fatal` uses an `NSAlert`
  through GPUI's prompt, or writes to standard error when AppKit is not
  up.
- **System description.** `ProcessInfo.operatingSystemVersion` (GPUI's
  `os_version`) and the architecture. The model name and serial number are
  not read (FR-031).
- **Final paths.** `NoFinalPathCheck`, as on Linux. APFS firmlinks do not
  affect the data folder.

## R13. App bundle, signing and notarization

**Bundle layout.**

```text
Bientôt.app/
└── Contents/
    ├── Info.plist
    ├── MacOS/
    │   ├── bientot          # the cargo executable
    │   ├── UpdateMac        # Velopack's updater
    │   └── sq.version       # Velopack's manifest
    ├── Resources/
    │   ├── Bientot.icns
    │   ├── THIRD-PARTY-NOTICES.txt
    │   └── LICENSE
    └── _CodeSignature/
```

The Velopack crate locates an installed app by finding `.app/` in the
executable path and requires `Contents/MacOS/UpdateMac` and `sq.version`
(`velopack` 1.2.161, `src/locator.rs`, `auto_locate_app_manifest` under
`cfg(target_os = "macos")`).

**`Info.plist` keys** (`contracts/packaging.md`): `CFBundleIdentifier` (Q4),
`CFBundleName`, `CFBundleDisplayName`, `CFBundleExecutable = bientot`,
`CFBundleShortVersionString` and `CFBundleVersion` from the release
version, `CFBundlePackageType = APPL`, `CFBundleIconFile`,
`LSMinimumSystemVersion` (Q1; « the minimum version of the operating
system required for the app to run »), `LSUIElement = true`,
`LSApplicationCategoryType = public.app-category.productivity`,
`NSHumanReadableCopyright`. No usage-description key: Bientôt asks for no
protected resource.

**Hardened runtime.** « To upload a macOS app to be notarized, you must
enable the Hardened Runtime capability. » It disallows JIT and unsigned
executable memory unless an entitlement allows them; plug-ins « inherit the
entitlements of their host executable ». Bientôt's plugins are WebAssembly
run by the `wasmi` interpreter (spec 003), which generates no machine code,
so no exception entitlement is needed (A-21, T051). The entitlements file
is empty of exceptions.

**Developer ID.** « You can create up to five Developer ID Application
certificates ». « As long as your Developer ID certificate was valid when
you compiled your app, then users can download and run your app, even
after the expiration date of the certificate. However, you'll need a new
certificate to sign updates ». « Any Developer ID app signed with a
certificate that has been revoked can no longer be installed nor launch ».
« If your membership expires, users can still download, install, and run
your applications that are signed with Developer ID. » The certificate's
common name is the account holder's: an individual membership shows the
owner's legal name in Gatekeeper's dialog and in `codesign -dv`. The owner
chose the individual membership (Q11); this is recorded so that it
surprises no one.

**Notarization.** Requirements: every executable signed with a Developer
ID certificate, the hardened runtime, a secure timestamp, no
`com.apple.security.get-task-allow`, the macOS 10.9 SDK or later.
« Beginning in macOS 10.15, all software built after June 1, 2019, and
distributed with Developer ID must be notarized. » `notarytool submit
--wait` uploads a ZIP, disk image or flat package; « Notarization completes
for most software within 5 minutes, and for 98 percent of software within
15 minutes ». `stapler staple` attaches the ticket to an app, disk image or
package, « so that Gatekeeper can find the ticket even when a network
connection isn't available »; a ZIP cannot be stapled, only its contents.
Apple asks to « limit notarizations to 75 per day »; one nightly release is
far below it. Credentials for `notarytool`: an Apple ID with an
app-specific password, or an App Store Connect API key, the latter tied to
the team and not to a person's password. The owner chose the API key
(Q10).

**CI.** Velopack's signing page gives the GitHub Actions recipe: the
Developer ID certificates exported as base64 `.p12` secrets, a temporary
keychain created on the runner, `xcrun notarytool store-credentials` into
a profile, then `vpk pack … --signAppIdentity "Developer ID Application:
<name>" --signInstallIdentity "Developer ID Installer: <name>"
--notaryProfile <profile> --keychain <path>`, and the keychain deleted at
the end. Bientôt publishes no `.pkg` (Q5), so it needs the application
identity only. `--signEntitlements` supplies our entitlements file. By default
Velopack « signs all binaries inside the bundle ». The repository already
keeps Store secrets in a `release` environment with a reviewer
(`.github/workflows/store-package.yml`, job with `environment: release`);
the macOS signing step uses the same environment (FR-029).

## R14. Updates: Velopack or Sparkle

**Velopack.** Its macOS page: `vpk pack` builds a `.app` from a folder or
takes one with `--packDir`, produces a signed `.pkg` installer that lets
the user pick `/Applications` or `~/Applications`, and a portable `.zip`;
a DMG can be built from the portable package. `--bundleId` sets the
identifier; `--plist` supplies a whole `Info.plist` (exclusive with
`--bundleId`); `--icon` takes an `.icns`. Packages download to
`~/Library/Caches/velopack/{packId}/packages`; on apply « the `.app` is
extracted and replaced »; « if the app is in `/Applications`, the updater
uses AppleScript to request elevation »; the bundle « doesn't need to be in
`/Applications` to update, and it still updates if the user moves it ». The
App Sandbox « is not supported ». The default channel on macOS is `osx`
(`velopack` 1.2.161, `src/constants.rs`).

`crates/bientot-app/src/platform/direct.rs` already runs Velopack's hooks,
daily check, download and « Restart now » for `Setup.exe` and the
AppImage, compiled with the `updates` feature into each backend that
includes it. The macOS backend includes it the same way.

**Sparkle** is the usual updater of Mac apps outside the Store. It is an
Objective-C framework embedded in the bundle, with its own EdDSA-signed
appcast. Using it would mean a second update pipeline, a second feed
format, an embedded framework to sign, and Objective-C glue, beside a
Velopack pipeline that already serves two platforms from the same release
job and feed host.

Recommendation: Velopack. Risk: Velopack's macOS path is less used than
Sparkle's; A-16 and the M6 pre-release test settle it before the launch.

## R15. Architectures and minimum version

- **Rust.** `aarch64-apple-darwin` is Tier 1. Rust 1.90 demoted
  `x86_64-apple-darwin` to Tier 2 with host tools, citing « GitHub ending
  free macOS x86_64 runners for public repositories and Apple's move away
  from x86_64 »; the standard library is still built but « automated tests
  of these components are no longer guaranteed to be run ».
- **Apple.** At WWDC 2025 Apple said macOS 26 Tahoe is the last major
  version for Intel Macs; macOS 27 (released 14 September 2026) runs on
  Apple silicon only (MacRumors, 18 April 2026, and its release-date
  article).
- **GitHub.** The hosted runner reference lists arm64 images `macos-latest`,
  `macos-15`, `macos-26` (3 CPU, 7 GB) and Intel images `macos-15-intel`,
  `macos-26-intel` (4 CPU, 14 GB). GitHub's changelog says Intel macOS
  support ends when the macOS 15 image retires, in autumn 2027. « Use of the
  standard GitHub-hosted runners is free and unlimited on public
  repositories »; the repository is public.
- **Universal binary.** `lipo` can join an arm64 and an x86_64 executable
  into one file. It doubles the executable and the update packages, and
  the x86_64 half would be built on a Tier 2 target and tested on a runner
  image that GitHub retires in 2027.

Recommendation: arm64 only (Q2), minimum macOS 15 (Q1). Every Apple
silicon Mac can run macOS 15. Apple patches macOS 15, 26 and 27 in December
2026, and CI can test 15 and 26. `SMAppService` sets a hard floor at 13;
14 would add Macs that stayed on Sonoma, untestable in CI. The owner chose
both (Q1, Q2). CI tests macOS 15 on the `macos-15` runner; the owner's Mac
runs macOS 27 (Q9), so no real Mac checks macOS 15 or 26.

## R16. App Sandbox and the Mac App Store

App Store Review Guideline 2.4.5 requires Mac App Store apps to « be
appropriately sandboxed », to « use the Mac App Store to distribute
updates; other update mechanisms are not allowed », and not to
« auto-launch or have other code run automatically at startup or login
without consent ». « To distribute a macOS app through the Mac App Store,
you must enable the App Sandbox capability. » Guideline 2.5.2 bars
downloading code « which introduces or changes features or functionality »,
while 3.1.1 lets Mac App Store apps « host plug-ins or extensions that are
enabled with mechanisms other than the App Store ».

What the sandbox would cost Bientôt, each to be proven before a Store
build: running `pmset` (process execution is limited in the sandbox), the
undocumented distributed notifications, the Velopack updater (unsupported
in a sandbox), and a data folder inside the app's container instead of
`~/Library/Application Support/Bientot`. Plugins are probably acceptable
under 3.1.1, after review.

On Windows the Store build exists because the Store signs for free and an
individual cannot get Azure Artifact Signing (`docs/code-signing.md`). On
macOS the owner pays for Developer ID, which already removes the
Gatekeeper warning. A Store build would be a second product with its own
restrictions and review.

Recommendation: ship outside the Mac App Store only (Q3). Revisit when the
usage signal shows Mac users asking for it. The owner chose it (Q3).

## R17. CI on macOS

- **Job.** `Rust on macOS` on `macos-15` (arm64): format check is not
  repeated; `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test --workspace --locked`, a release build with its size against
  20 MB, the hostile plugin corpus, and a headless start if A-20 holds.
  The macOS job runs on the path filter of `Rust`.
- **Cross-lint from Ubuntu.** The `Rust` job lints for Windows with
  `cargo clippy --target x86_64-pc-windows-msvc`. A macOS cross-lint from
  Linux needs the macOS SDK, whose license restricts use to Apple
  hardware; the native job replaces it.
- **Cost.** Free on a public repository (R15). A macOS job is slower to
  start than an Ubuntu one; the job uses the same dependency cache action
  as the others.
- **Release.** `release.yml` gains a `build-macos` job on `macos-15` that
  builds, packs, signs, notarizes and staples, behind the `release`
  environment, then hands the files to `publish`.

## R18. Room for spec 007

`NSLocalNetworkUsageDescription` (macOS 11 and later) is « a message that
tells people why the app is requesting access to the local network. Any
app that uses the local network, directly or indirectly, should include
this description. This includes apps that use Bonjour… as well as direct
unicast or multicast connections to local hosts. » Spec 007 adds it with
the code that opens such connections. Without the App Sandbox, no network
entitlement is needed. Tailscale addresses are routed through the
Tailscale interface; whether macOS counts them as « local network » is a
question for spec 007.

## Spike results (M2)

Not run yet. Tasks T020 to T024 fill this section with the date, the Mac
model, the macOS version and the build, then correct the parity matrix and
`contracts/macos-backends.md` where an assumption failed.

## Validation results

None yet. Each **[DESKTOP]** task and each run of `quickstart.md` adds a
row here: date, Mac model, macOS version, build, step, result. The Mac is
the owner's Apple silicon MacBook with a notch, on macOS 27, with a second
display (Q9).

## Sources

Read on 12 December 2026. Apple documentation pages were read through
their JSON form under `developer.apple.com/tutorials/data/documentation/`,
which serves the same text as the page.

Apple documentation:

- NSApplication.ActivationPolicy.accessory:
  <https://developer.apple.com/documentation/appkit/nsapplication/activationpolicy-swift.enum/accessory>
- LSUIElement:
  <https://developer.apple.com/documentation/bundleresources/information-property-list/lsuielement>
- LSMinimumSystemVersion:
  <https://developer.apple.com/documentation/bundleresources/information-property-list/lsminimumsystemversion>
- LSMultipleInstancesProhibited:
  <https://developer.apple.com/documentation/bundleresources/information-property-list/lsmultipleinstancesprohibited>
- NSLocalNetworkUsageDescription:
  <https://developer.apple.com/documentation/bundleresources/information-property-list/nslocalnetworkusagedescription>
- NSStatusBar, NSStatusBar.system, NSStatusItem, isVisible, behavior,
  removalAllowed:
  <https://developer.apple.com/documentation/appkit/nsstatusbar>,
  <https://developer.apple.com/documentation/appkit/nsstatusbar/system>,
  <https://developer.apple.com/documentation/appkit/nsstatusitem>,
  <https://developer.apple.com/documentation/appkit/nsstatusitem/isvisible>,
  <https://developer.apple.com/documentation/appkit/nsstatusitem/behavior-swift.property>,
  <https://developer.apple.com/documentation/appkit/nsstatusitem/behavior-swift.struct/removalallowed>
- NSImage.isTemplate:
  <https://developer.apple.com/documentation/appkit/nsimage/istemplate>
- effectiveAppearance:
  <https://developer.apple.com/documentation/appkit/nsappearancecustomization/effectiveappearance>
- CGEventSource.secondsSinceLastEventType, kCGAnyInputEventType,
  hidSystemState, combinedSessionState:
  <https://developer.apple.com/documentation/coregraphics/cgeventsource/secondssincelasteventtype(_:eventtype:)>,
  <https://developer.apple.com/documentation/coregraphics/kcganyinputeventtype>,
  <https://developer.apple.com/documentation/coregraphics/cgeventsourcestateid/hidsystemstate>,
  <https://developer.apple.com/documentation/coregraphics/cgeventsourcestateid/combinedsessionstate>
- CGSessionCopyCurrentDictionary, kCGSessionOnConsoleKey:
  <https://developer.apple.com/documentation/coregraphics/cgsessioncopycurrentdictionary()>,
  <https://developer.apple.com/documentation/coregraphics/kcgsessiononconsolekey>
- NSWorkspace notifications (willSleep, didWake, screensDidSleep,
  screensDidWake, sessionDidResignActive, sessionDidBecomeActive):
  <https://developer.apple.com/documentation/appkit/nsworkspace/willsleepnotification>,
  <https://developer.apple.com/documentation/appkit/nsworkspace/didwakenotification>,
  <https://developer.apple.com/documentation/appkit/nsworkspace/screensdidsleepnotification>,
  <https://developer.apple.com/documentation/appkit/nsworkspace/screensdidwakenotification>,
  <https://developer.apple.com/documentation/appkit/nsworkspace/sessiondidresignactivenotification>,
  <https://developer.apple.com/documentation/appkit/nsworkspace/sessiondidbecomeactivenotification>
- NSApplicationProtectedDataDidBecomeAvailable and WillBecomeUnavailable:
  <https://developer.apple.com/documentation/foundation/nsnotification/name-swift.struct/nsapplicationprotecteddatadidbecomeavailable>
- accessibilityDisplayShouldReduceMotion, isVoiceOverEnabled:
  <https://developer.apple.com/documentation/appkit/nsworkspace/accessibilitydisplayshouldreducemotion>,
  <https://developer.apple.com/documentation/appkit/nsworkspace/isvoiceoverenabled>
- applicationShouldHandleReopen(_:hasVisibleWindows:):
  <https://developer.apple.com/documentation/appkit/nsapplicationdelegate/applicationshouldhandlereopen(_:hasvisiblewindows:)>
- ProcessInfo.beginActivity, userInitiated,
  userInitiatedAllowingIdleSystemSleep, background:
  <https://developer.apple.com/documentation/foundation/processinfo/beginactivity(options:reason:)>,
  <https://developer.apple.com/documentation/foundation/processinfo/activityoptions/userinitiatedallowingidlesystemsleep>
- Locale.preferredLanguages, TimeZone.current, application support
  directory:
  <https://developer.apple.com/documentation/foundation/locale/preferredlanguages>,
  <https://developer.apple.com/documentation/foundation/timezone/current>,
  <https://developer.apple.com/documentation/foundation/filemanager/searchpathdirectory/applicationsupportdirectory>
- UNUserNotificationCenter, requestAuthorization, the delegate's
  didReceive and willPresent:
  <https://developer.apple.com/documentation/usernotifications/unusernotificationcenter>,
  <https://developer.apple.com/documentation/usernotifications/unusernotificationcenter/requestauthorization(options:completionhandler:)>,
  <https://developer.apple.com/documentation/usernotifications/unusernotificationcenterdelegate/usernotificationcenter(_:didreceive:withcompletionhandler:)>,
  <https://developer.apple.com/documentation/usernotifications/unusernotificationcenterdelegate/usernotificationcenter(_:willpresent:withcompletionhandler:)>
- SMAppService, mainApp, register(), status, requiresApproval, notFound,
  openSystemSettingsLoginItems():
  <https://developer.apple.com/documentation/servicemanagement/smappservice>,
  <https://developer.apple.com/documentation/servicemanagement/smappservice/mainapp>,
  <https://developer.apple.com/documentation/servicemanagement/smappservice/register()>,
  <https://developer.apple.com/documentation/servicemanagement/smappservice/status-swift.enum/requiresapproval>,
  <https://developer.apple.com/documentation/servicemanagement/smappservice/opensystemsettingsloginitems()>
- Notarizing macOS software before distribution; Customizing the
  notarization workflow; Hardened Runtime; App Sandbox:
  <https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution>,
  <https://developer.apple.com/documentation/security/customizing-the-notarization-workflow>,
  <https://developer.apple.com/documentation/security/hardened-runtime>,
  <https://developer.apple.com/documentation/security/app-sandbox>
- Developer ID support page:
  <https://developer.apple.com/support/developer-id/>
- App Store Review Guidelines (2.4.5, 2.5.2, 3.1.1):
  <https://developer.apple.com/app-store/review/guidelines/>
- Apple developer forums, « Supported APIs for macOS screen-lock state and
  graphical-session binding » (thread 850327, October 2026):
  <https://developer.apple.com/forums/thread/850327>
- Apple developer forums, macOS 26 « Allow in the Menu Bar » (threads 792456
  and 794920), search results only:
  <https://developer.apple.com/forums/thread/792456>,
  <https://developer.apple.com/forums/thread/794920>
- Apple Support, « How to adjust an app's settings to appear below the
  camera area »: <https://support.apple.com/en-us/102125>

Other sources:

- Velopack, macOS packaging and code signing:
  <https://docs.velopack.io/packaging/operating-systems/macos>,
  <https://docs.velopack.io/packaging/signing>
- GitHub, hosted runners reference:
  <https://docs.github.com/en/actions/reference/runners/github-hosted-runners>
- GitHub changelog, « macOS 13 runner image is closing down » (Intel
  support ends with the macOS 15 image, autumn 2027), search result:
  <https://github.blog/changelog/2025-09-19-github-actions-macos-13-runner-image-is-closing-down/>
- Rust blog, « Demoting x86_64-apple-darwin to Tier 2 with host tools »:
  <https://blog.rust-lang.org/2025/08/19/demoting-x86-64-apple-darwin-to-tier-2-with-host-tools>
- MacRumors, « macOS 27 Will Mark the End of an Era », 18 April 2026:
  <https://www.macrumors.com/2026/04/18/macos-27-compatibility-change/>
- Chromium, `ui/base/idle/idle_mac.mm`:
  <https://chromium.googlesource.com/chromium/src/+/d4afc97b7/ui/base/idle/idle_mac.mm>
- `pmset(1)`: <https://www.unix.com/man-page/osx/1/pmset/>, search result
  only.
- Crate sources from crates.io: `gpui-pre-macos` 0.3.9 (`platform.rs`,
  `window.rs`, `display.rs`, `system_notifications.rs`, `Cargo.toml`),
  `gpui-pre-platform` 0.3.9, `tray-icon` 0.27.0 (`README.md`, `src/lib.rs`,
  `src/platform_impl/macos/mod.rs`, `Cargo.toml`), `velopack` 1.2.161
  (`src/locator.rs`, `src/constants.rs`).

Not verified by any source here and stated from general knowledge, each
checked by its task: the `keyAELaunchedAsLogInItem` Apple event parameter
(T041), `CLOCK_UPTIME_RAW` against the Windows tick count (T030), the
console `utmpx` record (T035), the `CGSSessionScreenIsLocked` key (T031),
the URL that opens the notification settings (T043), the unified log's
privacy of loginwindow messages (T035), App Translocation of downloaded
apps (T041), the macOS SDK license terms that rule out cross-linting
from Linux (T010), the D-U-N-S number Apple asks of organizations (Q11;
moot, since the individual membership signs), and the French names of
System Settings panes (T027).
