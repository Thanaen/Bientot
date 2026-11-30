#!/usr/bin/env python3
"""Prints the flatpak-builder sources that vendor every crate of Cargo.lock, for an offline build.

Usage: scripts/flatpak-cargo-sources.py [Cargo.lock] > packaging/linux/cargo-sources.json

The same shape as flatpak-builder-tools' flatpak-cargo-generator, with the standard library only:
each crate is its archive from crates.io, checked against the lock's checksum and unpacked into
cargo/vendor/<name>-<version>, beside the .cargo-checksum.json a directory source needs; then
cargo/config.toml points crates.io at that directory. The manifest sets CARGO_HOME to cargo/, so
`cargo --offline build --locked` finds every crate there. It fails on a source other than
crates.io, which an offline build could not fetch this way.
"""

import json
import sys
import tomllib

CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"

CONFIG = """[source.vendored-sources]
directory = "cargo/vendor"

[source.crates-io]
replace-with = "vendored-sources"
"""


def sources(lock: dict) -> list[dict]:
    entries = []
    for package in lock["package"]:
        source = package.get("source")
        if source is None:
            continue  # A member of the workspace, built from the checkout.
        name, version = package["name"], package["version"]
        if source != CRATES_IO:
            raise SystemExit(f"{name} {version} comes from {source}, not crates.io")
        dest = f"cargo/vendor/{name}-{version}"
        entries.append(
            {
                "type": "archive",
                "archive-type": "tar-gzip",
                "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
                "sha256": package["checksum"],
                "dest": dest,
            }
        )
        entries.append(
            {
                "type": "inline",
                "contents": json.dumps({"package": package["checksum"], "files": {}}),
                "dest": dest,
                "dest-filename": ".cargo-checksum.json",
            }
        )
    entries.append(
        {
            "type": "inline",
            "contents": CONFIG,
            "dest": "cargo",
            "dest-filename": "config.toml",
        }
    )
    return entries


def main() -> None:
    path = sys.argv[1] if len(sys.argv) > 1 else "Cargo.lock"
    with open(path, "rb") as file:
        lock = tomllib.load(file)
    json.dump(sources(lock), sys.stdout, indent=4)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
