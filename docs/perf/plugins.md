# Plugins: loading and calls

Bientôt runs each plugin in a wasmi sandbox on its `plugins` thread. With the four sample
plugins, each step takes under 5 ms, and most steps take much less. The app thread spends about
0.4 ms per plugin that is on, once, at startup. The `plugins` thread spends 5 to 9 ms per plugin
when it loads the plugin, to compile its module and run its first calls. After that, a
`day.refreshed` costs 0.27 to 0.41 ms, and the thread sends it at most every 30 seconds. No user
can notice these times, and none of them comes near a frame, so the code is unchanged, and this
file keeps the bench and the numbers.

## How to measure

```sh
scripts/check-sample-plugins.sh
cargo test --release -p bientot-plugin-tool --test plugin_calls -- --ignored --nocapture --test-threads=1
```

`scripts/check-sample-plugins.sh` builds the sample plugins (battery, focus, tomato, weekend) and
packs them into `target/plugins/`. Each package is about 110 KB. The bench
(`crates/bientot-plugin-tool/tests/plugin_calls.rs`) has two tests. Run them one at a time, with
`--test-threads=1`, so that they do not slow each other down.

- `measure_plugin_calls` takes each package through the steps of the `plugins` thread, 5 times,
  each time with a new wasmi engine, as in a new run of the app. It reads and checks the package
  with `manager::offer`, compiles the module, creates an instance and delivers `activate`. It
  then drops that instance, creates a second instance of the same module and delivers `activate`
  with the reason `evicted`, as the thread does after it evicts an instance that has been idle
  for 5 minutes. Last, it delivers 200 `day.refreshed` events made from the SDK's demo days to
  that second instance. Every call gets the limits the thread gives a background call, and the
  plugin can read a day from the host, as in the app.
- `measure_plugin_loading` installs the four packages in a temporary folder and times
  `manager::load_active` 20 times. That is what the app thread does at startup: it checks the
  files of every plugin that is on against their hashes, and reads the manifest and the texts.

The numbers below come from a 4-core Intel Xeon at 2.3 GHz and a release build without LTO
(`CARGO_PROFILE_RELEASE_LTO=false`), in three sessions of the bench. Each cell gives the lowest
and highest of the three session medians. Across the sessions of this pass, a step that takes
milliseconds varied by up to about 40 % from one session to the next, and the creation of an
instance by up to about 65 %. That is the noise of this machine.

| Step | battery | focus | tomato | weekend |
| --- | --- | --- | --- | --- |
| Package read and checked (`manager::offer`) | 4.3 to 4.7 ms | 4.1 to 4.5 ms | 3.8 to 4.6 ms | 4.1 to 4.2 ms |
| Module compiled | 2.9 to 3.0 ms | 2.8 to 3.0 ms | 2.6 to 3.2 ms | 2.8 to 2.9 ms |
| Instance created | 65 to 71 µs | 61 to 82 µs | 47 to 57 µs | 51 to 85 µs |
| First `activate` | 4.2 to 4.4 ms | 4.0 to 4.2 ms | 2.5 to 3.1 ms | 3.8 ms |
| `activate` on a new instance, after an eviction | 0.49 to 0.56 ms | 0.38 to 0.44 ms | 24 to 30 µs | 0.30 to 0.33 ms |
| First `day.refreshed` | 1.2 to 1.3 ms | 1.2 to 1.3 ms | not listened to | 1.1 ms |
| Next `day.refreshed` (median of 200) | 0.40 to 0.41 ms | 0.36 to 0.37 ms | not listened to | 0.27 ms |
| Fuel of a `day.refreshed` (median of 200) | 0.84 M | 0.74 M | not listened to | 0.51 M |

`manager::load_active` with the four plugins on takes 1.4 to 1.9 ms (session medians).

## Where the time goes

- **Reading a package** happens when the user installs or updates a plugin, off the app thread.
  `manager::offer` unpacks the package, reads its manifest, files and signature, compiles the
  module once to check it, and decides how far to trust it. The compile is about two thirds of
  its time.
- **Startup on the app thread.** `manager::load_active` hashes the files of each plugin that is
  on and reads its manifest and texts: about 0.4 ms per plugin. It runs after the app logs
  `startup.tray_ready`, but before the file that ends the measurement in [startup.md](startup.md)
  is written. That measurement has no plugin, so it leaves out these 0.4 ms per plugin.
- **Compiling** runs on the `plugins` thread, when the plugin first starts. The thread starts the
  plugins 250 ms apart. wasmi validates the whole module when it compiles it, and translates each
  function into its own bytecode only on the first call of that function. The sandbox keeps the
  module while the plugin is loaded, so this happens again only when the plugin is turned off and
  on, updated, or the app starts again.
- **The first calls.** The first `activate` takes 2.5 to 4.4 ms, 8 to 100 times an `activate`
  after an eviction. Most of the difference is the translation of the functions that the call
  runs, and a plugin may also do less on `evicted` than on `first`. The engine keeps the
  translated functions of the module, so a new instance of the same module does not translate them
  again. The first `day.refreshed` takes 1.1 to 1.3 ms, about 3 to 4 times the next ones, as it
  translates the functions that `activate` did not run. An instance that the thread evicts comes
  back at the cost of the rows "Instance created" and "`activate` on a new instance, after an
  eviction".
- **`day.refreshed`.** The thread sends it to a plugin that listens to it when the day changes in
  its structure, at most every 30 seconds per plugin. Nearly all its time is the plugin's own
  code. Turning the day into JSON on the host side took about 2 µs for the largest demo day
  (2722 bytes). That figure comes from a local test that is not kept. A `day.refreshed` of that
  size may use about 21 M of fuel (20 M plus 250 per byte, with a cap of 100 M), and the sample
  plugins use 2.5 to 4 % of it.

Per plugin, the `plugins` thread spends 5 to 9 ms when it loads the plugin, then under 0.6 ms at
most every 30 seconds. A plugin that reacts to every refresh therefore keeps under 0.002 % of one
core busy.

## Considered and not tried

- Compiling modules eagerly (`CompilationMode::Eager`) would move the translation from the first
  calls into the compile step, which `manager::offer` also runs. The total would not shrink, and
  eager mode would also translate functions that are never called. This was reasoned from
  wasmi's documentation, not measured.
- Remembering the hashes of the files between runs, to skip hashing at startup. It would save
  under 2 ms with four plugins, and the hashes are what proves that nobody changed a plugin's
  files.

## Leads

- Measure again when a plugin does real work in `day.refreshed`. The sample plugins do little,
  and a heavy plugin would show first in that row and in its fuel.
- Windows has not been measured. The steps run the same code there, and the same order of
  magnitude is expected, but this is a guess.
