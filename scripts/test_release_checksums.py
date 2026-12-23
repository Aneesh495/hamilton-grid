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

    def test_package_preflight_blocks_stale_and_empty_assets(self):
        workflow = WORKFLOW.read_text()
        preflight, = (line.strip() for line in workflow.splitlines()
                      if "python3 scripts/check_release_assets.py" in line)
        checkout = WORKFLOW.parents[2]
        label = "linux-x86_64"
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            names = [f"hamilton-grid-{label}", f"hamilton-grid-web-{label}.tar.gz",
                     f"cycle_test_{label}.json", f"adversarial_{label}.json",
                     f"golden_vectors_{label}.json"]
            for name in names:
                (root / name).write_text("fixture")
            (root / names[0]).chmod(0o755)
            def run():
                cmd = preflight.replace("dist_pkg", str(root)).replace("${{ matrix.target_label }}", label)
                return subprocess.run(["bash", "-ec", cmd], cwd=checkout, capture_output=True, text=True)
            self.assertEqual(run().returncode, 0)
            extra = root / "stale-binary"
            extra.write_text("not in checksums")
            self.assertNotEqual(run().returncode, 0)
            extra.unlink()
            (root / names[1]).write_bytes(b"")
            self.assertNotEqual(run().returncode, 0)
            (root / names[1]).write_text("fixture")
            (root / names[0]).chmod(0o644)
            self.assertNotEqual(run().returncode, 0)
            (root / names[0]).chmod(0o755)
            (root / names[2]).unlink()
            self.assertNotEqual(run().returncode, 0)
            (root / names[2]).symlink_to(root / names[3])
            self.assertNotEqual(run().returncode, 0)
