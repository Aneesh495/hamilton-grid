"""Run the release workflow's checksum line against detached package fixtures."""
import subprocess
import tempfile
import unittest
from pathlib import Path

WORKFLOW = Path(__file__).resolve().parents[1] / ".github" / "workflows" / "release.yml"


class ReleaseChecksums(unittest.TestCase):
    def test_manifest_verifies_and_excludes_itself(self):
        command, = (
            line.strip() for line in WORKFLOW.read_text().splitlines()
            if "cd dist_pkg" in line and "SHA256SUMS-" in line
        )
        for label in ("linux-x86_64", "macos-arm64"):
            with self.subTest(label=label), tempfile.TemporaryDirectory() as temp:
                distribution = Path(temp) / "dist_pkg"
                distribution.mkdir()
                assets = {
                    f"hamilton-grid-{label}", f"hamilton-grid-web-{label}.tar.gz",
                    f"cycle_test_{label}.json", f"adversarial_{label}.json",
                    f"golden_vectors_{label}.json",
                }
                for name in assets:
                    (distribution / name).write_text(f"fixture for {name}\n")
                cmd = command.replace("${{ matrix.target_label }}", label)
                result = subprocess.run(["bash", "-ec", cmd], cwd=temp, capture_output=True, text=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                name = f"SHA256SUMS-{label}.txt"
                recorded = {line.split(maxsplit=1)[1] for line in (distribution / name).read_text().splitlines()}
                self.assertEqual(recorded, assets)
                check = ["shasum", "-a", "256", "-c", name]
                result = subprocess.run(check, cwd=distribution, capture_output=True, text=True)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                (distribution / sorted(assets)[0]).write_text("damaged\n")
                result = subprocess.run(check, cwd=distribution, capture_output=True, text=True)
                self.assertNotEqual(result.returncode, 0)
