# Data Model: macOS support

No accounting type changes. This feature widens three shared enums, adds
one placement shape, names macOS evidence in the ledger, and lists the
files Bientôt writes outside its data folder on a Mac.

## Shared types that change

| Type | File | Change | Rules |
| --- | --- | --- | --- |
| `InstallKind` | `crates/bientot-platform/src/system.rs` | Gains `MacApp` | The Velopack app bundle outside the Mac App Store. Decides: updates through Velopack, start at sign-in through `SMAppService`, usage-signal channel `macos`. A macOS run outside a bundle (`cargo run`) is `Development` and sends nothing. `InstallKind::ALL` gains it |
| `Channel` | `crates/bientot-domain/src/usage_ping.rs` | Gains `MacOs`, wire name `macos` | No `desktop` or `session` key: `on_desktop` is never called for it (`contracts/usage-signal.md`) |
| `Wording` | `crates/bientot-app/src/strings.rs` | Gains `Mac` | Resolves `.Mac` variants (`contracts/copy.md`); tests keep reading the base texts |
| `FlyoutPlacement` | `crates/bientot-platform/src/placement.rs` | Gains `Below { anchor: Rect, work_area: WorkArea }` | `anchor` is the menu bar item's rect, in physical pixels, top-left origin. The app puts the panel's top at the top of `work_area` (under the menu bar), its right edge at the anchor's right edge, then clamps it 12 px inside `work_area`. Never chosen on Windows or Linux |
| `SystemDescription` | `crates/bientot-platform/src/system.rs` | No change of shape | On macOS: `distribution = "macos"`, `distribution_version` = `major.minor.patch` of the system, `desktops` empty, `session_type` `None`. The architecture stays in the snapshot's `runtime`. Spec 005 named the fields after Linux; renaming them is not worth a migration of the export |

Existing types that macOS uses unchanged, with their meaning there:

| Type | macOS meaning |
| --- | --- |
| `LastInputReading` | Built by `reading_from_idle(uptime, idle)`, `idle` from `CGEventSource`, `uptime` from the clock T030 picks (`research.md`, R5) |
| `LifecycleChange` | The four changes of Windows and no other: lock, unlock (screen-lock notifications), inactive and active session (workspace session notifications, recorded as lock and unlock), suspend and resume (`willSleep`, `didWake`) |
| `SessionSnapshot` | `session` from `CGSessionCopyCurrentDictionary` (on console or not); `lock_reporting = Unavailable` until the first lock or unlock notification proves the notifications arrive, then `Live` (as Linux on the first true `LockedHint`) |
| `PowerBoundary` | From `pmset -g log` lines; `source_key` is the line's timestamp and kind, stable across reads; recording is idempotent on it |
| `SessionBoundary` | At most one, of kind `Logon` |
| `LockHistory` | `NotRecorded`: switches the recovery to D-027 |
| `TrayHost` | Always `Present`: macOS always has a menu bar. A hidden item cannot be detected (`research.md`, R3) |
| `Frame` | `App`: the panel is transparent and borderless; the app draws corners and shadow |
| `StartupRegistrationState` | Mapped from `SMAppService.Status` (`contracts/macos-backends.md`) |
| `LaunchIntent` | `SignIn` when the launch-as-login-item event is present (A-14), else `Manual` |

### State of each capability

Shown to the user when not available (`spec.md`, FR-011, FR-013, FR-017).

```text
Tray          Present                          (always; hidden items are not detectable)
Idle          HidIdle ⇄ None                   (None only if the call fails)
Lock          Unavailable → Live               (Live from the first lock or unlock notification of the launch)
PowerHistory  PowerLog | BootTimeOnly          (per start)
Notifications Authorized | Denied | NotDetermined | Unavailable (no bundle)
Startup       StartupRegistrationState         (read when the settings open and after a change)
```

## Stored values

### `settings.json`

No new key. `schemaVersion` stays 1. A file written on one platform is
valid on the others.

### `app-state.json`

No new key. The Linux keys (`windowModeNoticeDismissed`, `autostartGranted`)
are kept untouched and never written on macOS. The notification permission
lives in macOS, not in Bientôt.

### Ledger

No migration. macOS evidence uses the existing tables with these origin
strings, beside the Windows and Linux ones:

| Origin | Written by | Rows |
| --- | --- | --- |
| `macos-power-history` | Power log reader | Sleep, wake and boot boundaries. No shutdown row is read: a boot after a sleep with no wake pairs as an unexpected restart, as on Windows (`contracts/macos-backends.md`). The boot boundary comes from `sysctl kern.boottime` |
| `macos-boot-time` | Fallback without a readable power log | The same boot boundary from `sysctl kern.boottime`, alone, with `misses_sleep() = true` |
| `macos-session-history` | First-start recovery | The login, and the « Avant Bientôt » review |

Live lifecycle transitions and activity spans carry no platform mark. A
test proves that a ledger with macOS origins is read without loss by the
Windows and Linux builds and the reverse (T046).

Operation keys keep using `dotnet_ticks`, unchanged.

### Time-zone identifiers

IANA names, as on Linux. A ledger imported from Windows keeps its Windows
key names, resolved through the CLDR table.

## Files outside the data folder (macOS)

| Path | Owner | Removed by |
| --- | --- | --- |
| The Login Items registration of the bundle | `SMAppService.mainApp`, when the user turns on start at sign-in | Turning the switch off, or deleting the app |
| The notification permission | macOS, at the first request | The user, in System Settings › Notifications |
| `<data folder>/run/<stem>.lock` (stem: the instance key's first 41 characters) | Single instance | Never; the lock is released when the owner exits. It lives in the data folder because macOS deletes files in `$TMPDIR` that nobody has accessed for 3 days, which would let a second owner take a new lock |
| `$TMPDIR/bientot/<stem>.sock` | Single instance | The owner at exit, or the next owner after a crash. If macOS deletes it under a running owner, the owner binds it again (`contracts/macos-backends.md`) |
| `~/Library/Caches/velopack/<packId>/packages/` | Velopack, when an update downloads | Velopack after it applies the update |
| The menu bar position (AppKit's saved position of the status item, under the autosave name) | AppKit, when the user Command-drags the item | AppKit |

The data folder itself is `~/Library/Application Support/Bientot`, with
the same contents as on the other platforms (`docs/privacy.md`). Its
`logs/` stays inside it. `docs/privacy.md` lists the rows above (T084).

## Bundle identity

| Item | Value | Fixed by |
| --- | --- | --- |
| Bundle identifier | `dev.bientot.Bientot` | Q4. Cannot change after the launch without losing the notification permission and the Login Items entry |
| Signing team | The owner's Developer ID team | The owner's individual Apple Developer membership (Q11) |
| Velopack pack id | `<packId>`: the pack id of Windows and Linux, unchanged | `scripts/release-direct.sh` |
| Display name | `Bientôt` | Q13 |
