# Opening of the flyout

A click on the tray icon opens the flyout in a new window each time. Under the desktop harness,
with Mesa's software Vulkan driver, the panel is on the screen about 70 ms after the click, and
about 150 ms for the first opening after the app starts. About 80 % of a later opening is GPUI
building the shaders and render pipelines of the new window's renderer. GPUI builds them again
for every window, and the app has no way to skip that step. The app's own steps, catching up the
day and building the flyout's view, take about 1 ms. No change the app could make alone comes near
the 20 % these passes ask for, so the code is unchanged, and this file keeps the bench and the
numbers.

## How to measure

```sh
scripts/linux-desktop-harness.sh x11 \
  cargo test --release -p bientot-app --test desktop_harness_flyout measure_flyout_opening -- --ignored --nocapture
```

The bench (`measure_flyout_opening` in `crates/bientot-app/tests/desktop_harness_flyout.rs`)
starts the release executable hidden, as at sign-in, on a data folder of its own. It clicks the
tray item over D-Bus as a panel does, with `busctl`, and reads a few pixels near the bottom of
the panel every 0.5 ms until they change. The flyout is an override-redirect window without a
background, and openbox runs without a compositing manager, so mapping the window changes no
pixel. The pixels change with the first frame the renderer presents. If GPUI ever gives its
windows a background, the bench would time the map instead, and this must be checked again.

A second click closes the flyout. The bench opens the flyout 10 times per process, in 5
processes, and prints the first opening of each process and the median and range of the next 9.
It also prints the round trip of one `busctl` call to the tray item, about 4 ms, which every
time below includes.

Where the harness's Python is not the one `python3-dbusmock` was installed for, name it with
`HARNESS_PYTHON`, for example `HARNESS_PYTHON=/usr/bin/python3.12`. The first process of a new
harness session can wait about 10 s for the desktop portal to start. That wait is the harness,
not the app: a desktop session already runs the portal.

The time depends on the machine and above all on the graphics driver. The numbers below come
from a 4-core Intel Xeon at 2.1 GHz, Xvfb with openbox, Mesa's lavapipe, and a release build
without LTO (`CARGO_PROFILE_RELEASE_LTO=false`), in three sessions of the bench.

| Session | First opening (5 processes) | Next openings: median per process |
| --- | --- | --- |
| 1 | 122 to 149 ms | 63 to 67 ms |
| 2 | 132 to 179 ms | 68 to 81 ms |
| 3 | 140 to 183 ms | 65 to 73 ms |

The median of the 15 first openings is 149 ms. The slowest of the next openings take 85 to
102 ms in most processes.

## Where the time goes

Timestamps printed from the tray item's `activate`, `shell::tray_clicked`, the steps of
`shell::open_new_flyout`, and the steps of `WgpuRenderer::new` in GPUI split an opening as below.
These prints were local and are not in the code. Each figure is the median over 4 processes:
4 first openings and 31 next ones, from a run that a race in the harness's `shown()` cut short.
This change fixes that race. In that run each click also started `busctl` twice, once to find
the tray item and once to click it, so the first row holds about 4 ms more than the bench now
spends.

| Step | First opening | Next openings |
| --- | --- | --- |
| Click sent to the tray item called (two `busctl` runs) | 7.5 ms | 9.5 ms |
| Day caught up, window options, X11 window | 1.6 ms | 1.5 ms |
| Vulkan instance and surface | 49 ms | 0.3 ms |
| Adapter and device (GPUI's GPU context) | 18 ms | 0.1 ms |
| Surface configured | 0.6 ms | 1.7 ms |
| Renderer core: shaders, render pipelines, buffers | 57 ms | 59 ms |
| Flyout view built, first frame drawn and presented | 3 ms | 2 ms |

In that run the renderer core takes 79 % of a next opening (median; 73 to 82 %). Of the app's own
code, catching up the day takes 0.4 ms and building the view 0.6 ms; the rest of the second and
last rows is GPUI creating, mapping and drawing the window.

GPUI keeps its GPU context (instance, adapter, device) once the first window has opened, which
is why the next openings skip the third and fourth steps. The renderer of each window builds its
shader modules, render pipelines, bind groups and instance buffer again in
`WgpuRendererCore::new` (gpui-pre-wgpu 0.3.9). With lavapipe each pipeline is compiled for the
CPU, and the pipelines very likely make most of this step, though the run did not time them
apart. The step stays at 52 to 83 ms on every opening, and gets no shorter from one opening to
the next.

## Tried and dropped

- Keeping the flyout's window and hiding it rather than closing it, so that a later opening
  reuses its renderer. GPUI 0.3.9 can close a window or ask the window manager to minimize it,
  but it has no way to hide one window and show it again, and no window manager handles an
  override-redirect popup.
- Changing the app's own steps. They take about 1 ms, under 2 % of an opening.

## Leads

- Ask GPUI to build the pipelines once per GPU context and reuse them for the next window with
  the same surface format, alpha mode and path sample count. Under lavapipe that would bring a
  later opening from about 70 ms to about 12 ms. This figure is inferred from the table above,
  not measured.
- Measure on a real GPU before anything else. A hardware driver compiles pipelines much faster
  than lavapipe and keeps its own shader cache, so the share of this step can be far smaller
  there. Windows draws with GPUI's DirectX renderer and has not been measured.
