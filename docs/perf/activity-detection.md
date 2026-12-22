# Reading the idle time on Linux

With the built-in activity source, Bientôt asks every 5 seconds how long the keyboard and the
pointer have been idle. On Linux its `bientot-idle` thread asks the backend the session selected:
the X server (`MIT-SCREEN-SAVER`), Mutter's idle monitor on the session bus, or, on most Wayland
compositors other than Mutter, the notifications of `ext-idle-notify-v1`. This pass measured what
one reading costs on each backend that the desktop harness can run. Every backend already keeps
its connection open between readings. A reading costs at most about a quarter of a millisecond of
CPU, so at most 0.4 s per hour, and nothing that keeps the readings the same saves 20 % of it. The
code is unchanged, and this file keeps the bench and the numbers.

## How to measure

```sh
scripts/linux-desktop-harness.sh x11 \
  cargo test --release --locked -p bientot-linux --lib measure_idle_readings -- --ignored --nocapture
```

The bench (`measure_idle_readings` in `crates/bientot-linux/src/idle/native/tests.rs`) opens each
backend on its own, as the probe does when it selects it, and reads it as the `bientot-idle`
thread does (`IdleProbe::read`). Under `x11` it reads the X server and Mutter's idle monitor;
under `wayland`, ext-idle-notify on Sway and Mutter's idle monitor. The monitor is the harness's
mock, a Python process on the session bus. Each run reads 2000 times in a row, 5 runs. For each
reading the bench prints:

- the wall time;
- the CPU time of the whole process (user and system), from `CLOCK_PROCESS_CPUTIME_ID`, and the
  system part of it from `/proc/self/stat`;
- the wake-ups: the voluntary context switches of all the process's threads, from `/proc`.

`IDLE_GAP_MS=5000 IDLE_READS=12 IDLE_RUNS=3` spaces the readings 5 seconds apart, as in the app.
The bench then takes out what the same sleeps cost without readings. `IDLE_READS_ONLY=<backend>`
(`x11`, `mutter`, `ext-idle`) only opens that backend and reads it `IDLE_READS` times. It counts
the system calls under `strace -f -c`: a run with 0 readings, one with 10 000, and the difference
divided by 10 000. The allocations were counted the same way once, with a small `malloc` counter
loaded through `LD_PRELOAD` that is not kept. Valgrind stops the test binary with an invalid read
before it reads anything.

The app itself, at rest with the flyout closed and the built-in source chosen, gives each
thread's CPU time in nanoseconds in `/proc/<pid>/task/<tid>/schedstat`:

```sh
scripts/linux-desktop-harness.sh x11 sh -c '
  data=$(mktemp -d); echo "{\"activitySource\":\"built-in\"}" > "$data/settings.json"
  target/release/bientot --autostart --data-dir "$data" & pid=$!; sleep 10
  cpu() { for t in /proc/$pid/task/*; do echo "$(cat $t/comm) $(cut -d" " -f1 $t/schedstat)"; done; }
  cpu > "$data/a"; sleep 60; cpu > "$data/b"; kill $pid
  paste "$data/a" "$data/b" | awk '\''{ printf "%-16s %7.3f ms\n", $1, ($4 - $2) / 1e6 }'\''
  rm -rf "$data"'
```

For Mutter's idle monitor, the same command ran on a second Xvfb started with
`-extension MIT-SCREEN-SAVER`, so the app fell back to the monitor, as it does under GNOME on
Wayland. The wake-ups came from `voluntary_ctxt_switches` in each thread's `status`, as in
[wakeups-at-rest.md](wakeups-at-rest.md).

The numbers come from a 4-core Intel Xeon at 2.3 GHz, a release build without LTO
(`CARGO_PROFILE_RELEASE_LTO=false` for the app), Xvfb with openbox or headless Sway, on main at
d4141ce.

## Results

One reading, in a row (5 runs of 2000 readings). Under `x11`, three sessions, as the range of the
session medians; ext-idle-notify, one session under Sway:

| Backend | Wall | CPU | System part | Wake-ups | System calls | Allocations |
| --- | --- | --- | --- | --- | --- | --- |
| X server (`MIT-SCREEN-SAVER`) | 30 to 37 µs | 13.6 to 16.8 µs | 83 to 92 % | 1 | 7 | 2 |
| Mutter's idle monitor | 147 to 169 µs | 51.5 to 61.4 µs | 49 to 61 % | 3 | 14 | 30 |
| ext-idle-notify | 0.1 µs | 0.1 µs | | 0 | 0 | 0 |

One reading 5 seconds after the last, as in the app (one session under `x11`, 3 runs of 12
readings, median and range):

| Backend | Wall | CPU | Wake-ups |
| --- | --- | --- | --- |
| X server | 268 µs (260 to 276) | 83 µs (67 to 91) | 1 |
| Mutter's idle monitor | 859 µs (846 to 983) | 252 µs (205 to 291) | 3 |

A reading 5 seconds after the last costs 4 to 6 times as much as one in a row. The caches are
cold and the processor comes out of its idle state. That follows the 5-second rhythm of the
readings, not their code.

The system calls of one reading:

- X server: one `sendmsg` for the `QueryInfo` request, two `recvmsg` (the second finds nothing
  more), three `ppoll` and one `futex`. That is one round trip to the X server.
- Mutter's idle monitor: one `sendmsg` for the `GetIdletime` call, three `recvmsg`, three
  `epoll_ctl`, one `epoll_pwait`, one `timerfd_settime`, one `read` and four `futex`. That is one
  D-Bus round trip, through the bus daemon to the compositor and back.
- ext-idle-notify: none. The compositor sends `idled` and `resumed` when they happen, on a thread
  of their own, and a reading only locks the last one and reads the monotonic clock in the vDSO.

No reading opens a connection: each backend connects once, when the probe selects it.

The app at rest, three runs of 60 seconds, so 12 readings each, CPU in milliseconds per minute:

| Backend | Whole app | Threads of the reading | Wake-ups per minute, app | Of them, the reading's threads |
| --- | --- | --- | --- | --- |
| X server (Xvfb) | 7.7 to 8.3 ms | `bientot-idle` 2.0 to 2.3 ms | 72 to 73 | 24 |
| Mutter's idle monitor (mock) | 9.7 to 11.8 ms | `bientot-idle` 2.9 to 3.7 ms, zbus's executor 1.3 to 1.8 ms, `async-io` 0.5 to 0.9 ms; 4.8 to 6.1 ms in all | 97 to 98 | 48 to 49 |
| ext-idle-notify (Sway) | 6.1 to 7.8 ms | `bientot-idle` 0.6 to 1.0 ms | 61 to 62 | 12 |

Under Sway the reading is nearly free, so `bientot-idle`'s 0.6 to 1.0 ms per minute is the cost
of waking the thread once per sample. Under X11 the thread wakes twice per reading: at the end of
its wait, and when the server's reply comes. With Mutter's monitor, zbus's executor thread and
`async-io`'s reactor thread also wake once per reading, to receive the reply and pass it on.

## In proportion

At one reading every 5 seconds, 720 per hour:

| Backend | The reading's threads, per hour | The whole app at rest, per hour |
| --- | --- | --- |
| X server | 120 to 140 ms | 460 to 500 ms |
| Mutter's idle monitor | 290 to 370 ms | 580 to 710 ms |
| ext-idle-notify | 40 to 60 ms (the wake-up alone) | 360 to 470 ms |

[wakeups-at-rest.md](wakeups-at-rest.md) put the app at rest at 0 to 20 ms of CPU per minute,
which is all that `/proc`'s 10 ms ticks can tell. `schedstat` gives 6 to 12 ms per minute,
depending on the backend. The reading is a quarter of that under X11 and half of it with Mutter's
monitor, but the whole app at rest uses under 0.02 % of one core. The bus daemon, the compositor
and the X server also work for each reading. They are not counted here, and the Python mock would
not tell what GNOME Shell costs anyway.

## What limits it

- **X server**: the round trip itself. The kernel's part of it (`sendmsg`, `recvmsg`, `ppoll`) is
  83 to 92 % of the CPU time in the app's process; the X server's own work is not counted.
- **Mutter's idle monitor**: the D-Bus call in zbus. It builds and parses a message (30
  allocations), and the reply goes through two more threads of the process before it reaches
  `bientot-idle`, which is three wake-ups per reading. Muffin's monitor and
  `org.freedesktop.ScreenSaver` read the same way (`crate::dbus::call` on a kept connection).
- **ext-idle-notify**: nothing per reading.

## Why nothing changed

- The CPU time is at most 0.4 s per hour, on the backend that costs the most. No user can notice
  it, on a battery or anywhere else.
- The only number of some weight is the wake-ups with Mutter's monitor: 24 more per minute than
  under X11. The one change tried that keeps the readings the same did not cut 20 % of them (see
  below). What would cut them changes what the app reads (see « Next lead »).

## Leads dropped

- **zbus without its executor thread.** The monitor's connection was built with
  `internal_executor(false)`, and each reading ran the executor itself while it waited for the
  reply. In the bench, the wake-ups per reading went from 3.0 to 2.4 (2.0 to 3.0 across runs), and
  the CPU time from 54 to 51 µs, inside the noise. `async-io`'s thread still woke up. That is about
  7 % of the app's wake-ups at rest under GNOME, estimated and not measured in the app, so the
  change was reverted.
- **The XSync `IDLETIME` counter on X11.** Its alarms would tell the app about input instead of
  being asked. The X11 reading costs about 0.1 ms every 5 seconds, and the change would replace a
  backend and its tests to save under 0.1 s per hour.
- **The three `ppoll` of an X11 request.** They belong to x11rb and cost a few microseconds.
- **Reading less often.** The thread already reads once per sample of the app, just before it
  ([wakeups-at-rest.md](wakeups-at-rest.md), second pass). Reading less often would make the app
  notice a return from a break later.

## Not measured

- A real GNOME Shell: only the Python mock answered the monitor's calls.
- Muffin (Cinnamon) and `org.freedesktop.ScreenSaver`: same code as Mutter's monitor, not run.
  The harness has no service for them outside its own tests, which serve them in the test process.
- Real compositors other than headless Sway (KWin, Hyprland, COSMIC), and a real Xorg server
  instead of Xvfb. On every compositor that offers ext-idle-notify, a reading still only locks the
  last event.
- Windows, which reads `GetLastInputInfo` on the UI thread and has no such thread.

## Next lead

Mutter's idle monitor can also send events: `AddIdleWatch` and `AddUserActiveWatch` fire
`WatchFired` when the user has been idle for a given time and when the user comes back. Used as
ext-idle-notify is, the app would no longer call the monitor every 5 seconds. Under the harness,
the app with the monitor wakes 97 to 98 times per minute, and 61 to 62 under Sway, where
ext-idle-notify already works this way. The bus daemon and GNOME Shell would also stop waking for
each reading. But while input goes on, the app would know the idle time only to within the
watch's timeout, as with ext-idle-notify (`Notification::idle_at`), where today it gets the
exact milliseconds. That needs a decision, a mock that sends the signals, and a check on a real
GNOME.
