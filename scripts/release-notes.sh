#!/usr/bin/env bash
# Keeps, from the release notes GitHub generates (stdin), the pull requests that change the app:
# those scoped `app`, and those with no scope that change what the app is built from. The pull
# requests scoped `site` or `repo` are left out; every other line is kept as GitHub wrote it.
# They open with a summary for users, in French then in English, from the files added to
# scripts/release-summary/ since the previous release (one `fr:` line and one `en:` line each): the
# lines for both platforms, then a « Windows » and a « Linux » section for the files that start with
# `platforms: windows` or `platforms: linux`. When there is none, a line says that nothing visible
# changed, unless an announcement tells users what did. The announcements added to
# scripts/release-announcements/ since the previous release follow, then, until the Linux launch, a
# section that labels the Linux files a preview.
# Each file goes out once, with the first release after the commit that added it.
#
#   gh api repos/<owner>/<repo>/releases/generate-notes … --jq .body |
#       scripts/release-notes.sh <previous-tag or empty> <commit>
set -euo pipefail

previous=$1
target=${2:?usage: release-notes.sh <previous-tag or empty> <commit> < generated-notes}
range=$target
[[ -z $previous ]] || range="$previous..$target"

# What the app is built from, for the pull requests that name no scope.
app_paths=(crates packaging Cargo.toml Cargo.lock rust-toolchain.toml)

# The pull requests of the app, by number: squash-merged, their commit subject ends with (#N).
declare -A app
while IFS= read -r line; do
    sha=${line%% *}
    subject=${line#* }
    [[ $subject =~ \(#([0-9]+)\)$ ]] || continue
    number=${BASH_REMATCH[1]}
    scope=""
    [[ $subject =~ ^[a-z]+\(([a-z-]+)\)!?: ]] && scope=${BASH_REMATCH[1]}
    case $scope in
        app) app[$number]=1 ;;
        "") [[ -z $(git diff-tree --no-commit-id --name-only -r "$sha" -- "${app_paths[@]}") ]] || app[$number]=1 ;;
    esac
done < <(git log --no-merges --format='%H %s' "$range")

kept=0
lines=()
while IFS= read -r line; do
    # GitHub may end the lines of the notes with CRLF.
    line=${line%$'\r'}
    if [[ $line =~ /pull/([0-9]+)$ ]]; then
        [[ -n ${app[${BASH_REMATCH[1]}]:-} ]] || continue
        [[ $line == "* @"*" made their first contribution "* ]] || kept=$((kept + 1))
    fi
    lines+=("$line")
    if [[ $line == "## What's Changed" ]]; then
        changes=${#lines[@]}
    fi
done
if ((kept == 0)) && [[ -n ${changes:-} ]]; then
    lines=("${lines[@]:0:changes}" "No change to the app." "${lines[@]:changes}")
fi

# The files added in the range, by file name; one that a later commit removed is left out.
added() {
    git log --diff-filter=A --name-only --format= "$range" -- ":/$1" | sort -u | while IFS= read -r path; do
        if git cat-file -e "$target:$path" 2>/dev/null; then
            printf '%s\n' "$path"
        fi
    done
}

# The lines of each language, for both platforms (`all`) and for one, which add and summary reach
# by name.
# shellcheck disable=SC2034
fr_all=() fr_windows=() fr_linux=()
# shellcheck disable=SC2034
en_all=() en_windows=() en_linux=()
# add <language> <platform> <line>
add() {
    local -n list=$1_$2
    list+=("- $3")
}
while IFS= read -r path; do
    platform=all
    while IFS= read -r line; do
        line=${line%$'\r'}
        case $line in
            "platforms: windows" | "platforms: linux") platform=${line#platforms: } ;;
            "fr: "*) add fr "$platform" "${line#fr: }" ;;
            "en: "*) add en "$platform" "${line#en: }" ;;
        esac
    done < <(git show "$target:$path")
done < <(added scripts/release-summary)
mapfile -t announcements < <(added scripts/release-announcements)
# An announcement already tells users what changes.
if ((${#fr_all[@]} + ${#fr_windows[@]} + ${#fr_linux[@]} == 0 && ${#announcements[@]} == 0)); then
    fr_all=("- Pas de changement visible dans l’application.")
    # shellcheck disable=SC2034
    en_all=("- No visible change to the app.")
fi

# summary <heading> <language>: the lines for both platforms, then a section for each platform that
# has lines of its own.
summary() {
    local -n all=$2_all windows=$2_windows linux=$2_linux
    local out=("${all[@]}")
    if ((${#windows[@]} > 0)); then
        ((${#out[@]} == 0)) || out+=("")
        out+=("### Windows" "" "${windows[@]}")
    fi
    if ((${#linux[@]} > 0)); then
        ((${#out[@]} == 0)) || out+=("")
        out+=("### Linux" "" "${linux[@]}")
    fi
    if ((${#out[@]} > 0)); then
        printf '%s\n' "## $1" "" "${out[@]}" ""
    fi
}
summary "En bref" fr
summary "In short" en

for path in "${announcements[@]}"; do
    git show "$target:$path"
    echo
done

# Until the Linux launch (T186 of specs/005-linux-support/tasks.md), the release carries the
# AppImages as a preview that the site does not list.
cat <<'EOF'
## Linux (aperçu)

Les fichiers Linux de cette version, `Bientot-x86_64.AppImage` et `Bientot-aarch64.AppImage`, sont proposés en aperçu : la version Linux de Bientôt n’est pas encore sortie. Une copie installée depuis ces fichiers se met à jour automatiquement.

## Linux (preview)

The Linux files in this release, `Bientot-x86_64.AppImage` and `Bientot-aarch64.AppImage`, are a preview: Bientôt has not launched on Linux yet. Copies installed from these files update automatically.

EOF

# A section whose lines all went, such as "New Contributors", goes too.
skip=0
for i in "${!lines[@]}"; do
    if ((skip > 0)); then
        skip=$((skip - 1))
        continue
    fi
    if [[ ${lines[i]} == "## "* ]]; then
        for ((j = i + 1; j < ${#lines[@]}; j++)); do
            [[ ${lines[j]} == "## "* || ${lines[j]} == "**Full Changelog**"* || -n ${lines[j]} ]] && break
        done
        if ((j == ${#lines[@]})) || [[ ${lines[j]} == "## "* || ${lines[j]} == "**Full Changelog**"* ]]; then
            skip=$((j - i - 1))
            continue
        fi
    fi
    printf '%s\n' "${lines[i]}"
done
