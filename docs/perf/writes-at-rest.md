# Disk writes at rest

Bientôt stays open in the notification area all day, and on many computers all week. While it
sits there it does two things on a timer:

- every 5 seconds, it samples whether the user is active (`LiveHost::poll`);
- every 30 seconds, it recalculates the current week and stores it (`LiveHost::refresh`).

Both cost little CPU: about 10 µs for a sample and 1 to 2 ms for a refresh, measured below. What
they write to disk is the larger cost, because each write is a SQLite transaction that goes
through the write-ahead log and, later, a checkpoint into the database file.

## How to measure

```sh
cargo test --release -p bientot-app --lib measure_writes_at_rest -- --ignored --nocapture --test-threads=1
```

The bench (`measure_writes_at_rest` in `crates/bientot-app/src/live/tests.rs`) starts Bientôt on
an empty data folder, then works 9 hours on each weekday of four weeks, so that each week earns
credit. It then refreshes 120 times, 30 seconds apart with no activity, in three situations, and
prints for each:

- the rows SQLite changed per refresh (`Connection::total_changes`);
- the bytes the process wrote per refresh (`wchar` in `/proc/self/io`, Linux only);
- the time per refresh.

Rows and bytes do not depend on the machine. The time does. The numbers below come from a
4-core Intel Xeon at 2.1 GHz, release build, three runs each.

## What the refresh wrote

The refresh recalculates the days of the week and compares each one with the stored summary.
A day whose material is unchanged keeps its stored revision. But the week's credit ledger was
then always replaced: every movement of the week deleted and inserted again, in one transaction,
even when the new ledger was identical to the stored one.

Today's summary itself changes on every refresh of a working day, because it is calculated up to
the current instant. So on a working day the refresh appends a revision for today, and the
ledger movements of today change with it. On a day off, or once the week is settled, nothing
changes, but the ledger was rewritten all the same.

## The change

`WeeklyCreditRepository::commit` (`crates/bientot-store/src/credit/weekly.rs`) now compares the
new ledger with the stored one, in the form they are stored in and in any order. When no revision
is appended and the ledger is the same, it ends the transaction without writing anything.
Otherwise it replaces the week's ledger as before.

## Results

| Situation | Rows changed per refresh | Bytes written per refresh | Time per refresh (median) |
| --- | --- | --- | --- |
| Saturday after a week that earned credit, before | 28 | 37,592 | 2.26 ms |
| Saturday after a week that earned credit, after | 0 | 0 | 1.32 ms |
| Monday, at work, before and after | 2 | 8,480 | about 1.1 ms |
| Wednesday, at work, before and after | 10 | 35,532 | about 1.8 ms |

On a day off with Bientôt open, that is about 4.5 MB an hour that are no longer written, or
about 108 MB a day, without counting the checkpoints that copy the log into the database file.
The working days are unchanged: the summary of today has to be stored, and that is the next
lead below.

## What guards it

- `a_commit_that_changes_nothing_writes_nothing_and_a_new_ledger_still_replaces_the_week`
  (`bientot-store`): a commit with no new revision and the same ledger, in another order, changes
  no row; a different ledger still replaces the stored one.
- `a_refresh_on_a_day_off_that_changes_nothing_writes_nothing` (`bientot-app`): after a week that
  earned credit, ten refreshes on the Saturday change no row, and the ledger is not empty.

Both fail without the change.

## Tried and dropped

- Writing only the ledger movements that changed, rather than replacing the week's ledger. On the
  Wednesday it cut the rows changed from 10 to 4.1 per refresh, but the bytes written stayed at
  35.4 KB: SQLite writes whole pages, and the same pages were touched. No gain, so not kept.

## Next lead

On a working day, each refresh stores a new revision of today's summary, about 8 to 35 KB every
30 seconds. The week window reads the week as the last refresh stored it, so storing today less
often would make that window show an older today. Changing it needs the week window to show
today from the calculation in memory first. That is a design change, left for a later pass.
