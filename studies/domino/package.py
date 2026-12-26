#!/usr/bin/env python3
"""Deterministic source-only archive of the abstract domino study."""
from pathlib import Path
import hashlib
import io
import sys
import tarfile

ROOT = Path(__file__).resolve().parents[2]
FILES = (
    "crates/hg-analysis/src/domino_study.rs",
    "studies/domino/README.md",
    "studies/domino/acceptance.py",
    "studies/domino/main.rs",
    "studies/domino/package.py",
)


def package(output: Path) -> str:
    with tarfile.open(output, "w", format=tarfile.USTAR_FORMAT) as archive:
        for relative in FILES:
            data = (ROOT / relative).read_bytes()
            item = tarfile.TarInfo(relative)
            item.mode = 0o644
            item.size = len(data)
            item.mtime = item.uid = item.gid = 0
            archive.addfile(item, io.BytesIO(data))
    return hashlib.sha256(output.read_bytes()).hexdigest()


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: python3 studies/domino/package.py OUTPUT.tar")
    print(package(Path(sys.argv[1])))
