"""Tests of build.py's manifest and pin steps. Standard library, no network.

Usage: python3 meta/legendary/test_build.py
"""

import hashlib
import json
import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import build  # noqa: E402

PATCH_SHA256 = hashlib.sha256(build.PATCH_FILE.read_bytes()).hexdigest()


class Requirements(unittest.TestCase):
    def test_linux_keeps_a_filelock_for_python_3_10(self):
        # The zipapp runs on the user's python3, and 4.2.0 needs Python 3.11
        text = build.REQUIREMENTS_FILES["Linux"].read_text(encoding="utf-8")
        version = re.search(r"(?m)^filelock==(\d+)\.(\d+)", text)
        self.assertLess(tuple(map(int, version.groups())), (4, 2))


class Folder(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        for name in build.ASSETS:
            (self.folder / name).write_bytes(name.encode())

    def names(self):
        return sorted(path.name for path in self.folder.iterdir())


class Manifest(Folder):
    def test_release_json_names_the_same_assets(self):
        self.assertEqual(list(build.load_release()["digests"]), list(build.ASSETS))

    def test_writes_the_sums_and_the_manifest(self):
        build.write_manifest(self.folder, {"GITHUB_RUN_ID": "123"})
        sums = (self.folder / "SHA256SUMS").read_text(encoding="utf-8")
        self.assertEqual(
            sums.splitlines(),
            [
                f"{hashlib.sha256(name.encode()).hexdigest()}  {name}"
                for name in build.ASSETS
            ],
        )
        manifest = json.loads((self.folder / "BUILD-MANIFEST.json").read_text())
        release = build.load_release()
        self.assertEqual(
            manifest,
            {
                "version": release["version"],
                "upstreamCommit": release["upstream"]["commit"],
                "patchSha256": PATCH_SHA256,
                "runId": "123",
            },
        )

    def test_a_local_run_has_no_run_id(self):
        build.write_manifest(self.folder, {})
        manifest = json.loads((self.folder / "BUILD-MANIFEST.json").read_text())
        self.assertIsNone(manifest["runId"])

    def assert_refused(self):
        before = self.names()
        with self.assertRaises(ValueError):
            build.write_manifest(self.folder, {})
        self.assertEqual(self.names(), before)

    def test_one_asset_missing(self):
        (self.folder / build.ASSETS[0]).unlink()
        self.assert_refused()

    def test_a_fifth_file(self):
        (self.folder / "legendary_something_else").write_bytes(b"x")
        self.assert_refused()


class Pin(Folder):
    def setUp(self):
        super().setUp()
        build.write_manifest(self.folder, {"GITHUB_RUN_ID": "123"})
        self.release = build.load_release()
        self.release["runId"] = None
        self.release["digests"] = {name: None for name in build.ASSETS}
        self.sums = (self.folder / "SHA256SUMS").read_text(encoding="utf-8")
        self.manifest = json.loads((self.folder / "BUILD-MANIFEST.json").read_text())

    def pin(self, sums=None, **changes):
        manifest = dict(self.manifest, **changes)
        return build.pinned_release(
            self.release,
            self.sums if sums is None else sums,
            json.dumps(manifest),
            PATCH_SHA256,
        )

    def test_fills_the_digests_and_the_run_id_only(self):
        pinned = self.pin()
        self.assertEqual(list(pinned), list(self.release))
        self.assertEqual(pinned["runId"], "123")
        self.assertEqual(
            pinned["digests"],
            {
                name: hashlib.sha256(name.encode()).hexdigest()
                for name in build.ASSETS
            },
        )
        self.assertEqual(list(pinned["digests"]), list(build.ASSETS))
        for key in self.release:
            if key not in ("runId", "digests"):
                self.assertEqual(pinned[key], self.release[key])
        self.assertIsNone(self.release["runId"])  # the input is not changed

    def test_refusals(self):
        lines = self.sums.splitlines()
        cases = {
            "a malformed line": dict(sums=self.sums + "not a digest line\n"),
            "one space": dict(sums=self.sums.replace("  ", " ", 1)),
            "a missing asset": dict(sums="\n".join(lines[1:]) + "\n"),
            "an unknown asset": dict(sums=self.sums + f"{'0' * 64}  legendary_other\n"),
            "a doubled asset": dict(sums=self.sums + lines[0] + "\n"),
            "no run id": dict(runId=None),
            "another version": dict(version="v1.2.0-gamelib.2"),
            "another commit": dict(upstreamCommit="0" * 40),
            "another patch": dict(patchSha256="0" * 64),
        }
        for name, arguments in cases.items():
            with self.subTest(name):
                with self.assertRaises(ValueError):
                    self.pin(**arguments)


if __name__ == "__main__":
    unittest.main()
