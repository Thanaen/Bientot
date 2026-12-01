# Bientôt

[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/Thanaen/Bientot/badge)](https://scorecard.dev/viewer/?uri=github.com/Thanaen/Bientot)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/16358/badge)](https://www.bestpractices.dev/projects/16358)

Bientôt is a small desktop app for Windows and Linux. It lives in the
notification area and answers one question:

> Am I still on track to finish today's work before the time I want to leave?

It is free, open source (MIT), local-first, and maintained by one person in
their free time. The app is available in French and in English.

Bientôt was called WorkTime until October 2026. Copies installed under the
old name update in place and keep their data.

## What it does

The tray icon changes color with your day:

- **green**: comfortably on track;
- **orange**: your projected departure is close to your latest departure time;
- **red**: your projected departure is later than your latest departure time;
- **blue**: today's target is reached, and overtime is accumulating.

Click it to open a compact view with the time worked today, the time left,
and your projected departure time. From there and from the main window you can:

- pause, resume or finish your day;
- declare time worked away from the computer, or correct a recorded period;
- see your week, with the credit carried from one day to the next;
- get a notification shortly before you reach your target or your latest
  departure time;
- set recurring appointments, such as a weekly meeting away from your desk;
- export your data to a `.bientot` file and import it on another PC.

Bientôt detects activity on its own. It checks when your keyboard or mouse
was last used, and after 3 minutes without input (adjustable from 30 seconds
to 30 minutes) it counts the time as idle. It never reads what you type,
application names or window titles.

## Download

Bientôt runs on Windows 11 x64. The Linux version is not released yet; see
[Linux](#linux) below and the [supported platforms](docs/platforms.md).

### Windows

- **Microsoft Store**: install
  [Bientôt from the Microsoft Store](https://apps.microsoft.com/detail/9N4FL1HRF4KL).
  Microsoft signs it and the Store keeps it up to date.
- **Installer**: download `Setup.exe` from
  [bientot.dev/download/windows](https://bientot.dev/download/windows). The
  app then updates itself. The installer is not signed yet, so Windows
  SmartScreen may ask you to confirm with **More info › Run anyway**
  ([why](docs/code-signing.md);
  [code signing policy](docs/code-signing.md#code-signing-policy)).

If you used the installer first, the Store build reads and writes the same
folder, so you can move to the Store build without losing your history
([details](docs/privacy.md#delete-your-data)). Then uninstall the installer
copy, so that only the Store build starts when you sign in
([why](docs/startup-registration.md#moving-to-the-store-build)).

The Microsoft Store build is the released version. The installer gets a new
build every night and may have rough edges. Please
[report what goes wrong](https://github.com/Thanaen/Bientot/issues/new/choose).

### Linux

Bientôt for Linux will ship on Flathub (`dev.bientot.Bientot`) and as an
AppImage that updates itself, for x86_64 and aarch64 (ARM). It needs an X11 or
Wayland session; the [supported platforms](docs/platforms.md) list the tested
desktops and where Linux differs from Windows, such as GNOME's missing tray.

Until the launch, each nightly
[release](https://github.com/Thanaen/Bientot/releases) carries preview
AppImages (`Bientot-x86_64.AppImage`, `Bientot-aarch64.AppImage`). They have
not been tested on every desktop yet.

## Privacy

Your working time never leaves your computer. Bientôt stores its data in
`%LOCALAPPDATA%\Bientot` on Windows and `~/.local/share/Bientot` on Linux,
and has no account and no cloud sync. It makes two kinds of network request:

- a daily update check, for the installer, Store and AppImage builds;
- one anonymous usage signal a day (app version, install channel, whether it
  is the first signal of the month and, on Linux, the desktop and session
  type), with no identifier. It is shown during setup and you can turn it off
  in Settings.

[docs/privacy.md](docs/privacy.md) lists every stored file and every request,
and explains how to delete your data.

## Default settings

| Setting | Default |
| --- | --- |
| Daily target | 7 hours |
| Usual lunch window | 12:00–14:00 |
| Latest departure | 18:30 |
| Orange warning margin | 15 minutes |
| Minimum work after applying carried credit | 6 hours |
| Idle threshold | 3 minutes |
| Start at sign-in | on, and offered during setup |

Everything is adjustable in Settings.

## Build from source

The app is written in Rust with the [GPUI](https://www.gpui.rs/) interface
toolkit, in the `crates/` workspace. The toolchain pinned in
`rust-toolchain.toml` installs on the first `cargo` command.

```bash
cargo test --workspace --all-features --locked
```

On Linux, the build needs a C compiler, a few libraries and a Vulkan driver;
[CONTRIBUTING.md](CONTRIBUTING.md#prerequisites) gives the packages for
Debian and Ubuntu. On either system, run the app with scripted activity and
temporary data:

```bash
cargo run -p bientot-app --bin bientot -- --demo --french --dark
```

`--english` and `--light` switch the language and theme. The small web
service behind `bientot.dev` lives in `services/bientot` (Bun).

See [CONTRIBUTING.md](CONTRIBUTING.md) for the full checks, localization, and
how to propose a change, and [docs/architecture.md](docs/architecture.md) for
the code layout.

## Contributing

Bug reports, ideas and pull requests are welcome, in English or in French.
Please open an issue before starting on something large. Report security
problems privately, as described in [SECURITY.md](SECURITY.md). Everyone
taking part follows the [code of conduct](CODE_OF_CONDUCT.md).

## License

Bientôt is released under the [MIT license](LICENSE). The app embeds the
[Lucide](https://lucide.dev) icons (ISC,
[notice](crates/bientot-app/assets/icons/LICENSE)) and the IBM Plex fonts
(SIL Open Font License, [notice](crates/bientot-app/assets/fonts/OFL.txt)).
The downloads also ship `THIRD-PARTY-NOTICES.txt`, which lists the Rust crates
compiled into the app with their licenses. `scripts/package-rust.ps1`
writes it with `cargo run --locked -p bientot-notices -- <file>`, which fails
on a license outside the allowed list.
