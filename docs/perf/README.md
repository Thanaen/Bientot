# Performance work

Each file here covers one area of Bientôt: how it was measured, the numbers before and after a
change, what limits it, and what was tried and dropped. Every measurement can be run again with
the command its file gives.

The rules for this work:

- One area at a time, measured before any code changes.
- Measure with a bench that is kept in the repository, run several times, on the same data.
- Change code only for a clear gain. A gain in the noise, or under 20 %, is written down here
  and the code stays as it is.
- No change in behaviour. The tests prove the same results on the same data, and a guard counts
  something stable (rows written, bytes written, queries, wake-ups) rather than timing it, so
  that CI noise cannot hide a regression or invent one.

| Area | File | Result |
| --- | --- | --- |
| Disk writes at rest (the 30-second refresh) | [writes-at-rest.md](writes-at-rest.md) | A day off with nothing to change: 37.6 KB written every 30 s → 0. A working day: 23–35 KB every 30 s → 3.5–4.3 KB (#343). The sampler's 1.9 KB of it stays: storing activity less often would lose more of it on a crash |
| Size of the Linux executable | [exe-size.md](exe-size.md) | 26.46 MB; the levers that cost nothing save 8 %, so nothing changed |
| Wake-ups at rest on Linux | [wakeups-at-rest.md](wakeups-at-rest.md) | Three passes, flyout closed: 5.38 → 3.30, then 3.43 → 1.77, then 1.70 → 1.23 wake-ups per second with the built-in source (timers no longer go through a worker thread). A fourth pass (#404): about one start in forty has `async-io` waking 0.4 times per second more, cause not found; the gate takes the median of three starts. Flyout open: about 66 per second under X11, from GPUI's 60 Hz refresh timer, and 3.4 under Sway, so nothing changed |
| Wake-ups and memory at rest on Windows | [wakeups-at-rest-windows.md](wakeups-at-rest-windows.md) | Flyout closed, 240 Hz screen: about 310 → 1.1 wake-ups per second and 60 → 9 MiB of private memory (124 → 15 MiB a minute after the flyout was used): GPUI holds its Direct3D devices only while a window needs them. An opening no hover announces takes about 100 ms more |
| Resident memory at rest on Linux | [memory-at-rest.md](memory-at-rest.md) | 27 MiB before the flyout first opens, 170 MiB after; GPUI keeps its GPU context, and the app alone can save 8 %, so nothing changed |
| Startup on Linux, to the tray icon ready | [startup.md](startup.md) | 68 to 70 → 50 to 54 ms with the flyout closed: the two journal queries run at once and are waited on without polling. Then (2026-12-14): the rest is spread over gpui setup, system fonts (4 to 5 ms), the database and X11, no lever for 20 %. Two years of history add 0.6 to 1.5 ms, in the first refresh |
| The 30-second refresh on a long history | [long-history.md](long-history.md) | Two years of history: 2.5 → 1.5 ms per refresh; the read of the weeks still to expire no longer sorts every week of the history. Then 1.5 → 1.0 ms (one week: 0.86 → 0.31 ms): the SQL statements stay compiled between refreshes |
| Frames of the week window | [week-frames.md](week-frames.md) | 2.5 to 3.2 ms of CPU per frame, about 80 % of it GPUI's layout and painting spread over every row, so nothing changed |
| Opening of the flyout on Linux | [flyout-opening.md](flyout-opening.md) | About 70 ms from the click to the panel, 150 ms the first time; about 80 % of a later opening is GPUI building the shaders and pipelines of each new window, so nothing changed |
| Plugins: loading and calls | [plugins.md](plugins.md) | Each sample plugin costs 5 to 9 ms of the plugins thread when it loads, then 0.27 to 0.41 ms per `day.refreshed` at most every 30 s, so nothing changed |
| Database size, export and import on a long history | [database-size.md](database-size.md) | Two years of work fill 1.43 MB, about 2.7 KB per day worked; the export takes under 7 ms, the read of an exported file about 1 ms and the import under 7 ms, so nothing changed |
| Reading the idle time on Linux, every 5 s with the built-in source | [activity-detection.md](activity-detection.md) | One reading costs 0.1 µs with ext-idle-notify, about 80 µs of CPU from the X server and 250 µs from Mutter's idle monitor over D-Bus, spaced 5 s apart: at most 0.4 s per hour. Each backend already keeps its connection, and a zbus without its executor thread saved under 20 %, so nothing changed |
| The bientot.dev site: loading and layout shifts | [site.md](site.md) | While the fonts arrive, the worst page moved by 0.138 (CLS, Chromium bench); with a scaled fallback font and 4 px less in the hero buttons, every page stays under 0.001; a cold function still costs 1.9 s to the rare first visit after the CDN drops its copy. The statistics page answers from the CDN in 0.14 to 0.20 s and weighs 6.6 KB, and the usage signal endpoint in about 0.2 s, so nothing changed |
| The diagnostic log, per entry | [diagnostic-log.md](diagnostic-log.md) | One entry lists the log folder 4 times and reads each kept file's metadata 4 times: 29 to 46 µs of CPU with one file, 53 to 94 µs with the default 5. A healthy app writes no entry at rest and about five per launch, so pruning only at rotation (6 to 12 µs) would save under 0.5 ms per launch, and nothing changed |
| The diagnostic export | [diagnostic-export.md](diagnostic-export.md) | One export takes 0.4 to 0.7 ms with an empty or a typical log folder, and 38 to 39 ms of CPU and 2.4 MB of heap with the largest logs the settings allow, on a background thread after the save dialog. Most of it is parsing the lines; comparing JSON names without a copy saved 18 %, so nothing changed |
| HTTPS requests outside Windows (update check, usage signal, revocation list) | [network-requests.md](network-requests.md) | The first request of each process: 29 to 32 → 3 to 5 ms. aws-lc measured CPU timing jitter for about 27 ms to seed its random generator; it now seeds from the system's, as ring did. Later requests cost about 2.5 ms each; keeping one agent would save 1.8 ms of them but hold 85 KB between requests a few times a day, so that stays as it is |
