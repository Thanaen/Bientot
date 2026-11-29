# Power history recovery

Bientôt reads when the computer was off or asleep before it started. Each
platform reads its own log; the pairing and the recording are shared.

## Windows

Bientôt reads the Windows System event log before it calculates the first
summary after startup. The read is local and read only. It uses event XML from
the official Windows Event Log API and never depends on localized message text.

The accepted boundaries are deliberately narrow:

- Kernel-General event 13 supplies a shutdown boundary from `StopTime`.
- Kernel-General event 12 supplies a boot boundary from `StartTime`.
- Kernel-Power event 42 supplies a suspend boundary from `TimeCreated`.
- Kernel-Power event 107 supplies a resume boundary from `TimeCreated`.

Only an unambiguous shutdown followed by a boot, or suspend followed by a
resume, creates an excluded interval. Missing, malformed, conflicting, or
out-of-order boundaries create no interval. A boot without a shutdown clears
old session knowledge but does not invent powered-off time.

The reader scans the matching log to EOF and retains at most 4,096 records. It
does not filter by `TimeCreated`, because Kernel-General `StartTime` and
`StopTime` are authoritative and can be ordered differently. Reaching the cap
before EOF returns no historical intervals as Truncated. Startup allows three
seconds for the read, then continues with conservative unknown session and power
boundaries. These
boundaries stop a lock or suspend observed before the workday from standing in
for missing history. A real observation at the exact workday boundary is applied
after the reset and remains authoritative. A real in-window lock still produces
provisional review time even when power continuity is unknown. Active and idle
periods recorded by the built-in source also remain usable after a reset. A
gap without such evidence remains unknown.

Every persisted boundary key includes its provider, event ID, record ID, and UTC
timestamp. Re-reading the same history is idempotent, including after the System
log is cleared and record IDs are reused. Both ends of one recovered interval
are written in one SQLite transaction.

`bientot-platform` pairs and records the boundaries (`power_history.rs`), and
its tests cover the rules above. `bientot-windows` reads them from the System
log (`power_history.rs`); its tests replay sanitized event XML, and the native
event log read runs only on Windows (`cargo test -p bientot-windows`).

## Linux

Bientôt reads the system journal through `journalctl`, locally and read only,
with `LC_ALL=C` so that no output depends on the language. It runs two
commands, both with `--system --output=json --no-pager`, and kills each after
three seconds, when startup stops waiting:

- `--list-boots` lists the boots. Each one gives a boot boundary at its first
  entry. Every boot but the running one also gives a shutdown boundary at its
  last entry, so the time off between two boots pairs as on Windows.
- The newest entries whose `MESSAGE_ID` is `SD_MESSAGE_SLEEP_START`
  (`6bbd95ee977941e497c48be27c254128`) or `SD_MESSAGE_SLEEP_STOP`
  (`8811e6df2a8e40f58a94cea26f8ebf14`), the ids of systemd's `sd-messages.h`,
  give a suspend or a resume boundary at their `__REALTIME_TIMESTAMP`.

The pairing rules are those above. Keys name the boot id: `journal-boot:<id>`
and `journal-shutdown:<id>` for boots, `journal:<_BOOT_ID>:<__MONOTONIC_TIMESTAMP>`
for sleep entries, which name the entry whatever journal file holds it. More
than 4,096 boundaries read as Truncated, and an entry that cannot be decoded
as malformed: neither records an interval.

A user outside the journal's groups (`adm`, `wheel` or `systemd-journal`,
depending on the distribution) gets `insufficient permissions` on standard
error. That refusal, a missing `journalctl`, an empty boot list, or the table
an older systemd prints instead of JSON read the boot time instead:

- `btime` in `/proc/stat` gives one boot boundary, keyed `boot:<boot_id>`, so
  old session knowledge is cleared without inventing powered-off time.
- When `CLOCK_BOOTTIME` and `CLOCK_MONOTONIC` differ by more than five seconds,
  the computer slept since the boot at instants nothing records. The read then
  records no boundary, and the time stays unknown and can be declared by hand.
  On the first start since that boot, Bientôt keeps the span from the boot to
  this start in `app-state.json` (`unseenSleep`, the latest 16). A later start
  in the same boot keeps none: the clocks add up every sleep since the boot,
  and Bientôt may have seen the later ones (`lastStart` tells which start came
  first). The bubble of a gap within that span, in the week, says first that
  the computer slept between its start and Bientôt's launch at instants that
  are not known.

A Flatpak holds no journal in its sandbox and reads the boot time alone. A read
that fails or stops short logs `power_history.recovery_unavailable` with a
reason that names `linux-power-history`, or `linux-boot-time` in a Flatpak.
A sleep the boot time cannot place logs the status `SleepUnknown` and the
reason `<name>-sleep-unknown`, apart from `<name>-record-limit`.

`bientot-linux` reads the journal (`journal.rs`, `journal/journalctl.rs`). Its
tests replay output laid out as journald 255 writes it, and the native read
runs on Linux. Which users of Ubuntu, Fedora and Linux Mint may read the
journal by default is still to be checked on real desktops.
