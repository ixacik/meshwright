"""Offline material importer tests. Run with python3 -B scripts/test_materials.py."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import materials


class Packs(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.args = argparse.Namespace(command="import", name="cloth", output=self.root,
                                       orientation=90., tile=[0.35, 0.21], directx=False,
                                       path=self.root / "input.zip", source="fixture",
                                       author="Meshwright", license="test")
        self.image = (materials.ROOT / "examples/materials/plate.png").read_bytes()

    def archive(self, *channels):
        with zipfile.ZipFile(self.args.path, "w") as archive:
            for channel in channels:
                archive.writestr("nested/Cloth_1K-PNG_" + channel + ".png", self.image)
            archive.writestr("../escape.txt", b"never extract")

    def test_import(self):
        self.archive("Color", "NormalDX", "Roughness", "Metalness")
        report = materials.install(self.args)
        pack = Path(report["include"]).parent
        manifest = json.loads((pack / "manifest.json").read_text())
        self.assertEqual(manifest["normal_convention"], "DirectX")
        self.assertTrue(manifest["material"]["flip_green"])
        self.assertEqual(manifest["material"]["tile"], self.args.tile)
        self.assertEqual(manifest["channels"]["roughness"]["space"], "linear")
        self.assertEqual(manifest["channels"]["albedo"]["sha256"],
                         hashlib.sha256(self.image).hexdigest())
        self.assertFalse((self.root / "escape.txt").exists())
        with self.assertRaisesRegex(ValueError, "already exists"):
            materials.install(self.args)

    def test_http_and_pin(self):
        self.archive("Color", "NormalGL", "NormalDX", "Roughness")
        data = self.args.path.read_bytes()
        self.args.command = "fetch"
        self.args.asset = "Fabric087"
        self.args.resolution = "1"
        self.args.sha256 = "wrong"

        def response(request, timeout):
            self.assertEqual(request.full_url, "https://ambientcg.com/get?file=Fabric087_1K-PNG.zip")
            stream = io.BytesIO(data)
            stream.geturl = lambda: request.full_url
            return stream

        with patch.object(materials, "urlopen", response):
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                materials.install(self.args)
            self.args.sha256 = hashlib.sha256(data).hexdigest()
            report = materials.install(self.args)
        self.assertEqual(report["license"], "CC0-1.0")
        self.assertEqual(report["archive_sha256"], self.args.sha256)
        self.assertIn("flip_green=false", Path(report["include"]).read_text())

    def test_incomplete(self):
        self.archive("Color", "Roughness")
        with self.assertRaisesRegex(ValueError, "normal"):
            materials.install(self.args)
        self.assertFalse((self.root / "cloth").exists())


if __name__ == "__main__":
    unittest.main()
