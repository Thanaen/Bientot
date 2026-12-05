# Resident memory at rest on Linux

Bientôt stays open in the notification area all day. This pass measured how much memory it keeps
while it waits there with the flyout closed: once before the flyout ever opens, as at sign-in,
and once after the flyout opened and closed several times, as over a day of use.

Before the first opening the app holds 27 MiB, of which 4 MiB are private. Once the flyout has
opened, it keeps 170 MiB after it closes, of which 60 MiB are private. Nearly all of that
difference belongs to the GPU layer that GPUI starts for the first window and keeps until the app
quits. Releasing it would take a change inside GPUI, and the change the app can make alone saves
8 %. So the code is unchanged and this file records the measurements.

## How to measure

```sh
scripts/linux-desktop-harness.sh x11 scripts/measure-memory.sh target/release/bientot
```

The script starts the executable with `--autostart`, as at sign-in, so the flyout stays closed,
on a throwaway data folder whose settings choose the built-in activity source, as after the
onboarding. After 15 seconds it reads the resident and private memory in `/proc`. It then opens
the flyout 10 times, the way the menu of applications opens it, by starting the executable again
on the same folder, and closes it each time with Esc. Five seconds after the last close it reads
the memory again and prints, on standard error, the memory of each mapping. It does this three
times and prints the median and the range. `wayland` in place of `x11` runs it under Sway.

Private memory is the anonymous memory: the heap, the stacks and the buffers of the graphics
driver. The rest of the resident memory maps files, the executable and its libraries. The system
can drop those pages and read them again, and shares them with other processes that map the same
files.

The numbers below come from a release build without LTO, under Xvfb with openbox, with Mesa's
software Vulkan driver (lavapipe) and the D-Bus mocks of the desktop harness. A real GPU driver
loads other libraries and keeps other buffers, so its numbers will differ. Lavapipe compiles
shaders with LLVM, which radv and anv do not load. Windows draws with Direct3D 11 and is not
covered here.

## What it holds

Main at 04de25b, three runs under X11, one under Sway:

| Moment | Resident, X11 | Private, X11 | Resident, Sway | Private, Sway | Threads |
| --- | --- | --- | --- | --- | --- |
| Before any opening | 26.8 MiB (26.8 to 26.9) | 4.0 MiB (4.0 to 4.0) | 26.3 MiB | 3.9 MiB | 19 |
| After 10 openings | 169.9 MiB (167.9 to 170.4) | 60.5 MiB (60.2 to 61.1) | 145.8 MiB | 46.8 MiB | 39 |

Before the first opening, 22 MiB of the 27 are pages of the executable that startup read. The
heap holds 1.1 MiB, and the C library maps 1.8 MiB. No GPU library is loaded yet: GPUI starts its
GPU layer only for the first window.

After the openings, under X11:

| Mapping | Resident | Private |
| --- | --- | --- |
| `libLLVM.so.20.1`, lavapipe's shader compiler | 54.1 MiB | 6.6 MiB |
| Heap | 40.8 MiB | 40.8 MiB |
| The executable | 25.6 MiB | 1.6 MiB |
| `libgallium`, Mesa's drivers | 9.1 MiB | 1.1 MiB |
| `libvulkan_lvp.so`, lavapipe | 7.3 MiB | 0.6 MiB |
| Other anonymous memory | 5.9 MiB | 5.9 MiB |
| `memfd:allocation`, lavapipe's device memory | 5.6 MiB | 0 |
| The other Vulkan drivers (nouveau, asahi, intel, radeon and more) | 2 to 3 MiB each | under 1 MiB each |

The Vulkan loader opens every driver installed on the system to list the GPUs, and keeps them
mapped. Lavapipe also starts about 20 threads of its own, which stay after the flyout closes.

The memory does not grow with each opening. After one opening the app holds 157.8 MiB. It grows
by less each time and settles: 169.9 MiB after 10 openings, 171.5 after 20, 172.5 after 40 and
172.0 after 60.

## What keeps it

GPUI's Linux platform keeps the wgpu context (instance, adapter, device and queue) in a field of
its X11 and Wayland clients, `gpu_context`, so that every window shares one device. It creates it
for the first window and never releases it: closing the last window leaves it in place
(`drop_window` in `gpui-pre-linux` 0.3.9, `src/linux/x11/client.rs` and
`src/linux/wayland/client.rs`). Version 0.3.15, the latest, does the same. The field is private
to GPUI, so the app cannot release it.

## Levers tried

Each trial opened and closed the flyout 10 times under X11, one run each.

| Build | Resident | Private | Threads |
| --- | --- | --- | --- |
| Main | 170.3 MiB | 60.9 MiB | 39 |
| Main, then `malloc_trim(0)` | 156.0 MiB | 46.6 MiB | 39 |
| GPUI patched to release the context with the last window | 183.2 MiB | 92.8 MiB | 20 |
| Patched, then `malloc_trim(0)` | 109.4 MiB | 19.1 MiB | 20 |

`malloc_trim(0)` was called from gdb in the running app. It asks the C library to hand its free
memory back to the system.

The patch takes the context out of `gpu_context` in `drop_window` when no window is left, under
X11 and Wayland. The device and lavapipe's threads go away, but the C library keeps the memory
they freed, and each opening builds a new device, so the private memory grows. With
`malloc_trim(0)` after the close, the private memory drops to 19.1 MiB. The resident memory stays
at 109 MiB because Mesa keeps `libLLVM` and `libgallium` mapped after the device goes away.

A new device costs time at each opening. From the second start of the executable to the visible
window, main takes 48 to 63 ms and the patched build 69 to 81 ms, over 8 openings. The first
opening takes about 100 ms in both.

## Why nothing changed

What the app can change alone, `malloc_trim(0)` after the flyout closes, saves 8 % of the
resident memory, under the 20 % that justifies a change. The lever that matters, releasing the
GPU context with the last window, is inside GPUI. Carrying a patched copy of GPUI's Linux
platform would leave the app on a fork of its UI framework, and each opening would cost about
20 ms more. So the code is unchanged.

## Next lead

Propose to GPUI to release its GPU context when the last window closes, then add
`malloc_trim(0)` after the flyout closes, and measure both on a real GPU driver. Under lavapipe
that takes the private memory at rest from 60.5 to 19 MiB.
