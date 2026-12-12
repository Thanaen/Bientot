# Contract: usage signal on three platforms

Today (`services/bientot/src/ping.ts`, `crates/bientot-domain/src/usage_ping.rs`,
`docs/privacy.md`): at most one request a day. Windows builds send exactly
three keys; Linux builds add `desktop` and `session`. The service refuses
any other key set and any body over 256 bytes.

```json
{ "version": "1.0.214", "channel": "direct", "first_this_month": true }
```

## Change

`channel` gains one value. It tells the platform by itself.

| Channel | Build |
| --- | --- |
| `store` | Microsoft Store (MSIX) |
| `direct` | Windows installer (Velopack) |
| `zip` | Windows portable ZIP |
| `flatpak` | Flathub |
| `appimage` | AppImage (Velopack) |
| `macos` | macOS app bundle (Velopack), outside the Mac App Store |

```json
{ "version": "1.0.214", "channel": "macos", "first_this_month": false }
```

Nothing else changes: three keys, same cadence, same opt-out, same
`DO_NOT_TRACK`, same server-side handling. A development build (`cargo
run`, no bundle) sends nothing, as today.

Not proposed: the macOS version, the Mac model, the architecture (the
release ships arm64 only; if Q2 adds Intel, the download counts of each
file give it), the locale. Each would be new data leaving the machine
(Principle I) for no testing decision this spec needs. Linux's two extra
keys exist because Linux desktops need different backends; every Mac uses
the same ones.

## Order

1. `docs/privacy.md` and the site's privacy page list `macos` among the
   channels, French and English (T072).
2. The service accepts `macos` with the three-key set only; `desktop` or
   `session` with `macos` is refused (T073).
3. The statistics page and the PostHog saved query (`usage_daily`) show
   the new channel under the existing small-number suppression; the query
   version stays unless its columns change (T073).
4. The app sends it (T074).

The service is deployed **before** any macOS build that sends, because an
unknown channel is rejected and a rejection stops further sends for that
launch, by design.

## Tests (T075)

- Service: `macos` accepted with three keys; `macos` with `desktop` and
  `session` refused; an unknown channel still refused.
- App: `InstallKind::MacApp` maps to `Channel::MacOs`; its body has three
  keys and is at most 256 bytes; a Windows body and a Linux body are
  byte-identical to today's.
