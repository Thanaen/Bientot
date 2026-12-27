---

description: "Task list for macOS support"
---

# Tasks: macOS support

**Input**: `spec.md`, `plan.md`, `research.md`, `data-model.md`, `contracts/`

**Tests**: required. M3 produces accounting evidence (constitution,
Principle II); every lot touches shared code and must prove that Windows
and Linux do not change.

Each task names its files. **[P]** tasks touch different files and can run
in parallel. Each pull request follows `CONTRIBUTING.md`: Conventional
Commits with a scope (`app`, `site`, `repo`), French and English texts, and
a file under `scripts/release-summary/` for every `feat(app)`, `fix(app)`
and `perf(app)` pull request. Until the launch (T086), macOS pull requests
are `build(app)`, `refactor(app)`, `test(app)`, `ci(repo)` or `docs(repo)`
and owe no release line (`plan.md`, « Conventions »). Suggested pull
requests are marked **PR**; a lot of `lots.md` is one phase here.

Three marks beside the task:

- **[UI]**: changes something the user sees or reads. Goes through the
  three-reviewer panel (designer critique, UX writing, screenshot review)
  and updates the GPUI mockups and the design system in the same pull
  request. Texts start from `contracts/copy.md`.
- **[DESKTOP]**: cannot be proven by CI; needs a real Mac (a virtual
  machine does not count: no lid, no Touch ID, no notch, no real sleep).
  The task says what to observe; the result goes to `research.md`,
  « Validation results », with the date, the Mac model, the macOS version
  and the build. The reference Mac is the owner's Apple silicon MacBook
  with a notch, on macOS 27, with a second display; Claude drives it when
  the owner connects it (Q9). No real Mac runs macOS 15 or 26: the
  `macos-15` runner of `Rust on macOS` is the only check of the minimum
  version.
- **[OWNER]**: needs the Apple account, a secret or a decision only the
  owner has.

Every lot keeps Windows and Linux shippable: its pull requests pass `Rust`,
`Rust on Windows` and `Rust on Linux`, and their executables change only
through code all platforms share.

## Phase M0: Specification and ratification (Lot M0)

**PR M0a** `docs(repo): spec macOS support (specs/006-macos-support)`.
**PR M0b** `docs(repo): ratify macOS in the constitution and D-027`. M0b
blocks the gate change of M1 and the history of M3.

- [x] T001 [OWNER] Ask Q1 to Q13 of `specs/006-macos-support/lots.md` one at a time; record the answers in a « Clarifications » section of `spec.md`; adjust the parity matrix, `contracts/`, `data-model.md` and the tasks each answer changes. Done 2026-12-21: every answer is the recommended one, so the parity matrix stands. Q5 publishes no `.pkg`, so `contracts/packaging.md` and T052 drop the Installer certificate; Q2 removes the Intel alternatives of `contracts/`. Q9: the reference Mac runs macOS 27, not macOS 15, so every **[DESKTOP]** check runs on macOS 27 and only CI covers macOS 15 (T027, T031, T080, `quickstart.md`).
- [x] T002 Rerun the `speckit-analyze` checks on `specs/006-macos-support/` after T001 and fix every critical finding in the same pull request. Done 2026-12-21: one finding conflicts with the constitution as amended: until M1, pull requests run no macOS job; `plan.md` now says so (Constitution Check, VII). Q9 also left checks that needed a second Mac (T034, T056, step 1 of `quickstart.md`, the M5 row of `lots.md`); they now run on the reference Mac.
- [x] T003 Amend `.specify/memory/constitution.md` to 1.4.0 with the text of `plan.md` (Principles III and VII, the product constraints); update the sync impact report at its head. Needs Q12. Done 2026-12-21: version 1.4.0 with the three texts of `plan.md`; the amendment note follows 1.3.0's at the end of the file.
- [x] T004 Add D-027 to `docs/product-decisions.md` with the text of `plan.md`, corrected by the answers to Q7 and Q8. Done 2026-12-21: the text of `plan.md`, plus the check on each major macOS version that Q8 asks for.
- [x] T005 [P] Add a « macOS » section to `docs/platforms.md` (supported versions and architecture from Q1 and Q2, « in progress », no date) and a macOS column to its parity matrix from `spec.md`; fix the data-folder row of Linux, which says `~/.local/share/bientot` where `docs/privacy.md` and the code say `Bientot`. Done 2026-12-21: the Linux and Flatpak cells now say `Bientot`, as `crates/bientot-store/src/data_directory.rs` does.

**Checkpoint**: the constitution names three platforms; D-027 exists.

## Phase M1: Build and test on macOS in every pull request (Lot M1): US8, US1

**PR M1** `ci(repo): build and test Bientôt on macOS in every pull request`.

- [x] T010 [US8] Create `crates/bientot-macos/` (`lib.rs` with `#![deny(unsafe_code)]` outside `native` modules, `README` line in `docs/architecture.md`'s crate map). Add `crates/bientot-macos/` to the allowed places of `scripts/check-platform-cfg.sh`, with a `--self-test` case for a seeded macOS condition outside them (SC-008). Record in the pull request that a macOS cross-lint from Ubuntu is not added (macOS SDK license, `research.md`, R17). Done 2026-12-22: `crates/bientot-macos/` holds the folder of the data folder, the languages and the system description, with no `unsafe` code at all (the `objc2` methods it calls are safe); its line is in the crate map of `docs/architecture.md`, and `CONTRIBUTING.md` and `AGENTS.md` name it among the places for platform conditions. The self-test of `scripts/check-platform-cfg.sh` fails on a seeded `cfg(target_os = "macos")` outside them. No macOS cross-lint from Ubuntu is added (R17).
- [x] T011 [US1] Add `crates/bientot-app/src/platform/macos.rs`, starting from `null.rs` as `linux.rs` does, and its `cfg_attr` line in `platform/mod.rs`. Move `WORDING`, `NO_WINDOW_MEANS_NO_GRAPHICS`, `DECORATIONS_AS_REPORTED` and `MOVE_ON_PRESS` from `mod.rs` into each backend as `pub const`. Add `Wording::Mac` to `crates/bientot-app/src/strings.rs`, resolving `.Mac` variants and falling back to the base until T027. Windows and Linux screenshots identical to `main` (SC-002). Done 2026-12-22: the four constants are `pub const` in `windows.rs`, `linux.rs`, `null.rs` and `macos.rs`, with the values of before on Windows and Linux. On macOS: `WORDING` is `Mac`, `NO_WINDOW_MEANS_NO_GRAPHICS` is `true` (Metal has no software fallback), `DECORATIONS_AS_REPORTED` is `false` (the app draws the caption under GPUI's transparent title bar), `MOVE_ON_PRESS` is `true` (GPUI ignores the caption area on macOS); M2 checks the last two on the reference Mac. The 476 screenshots of `fr-dark`, `en-light` and their `--platform linux` variants are pixel-identical to `main`'s.
- [x] T012 [US8] Add the job `Rust on macOS` to `.github/workflows/ci.yml` on `macos-15`, on the path filter of `Rust`: `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --workspace --locked`, the release build. Try a headless start with `--data-dir` and a ready file (A-20); record whether GPUI opens a window on the runner, and keep the step only if it does. Partly done 2026-12-22: `Rust on macOS` runs on `macos-15` with clippy and the tests without `--all-features` (the `screenshots` feature builds only on Linux), the `release` and `direct` builds, and a « Try a start » step that runs `scripts/measure-performance.sh` and does not fail the job. Left: record from its first runs whether GPUI opens a window on the runner (A-20), then make the step a gate or remove it. Done 2026-12-23: GPUI opens its window and draws the flyout with its text on the runner (first runs of PR #385), so « Try a start » fails the job on a failed start.
- [x] T013 [P] Measure the stripped `release` and `direct` executables for `aarch64-apple-darwin` with `scripts/measure-exe-size.sh` (portable `stat`); report them in the job summary; turn the report into a 20 MB gate once below it (A-17). State the size in the pull request. Partly done 2026-12-22: the job reports both sizes in its summary as a warning above 20 000 000 bytes; `scripts/measure-exe-size.sh` runs on macOS. Left: state the size from the first run in the pull request, and set `OVER_BUDGET: error` once it is below the budget. Done 2026-12-23: the first runs measured 13.80 MB (`release`) and 13.84 MB (`direct`), so the size is a gate.
- [ ] T014 [P] [UI] `system_locale()` for macOS from `NSLocale.preferredLanguages` in `crates/bientot-macos/src/locale.rs`, through the language rule the other platforms share; `.Mac` variants of the four onboarding language texts (`contracts/copy.md`). [DESKTOP] set Bientôt's language in System Settings › General › Language & Region › Applications and observe whether Bientôt follows it (A-19). Partly done 2026-12-22: `PreferredLanguages` in `crates/bientot-macos/src/locale.rs` feeds the shared rule; the four `.Mac` texts of `contracts/copy.md` are in both `.resw` files. Approved as written by the Designer and the UX Writer on 2026-12-26: each of the three language choices is shorter than its Windows and Linux counterparts, and the French introduction is two characters longer, and « Paramètres » matches the settings window's title. Left: the [DESKTOP] check of A-19.
- [ ] T015 [P] `local_app_data()` returns `~/Library/Application Support` in `platform/macos.rs`; `operating_system_version()` from GPUI's `os_version`; `native_machine()` gives `IMAGE_FILE_MACHINE_ARM64` (0xAA64) on arm64; `system()` gives the `SystemDescription` of `data-model.md`. A test checks the data folder path; one manual run sends a usage-signal request through rustls and the platform verifier to a test endpoint and records success. Partly done 2026-12-22: `local_app_data()`, `operating_system_version()` (`NSProcessInfo`, the call GPUI's private `os_version` makes), `native_machine()` and `system()` (install kind `Development` until T060), with tests of the data folder path on any OS and on the macOS runner. Done 2026-12-27 in part: `Rust on macOS` runs the TLS tests of the usage signal, the updates and the revocation list (`--features direct`), and `a_request_reaches_bientot_dev_through_the_system_tls` sends an empty object to `https://bientot.dev/v1/ping`, which the service answers 400 without counting anything. Left: [DESKTOP] run it once on the real Mac with T016 and record the result: `cargo test --locked -p bientot-app --features usage-ping -- --ignored reaches_bientot_dev`.
- [ ] T016 [DESKTOP] Run `cargo run -p bientot-app --bin bientot -- --data-dir /tmp/bientot-try --open-flyout` on a real Mac. Observe: a window opens and draws; `~/Library/Application Support/Bientot` is not touched; the terminal shows no panic.
- [x] T017 [P] Add the macOS memory measure to `crates/bientot-plugins/examples/hostile-corpus.rs` (its allowlist line replaces the `not(any(windows, target_os = "linux"))` one) and run the corpus in `Rust on macOS`; make `scripts/measure-performance.sh` read resident memory with `ps -o rss=` on macOS. Done 2026-12-22: `hostile-corpus.rs` reads its resident size with `task_info` on macOS, and `Rust on macOS` runs it; `scripts/measure-performance.sh` reads the process with `ps` and the clock with `perl` where there is no `/proc`. Unverified until the first run of the job: that the corpus stays within its 5 MiB working-set margin on macOS.
- [ ] T018 [OWNER] Add `Rust on macOS` to the required checks of `main`.

**Checkpoint**: every pull request compiles, lints and tests three platforms.

## Phase M2: Menu bar item, its menu and the flyout (Lot M2): US2, US3, US4

**PR M2a** `build(app): spike the menu bar item and the flyout on macOS`
(T020 to T024, the example is never shipped). **PR M2b** `build(app): show
the menu bar icon, its menu and the flyout on macOS`.

- [ ] T020 [DESKTOP] Write `crates/bientot-macos/examples/shell-spike.rs`: a GPUI app with the accessory policy that creates a `tray-icon` item in its first callback. Observe: the icon appears in the menu bar; a primary click reaches the app with a rect; a secondary click and a Control-click show the menu; no Dock icon; no entry in Command-Tab (A-1).
- [ ] T021 [DESKTOP] In the spike, open a `WindowKind::PopUp` panel on click. Observe: Esc closes it; Tab moves focus between two buttons; a click on the desktop or another app closes it; a second click on the item closes it; it opens on the current Space, over a full-screen Safari window without leaving full screen, and with Stage Manager on without creating a stage (A-2, A-3).
- [ ] T022 [DESKTOP] With two displays at different scales and « Displays have separate Spaces » on, click the item on each menu bar. Record the rect `tray-icon` gives and GPUI's display bounds; observe that the panel opens under the clicked item on that display (A-4).
- [ ] T023 [UI] [DESKTOP] Draw the icon for the light and the dark menu bar (`crates/bientot-app/src/tray_art.rs`, `Taskbar`); read the status button's appearance and switch the wallpaper and the appearance. Observe the icon stays legible and follows. The panel decides between the coloured art and a template variant (A-5). Record the spike results in `research.md`, « Spike results (M2) », and correct `contracts/macos-backends.md`.
- [ ] T024 [DESKTOP] On a notched MacBook, fill the menu bar until the item hides; then turn Bientôt off in System Settings › Menu Bar (macOS 26 and later). Open the app again from Applications: observe the flyout at the top right of the main display. Command-drag the item, restart: observe it keeps its place (A-22).
- [ ] T025 [US2] Move `crates/bientot-app/src/platform/windows/tray.rs` to `platform/tray_icon.rs`, used by `windows.rs` and `macos.rs` (plan D2); Windows behaviour unchanged. Add `FlyoutPlacement::Below` to `crates/bientot-platform/src/placement.rs` and its mapping to GPUI window bounds in `crates/bientot-app/src/shell.rs`, with placement tests for a menu bar on a second display, a scale of 2, and the clamp at the right edge (plan D5). Implement the macOS `Desktop` and `Tray` in `platform/macos.rs` per `contracts/macos-backends.md`.
- [ ] T026 [UI] [DESKTOP] `ReducedMotion` from `accessibilityDisplayShouldReduceMotion` in `crates/bientot-macos/src/motion.rs`. Observe: the flyout follows light and dark; turning on Reduce motion stops its transitions; VoiceOver reads the remaining time, the buttons and the week with the names Narrator reads (A-18); Tab reaches every control.
- [ ] T027 [UI] `.Mac` variants of the menu bar and startup texts of `contracts/copy.md` in `crates/bientot-app/strings/{fr-FR,en-US}.resw`; widen the SC-012 test of `crates/bientot-app/src/strings/tests.rs` to three platforms with its lists of texts each platform never shows. The panel checks Apple's French names against macOS 27 on the reference Mac (Q9).
- [ ] T028 [UI] Replace `ctrl-` with GPUI's `secondary-` in `crates/bientot-app/src/text_input.rs` and `crates/bientot-app/src/flyout.rs`; `KeyControl.Mac` shows ⌘. Windows and Linux screenshots identical; a test reads each binding's modifier per platform.
- [ ] T029 [UI] Screenshots of the flyout, the week and the settings on macOS: from `bientot-screenshots` on the runner if T012 found GPUI renders there, else captured on the real Mac and attached to the pull request.

**Checkpoint**: Bientôt shows its day from the menu bar; nothing is counted yet.

## Phase M3: Activity, lock, unlock, sleep and resume (Lot M3): US2, US3, US7

**PR M3a** `build(app): detect activity, lock and sleep on macOS`.
**PR M3b** `build(app): recover power and session history on macOS`.
M3b needs D-027 (T004).

- [ ] T030 [US2] [DESKTOP] `crates/bientot-macos/src/idle.rs`: read the HID and the combined-session idle times side by side in a test build; type, move the pointer, use the trackpad, then run a mouse-jiggler app and `caffeinate -u`. Observe which table each resets, and that no permission prompt appears in a hardened, signed build (A-6). Keep the table that ignores posted events. Pick the uptime clock with the golden-ledger test against the Windows decoder.
- [ ] T031 [US2] [DESKTOP] Log every distributed and workspace notification while doing, on macOS 27, the reference Mac's version (Q9), and again on each new major version (Q8): Apple menu › Lock Screen, Control-Command-Q, the screen saver with « Require password » immediately, display sleep with the same, lid close and open, Touch ID unlock, fast user switching, a Screen Sharing session. Record which post `com.apple.screenIsLocked` and `com.apple.screenIsUnlocked`, which post the session notifications, and whether `CGSessionCopyCurrentDictionary` holds `CGSSessionScreenIsLocked` (A-7, A-8).
- [ ] T032 [US2] `crates/bientot-macos/src/lifecycle.rs`: the portable state machine from notifications to `LifecycleChange`, with `Unavailable → Live` lock reporting and duplicate suppression, tested on any OS; the `native` observers. Golden-ledger test: one timeline through the Windows decoder and the macOS decoder gives identical rows (SC-001). [DESKTOP] Sleep from the Apple menu and by closing the lid; observe the sleep in the day with the right bounds (A-9).
- [ ] T033 [DESKTOP] Run Bientôt for one hour with no window open, on battery, and log the gap between activity samples; repeat with a `userInitiatedAllowingIdleSystemSleep` activity. Keep the activity only if the gaps exceed the SC-005 tolerance without it (A-10).
- [ ] T034 [US7] [DESKTOP] Capture `pmset -g log` as a standard user on the reference Mac (Q9: there is no second Mac), keep only the `Sleep`, `Wake`, `DarkWake` and `Start` lines as fixtures; write `crates/bientot-macos/src/power_log.rs` (parser, `PowerBoundaryLog`, boot time fallback) with fixture tests (A-11). Origins `macos-power-history` and `macos-boot-time`.
- [ ] T035 [US7] [DESKTOP] Read the console login time from `utmpx` and from the `loginwindow` process start; compare with the real login time after a restart and after a sleep; check that `log show` cannot give past locks without elevation. Write `crates/bientot-macos/src/session_history.rs` with `LockHistory::NotRecorded` (A-12).
- [ ] T036 [US7] [UI] « Avant Bientôt » on macOS per D-027 through the existing recovery of `crates/bientot-platform/src/session_history.rs`; the review text of `contracts/copy.md`; origin `macos-session-history`. [DESKTOP] On a new data folder at mid-day, observe the review with the macOS text; accepting and refusing both work.
- [ ] T037 [US3] Diagnostic export: the macOS version, the architecture, the install kind and each backend in `Backends`, no computer name, user name or serial number; a missing backend is named, not left out; a test over the export (FR-031, SC-006).
- [ ] T038 [US2] [DESKTOP] One full working day on the reference Mac against a hand-kept timeline; record the difference (SC-005).

**Checkpoint**: a day on a Mac is counted by the rules of Windows.

## Phase M4: Reminders, start at sign-in, single instance (Lot M4): US4, US6

**PR M4** `build(app): show reminders, start at sign-in and keep one
instance on macOS`.

- [ ] T040 [US4] [DESKTOP] Notifications and Login Items need a bundle (`research.md`, R2, R10). Add `packaging/macos/Info.plist.in`, `scripts/macos-info-plist.sh` and `scripts/macos-dev-bundle.sh`, which wraps a cargo build in `Bientôt.app` with the printed `Info.plist` and an ad-hoc signature; record whether macOS shows notifications and accepts the login item for an ad-hoc signed bundle, and use a Developer ID signed one from T052 if not. Then `Notifier` and `NotificationClicks` in `platform/macos.rs` over GPUI's system notifications. Observe in that bundle: a reminder shows with the Windows text; a click opens the flyout; with Bientôt quit, a click on an old reminder in Notification Center opens Bientôt (A-13).
- [ ] T041 [US4] [DESKTOP] `crates/bientot-macos/src/startup.rs`: the `SMAppService` mapping of `contracts/macos-backends.md`. Observe from `/Applications` and from `~/Applications`: turn on, log out and in, Bientôt starts with no window and Login Items lists it; turn it off in System Settings, the settings say so and the button opens Login Items; from the disk image, the switch offers to move the app. Record whether a sign-in launch carries the login-item Apple event, and the state under a managed profile if one is available (A-14).
- [ ] T042 [US4] Move `crates/bientot-linux/src/single_instance.rs` and its `native` module to `crates/bientot-app/src/platform/unix_instance.rs` with their tests (plan D3); the lock folder and the socket folder become parameters; `bientot-linux` loses the module. On macOS put the lock in `<data folder>/run` and the socket in `$TMPDIR/bientot`, with tests of the 104-byte path limit and its fallbacks, and a test that deletes both files under a running owner, launches again and finds one owner; the owner binds its socket again when it disappears; GPUI's `on_reopen` opens the flyout. [DESKTOP] Observe: a second launch from the Finder, `open -n` and a second copy in Downloads each open the running flyout and leave one process; after deleting `$TMPDIR/bientot/` by hand, a launch within the next refresh still leaves one process (A-15). Linux desktop harness unchanged.
- [ ] T043 [US4] [UI] The notification permission at the onboarding's reminders step (plan D6, `OnboardingRemindersPermission`); the refused state with `NotificationRegistrationFailed.Mac` and `NotificationsOpenSettings`. [DESKTOP] Refuse the prompt; observe the flyout's message, and that the button opens the notification settings of Bientôt (fix the URL here).
- [ ] T044 [US4] [UI] Settings › Startup on macOS: the `.Mac` texts, the Login Items button, `StartupMoveToApplications`. Panel approval.
- [ ] T045 [US4] [DESKTOP] Install a plugin from a file and by dropping it on the settings page; it runs; start with `--no-plugins`, it does not.
- [ ] T046 [US6] Cross-platform data: a test that a ledger with `macos-*` origins is read without loss by the code of every platform; `.bientot` fixtures exported on Windows and Linux import on the macOS job with identical week figures, and the reverse (SC-010).

**Checkpoint**: every comfort of Windows exists on the Mac, in a development bundle.

## Phase M5: App bundle, Developer ID signing and notarization in CI (Lot M5): US5

**PR M5a** `build(app): package Bientôt as a macOS app bundle`.
**PR M5b** `ci(repo): sign and notarize the macOS app in the release workflow`.

- [ ] T050 [US5] `scripts/release-direct.sh --target osx-arm64` without signing: `cargo build --features direct`, `vpk pack` for `osx`. Run it in `Rust on macOS`; record every file vpk writes and its name; amend `contracts/packaging.md` (A-16, bundle half).
- [ ] T051 [US5] `vpk pack --plist` takes the `Info.plist` of T040; add `packaging/macos/Bientot.entitlements` (no exception), the `.icns` rendered from the Store logo's SVG; `plutil -lint` in `Rust on macOS`. [DESKTOP] Sign locally with the hardened runtime and run with plugins installed: observe they load and run (A-21).
- [ ] T052 [OWNER] Create the Developer ID Application certificate under the individual membership (Q11) and an App Store Connect API key for notarization (Q10); add the secrets of `contracts/packaging.md` to the `release` environment.
- [ ] T053 [US5] Signing and notarization in `scripts/release-direct.sh` when the secrets are present: temporary keychain in `$RUNNER_TEMP`, `notarytool store-credentials`, `vpk pack` with the signing options, keychain deleted on failure too.
- [ ] T054 [US5] The disk image of Q5: `hdiutil create` from the stapled bundle with an `/Applications` link, signed, notarized, stapled.
- [ ] T055 [US5] The release gates of `contracts/packaging.md` (signature, notarization, Gatekeeper, architecture) as a script run by the release job.
- [ ] T056 [US5] [DESKTOP] On the reference Mac, in a user account that never ran Bientôt (Q9: there is no second Mac), download the draft release's disk image with Safari, open it, drag the app to Applications, open it; repeat with the network off. Observe only the standard « downloaded from the Internet » confirmation, then the onboarding; time it (SC-003).
- [ ] T057 [P] `docs/code-signing.md`: the macOS build, who signs it, what Gatekeeper shows, how to check it with `codesign --verify`, `spctl --assess` and `gh attestation verify`.

**Checkpoint**: a release job can produce a notarized Mac app.

## Phase M6: In-app update for macOS (Lot M6): US5

**PR M6** `build(app): update the macOS app from the app`.

- [ ] T060 [US5] Compile `crates/bientot-app/src/platform/direct.rs` into `macos.rs` with the `updates` feature; `InstallKind::MacApp` detection per `contracts/macos-backends.md`; Velopack's hooks at start (A-16, update half).
- [ ] T061 [US5] [DESKTOP] Install the previous pre-release, point it at a newer one, accept the update: from `~/Applications`; from `/Applications` as an administrator; from `/Applications` as a standard user. Observe the bundle replaced and the new version started, or the admin prompt, or the « cannot update » message; never a broken bundle (SC-011).
- [ ] T062 [US5] [UI] Settings › Updates says `UpdatesTranslocated` when the copy runs from the disk image or a translocated path, and checks nothing.
- [ ] T063 [US5] [DESKTOP] After an update: Login Items still lists Bientôt and starts the new version at the next login; reminders still show without a new prompt; the menu bar item keeps its place (A-14, A-22).

**Checkpoint**: a Mac install stays up to date like `Setup.exe`.

## Phase M7: Release, site and usage signal for macOS (Lot M7): US5

**PR M7a** `ci(repo): release Windows, Linux and macOS together`.
**PR M7b** `feat(site): offer Bientôt for macOS`.
**PR M7c** `docs(repo): describe the usage signal on macOS` (+ `build(app):
send the usage signal from macOS`).

- [ ] T070 `.github/workflows/release.yml`: a `build-macos` job on `macos-15` with `environment: release` for its signing step; `publish` waits for it, attests and uploads its files; a failed macOS build fails the release (Q6, SC-009). macOS files ship as « preview » from this lot, unlisted on the site until T086.
- [ ] T071 [P] `platforms:` takes a list in `scripts/release-summary/` files; `scripts/release-notes.sh`, `scripts/store-release-notes.sh` and `scripts/linux-metainfo.sh` follow `contracts/packaging.md`; `scripts/check-release-summary.sh` accepts `macos`; their tests.
- [ ] T072 [P] `docs/privacy.md` and the site's privacy page, French and English: the `macos` channel.
- [ ] T073 `services/bientot`: accept `macos` with the three-key set; refuse it with `desktop` or `session`; show it on the statistics page and in `usage_daily` under the existing suppression. Deployed before T074.
- [ ] T074 `InstallKind::MacApp` maps to `Channel::MacOs` in `crates/bientot-domain/src/usage_ping.rs` and the app.
- [ ] T075 The tests of `contracts/usage-signal.md`, service and app; Windows and Linux bodies byte-identical.
- [ ] T076 [UI] `services/bientot`: `/download/macos`, `User-Agent` detection for macOS, a macOS section on the download page with « Mac with Apple silicon, macOS 15 or later » (Q1, Q2), the other platforms always shown; route tests.
- [ ] T077 [UI] The help page's macOS section (`contracts/copy.md`, end): making room in the menu bar, opening the flyout when the item is hidden, turning notifications and Login Items back on.

**Checkpoint**: one release carries three platforms; the site can serve the Mac file.

## Phase M8: Ship Bientôt for macOS (Lot M8): all stories

**PR M8a** `docs(repo): document Bientôt on three platforms`.
**PR M8b** `feat(app): ship Bientôt for macOS`.

- [ ] T080 [DESKTOP] Run every step of `quickstart.md` on the reference Mac (macOS 27, Q9), with the release build from a preview release; record each result, and that macOS 15 was covered by `Rust on macOS` only.
- [ ] T081 [DESKTOP] Run the Windows checks and the Linux quickstart of spec 005 on the same release, to prove the release workflow change broke neither.
- [ ] T082 Close every assumption A-1 to A-22 of `spec.md` with its result and the task that settled it; correct the parity matrix where one failed.
- [ ] T083 [P] `README.md`, `CONTRIBUTING.md` (building on a Mac, `Rust on macOS`), `docs/platforms.md` (macOS out of « in progress »), `docs/architecture.md`, `docs/startup-registration.md` (a macOS section), `docs/troubleshooting.md`.
- [ ] T084 [P] `docs/privacy.md`: the macOS data folder and the files outside it (`data-model.md`).
- [ ] T085 [DESKTOP] Measure start time and resident memory on the reference Mac with `scripts/measure-performance.sh` (SC-007).
- [ ] T086 [OWNER] `feat(app): ship Bientôt for macOS`: list the Mac download on the site, the release summary line (`platforms: macos`), the announcement; on the date the owner picks.

**Checkpoint**: SC-001 to SC-012 met; macOS is a platform of the same standing.

## Dependencies

- M0b before M1's gate change (T010) and before M3b (T034 to T036).
- M1 before every other lot.
- M2a (spike) before M2b and before anything visible.
- M3 and M4 can run beside each other after M2b; M3b after M3a.
- M5 needs M4 (a bundle for notifications and Login Items to be tested in
  their final form) and T052 from the owner.
- M6 after M5; M7 after M6; M8 after all.
