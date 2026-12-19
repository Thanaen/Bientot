# The refresh on a long history

Every 30 seconds, Bientôt recalculates the current week and stores it (`LiveHost::refresh`). Only
the current week is recalculated, so the refresh should cost the same after two years of use as
after one week. It did not. With two years of history it took more than twice as long as with one
week, because one query read the whole history on every refresh. That query now does a quarter of
the work per day of history. A refresh after two years took about 1.5 ms instead of 2.5 ms.
Then the refresh stopped compiling its SQL statements again at every run: it now takes about
0.3 ms after one week and 1 ms after two years.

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

## Statements compiled again at every run (2026-12-18)

### Where the time went

A profile of the bench with 104 weeks (`perf record` on a release build that keeps its symbols)
put 90 % of a refresh in `LiveHost::recalculate`, and 43 % of it in `sqlite3Prepare`: SQLite was
compiling statements, not running them. Most of the store called `Connection::prepare` or
`query_row`, which compile the statement at every call. Taking them from the connection's statement
cache (`prepare_cached`) gained only 3 to 8 %.

A test that counts the calls to SQLite's authorizer, which SQLite makes only while it compiles a
statement, found 4,495 calls in 12 refreshes, cache or not. The calls came from `sqlite3_step`, so
SQLite was compiling the cached statements again before running them. Two rules of SQLite meet
there:

- When the value of a parameter could change the query plan, SQLite marks the statement to be
  compiled again when that parameter changes. An equality such as `Source = $source`, beside an
  index on another column, is enough: the planner guesses its selectivity from whether the value
  is 0 or 1.
- `sqlite3_clear_bindings` marks every such statement as expired. rusqlite's statement cache calls
  it on each statement it takes back.

So each statement with such a parameter was compiled at every run. The store has no statistics
tables (`ANALYZE` never runs), so these plans never depended on the values anyway.

### The change

`database::open` now turns on SQLite's query planner stability guarantee
(`SQLITE_DBCONFIG_ENABLE_QPSG`): one statement keeps one plan whatever its parameters. The store
takes its statements from the cache (`statements.rs`), which keeps 64 of them, more than the store
has. `BEGIN`, `SAVEPOINT`, `COMMIT` and `RELEASE` go through the cache too. The rollbacks and the
migrations still compile their statements, since they run rarely.

| Weeks of history | Before | After |
| --- | --- | --- |
| 1 | 0.85, 0.90, 0.86 ms | 0.31, 0.30, 0.32 ms |
| 26 | 0.96, 0.96, 1.01 ms | 0.47, 0.45, 0.48 ms |
| 104 | 1.45, 1.48, 1.56 ms | 0.96, 0.96, 0.95 ms |

Each cell is the median of five runs of 60 refreshes, the two builds alternated run by run on the
same machine as above. A refresh takes 64 % less time after one week, 52 % less after six months
and 36 % less after two years.

### What guards it

`refreshes_compile_no_statement_once_warm` in `crates/bientot-app/src/live/tests.rs` counts the
authorizer calls during 12 refreshes of a working stretch, after 12 refreshes that warm the cache.
It expects 0. It counts 4,325 without the guarantee, and 170 when `BEGIN` and `COMMIT` do not go
through the cache.

## The read of the weeks still to expire, again (2026-12-19)

After the change above, the same profile (`perf record` on the bench, all three histories) put
36 % of the refresh in `read_pending_expiry_weeks`, the part that grows with the history. The
query still reads the latest summary of every weekday before the current week: on two years of
weekdays it takes about 0.3 ms, about a third of a 0.8 to 1 ms refresh. Most of that time goes to
the date functions it calls for each day (`strftime`, `date`).

Two changes were weighed, and neither was kept:

- A recursive query that walks back week by week (the latest summarized day before the week,
  then the last weekday of that week, then its latest revision) instead of reading every day. It
  returns the same weeks as the windowed reference in the property test, but on two years of
  weekdays it took 242 µs instead of 297 µs, 19 % less: the date functions it calls once a week
  cost about as much as the ones the current query calls once a day. A refresh would save about
  7 %.
- Remembering that no earlier week is pending, until something writes a past summary. SQLite has
  no change counter for one table, so this needs a trigger and a migration, and an import that
  brings the same counter value would leave a week unexpired. The refresh after two years would
  save about 0.3 ms every 30 seconds, which is not worth that risk.

## Next lead

What is left of a refresh after two years grows with the history: the read of the weeks still to
expire reads the summary of every day (above), and no change found so far saves 20 %. After one
week, the refresh is mostly the recalculation itself. Storing today's summary less often is the
lead already noted in [writes-at-rest.md](writes-at-rest.md).
