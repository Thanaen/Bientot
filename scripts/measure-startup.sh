#!/usr/bin/env bash
# Starts Linux builds of Bientôt as at sign-in, with the flyout closed, on a throwaway data folder
# each time (so they send no usage signal), and prints the median and the range of the time from
# the start of the process to the tray icon ready (docs/perf/startup.md). With several
# executables, it alternates them run by run, so that they share the same conditions.
#
# Usage: scripts/linux-desktop-harness.sh x11 scripts/measure-startup.sh <executable>...
#
# The app writes the file BIENTOT_READY_FILE names once the shell can be clicked, after the
# history recovery and the tray. RUNS (default 15) sets the runs per executable, and a run fails
# when the app is not ready within READY_LIMIT_MS (default 10000).
set -euo pipefail

[ $# -ge 1 ] || { echo "usage: $0 <executable>..." >&2; exit 2; }
runs=${RUNS:-15}
ready_limit_ms=${READY_LIMIT_MS:-10000}

work=$(mktemp -d)
pid=
cleanup() {
  if [ -n "$pid" ]; then
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  fi
  rm -rf "$work"
}
trap cleanup EXIT

# An exited child can stay a zombie until it is reaped, and `kill -0` still finds a zombie.
running() {
  local state
  state=$(awk '/^State:/ { print $2 }' "/proc/$pid/status" 2>/dev/null) || return 1
  [ -n "$state" ] && [ "$state" != Z ]
}

# Sets `elapsed` to the tenths of a millisecond from the start of the process to the ready file.
# It runs in this shell, not in `$(...)`, so that `cleanup` knows the process to stop.
startup() {
  rm -rf "$work/data" "$work/ready"
  mkdir "$work/data"
  # The built-in activity source chosen, as after the onboarding.
  printf '{"activitySource":"built-in"}' > "$work/data/settings.json"
  local started ready
  started=$(date +%s%N)
  BIENTOT_READY_FILE="$work/ready" "$1" --autostart --data-dir "$work/data" \
    > /dev/null 2> "$work/stderr" &
  pid=$!
  until [ -e "$work/ready" ]; do
    if ! running || [ $((($(date +%s%N) - started) / 1000000)) -gt "$ready_limit_ms" ]; then
      echo "::error::$1 was not ready, or exited, within ${ready_limit_ms} ms. Its standard error:" >&2
      cat "$work/stderr" >&2
      exit 1
    fi
    sleep 0.005
  done
  ready=$(date +%s%N)
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  pid=
  elapsed=$(((ready - started) / 100000))
}

declare -A times
for _ in $(seq 1 "$runs"); do
  for executable in "$@"; do
    startup "$executable"
    times[$executable]+="$elapsed "
  done
done

for executable in "$@"; do
  # shellcheck disable=SC2086 # one number per word
  printf '%s\n' ${times[$executable]} | sort -n | awk -v name="$executable" '{ v[NR] = $1 } END {
    m = (NR % 2) ? v[(NR + 1) / 2] : (v[NR / 2] + v[NR / 2 + 1]) / 2
    printf "%s: median %.1f ms (%.1f to %.1f), %d runs\n", name, m / 10, v[1] / 10, v[NR] / 10, NR }'
done
