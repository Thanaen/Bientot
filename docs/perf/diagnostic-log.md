# The diagnostic log

Each entry of the diagnostic log (`LocalDiagnosticLogger::write`, in
`crates/bientot-core/src/diagnostics/logger.rs`) creates the log folder if needed, prunes the
folder, reads the size of the active file, appends one line, and prunes again. Each prune lists the
folder twice and reads the metadata of every log file each time. So one entry lists the folder 4
times and reads the metadata of each kept file 4 times. This pass measured what that costs and how
many entries the app writes. One entry costs about 30 µs of CPU with one log file, about 55 µs with
the default limit of 5 files, and grows by about 7 µs per kept file. A healthy app at rest writes no
entry at all, and about five at each launch. A prune only at rotation would cut an entry to 6 to
12 µs, but it would save under 0.5 ms per launch and nothing per hour at rest. That gain is in the
noise, so the code is unchanged, and this file keeps the bench and the numbers.

## How to measure

The bench (`measure_log_writes` in `crates/bientot-core/tests/diagnostic_logger.rs`):

```sh
cargo test --release --locked -p bientot-core --test diagnostic_logger measure_log_writes -- --ignored --nocapture
```

For each count in `LOG_FILES` (default `1,5,10,100`), the bench fills a new folder with that many
recent log files, one minute apart, and gives the logger a limit of exactly that many files. It
then writes `LOG_ENTRIES` entries (default 2,000), 5 seconds apart on its test clock, `LOG_RUNS`
times (default 5). Each entry is an `activity_sampling.failed` line of about 200 bytes, so no
entry rotates the file and no file is deleted. The bench checks after each run that the folder
still holds the same number of files. It prints, per entry, the wall time and the CPU time of the
writing thread, from `/proc/thread-self/schedstat`, as the median and the range of the runs.

The system calls come from `strace -f -c` on the bench binary. With `LOG_UNTIMED=1` the bench only
writes. A run with `LOG_ENTRIES=0` and a run with `LOG_ENTRIES=1000` differ only by the entries,
so the difference divided by 1,000 is the cost of one entry:

```sh
cargo test --release --locked -p bientot-core --test diagnostic_logger --no-run
bench=$(ls -t target/release/deps/diagnostic_logger-* | grep -v '\.d$' | head -1)
for n in 0 1000; do
  LOG_UNTIMED=1 LOG_RUNS=1 LOG_FILES=5 LOG_ENTRIES=$n \
    strace -f -c -o "strace-$n.txt" "$bench" measure_log_writes --ignored --exact
done
```

The app itself ran at rest in the desktop harness, with the flyout closed and the built-in source
chosen, on a throwaway data folder. The command below counts the entries of its log and its system
calls over two windows of 120 seconds: one 20 seconds after the start, and one 4 minutes and
20 seconds after the start. A debug build is enough here, because it counts entries and calls
and does not time them. A debug build also sends no usage signal and fetches no revocation list.

```sh
cargo build --locked -p bientot-app
HARNESS_PYTHON=/usr/bin/python3.12 scripts/linux-desktop-harness.sh x11 sh -c '
  data=$(mktemp -d); echo "{\"activitySource\":\"built-in\"}" > "$data/settings.json"
  target/debug/bientot --autostart --data-dir "$data" >/dev/null 2>&1 & pid=$!
  sleep 20; strace -f -c -p $pid -o "$data/healthy" & t=$!; sleep 120; kill -INT $t
  sleep 120; strace -f -c -p $pid -o "$data/failing" & t=$!; sleep 120; kill -INT $t; sleep 1
  sed "s/.*\"Event\":\"\([^\"]*\)\".*/\1/" "$data"/logs/*.jsonl | uniq -c
  grep -E "total|getdents64|statx" "$data/healthy" "$data/failing"; kill $pid; rm -rf "$data"'
```

The numbers come from a 4-core Intel Xeon at 2.8 GHz, Linux 6.18, an ext4 file system, on main at
333db45.

## Results

One entry, CPU time of the writing thread. Each cell gives the range of the medians of 3 to 6
sessions, and each session is 5 runs of 2,000 entries. The 1,000 and 5,120 files were measured
in one session of 3 runs of 20 entries:

| Kept log files | CPU per entry | Folder listings | Metadata reads | System calls |
| --- | --- | --- | --- | --- |
| 1 | 29 to 46 µs | 4 | 6 | 30 |
| 5 (the default limit) | 53 to 94 µs | 4 | 22 | 46 |
| 10 | 83 to 151 µs | 4 | 42 | 66 |
| 100 | 704 to 861 µs | 4 | 402 | 426 |
| 1,000 | 7.4 ms | | | |
| 5,120 | 79 ms | | | |

The wall time is within a few percent of the CPU time in every row. The writes go to the page
cache, and nothing waits for the disk. Some sessions ran while the harness also ran the app, so
the upper ends of the ranges are noise from the machine. The low ends agree from one session to
the next.

The system calls of one entry, with `n` kept files:

- 4 folder listings: `openat`, `fstat`, 2 `getdents64` and `close` each.
- `4 × n + 2` metadata reads (`statx`): each of the 4 listings reads every file, the size check
  reads the active file once, and `create_dir_all` checks the folder once.
- The append itself: `mkdir` (which fails with `EEXIST`), `openat`, `write` and `close`.

That is `26 + 4 × n` system calls. 5,120 files is the count when every file is full at the
smallest size the settings allow: the total stays under 20 MiB, and a full file holds at least
4,096 bytes. Short launches leave smaller files, so the folder can hold more than 5,120 of them. With the default limit of 5 files of 1 MiB,
the folder never holds more than 5. Each launch starts a new file, so a user who starts the app
every day keeps 5 files after 5 days.

## In the app

The app ran eight times in the harness, from 1 to 16 minutes. Each start wrote 5 entries:
`tray.backend`, `tray.host`, `startup.tray_ready`, `idle.backend` and `lifecycle.watch_failed`. The
last one comes from the harness, whose logind mock has no session for the app. Then the app wrote
nothing until the user became idle, about 3.5 minutes after the start (the idle threshold is
180 seconds by default). Over a 120-second window in that time, `strace` counted 1,172 and 1,178
system calls in the whole process in two runs, and none on the log folder.

The callers of the log agree. Every `log` and `log_failure` call in `crates/bientot-app` reports a
failure, a launch, or a rare event. Launch events are the tray, the idle backend, the lifecycle
backend and the data migration. Rare events are a second launch (`instance.redirected`), a click on
a notification (`notification.activated`), a change of the tray host, a plugin warning, and the
usage signal, at most once a day. A failed send of the usage signal is tried again an hour later
and logs `usage_ping.failed`, so a release build with no network writes about one entry per hour:
at 53 to 94 µs, under 0.1 ms per hour. No caller logs on the 5-second sample, the 30-second refresh, the
flyout, the lock or the sleep while they succeed. So a healthy hour at rest writes no entry, and a
busy hour writes a few: one per click on a notification and one per second launch.

Only a failure that repeats writes entries steadily. A failing sample writes one entry every
5 seconds. A failing refresh writes 1 to 3 entries every 30 seconds: one for each of the reconcile,
the recalculation and the read of the latest adjustment that fails. Together that is at most
about 1,080 entries per hour.

The harness hit such a failure in every run that lasted past 3.5 minutes. Once the user was idle,
every refresh logged `periodic_refresh.failed`. The error (`WeeklyError`, through
`DailySummaryError::NotStorable` in `crates/bientot-store/src/history.rs`) said that the daily
summary is not valid once truncated to 100 ns ticks, because its breakdown is malformed. The
failures went on after the pointer moved, and for as long as the app ran. This is a correctness
defect, reported apart from this pass (#388). It was not checked outside the harness, so it is not known
whether a real session hits it. Here it is the worst case seen: 120 entries per hour. Over
120 seconds of it, `strace` counted 1,314 and 1,309 system calls in the whole process in two runs.
Of them, 32 `getdents64` and 25 `statx` went to the log, which is 0.2 to 0.3 % of the process's
time in system calls.

## In proportion

[activity-detection.md](activity-detection.md) puts the whole app at rest at 6 to 12 ms of CPU per
minute, so 360 to 720 ms per hour. With 1 to 5 log files, from a fresh data folder to the default
limit:

| Case | Entries | Log CPU | Share of the app at rest |
| --- | --- | --- | --- |
| At rest, healthy | 0 per hour | 0 | 0 |
| One launch | 5 | 0.15 to 0.5 ms | under 1 % of the 50 to 54 ms start ([startup.md](startup.md)) |
| The failing refresh above | 120 per hour | 3.5 to 11 ms per hour | 0.5 to 3 % |
| Sample and refresh both failing | about 1,080 per hour | 30 to 100 ms per hour | 4 to 28 %, estimated |

The last row was not seen in the app. It assumes that every sample and every refresh fails.

## What limits it

The prunes. With one file, the 4 listings and their metadata reads are 24 of the 30 system calls of
an entry (the size check and `create_dir_all` make 2 more), and the copy that does not prune (below) costs 6 to 12 µs instead of 29 to 46 µs. Each
kept file adds 4 `statx` calls and about 7 µs per entry. At 5,120 files, each file costs about twice
as much. `time` on the bench puts about 45 % of the CPU in the kernel and 55 % in the process, at 5
files and at 100 files alike. `perf` does not run in this container, so the process's share was not
profiled. From the code, it builds a path and a lowercase copy of each name at each listing, and the
sort in `prune` converts two modification times at each comparison (a guess). Nothing waits for the
disk, since nothing calls `fsync`.

## Why nothing changed

- A healthy app writes no entry at rest and about five per launch. A prune only at rotation would
  save 0.1 to 0.4 ms per launch, under 1 % of the start, and less than the 4 ms between the
  fastest and the slowest start in [startup.md](startup.md).
- During the failing refresh that the harness found, it would save about 2 to 10 ms of CPU per
  hour. That is at most 3 % of the app at rest, inside the spread of that number. The fix for that
  hour is the fix of the failure, not a cheaper log.
- Only the estimated case of a sample and a refresh that both fail would save more: about 0.1 s
  per hour with the default limit, and 0.75 to 0.9 s with 100 kept files. That case was not seen,
  the app is already broken in it, and no user would notice the difference.
- The change has a cost. Today every entry prunes, so the folder converges to the same files
  whatever happened to it. A file added or deleted by another program, a file that crosses the
  14 days while the app runs, and a folder that is deleted are all handled at the next entry. A
  logger that prunes less often must track each of these cases itself.

## Tried and dropped

- **Prune only when the file rotates.** A throwaway copy of `append` created the folder and pruned
  it only when it opened a new file: at the first entry, when the file reached its size limit, or
  when the active file crossed the 14 days. Three sessions of the bench, alternated with the code
  as it is, gave 6 to 12 µs per entry for 1 to 100 kept files, against 29 to 861 µs today. It also
  changes which files are kept. An older file that crosses the 14 days while the active file is
  younger stays until the next rotation, which can be the next launch. To keep the same files,
  the logger would also have to remember when the oldest kept file expires, and list the folder
  again after another program changed it. That is a lot of state to save under 0.5 ms per launch,
  so the copy was not kept.
- **Keep the listing in memory between entries.** This has the same gain and the same risk. A file
  that another program adds or deletes is not seen until the next listing.
- **One listing per prune instead of two.** The second listing exists only to read the folder after
  the deletions for the 14 days. Filtering the first list would halve the listings and the
  metadata reads, but it would save less than the change above, and that change is not worth it
  either. Measured, it saves about 11 µs per entry. The 20 % rule applies to what the app pays per
  hour, not per entry: a healthy app writes no entry at rest, so the gain stays under 0.1 ms per
  launch.

## Not measured

- Windows. Its file system and antivirus filters may make each file operation cost more. The entry
  counts are the same, since the callers are shared.
- A release build of the app in the harness. The entry counts and system calls do not depend on
  the build.
- A real desktop session for a full day. The harness ran for at most 16 minutes.

## Next lead

None for the log. The failure of the refresh after the user becomes idle, found above, is a defect
to fix for its own sake ([#388](https://github.com/Thanaen/Bientot/issues/388)). While it lasts, it is also the only source of steady entries seen in the
app.
