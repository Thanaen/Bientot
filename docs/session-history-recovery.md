# Session history recovery

On its first start, Bientôt rebuilds how the session went that day before it
watched it. Each platform reads its own source; the recording and the
accounting are shared.

## Windows

Bientôt can read when the user's session was opened, locked, unlocked and closed
before it started watching. The read is local and read only. It uses event XML
from the official Windows Event Log API and never depends on localized message
text.

The source is the `Microsoft-Windows-Winlogon/Operational` log. Windows keeps it
by default and a standard user can read it. Winlogon logs event 811 each time
one of its subscribers starts handling a session notification. The `Event` field
of the event data names the notification:

| `Event` | Boundary |
| --- | --- |
| 2, 12 | Logon |
| 3, 13 | Logoff |
| 4, 8 | Lock (8: disconnected by Switch User) |
| 5, 9 | Unlock (9: reconnected) |

Other notifications, such as the screen saver (6, 7) and the system's own (0,
1), are not boundaries. Event 812, which marks the end of the same handling, is
not read.

The query keeps the events of the current user, by security identifier, from
24 hours before the window. Every subscriber logs each notification, so one lock
appears several times within a few milliseconds. Of a run of boundaries of one
kind, only the first is kept. The last boundary before the window tells the
state of the session when the window began.

The reader keeps at most 4,096 records. Reaching the cap, an unreadable log or a
malformed record returns no history at all, since a missing record could hide a
lock between two of the others.

### Recording and accounting

On its first start, before any session state is stored, the app reads the
history of the current workday (`LiveHost::recover_session_history`, called
from `catch_up` before the current session state is recorded). A later start
reads nothing: the time Bientôt was not running then stays unknown, as before.
A failed read logs `session_history.recovery_unavailable` with its reason.

`SessionHistoryRecovery` records the boundaries from the start of the workday to
the moment the app starts watching, in one transaction. Logon and unlock record
an unlocked session, lock a locked one, and logoff an unknown one: a closed
session tells nothing about the user. Each key starts with `session-history:`
and names the record ID and the UTC instant, so reading the same history again
records nothing new. The ledger gives these transitions the origin
`windows-session-history`. A read that fails, times out after three seconds or
cannot be recorded records nothing.

The accounting credits provisionally, with the label `RebuiltWork`, the time
without any activity evidence while such an unlock holds, outside lunch: time no
source covered, or time the activity source left uncovered
(`activitywatch:coverage-gap`), as the built-in source does before its first
sample. The session state Bientôt observes when it starts replaces it, so the
rule stops where Bientôt starts watching. Each run of rebuilt time has its own
review, with the reason `RebuiltSession`, so that an answer never covers the
lunch or the sleep between two runs. The day cannot be finished at such a
review. The app names such a review « Avant Bientôt » in the flyout, the tray
menu and the week, and offers no « Terminer la journée » for it. A lock read
from the log is a lock like any other: it counts as locked work or lunch, and a
long one asks for a review.

`bientot-platform` implements the recovery (`session_history.rs`); its tests
account the recorded history. `bientot-windows` reads the boundaries from the
Winlogon log (`session_history.rs`); its tests replay event XML shaped as a real
log renders it, and the native query runs only on Windows
(`cargo test -p bientot-windows`).

## Linux

Linux keeps no record of past locks: logind's `LockedHint` is a current value,
and desktops do not log their lock screen. Bientôt reads only when the session
opened, from the `Id` and `Timestamp` properties of the logind session. It
finds the session as the lock watch does: by its process id, then by
`XDG_SESSION_ID`, then as the user's display session. A Flatpak starts at
`XDG_SESSION_ID`, since its process ids are not the host's.

The opening is one logon boundary, keyed `logind-session:<Id>`, and the log
says that locks are not recorded. The recording and the accounting are those
above, under decision D-026:

- The time from the opening to the first start counts provisionally as
  rebuilt work, outside lunch and outside the sleep the power history
  recorded. Each run has its own « Avant Bientôt » review, whose Linux text
  says that Bientôt cannot tell whether the screen was locked.
- Without a readable journal, sleep since the boot is not known, so it stays
  inside the rebuilt time, which the user reviews.
- A session opened before the workday rebuilds nothing, as on Windows when no
  unlock happened that day.
- When logind does not know the opening (`Timestamp` is 0), or no system bus
  or session answers, nothing is rebuilt and
  `session_history.recovery_unavailable` logs
  `linux-session-history-unavailable`.

The ledger keeps these transitions under the same `session-history:` keys and
origin as on Windows. `bientot-linux` reads the opening
(`session_history.rs`); `tests/session_history.rs` runs the first start with
and without the journal, in a Flatpak and with an unknown opening, and
accounts the day.
