# Contract: packaging, release files and CI gates on macOS

Reasons are in `research.md`, R13 to R17. Values marked « Q » follow the
recommended answer of that open question and change with the answer.

## Identity

| Item | Value |
| --- | --- |
| Bundle identifier | `dev.bientot.Bientot` (Q4), the Flatpak's app id. Cannot change after the launch |
| Bundle folder | `Bientôt.app` (Q13) |
| `CFBundleName`, `CFBundleDisplayName` | `Bientôt` |
| `CFBundleExecutable` | `bientot`, the cargo binary name on every platform |
| Icon | `Bientot.icns`, rendered from the Store logo's SVG at 16, 32, 128, 256 and 512 points, 1x and 2x (`iconutil`) |
| Velopack pack id | `<packId>`: the pack id of Windows and Linux in `scripts/release-direct.sh`, unchanged |
| Velopack channel | `osx`, Velopack's default on macOS (`velopack` 1.2.161, `constants.rs`). If Q2 adds Intel: `osx-arm64` and `osx-x64`, as Linux does with `linux-arm64` |

Sources live in `packaging/macos/`: `Info.plist.in`, `Bientot.entitlements`,
`Bientot.icns` sources, `dmg/` (background and layout, if Q5 keeps the disk
image).

## `Info.plist`

Printed by `scripts/macos-info-plist.sh <version>` from `Info.plist.in`
and passed to `vpk pack --plist`.

| Key | Value |
| --- | --- |
| `CFBundleIdentifier` | `dev.bientot.Bientot` |
| `CFBundleName` | `Bientôt` |
| `CFBundleDisplayName` | `Bientôt` |
| `CFBundleExecutable` | `bientot` |
| `CFBundlePackageType` | `APPL` |
| `CFBundleIconFile` | `Bientot` |
| `CFBundleShortVersionString` | The release version, `1.0.214` |
| `CFBundleVersion` | The same |
| `CFBundleDevelopmentRegion` | `fr` |
| `CFBundleLocalizations` | `fr`, `en` (so that the per-app language setting of System Settings offers them, A-19) |
| `LSMinimumSystemVersion` | `15.0` (Q1) |
| `LSUIElement` | `true`: no Dock icon, no app menu (`research.md`, R2) |
| `LSApplicationCategoryType` | `public.app-category.productivity` |
| `NSHumanReadableCopyright` | As in the Windows version resource |
| `NSLocalNetworkUsageDescription` | Absent until spec 007 |

No other usage-description key: Bientôt asks for no protected resource.

## Entitlements and runtime

`packaging/macos/Bientot.entitlements` is an empty dictionary. Signing
uses the hardened runtime (`codesign --options runtime`) and a secure
timestamp (`--timestamp`). The release build never carries
`com.apple.security.get-task-allow`. No App Sandbox (Q3). Velopack signs
every binary of the bundle, `bientot` and `UpdateMac` included (A-16,
A-21).

## Build

| Item | Value |
| --- | --- |
| Built by | `scripts/release-direct.sh --target osx-arm64` on a `macos-15` runner: `cargo build --release --locked -p bientot-app --bin bientot --features direct`, then `vpk pack` (Velopack 1.2.161) with `--packId <packId> --packVersion <version> --packDir <dir> --mainExe bientot --plist <file> --icon packaging/macos/Bientot.icns --signAppIdentity "Developer ID Application: <name>" --signInstallIdentity "Developer ID Installer: <name>" --signEntitlements packaging/macos/Bientot.entitlements --notaryProfile bientot --keychain <temporary keychain>` |
| Without secrets | The same command without the signing and notary options: an unsigned bundle for CI checks, never published |
| Features | `direct` (`release` plus the Velopack updater) |
| Architecture | `aarch64-apple-darwin` (Q2) |
| Contents | `Contents/MacOS/bientot`, `UpdateMac`, `sq.version`; `Contents/Resources/Bientot.icns`, `THIRD-PARTY-NOTICES.txt`, the license files |
| Disk image | `hdiutil create -format UDZO` from the signed, stapled bundle and a link to `/Applications`; the image is signed with the Developer ID Application identity, notarized with `xcrun notarytool submit --wait` and stapled (Q5) |
| Updates | As `Setup.exe` (`crates/bientot-app/src/platform/direct.rs`): a daily check of `releases.osx.json` under the feed, the package downloaded to `~/Library/Caches/velopack/<packId>/packages`, installed at the next start or with « Redémarrer maintenant »; Velopack replaces the bundle, and asks for elevation through AppleScript when the bundle is in `/Applications` (Velopack's macOS page; A-16) |

## Signing secrets (`release` environment)

| Secret | What |
| --- | --- |
| `MACOS_CERTIFICATE_P12_BASE64` | The Developer ID Application certificate and key, base64 of a `.p12` |
| `MACOS_INSTALLER_CERTIFICATE_P12_BASE64` | The Developer ID Installer certificate, only if the `.pkg` is published (Q5) |
| `MACOS_CERTIFICATE_PASSWORD` | The `.p12` password |
| `MACOS_NOTARY_KEY_P8_BASE64`, `MACOS_NOTARY_KEY_ID`, `MACOS_NOTARY_ISSUER_ID` | An App Store Connect API key for `notarytool store-credentials --key --key-id --issuer` (Q10). With an Apple ID instead: `MACOS_NOTARY_APPLE_ID`, `MACOS_NOTARY_PASSWORD` (app-specific), `MACOS_TEAM_ID` |
| `MACOS_KEYCHAIN_PASSWORD` | The temporary keychain's password, random per run |

Only the release job that signs has `environment: release`, as
`store-package.yml` does today. The keychain is created in
`$RUNNER_TEMP` and deleted in a step that runs on failure too.

## Release files

One GitHub release per version carries, beside today's Windows and Linux
files:

| File | What |
| --- | --- |
| `Bientot-macOS.dmg` | Download: the disk image (Q5) |
| `releases.osx.json` | Velopack feed |
| `<packId>-<version>-osx-full.nupkg`, `…-osx-delta.nupkg` | Update packages; the feed names them, so they keep vpk's names |
| The other files vpk writes for `osx` (assets list, portable ZIP, `.pkg`) | Published or dropped by T050 from a real run, with the reason |
| `Bientot.intoto.jsonl` | Gains the attestations of every file above |

Exact vpk file names are fixed by T050 from a real `vpk pack` run, as T142
of spec 005 did for Linux.

Service routes (`services/bientot/src/releases.ts`):

| Route | Answer |
| --- | --- |
| `/download` | By `User-Agent`: macOS → the site's macOS section; Linux and Windows as today |
| `/download/macos` | `Bientot-macOS.dmg` |
| `/updates/<file>` | Also serves `releases.osx.json` and the `osx` packages |

## CI gates

| Gate | Job | Fails when |
| --- | --- | --- |
| Lint and tests | `Rust on macOS` | `cargo clippy --all-targets --all-features -- -D warnings` or `cargo test --workspace --locked` fails |
| Platform conditions | `Rust` | `scripts/check-platform-cfg.sh` finds one outside the allowed places, `crates/bientot-macos/` now among them |
| Size | `Rust on macOS` | `stat -f %z` of the stripped `bientot` (`release`, then `direct`) > 20 000 000, once T013 has measured it; reported before |
| Headless start | `Rust on macOS` | No ready file within 10 s with `--data-dir`, or anything on standard error (if A-20 holds; reported otherwise) |
| Bundle build | `Rust on macOS` | The unsigned `scripts/release-direct.sh --target osx-arm64` fails, or `plutil -lint` refuses the printed `Info.plist` |
| Hostile plugin corpus | `Rust on macOS` | As on Windows |
| Signature | `release.yml` | `codesign --verify --deep --strict` fails, the entitlements hold `get-task-allow`, or `codesign -d --verbose` lacks `runtime` |
| Notarization | `release.yml` | `notarytool` status is not `Accepted`, or `xcrun stapler validate` fails on the bundle or the disk image |
| Gatekeeper | `release.yml` | `spctl --assess --type execute` refuses the bundle, or `spctl --assess --type open --context context:primary-signature` refuses the disk image |
| Architecture | `release.yml` | `lipo -archs` of `bientot` is not `arm64` (Q2) |
| Release | `release.yml` | Any platform's build fails (Q6), or a file lacks its attestation |

Reported, not enforced: start time, resident memory, disk image size.

## Release summary files

```text
platforms: macos          # optional first line: windows | linux | macos, comma-separated
fr: Bientôt …
en: Bientôt …
```

Without the first line the entry concerns all platforms.
`release-notes.sh` prints common lines first, then « Windows », « Linux »
and « macOS » sections when any has lines. `store-release-notes.sh` keeps
only entries that name `windows` or no platform; the Linux metainfo
generator only those that name `linux` or none.
