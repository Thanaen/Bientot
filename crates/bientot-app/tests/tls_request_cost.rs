//! What one HTTPS request of Bientôt costs on the machine: the update check, the usage signal and
//! the plugin revocation list each build an agent with [`platform::system_tls`] for every
//! request (`docs/perf/network-requests.md`). The bench sends requests to a listener of its own
//! that answers in plain text, so the handshake stops at the server's first reply: no request
//! leaves the machine, and what is left is the agent, the TLS set-up and the socket. Run it with
//! `SSL_CERT_FILE` unset, so that it reads the system's root certificates as the app does.
//!
//! ```text
//! cargo test --release --locked -p bientot-app --features usage-ping --test tls_request_cost -- --ignored --nocapture
//! ```
#![cfg(feature = "usage-ping")]

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener};
use std::thread;
use std::time::{Duration, Instant};

use bientot_app::platform;
use ureq::Agent;

const RUNS: usize = 15;

/// A fresh agent for each request, as the app builds one.
fn agent() -> Agent {
    Agent::config_builder()
        .tls_config(platform::system_tls())
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into()
}

/// A listener that waits for the client's hello, answers in plain text and drains the socket,
/// `requests` times.
fn listener(requests: usize) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "https://127.0.0.1:{}/",
        listener.local_addr().unwrap().port()
    );
    let server = thread::spawn(move || {
        for _ in 0..requests {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let _ = socket.read(&mut [0; 1]);
            socket.write_all(b"HTTP/1.1 204 No Content\r\n\r\n").ok();
            socket.shutdown(Shutdown::Write).ok();
            io::copy(&mut socket, &mut io::sink()).ok();
        }
    });
    (url, server)
}

/// Milliseconds and heap of `request`, which the listener's plain-text reply makes fail.
fn measured(request: impl FnOnce() -> Result<(), ureq::Error>) -> (f64, heap::Usage) {
    let start = Instant::now();
    let (result, usage) = heap::measure(request);
    let milliseconds = start.elapsed().as_secs_f64() * 1000.0;
    assert!(
        result.is_err(),
        "the plain-text reply must fail the handshake"
    );
    (milliseconds, usage)
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// aws-lc's CPU jitter entropy source spends about 27 ms of the first request of each process
/// measuring timing noise; `.cargo/config.toml` builds it to seed from the system instead.
#[test]
fn aws_lc_is_built_without_its_jitter_entropy_source() {
    assert_eq!(option_env!("AWS_LC_SYS_NO_JITTER_ENTROPY"), Some("1"));
}

#[test]
#[ignore = "bench: run with --ignored --nocapture"]
fn measure_one_request() {
    let (url, server) = listener(1 + 2 * RUNS);
    let get = |agent: &Agent| agent.get(&url).call().map(drop);

    let (first, first_heap) = measured(|| get(&agent()));

    let fresh: Vec<_> = (0..RUNS).map(|_| measured(|| get(&agent()))).collect();

    let (shared, kept) = heap::measure(agent);
    let reused: Vec<_> = (0..RUNS).map(|_| measured(|| get(&shared))).collect();
    server.join().unwrap();

    eprintln!(
        "first request of the process: {first:.2} ms, heap at most {} KB, {} allocations",
        first_heap.peak_bytes / 1000,
        first_heap.allocations
    );
    eprintln!(
        "fresh agent (as the app): median {:.2} ms, heap at most {}–{} KB, {}–{} allocations",
        median(fresh.iter().map(|(ms, _)| *ms).collect()),
        fresh.iter().map(|(_, u)| u.peak_bytes).min().unwrap() / 1000,
        fresh.iter().map(|(_, u)| u.peak_bytes).max().unwrap() / 1000,
        fresh.iter().map(|(_, u)| u.allocations).min().unwrap(),
        fresh.iter().map(|(_, u)| u.allocations).max().unwrap(),
    );
    eprintln!(
        "one agent kept: median {:.2} ms, heap at most {}–{} KB, {}–{} allocations",
        median(reused.iter().map(|(ms, _)| *ms).collect()),
        reused.iter().map(|(_, u)| u.peak_bytes).min().unwrap() / 1000,
        reused.iter().map(|(_, u)| u.peak_bytes).max().unwrap() / 1000,
        reused.iter().map(|(_, u)| u.allocations).min().unwrap(),
        reused.iter().map(|(_, u)| u.allocations).max().unwrap(),
    );
    eprintln!(
        "heap the kept agent holds between requests: {} KB (allocated {} KB on building)",
        heap::held_since(&kept) / 1000,
        kept.allocated_bytes / 1000
    );
    drop(shared);
}

/// Counts the heap of the thread that allocates, as `bientot-core`'s export bench does.
mod heap {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    struct Counting;

    #[global_allocator]
    static COUNTING: Counting = Counting;

    thread_local! {
        static HELD: Cell<isize> = const { Cell::new(0) };
        static PEAK: Cell<isize> = const { Cell::new(0) };
        static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
        static ALLOCATED: Cell<usize> = const { Cell::new(0) };
    }

    fn record(freed: usize, allocated: usize) {
        let _ = HELD.try_with(|held| {
            let now = held.get() - freed as isize + allocated as isize;
            held.set(now);
            let _ = PEAK.try_with(|peak| peak.set(peak.get().max(now)));
        });
        if allocated > 0 {
            let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
            let _ = ALLOCATED.try_with(|bytes| bytes.set(bytes.get() + allocated));
        }
    }

    // SAFETY: every call goes to `System` unchanged; the counters only read the sizes.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            // SAFETY: the caller's contract, passed on.
            let pointer = unsafe { System.alloc(layout) };
            if !pointer.is_null() {
                record(0, layout.size());
            }
            pointer
        }

        unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
            // SAFETY: the caller's contract, passed on.
            unsafe { System.dealloc(pointer, layout) };
            record(layout.size(), 0);
        }

        unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            // SAFETY: the caller's contract, passed on.
            let moved = unsafe { System.realloc(pointer, layout, new_size) };
            if !moved.is_null() {
                record(layout.size(), new_size);
            }
            moved
        }
    }

    /// What `run` allocated on this thread.
    pub struct Usage {
        /// What was held when `run` started.
        start: isize,
        /// The most bytes held at once beyond what was held before `run`.
        pub peak_bytes: usize,
        pub allocations: usize,
        pub allocated_bytes: usize,
    }

    pub fn measure<T>(run: impl FnOnce() -> T) -> (T, Usage) {
        let start = HELD.with(Cell::get);
        PEAK.with(|peak| peak.set(start));
        let allocations = ALLOCATIONS.with(Cell::get);
        let allocated = ALLOCATED.with(Cell::get);
        let value = run();
        let usage = Usage {
            start,
            peak_bytes: (PEAK.with(Cell::get) - start).max(0) as usize,
            allocations: ALLOCATIONS.with(Cell::get) - allocations,
            allocated_bytes: ALLOCATED.with(Cell::get) - allocated,
        };
        (value, usage)
    }

    /// The bytes held now beyond what was held when `usage`'s run started.
    pub fn held_since(usage: &Usage) -> usize {
        (HELD.with(Cell::get) - usage.start).max(0) as usize
    }
}
