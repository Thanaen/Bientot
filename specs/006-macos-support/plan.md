# Implementation Plan: macOS support

**Branch**: `006-macos-support` | **Date**: 2026-12-12 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/006-macos-support/spec.md`

## Summary

Bientôt gains a third platform behind the ports spec 005 built. No shared
code moves for its own sake: the macOS work adds a backend crate, a file in
the composition root, a packaging folder, a CI job and a release job, and
widens the few shared types that name two platforms.

A new crate, `bientot-macos`, implements the ports: idle time from Core
Graphics, lock and session changes from distributed and workspace
notifications, sleep and wake from `NSWorkspace`, past sleep from `pmset`,
start at sign-in with `SMAppService`, the system description. The menu bar
item reuses `tray-icon`, which the Windows backend already uses. GPUI
already draws windows, notifications, appearance and accessibility on
macOS. Velopack, which already updates `Setup.exe` and the AppImage, builds,
signs, notarizes and updates the app bundle.

Delivery is nine lots, M0 to M8 (`lots.md`), each leaving Windows and Linux
shippable. The order removes risk first: CI on macOS, then a spike of the
menu bar and flyout on a real Mac, then the accounting evidence, then the
comforts, then signing and updates, then the release and the launch.

## Technical Context

**Language/Version**: Rust 1.97, edition 2024 (`rust-toolchain.toml`). The
`aarch64-apple-darwin` target is the host on the macOS runner; no toolchain
change.

**Primary Dependencies**: existing `gpui-pre` 0.3.9 (its macOS backend
`gpui-pre-macos` comes in through `gpui-pre-platform` on macOS), `jiff`,
`rusqlite`, `ureq` with rustls and the platform verifier (already selected
off Windows), `velopack` 1.2.161, `wasmi`, `tray-icon` 0.27 (moved from the
Windows-only table to Windows and macOS). Already in the macOS tree through
GPUI and `tray-icon`: `objc2` 0.6, `objc2-foundation` 0.3, `objc2-app-kit`
0.3, `objc2-core-graphics` 0.3, `block2` 0.6. New, macOS only:
`objc2-service-management` 0.3 for `SMAppService`, the one binding the tree
lacks. Each addition states the executable size before and after.

**Storage**: unchanged formats. Data folder
`~/Library/Application Support/Bientot`. No new key in `settings.json`;
no new key in `app-state.json` (`data-model.md`). No ledger migration; new
ledger origin strings for macOS evidence. The `.bientot` file moves between
all three platforms.

**Testing**: `cargo test --workspace` on Ubuntu, Windows and macOS. New:
`bientot-macos` unit tests for its portable half on any OS (the `pmset`
parser, the status mapping, the lock-state machine); golden-ledger tests
that feed one timeline of input, lock and sleep to the Windows decoder and
the macOS decoder and require identical ledger rows; a socket-path length
test. Real Macs are validated by hand with `quickstart.md`.

**Target Platform**: Windows 11 x64 and Linux as today. macOS 15 and later
on Apple silicon (Q1, Q2).

**Project Type**: desktop application, Cargo workspace.

**Performance Goals**: same as Windows. Flyout visible under 1 s from a
click on a warm start; ready file under 1 s from process start; under
60 MB resident at rest. Reported on the hosted runner, enforced on the
reference Mac, the owner's MacBook on macOS 27 (Q9), by hand before the
launch.

**Constraints**: stripped `release` and `direct` executables under 20 MB,
enforced in `Rust on macOS` once measured (A-17). No administrator rights,
no Accessibility or Input Monitoring permission, no App Sandbox, the
hardened runtime with no exception entitlement.

**Scale/Scope**: about 1 500 lines of macOS code, by comparison with
`bientot-linux` minus its four idle backends and its D-Bus code; 17 texts
per language gain a macOS variant (`contracts/copy.md`); one packaging
folder; one CI job and one release job; one site section.

## Constitution Check

Checked against constitution 1.3.0, then against 1.4.0, below, which the
owner ratified on 2026-12-21 (Q12).

| Principle | Check | Result |
| --- | --- | --- |
| I. Local data and privacy | macOS reads input idle time only, never events; asks for no input permission. The power log and the session dictionary are read locally. The usage signal gains a channel value, no field (`contracts/usage-signal.md`) | Pass |
| II. Truthful accounting | Missing lock reports, an unreadable power log and refused notifications are shown, never guessed. « Avant Bientôt » cannot know past locks: decision D-027 (Q7, Q8), recorded before M3 records history | Pass |
| III. Tray-first experience | The menu bar is the tray of macOS; the text names it in the amendment. A hidden item is a stated limit with a way back (FR-009) | Pass with amendment |
| IV. Performance budget | Same budgets, measured by the same scripts | Pass |
| V. Simple modular design | One backend crate, one new binding crate (`objc2-service-management`). The tray adapter is shared with Windows; the single-instance code with Linux | Pass |
| VI. Plugin extensions | The runtime is pure Rust; its tests and hostile corpus run on macOS | Pass |
| VII. Platform parity | Names two platforms. Amended to three. Until M1 adds `Rust on macOS` (T012), pull requests run no macOS job; no macOS backend exists before M1 (T010, T011) | Pass with amendment |
| Constraints: « Bientôt supports Windows and Linux » | Amended | Pass with amendment |
| Workflow rule 2 (accounting changes need a recorded decision) | D-027, below, in `docs/product-decisions.md` | Pass |

### Proposed amendment: constitution 1.4.0

The owner ratified it as written on 2026-12-21 (Q12); task T003 applied it.
Minor version: texts widened, nothing removed.

1. **Principle III**: replace « the system tray of the desktop (the
   notification area on Windows, a StatusNotifierItem host on Linux) » with
   « the system tray of the desktop (the notification area on Windows, a
   StatusNotifierItem host on Linux, the menu bar on macOS) », and add:
   « Where macOS hides the menu bar item for lack of room, opening Bientôt
   again shows the flyout. »
2. **Principle VII**: « Windows and Linux are equal » becomes « Windows,
   Linux and macOS are equal »; « compiles, lints and tests both
   platforms » becomes « compiles, lints and tests every platform »;
   « Neither set of checks is optional » becomes « No platform's checks are
   optional ».
3. **Product and quality constraints**: « Bientôt supports Windows and
   Linux. » becomes « Bientôt supports Windows, Linux and macOS. »; « a
   Windows smoke check with real input » becomes « a smoke check with real
   input on each platform »; « a Windows integration test or a documented
   manual release checklist » becomes « an integration test or a
   documented manual release checklist on each platform ».

### Proposed decision: D-027

The owner took the recommended answers to Q7 and Q8 on 2026-12-21; task
T004 added this text to `docs/product-decisions.md`:

> **D-027: Evidence on macOS.** The accounting rules of macOS are those of
> Windows. Evidence comes from the system: input idle time from Core
> Graphics' HID event state, lock and unlock from the screen-lock
> notifications macOS posts to other apps, the session becoming inactive
> from `NSWorkspace`, sleep and wake from `NSWorkspace`, past sleep from
> the power management log when the user may read it.
>
> The screen-lock notifications are not a documented interface. When none
> arrives, the session state is unknown and the day is accounted from
> activity alone, as D-026 says for Linux; the diagnostic export says so.
> Whether they still arrive is checked again on each major version of
> macOS.
>
> macOS keeps no readable record of past locks. The first-start rebuild
> (« Avant Bientôt ») follows D-026: from the login to the first start,
> minus known sleep, as one provisional review whose text says that locked
> time is not known. It is never credited without the review. When the
> login time is not known, nothing is rebuilt.

## Project Structure

### Documentation (this feature)

```text
specs/006-macos-support/
├── spec.md              # stories, requirements, parity matrix, assumptions
├── plan.md              # this file
├── research.md          # how each service works on macOS, with sources
├── data-model.md        # new variants, placement, ledger origins, files
├── quickstart.md        # manual validation on a real Mac
├── tasks.md             # tasks by lot
├── lots.md              # one row per GitHub issue, the questions
├── checklists/requirements.md
└── contracts/
    ├── macos-backends.md   # API per port, states, selection
    ├── packaging.md        # bundle, Info.plist, entitlements, release files, CI gates
    ├── usage-signal.md     # the channel value
    └── copy.md             # FR and EN texts that differ on macOS
```

`contracts/platform-ports.md` of spec 005 stays the reference for the
port signatures; the two signature changes are in `data-model.md`.

### Source Code (repository root)

```text
crates/
├── bientot-platform/      # + InstallKind::MacApp, FlyoutPlacement::Below
├── bientot-domain/        # + Channel::MacOs ("macos")
├── bientot-linux/         # loses single_instance (moved, D3)
├── bientot-macos/         # NEW: portable half on any OS, `native` on macOS
│   └── src/
│       ├── lib.rs
│       ├── idle.rs            # seconds since last HID event → LastInputReading
│       ├── lifecycle.rs       # lock, session, sleep notifications → LifecycleChange
│       ├── power_log.rs       # `pmset -g log` lines → PowerBoundary; boot time
│       ├── session_history.rs # console login time → SessionBoundary::Logon
│       ├── startup.rs         # SMAppService status → StartupRegistrationState
│       ├── locale.rs, motion.rs, system.rs
│       └── examples/shell-spike.rs   # M2 spike, never shipped
├── bientot-app/
│   └── src/platform/
│       ├── mod.rs         # + cfg_attr(target_os = "macos", path = "macos.rs")
│       ├── macos.rs       # NEW
│       ├── tray_icon.rs   # windows/tray.rs, widened to macOS (D2)
│       ├── unix_instance.rs # the socket and lock of bientot-linux (D3)
│       ├── direct.rs      # unchanged, compiled into macos.rs with `updates`
│       └── windows.rs, linux.rs, null.rs
└── …

packaging/
└── macos/                 # NEW: Info.plist template, entitlements, icon sources, DMG layout

scripts/
├── check-platform-cfg.sh  # + crates/bientot-macos/ in the allowed places
├── release-direct.sh      # + --target osx-arm64
├── macos-info-plist.sh    # NEW: prints Info.plist for a version
└── measure-performance.sh # runs on macOS too (ps, not /proc)
```

**Structure Decision**: one backend crate per platform, as spec 005 set.
`bientot-macos` follows `bientot-linux`: its rules (the `pmset` parser, the
status mapping, the lock-state machine) are portable and tested on every
runner; its system calls sit in `native` modules behind one
`cfg(target_os = "macos")`.

## Architecture

### Ports and their macOS backends

| Port (`bientot-platform`) | Windows | Linux | macOS (`bientot-macos` or `platform/macos.rs`) |
| --- | --- | --- | --- |
| `LastInputProbe` | `SystemLastInput` | `IdleProbe` over the selected backend | `HidIdle`: `CGEventSource` seconds since last input, through `reading_from_idle` |
| `LifecycleSource` | message-only window | logind thread | observers on the distributed and workspace notification centers, on the main thread |
| `PowerBoundaryLog` | System log reader | journal; boot time | `pmset -g log` reader; boot time from `kern.boottime` |
| `SessionBoundaryLog` | Winlogon log reader | logind session opening | console login record; `LockHistory::NotRecorded` |
| `Notifier`, `NotificationClicks` | toasts | `notify-rust` or portal | GPUI system notifications |
| `StartupPort` | `Run` key or MSIX task | autostart file or portal | `SMAppService.mainApp` |
| `InstanceLock` | named pipe | Unix socket and `flock` | the same Unix socket and lock (D3) |
| `UpdateSource` | Store, Velopack | Velopack (AppImage) | Velopack (`direct.rs`) |
| `Tray` | `tray-icon` | `ksni` | `tray-icon` (D2) |
| `Desktop` | work area, DWM | X11, layer-shell, compositor | item rect and display visible frame; `FlyoutPlacement::Below` |
| `ReducedMotion` | `SPI_GETCLIENTAREAANIMATION` | Settings portal | `accessibilityDisplayShouldReduceMotion` |
| `SystemLocale` | display languages | `LC_*` | `NSLocale.preferredLanguages` |
| `SystemInfo` | Win32 | `/etc/os-release`, environment | `operatingSystemVersion`, architecture, `InstallKind::MacApp` or `Development` |
| `FinalPaths` | Win32 | `NoFinalPathCheck` | `NoFinalPathCheck` |

`contracts/macos-backends.md` gives each API, its states and its failure
mode.

### Composition root

```rust
// crates/bientot-app/src/platform/mod.rs
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(not(any(windows, target_os = "linux", target_os = "macos")), path = "null.rs")]
mod backend;
```

`macos.rs` starts from `null.rs` as `linux.rs` does (`#[path = "null.rs"]
mod null; pub use null::*;`) and replaces each function it has. The
constants of `mod.rs` that name Linux (`WORDING`, `NO_WINDOW_MEANS_NO_GRAPHICS`,
`DECORATIONS_AS_REPORTED`, `MOVE_ON_PRESS`) move into the backends as
`pub const`, so `mod.rs` stops growing a condition per platform (T011).

### Design decisions

**D1. Tray in the first GPUI callback, not before.** `tray-icon` needs the
run loop running (`research.md`, R3). `macos.rs::build` returns the
`Tray`; the item is created on the first `publish` from the app, which
happens inside GPUI's run loop. An `InMemoryTray` stands in until then, as
on Linux before the host answers.

**D2. One `tray-icon` adapter for Windows and macOS.**
`crates/bientot-app/src/platform/windows/tray.rs` becomes
`platform/tray_icon.rs`, compiled into `windows.rs` and `macos.rs`. The
menu building, item ids and click forwarding are the same; the
placement call and the icon art's `Taskbar` differ and stay in each
backend. Rejected: a copy in `macos.rs` (two copies of one adapter
drift).

**D3. One Unix single-instance module for Linux and macOS.**
`crates/bientot-linux/src/single_instance.rs` and its `native` module use
only the standard library. They move to
`crates/bientot-app/src/platform/unix_instance.rs`, inside the composition
root where platform conditions are allowed, with their tests; `linux.rs`
and `macos.rs` include it; `bientot-linux` loses the module in the same
pull request. The lock folder and the socket folder become two parameters. Linux keeps
both in `$XDG_RUNTIME_DIR`, as today. macOS puts the lock in the data
folder's `run/`, because macOS deletes files in `$TMPDIR` that nobody has
accessed for 3 days, and the socket in `$TMPDIR` for its short path; the
owner binds its socket again if it disappears. The data folder's `run/` is
the fallback for both.
Rejected: `bientot-macos` depending on `bientot-linux` (shared code would
name Linux, the reason spec 005 created `bientot-platform`); a copy.

**D4. A third wording.** `Wording` gains `Mac`; the string table resolves
a `.Mac` variant on macOS and the base elsewhere (`contracts/copy.md`). The
SC-012 test widens to three platforms.

**D5. A placement that hangs from an anchor.** `FlyoutPlacement::Below {
anchor, work_area }` (`data-model.md`). The app maps it to GPUI window
bounds next to `At`. A placement test with fixed displays covers a menu
bar on a second display and the clamp at the screen edge.

**D6. Notification permission at onboarding.** The reminders step of the
onboarding asks macOS for permission when the user enables reminders, so
the system prompt follows a sentence that explains it. Windows and Linux
show the same step without a prompt. **[UI]**, panel review.

**D7. The bundle is made by `vpk`, from our `Info.plist`.**
`scripts/release-direct.sh --target osx-arm64` builds the executable with
`--features direct`, prints `Info.plist` from `packaging/macos/Info.plist.in`
(`scripts/macos-info-plist.sh`), and runs `vpk pack --plist … --icon …
--signAppIdentity … --notaryProfile … --signEntitlements
packaging/macos/Bientot.entitlements`. A development build skips signing
and notarizing. Contract: `contracts/packaging.md`.

**D8. No App Sandbox, no Mac App Store.** As the owner answered Q3. The
hardened runtime is on; the entitlements file lists no exception.

### No scattered conditions

The rule of spec 005 holds. `scripts/check-platform-cfg.sh` gains
`crates/bientot-macos/` in its allowed places (T010). The allowlist gains
the macOS line of `crates/bientot-plugins/examples/hostile-corpus.rs`,
which measures its own memory with each system's call (T017), and loses the
`not(any(windows, target_os = "linux"))` line that the macOS one replaces.

### The compiler stays honest

| Check | Where | When |
| --- | --- | --- |
| Lint and test for Linux, cross-lint for Windows, platform-condition gate | `Rust` (Ubuntu) | every pull request, as today |
| Tests, release build, size, MSIX, Velopack on Windows | `Rust on Windows` | as today |
| Release build, size, glibc, desktop harness on Linux | `Rust on Linux` | as today |
| Lint and test the workspace, release build and size, hostile corpus, headless start (A-20) on macOS | `Rust on macOS` (`macos-15`) | the path filter of `Rust`, new |

A macOS cross-lint from Linux would need the macOS SDK, which Apple
licenses for Apple hardware; the native job replaces it (`research.md`,
R17).

## Conventions for the pull requests

- **Titles.** Conventional Commits with the scopes of `pr-title.yml`:
  `app`, `site`, `repo`. Until the launch, macOS pull requests are
  `build(app)`, `refactor(app)`, `test(app)`, `ci(repo)` or `docs(repo)`:
  no Windows or Linux user sees a change, so no release line is owed. The
  launch is one `feat(app)` (T086).
- **Release summary.** Any `feat(app)`, `fix(app)` or `perf(app)` pull
  request adds its file under `scripts/release-summary/`. From M7 a file
  may start with `platforms: macos`; `platforms:` accepts a list
  (`windows, linux`).
- **Size.** Every lot that adds a dependency states the macOS executable
  size before and after; `Rust on macOS` reports it against 20 MB from M1
  and fails above it once T013 has measured it.
- **UI and wording.** Tasks marked **[UI]** go through the three-reviewer
  panel (designer critique, UX writing, screenshot review) and update the
  GPUI mockups and the design system in the same pull request.
- **Real Macs.** Tasks marked **[DESKTOP]** cannot be proven by CI. Each
  says what to observe. They run on the owner's MacBook, on macOS 27 (Q9);
  macOS 15 is covered only by `Rust on macOS`. Results go to `research.md`
  under « Validation results » with the date, the Mac model, the macOS
  version and the build.
- **Owner.** Tasks marked **[OWNER]** need the Apple account, a secret or a
  decision only the owner has.
- **Issues.** One issue per lot under epic #345, opened when the lot
  starts, kept in step with `tasks.md` by the pull request that changes
  either.

## Complexity Tracking

| Addition | Why needed | Simpler alternative rejected because |
| --- | --- | --- |
| Crate `bientot-macos` | About 1 500 lines of AppKit, Core Graphics and Service Management calls, plus the `pmset` parser | Modules in `bientot-app/src/platform/` would put Objective-C bindings and their tests in the app crate and break the pattern of the two other platforms |
| `objc2-service-management` | `SMAppService` has no binding in the tree | Writing the `objc2` declarations by hand duplicates a maintained crate of the same family |
| `FlyoutPlacement::Below` | A menu bar flyout hangs from its item | `At` with a corner would put the flyout at the screen's corner, away from the item on a wide display |
| Velopack on a third platform | One update pipeline and feed for every direct build | Sparkle adds a second pipeline, feed format and embedded framework (`research.md`, R14) |
