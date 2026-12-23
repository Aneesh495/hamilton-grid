#!/usr/bin/env python3
"""Reject missing or unchecked files before generating platform checksums."""
import argparse
from pathlib import Path
import sys


def verify_assets(root: Path, label: str):
    expected = {
        f"hamilton-grid-{label}", f"hamilton-grid-web-{label}.tar.gz",
        f"cycle_test_{label}.json", f"adversarial_{label}.json",
        f"golden_vectors_{label}.json",
    }
    if {path.name for path in root.iterdir()} != expected:
        raise ValueError("release staging inventory differs from planned assets")
    for name in sorted(expected):
        path = root / name
        if path.is_symlink() or not path.is_file() or path.stat().st_size == 0:
            raise ValueError(f"asset must be a nonempty regular file: {name}")
    if not (root / f"hamilton-grid-{label}").stat().st_mode & 0o111:
        raise ValueError("platform binary must be executable")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("label", choices=("linux-x86_64", "macos-arm64"))
    args = parser.parse_args()
    try:
        verify_assets(args.directory, args.label)
    except (ValueError, OSError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
