#!/usr/bin/env bash
# Starts a Linux build of Bientôt as at sign-in, so that the flyout stays closed unless
# OPEN_FLYOUT=1, on a throwaway data folder (so it sends no usage signal), and counts how often its
# threads wake up and how much CPU they use over a window, several times
# (docs/perf/wakeups-at-rest.md).
#
# Usage: scripts/linux-desktop-harness.sh x11 scripts/measure-wakeups.sh <executable>
#
# A wake-up is a voluntary context switch: the thread went to sleep and something woke it. The
# counts come from /proc and do not depend on the machine's speed; the CPU time does. A thread
# that ends during the window is left out, and each run says how many did ("ended").
# Each run also says which source of the idle time the app chose, from its diagnostic log.
# RUNS (default 3), SETTLE_SECONDS (default 10) and WINDOW_SECONDS (default 60) set the runs.
# With OPEN_FLYOUT=1 the app starts with its flyout open instead, which needs a GPU driver
# (VK_ICD_FILENAMES pointing at Mesa's lavapipe, as in CI).
# With WAKEUPS_BUDGET set, the script fails when the median rate is above it.
set -euo pipefail

[ $# -eq 1 ] || { echo "usage: $0 <executable>" >&2; exit 2; }
executable=$1
runs=${RUNS:-3}
settle=${SETTLE_SECONDS:-10}
window=${WINDOW_SECONDS:-60}
ticks=$(getconf CLK_TCK)
start=--autostart
[ "${OPEN_FLYOUT:-0}" = 1 ] && start=--open-flyout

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

# One line per thread: id, name, voluntary switches, involuntary switches, CPU ticks.
snapshot() {
  local task
  for task in /proc/"$pid"/task/*; do
    [ -r "$task/status" ] || continue
    awk -v id="${task##*/}" '
      /^Name:/ { name = $0; sub(/^Name:[ \t]*/, "", name); gsub(/ /, "_", name) }
      /^voluntary_ctxt_switches:/ { voluntary = $2 }
      /^nonvoluntary_ctxt_switches:/ { involuntary = $2 }
      END { printf "%s %s %s %s ", id, name, voluntary, involuntary }' "$task/status" 2>/dev/null &&
      awk '{ sub(/^.*\) /, ""); print $12 + $13 }' "$task/stat" 2>/dev/null
  done
  # A thread can end between the listing and the reads: what is left is still a snapshot.
  return 0
}

printf '| Run | Wake-ups per second | CPU (ms per minute) | Threads |\n| --- | --- | --- | --- |\n'
results=()
for run in $(seq 1 "$runs"); do
  rm -rf "$work/data"
  mkdir "$work/data"
  # The built-in activity source chosen, as after the onboarding, so that the app samples it.
  printf '{"activitySource":"built-in"}' > "$work/data/settings.json"
  "$executable" "$start" --data-dir "$work/data" 2> "$work/stderr.$run" &
  pid=$!
  sleep "$settle"
  snapshot > "$work/before"
  sleep "$window"
  snapshot > "$work/after"
  # An exited app stays a zombie until it is waited for, with counters that no longer move.
  state=$(awk '/^State:/ { print $2 }' "/proc/$pid/status" 2>/dev/null || true)
  if [ -z "$state" ] || [ "$state" = Z ]; then
    echo "::error::Bientôt exited during run ${run}. Its standard error:" >&2
    cat "$work/stderr.$run" >&2
    exit 1
  fi
  kill "$pid"
  wait "$pid" 2>/dev/null || true
  pid=
  line=$(awk -v window="$window" -v ticks="$ticks" '
    NR == FNR { voluntary[$1] = $3; cpu[$1] = $5; next }
    {
      woke = $3 - voluntary[$1]; used = $5 - cpu[$1]
      total += woke; ticks_used += used; threads++; seen[$1] = 1
      if (woke > 0) by_name[$2] += woke
    }
    END {
      # A thread that ended during the window took its last counts with it.
      for (id in voluntary) if (!(id in seen)) ended++
      printf "%.2f %.1f %d", total / window, ticks_used * 1000 / ticks * 60 / window, threads
      printf " ended=%d", ended
      for (name in by_name) printf " %s=%.2f", name, by_name[name] / window
    }' "$work/before" "$work/after")
  read -r rate cpu threads detail <<< "$line"
  results+=("$rate $cpu")
  printf '| %s | %s | %s | %s |\n' "$run" "$rate" "$cpu" "$threads"
  printf 'Run %s by thread (wake-ups per second): %s\n' "$run" "${detail:-none}" >&2
  # The idle time's source the app chose, from its diagnostic log: another source wakes other
  # threads. With no log file `cat` fails, and `|| true` keeps `pipefail` from ending the script.
  backend=$(cat "$work"/data/logs/*.jsonl 2>/dev/null |
    sed -n 's/.*"Event":"idle\.backend","Properties":{"name":"\([^"]*\)".*/\1/p' | head -n 1) || true
  printf 'Run %s idle source: %s\n' "$run" "${backend:-not logged}" >&2
  # Each change of the source during the run (`idle.backend_changed`).
  changes=$(cat "$work"/data/logs/*.jsonl 2>/dev/null |
    sed -n 's/.*"Event":"idle\.backend_changed","Properties":{"from":"\([^"]*\)","to":"\([^"]*\)".*/\1 to \2/p' |
    paste -sd ',' -) || true
  [ -z "$changes" ] || printf 'Run %s idle source changed: %s\n' "$run" "$changes" >&2
done

# The median and the range of each column, with any awk.
summary() {
  sort -n | awk '{ v[NR] = $1 } END {
    m = (NR % 2) ? v[(NR + 1) / 2] : (v[NR / 2] + v[NR / 2 + 1]) / 2
    printf "%.2f (%.2f to %.2f)", m, v[1], v[NR] }'
}
rates=$(printf '%s\n' "${results[@]}" | cut -d' ' -f1)
printf '\nMedian: %s wake-ups per second, %s ms of CPU per minute\n' \
  "$(summary <<< "$rates")" \
  "$(printf '%s\n' "${results[@]}" | cut -d' ' -f2 | summary)"
if [ -n "${WAKEUPS_BUDGET:-}" ]; then
  median=$(summary <<< "$rates" | cut -d' ' -f1)
  if awk -v median="$median" -v budget="$WAKEUPS_BUDGET" 'BEGIN { exit !(median > budget) }'; then
    echo "::error::Bientôt wakes up ${median} times per second at rest, over the budget of ${WAKEUPS_BUDGET} (docs/perf/wakeups-at-rest.md)."
    exit 1
  fi
fi
