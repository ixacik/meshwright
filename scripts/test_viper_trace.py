"""Numerical generator regression. Requires NumPy and SciPy, writes no models."""

import json
import os
from pathlib import Path
import re
import subprocess
import sys
import textwrap
import unittest

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "examples"
CLI = os.environ.get("MESHWRIGHT_CLI") or ROOT / "mw"


def generate(*args):
    return subprocess.check_output(
        [sys.executable, "-B", EXAMPLES / "viper" / "design.py", *args], text=True)


class ViperTrace(unittest.TestCase):
    def test_trace(self):
        original = (EXAMPLES / "Viper.mesh").read_bytes()
        lamp = json.loads(generate("--explain", "RBrake2"))
        functions = {entry["name"] for entry in lamp["functions"]}
        self.assertTrue({"tail_lamp", "oval", "stern", "roll_tail"} <= functions)
        traced = generate("--trace", "-")
        self.assertTrue(original == (EXAMPLES / "Viper.mesh").read_bytes(),
                        "A read-only trace modified the original asset")
        self.assertIn(f'.source("{lamp["source"]}")', traced)
        plain = re.sub(r'\.source\("viper/design.py:\d+"\)', '', traced)
        self.assertTrue(plain.encode() == original, "Regenerated model differs beyond source annotations")
        # Standard input has no parent directory for relative includes.
        library = (EXAMPLES / "materials" / "automotive.mesh").read_text()
        expanded = traced.replace('    include "materials/automotive.mesh"', textwrap.indent(library, '    '))
        output = subprocess.check_output(
            [CLI, "check", "-", "--summary", "--strict"], text=True, input=expanded)
        self.assertTrue(json.loads(output)["ok"])


if __name__ == "__main__":
    unittest.main()
