# HTTPS requests outside Windows

Bientôt makes three kinds of HTTPS request: the update check, the usage signal and the plugin
revocation list. Each request builds an agent with `platform::system_tls`, which is rustls with
aws-lc-rs outside Windows (ureq's provider since 3.6, #359) and SChannel on Windows. None of them
runs on the main thread, and together they happen a few times a day: the update check at most
once a day, the usage signal once a day, and the revocation list of the plugins.

The first request of each process cost about 27 ms more than the others. aws-lc seeded its random
generator from its CPU jitter entropy source, which measures timing noise in a busy loop. aws-lc
is now built to seed from the system's random generator (`getrandom`), as ring did before ureq
3.6, and the first request takes 3 to 5 ms instead of 29 to 32 ms (#410).

## Run it again

```sh
env -u SSL_CERT_FILE cargo test --release --locked -p bientot-app --features usage-ping \
  --test tls_request_cost -- --ignored --nocapture
```

The bench `measure_one_request` sends its requests to a listener of its own on 127.0.0.1. The
listener waits for the client's hello and answers in plain text, so the handshake stops at the
server's first reply and nothing leaves the machine. What the bench measures is therefore what the
app spends before the network: building the agent and its TLS configuration, reading and parsing
the system's root certificates, generating the key shares and writing the hello. The bench prints:

- the first request of the process;
- the median of 15 requests, each with a fresh agent, as the app makes them;
- the median of 15 requests on one agent kept between them;
- the heap that the kept agent holds between its requests.

A counting allocator in the test binary gives the heap (Rust allocations only; aws-lc's own
allocations are not counted). Unset `SSL_CERT_FILE` if your environment sets it: rustls then reads
`/etc/ssl/certs` as the app does on a user's machine.

## Results

Linux x86_64 in a cloud container, release build, 5 runs of the bench each time. Times are wall
time, which is about the same as CPU time here: nothing waits on the network.

| | Before | After |
| --- | --- | --- |
| First request of the process | 29.0 to 31.7 ms | 3.3 to 4.8 ms |
| Later request, fresh agent (median) | 2.48 to 2.68 ms | 2.48 to 2.78 ms |
| Later request, kept agent (median) | 0.73 to 0.84 ms | 0.74 to 0.82 ms |
| Heap at most, per request | 356 KB | 356 KB |
| Allocations, per request | 1 975 to 1 978 | 1 968 to 1 971 |

## What limits it

A callgrind profile of the bench (with symbols, `CARGO_PROFILE_RELEASE_STRIP=false
CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`) put 51 % of all the instructions of 31 requests in
one call made once: `RAND_bytes` → `CRYPTO_once` → `tree_jitter_initialize`, which allocates the
jitter entropy collector and draws its root seed (`jent_measure_jitter`, SHA-3 of the timing
samples). The next largest part is the key shares of the hello (`EVP_PKEY_keygen`), in every
request.

The setting is a build variable of `aws-lc-sys`, `AWS_LC_SYS_NO_JITTER_ENTROPY=1`, set in
`.cargo/config.toml` so that every build reads it: CI, the release workflows and the Flatpak,
which builds in the repository. It turns on aws-lc's `DISABLE_CPU_JITTER_ENTROPY`: the seed then
comes from `getrandom`, the source aws-lc also picks by itself in a virtual machine that can be
cloned. The test `aws_lc_is_built_without_its_jitter_entropy_source` fails if the variable goes
away. The variable does not change what is sent, how certificates are checked, or the key
exchange.

With a single certificate in `SSL_CERT_FILE`, the first request still took 39 to 41 ms before the
change: the cost did not come from the root certificates.

## Tried and dropped

- **One agent for the whole process.** A kept agent saves about 1.8 ms per request (it reads and
  parses the root certificates once), but it holds 85 KB of heap between requests that come a few
  times a day. Less than 10 ms a day is not worth memory at rest.

## Not measured

- macOS, where aws-lc also seeds from jitter by default (`Rust on macOS` builds with the same
  setting), and aarch64 Linux.
- Windows, where the app's requests go through SChannel, not aws-lc.
- The size of the executable: jitterentropy is no longer compiled. The CI size gates still check
  it.
