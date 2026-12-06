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

## Next lead

What is left is mostly the main thread's own work, 22 to 33 ms of CPU: opening the database,
computing the day and creating the tray icon. Finding what weighs in it needs a profiler with
symbols, which this container lacks. Windows reads its own event log through other code and was
not measured.
