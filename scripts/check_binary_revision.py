#!/usr/bin/env python3
"""Check the installed doctor command without trusting its working directory."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile


def main():
    binary = Path(sys.argv[1]).resolve(strict=True)
    expected = sys.argv[2]
    with tempfile.TemporaryDirectory() as root:
        empty = Path(root) / "empty"
        unrelated = Path(root) / "different"
        empty.mkdir()
        unrelated.mkdir()
        subprocess.run(["git", "init", "-q"], cwd=unrelated, check=True)
        subprocess.run(
            ["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
             "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "Fixture"],
            cwd=unrelated, check=True,
        )
        for cwd in (unrelated, empty):
            output = subprocess.check_output([binary, "doctor"], cwd=cwd, text=True)
            revision = json.loads(output)["hardware"]["git_commit_sha"]
            if revision != expected:
                raise SystemExit(f"{cwd.name}: expected build revision {expected}, got {revision}")
    print(f"doctor reports {expected} in unrelated Git and non-Git directories")


if __name__ == "__main__":
    main()
