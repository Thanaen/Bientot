# Contract: texts that differ on macOS

Every text below goes to the three-reviewer panel (designer critique, UX
writing, screenshot review), which approves the final wording in the pull
request of the task named. All macOS texts here are proposals. French is
the source; English follows it.

Rules:

- A text shown on macOS never says « Windows », « Microsoft » or
  « Linux »; a text shown on Windows or Linux never says « macOS » or
  « Mac » (FR-021, SC-012).
- A macOS text uses Apple's names for system places: « la barre des
  menus » / « the menu bar », « Réglages Système » / « System Settings »,
  « Ouverture » / « Login Items », « Notifications ». It says « votre
  Mac » / « your Mac » where Windows says « Windows » as the system.
- The words « status item », « NSStatusItem », « SMAppService »,
  « Gatekeeper », « notarization » never appear in the interface. They may
  appear in the diagnostic export.
- The mechanism: a resource may have a `.Mac` variant beside its `.Linux`
  one in `crates/bientot-app/strings/{fr-FR,en-US}.resw`; the string table
  resolves the `.Mac` variant on macOS, the `.Linux` variant on Linux and
  the base on Windows. The SC-012 test of
  `crates/bientot-app/src/strings/tests.rs` widens to three platforms; its
  list of texts a platform never shows gains a macOS column, each entry
  with its reason.
- Apple's French names below are written as Apple's French interface
  writes them; the panel checks each against macOS 27 on the reference Mac
  before approval (T027). No real Mac shows the macOS 15 or 26 names
  (Q9).

## Variants of existing texts

| Resource | Windows, French (unchanged) | macOS, French | macOS, English | Task |
| --- | --- | --- | --- | --- |
| `StartupDisabledByUser` | Bientôt est désactivé dans les applications de démarrage. Réactivez-le dans Windows. | Bientôt est désactivé dans Ouverture. Réactivez-le dans Réglages Système. | Bientôt is turned off in Login Items. Turn it back on in System Settings. | T044 |
| `SettingsStartupChangeFailed` | Windows n’a pas modifié le démarrage. Vérifiez l’état ci-dessus et réessayez. | Votre Mac n’a pas modifié l’ouverture à la connexion. Vérifiez l’état ci-dessus et réessayez. | Your Mac did not change opening at login. Check the status above and try again. | T044 |
| `SettingsStartupOtherCopyMessage` | Une autre copie de Bientôt démarre aussi avec Windows. … | *(not shown: `other_copy_starts()` is always false on macOS)* | | T044 |
| `NotificationRegistrationFailed` | Les notifications Windows sont indisponibles. Le suivi continue. | Les notifications de Bientôt sont désactivées sur ce Mac. Le suivi continue. | Notifications from Bientôt are turned off on this Mac. Tracking continues. | T043 |
| `SettingsStartupInput.AutomationProperties.Name` | Démarrer Bientôt avec Windows | Ouvrir Bientôt à la connexion | Open Bientôt at login | T044 |
| `SettingsStartupCard.Header` | Démarrage Windows | Ouverture à la connexion | Open at login | T044 |
| `OnboardingLanguageIntro.Text` | Bientôt suit la langue de Windows par défaut. … | Bientôt suit la langue de votre Mac par défaut. Vous pourrez en changer dans Paramètres. | Bientôt follows your Mac’s language by default. You can pick another later in Settings. | T014 |
| `OnboardingLanguageSystemFrench` | Langue de Windows (français) | Langue du Mac (français) | Mac language (French) | T014 |
| `OnboardingLanguageSystemEnglish` | Langue de Windows (anglais) | Langue du Mac (anglais) | Mac language (English) | T014 |
| `OnboardingLanguageSystem` | Langue de Windows (anglais à la place) | Langue du Mac (anglais à la place) | Mac language (English instead) | T014 |
| `OnboardingStartupFootnote.Text` | L’icône reste dans la zone de notification. Fermer la fenêtre n’arrête pas Bientôt. | L’icône reste dans la barre des menus. Fermer la fenêtre n’arrête pas Bientôt. | The icon stays in the menu bar. Closing the window does not stop Bientôt. | T027 |
| `ImportWaitsForNextStart` | … Si l’icône de Bientôt est encore dans la zone de notification, … | The same text with « dans la barre des menus » | The same text with « in the menu bar » | T027 |
| `FlyoutRebuiltReviewText` | Votre session Windows était ouverte avant l’installation de Bientôt. … | Votre session était ouverte avant l’installation de Bientôt, qui ne peut donc pas savoir si l’écran a été verrouillé. Ce temps est compté provisoirement comme du travail. | Your session was open before Bientôt was installed, so Bientôt cannot tell whether the screen was locked. This time counts as work for now. | T036 |
| `KeyControl` | Ctrl | ⌘ | ⌘ | T028 |

`FlyoutRebuiltReviewText` reuses the Linux text: D-027 states the same
limit. If the panel agrees, the `.Mac` variant is not added and the Linux
text becomes the base for every platform that sets `LockHistory::NotRecorded`
(a smaller table, one text).

Not shown on macOS, added to the test's list with a reason:
`UpdateNotice.Message` and `UsagePingChannelStore` (no Microsoft Store),
`SettingsStartupOtherCopyMessage` (one registration per bundle identifier),
and the Linux-only texts of spec 005's `contracts/copy.md` « New texts »
(`WindowModeNotice.*`: macOS always has a menu bar).

## New texts

| Id | Where | French | English | Task |
| --- | --- | --- | --- | --- |
| `NotificationsOpenSettings` | Flyout, under `NotificationRegistrationFailed.Mac` | Ouvrir les réglages des notifications | Open notification settings | T043 |
| `OnboardingRemindersPermission` | Onboarding, reminders step, before macOS's prompt | Votre Mac va vous demander d’autoriser les notifications de Bientôt, pour les rappels de fin de journée. | Your Mac will ask you to allow notifications from Bientôt, for the end-of-day reminders. | T043 |
| `StartupMoveToApplications` | Settings, when start at sign-in is turned on from a copy outside a stable folder | Placez Bientôt dans le dossier Applications pour l’ouvrir à la connexion. | Move Bientôt to the Applications folder to open it at login. | T044 |
| `StartupMoveToApplicationsAction` | Same | Déplacer vers Applications | Move to Applications | T044 |
| `UpdatesTranslocated` | Settings › Updates, when the copy runs from the disk image or a read-only path | Bientôt ne peut pas se mettre à jour depuis cet emplacement. Placez-le dans le dossier Applications. | Bientôt cannot update from this location. Move it to the Applications folder. | T062 |

The help page (`services/bientot`) gains a macOS section: how to make room
in the menu bar (Command-drag other items off, or System Settings › Menu
Bar), how to open the flyout when the item is hidden (open Bientôt again),
how to turn notifications and Login Items back on (T077).
