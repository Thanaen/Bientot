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
credit. It then refreshes 120 times, 30 seconds apart with no activity, in three situations (the
section on the sampler below adds two more), and prints for each:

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

## Working days (#343)

On a working day the refresh still stored a new revision of today, and the week's ledger with
it, every 30 seconds. Today's summary is calculated up to the current instant, so its fingerprint
changes on every refresh, even when the only thing that happened is time passing.

### The change

The periodic refresh now runs the weekly recalculation in checkpointing mode
(`WeeklyRecalculation::checkpointing` in `crates/bientot-core/src/weekly.rs`). It skips the
commit when all of these hold:

- the only revision to append is today's, and today is still running;
- the stored copy of today is less than 5 minutes old (`RunningDay::CHECKPOINT`);
- today differs from that copy only by time passing (`only_time_passed`): the same segments,
  of which only the last timed one may end later, with the same start, kind and label; the same
  corrections, reviews, target, indicator, source quality and debt flag.

The totals, the credit and the projected departure follow from those and the clock, so they are
left out of the comparison. When the commit is skipped, nothing is written: the stored day and
its ledger stay the pair the last commit wrote, and the new calculation is kept in memory
(`RunningDay`). Anything else stores at once: a new segment (a lock, an idle stretch, a pause),
a correction, a review, the target reached.

Three places use the copy in memory:

- The week window shows today from it (`HistoryService::current_week_with`), so the week is as
  fresh as the flyout.
- Quitting the app stores it (`LiveHost::shut_down`).
- The next commit replaces it.

What it costs:

- If the app is killed or the computer loses power, the stored copy of today can be up to 5
  minutes old instead of 30 seconds. Quitting, logging off and shutting down store it. The
  activity itself is stored separately by the sampler, so a later refresh of that week
  recalculates the day from it. A week that is not refreshed again (the app next starts in a
  later week, and the week owes no credit expiry) keeps the shorter day, and so does a data
  export taken in the meantime, which copies the database as it is.
- A settings change that moves only what the comparison leaves out (lunch, preferred departure,
  a credit cap that changes only today's credit) reaches the stored copy up to 5 minutes later.
  The flyout and the week show it at once.
- The running day in memory counts as stored material for the clock check: a clock moved back
  before it fails the refresh, as a clock moved back before a stored day already did.

### Results

Same bench, same machine, release build. The last row samples the activity every 5 seconds
between refreshes, as the app does, and counts what the samples store too.

| Situation | Rows changed per 30 s, before → after | Bytes written per 30 s, before → after |
| --- | --- | --- |
| Monday, at work | 2 → 0.2 | 8,480 → 1,064 |
| Wednesday, at work | 10 → 1.0 | 35,532 → 3,502 |
| Wednesday, at work, sampled every 5 s | 10.5 → 1.5 | 23,275 → 4,326 |

The refresh itself writes about 10 times less on a working day: one commit every 5 minutes
instead of every 30 seconds. With the sampler counted, the app writes 5.4 times less, about
0.5 MB an hour instead of 2.8 MB. The time per refresh also drops (Wednesday, 0.9 → 0.6 ms),
because most refreshes no longer write.

The sampled row writes fewer bytes before the change than the unsampled one, with more rows.
The likely cause, not verified, is that its summary rows are smaller: sampled activity makes one
active segment, where an hour without samples gives a longer breakdown. Compare each row with
itself.

### What guards it

In `crates/bientot-app/src/live/tests.rs`:

- `a_steady_working_stretch_stores_today_once_every_five_minutes`: nine refreshes of steady
  work change no row and keep the stored revision; the tenth stores today again, and 10 minutes
  store it twice.
- `a_lock_stores_today_at_the_next_refresh`: a change other than time is stored at once.
- `the_week_shows_today_as_the_last_refresh_calculated_it`: after refreshes kept in memory, the
  week draws today up to now.
- `quitting_stores_today_that_only_the_last_refresh_knew`: quitting stores the copy in memory.
- `a_clock_moved_back_before_today_kept_in_memory_fails_the_refresh`: the clock check still
  sees the copy in memory.

The first, third, fourth and fifth fail without the change. The week test also fails without the
overlay alone.

## The sampler's writes (2026-12-13)

The sampler checks the activity every 5 seconds and stores the settled end of the open activity
span about once a minute. The bench now has a fifth row that samples for an hour without any
refresh, to tell what the sampler stores from what the refresh stores. Three runs, identical
counts:

| Situation | Rows changed per 30 s | Bytes written per 30 s |
| --- | --- | --- |
| Wednesday, at work, sampled every 5 s | 1.51 | 4,326 |
| Wednesday, at work, the samples alone | 0.46 | 1,888 |

Each stored sample is one small update, and SQLite writes a whole 4 KB page to its log for it,
so the sampler costs about 1.9 KB every 30 seconds: under half of what the app writes on a
working day.

What limits it is the page, not the row: a smaller row would write the same page. The only lever
is to store the span less often. Storing it every 5 minutes, like the refresh, would cut the
sampler's writes by 5 and the total by about 35 % (4.3 → 2.8 KB every 30 s).

The code stays as it is:

- The gain is far from an order of magnitude for the whole app.
- The activity spans are the evidence everything else is calculated from. The refresh can skip a
  commit because a later refresh calculates the day again from the spans; nothing can rebuild a
  span that was never stored. If the app is killed or the computer loses power, up to a minute
  of activity is lost today. Storing every 5 minutes would make that up to 5 minutes, lost for
  good.

## Next lead

On a working day the app now writes about 0.5 MB an hour, in two parts of similar size: the
sampler's page a minute (44 %), and the refresh's commit every 5 minutes (56 %). A commit rewrites
today's revision and the four ledger rows of the week, because each ledger row names the revisions
it was calculated from. Neither part can shrink by an order of magnitude without storing less often,
and so losing more on a crash. Writes at rest are done until another area changes what is stored.
