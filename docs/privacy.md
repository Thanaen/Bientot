# Privacy

Bientôt is local-first. It has no account and no cloud sync. Its only
telemetry is one anonymous usage signal a day. It is on by default, shown
during setup, and you can turn it off. It stays off while the
[`DO_NOT_TRACK`](#do_not_track) environment variable is set. This page lists what Bientôt stores,
what it sends, and how to remove it.

## What stays on the machine

Spec SC-005: no activity or accounting data leaves the machine. Bientôt never
uploads its accounting records. Its only remote requests are the daily update
check and the anonymous daily usage signal described below.

The built-in activity source reads one value from Windows: the time of your
last keyboard or mouse input (`GetLastInputInfo`). It never reads what you
type, which keys you press, application names or window titles. It stores only
the start and settled end of each active or idle period. On Linux it reads
the same value from the session instead: the idle time that the XScreenSaver
extension (X11), GNOME's idle monitor or the Wayland idle protocol gives, and
whether logind sees the session locked or the computer asleep.

At each start, Bientôt also reads two Windows event logs on the machine, for
the current day only: when the computer started, slept and woke (the System
log), and, on the first start only, when your session was opened, locked,
unlocked and closed (`Microsoft-Windows-Winlogon/Operational`, only your own
events). It keeps the time and kind of each of these events in `worktime.db`
and nothing else from the logs. The time your session was open before the
first start counts as work only provisionally, until you confirm or exclude
it.

On Linux, Bientôt reads the list of boots and the sleep and wake entries of the
system journal (`journalctl`), when your account may read it, and otherwise the
boot time the kernel gives (`/proc/stat`). On the first start it also asks
logind when your session opened. Linux keeps no record of past locks, so
nothing else is read. As on Windows, only the time and kind of each event are
kept, and the time before the first start counts only provisionally.

Bientôt stores everything in `%LOCALAPPDATA%\Bientot` on Windows, and in
`Bientot` under `$XDG_DATA_HOME` on Linux (`~/.local/share/Bientot` when it
is not set; `~/.var/app/dev.bientot.Bientot/data/Bientot` for the Flatpak). Windows builds released
before the rename to Bientôt used `%LOCALAPPDATA%\WorkTime`, and the first
start of a newer build renames that folder to `Bientot`. A run started with
`--data-dir <folder>` uses that folder instead, and a `--demo` run uses a
temporary `BientotDemo` folder.

| File | Content |
| --- | --- |
| `settings.json` | Schedule, recurring appointments, notification rules, language, the built-in idle threshold, the time of the last update check, whether the anonymous usage signal is on. It also keeps the ActivityWatch address and timings of the first version of the app, which the current version no longer uses. |
| `settings.json.invalid-<id>.json` | A copy of a settings file Bientôt could not read. It is kept so nothing is lost when defaults are restored. |
| `app-state.json` | The date of the last usage signal the server recorded, and which appointment notices you closed in the flyout today (internal ids of the correction and the appointment, with the date). On Linux, whether you closed the notice of window mode, when Bientôt last started, and when the computer started and Bientôt then started, for the starts after a sleep no system log could place (the latest 16). Nothing else. |
| `worktime.db` | SQLite database: which activity source was selected from which time, the active and idle periods, session, lock and power events with their times, pause and finish commands, manual corrections with their optional reason, long-lock decisions, daily summaries, weekly credit, and which notifications were already shown. |
| `secrets\*.secret` | Secrets encrypted with DPAPI for your Windows account. Only the ActivityWatch API key of the first version of the app was ever stored there; the current version writes none. |
| `import.worktime` | An import chosen in **Settings › Data** or on the first step of the onboarding, waiting for the next start to apply it. |
| `backups\` | The data an import replaced (**Settings › Data**), saved as a `.bientot` file (`.worktime` before the rename) so that its **Restore…** button can undo the import. |
| `logs\worktime-*.jsonl` | Diagnostic events, at most 5 files of 1 MiB, each deleted after 14 days. |

The diagnostic log also redacts at write time. Properties named like an API
key, token, password, secret, window title, application name, message or
payload are replaced with `[REDACTED]`. Bearer tokens and `key=value` secrets
inside strings are replaced too.

Accounting history does not expire automatically.

On Linux, Bientôt also writes these files outside its data folder:

| File | Written when | Removed when |
| --- | --- | --- |
| `$XDG_CONFIG_HOME/autostart/dev.bientot.Bientot.desktop` (`~/.config` when it is not set) | **Automatic startup** is on, for the AppImage. The Flatpak asks the desktop instead. | You turn the switch off. |
| `dev.bientot.Bientot.desktop` in `$XDG_DATA_HOME/applications`, and its icon `dev.bientot.Bientot.png` in `$XDG_DATA_HOME/icons/hicolor/256x256/apps` | The first start of the AppImage, or when you turn on **App menu**. | You turn **App menu** off. A later start does not write them again. |
| `<key>.sock` and `<key>.lock` in `$XDG_RUNTIME_DIR/bientot`, or in the `run` folder of the data folder when that variable is not set | Bientôt runs, so that a second launch opens the first one. | The socket at exit. The system clears `$XDG_RUNTIME_DIR` when you sign out. |

A `.bientot` file exported from **Settings › Data**, or a `.worktime` file
exported before the rename, holds a copy of the database and of
`settings.json`. It stays where you save it; Bientôt never sends it
anywhere.

## Plugins

A plugin runs inside Bientôt with no access to the network, to your files or
to the database. It sees only what you granted when you installed it, which
the consent dialog lists: the current day as Bientôt shows it (the time
counted, the targets, the departure times, the day's segments and the week's
credit, never the database itself) and its own card. Every plugin can also
read the time and write log lines, which stay on the machine.

| File | Content |
| --- | --- |
| `plugins\<id>\` | The files of each installed plugin, as its package held them. |
| `plugins\state.json` | For each plugin: its version, the signing key or package hash it is bound to, the hash of each of its files, what you granted, whether it is on, the times of its last failures, whether its card shows, the day you hid it, and its place among the cards. |
| `plugins\starting` | A counter of the starts that crashed, for the safe mode. |
| `plugins\revocations.json` | The last revocation list Bientôt accepted, as the server sent it. |
| `logs\plugins\<id>.jsonl` | What each plugin wrote to its log, and why Bientôt stopped it, at most 1 MiB per file, each deleted after 14 days. The diagnostic export never reads these files. |

A `.bientot` file exported with plugins installed also names them, with their
id and version only: no plugin file, grant or log goes into it.

## Network requests

Bientôt makes three kinds of request.

1. **Update check.** At most once a day, and only while **Check for updates**
   is on in the General settings.
   - The build installed by `Setup.exe` sends one `GET` request to
     `https://worktime.thanaen.dev/updates/releases.win.json`, with no query
     string, no cookie and no identifier, and downloads a newer package from
     the same address. Both answer with a redirect to the same file in
     the GitHub Releases of `Thanaen/Bientot`, which GitHub serves from
     `github.com` and a `*.githubusercontent.com` address. Those receive the
     same request.
   - The Microsoft Store build asks the Store through the Windows
     `StoreContext` API.
   - The portable ZIP never checks.

   Turning the toggle off saves `"checkForUpdates": false` under `"updates"`
   in `settings.json`.
2. **Anonymous usage signal.** At most once a day, release builds send one
   `POST` request to `https://worktime.thanaen.dev/v1/ping` with this body and
   nothing else:

   ```json
   {"version":"1.0.0","channel":"store","first_this_month":true}
   ```

   `version` is the Bientôt version. `channel` says how you installed
   Bientôt: `store` (Microsoft Store), `direct` (the Windows installer), `zip`
   (the portable ZIP), `flatpak` (Flathub) or `appimage` (the AppImage).
   `first_this_month` is `true` for the first signal of a calendar month.

   Linux builds add two fields to this body, and nothing else:

   ```json
   {"version":"1.0.0","channel":"flatpak","first_this_month":true,"desktop":"gnome","session":"wayland"}
   ```

   `desktop` is `gnome`, `kde`, `cinnamon`, `xfce` or `other`. Bientôt reads it
   from the `XDG_CURRENT_DESKTOP` environment variable and sends `other` for
   any desktop outside this list, or when the variable is unset; it never sends
   the desktop's name. `session` is `wayland` or `x11`, the display protocol
   Bientôt uses. These two fields show which desktops Bientôt runs on, so that
   it is tested first where its users are. Windows builds never send them.

   The request carries no identifier, no cookie, no date and no time-tracking
   data. The server stores nothing and logs nothing (`services/bientot`). It
   passes these fields on to
   [PostHog](https://posthog.com/privacy), hosted in the European Union
   (Frankfurt), as one event dated at midnight UTC of the day, with a random id
   used only once, no IP address and no person profile. PostHog keeps each
   signal as an anonymous event, and never sees the address of your PC: the
   request to PostHog comes from the server. Bientôt keeps only
   the date of the last signal the server recorded, in `app-state.json`. After
   a failure, Bientôt tries again at most once an hour. Debug builds, demo
   launches and launches with `--data-dir` never send it. Turn off **Send an
   anonymous usage signal** in the General settings to stop it at once,
   without a restart. The toggle saves `"usagePing": false` in
   `settings.json`. Bientôt never sends it while the
   [`DO_NOT_TRACK`](#do_not_track) environment variable is set.

   These counts are public, at `https://bientot.dev/statistiques`, as a
   page and as CSV and JSON files under CC0. The page shows only finished days
   and finished months, no figure under 10 (small groups are merged until they
   reach 10), and the figures per version and channel rounded to the nearest 5,
   so that no figure points at a few installations. The Linux installations
   are also shown by desktop and by session, under the same rules, once a
   month has 10 of them.
3. **Plugin revocation list.** Only in builds that include plugins, and only
   while a plugin is installed or when you install one. Bientôt sends one `GET`
   request to `https://bientot.dev/plugins/revocations.json`, with no query
   string, no cookie and no identifier, with the update check (at most once a
   day, while **Check for updates** is on, in the Store build and the build
   installed by `Setup.exe`) and each time you install a plugin or turn one on,
   on every build, the portable ZIP included. The answer is the signed list of
   the plugins and signing keys Bientôt turns off; Bientôt keeps the last good
   one in `plugins\revocations.json`. The server stores nothing and logs nothing
   about the request. Debug builds and demo launches never send it.

## `DO_NOT_TRACK`

Bientôt follows the [`DO_NOT_TRACK`](https://consoledonottrack.com/)
convention, an environment variable that asks every program to send no
telemetry. While it is set to `1`, or to any value other than an empty one,
`0`, `false`, `no` or `off` (in any case), Bientôt sends no usage signal,
whatever **Send an anonymous usage signal** says:

- The General settings show the switch off and greyed, and say why. The
  saved setting does not change: once the variable is gone, the signal follows
  it again.
- The setup shows the switch the same way and saves the signal off, so that it
  stays off until you turn it on.

Bientôt reads the variable when it starts. After setting or removing it, quit
Bientôt from the tray menu and start it again; on Windows, a variable set with
`setx DO_NOT_TRACK 1` or in the system's environment variables reaches the
programs started after it, and on Linux one set in
`~/.config/environment.d/` or your shell profile reaches the programs of your
next session.

The update check and the plugin revocation list are not telemetry: they send
no identifier and nothing about you, so `DO_NOT_TRACK` leaves them on. Turn
off **Check for updates** to stop them.

## The website

The app never loads the website. The pages of `https://bientot.dev`
measure their audience and loading speed with PostHog, hosted in the European
Union, through `https://e.bientot.dev`, an address PostHog runs for
the site. The script sets no cookie and stores nothing in the browser
(cookieless mode). PostHog counts a visit with a hash of the IP address and
the browser that changes every day, and keeps no IP address. For each page
view, it keeps the time, the page address, the referring site, the operating
system, the browser, the device type, the screen size, the language and the
time zone, and the loading-speed measurements of the page (Core Web Vitals). It records no
clicks, no keystrokes and no session replay. PostHog's
[privacy page](https://posthog.com/privacy) gives the details. A content
blocker that stops `e.bientot.dev` stops it.

## Diagnostic export

**Export diagnostics…** in the tray menu saves a ZIP where you choose.
Bientôt never sends it anywhere. The ZIP holds three files:

- `manifest.json`: the export limits, what was available, and counts of the
  log lines that were left out and why.
- `snapshot.json`: numeric settings (targets, lunch window, departure time,
  margins, notification rules, log limits, start with Windows, update check),
  the version numbers of Bientôt and Windows, the processor architecture, and
  today's totals, indicator colour and source health. On Linux it also names
  the distribution and its version (`ID` and `VERSION_ID` of os-release),
  the desktop, X11 or Wayland, how Bientôt was installed (Flatpak, AppImage
  or a development build), and which mechanism shows the tray icon, the
  notifications and the start at sign-in.
- `logs.jsonl`: up to 10,000 log records from the newest 5 log files of the
  last 14 days. Each record keeps only its time (rounded to the minute), its
  level, an event name from a fixed list, a failure category such as `Io`, the
  status of an unavailable power history, and for a failed Store update check
  its numeric error code (HRESULT).

The export leaves out file paths, host names, user names, error messages,
application names, window titles and any log event outside the fixed list.
The tests in `crates/bientot-core/tests/diagnostics_export.rs` plant such
values in the logs and settings and check that none of them reaches the
archive; those in `crates/bientot-app/src/diagnostics/tests.rs` do the same
with the Linux environment and os-release.

Cancelling the save dialog writes nothing. An existing file is replaced only
after the new archive is complete.

## Delete your data

1. If **Start with Windows** (**Automatic startup** on Linux) is on, turn
   it off in the Bientôt settings. Otherwise Bientôt starts again at the
   next sign-in. On Linux, also turn off **App menu** if it is on.
2. Quit Bientôt from the tray menu.
3. Delete the `%LOCALAPPDATA%\Bientot` folder, which holds the installed
   plugins and their logs too, and `%LOCALAPPDATA%\WorkTime` if it is still
   there, or the folder you passed with `--data-dir` if you start Bientôt
   that way. On Linux, delete the `Bientot` folder described above.
4. Delete any `.bientot` or `.worktime` file you exported.

The next start from the same data folder shows onboarding again and creates a
new, empty database.

The Store build uses the same `%LOCALAPPDATA%\Bientot` folder when it already
exists, for example after the portable build or the Setup.exe build: it reads
and writes it in place, and uninstalling the Store app leaves it there. On a PC
where no other build created that folder, Windows keeps the Store build's
folder in
`%LOCALAPPDATA%\Packages\Thanaen.Bientt_j4qejy376e90w\LocalCache\Local\Bientot`
instead, and uninstalling the app deletes it. Export your data first if you
want to keep it.
