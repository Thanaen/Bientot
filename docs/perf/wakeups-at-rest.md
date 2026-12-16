# Wake-ups at rest on Linux

Bientôt spends most of its life closed in the notification area. Each time one of its threads
wakes up, the processor leaves its low-power state for a moment, which costs battery on a laptop
even when the work itself is tiny. Three passes counted those wake-ups with the flyout closed. The
first found a thread that woke up twice a second for nothing and removed it. The second made the
thread that reads the idle time wake up once per sample of the app instead of every second. The
third stopped each tick of the app's timers from going through a worker thread. A last section
counts the app with its flyout open.

## How to measure

```sh
scripts/linux-desktop-harness.sh x11 scripts/measure-wakeups.sh target/release/bientot
```

The script starts the executable with `--autostart`, as at sign-in, so the flyout stays closed,
on a throwaway data folder whose settings choose the built-in activity source, as after the
onboarding. After 10 seconds it reads, for each thread, the voluntary context switches and the CPU
time in `/proc`, waits 60 seconds and reads them again. A voluntary context switch is a wake-up:
the thread went to sleep and something woke it. It does this three times and prints the median
and the range, and the wake-ups of each thread on standard error. A thread that ends during the
window takes its last counts with it, so each run also says how many ended; none did in the runs
below. A run fails if the app has exited by the end of the window. `wayland` in place of `x11`
runs the same count under Sway.

The timers drive these counts, so they do not depend on the machine's speed. The numbers below
come from a release build without LTO, which changes how fast the code runs but not when it
wakes up, under Xvfb with openbox and the D-Bus mocks of the desktop harness. The CPU time is
under what `/proc` can resolve here (10 ms ticks): 0 to 20 ms per minute, before and after.

The first pass ran with empty settings, where no activity source is chosen yet and the app never
samples the idle time. The second pass chose the built-in source, as every user has after the
onboarding, which adds the app's sample to the counts. Its numbers start again from main.

## First pass: an idle thread of the `blocking` pool

Main at f7bb02f, empty settings, three runs of 60 seconds: 5.38 wake-ups per second (5.30 to
5.40).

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

`Cargo.lock` takes `blocking` back to 1.6.2, which every crate that uses it accepts. Dependabot
skips 1.7.0, and a later version has to pass the guard below.

| Build | Wake-ups per second (median of 3 × 60 s) | Range |
| --- | --- | --- |
| `blocking` 1.7.0, before | 5.38 | 5.30 to 5.40 |
| `blocking` 1.6.2, after | 3.30 | 3.30 to 3.37 |

That is 39 % fewer wake-ups at rest. Nothing else changes: the pool's thread still starts when a
task comes and stops 500 ms after the last one. Windows does not use this pool.

## Second pass: the idle time read once per sample

Main at 683f590, built-in source chosen, three runs of 60 seconds: 3.43 wake-ups per second (3.38
to 3.47). `bientot-idle` made 2.03 of them under X11 and 1.00 under Sway.

`IdleWatch` reads the idle time on a thread of its own, so that the app's read never waits on a
bus or a display server, and the app reads the watch once per activity sample, every 5 seconds.
The thread read every second all the same. Each read wakes it twice under X11 (the end of its
wait, then the server's reply) and once under Sway. Four reads out of five were never seen.

Reading every 5 seconds on a clock of its own would have made the app see input up to 5 seconds
late, and so notice a return from a break later. The thread now follows the app instead. Each
read of the app notes when it happened, and the thread reads a twentieth of a period, 250 ms,
before the app's next read. Each sample of the app now sees the input up to 250 ms before it,
where it saw up to a second before. The thread follows the app's last read, so it stays in step
when the app's timer runs late, and an extra read, on a resume, shifts it to that read's step
without a second read. Until the app first reads, it reads every second as before. Once the app
has read, it keeps that step even if the app stops reading, after a switch to another source.

| Build | X11, median of 3 × 60 s | Range | Sway, 1 × 30 s |
| --- | --- | --- | --- |
| Read every second, before | 3.43 | 3.38 to 3.47 | 2.33 |
| Read before each sample, after | 1.77 | 1.75 to 1.88 | 1.63 |

That is 48 % fewer wake-ups at rest under X11 and 30 % under Sway. `bientot-idle` went from 2.03
to 0.40 under X11 and from 1.00 to 0.20 under Sway. The schedule is a pure function with its own
test (`the_watch_reads_the_backend_once_per_sample_of_the_app_just_before_it`). The desktop tests
that type in the session and look for the activity in the ledger pass under X11 and Sway. Windows
reads `GetLastInputInfo` on the UI thread and has no such thread.

## Third pass: timers without a worker thread

Main at 91f9241, built-in source chosen, three runs of 60 seconds: 1.70 wake-ups per second (1.70
to 1.85). Nearly all of it followed the 5-second sample, which woke about eight threads each time:
`Timer` twice, one of the `Worker` threads twice, the main thread, and `bientot-idle` twice.

`BackgroundExecutor::timer` does not hand back the timer itself. It spawns a background task that
awaits it. So a tick runs like this. The worker that first polls the task registers the timer with
GPUI's `Timer` thread, which wakes to take it. At the deadline, `Timer` wakes again and wakes the
background task, which a worker runs to its end. Only then is the app's task woken on the main
thread. Every timer of the app waits on the main thread, so the two worker wake-ups bought
nothing.

`timer::after` awaits the scheduler's timer directly (`scheduler_executor().timer`), as the
background task did. The deadline and the order of events stay the same; the tick reaches the main
thread straight from `Timer`. Every timer of the app uses it: the sample, the 30-second refresh,
the midnight rollover, and the rarer checks for updates, revocations and the usage signal.

| Build | X11, median of 3 × 60 s | Range | Sway, 1 × 30 s |
| --- | --- | --- | --- |
| Timers through a worker, before | 1.70 | 1.70 to 1.85 | 1.47 |
| Timers awaited on the main thread, after | 1.23 | 1.20 to 1.30 | 1.04 |

That is 28 % fewer wake-ups at rest under X11 and 29 % under Sway. The four `Worker` threads went
from 0.12 each (0.49 together) to 0: nothing wakes them at rest any more. `Timer` (0.48), the main
thread (0.27), `bientot-idle` (0.40) and the tray (0.07) did not change. The Sway figures were
counted the next day, once sway was installed in the container, on the same two builds.
The app's tests pass unchanged, among them `plugins_start`, which moves GPUI's test clock past
the plugins' startup timer. Windows spawns its timers the same way, so it saves the same hop, but
it has not been measured.

## With the flyout open

Everything above counts the app closed in the notification area. `OPEN_FLYOUT=1` starts it with
its flyout open instead (`--open-flyout`), which needs a GPU driver; Mesa's lavapipe stands in
for one, as in CI:

```sh
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json OPEN_FLYOUT=1 \
  scripts/linux-desktop-harness.sh x11 scripts/measure-wakeups.sh target/release/bientot
```

Main at a40e8df, built-in source chosen, three runs of 60 seconds each:

| Session | Wake-ups per second, median | Range | CPU (ms per minute) | Main thread |
| --- | --- | --- | --- | --- |
| X11 (Xvfb, openbox) | 65.65 | 65.60 to 76.97 | 260 to 460 | 63.2 |
| Wayland (Sway) | 3.43 | 3.32 to 3.75 | 30 to 50 | 0.5 |

Under X11 the main thread wakes about 63 times per second while the flyout is shown, and the
renderer's threads (`llvmpipe-*`) only about once every two or three seconds each. So the app
does not draw 63 frames a second: something asks it whether it needs to. That is GPUI's X11
client. For each visible window it runs a timer at the screen's refresh rate
(`start_refresh_loop` in gpui-pre-linux 0.3.9, `x11/client.rs`), which calls the window's
refresh, and the window draws only when something changed. The loop starts when the window is
shown and stops when it is hidden, and nothing in the app can change its period. Under Wayland,
GPUI waits for the compositor's frame callbacks instead, which come only after a frame was asked
for, so the open flyout costs about two wake-ups per second more than the closed app.

The flyout closes when it loses the focus, so it is usually open for seconds. The settings and
week windows can stay open longer, and the same loop runs for them. Nothing changed in the code:
the cost lives in GPUI. The lead is upstream: drive the X11 refresh from the Present extension's
completion events, or stop the timer while a window has nothing to draw.

## What guards it

The `Rust on Linux` job runs the script once for 30 seconds on the release executable, in step
`Count the wake-ups at rest`, and fails above 1.5 wake-ups per second. On this machine, the
build from before the third pass fails it at 1.70 and the build after passes at 1.23; on CI, the
build before it counted 1.67. A timer that goes back through a worker would add about 0.5, and
the first pass's `blocking` thread alone would add 2.

## Next lead

What is left follows the app's own timers: GPUI's `Timer` thread (0.5), the main thread (0.27),
the idle thread (0.4) and the tray (0.07). Most of it is the 5-second sample, which still wakes
three threads, five times in all: `Timer` once to take the timer and once at its deadline. A
sample driven by the idle thread itself, which already wakes just before it, would save the
`Timer` thread's two, about a third of what is left. Going further means sampling less often when nothing changes,
which changes how fast the app notices a return. That belongs to the activity detection, with its
own tests, not to this sector.
