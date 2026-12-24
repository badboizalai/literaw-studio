"""Offline self-check: python3 -m unittest discover -s tools/fetch-testdata"""

import hashlib
import io
import tarfile
import tempfile
import unittest
from pathlib import Path

from lens_set import DB_DIR, entries, fetch_db


class LensSetTest(unittest.TestCase):
    def test_every_entry_is_cc0_from_pixls(self):
        rows = entries()
        self.assertGreaterEqual(len(rows), 100)
        self.assertEqual(len({r["path"] for r in rows}), len(rows))
        for r in rows:
            self.assertEqual(r["license"], "CC0-1.0")
            self.assertTrue(r["url"].startswith("https://raw.pixls.us/getfile.php/"))
            self.assertRegex(r["path"], r"^[0-9a-f]{64}\.[A-Z0-9]{3}$")

    def test_db_extracts_only_xml_data_and_checks_hash(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            archive = tmp / "db.tar.gz"
            with tarfile.open(archive, "w:gz") as tar:
                for name in ("x/data/db/a.xml", "x/libs/lens.cpp", "x/data/db/../../../b.xml"):
                    info = tarfile.TarInfo(name)
                    info.size = 2
                    tar.addfile(info, io.BytesIO(b"<>"))
            digest = hashlib.sha256(archive.read_bytes()).hexdigest()
            with self.assertRaises(ValueError):
                fetch_db(tmp / "bad", archive.as_uri(), "0" * 64)
            self.assertFalse((tmp / "bad").exists())
            fetch_db(tmp / "out", archive.as_uri(), digest)
            files = {p.name for p in (tmp / "out").rglob("*") if p.is_file()}
            self.assertEqual(files, {"a.xml", ".complete"})
            self.assertTrue((tmp / "out" / DB_DIR / "a.xml").is_file())


if __name__ == "__main__":
    unittest.main()
