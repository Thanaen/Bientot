# Quickstart: validating macOS support

Two parts: what a developer runs on any Mac, and the manual pass on a real
Mac that CI cannot replace. A virtual machine does not count for the
manual pass: it has no lid, no notch, no Touch ID and no real sleep.

## Build and run from source

```sh
# Apple silicon Mac, macOS 15 or later, Xcode Command Line Tools installed
xcode-select --install          # once; GPUI needs the SDK and the Metal compiler
rustup target add aarch64-apple-darwin

cargo test --workspace --locked
cargo run -p bientot-app --bin bientot -- --data-dir /tmp/bientot-try --open-flyout

# what CI runs
scripts/check-platform-cfg.sh
scripts/measure-exe-size.sh target/release/bientot
scripts/measure-performance.sh target/release/bientot

# a development bundle, for notifications and Login Items (T040)
scripts/macos-dev-bundle.sh            # writes target/macos/Bientôt.app, ad-hoc signed
open target/macos/Bientôt.app --args --data-dir /tmp/bientot-try
```

`cargo run` starts a bare executable, not a bundle. It draws the flyout
and counts time, but macOS refuses notifications and Login Items to it
(`research.md`, R2 and R10). Use the development bundle for those. Task
T012 found that GPUI opens a window and draws on the GitHub runner (A-20),
so the macOS screenshots of T029 can come from the runner.

Checking a release file:

```sh
codesign --verify --deep --strict --verbose=2 /Applications/Bientôt.app
spctl --assess --type execute --verbose /Applications/Bientôt.app
xcrun stapler validate /Applications/Bientôt.app
lipo -archs /Applications/Bientôt.app/Contents/MacOS/bientot   # arm64
gh attestation verify Bientot-macOS.dmg --repo <owner>/<repo>
```

The file names are those of `contracts/packaging.md`; T050 fixes them.

## Manual pass on a real Mac

Run before the launch and before any release that touches
`bientot-macos`, `platform/macos.rs`, `platform/tray_icon.rs` or
`platform/unix_instance.rs` (SC-004). Run it on the reference Mac, the
owner's MacBook on macOS 27 (Q9, T080). No real Mac runs macOS 15: the
`macos-15` runner of `Rust on macOS` is the only check of the minimum
version, and the record says so. Use a fresh user account, or quit Bientôt
and move `~/Library/Application Support/Bientot` aside. Record the date,
the Mac model, the macOS version, the build and the result of each step in
`research.md`, « Validation results ».

**Install and first start**

1. In a user account that never ran Bientôt (there is no second Mac,
   Q9), download the disk image with Safari and open it. Observe: the disk
   image shows the app and an Applications link; no warning appears.
2. Drag Bientôt to Applications and open it from the Applications folder.
   Observe: one dialog, the standard « downloaded from the Internet »
   confirmation, which names the developer; no « damaged » or « cannot be
   checked » dialog. Time from the click on the download to the remaining
   time on screen: under 2 minutes (SC-003).
3. Go through onboarding. Observe: no text names Windows or Linux; the
   reminders step asks for the notification permission once; the language
   step names the Mac's language as macOS writes it.
4. After onboarding, observe: one item in the menu bar with the remaining
   time; no icon in the Dock; Bientôt absent from Command-Tab.

**Menu bar item and flyout**

5. Click the item. Observe: the flyout opens in under a second, directly
   under the item, its top edge against the menu bar, on the display that
   was clicked.
6. Press Esc. Observe: it closes. Open it again and click the desktop:
   it closes. Open it again and click another app's window: it closes and
   that app comes forward. Open it again and click the item: it closes.
7. Control-click the item, then right-click it. Observe: both show the
   menu with the entries of the Windows reference screenshot;
   « Ouvrir Bientôt » opens the flyout; « Quitter » quits and the item
   disappears.
8. Open the flyout and press Tab repeatedly. Observe: every control is
   reached in order and shows its focus ring; Space or Return activates
   it.
9. Connect a second display with a different scale (a Retina built-in and
   a standard external), with « Displays have separate Spaces » on. Click
   the item on each menu bar. Observe: the flyout opens under the clicked
   item on that display, sharp, not clipped. Turn « Displays have separate
   Spaces » off, log out and in: the flyout opens on the display with the
   menu bar.
10. Create a second Space, switch to it, click the item. Observe: the
    flyout opens on this Space; macOS does not switch Space.
11. Put Safari in full screen, move the pointer to the top edge, click the
    item. Observe: the flyout opens over Safari; Safari stays in full
    screen; closing the flyout leaves Safari as it was.
12. Turn on Stage Manager, open two apps, click the item. Observe: the
    flyout opens over the current stage and no new stage appears on the
    left.
13. Switch the appearance between light and dark in System Settings ›
    Appearance, then pick a light wallpaper and a dark one. Observe: the
    icon stays legible on each menu bar; the flyout follows the
    appearance without a restart.
14. On a notched MacBook, open apps with many menu bar items until
    Bientôt's item is hidden behind the notch. Open Bientôt again from
    Applications. Observe: the flyout opens at the top right of the main
    display. On macOS 26 and later, turn Bientôt off in System Settings ›
    Menu Bar and repeat: same result; the day keeps counting.
15. Command-drag the item to a new place, quit Bientôt and open it again.
    Observe: the item comes back at the same place.

**Activity**

16. Open Settings › Diagnostic. Observe: the idle backend is `cg-hid` and
    the lifecycle backend `nsworkspace`.
17. Set the idle threshold to its minimum. Work for 3 minutes, leave the
    keyboard, the trackpad and the mouse for threshold plus 1 minute,
    come back. Observe: the day shows the idle span with its start and
    end within 10 seconds of the real ones.
18. Play a video in full screen for threshold plus 1 minute without
    touching anything. Observe: the span is idle, as on Windows; the
    player keeping the display awake changes nothing.
19. Leave Bientôt running with no window open for one hour on battery.
    Observe in the diagnostic export: no gap between activity samples
    larger than the tolerance of SC-005 (App Nap, A-10).

**Lock, sleep and session**

20. Lock with Apple menu › Lock Screen for 2 minutes, unlock with Touch ID
    or the password. Observe: the lock shows in the day with the right
    bounds. Repeat with Control-Command-Q.
21. Set « Require password » to « Immediately », start the screen saver
    from a hot corner for 2 minutes, unlock. Observe: a lock span. Let the
    display sleep for 2 minutes with the same setting: a lock span. With
    « Require password » set to a later delay, wake the display before it:
    no lock span, and idle time counts as idle.
22. Apple menu › Sleep for 2 minutes, wake. Observe: a sleep span with the
    right bounds. Close the lid for 2 minutes, open it: a sleep span.
23. With an external display, power and a keyboard connected, close the
    lid and keep working on the external display. Observe: no sleep, no
    lock; time counts from input.
24. Turn on fast user switching, switch to another user for 2 minutes,
    come back. Observe: the gap is a lock span. Bientôt of the other user,
    if it runs, counts in its own data folder.
25. Settings › « Ouverture à la connexion »: turn the switch on. Log out and
    log in. Observe: Bientôt starts with no window and the item shows;
    System Settings › General › Login Items lists Bientôt; the day goes on
    with no duplicate and no hole other than the logged-out time.
26. Turn Bientôt off in System Settings › General › Login Items, then open
    Bientôt's settings. Observe: the startup state says it was turned off
    in the system; the button opens Login Items.

**History**

27. Quit Bientôt, sleep the Mac for 2 minutes, wake it, start Bientôt.
    Observe: the sleep is recorded with its real bounds (`pmset` power
    log, A-11).
28. On a new data folder at mid-day, start Bientôt. Observe: « Avant
    Bientôt » offers the time since the session opened with the macOS text
    of `contracts/copy.md`; accepting it counts the span as provisional,
    refusing it counts nothing.

**Everyday integration**

29. Trigger a reminder (demo mode, or set the rule a minute ahead).
    Observe: a macOS notification with the Windows text and Bientôt's
    icon. Click it: the flyout opens. Quit Bientôt, click an older
    reminder in Notification Center: Bientôt starts and opens the flyout.
30. Turn on a Focus mode (Do Not Disturb) and trigger a reminder.
    Observe: no banner; Bientôt reports no error.
31. On a fresh account, refuse the notification permission at onboarding.
    Observe: the flyout says reminders are off and why; its button opens
    Bientôt's page in System Settings › Notifications.
32. While Bientôt runs, open it again from the Finder, then run
    `open -n /Applications/Bientôt.app`, then copy the app to Downloads
    and open the copy. Observe each time: the running instance opens its
    flyout; `pgrep -x bientot | wc -l` prints 1.
33. Turn on System Settings › Accessibility › Display › Reduce motion.
    Observe: the flyout's transitions stop. Turn on Increase contrast and
    Reduce transparency: the panel's review notes nothing unreadable.
34. Start VoiceOver (Command-F5). Observe: the remaining time, the buttons
    and the week are read with the names Narrator reads on Windows.
35. Use the keyboard shortcuts of the flyout and of text fields (select
    all, copy, paste, open settings). Observe: they use Command where
    Windows uses Ctrl; the shortcut labels show ⌘.

**Data**

36. Export a `.bientot` file. Import on the Mac one made on Windows and one
    made on Linux. Observe: every past day shows the same figures as on
    the source computer. Import the Mac export on Windows: same figures
    (SC-010).
37. Install a plugin from a file and by dropping it on the settings page.
    Observe: it runs. Quit, start with `--no-plugins` (`open -a Bientôt
    --args --no-plugins`): it does not.
38. Export diagnostics. Observe: the archive names the macOS version, the
    architecture, the install kind and each backend; it holds no computer
    name, user name or serial number.

**Update**

39. Install the previous pre-release in `~/Applications`, point it at a
    newer one, accept the update. Observe: the bundle is replaced, the new
    version starts within a minute, the item keeps its place, Login Items
    still lists Bientôt, reminders show without a new permission prompt.
40. Repeat from `/Applications` as an administrator: macOS asks for the
    administrator password once. Repeat as a standard user: an
    administrator prompt or the « cannot update » message; never a broken
    bundle (SC-011).
41. Open the disk image and run Bientôt from it without copying it.
    Observe: Settings › Updates says it cannot update from there; turning
    on start at sign-in offers to move the app to Applications.

## Windows and Linux pass (after M1, M2, M4 and M7, and before the launch)

The existing checks of both platforms, unchanged (T081): on Windows,
`scripts/verify-package-*.ps1`, `verify-startup-visibility.ps1`,
`test-rust-toast-activation.ps1`, then by hand the tray icon on a light
and a dark taskbar, the flyout on two monitors at different scales, a
toast click with Bientôt closed, lock and sleep in the day, the Store or
installer update prompt; on Linux, the manual pass of
`specs/005-linux-support/quickstart.md` on one Tier 1 desktop. Keyboard
shortcuts still use Ctrl on both (T028).
