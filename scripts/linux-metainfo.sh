#!/usr/bin/env bash
# Prints the AppStream metainfo of the Linux packages: packaging/linux/dev.bientot.Bientot.metainfo.xml
# as of <commit>, with its <releases/> replaced by the newest releases that <commit> contains, newest
# first. Each release lists, in English then in French, the lines of the files added to
# scripts/release-summary/ since the release before it, in the order they landed, as
# store-release-notes.sh lists them. A file
# whose first line is `platforms: windows` concerns Windows alone and is left out, and so is a file
# that names Windows or Microsoft, which a Linux text never does. A release with no line left says
# « Fixes and improvements. », as the Store's notes do.
#
#   scripts/linux-metainfo.sh <commit> > dev.bientot.Bientot.metainfo.xml
set -euo pipefail

target=${1:?usage: linux-metainfo.sh <commit>}
limit=10
template=packaging/linux/dev.bientot.Bientot.metainfo.xml

escape() {
    local text=$1
    text=${text//&/\&amp;}
    text=${text//</\&lt;}
    printf '%s' "${text//>/\&gt;}"
}

# French puts a narrow no-break space before ? ! ; and :, where the summaries may have a space or
# a no-break space.
french() {
    local text=$1 mark narrow=$'\xe2\x80\xaf'
    for mark in '?' '!' ';' ':'; do
        text=${text//" $mark"/"$narrow$mark"}
        text=${text//$'\xc2\xa0'"$mark"/"$narrow$mark"}
    done
    printf '%s' "$text"
}

# The release tags in <commit>, oldest first.
mapfile -t tags < <(git tag --merged "$target" --list 'v[0-9]*' --sort=version:refname)

release() {
    local previous=$1 tag=$2 range path line date
    local -a en=() fr=()
    range=$tag
    [[ -z $previous ]] || range="$previous..$tag"
    while IFS= read -r path; do
        local summary
        summary=$(git show "$tag:$path" 2>/dev/null | tr -d '\r') || continue
        [[ $summary != "platforms: windows"* && ! $summary =~ Windows|Microsoft ]] || continue
        while IFS= read -r line; do
            case $line in
                "en: "*) en+=("${line#en: }") ;;
                "fr: "*) fr+=("$(french "${line#fr: }")") ;;
            esac
        done <<< "$summary"
    done < <(git log --reverse --diff-filter=A --name-only --format= "$range" -- ':/scripts/release-summary/*.md' | awk '!seen[$0]++')

    date=$(git log -1 --format=%cs "$tag^{commit}")
    # The Store's notes for a release with nothing to tell.
    if ((${#en[@]} == 0)); then
        en=("Fixes and improvements.")
        fr=("Corrections et améliorations.")
    fi
    printf '    <release version="%s" date="%s">\n      <description>\n        <ul>\n' "${tag#v}" "$date"
    for line in "${en[@]}"; do
        printf '          <li>%s</li>\n' "$(escape "$line")"
    done
    for line in "${fr[@]}"; do
        printf '          <li xml:lang="fr">%s</li>\n' "$(escape "$line")"
    done
    printf '        </ul>\n      </description>\n    </release>\n'
}

releases() {
    local i first=$((${#tags[@]} - limit))
    ((first > 0)) || first=0
    echo '  <releases>'
    for ((i = ${#tags[@]} - 1; i >= first; i--)); do
        if ((i > 0)); then
            release "${tags[i - 1]}" "${tags[i]}"
        else
            release "" "${tags[i]}"
        fi
    done
    echo '  </releases>'
}

while IFS= read -r line; do
    if [[ $line == '  <releases/>' ]]; then
        releases
    else
        printf '%s\n' "$line"
    fi
done < <(git show "$target:$template")
