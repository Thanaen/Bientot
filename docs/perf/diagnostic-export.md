# The diagnostic export

« Exporter le diagnostic… » writes a ZIP of three entries (`DiagnosticExport::export`, in
`crates/bientot-core/src/diagnostics/export.rs`): `manifest.json`, `snapshot.json` and
`logs.jsonl`. To fill `logs.jsonl`, it reads the newest five log files, at most 5 MiB of them,
parses each line as JSON, keeps a few fields of at most 10,000 records, and holds the result in
memory. It then deflates the three entries at the highest level (`zip.rs`), writes the archive
beside the destination, flushes it to the disk and moves it over the destination.

This pass measured one export. With an empty or a typical log folder, it takes under 1 ms. With
the largest logs the settings allow, it takes about 39 ms of CPU and holds 2.4 MB of heap at most.
It runs on a background thread, after the save dialog, when the user asks for it. Most of the
time goes to parsing the lines, and a third of that to copies of JSON names made only to compare
them. Comparing the names in place saved 18 % of the export, under 20 % of what the user waits
for, so the code is unchanged and this file keeps the bench and the numbers.

## How to measure

The bench (`measure_exports` in `crates/bientot-core/tests/diagnostics_export.rs`):

```sh
cargo test --release --locked -p bientot-core --test diagnostics_export measure_exports -- --ignored --nocapture
```

The bench writes its log folders with the app's logger (`LocalDiagnosticLogger`), on a clock that
ends a minute before the export's, so every record is within the 14 days kept:

- **Empty folder.** The folder exists and holds no file. A run with no folder at all is also
  printed.
- **Typical.** Five launches, each in its own file, as each launch of the app opens a new file.
  Each launch logs 16 entries: its five launch events (`tray.backend`, `tray.host`,
  `startup.tray_ready`, `idle.backend`, `lifecycle.watch_failed`), three clicks on a
  notification, a failed update check and seven failed refreshes. That is 80 entries in
  12,940 bytes.
- **Default limits full.** Five files of 1 MiB, the default limits, filled by a refresh that fails
  every 30 seconds, as in [#388](https://github.com/Thanaen/Bientot/issues/388): 24,000 lines in
  4.6 MB. The export keeps such a record, so this is the most expensive kind of line.
- **One file of 20 MiB.** The largest file the settings allow (`DiagnosticLogOptions` and its
  absolute maximum total of 20 MiB), filled the same way: 108,000 lines in 20.8 MB. The export
  reads only its first 5 MiB, about 27,000 lines.
- **5,120 files of 4 KiB.** The most files the settings allow, since a file holds at least
  4,096 bytes. The export examines only 256 entries of the folder and reads the five newest.

Each case is exported 7 times (`EXPORT_RUNS`). The bench prints the median and the range of the
wall time and of the CPU time of the exporting thread, from `/proc/thread-self/schedstat`. A
counting global allocator in the test binary prints the heap that the export held at most beyond
what was held before, and the allocations it made. The bench then deflates the three entries alone,
at the export's level, and prints that time and the heap it holds. `EXPORT_ONLY=<text>` keeps
the cases whose name holds the text. `EXPORT_KEEP=<folder>` copies each archive there, so that two
builds can be compared with `cmp`.

The profile comes from callgrind, on a build that keeps its symbols, with the instructions counted
only inside `DiagnosticExport::export`:

```sh
CARGO_TARGET_DIR=target/prof CARGO_PROFILE_RELEASE_STRIP=none CARGO_PROFILE_RELEASE_DEBUG=line-tables-only \
  cargo test --release --locked -p bientot-core --test diagnostics_export --no-run
bench=$(ls -t target/prof/release/deps/diagnostics_export-* | grep -v '\.d$' | head -1)
EXPORT_ONLY="default limits" EXPORT_RUNS=1 valgrind --tool=callgrind --collect-atstart=no \
  --toggle-collect='*DiagnosticExport>::export' --callgrind-out-file=cg.out \
  "$bench" measure_exports --ignored --exact --nocapture
callgrind_annotate --inclusive=yes cg.out | head -60
```

`perf` does not run in this container, as in [diagnostic-log.md](diagnostic-log.md).

The numbers come from a 4-core Intel Xeon at 2.3 GHz, Linux 6.18, an ext4 file system mounted
with `nobarrier`, on main at 256d0b1, with the release profile the app ships (`opt-level = "s"`,
fat LTO). The machine was otherwise idle.

## Results

One export. Each time cell gives the range of the medians of 3 sessions of 7 runs. The heap counts
are the same in every run.

| Case | Records kept | Wall time | CPU time | Heap at most | Allocations |
| --- | --- | --- | --- | --- | --- |
| No folder | 0 | 0.45 to 0.49 ms | 0.21 to 0.23 ms | 421 KB | 144 |
| Empty folder | 0 | 0.38 to 0.41 ms | 0.19 to 0.20 ms | 421 KB | 148 |
| Typical, 5 files | 65 | 0.62 to 0.68 ms | 0.40 to 0.42 ms | 433 KB | 2,086 |
| Default limits full | 10,000 | 37.8 to 38.5 ms | 37.4 to 38.0 ms | 2.40 MB | 522,208 |
| One file of 20 MiB | 10,000 | 39.2 to 39.4 ms | 38.9 ms | 2.39 MB | 579,707 |
| 5,120 files of 4 KiB | 80 | 0.90 to 1.04 ms | 0.61 to 0.67 ms | 437 KB | 3,873 |

In the typical case, 15 of the 80 entries are left out, because their events are not in the
export's list. Some of those are failures the app logs and the list misses
([#392](https://github.com/Thanaen/Bientot/issues/392)). In the two full cases, every line is a record the export keeps, but it stops
writing records at 10,000 and counts the rest in the manifest. The archive then holds 1.2 MB of
entries in 7 to 12 KB, since the records repeat.

The wall time is within 0.5 ms of the CPU time in every case. The export reads the page cache, and
on this file system the flush of the archive (`sync_all`) does not wait for the device. So the
export waits for nothing here, and its time is its CPU time.

The deflate of the three entries alone takes 3.9 to 5.8 ms in the full cases, and 0.1 to 0.2 ms
in the others. It holds 353 to 363 KB of heap, the state of the encoder.

## Where it runs, and how often

The user starts an export from the tray menu, from the command palette, or from the window of a
failed start. The app first shows the save dialog. Once the user picks a file, the export runs on
the background executor (`save` in `crates/bientot-app/src/diagnostics.rs`), so the windows go on
while it runs. From the tray menu or the palette, the outcome then opens the flyout with a notice.
The flyout opens in about 70 ms, and in about 150 ms the first time
([flyout-opening.md](flyout-opening.md)). From the window of a failed start, the notice shows in
that window.

So the user waits for the export between the click in the save dialog and the notice, and for the
flyout as well when the export started from the tray. An export is rare: a user runs it to send a
report, not as part of a day's work.

The full cases need days of a steady failure. With the default limits, the logs fill up only when
something fails every few seconds or minutes ([diagnostic-log.md](diagnostic-log.md)). A healthy
app writes about five entries per launch, so the typical case is what most exports see.

## What limits it

The lines. In the two full cases, the export parses 24,000 to 27,000 lines, at about 1.5 µs and
21 allocations per line. The deflate takes 4 to 6 ms of the 38 to 39 ms, and the wait for the files
under 0.5 ms. Callgrind, for one export of the default limits full (573 million instructions,
inclusive shares, which overlap):

| Part | Share | What it does |
| --- | --- | --- |
| `JsonString::decode` | 27 % | Copies a string's bytes into a new `String`. `JsonValue::property` does this for every member name it passes, at each lookup, only to compare the copy with the name it looks for. `known` does it again for the level and the event. |
| `Parser::value` | 15 % | Builds the tree of the line: a `Vec` of members for each object. |
| `core::fmt::write` | 11 % | Writes each kept record with `format!` and `write!` (`LogRecord::to_json`). |
| `write_archive` | 10 % | The deflate of the three entries, at the highest level. |
| `malloc`, `free`, `realloc` | 14 % | The 21 allocations of each line, spread over the parts above. |

The counting allocator of the bench adds about 2 % of the instructions.

The heap: 421 KB with no log at all, of which about 353 KB is the deflate encoder and 64 KiB the
buffer of the file writer. In the full cases, about 2 MB more is the buffer of `logs.jsonl`. It
holds 1.2 MB of records, and a `Vec` that grows by doubling reaches 2 MiB of capacity (inferred
from the counts). The compressed archive is only 7 to 12 KB, so the archive itself held in memory
costs little. The export frees all of it before it returns.

## Why nothing changed

- **Typical case.** An export takes 0.4 to 0.7 ms, behind a dialog that the user takes seconds to
  answer. Even an export that took no time would save under 1 % of the 70 ms of the flyout that
  follows.
- **Full cases.** Comparing the names in place, without a copy (below), saved 18 to 19 % of the
  export. That is 7 ms, under 20 % of the export alone, and about 7 % of the 110 ms from the click
  to the notice in the flyout. The whole wait stays near the 100 ms that a user starts to notice,
  with or without the change, and it happens on a background thread, once in a while.
- **No order of magnitude is in reach.** Every line must still be parsed in full, because a line
  that breaks the JSON grammar counts as `malformedRecords` in the manifest, as in the .NET app.
  The deflate must keep its level, so that the archives stay the same. A parser that allocates
  nothing would still leave the deflate's 4 to 6 ms and the scan of 5 MiB. At best, a few
  times faster, on a case that needs days of failures first.
- **Memory.** The export holds 0.42 MB of heap in the typical case, and 2.4 MB at most in the full
  cases, for under 40 ms. Streaming `logs.jsonl` into the encoder would save most of the 2 MB.
  That is more than 20 % of what the export takes, but not of what the app holds. The app holds
  27 MiB before the flyout first opens, and the notice then opens the flyout, which brings it to
  about 170 MiB ([memory-at-rest.md](memory-at-rest.md)). From one run to the next, that number
  already varies by 2.5 MiB (167.9 to 170.4 MiB), more than the whole export holds. The change
  also has a cost. The manifest comes first in the archive, but its counts are known only once
  the logs are read. The local header of `logs.jsonl` gives its CRC and compressed size before
  its data, so the compressed bytes must still be held. And the size limits are checked before
  the archive is created.

## Tried and dropped

- **Compare JSON names in place.** A throwaway copy gave `JsonString` a comparison that matches
  the bytes directly when the string has no escape, and decodes it only otherwise. `property`
  and `known` used it instead of a decoded copy. The archives of the six cases were the same,
  byte for byte (`EXPORT_KEEP` and `cmp`). Three sessions, alternated with the code as it is:
  37.2 to 37.6 → 30.3 to 30.5 ms of CPU with the default limits full, and 38.6 to 39.3 →
  31.0 to 31.2 ms with one file of 20 MiB. That is 18 to 19 % less, under the 20 % threshold, so
  the copy was not kept.
- **The resident memory of the bench process.** A first version of the bench also read `VmHWM`
  after a write to `/proc/self/clear_refs`, and `VmRSS` after the export. It measured 0 KiB in
  most runs: the bench builds its folders first, and the export reused the memory that this left
  free. The counting allocator measures the export itself, so the bench keeps only that.

## Not measured

- **Windows.** The flush of the archive (`FlushFileBuffers`) and an antivirus that scans the new
  ZIP may cost more there. The CPU work is the same.
- **A flush that waits for the device.** This file system is mounted with `nobarrier`. On a real
  disk, the export waits once for its 7 to 12 KB to reach the device.
- **A cold cache.** After a restart, the export may read up to 5 MiB from the disk.
- **Lines with many properties.** `JsonValue::property` decodes every member name it passes, so a
  line costs more as it has more members. The app's callers write at most three properties per
  entry, and the bench uses two or three.

## Next lead

None for the export. The JSON names compared in place are the lever if the export ever runs on
the main thread, or on a path the user waits on more often.
