#!/usr/bin/env bash
# Starts a Linux build of Bientôt as at sign-in, so that the flyout stays closed, on a throwaway
# data folder (so it sends no usage signal), and reads its resident memory at rest twice: before
# the flyout ever opens, then after it opened and closed OPENS times, as over a day of use. It
# does this several times and prints the median and the range (docs/perf/memory-at-rest.md).
#
# Usage: scripts/linux-desktop-harness.sh x11 scripts/measure-memory.sh <executable>
#
# The flyout opens the way the menu of applications opens it, by starting the executable again
# on the same data folder, and closes on Esc, typed with xdotool, or wtype under Wayland.
# "Private" is the anonymous memory (RssAnon): the heap, the stacks, the driver's buffers. The
# rest of the resident memory maps files, the executable and its libraries, which the system can
# drop and read again and shares with other processes that map them.
# RUNS (default 3), SETTLE_SECONDS (default 15) and OPENS (default 10) set the runs.
set -euo pipefail

[ $# -eq 1 ] || { echo "usage: $0 <executable>" >&2; exit 2; }
executable=$1
runs=${RUNS:-3}
settle=${SETTLE_SECONDS:-15}
opens=${OPENS:-10}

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

# Resident, private and file-backed memory in MiB, then the number of threads.
memory() {
  awk '/^VmRSS:/ { rss = $2 } /^RssAnon:/ { anon = $2 } /^RssFile:/ { file = $2 }
    /^Threads:/ { threads = $2 }
    END { printf "%.1f %.1f %.1f %d", rss / 1024, anon / 1024, file / 1024, threads }' \
    "/proc/$pid/status"
}

escape() {
  if [ -n "${WAYLAND_DISPLAY:-}" ]; then wtype -k Escape; else xdotool key Escape; fi
}

running() {
  local state
  state=$(awk '/^State:/ { print $2 }' "/proc/$pid/status" 2>/dev/null) || return 1
  [ -n "$state" ] && [ "$state" != Z ]
}

printf '| Run | Before any opening: resident | private | After %s openings: resident | private | threads |\n' "$opens"
printf '| --- | --- | --- | --- | --- | --- |\n'
results=()
for run in $(seq 1 "$runs"); do
  rm -rf "$work/data"
  mkdir "$work/data"
  # The built-in activity source chosen, as after the onboarding, so that the app samples it.
  printf '{"activitySource":"built-in"}' > "$work/data/settings.json"
  "$executable" --autostart --data-dir "$work/data" 2> "$work/stderr.$run" &
  pid=$!
  sleep "$settle"
  read -r rss_before anon_before _ _ <<< "$(memory)"
  for _ in $(seq 1 "$opens"); do
    "$executable" --data-dir "$work/data" 2>> "$work/stderr.$run" || true
    sleep 2
    escape
    sleep 2
  done
  sleep 5
  if ! running; then
    echo "::error::Bientôt exited during run ${run}. Its standard error:" >&2
    cat "$work/stderr.$run" >&2
    exit 1
  fi
  read -r rss_after anon_after _ threads <<< "$(memory)"
  printf 'Run %s after the openings (resident and private MiB by mapping):\n' "$run" >&2
  awk '/^[0-9a-f]+-[0-9a-f]+ / { name = ($6 == "") ? "[anon]" : $6 }
    /^Rss:/ { rss[name] += $2 } /^Anonymous:/ { anon[name] += $2 }
    END { for (n in rss) if (rss[n] >= 1024) printf "  %7.1f %7.1f %s\n", rss[n] / 1024, anon[n] / 1024, n }' \
    "/proc/$pid/smaps" | sort -nr >&2
  kill "$pid"
  wait "$pid" 2>/dev/null || true
  pid=
  results+=("$rss_before $anon_before $rss_after $anon_after")
  printf '| %s | %s MiB | %s MiB | %s MiB | %s MiB | %s |\n' \
    "$run" "$rss_before" "$anon_before" "$rss_after" "$anon_after" "$threads"
done

# The median and the range of one column, with any awk.
summary() {
  printf '%s\n' "${results[@]}" | cut -d' ' -f"$1" | sort -n | awk '{ v[NR] = $1 } END {
    m = (NR % 2) ? v[(NR + 1) / 2] : (v[NR / 2] + v[NR / 2 + 1]) / 2
    printf "%.1f MiB (%.1f to %.1f)", m, v[1], v[NR] }'
}
printf '\nBefore any opening: %s resident, %s private\n' "$(summary 1)" "$(summary 2)"
printf 'After %s openings: %s resident, %s private\n' "$opens" "$(summary 3)" "$(summary 4)"
