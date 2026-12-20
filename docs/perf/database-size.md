# Database size, export and import on a long history

Bientôt keeps every day it counted in one SQLite file. This pass measured how that file grows
with the history, and how long « Paramètres › Données » takes to export it, to read an exported
file and to import it. All three stay small and fast after two years of work, so the code is
unchanged and this file records the measurements.

## How to measure

```sh
cargo test --release --locked -p bientot-app --lib measure_database_size_on_a_long_history -- --ignored --nocapture --test-threads=1
```

The bench builds a history in a temporary folder the way the app does: the sampler every 5
seconds and the refresh at the end of each day, nine hours on each weekday, for 1, 26 and 104
weeks. It then empties the SQLite log into the file, prints the file's size and the six largest
tables and indexes (`dbstat`), and times three steps of `bientot_store::transfer`, median of 5
runs each:

- the export, which writes a copy of the database with `VACUUM INTO`;
- the read of an exported file, which the import dialog does to show what the file holds;
- the import that the next start applies, on a folder where Bientôt never ran.

The sizes are the same from one run to the next. The times below come from three runs on one
machine (4 cores, Linux), as the range of their medians.

## Results

| History | Database file | Export | Read of the file | Import |
| --- | --- | --- | --- | --- |
| 1 week | 110 592 bytes | 3.6 to 3.8 ms | 0.18 to 0.21 ms | 2.4 to 2.7 ms |
| 26 weeks | 434 176 bytes | 4.3 to 4.9 ms | 0.39 to 0.45 ms | 3.2 to 3.7 ms |
| 104 weeks | 1 429 504 bytes | 5.7 to 6.9 ms | 1.06 to 1.16 ms | 5.5 to 6.5 ms |

The exported file is a little smaller than the database (1 196 032 bytes at two years), because
`VACUUM INTO` leaves out the free pages.

What fills the file at two years, out of 1.43 MB:

| Table or index | Bytes | Rows | What it holds |
| --- | --- | --- | --- |
| `DailySummaryRevision` | 712 704 | 520 | The latest calculation of each day, with its breakdown as JSON |
| `CreditLedgerEntry` and its two indexes | 528 384 | 1 452 | What each day earned, used and lost of the credit |
| `ActivitySpan` and its index | 98 304 | 535 | The periods of activity the day is calculated from |

The file grows by about 2.7 KB for each day worked, so about 0.7 MB a year. Older revisions of a
day are deleted when a new one is stored, so a day costs the same however often it was
recalculated.

## Why nothing changed

- An export or an import of two years takes under 7 ms, behind a file dialog that the user
  takes seconds to answer. Nothing a user can notice is left to gain.
- 1.4 MB for two years is about a twentieth of the size of the Linux executable. Even an order
  of magnitude less would not change what the user sees.

## Limits of the bench

The bench types without a pause, so each day has a single activity span. A real day with breaks
has more: one more span each time the user comes back from being away. A span and its index
entry take about 184 bytes (98 304 bytes for 535). A day broken into 50 spans would add about
4.8 MB to two years of history, inferred from that size and not measured, and the file would
still be under 7 MB.

## Next lead

None in this area. Measure again if a change stores something new for each sample or each
refresh, since that is what would make the file grow faster than the days.
