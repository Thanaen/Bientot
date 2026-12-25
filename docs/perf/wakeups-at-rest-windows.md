# Wake-ups at rest on Windows

Bientôt spends the day closed in the notification area. On Windows it woke up about 310 times per
second there, on a 240 Hz screen, against 1.23 on Linux ([wakeups-at-rest.md](wakeups-at-rest.md)).
It now wakes up about once per second.

## How to measure

```powershell
pwsh -Command "& scripts/measure-wakeups.ps1 -ExecutablePath before/bientot.exe, after/bientot.exe -Runs 3"
```

The script starts each executable as at sign-in, flyout closed, on a throwaway data folder whose
settings choose the built-in source. After 10 seconds it compares, over 30 seconds, the context
switches of each thread, the CPU cycles and the memory of the process. It alternates the
executables and stops only what it started.

The numbers below come from release builds (main at f9d7f79, default features) on Windows 11, a
Ryzen 7 9800X3D and a GeForce RTX 3080 driving a 240 Hz screen.

## Where the wake-ups came from

GPUI creates its Direct3D devices as the app starts. It then runs a thread, `VSyncProvider`, which
waits for each refresh of the screen (`DwmFlush`) and asks every window to draw. It runs for as
long as GPUI holds the devices, even with no window: 240 wake-ups per second here, and by its code
as many as the refresh rate elsewhere (60 Hz was not measured). A second, unnamed thread woke 66
times per second and is gone too once the devices are released.

## The change

GPUI can start without the devices and take or release them while no window is open
(`Application::with_windowing`, `App::request_windowing`). `crates/bientot-app/src/graphics.rs`
starts without them, takes them as a window opens, and releases them 10 seconds after the last one
closes. Only Windows does so: the other backends leave `HOLDS_GRAPHICS_WITHOUT_WINDOWS` off.

Creating the devices takes about 80 to 100 ms, which would delay the flyout. The pointer reaches the
icon before it clicks, so a hover takes them ahead of the click. A pointer that rests on the icon
for more than 10 seconds before the click loses that head start.

## Results

At rest, before any window opened: the wake-ups over three alternated runs of 30 s, the other
measures over three alternated runs of 10 s.

| Measure | Before | After |
| --- | --- | --- |
| Wake-ups per second, median (range) | 307.5 (283.6 to 308.8) | 1.09 (0.96 to 1.22) |
| CPU, millions of cycles per second | 15.8 to 18.5 | 0.10 to 0.12 |
| Private memory | 59 to 60 MiB | 9 MiB |
| Working set | 55 to 56 MiB | 30 MiB |
| Threads, handles | 25, 432 | 9 to 10, 263 |
| Start to the tray ready | 303, 310 and 1,914 ms | 183, 206 and 1,150 ms |

One start of each build took over a second. Nothing here explains it, so the gain at startup,
about 100 ms, is only an indication.

At rest again, after the flyout closed for the last time. The memory goes back to Windows over the
minute that follows:

| Measure | Before | After |
| --- | --- | --- |
| Context switches per second | 326 to 342 | 0.7 to 0.9 |
| Private memory | 124 to 125 MiB | 37 to 41 MiB after 12 s, 15 MiB after 60 s |

Opening the flyout, from a second launch to the flyout drawn, six openings 12 s apart:

| Case | Before | After |
| --- | --- | --- |
| The pointer reached the icon 300 ms before | 32 to 44 ms | 33 to 62 ms |
| No hover: a second launch, a notification | 34 to 161 ms | 109 to 144 ms |

So an opening that no hover announces after a rest is about 80 to 100 ms slower. That is the price
of the change.

## What guards it

The tests of `graphics.rs` record what the app asks of GPUI: nothing before a window, the devices
released once after the last window, kept for a window opened soon after, and released after a
hover without a click. They need the `screenshots` feature, so CI runs them on Linux. No CI job
counts the wake-ups on Windows yet.

## Not measured

- Battery drain itself, a laptop, a 60 Hz screen, and a slower or integrated graphics card, where
  creating the devices may take longer than a hover lasts.
- Reading the System event log at startup takes 62 to 83 ms here for a full 20 MB log (from
  PowerShell, 563 matching records of 33,859), and startup waits for it. A filter on the time saves
  nothing, since Windows scans the whole log anyway.

## Next lead

Read the System event log while the rest of the startup runs, instead of waiting for it.
