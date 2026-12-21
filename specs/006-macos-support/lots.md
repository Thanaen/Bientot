# Lots: macOS support

One row per GitHub issue, all under epic #345 « macOS support ». The lots
are those of the epic, M0 to M8. The title is the title of the lot's main
pull request; a lot with several pull requests lists the others in
brackets and in `tasks.md`. Sizes: **S** up to two days, **M** up to a
week, **L** one to two weeks, **XL** more, for one developer, reviews and
validation on a real Mac included. They are estimates made before any
macOS backend exists.

Every lot leaves Windows and Linux shippable: its pull requests pass
`Rust`, `Rust on Windows` and `Rust on Linux`, and `Rust on macOS` from M1
on.

| Lot | PR title | Goal | Tasks | Depends on | Verification | Size | Needs owner decision |
| --- | --- | --- | --- | --- | --- | --- | --- |
| M0 | `docs(repo): spec macOS support (specs/006-macos-support)` (+ `docs(repo): ratify macOS in the constitution and D-027`) | The spec is reviewed; the project's rules name three platforms; the accounting decision for macOS is recorded | T001 to T005 | none | `speckit-analyze` checks clean; constitution at 1.4.0; D-027 in `docs/product-decisions.md`; `docs/platforms.md` has a macOS section | S | Q1 to Q13: answered on 2026-12-21 |
| M1 | `ci(repo): build and test Bientôt on macOS in every pull request` | Every pull request compiles, lints and tests three platforms; a macOS executable is measured and started | T010 to T018 | M0 (gate change) | `Rust on macOS` green on `macos-15`; size reported against 20 MB; gate refuses a seeded macOS condition; Windows and Linux screenshots identical to `main`; T016 on a real Mac | M | Add `Rust on macOS` to required checks (T018) |
| M2 | `build(app): show the menu bar icon, its menu and the flyout on macOS` (+ `build(app): spike the menu bar item and the flyout on macOS`) | The menu bar item, its menu and the flyout behave like the Windows tray; assumptions A-1 to A-5 and A-22 become facts first | T020 to T029 | M1 | « Spike results (M2) » in `research.md`; placement tests; steps 4 to 15 of `quickstart.md`; panel approval of the icon and texts; screenshots | L | Only if the spike fails with no fallback (A-1 to A-3) |
| M3 | `build(app): detect activity, lock and sleep on macOS` (+ `build(app): recover power and session history on macOS`) | A day on a Mac is counted by the rules of Windows; past sleep and the time before the first start by D-027 | T030 to T038 | M2, M0 (D-027) | Golden ledger identical to the Windows decoder (SC-001); fixture tests from real `pmset` logs; steps 16 to 24, 27 and 28; one full day within 2 minutes (SC-005) | L | Answered by Q7 and Q8 |
| M4 | `build(app): show reminders, start at sign-in and keep one instance on macOS` | Reminders, Login Items and one instance, with truthful states; data crosses platforms | T040 to T046 | M2 | Startup state mapping tests; two-process test on macOS and Linux; cross-platform fixtures (SC-010); steps 25, 26 and 29 to 37 in a development bundle; panel approval | M | No |
| M5 | `build(app): package Bientôt as a macOS app bundle` (+ `ci(repo): sign and notarize the macOS app in the release workflow`) | A release job produces a signed, notarized and stapled disk image | T050 to T057 | M4, T052 | `plutil -lint`, `codesign --verify`, `spctl --assess`, `stapler validate` and `lipo` gates green on a draft release; steps 1 and 2 in a user account that never ran Bientôt (SC-003) | L | **Yes**: certificates and secrets (T052); Q5, Q10 and Q11 are answered |
| M6 | `build(app): update the macOS app from the app` | An installed copy updates itself like `Setup.exe`, or says why it cannot | T060 to T063 | M5 | Install-kind tests; steps 39 to 41 with two real pre-releases (SC-011) | M | No |
| M7 | `ci(repo): release Windows, Linux and macOS together` (+ `feat(site): offer Bientôt for macOS`, `docs(repo): describe the usage signal on macOS`) | One release carries three platforms; the site can serve the Mac file; the usage signal counts Mac installs | T070 to T077 | M6 | A draft release holds every file of `contracts/packaging.md` with attestations; script tests; service and app tests of `contracts/usage-signal.md`; Windows and Linux bodies byte-identical; route tests | M | Answered by Q6 |
| M8 | `feat(app): ship Bientôt for macOS` (+ `docs(repo): document Bientôt on three platforms`) | Everything validated on a real Mac; documents for three platforms; the launch | T080 to T086 | all | All 41 steps of `quickstart.md` on the owner's Mac, macOS 27 (Q9), with macOS 15 covered by `Rust on macOS` only; Windows and Linux passes; A-1 to A-22 closed; SC-001 to SC-012 met | L | **Yes**: launch date and announcement (T086) |

Order of work, by risk: M0; M1; the M2 spike before anything visible, then
the rest of M2; M3 and M4 side by side; M5; M6; M7; M8. The spike and
T031 (which lock notifications fire) are the two places where an
assumption can change the plan; they come first in their lots.

## Open questions for the owner

Each question has a recommended answer, and the plan is written for it.
« Blocks » says what cannot start without the answer. The owner answered
all thirteen, the last on 2026-12-21; the answers are in the
« Clarifications » section of `spec.md`, and no lot waits on them any
more. Every answer is the recommended one. For Q9, the owner's MacBook
runs macOS 27, not the minimum: checks by hand run on macOS 27, and only
the `macos-15` CI runner covers macOS 15.

**Q1. Which macOS version is the minimum?**
Options: (a) macOS 13 Ventura, the first with `SMAppService`; (b) macOS 14
Sonoma; (c) **macOS 15 Sequoia**; (d) macOS 26 Tahoe.
Consequence: (a) and (b) reach Macs Apple no longer patches and that no
GitHub runner can test; (d) leaves out Macs still on 15.
Recommended: **(c)**. It is the oldest version Apple still patches, the
oldest runner image, and every Apple silicon Mac runs it (`research.md`,
R15). Blocks: M1 (`LSMinimumSystemVersion`), M7 (download page).

**Q2. Does Bientôt support Intel Macs?**
Options: (a) **Apple silicon only**; (b) one universal bundle for both;
(c) a separate Intel build as a lower tier.
Consequence: (a) refuses Intel Macs at open time; (b) doubles build time
and needs an Intel Mac to validate; (c) adds a second set of release files
to test.
Recommended: **(a)**. macOS 27 runs on Apple silicon only, Rust demoted
the Intel target to Tier 2, and GitHub retires its Intel runners in 2027
(`research.md`, R15). Blocks: M1, M5, M7.

**Q3. Is Bientôt published on the Mac App Store?**
Options: (a) **no, direct download only**; (b) later, in addition to the
direct download; (c) instead of the direct download.
Consequence: (b) and (c) need the App Sandbox, which Velopack updates do
not support and which may stop the power log reader and the lock
notifications (`research.md`, R16).
Recommended: **(a)**, revisited if users ask for it. Blocks: M5
(entitlements).

**Q4. Is the bundle identifier `dev.bientot.Bientot`?**
Options: (a) **`dev.bientot.Bientot`**, as the Linux app id; (b) another
reverse-domain name.
Consequence: it cannot change after the launch without losing the
notification permission and the Login Items entry of every user.
Recommended: **(a)**. Blocks: M4 (development bundle), M5.

**Q5. Which download format?**
Options: (a) **a disk image holding the app**; (b) the `.pkg` installer
Velopack can build; (c) both; (d) a ZIP.
Consequence: (b) needs a Developer ID Installer certificate and shows an
installer wizard; (d) cannot be stapled itself, only the app inside it
before zipping, and gives no Applications link to drag to.
Recommended: **(a)**, signed, notarized and stapled, with an Applications
link. Blocks: T052, T054, the file names of M7.

**Q6. Does a failed macOS build block the release of the other platforms,
and are Mac files published before the launch?**
Options: (a) **one release or none, Mac files as « preview » from M7**;
(b) one release or none, no Mac files before M8; (c) other platforms
release even when macOS fails.
Consequence: (b) tests the update path only after the launch; (c) lets a
version number mean different code on different platforms.
Recommended: **(a)**, unlisted on the site until T086. Blocks: T070.

**Q7. What does « Avant Bientôt » rebuild on macOS?**
Options: (a) nothing; (b) **from the session opening to the first start,
minus known sleep, as one provisional review that says locks are
unknown**, the rule of D-026; (c) the same, offered unchecked.
Consequence: (a) loses the morning of every new user; (c) makes the user
do one more step than on Linux.
Recommended: **(b)**, recorded as D-027. Blocks: T004, M3b.

**Q8. May Bientôt detect lock and unlock through notifications Apple does
not document?**
Options: (a) **yes, `com.apple.screenIsLocked` and `screenIsUnlocked`,
with « lock unknown » as the fallback**; (b) no, never detect locks on
macOS; (c) use the documented protected-data notifications as a proxy.
Consequence: (a) may stop working in a future macOS, which T031 rechecks
on each major version; (b) counts locked time as idle; (c) follows the
keychain's state, which Apple does not tie to the screen lock
(`research.md`, R6).
Recommended: **(a)**. Blocks: T032, D-027 text.

**Q9. Which Mac validates the [DESKTOP] tasks?**
Options: (a) **one Apple silicon MacBook with a notch, on the minimum
macOS, plus a second display**; (b) any Apple silicon Mac; (c) a rented
cloud Mac.
Consequence: (b) cannot check the notch or the lid; (c) has no lid, no
Touch ID and no real sleep.
Recommended: **(a)**. Please say what hardware you have. Blocks: every
**[DESKTOP]** task.
Answered: (a), with one change: the owner's MacBook runs macOS 27, not the
minimum macOS 15 (`spec.md`, « Clarifications »).

**Q10. Which credential does CI use to notarize?**
Options: (a) **an App Store Connect API key in the `release`
environment**; (b) an Apple ID with an app-specific
password.
Consequence: (b) ties the release job to one person's Apple ID and stops
when that password is revoked.
Recommended: **(a)**. Blocks: T052, T053.

**Q11. Which Apple Developer membership signs the app?**
Options: (a) **the individual membership**; (b) an organization
membership.
Consequence: (a) shows the account holder's legal name in Gatekeeper's
dialog and in `codesign -dv`; (b) shows the organization's name but needs
a legal entity and its D-U-N-S number.
Recommended: **(a)**, unless a legal entity already exists. Blocks: T052.

**Q12. Do you ratify constitution 1.4.0 and its three amended texts in
`plan.md`?**
Options: (a) **yes**; (b) yes with changes; (c) no.
Consequence: (c) leaves macOS outside Principle VII, so its checks would
be optional.
Recommended: **(a)**. Blocks: T003, then the gate change of M1.

**Q13. What name does the app have in the Finder?**
Options: (a) **`Bientôt.app`**; (b) `Bientot.app`.
Consequence: (a) matches the name users see everywhere else; (b) avoids
the accent in scripts and paths typed by hand.
Recommended: **(a)**. The executable inside stays `bientot`. Blocks: M5
(file names).
