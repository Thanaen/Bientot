#!/usr/bin/env bash
# Writes the files of the app's Flathub repository (github.com/flathub/dev.bientot.Bientot) for a
# release tag, into <output-dir>:
#
#   dev.bientot.Bientot.yml           packaging/linux/dev.bientot.Bientot.yml as of the tag, built
#                                     from the tag's commit instead of the checkout, with the
#                                     release's version and date
#   cargo-sources.json                scripts/flatpak-cargo-sources.py on the tag's Cargo.lock
#   dev.bientot.Bientot.metainfo.xml  scripts/linux-metainfo.sh at the tag, which the build installs
#                                     in place of the checkout's, whose <releases/> is empty
#
# The `Flathub` workflow (.github/workflows/flathub.yml) opens the pull request that carries them;
# docs/flathub-release.md describes the procedure.
#
#   scripts/flathub-manifest.sh <tag> <output-dir>
set -euo pipefail

tag=${1:?usage: flathub-manifest.sh <tag> <output-dir>}
output=${2:?usage: flathub-manifest.sh <tag> <output-dir>}
root=$(cd "$(dirname "$0")/.." && pwd)
manifest=packaging/linux/dev.bientot.Bientot.yml

fail() {
    echo "flathub-manifest.sh: $*" >&2
    exit 1
}
[[ $tag =~ ^v([0-9]+\.[0-9]+\.[0-9]+)$ ]] || fail "$tag is not a release tag (v<major>.<minor>.<n>)"
version=${BASH_REMATCH[1]}
commit=$(git -C "$root" rev-parse --verify --quiet "$tag^{commit}") || fail "no tag $tag"
git -C "$root" cat-file -e "$commit:$manifest" 2>/dev/null || fail "$tag has no $manifest"
# « Publiée le » in Paramètres: the day of the commit, as release-direct.sh sets it.
released=$(git -C "$root" log -1 --format=%cs "$commit")
[[ ! -e $output || -z $(ls -A "$output") ]] || fail "$output is not empty"
mkdir -p "$output"

git -C "$root" show "$commit:$manifest" |
    python3 -I -c '
import sys

tag, commit, version, released = sys.argv[1:]
text = sys.stdin.read()

# The header speaks of the checkout; the copy says where it comes from.
header, sep, body = text.partition("id: dev.bientot.Bientot\n")
if not sep or any(line and not line.startswith("#") for line in header.splitlines()):
    sys.exit("the manifest no longer starts with comments, then its id")
text = (
    "# Written by scripts/flathub-manifest.sh from " + tag + " of https://github.com/Thanaen/Bientot.\n"
    "# Change the manifest there: the next release replaces this copy.\n" + sep + body
)

def replace(old, new):
    global text
    if text.count(old) != 1:
        sys.exit("the manifest no longer has, once: " + old.strip().splitlines()[0])
    text = text.replace(old, new)

# The release commit instead of the checkout, then the metainfo with its releases over the
# checkout one, before the crates.
replace(
    """      - type: dir
        path: ../..
        skip:
          - .git
          - target
          - services
      - cargo-sources.json
""",
    f"""      - type: git
        url: https://github.com/Thanaen/Bientot.git
        tag: {tag}
        commit: {commit}
      - type: file
        path: dev.bientot.Bientot.metainfo.xml
        dest: packaging/linux
      - cargo-sources.json
""",
)
# The version and date Paramètres shows, as in the direct release (scripts/release-direct.sh).
replace(
    """        CARGO_NET_OFFLINE: \x27true\x27
""",
    f"""        CARGO_NET_OFFLINE: \x27true\x27
        BIENTOT_VERSION: \x27{version}\x27
        BIENTOT_RELEASE_DATE: \x27{released}\x27
""",
)
sys.stdout.write(text)
' "$tag" "$commit" "$version" "$released" > "$output/dev.bientot.Bientot.yml"

git -C "$root" show "$commit:Cargo.lock" > "$output/Cargo.lock"
python3 -I "$root/scripts/flatpak-cargo-sources.py" "$output/Cargo.lock" > "$output/cargo-sources.json"
rm "$output/Cargo.lock"
(cd "$root" && scripts/linux-metainfo.sh "$commit") > "$output/dev.bientot.Bientot.metainfo.xml"
ls -l "$output"
