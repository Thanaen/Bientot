# Feature Specification: macOS support

**Feature Branch**: `006-macos-support`

**Created**: 2026-12-12

**Status**: Approved: the owner answered the open questions of `lots.md`,
the last on 2026-12-21 (« Clarifications » below).

**Input**: Lot M0 of epic #345 (issue #346). Bientôt runs on macOS as a
native, signed and notarized app, a platform of the same standing as Windows
and Linux (constitution, Principle VII). This document says what « the same
product on a Mac » means, feature by feature, and where macOS cannot give
the same thing. Multi-machine sync is spec 007 and is not designed here.

## Clarifications

### Decisions made before this spec (epic #345)

The owner made these decisions when opening the epic. They are not open
questions.

- Bientôt ships a native macOS version, signed with a Developer ID
  certificate and notarized by Apple, under the owner's paid Apple Developer
  Program membership.
- macOS comes first. Multi-machine sync comes after it, in spec 007. Two
  computers will pair, then talk directly over the local network, with
  Tailscale as the fallback route. Spec 006 only leaves room for that work
  (« Room for spec 007 » below); it designs no transport, no pairing and no
  per-machine identity.
- Delivery follows the lots of epic #345: M1 build and tests in every pull
  request on a GitHub macOS runner; M2 the menu bar icon, its menu and the
  flyout; M3 activity detection, lock, unlock, sleep and resume; M4
  reminders, start at sign-in and single instance; M5 the app bundle,
  Developer ID signing and notarization in CI, with the secrets in the
  `release` environment; M6 in-app updates; M7 release, site and usage
  signal; M8 the launch.

### Answers to Q1–Q13 (2026-12-21)

The owner answered Q1 to Q13 of `lots.md`, one at a time: Q1 on
2026-12-13, Q2 on 2026-12-17, the others on 2026-12-21. Every answer is the
recommended one. Q9 adds one fact: the owner's Mac runs macOS 27, not the
minimum version.

- Q1: the minimum is macOS 15 Sequoia (`LSMinimumSystemVersion` 15.0).
- Q2: Apple silicon only. An Intel Mac cannot open the app.
- Q3: direct download only, signed with Developer ID and notarized. No Mac
  App Store build, so no App Sandbox.
- Q4: the bundle identifier is `dev.bientot.Bientot`, the Linux app id.
- Q5: the download is a disk image holding the app, signed, notarized and
  stapled, with a link to Applications. No `.pkg` is published, so no
  Developer ID Installer certificate is needed.
- Q6: one release for all platforms or none. Mac files ship in releases as
  « preview » from M7, unlisted on the site until the launch (T086).
- Q7: « Avant Bientôt » covers the login to the first start, minus known
  sleep, as one provisional review that says locks are unknown, as on Linux
  (D-026). This is recorded as D-027.
- Q8: lock and unlock come from `com.apple.screenIsLocked` and
  `com.apple.screenIsUnlocked`, which Apple does not document. When they do
  not arrive, the lock state is unknown (FR-013). T031 checks them again on
  each major version of macOS.
- Q9: the **[DESKTOP]** tasks run on the owner's Apple silicon MacBook with a
  notch, with a second display. That Mac runs macOS 27, not macOS 15, so
  every check by hand runs on macOS 27. macOS 15 is covered only by the CI
  runner `macos-15`, a virtual machine with no lid, no notch and no real
  sleep. No real Mac runs macOS 15 or 26. Claude drives the MacBook remotely
  when the owner connects it, as the Linux virtual machines of spec 005.
- Q10: CI notarizes with an App Store Connect API key, kept in the `release`
  environment.
- Q11: the owner's individual Apple Developer membership signs the app.
  Gatekeeper and `codesign -dv` show the account holder's legal name.
- Q12: constitution 1.4.0 is ratified as written in `plan.md` (T003).
- Q13: the app is `Bientôt.app` in the Finder. The executable inside stays
  `bientot`.

## Background: where the code stands

Checked on `main` at `ecda64c` (`research.md`, R1).

1. **No macOS code exists.** `crates/bientot-app/src/platform/mod.rs`
   selects `null.rs` for every system other than Windows and Linux. A macOS
   build would compile against ports that answer « unknown » and count no
   time. CI never builds for macOS.
2. **The ports exist.** Spec 005 put every system call behind a trait of
   `crates/bientot-platform/src/`: `LastInputProbe` (`activity.rs`),
   `LifecycleSource` (`lifecycle.rs`), `PowerBoundaryLog`
   (`power_history.rs`), `SessionBoundaryLog` (`session_history.rs`),
   `Notifier` and `NotificationClicks` (`notifications.rs`), `StartupPort`
   (`startup.rs`), `InstanceLock` (`single_instance.rs`), `Tray`
   (`tray.rs`), `Desktop` (`placement.rs`), `ReducedMotion` (`motion.rs`),
   `SystemLocale` (`locale.rs`), `SystemInfo` (`system.rs`). A macOS backend
   implements these and adds no new kind of port.
3. **GPUI already runs on macOS.** The pinned `gpui-pre-platform` 0.3.9
   selects `gpui-pre-macos` on macOS: AppKit windows drawn with Metal, an
   accessory activation policy with no Dock icon, borderless pop-up panels,
   system notifications through `UNUserNotificationCenter`, and AccessKit
   for VoiceOver (`research.md`, R2).
4. **The tray crate already supports macOS.** The Windows backend draws its
   icon with `tray-icon` 0.27 (`crates/bientot-app/src/platform/windows/tray.rs`).
   The same crate creates an `NSStatusItem` on macOS, with a menu, a
   tooltip, template images and the item's position on screen
   (`research.md`, R3).
5. **Some shared code assumes two systems.** `platform::WORDING` picks the
   Windows texts on every system but Linux. `null.rs` gives an XDG data
   folder. `InstallKind` and the usage-signal `Channel` know no Mac build.
   `scripts/check-platform-cfg.sh` allows platform conditions in
   `bientot-windows`, `bientot-linux` and the composition root only.

## Scope

In scope:

- Every feature of the Windows app on macOS, with each difference named in
  the parity matrix.
- A macOS job in every pull request, so that all three platforms compile,
  lint and test.
- One distribution outside the Mac App Store: a Developer ID signed,
  notarized and stapled app bundle that updates itself with Velopack, in the
  same release as Windows and Linux.
- The site, the usage signal, the documentation and the release notes for
  three platforms.

Out of scope:

- Multi-machine sync, pairing and any network permission it needs (spec 007).
- The Mac App Store (Q3).
- Intel Macs (Q2).
- macOS versions older than macOS 15 (Q1).
- Homebrew casks maintained by the project. A community cask is welcome
  and can point at the release files.
- A setting to hide the menu bar item or to show the remaining time as text
  in the menu bar. Windows has neither.
- Reading the foreground application or window title (not read on Windows
  either).
- Translations beyond French and English.

## Supported macOS

| Item | Value | Why |
| --- | --- | --- |
| Minimum version | macOS 15 Sequoia | The oldest version Apple still patches in December 2026, and the oldest image of GitHub's macOS runners: every supported version can be tested in CI. Every Apple silicon Mac runs it. `SMAppService` needs macOS 13 |
| Architecture | Apple silicon (arm64) only | macOS 27 runs on Apple silicon only; Rust demoted `x86_64-apple-darwin` to Tier 2; GitHub retires its Intel macOS runners in 2027 (`research.md`, R15) |
| Validation | The owner's Apple silicon MacBook with a notch, on macOS 27, with a second display, for every **[DESKTOP]** task; the GitHub `macos-15` runner for what CI can prove, and for macOS 15 | Lock, sleep, the notch, a second display and Gatekeeper need real hardware (Q9). No real Mac runs macOS 15 or 26: a behaviour that differs there and needs real hardware is not checked by hand |

## User Scenarios & Testing *(mandatory)*

### User Story 1: Windows and Linux stay exactly as they are (Priority: P1)

Camille uses Bientôt on Windows, Noé on Linux. The macOS work adds a
backend and touches shared code. Neither of them notices anything.

**Why this priority**: every macOS lot changes shared files
(`platform/mod.rs`, the string table, `InstallKind`, the release workflow).
A regression on a platform with users costs more than any Mac feature
gains.

**Independent Test**: on each macOS lot, the existing `Rust`, `Rust on
Windows` and `Rust on Linux` jobs pass unchanged, and the screenshot scenes
of both platforms are identical to `main`.

**Acceptance Scenarios**:

1. **Given** any macOS lot, **When** it merges, **Then** the Windows and
   Linux executables differ only by shared code that every platform uses.
2. **Given** the screenshot scenes of Windows and Linux, **When** rendered
   before and after a macOS lot, **Then** every image is identical.
3. **Given** the usage signal of a Windows or Linux build, **When** macOS
   support ships, **Then** its body is byte-identical to today's.

---

### User Story 2: A day counted on a Mac (Priority: P1)

Inès works on a MacBook Air. She installs Bientôt, sees its icon in the menu
bar, and clicks it to see her day. Bientôt counts while she types, stops
when she walks away, locks the screen or closes the lid, and resumes when
she comes back, by the same rules as on Windows.

**Why this priority**: this is the product. Without it nothing else on
macOS matters.

**Independent Test**: on a real Mac, work, idle past the threshold, lock,
sleep, wake; compare the day with the expected timeline.

**Acceptance Scenarios**:

1. **Given** Bientôt starts, **When** the menu bar has room, **Then** its
   icon shows there with the state colour and shape of Windows, and the
   tooltip gives the remaining time.
2. **Given** a click on the icon, **When** the flyout opens, **Then** it
   sits just under the icon, inside the visible area of the display that
   holds that menu bar, and closes on Esc, on a click elsewhere, or on a
   second click on the icon.
3. **Given** a Control-click or a secondary click on the icon, **When** the
   menu opens, **Then** it holds the same entries in the same order as on
   Windows.
4. **Given** no keyboard or pointer input for longer than the idle
   threshold, **When** input resumes, **Then** the idle span is treated by
   the same rule as on Windows, with the same thresholds.
5. **Given** the screen locks and unlocks, or the Mac sleeps and wakes,
   **When** the day is recalculated, **Then** the lock and the sleep appear
   in the ledger with the same meaning as on Windows.
6. **Given** another user takes over the Mac with fast user switching,
   **When** Inès comes back, **Then** the time away counts as a lock, as on
   Windows.

---

### User Story 3: Bientôt says what this Mac cannot tell it (Priority: P1)

Inès refused notifications, or her menu bar is full and the notch hides
the icon, or a macOS update stopped reporting locks. Bientôt does not
pretend. It tells her what is missing, what it does instead, and never
counts time it cannot justify.

**Why this priority**: Principle II. A wrong count on macOS would be worse
than no Mac build.

**Independent Test**: refuse notifications on first use; fill the menu bar
on a notched MacBook; start Bientôt with lock reporting forced off in a test
build.

**Acceptance Scenarios**:

1. **Given** the user refused notifications, **When** a reminder is due,
   **Then** the flyout says that notifications are off for Bientôt and
   offers to open the notification settings, and the reminder is not
   recorded as shown.
2. **Given** the menu bar item is hidden (notch, full menu bar, or hidden in
   System Settings), **When** the user opens Bientôt again from the
   Applications folder, Spotlight or Launchpad, **Then** the flyout opens
   under the menu bar at the right of the main display.
3. **Given** macOS sends no lock notification on this version, **When** the
   screen locks, **Then** the day is accounted from activity alone and the
   diagnostic export says that lock state is unavailable.
4. **Given** no idle time can be read, **When** the day runs, **Then**
   nothing is counted automatically, the flyout says that activity cannot be
   detected, and manual declarations work.
5. **Given** any of these states, **When** the user exports diagnostics,
   **Then** the file names the macOS version, the architecture, the install
   kind and the backend used or missing for tray, idle, lock, history,
   notifications and start at sign-in.

---

### User Story 4: The comforts of every day (Priority: P2)

Inès gets the end-of-day reminder as a macOS notification, Bientôt starts
when she logs in, a second launch brings the first one forward, the language
and the light or dark appearance follow her Mac, VoiceOver reads it, and her
plugins run.

**Why this priority**: each is a feature Windows users have; none blocks
counting a day.

**Independent Test**: each scenario alone on one real Mac.

**Acceptance Scenarios**:

1. **Given** a reminder is due and notifications are allowed, **When** it
   fires, **Then** a notification shows with the Windows text, and a click
   on it opens the flyout while Bientôt runs.
2. **Given** « start at sign-in » is on, **When** the user logs in,
   **Then** Bientôt starts with its menu bar icon and no window, and Login
   Items in System Settings lists it.
3. **Given** the user turned Bientôt off in System Settings › General ›
   Login Items, **When** the settings open, **Then** they say so and offer a
   button that opens that page, as Windows does for Startup apps.
4. **Given** Bientôt runs, **When** it is launched again, from the Finder or
   with `open -n`, **Then** the running instance opens its flyout and no
   second process stays.
5. **Given** the system language is French or English, **When** Bientôt
   starts with the « System » language, **Then** it uses that language, by
   the Windows rule.
6. **Given** a plugin installed on Windows or Linux, **When** the same file
   is installed on the Mac, **Then** it runs with the same limits and the
   same result.

---

### User Story 5: Install, trust and stay up to date (Priority: P2)

Inès downloads Bientôt from the site, opens it, and macOS starts it without
a warning that the developer cannot be verified. A week later Bientôt
offers the new version and installs it as the Windows installer build does.

**Why this priority**: an app that macOS refuses to open has no user; an
app that does not update has no second week.

**Independent Test**: on a clean Mac, download the release file with a
browser (so it carries the quarantine attribute), install and open it;
publish a newer version; observe the update.

**Acceptance Scenarios**:

1. **Given** the downloaded file, **When** the user opens the app the
   first time, **Then** Gatekeeper shows at most its standard « downloaded
   from the Internet » confirmation, and no « cannot be verified » or
   « damaged » message, online or offline.
2. **Given** an installed copy, **When** a newer release exists and
   « Check for updates » is on, **Then** Bientôt downloads it, installs it
   at the next start or on « Restart now », and starts the new version, with
   the wording of the Windows installer build.
3. **Given** the app in `/Applications`, owned by an administrator, and a
   standard user, **When** an update installs, **Then** macOS asks for an
   administrator once or Bientôt says it cannot update; it never leaves a
   broken bundle.
4. **Given** the site on a Mac browser, **When** the user opens the download
   page, **Then** the Mac download is offered first and the other platforms
   second.

---

### User Story 6: Change computer, change system (Priority: P2)

Camille has a PC at the office and a Mac at home. Before sync exists (spec
007), she exports on one and imports on the other; her history, settings
and plugins arrive intact.

**Why this priority**: data that cannot follow its owner contradicts
Principle I.

**Independent Test**: export a real Windows data folder and a Linux one,
import each on the Mac, compare the week view; then the reverse.

**Acceptance Scenarios**:

1. **Given** a `.bientot` file from Windows or Linux, **When** imported on
   the Mac, **Then** every past day shows the same figures, in the same time
   zone.
2. **Given** a `.bientot` file from the Mac, **When** imported on Windows or
   Linux, **Then** the same holds.
3. **Given** an imported history, **When** the next day runs, **Then** the
   weekly credit and debt continue from it.

---

### User Story 7: The time before the first start (Priority: P3)

On the first start in a day already under way, Bientôt offers what it can
establish about the hours before, as a review to confirm, and says what it
cannot know. After a night's sleep or a reboot, it records them.

**Why this priority**: valuable on day one; the time is otherwise offered
for manual declaration.

**Independent Test**: first start at mid-day on a Mac that slept and woke
in the morning.

**Acceptance Scenarios**:

1. **Given** a readable power log, **When** Bientôt starts after the Mac
   slept while it was not running, **Then** the sleep is recorded with its
   real start and end.
2. **Given** no readable power log, **When** Bientôt starts, **Then** the
   current boot is recorded, earlier sleep is unknown, and the unknown time
   is offered for manual declaration.
3. **Given** a first start with a known login time, **When** the flyout
   opens, **Then** « Avant Bientôt » offers the time since login, minus
   known sleep, as provisional, with a text that says locked time is not
   known (decision D-027, Q7).
4. **Given** an unknown login time, **When** Bientôt first starts, **Then**
   nothing is rebuilt.

---

### User Story 8: A contributor cannot break another platform (Priority: P3)

Sacha fixes a bug on a Mac without a PC. The pull request tells them,
before review, whether Windows and Linux still compile, lint and pass their
tests; and the reverse for a Windows or Linux contributor.

**Why this priority**: it keeps three platforms equal after the launch.

**Independent Test**: open a pull request that breaks a macOS-only line
from Linux, and one that adds a macOS condition in shared code.

**Acceptance Scenarios**:

1. **Given** a change that breaks macOS-only code, **When** the pull
   request runs, **Then** the `Rust on macOS` check fails.
2. **Given** a `cfg(target_os = "macos")` added outside the platform code,
   **When** the pull request runs, **Then** the platform-condition gate
   fails and names the file and line.
3. **Given** a change to shared code, **When** the pull request runs,
   **Then** the tests of all three platforms run.

### Edge Cases

- **The notch or a full menu bar hides the item.** macOS hides status items
  that do not fit, and `NSStatusItem.isVisible` stays true when it does
  (`research.md`, R3). Bientôt cannot detect it. A second launch opens the
  flyout (US3, scenario 2); the help page says how to make room
  (Command-drag other items off, or hide items in System Settings › Menu
  Bar).
- **The user hides Bientôt in System Settings › Menu Bar** (macOS 26 and
  later): same as above; Bientôt keeps counting.
- **Several displays.** Each display can show the menu bar. The flyout
  opens under the item that was clicked, on that display, at that display's
  scale. With « Displays have separate Spaces » off, only one display shows
  the menu bar.
- **Spaces.** The flyout opens on the active Space and never switches Space
  (`NSWindowCollectionBehaviorCanJoinAllSpaces`, set by GPUI for pop-ups).
- **Full-screen apps.** The menu bar shows when the pointer reaches the top
  edge. The flyout opens over the full-screen app
  (`FullScreenAuxiliary`, set by GPUI) and does not leave full screen.
- **Stage Manager.** The flyout is a pop-up panel, not a window of a stage;
  it opens over the current stage and does not create one (A-3).
- **Fast user switching.** The session becomes inactive: treated as a lock
  (`NSWorkspace.sessionDidResignActiveNotification`). Bientôt of the other
  user runs in its own session and data folder.
- **App Nap.** An accessory app with no visible window may be throttled.
  The 5-second sampling may stretch; Bientôt measures the gap between
  samples and holds a process activity if needed, without preventing idle
  sleep (A-10).
- **Clamshell.** Closing the lid sleeps the Mac unless an external display,
  power and an input device are connected; then nothing changes and Bientôt
  keeps counting from input. Opening the lid wakes it: a sleep span, as on
  Windows.
- **Display sleep versus system sleep.** Display sleep alone is not a sleep
  and not a lock. It becomes a lock only when macOS locks the screen (the
  « Require password » setting); then the lock notification marks it (A-7).
- **Power Nap and dark wake.** The Mac wakes briefly while asleep with the
  display off. No input happens, so no time counts; the power log lists
  `DarkWake` lines, which the history reader ignores (`research.md`, R8).
- **Dark or light menu bar.** The menu bar follows the wallpaper and the
  appearance. The icon art reads on both: Bientôt draws for the appearance
  of the status button, or one art with its own contrast (A-5, panel
  review).
- **Apple silicon and Intel.** Bientôt ships arm64 only (Q2). macOS
  refuses to open an arm64-only app on an Intel Mac; the download page
  says that Bientôt needs a Mac with Apple silicon.
- **Rosetta.** An arm64 build never runs under Rosetta.
- **The app runs from the disk image or Downloads.** The disk image is
  read-only, and macOS may run a downloaded app from a randomized
  read-only path until it is moved (App Translocation).
  Bientôt still counts, says in Settings › Updates that it cannot update
  from there, and turning on start at sign-in asks to move it to
  Applications first (A-14).
- **The app is moved or renamed after start at sign-in was turned on.**
  `SMAppService` follows the bundle; the state is read again when the
  settings open.
- **The bundle is in `/Applications` and the user is not an administrator.**
  Updates ask for an administrator or report that they cannot install
  (US5, scenario 3).
- **The clock or the time zone changes** while running: as on Windows.
- **A Windows export with Windows time-zone names** imported on the Mac:
  days keep their zone, as on Linux.
- **Socket path length.** macOS limits a Unix socket path to 104 bytes. The
  single-instance socket goes to the user's temporary folder with a short
  name (A-15). The lock stays in the data folder, because macOS deletes
  files in the temporary folder that nobody has accessed for 3 days; the
  running owner binds its socket again if it is deleted.
- **No Metal device** (never on a supported Mac; possible in some virtual
  machines): Bientôt says it cannot start and why, never a silent exit.
- **Reduced motion, increased contrast, reduced transparency** set in
  System Settings: reduced motion is followed; the other two are checked by
  the panel against the flyout.
- **VoiceOver**: the flyout, the settings and the week are read with the
  same names as with Narrator (A-18).
- **Two copies of the app** (one in Downloads, one in Applications): one
  data folder, one instance; the second launch opens the first one's
  flyout.

## Requirements *(mandatory)*

### Functional Requirements

**Parity and structure**

- **FR-001**: Windows and Linux MUST behave identically before and after
  each macOS lot: same ledger rows for the same events, same screenshots,
  same package checks, same usage-signal bodies.
- **FR-002**: Every feature of the Windows app MUST exist on macOS with the
  same rules, texts and layout, except where the parity matrix says
  otherwise; each exception MUST state what the user sees.
- **FR-003**: Settings, ledger, transfer file and plugin files MUST keep one
  format on all three platforms and move between them in both directions
  without loss.
- **FR-004**: The supported macOS versions and architectures MUST be
  published in `docs/platforms.md`, and each release that touches the macOS
  shell MUST be validated on a real Mac with `quickstart.md`.

**Menu bar item and flyout**

- **FR-005**: Bientôt MUST show one menu bar item with the state icon of
  Windows, a tooltip with the remaining time, and the menu of Windows on a
  secondary click or Control-click; a primary click MUST open the flyout.
- **FR-006**: The flyout MUST open directly under the clicked item, inside
  the visible frame of the display that holds it, with the 12 px margin of
  Windows from the screen edge, on the active Space, over full-screen apps.
- **FR-007**: The flyout MUST close on Esc, on loss of focus and on a
  second click on the item.
- **FR-008**: Bientôt MUST NOT show a Dock icon or appear in the app
  switcher while only the menu bar item and the flyout are open. Settings,
  the week and « Corriger le temps… » MAY show as ordinary windows.
- **FR-009**: A launch while Bientôt runs MUST open the running instance's
  flyout, placed under the item when it is visible and under the menu bar
  at the right of the main display otherwise.

**Activity, session, power**

- **FR-010**: Activity MUST be detected from keyboard and pointer idle time
  alone, with the thresholds and rules of Windows. Bientôt MUST NOT ask for
  Accessibility or Input Monitoring permission and MUST NOT read what is
  typed, clicked or shown.
- **FR-011**: When idle time cannot be read, Bientôt MUST count nothing
  automatically, say so in the flyout, and keep manual declarations.
- **FR-012**: Lock, unlock, sleep, wake and the session becoming inactive
  MUST be recorded with the meaning they have on Windows.
- **FR-013**: When macOS reports no lock state, the session state MUST be
  unknown, the accounting MUST rest on activity alone, and the diagnostics
  MUST say so.
- **FR-014**: At each start, past sleep and shutdown MUST be recorded when
  the system lets the user read them, and left unknown otherwise; time is
  never invented. A past shutdown is recorded through the boot that
  follows it, not from a shutdown line of the power log.
- **FR-015**: The first-start rebuild MUST follow decision D-027 and MUST
  always be a review the user confirms.
- **FR-016**: Bientôt MUST NOT need administrator rights to run, to count
  time or to start at sign-in.

**Everyday integration**

- **FR-017**: Reminders MUST be macOS notifications with the Windows texts;
  a click MUST open the flyout while Bientôt runs; a refusal MUST be shown
  with a way to the notification settings, and a refused reminder MUST NOT
  be recorded as shown.
- **FR-018**: « Start at sign-in » MUST be offered with truthful states
  (on, off, off in Login Items, unavailable), MUST start Bientôt without a
  window, and MUST offer to open Login Items when only System Settings can
  turn it back on.
- **FR-019**: One instance MUST run per data folder; a second launch MUST
  hand its request to the first and exit.
- **FR-020**: All data MUST live under one folder,
  `~/Library/Application Support/Bientot`, shown in the settings and
  openable in the Finder from there.
- **FR-021**: No text shown on macOS names Windows or Linux, and no text
  shown elsewhere names macOS; texts that differ are listed in
  `contracts/copy.md`.
- **FR-022**: Light or dark appearance and reduced motion MUST follow the
  system; the interface language MUST be resolved by the same rule on all
  three platforms.
- **FR-023**: Plugins MUST install, run, be limited and be revoked the same
  way on all three platforms.
- **FR-024**: Keyboard use and screen-reader names MUST match Windows,
  with Command in place of Ctrl in every shortcut and its hint.

**Distribution**

- **FR-025**: The macOS release file MUST be an app bundle signed with the
  project's Developer ID Application certificate, with the hardened
  runtime and a secure timestamp, notarized by Apple and stapled, so that
  Gatekeeper opens it offline.
- **FR-026**: The app MUST update itself under the existing update setting
  and wording, from the same feed host as the other Velopack builds.
- **FR-027**: The site MUST offer the right download for the visitor's
  platform and always show the others.
- **FR-028**: One release MUST carry all three platforms under one version;
  release notes MUST mark lines that concern one platform.
- **FR-029**: The signing certificate and the notarization credentials
  MUST live only in the `release` environment of the repository, used only
  by the release job.

**Trust and quality**

- **FR-030**: No information leaves the Mac that does not leave a Windows
  computer: the usage signal gains one channel value and no field, listed in
  the privacy document before the code sends it.
- **FR-031**: The diagnostic export MUST name the macOS version, the
  architecture, the install kind and each backend in use, and nothing
  personal beyond what the Windows export holds (no computer name, no
  serial number, no user name).
- **FR-032**: Every pull request MUST compile, lint and test all three
  platforms, and MUST be refused when it adds a platform condition outside
  the platform code.
- **FR-033**: The macOS executable MUST stay under 20 MB, start in under
  1 s and rest under 60 MB of memory, measured as on Windows.
- **FR-034**: README, contributor guide, privacy, code signing and help
  MUST describe all three platforms.

### Key Entities

- **Platform**: Windows, Linux or macOS; fixes which backends exist.
- **Install kind**: gains `MacApp`, the Velopack app bundle outside the Mac
  App Store; fixes updates, start at sign-in and the usage-signal channel.
- **Backend**: one way to provide a capability (tray, placement, idle,
  lock, history, notification, start at sign-in); named in the diagnostics.
- **Capability state**: available, or unavailable with a reason the user is
  shown.
- **Bundle identity**: the bundle identifier (Q4) and the Developer ID team
  that signs it. Both fix the notification permission, the Login Items
  entry and what Gatekeeper trusts; they cannot change after the launch
  without the user granting them again.

## Parity matrix

« Same » means the acceptance scenarios of Windows pass unchanged. The API
column names the macOS mechanism; `research.md` gives the source of each.

| Feature | Windows | Linux | macOS | macOS API, or why it differs |
| --- | --- | --- | --- | --- |
| Accounting rules, credit, debt, week | Reference | Same | Same | Shared code |
| Settings, onboarding, week, palette, adjustments | Reference | Same | Same | Shared code, GPUI |
| Tray icon | Notification area | StatusNotifierItem; window mode without a host | Same, in the menu bar | `NSStatusItem` through `tray-icon` 0.27, the crate Windows uses |
| Icon colours and shape | Follow the taskbar theme | One outlined icon for any panel | Same as Windows, following the menu bar's appearance (A-5) | The status button's `effectiveAppearance`; panel decides colour versus template image |
| Item hidden by the notch or a full menu bar | Overflow area, always reachable | Depends on the host | **Different**: hidden, and macOS does not tell the app; a second launch opens the flyout (FR-009) | `isVisible` stays true when hidden for lack of space |
| Tooltip with remaining time | Yes | Where the host shows tooltips | Same | `NSStatusBarButton.toolTip` |
| Primary click opens the flyout | Yes | Same | Same | `tray-icon` click event, menu not shown on left click |
| Secondary-click menu | Yes | Same | Same, also on Control-click (A-1) | `NSMenu` built by `tray-icon` |
| Flyout position | Corner of the work area, clicked monitor | Corner, or where the compositor places it | **Different**: under the item, right edges aligned, clamped to the display's visible frame | Item rect from `tray-icon`; `NSScreen.visibleFrame` through GPUI's `visible_bounds` |
| Flyout closes on Esc, focus loss, second click | Yes | Same | Same (A-2) | GPUI `WindowKind::PopUp`: a non-activating `NSPanel` |
| Flyout over full-screen apps, on every Space | n/a | n/a | Yes | `CanJoinAllSpaces`, `FullScreenAuxiliary`, set by GPUI |
| Rounded corners and shadow | Drawn by Windows | Drawn by the app | Drawn by the app | Transparent borderless panel; `Frame::App` |
| Per-display scale | Yes | Yes except X11 | Same | Backing scale per screen |
| No Dock icon | n/a (no taskbar button) | n/a | Same as Windows | `ActivationPolicy::Accessory` in GPUI, `LSUIElement` in `Info.plist` |
| Activity from input idle time | `GetLastInputInfo` | Four backends | Same | `CGEventSourceSecondsSinceLastEventType(hidSystemState, kCGAnyInputEventType)` (A-6) |
| No idle interface | Never happens | Possible | Not expected; handled as on Linux (FR-011) | Call returns no reading |
| Lock and unlock, live | Session notifications | logind `LockedHint` where set | Same if A-7 holds; otherwise **unavailable**: state unknown, activity alone (Q8) | `com.apple.screenIsLocked`, `com.apple.screenIsUnlocked` distributed notifications, undocumented |
| Sleep and wake, live | Power broadcasts | logind | Same | `NSWorkspace.willSleepNotification`, `didWakeNotification` |
| Display sleep alone | Not counted as sleep | Same | Same | `screensDidSleepNotification` is logged, not recorded |
| Switch user, remote disconnect | Counted as a lock | Same | Same | `NSWorkspace.sessionDidResignActiveNotification`, `sessionDidBecomeActiveNotification` |
| Power history at start | System log | Journal when readable | Same when the power log is readable (A-11); otherwise current boot only | `pmset -g log`; boot time from `sysctl kern.boottime` |
| « Avant Bientôt » at first start | Rebuilt from logon, lock, unlock | From session opening minus sleep (D-026) | **Different**: as Linux (D-027, Q7); macOS keeps no readable record of past locks | Login time from the console login record (A-12) |
| Reminders | Toasts | Notification service | Same, after macOS asks the user once | `UNUserNotificationCenter` through GPUI; needs a signed bundle |
| Notifications refused | Shown | Shown | Shown, with a button to the notification settings | `getNotificationSettings` |
| Click on a reminder while running | Opens the flyout | Same | Same (A-13) | `UNUserNotificationCenterDelegate` through GPUI |
| Click on an old reminder after Bientôt quit | Restarts Bientôt | May do nothing | Same as Windows (A-13) | Launch Services opens the app |
| Start at sign-in | Run key or Store task | Autostart entry | Same | `SMAppService.mainApp` (macOS 13 and later) |
| « Open Startup apps » link | Yes | Hidden | Same, opens Login Items | `SMAppService.openSystemSettingsLoginItems()` |
| Startup turned off by the user in the system | Shown | Does not exist | Same as Windows | Status `requiresApproval` |
| Startup set by policy | Shown | Does not exist | Same as Windows where MDM manages login items (A-14) | Status after a managed profile |
| Sign-in launch starts hidden | `--worktime-windows-startup` or task id | `--autostart` | Same (A-14) | Launch-as-login-item Apple event; no arguments with `SMAppService` |
| Single instance, second launch opens the flyout | Named pipe | Socket and lock | Same | The Unix socket and `flock` of `bientot-linux`, plus GPUI's reopen event |
| In-app updates | Store prompt; installer self-updates; ZIP none | AppImage self-updates; Flatpak none | Same as the installer | Velopack `UpdateMac`, feed `releases.osx.json` |
| Data folder | `%LOCALAPPDATA%\Bientot` | `~/.local/share/Bientot` | `~/Library/Application Support/Bientot` | `FileManager` application support directory |
| Executable | `bientot.exe` | `bientot` | `Bientôt.app`, executable `bientot` (Q13) | `CFBundleExecutable` |
| Packaging | MSIX on the Store, `Setup.exe`, ZIP | Flathub, AppImage | Disk image holding the app (Q5) | Velopack `vpk pack` for `osx-arm64` |
| Code signature | Store signs its package; others unsigned | Flathub signs the Flatpak | Developer ID, hardened runtime, notarized, stapled | `codesign`, `notarytool`, `stapler` through `vpk` |
| Provenance attestation | Yes | Yes | Same | GitHub attestations |
| Export, import, `.bientot` across platforms | Yes | Same | Same | GPUI's save and open panels |
| Diagnostic export | Yes | Plus desktop, session, backends | Plus macOS version, architecture, backends | `ProcessInfo.operatingSystemVersion` through GPUI |
| Plugins | Yes | Same | Same | wasmi interpreter: no JIT entitlement needed (A-21) |
| Language follows the system | First display language that is French or English, else English | Same rule on `LC_*` | Same rule | `NSLocale.preferredLanguages` (A-19) |
| Light and dark appearance | Follows Windows | Portal | Same | `NSApp.effectiveAppearance` through GPUI |
| Reduced motion | « Animation effects » | Where the desktop exposes it | Same | `NSWorkspace.accessibilityDisplayShouldReduceMotion` |
| Screen reader | Narrator | Orca | VoiceOver, same names (A-18) | AccessKit in `gpui-pre-macos` |
| Keyboard shortcuts (`Ctrl+E`, `Ctrl+,`, text editing) | Ctrl | Same | **Different**: Command, by macOS convention; the shortcut hints show ⌘ | GPUI's `secondary-` modifier: Command on macOS, Ctrl elsewhere |
| Usage signal | 3 fields | 3 fields plus `desktop`, `session` | 3 fields, channel `macos` | `contracts/usage-signal.md` |
| Demo mode, `--data-dir`, safe mode | Yes | Same | Same, from a terminal | `open -a Bientôt --args …` or the executable |
| Architectures | x64 | x86_64, aarch64 | arm64 (Q2) | `aarch64-apple-darwin` |
| Time zone names in the ledger | Windows key names | IANA | IANA | Read on all platforms through the CLDR table |

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For 100 % of the recorded reference timelines (input, lock,
  sleep), the macOS decoder and the Windows decoder write identical
  accounting rows.
- **SC-002**: 100 % of existing Windows and Linux tests pass unedited after
  each macOS lot, and 100 % of their screenshot scenes are pixel-identical.
- **SC-003**: On a clean Mac, a user downloads Bientôt, opens it without a
  Gatekeeper warning beyond the standard confirmation, and sees the
  remaining time of their day in under 2 minutes, without a terminal.
- **SC-004**: The numbered validation of `quickstart.md` passes on a real
  Mac before the launch and before every release that touches the macOS
  shell.
- **SC-005**: In a full working day on a real Mac, Bientôt's count differs
  from a hand-kept timeline by less than 2 minutes, the tolerance the
  5-second sampling gives on Windows.
- **SC-006**: When a capability is missing, 100 % of the missing
  capabilities are named in the interface or the diagnostic export, and
  0 minute is counted from a source that did not answer.
- **SC-007**: The macOS executable is under 20 MB, shows its ready state in
  under 1 s and rests under 60 MB on the reference Mac.
- **SC-008**: 100 % of pull requests run `Rust on macOS` and the
  platform-condition gate; a seeded violation of each kind is refused.
- **SC-009**: A release publishes Windows, Linux and macOS files within the
  same workflow run, under one version, each with an attestation, and the
  macOS file passes `spctl --assess` and `stapler validate`.
- **SC-010**: An export from any platform imports on any other with 0 day
  whose figures differ.
- **SC-011**: An installed copy one version behind updates itself and
  restarts in under 1 minute on a normal connection, without a terminal.
- **SC-012**: No string containing « Windows », « Microsoft » or « Linux »
  is reachable in the macOS interface, and no string containing « macOS »
  or « Mac » in the others, checked by a test over the string table.

## Assumptions

Each is a fact this spec relies on that no source here proves for this
app. The task named verifies it, in the lot named, before any code relies
on it. `research.md` gives what is known of each.

| Id | Assumption | Task |
| --- | --- | --- |
| A-1 | `tray-icon` 0.27 creates and drives an `NSStatusItem` from GPUI's main thread once the run loop runs, with click events, Control-click, its menu and the item's rect | T020 |
| A-2 | A GPUI `WindowKind::PopUp` panel takes keyboard focus for Esc and Tab while Bientôt is an accessory app, and reports focus loss on a click elsewhere | T021 |
| A-3 | The accessory policy plus `LSUIElement` keeps Bientôt out of the Dock and the app switcher, and its panel opens on the active Space, over full-screen apps and with Stage Manager on | T021 |
| A-4 | The item's rect maps onto GPUI's display bounds on every display, including a menu bar on a second display at another scale | T022 |
| A-5 | The menu bar's light or dark appearance can be read from the status button and its changes observed | T023 |
| A-6 | The HID idle time needs no permission, works in a hardened, unsandboxed app, and ignores events other apps post | T030 |
| A-7 | `com.apple.screenIsLocked` and `com.apple.screenIsUnlocked` are posted on every supported macOS for Lock Screen, the lock shortcut, the screen saver and display sleep with a password, and lid close. T031 observes them on macOS 27, the owner's Mac, and again on each new major version (Q8). No real Mac checks macOS 15 or 26 (Q9); where they do not arrive, the lock state is unknown (FR-013) | T031 |
| A-8 | The `NSWorkspace` session notifications fire for fast user switching and for a remote session taking the console | T031 |
| A-9 | `willSleep` and `didWake` reach an accessory app with no visible window | T032 |
| A-10 | App Nap does not stretch the 5-second sampling past the SC-005 tolerance, or a process activity that allows idle sleep prevents it | T033 |
| A-11 | `pmset -g log` is readable by a standard user and lists sleep and wake with time and offset over several days | T034 |
| A-12 | The login time of the console session is readable without elevation | T035 |
| A-13 | GPUI's notification integration delivers a click to the running app, and a click after quit opens the app | T040 |
| A-14 | `SMAppService.mainApp` registers a Velopack bundle in `/Applications` or `~/Applications`, survives an update that replaces the bundle, reports a managed state, and a sign-in launch can be told from a manual one | T041 |
| A-15 | The socket and lock of `bientot-linux` work on macOS within the 104-byte socket path limit, with the lock in the data folder and the socket in `$TMPDIR` | T042 |
| A-16 | `vpk pack` 1.2.161 for `osx-arm64` bundles the cargo executable, signs it with the hardened runtime and our entitlements, notarizes and staples it, and `UpdateMac` updates it in place | T050, T060 |
| A-17 | The `aarch64-apple-darwin` release executable stays under 20 MB with the current release profile | T013 |
| A-18 | VoiceOver reads the flyout, the settings and the week through GPUI's AccessKit adapter with the names Narrator reads | T026 |
| A-19 | `NSLocale.preferredLanguages` reflects the per-app language set in System Settings | T014 |
| A-20 | GPUI opens windows and renders on the GitHub `macos-15` runner, so headless start and screenshots can run in CI | T012 |
| A-21 | The hardened runtime with no exception entitlement is enough: no JIT, no unsigned executable memory, no library validation exception | T051 |
| A-22 | The item keeps its place after an update (autosave name), and a second launch opens the flyout when the item is hidden | T024 |

Other assumptions:

- The **[DESKTOP]** tasks run on the owner's Apple silicon MacBook with a
  notch, on macOS 27, with a second display (Q9). macOS 15 is tested only by
  the `macos-15` CI runner, which has no lid, no notch and no real sleep.
- The owner's Apple Developer Program membership stays active. Releases
  stop, but installed copies keep running, if it lapses (`research.md`,
  R13).
- GPUI keeps its macOS backend at the pinned revision; a dependency update
  that drops or breaks it is a breaking change for this spec.

## Room for spec 007

Spec 007 will pair computers and sync over the local network, then
Tailscale. macOS asks the user before an app talks to devices on the local
network, and the app must carry a purpose string
(`NSLocalNetworkUsageDescription`, macOS 11 and later). Spec 006 does this
and no more:

- `Info.plist` is generated from one template in `packaging/macos/`, so
  spec 007 adds the key there in its own lot.
- No local-network purpose string ships before the code that needs it: an
  unused permission text would be untrue.
- The hardened runtime is used without the App Sandbox, so outgoing and
  incoming connections need no entitlement (`research.md`, R16).
- No per-machine identity is created here. The data folder, the ledger and
  the transfer file keep their formats.

## Dependencies

- Constitution 1.4.0 and decision D-027, which M1's gate change and M3's
  history need: ratified on 2026-12-21 (Lot M0, T003 and T004).
- Spec 005 (Linux) is far enough that the ports and the composition root
  exist; its later lots are independent.
- Spec 003 (plugins) is unchanged; its tests gain a macOS run.
- Spec 007 (sync) starts after M8.
