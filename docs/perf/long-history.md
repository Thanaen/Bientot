# The refresh on a long history

Every 30 seconds, Bientôt recalculates the current week and stores it (`LiveHost::refresh`). Only
the current week is recalculated, so the refresh should cost the same after two years of use as
after one week. It did not. With two years of history it took more than twice as long as with one
week, because one query read the whole history on every refresh. That query now does a quarter of
the work per day of history. A refresh after two years takes about 1.5 ms instead of 2.5 ms.

## How to measure

```sh
cargo test --release -p bientot-app --lib measure_refresh_on_a_long_history -- --ignored --nocapture --test-threads=1
```

The bench (`measure_refresh_on_a_long_history` in `crates/bientot-app/src/live/tests.rs`) builds
three histories, each on a new data folder: it works 9 hours on each weekday of 1, 26 or 104 weeks,
so that each week earns credit. It then works Monday and Tuesday of the next week and two hours of
the Wednesday. Then it times 60 refreshes, 30 seconds apart, five times, and prints the median and
the range of the time per refresh.

The time depends on the machine. The numbers below come from a 4-core Intel Xeon at 2.3 GHz, release
build. The test binaries built before and after the change ran three times each, alternated run by
run, so that both shared the same conditions.

## Where the time went

For this pass only, a copy of the bench added SQLite's profile hook (`Connection::trace_v2` with
`SQLITE_TRACE_PROFILE`, rusqlite's `trace` feature) and summed the time of each statement over 100
refreshes. With one week of history, the statements took 0.34 ms of the 1.1 ms refresh. With 104
weeks, they took 1.9 ms of 2.7 ms, and one statement alone took 1.3 ms: the read of the weeks whose
credit still has to expire (`WeeklyCreditRepository::read_pending_expiry_weeks`).

Before it recalculates the current week, each refresh closes the earlier weeks whose credit or debt
still waits for its Friday expiry. To find them, the query took the latest summary of every day of
the history, computed the week of each one twice with `strftime`, `printf` and `date`, and numbered
the days of every week with a window function. It did all of this for every day ever stored,
although the answer is almost always empty: the refresh before closed those weeks already.

## The change

The query no longer numbers the days of every week. For each day that holds credit or pending debt,
it asks the primary key whether a later weekday of the same week exists. That probe rejects most
days, and only then does the query check, again through the primary key, that the row is the latest
revision of its day. A day that passes both is the last summarized weekday of its week. SQLite tests
these terms in the order written, so the order is part of the change: with the revision check first,
the query took about 35 % longer (timed with Python's SQLite 3.53, not the bundled one).

For every date the app writes (`format_date`, `YYYY-MM-DD`), the result is the same: the same weeks,
in the same order. Two years of weekdays take 11,667 steps of SQLite's virtual machine instead of
46,659.

| Weeks of history | Before | After |
| --- | --- | --- |
| 1 | 1.06, 1.08, 1.06 ms | 0.95, 1.03, 0.95 ms |
| 26 | 1.43, 1.43, 1.44 ms | 1.11, 1.25, 1.14 ms |
| 104 | 2.36, 2.55, 2.49 ms | 1.59, 1.46, 1.55 ms |

Each cell is the median of five runs of 60 refreshes. After one week the query had little to read,
and the difference is close to the noise. After two years the refresh takes 38 % less.

The refresh still grows with the history, by about 0.3 ms per year of weekdays instead of 0.7 ms,
since the query still reads the summary of every day to know whether it holds credit.

## What guards it

Both tests are in `crates/bientot-store/src/credit/weekly/tests/pending_expiry.rs`, which keeps a
query equivalent to the windowed one as the reference.

- `pending_expiry_weeks_agree_with_the_windowed_query` (property test): on random histories of
  seven weeks, with weekends, several revisions of a day, credit and debt, the query returns the
  same weeks as the reference. It fails when the check for a later revision, the check for a
  later weekday or the weekday filter is removed.
- `pending_expiry_weeks_take_under_a_third_of_the_windowed_steps_on_two_years`: on two years of
  weekdays, the query takes under a third of the virtual machine steps of the reference. Both
  run in the same test, so a newer SQLite moves both counts.

## Tried and dropped

- Grouping the days by a week number from `julianday` and keeping the last day of each week
  with `MAX`. It reads every summary and sorts every week, as the window did, and took as long as
  the change above.
- Remembering in memory that no earlier week is pending, until the next Monday. Every path that
  writes summaries would have to clear it, and one that did not would leave a week's credit
  unexpired. What is left of the query is not worth that risk.

## Next lead

What is left of a refresh is mostly the recalculation itself: after one week, the SQL took 0.34 ms
of a 1.1 ms refresh, and the 7 transactions a refresh commits took 0.2 ms of that together. Storing
today's summary less often is the lead already noted in [writes-at-rest.md](writes-at-rest.md).
