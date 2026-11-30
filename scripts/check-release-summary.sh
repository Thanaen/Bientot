#!/usr/bin/env bash
# Checks the files that a pull request adds to or changes in scripts/release-summary/: each holds
# one `fr: ` line and one `en: ` line, which open the notes of the next release
# (scripts/release-notes.sh). A file about one platform alone starts with `platforms: windows` or
# `platforms: linux`. A pull request titled feat(app), fix(app) or perf(app) changes what users
# get, so it must add one.
#
#   scripts/check-release-summary.sh <pull request title> <base commit> <head commit>
#   scripts/check-release-summary.sh --self-test
set -euo pipefail

script=$(realpath "${BASH_SOURCE[0]}")

if [[ ${1:-} == --self-test ]]; then
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.com
    export GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.com
    git -C "$work" init --quiet
    git -C "$work" commit --quiet --allow-empty -m base
    base=$(git -C "$work" rev-parse HEAD)
    status=0
    # expect <pass|fail> <title> <name> [<file contents>]
    expect() {
        local want=$1 title=$2 name=$3 got=0
        git -C "$work" reset --quiet --hard "$base"
        if (($# > 3)); then
            mkdir -p "$work/scripts/release-summary"
            printf '%s' "$4" > "$work/scripts/release-summary/change.md"
            git -C "$work" add scripts/release-summary/change.md
        fi
        git -C "$work" commit --quiet --allow-empty -m head
        (cd "$work" && "$script" "$title" "$base" HEAD) > "$work/out" 2>&1 || got=$?
        if { [[ $want == pass ]] && ((got != 0)); } || { [[ $want == fail ]] && ((got == 0)); }; then
            echo "self-test: $name: expected $want, got exit $got" >&2
            cat "$work/out" >&2
            status=1
        fi
    }
    expect pass "feat(app): x" "a summary for both platforms" $'fr: Une phrase.\nen: A sentence.\n'
    expect pass "feat(app): x" "a summary for Linux" $'platforms: linux\nfr: Une phrase.\nen: A sentence.\n'
    expect pass "fix(app): x" "a summary for Windows, CRLF" $'platforms: windows\r\nfr: Une phrase.\r\nen: A sentence.\r\n'
    expect pass "ci(repo): x" "no summary for a change users do not see"
    expect fail "feat(app): x" "no summary for a change users see"
    expect fail "feat(app): x" "a platform the release does not build" $'platforms: macos\nfr: Une phrase.\nen: A sentence.\n'
    expect fail "feat(app): x" "two platforms on one line" $'platforms: windows linux\nfr: Une phrase.\nen: A sentence.\n'
    expect fail "feat(app): x" "the platforms after the text" $'fr: Une phrase.\nplatforms: linux\nen: A sentence.\n'
    expect fail "feat(app): x" "the platforms twice" $'platforms: linux\nplatforms: linux\nfr: Une phrase.\nen: A sentence.\n'
    expect fail "feat(app): x" "a blank line before the platforms" $'\nplatforms: linux\nfr: Une phrase.\nen: A sentence.\n'
    expect fail "feat(app): x" "no English line" $'platforms: linux\nfr: Une phrase.\n'
    expect fail "feat(app): x" "a straight apostrophe" $'fr: L\'heure.\nen: The time.\n'
    ((status == 0)) && echo "check-release-summary self-test passed."
    exit "$status"
fi

title=${1:?usage: check-release-summary.sh <title> <base> <head>}
base=${2:?usage: check-release-summary.sh <title> <base> <head>}
head=${3:?usage: check-release-summary.sh <title> <base> <head>}

failed=0
fail() {
    echo "::error file=$1::$2"
    failed=1
}

mapfile -t added < <(git diff --name-only --diff-filter=A "$base" "$head" -- scripts/release-summary)
mapfile -t changed < <(git diff --name-only --diff-filter=AM "$base" "$head" -- scripts/release-summary)

for path in "${changed[@]}"; do
    [[ $path == *.md ]] || fail "$path" "A release summary is a .md file."
    fr=0
    en=0
    first=1
    while IFS= read -r line || [[ -n $line ]]; do
        line=${line%$'\r'}
        case $line in
            "platforms: windows" | "platforms: linux")
                ((first)) || fail "$path" "\"$line\" comes first, before the text, and only once."
                ;;
            "platforms:"*) fail "$path" "\"$line\" names no platform alone: write \"platforms: windows\" or \"platforms: linux\", or no such line for both." ;;
            "fr: "?*)
                fr=$((fr + 1))
                [[ $line != *"'"* ]] || fail "$path" "Write the French apostrophe as ’, not '."
                ;;
            "en: "?*) en=$((en + 1)) ;;
            "") ;;
            *) fail "$path" "\"$line\" is neither a \"fr: \" line nor an \"en: \" line." ;;
        esac
        first=0
    done < <(git show "$head:$path")
    ((fr == 1 && en == 1)) || fail "$path" "A release summary holds one \"fr: \" line and one \"en: \" line, found $fr and $en."
done

if [[ $title =~ ^(feat|fix|perf)\(app\)!?: ]] && ((${#added[@]} == 0)); then
    echo "::error::A pull request titled ${BASH_REMATCH[1]}(app) changes what users get: add a file to scripts/release-summary/ with one \"fr: \" line and one \"en: \" line saying what changes for them. See CONTRIBUTING.md, \"Commits and pull requests\"."
    failed=1
fi

exit "$failed"
