#!/usr/bin/env python3
"""Generate cargo-sources.json for an offline Flatpak (Flathub) build.

Usage: cargo-sources.py [Cargo.lock] [OUTPUT]
Defaults: the repository's Cargo.lock -> packaging/flatpak/cargo-sources.json

Flathub builds have no network access, so every crate must be a
flatpak-builder source. For each crates.io package in Cargo.lock this emits:

- the .crate archive from static.crates.io, pinned by the SHA-256 that
  Cargo.lock already records, unpacked into cargo/vendor/<name>-<version>;
- the .cargo-checksum.json Cargo expects in a vendored crate;

and finally a cargo/config.toml that points crates.io at the vendor
directory. Set CARGO_HOME to <build dir>/cargo in the manifest.

Standard library only. Re-run whenever Cargo.lock changes (CI checks this).
Only crates.io dependencies are supported; it fails loudly on anything else.
"""

import json
import pathlib
import sys
import tomllib

REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
CARGO_CONFIG = """[source.vendored-sources]
directory = "cargo/vendor"

[source.crates-io]
replace-with = "vendored-sources"
"""


def main() -> None:
    root = pathlib.Path(__file__).resolve().parents[2]
    lock_path = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else root / "Cargo.lock"
    out_path = (
        pathlib.Path(sys.argv[2])
        if len(sys.argv) > 2
        else root / "packaging" / "flatpak" / "cargo-sources.json"
    )
    lock = tomllib.loads(lock_path.read_text())

    sources = []
    for pkg in sorted(lock["package"], key=lambda p: (p["name"], p["version"])):
        source = pkg.get("source")
        if source is None:
            continue  # workspace member
        if source != REGISTRY:
            sys.exit(f"unsupported source for {pkg['name']}: {source}")
        name, version, checksum = pkg["name"], pkg["version"], pkg["checksum"]
        dest = f"cargo/vendor/{name}-{version}"
        sources.append(
            {
                "type": "archive",
                "archive-type": "tar-gzip",
                "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
                "sha256": checksum,
                "dest": dest,
            }
        )
        sources.append(
            {
                "type": "inline",
                "contents": json.dumps({"package": checksum, "files": {}}),
                "dest": dest,
                "dest-filename": ".cargo-checksum.json",
            }
        )
    sources.append(
        {
            "type": "inline",
            "contents": CARGO_CONFIG,
            "dest": "cargo",
            "dest-filename": "config.toml",
        }
    )
    out_path.write_text(json.dumps(sources, indent=4) + "\n")
    print(f"wrote {out_path}: {(len(sources) - 1) // 2} crates")


if __name__ == "__main__":
    main()
