#!/usr/bin/env python3
"""Independent isolated source and native CLI acceptance for finite mathematics."""
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[2]
EXPECTED = {
    "crates/hg-analysis/src/domino_study.rs",
    "studies/domino/README.md",
    "studies/domino/acceptance.py",
    "studies/domino/main.rs",
    "studies/domino/package.py",
}


def run(args, cwd, input_text=None):
    result = subprocess.run(args, cwd=cwd, input=input_text, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError(f"{args}: {result.stderr}\n{result.stdout}")
    return result.stdout


with tempfile.TemporaryDirectory() as directory:
    dest = Path(directory)
    archives = [dest / f"source-{n}.tar" for n in range(3)]
    for file in archives[:2]:
        run([sys.executable, "studies/domino/package.py", str(file)], ROOT)
    assert archives[0].read_bytes() == archives[1].read_bytes()
    child = dest / "relocated"
    with tarfile.open(archives[0], "r:") as archive:
        assert set(archive.getnames()) == EXPECTED
        for name in EXPECTED:
            content = archive.extractfile(name).read()
            assert content == (ROOT / name).read_bytes()
            target = child / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(content)
    run([sys.executable, "studies/domino/package.py", str(archives[2])], child)
    assert archives[0].read_bytes() == archives[2].read_bytes()
    cli, native = dest / "domino-study", dest / "domino-tests"
    run(["rustc", "--edition=2021", "-O", "studies/domino/main.rs", "-o", str(cli)], child)
    run(["rustc", "--edition=2021", "--test", "-O",
         "crates/hg-analysis/src/domino_study.rs", "-o", str(native)], child)
    tests = run([str(native)], dest)
    assert "domino_detached_hard_rank_and_tampering" in tests
    assert "domino_rank_unrank_matches_every_literal_4_by_3_cover" in tests
    board = "4 3\n0\n0\n0\n"
    proof = dest / "proof.txt"
    proof.write_text(run([str(cli), "rank", "10"], dest, board))
    assert "count 11\n" in proof.read_text()
    assert run([str(cli), "verify", str(proof), "100000"], dest, board).startswith("VERIFIED ")
    unknown = subprocess.run([str(cli), "verify", str(proof), "0"], cwd=dest, input=board,
                             text=True, capture_output=True)
    assert unknown.returncode != 0 and unknown.stderr.startswith("UNKNOWN ")
    support = run([str(cli), "support"], dest, "4 1\n0\n")
    assert support.splitlines() == ["DOMINO-SUPPORT 1", "total 1",
                                     "0 0 0 1 1", "0 1 0 2 0", "0 2 0 3 1"]
    print("DOMINO ISOLATED SOURCE: identical archive, relocated native suite and CLI passed")
