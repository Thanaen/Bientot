# Executable size on Linux

Both platforms share a budget of 20 000 000 bytes for the stripped release executable. On
Windows, GPUI draws with Direct3D 11 and DirectWrite, which the system provides, and the
executable stays under the budget. On Linux, GPUI brings its own GPU layer (wgpu and naga), its
own font stack, its X11 and Wayland code and a D-Bus client. The `Rust on Linux` job measured
26 380 040 bytes on 2026-12-01, so it warns instead of failing (issue #226).

This pass looked for what weighs in that executable and tried the levers that change nothing
for the user. None of them reaches the budget, and together they save 8 %, under the 20 % that
justifies a change. So the build is unchanged and this file records the measurements.

## How to measure

```sh
scripts/measure-exe-size.sh
CARGO_PROFILE_RELEASE_OPT_LEVEL=z RUSTFLAGS="-C link-arg=-Wl,--icf=all" scripts/measure-exe-size.sh
```

The script builds `bientot-app` with its `release` feature as CI does, strips the executable,
and prints its size, its largest sections and the 30 crates with the most code (cargo-bloat).
A lever is set through Cargo's environment variables, as in the second line. A build takes 6
to 8 minutes on 4 cores.

The size of a build does not vary from one run to the next. The executable CI builds is 76 792
bytes smaller than the one this script builds from the same commit. CI builds on Ubuntu 22.04
and strips with `strip = true`, and the script builds on Ubuntu 24.04 and strips with GNU
`strip`. All the numbers below come from the script, on one machine, so they compare with each
other.

## What weighs

The baseline is main at 277a747, 26 456 832 bytes.

| Section | Bytes | What it holds |
| --- | --- | --- |
| `.text` | 18 108 508 | Machine code |
| `.rodata` | 3 370 489 | Constants, strings, the bundled fonts and icons |
| `.eh_frame`, `.eh_frame_hdr`, `.gcc_except_table` | 2 888 312 | What unwinding a panic needs |
| `.rela.dyn` | 1 158 216 | Relocations of a position-independent executable |
| `.data.rel.ro` | 883 384 | Tables of pointers, such as vtables |

The crates with the most code, out of 18.1 MB of `.text`:

| Crate | Code | Part of |
| --- | --- | --- |
| `bientot_app` | 1.4 MiB | Bientôt |
| `gpui`, `gpui_linux` | 2.6 MiB | GPUI |
| `zbus` | 1.2 MiB | D-Bus, for the portals, the tray, logind and accessibility |
| `std` | 1.1 MiB | Rust |
| `naga`, `wgpu_core`, `wgpu_hal`, `wgpu` | 1.9 MiB | GPU layer |
| `accesskit_unix` | 476 KiB | Accessibility bridge |
| `wasmi`, `wasmparser`, `bientot_plugins` | 740 KiB | Plugins |
| `oo7` | 328 KiB | Secret storage, which Bientôt never uses |
| `harfrust`, `skrifa`, `swash`, `rustybuzz`, `cosmic_text` | 1.1 MiB | Fonts and text shaping |
| `rustls`, `ring` | 490 KiB | HTTPS for the usage signal |

Bientôt's own crates (`bientot_*`) add up to about 2.7 MiB. Most of the rest comes with
GPUI's Linux platform, and none of it can be turned off through a GPUI feature.

## Levers tried

| Build | Bytes | Against the baseline |
| --- | --- | --- |
| Baseline (`opt-level = "s"`, fat LTO, one codegen unit) | 26 456 832 | |
| `opt-level = "z"` and `--icf=all` | 24 340 608 | −2 116 224 (−8.0 %) |
| The same and `panic = "abort"` | 21 721 984 | −4 734 848 (−17.9 %) |

- `opt-level = "z"` optimises for size before speed, and `--icf=all` lets the linker merge
  functions whose code is identical. Together they cut the machine code by 2.8 MB, but add
  0.58 MB of unwind tables, because `"z"` inlines less and so keeps more functions. Neither
  changes what the app does. Together they save 8 %.
- `panic = "abort"` removes the landing pads (`.gcc_except_table`) and 1.6 MB of code. It also
  turns a panic in the readers of the sleep and session history
  (`bientot-platform/src/power_history.rs`, `session_history.rs`) into a crash of the app: today
  `catch_unwind` turns it into a failed read. Even with it, the executable is 1.7 MB over.
- Packed relocations (`-z pack-relative-relocs`) would shrink `.rela.dyn` to a few kilobytes,
  but need glibc 2.36, and the AppImage supports glibc 2.35. Not tried for that reason.
- Measured in issue #226 on an earlier build and not repeated here: `-no-pie` (−1.13 MB, gives
  up address randomisation of the executable), dropping GLES from wgpu (−0.35 MB, but it is what
  draws when no Vulkan driver is present), and a single version of `skrifa` (part of the
  0.26 MB measured with `--icf=all`).

## Why nothing changed

The levers that cost nothing save 8 %. The rules of this work ask for 20 % before the code
changes, and 8 % does not bring the executable under its budget either: it stays 4.3 MB over.
Every measured lever together still leaves it 1.7 MB over, at the cost of the history readers'
guard.

## Next lead

Two parts of GPUI's Linux platform are compiled in although Bientôt never reaches them:
secret storage (`oo7`, 1.28 MB measured in issue #226) and text inside SVG images (1.98 MB).
Optional GPUI features for them would remove about 3.3 MB on Linux, and the Windows build
would shrink too. With them and the 8 % above, the executable would be about 21 MB, inferred
by adding the savings. The budget then needs one more lever, or a Linux budget that accounts
for the GPU layer and the font stack that Windows gets from the system. That choice belongs to
issue #226.
