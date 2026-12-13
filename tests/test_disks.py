"""Disk selection regression tests. Never probe the machine's disks."""
import runpy
import unittest
from pathlib import Path
from unittest.mock import patch

disks = runpy.run_path(str(Path(__file__).resolve().parents[1] / "installer/eigindos-disks"))["disks"]


class DiskTests(unittest.TestCase):
    def scan(self, **fields):
        drive = {"name": "sda", "path": "/dev/sda", "size": 16 * 1024**3,
                 "type": "disk", "disk-seq": 1, "ro": False, **fields}
        with patch.dict(disks.__globals__, lsblk=lambda: [drive]):
            return disks()

    def test_contents(self):
        self.assertEqual(self.scan()[0]["contents"], "Empty")
        self.assertEqual(self.scan(fstype="ext4")[0]["contents"], "Linux")
        self.assertEqual(self.scan(fstype="crypto_LUKS")[0]["contents"], "Data")
        self.assertEqual(self.scan(pttype="gpt")[0]["contents"], "Data")

    def test_unavailable(self):
        for fields in ({"size": 2**31}, {"size": 16 * 1024**3 - 1}, {"ro": True},
                       {"mountpoints": ["/mnt/backup"]}, {"disk-seq": None},
                       {"children": [{"type": "part", "mountpoints": [None, "[SWAP]"]}]},
                       {"children": [{"type": "part", "children": [{"type": "crypt"}]}]}):
            with self.subTest(fields=fields):
                self.assertEqual(self.scan(**fields), [])

    def test_identity(self):
        original = self.scan()[0]["identity"]
        self.assertEqual(original, self.scan()[0]["identity"])
        for fields in ({"disk-seq": 2}, {"serial": "replacement"}, {"uuid": "new"}):
            self.assertNotEqual(original, self.scan(**fields)[0]["identity"])


if __name__ == "__main__":
    unittest.main()
