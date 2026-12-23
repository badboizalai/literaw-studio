"""Offline self-check: python3 -m unittest discover -s tools/fetch-testdata"""

import hashlib
import tempfile
import unittest
from pathlib import Path

from fetch import fetch


class FetchTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.source = self.root / "source.raw"
        self.source.write_bytes(b"raw bytes")

    def run_fetch(self, path="a/b.raw", digest=None, license_id="CC0-1.0"):
        digest = digest or hashlib.sha256(b"raw bytes").hexdigest()
        manifest = self.root / "manifest.toml"
        manifest.write_text(
            f'[[file]]\npath = "{path}"\nurl = "{self.source.as_uri()}"\n'
            f'sha256 = "{digest}"\nlicense = "{license_id}"\n',
            "utf-8",
        )
        fetch(self.root / "out", manifest)

    def test_downloads_and_verifies(self):
        self.run_fetch()
        self.assertEqual((self.root / "out/a/b.raw").read_bytes(), b"raw bytes")

    def test_rejects_bad_hash_license_path_and_empty_manifest(self):
        for kwargs in ({"digest": "0" * 64}, {"license_id": "CC-BY-NC-4.0"}, {"path": "../x"}):
            with self.subTest(kwargs), self.assertRaises(ValueError):
                self.run_fetch(**kwargs)
        self.assertEqual([p for p in (self.root / "out").rglob("*") if p.is_file()], [])
        empty = self.root / "empty.toml"
        empty.write_text("", "utf-8")
        with self.assertRaises(ValueError):
            fetch(self.root / "out", empty)


if __name__ == "__main__":
    unittest.main()
