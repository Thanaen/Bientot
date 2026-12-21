# Startup on Linux

At sign-in, Bientôt starts in the background and puts its icon in the notification area. This
pass measured the time from the start of the process to the icon ready, with the flyout closed,
and found that a third of it was spent waiting for `journalctl`, mostly for nothing. Bientôt now
runs its two journal queries at once and collects each one as soon as it exits. The time to the
icon goes from 68 to 70 ms to 50 to 54 ms, about 25 % less.

## How to measure

```sh
scripts/linux-desktop-harness.sh x11 scripts/measure-startup.sh target/release/bientot
scripts/linux-desktop-harness.sh x11 scripts/measure-startup.sh before/bientot after/bientot
```

The script starts the executable with `--autostart`, as at sign-in, on a new throwaway data folder
each time, whose settings choose the built-in activity source, as after the onboarding. The app
writes the file `BIENTOT_READY_FILE` names once the shell can be clicked: after the history
recovery, the tray icon and the timers. The script times the run from the start of the process to
that file, 15 times, and prints the median and the range. With several executables it alternates
them run by run, so that they share the same conditions. Each look for the file takes about 10 ms here,
so each time can be up to 10 ms late, the same for every build.

The numbers below come from a release build without LTO, under Xvfb with openbox and the D-Bus
mocks of the desktop harness, on a 4-core VM. A time depends on the machine, so only numbers from
the same run compare with each other. The flyout opened at startup (`--open-flyout`, as
`scripts/measure-performance.sh` measures) takes about 200 ms in the same conditions, most of it
to start the GPU and draw the first frame. That belongs to the flyout's opening, a separate pass.

## Where the time went

Main at c65ac14, flyout closed: 68 to 70 ms to the icon ready, the median of 15 runs in each of the sessions below.

| Measure | Value |
| --- | --- |
| Dynamic linking (`LD_DEBUG=statistics`) | under 1 ms |
| CPU time of the main thread (`/proc/<pid>/schedstat`) | 22 to 33 ms |
| CPU time of all the other threads together | about 6 ms |
| With the page cache emptied first (`drop_caches`) | 121 to 141 ms, about 530 major faults |

So the main thread was waiting for half the time. A sampler read its state in `/proc` every
0.2 ms. Besides a few short waits on the database and D-Bus, it showed one wait of about 21 ms,
while a thread of the history recovery started `journalctl` twice and read its output.

At each start, the app reads the system journal to find when the computer started and slept
during the day (`recover_power_history`), and startup waits for that read, up to 3 seconds. The
read runs `journalctl --list-boots`, then a query for the sleep messages. Each run took about
3 ms here, but the code checked every 10 ms whether the process had ended, so each one cost at
least 10 ms, and the second started only after the first. On a real computer, whose journal holds
weeks of entries, each query takes longer, and both still waited one after the other.

## The change

`crates/bientot-linux/src/journal/journalctl.rs` now starts both queries before it waits for
either. It no longer checks every 10 ms: it waits on a pidfd of each process, which the kernel
wakes when the process exits, with the crate's `process::wait_for_exit`, the same wait the app
uses for the instance it replaces on a restart. Without a pidfd (Linux before 5.3) that wait
reads `/proc` every 50 ms. The deadline stays: past 3 seconds, a process still running is killed
and reaped, as before, and now on every path that drops it. The output, the errors and their
order are the same: an error of the boot list still comes first.

Two sessions of 15 runs each, before (c65ac14) and after alternated run by run:

| Session | Before | After |
| --- | --- | --- |
| 1 | 69.8 ms (58.4 to 209.5) | 53.7 ms (41.2 to 63.4) |
| 2 | 67.8 ms (59.6 to 73.8) | 50.5 ms (41.0 to 55.9) |

The main thread now waits on other threads for about 12 ms in all, instead of about 30.

## What guards it

The test `the_read_runs_both_queries_at_once` runs the read with a stand-in for `journalctl`
whose two queries each wait for the other to have started. The read ends only if both run at
once; with the queries one after the other, the first never ends and the read fails at the
deadline. The test fails this way when the queries run one after the other. Other tests cover the
output, the first line of an error, the kill at the deadline and a missing `journalctl`.

## The main thread's work (2026-12-14)

The second pass looked for what weighs in the main thread's own work. callgrind (valgrind 3.22)
crashes on this executable and `perf` cannot be installed here, so it traced the main thread's
system calls with `strace -T` on a release build with line tables, then timed the suspects on
their own. Under `strace` the icon is ready after about 340 ms instead of about 55, so only the
shares of the trace count, not its times.

| Phase, in order | Share of the trace | What it does |
| --- | --- | --- |
| Start to the database ready | about 40 % | lock file, a scan of the zoneinfo folders, X11 connection, creation of the database with 17 `fsync` |
| System fonts | about 50 % | the fontconfig files, then each font file opened and mapped (`fontdb`) |
| Database ready to the icon | about 10 % | X11 round trips, the tray, the log file |

The trace inflates phases made of many short calls, and the fonts are one: about 1,700 calls.
Timed on their own, without `strace`:

| Measure | Value |
| --- | --- |
| `cosmic_text::FontSystem::new()` alone, 149 faces, warm cache | 3.7 to 5.1 ms |
| Startup with all system fonts (228 fontconfig entries, 142 MB) | median 56.2 ms (43.5 to 72.2) |
| Startup with an empty font folder (`FONTCONFIG_FILE`) | median 45.6 ms (43.8 to 56.7) |
| `pwrite64` and `fsync` while creating the database, under `strace` | 5.1 ms and 6.7 ms |

The last two startup rows come from one session of 15 runs each, alternated. Their fastest runs
are the same, so the 10 ms between the medians is at most what the fonts cost; the font system
alone takes 4 to 5 ms.

None of these is a lever for ×10, or even for 20 %:

- The system fonts are loaded by gpui's Linux platform (`CosmicTextSystem::new`) before the app
  gets control. The app needs them for the characters its own IBM Plex fonts lack. Loading them
  later would mean patching gpui, for at most 5 to 10 ms.
- The database is created once, at the first start. The bench starts on a new data folder each
  time, so it pays this every run; a start at sign-in opens an existing database.
- The other phases are spread over many short steps, none above about 2.5 ms in the trace.

So startup stays as it is: about 45 to 55 ms to the icon, at most about 10 ms of it in the
system fonts that gpui loads.

## A long history (2026-12-21)

The benches above start on a new data folder. This pass checked whether a start costs more once
the database holds years of days. The bench builds the history the way the app does, then opens
it seven times as a start does: open the database, start the day (migrations, settings, the
activity source), and the first refresh, which calculates the day and the credit.

```sh
cargo test --release --locked -p bientot-app --lib measure_start_on_a_long_history -- --ignored --nocapture --test-threads=1
```

Medians of 7 starts, in three runs of the bench:

| History | Open the database | Start the day | First refresh | Total |
| --- | --- | --- | --- | --- |
| 1 week | 0.16 to 0.24 ms | 0.11 to 0.17 ms | 0.75 to 1.17 ms | 1.06 to 1.57 ms |
| 26 weeks | 0.17 to 0.30 ms | 0.11 to 0.13 ms | 0.86 to 0.99 ms | 1.18 to 1.41 ms |
| 104 weeks | 0.17 to 0.24 ms | 0.11 to 0.25 ms | 1.36 to 2.13 ms | 1.68 to 2.61 ms |

Two years of history add 0.6 to 1.5 ms, all in the first refresh: it compiles its SQL statements
for the first time and reads the weeks whose credit is still to expire (see
[long-history.md](long-history.md)). Opening the database and starting the day do not grow with
the history. Against 45 to 55 ms to the icon, that is 1 to 3 %, so nothing changed.

## Next lead

The time to the icon is spread over gpui's setup, the fonts, the database and X11, and no step
weighs more than about 10 ms. A further gain would come from gpui loading the system fonts in the
background, an upstream change. The flyout's first opening, about 200 ms, is the larger cost and
a separate pass. Windows reads its own event log through other code and was not measured.
