# Wake-ups at rest on Linux

Bientôt spends most of its life closed in the notification area. Each time one of its threads
wakes up, the processor leaves its low-power state for a moment, which costs battery on a laptop
even when the work itself is tiny. This pass counted those wake-ups with the flyout closed, found
a thread that woke up twice a second for nothing, and removed it.

## How to measure

```sh
scripts/linux-desktop-harness.sh x11 scripts/measure-wakeups.sh target/release/bientot
```

The script starts the executable with `--autostart`, as at sign-in, so the flyout stays closed,
on a throwaway data folder. After 10 seconds it reads, for each thread, the voluntary context
switches and the CPU time in `/proc`, waits 60 seconds and reads them again. A voluntary context
switch is a wake-up: the thread went to sleep and something woke it. It does this three times and
prints the median and the range, and the wake-ups of each thread on standard error. A thread
that ends during the window takes its last counts with it, so each run also says how many
ended; none did in the runs below. A run fails if the app has exited by the end of the window.

The timers drive these counts, so they do not depend on the machine's speed. The numbers below
come from a release build without LTO, which changes how fast the code runs but not when it
wakes up, under Xvfb with openbox and the D-Bus mocks of the desktop harness. The CPU time is
under what `/proc` can resolve here (10 ms ticks): 0 to 20 ms per minute, before and after.

## What woke it up

Main at f7bb02f, three runs of 60 seconds: 5.38 wake-ups per second (5.30 to 5.40).

| Thread | Wake-ups per second | What it does |
| --- | --- | --- |
| `bientot-idle` | 2.03 | Reads the idle time from the display server every second (`IdleWatch`) |
| `blocking-1` | 2.00 | Nothing: an idle thread of the `blocking` crate's pool |
| `Timer` | 0.50 | GPUI's timers: the 5-second activity sample, the 30-second refresh |
| `Worker-0` to `Worker-3` | 0.50 | GPUI's background executor, running what those timers start |
| Main thread | 0.27 | The activity sample and the refresh themselves |
| `tray-publish` | 0.07 | The tray icon |

`blocking` 1.7.0 changed when an idle thread of its pool stops. Version 1.6.2 stops a thread
that found no task within 500 ms. Version 1.7.0 stops it only when the pool also holds more
threads than its limit, which is 500 by default. So a thread that ran a task once, here at
startup, then wakes up every 500 ms for as long as the app runs. GPUI's Linux platform
and zbus use that pool.

## The change

`Cargo.lock` takes `blocking` back to 1.6.2, which every crate that uses it accepts. Dependabot
skips 1.7.0, and a later version has to pass the guard below.

## Results

| Build | Wake-ups per second (median of 3 × 60 s) | Range |
| --- | --- | --- |
| `blocking` 1.7.0, before | 5.38 | 5.30 to 5.40 |
| `blocking` 1.6.2, after | 3.30 | 3.30 to 3.37 |

That is 39 % fewer wake-ups at rest, about 7 500 fewer an hour. Nothing else changes: the
pool's thread still starts when a task comes and stops 500 ms after the last one. Windows does
not use this pool.

## What guards it

The `Rust on Linux` job runs the script once for 30 seconds on the release executable, in step
`Count the wake-ups at rest`, and fails above 4 wake-ups per second. On this machine, the build
from before the change fails it at 5.33 and the build after passes at 3.47.

## Next lead

`bientot-idle` is now 61 % of what is left. It reads the idle time every second so that a read
from the app never waits on the display server, while the app only asks every 5 seconds. Reading
less often would make the app notice a return from a break later, so this needs the reading to
follow the app's own sample rather than a slower clock. That is a change to how activity is
detected, left for a later pass with its own tests.
