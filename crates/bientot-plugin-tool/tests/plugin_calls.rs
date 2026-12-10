//! Times what Bientôt does with a plugin (docs/perf/plugins.md): reading and checking its
//! package, compiling its module, creating an instance, and delivering `day.refreshed` with the
//! limits the `plugins` thread gives it. It runs the sample plugins that
//! `scripts/check-sample-plugins.sh` packs into `target/plugins/`.
//!
//! ```sh
//! scripts/check-sample-plugins.sh
//! cargo test --release -p bientot-plugin-tool --test plugin_calls -- --ignored --nocapture --test-threads=1
//! ```

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bientot_plugin_api::{ActivateReason, Event, EventKind, Language, PluginId};
use bientot_plugin_sdk::testing::demo_days;
use bientot_plugins::files::PluginsDir;
use bientot_plugins::host::{LimitedLog, LogLevel, LogSink, PluginContext};
use bientot_plugins::manager;
use bientot_plugins::runtime::{CallKind, Limits, PluginInstance, Runtime};
use bientot_plugins::state::StateFile;
use jiff::Timestamp;

const RUNS: usize = 5;
const DAYS: usize = 200;

struct Quiet;

impl LogSink for Quiet {
    fn write(&self, _: &PluginId, _: LogLevel, _: &str) {}
    fn dropped(&self, _: &PluginId, _: u32) {}
    fn host(&self, _: &PluginId, _: &str) {}
}

fn packages() -> Vec<(String, Vec<u8>)> {
    let folder = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"))
        .join("plugins");
    let mut found: Vec<_> = std::fs::read_dir(&folder)
        .unwrap_or_else(|e| {
            panic!(
                "{}: {e}; run scripts/check-sample-plugins.sh",
                folder.display()
            )
        })
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "bientot-plugin"))
        .map(|path| {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(&path).unwrap())
        })
        .collect();
    found.sort();
    assert!(!found.is_empty(), "no package in {}", folder.display());
    found
}

fn deliver(instance: &mut PluginInstance, event: &Event) -> u64 {
    let bytes = serde_json::to_vec(event).expect("an event serializes");
    instance
        .deliver(
            &bytes,
            Limits::for_event(CallKind::Background, bytes.len()),
            &mut || {},
        )
        .expect("the plugin handles the event")
        .fuel
}

fn summary(mut times: Vec<Duration>) -> String {
    times.sort();
    format!(
        "{:.2?} ({:.2?} to {:.2?})",
        times[times.len() / 2],
        times[0],
        times[times.len() - 1]
    )
}

#[test]
#[ignore = "a measurement, not a check"]
fn measure_plugin_calls() {
    let days: Vec<_> = demo_days()
        .into_iter()
        .map(|(_, mut day)| {
            day.language = Language::Fr;
            day
        })
        .collect();
    let day_json: Arc<str> = serde_json::to_string(&days[0]).unwrap().into();
    println!(
        "| Plugin | Package read | Compile | Instance | activate | First day.refreshed | day.refreshed | Fuel (median) | activate again |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for (name, bytes) in packages() {
        let (mut read, mut compile, mut create) = (vec![], vec![], vec![]);
        let (mut activate, mut first, mut refresh, mut again) = (vec![], vec![], vec![], vec![]);
        let mut fuel = 0;
        for _ in 0..RUNS {
            let runtime = Runtime::default();
            let started = Instant::now();
            let offer = manager::offer(&bytes, &[], &runtime, &StateFile::default()).unwrap();
            read.push(started.elapsed());
            let package = &offer.package;
            let manifest = &package.manifest;

            let started = Instant::now();
            let module = runtime
                .compile(package.module(), &manifest.capabilities)
                .unwrap();
            compile.push(started.elapsed());

            let context = || PluginContext {
                id: manifest.id.clone(),
                manifest: Arc::new(manifest.clone()),
                locales: Arc::new(package.locales.clone()),
                language: Language::Fr,
                day: Some(day_json.clone()),
                log: Arc::new(LimitedLog::new(Arc::new(Quiet))),
                clock: Arc::new(|| Timestamp::UNIX_EPOCH),
            };
            let activated = |reason| Event::Activate {
                language: Language::Fr,
                reason,
            };
            let started = Instant::now();
            let mut instance = runtime.instantiate(&module, context()).unwrap();
            create.push(started.elapsed());
            let started = Instant::now();
            deliver(&mut instance, &activated(ActivateReason::First));
            activate.push(started.elapsed());
            drop(instance);
            // As after an eviction: a new instance of the module the sandbox keeps.
            let mut instance = runtime.instantiate(&module, context()).unwrap();
            let started = Instant::now();
            deliver(&mut instance, &activated(ActivateReason::Evicted));
            again.push(started.elapsed());

            if !manifest.events.contains(&EventKind::DayRefreshed) {
                continue;
            }
            let mut each = Vec::with_capacity(DAYS);
            let mut fuels = Vec::with_capacity(DAYS);
            for day in days.iter().cycle().take(DAYS) {
                let event = Event::DayRefreshed {
                    day: Box::new(day.clone()),
                };
                let started = Instant::now();
                fuels.push(deliver(&mut instance, &event));
                each.push(started.elapsed());
            }
            fuels.sort();
            fuel = fuels[fuels.len() / 2];
            first.push(each[0]);
            each.sort();
            refresh.push(each[each.len() / 2]);
        }
        let (first, refresh, fuel) = if refresh.is_empty() {
            ("not listened to".to_owned(), String::new(), String::new())
        } else {
            (
                summary(first),
                summary(refresh),
                format!("{:.2} M", fuel as f64 / 1e6),
            )
        };
        println!(
            "| {name} | {} | {} | {} | {} | {first} | {refresh} | {fuel} | {} |",
            summary(read),
            summary(compile),
            summary(create),
            summary(activate),
            summary(again),
        );
    }
    println!(
        "\nEach cell: the median of {RUNS} runs, then the fastest and slowest. activate and the \
         first day.refreshed translate the functions they run, as wasmi translates each function \
         on its first call. day.refreshed: the median of the {DAYS} deliveries in each run. activate \
         again: a new instance of the same module, as after an eviction."
    );
}

/// What the app does on its own thread at startup with every plugin that is on: check the files
/// on disk against their hashes and read the manifest and texts. Compiling happens later, on the
/// `plugins` thread.
#[test]
#[ignore = "a measurement, not a check"]
fn measure_plugin_loading() {
    let folder = tempfile::tempdir().unwrap();
    let dir = PluginsDir::new(folder.path().to_path_buf());
    let mut state = StateFile::default();
    let packages = packages();
    for (_, bytes) in &packages {
        let offer = manager::offer(bytes, &[], &Runtime::default(), &state).unwrap();
        manager::install(&dir, &mut state, offer).unwrap();
    }
    let mut times = Vec::new();
    for _ in 0..RUNS * 4 {
        let started = Instant::now();
        let (loaded, problems) = manager::load_active(&dir, &mut state, &[]);
        times.push(started.elapsed());
        assert_eq!((loaded.len(), problems.len()), (packages.len(), 0));
    }
    println!(
        "load_active with {} plugins on: {}, median then range of {} runs",
        packages.len(),
        summary(times),
        RUNS * 4
    );
}
