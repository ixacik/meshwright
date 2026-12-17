"""Optional part provenance for the numerical Viper generator."""

import argparse
from io import StringIO
import json
from pathlib import Path
import sys
import tempfile


class Document(StringIO):
    def __init__(self, source):
        super().__init__()
        self.source = source
        parser = argparse.ArgumentParser(description="Generate the Viper. No arguments rebuilds examples/Viper.mesh.")
        options = parser.add_mutually_exclusive_group()
        options.add_argument("--trace", metavar="FILE", help="Separate traced .mesh in examples/ or - for stdout")
        options.add_argument("--explain", metavar="PART", help="Print one part's generator calls without saving a model")
        self.opts = parser.parse_args()
        self.parts = {}
        self.calls = {}
        self.stack = []
        self.previous = sys.getprofile()
        if self.opts.trace or self.opts.explain:
            sys.setprofile(self._observe)

    def _observe(self, frame, event, arg):
        code = frame.f_code
        if code.co_filename != self.source or event not in ("call", "return"):
            return
        name = code.co_name
        # Scope the trace to actual shape generation. Deduplicate thousands of
        # evaluations of the same sampled function at the same call site.
        if name in {"box", "cyl", "ring", "strip", "panel", "tube", "part"}:
            if event == "return":
                self.stack.pop()
                return
            if not self.stack:
                self.calls.clear()
            self.stack.append(frame.f_back.f_lineno)
        if self.stack and event == "call" and name not in {
                "fmt", "mm", "args", "lin", "line", "g", "sat", "ease", "mix", "P",
                "part", "<listcomp>", "<genexpr>"}:
            self.calls[(name, code.co_firstlineno, frame.f_back.f_lineno)] = None

    def link(self, name):
        if not self.stack or (self.opts.explain and name != self.opts.explain):
            return ""
        source = f"viper/design.py:{self.stack[0]}"
        self.parts[name] = dict(part=name, source=source, functions=[
            dict(name=fn, definition=f"viper/design.py:{line}", call=f"viper/design.py:{call}")
            for fn, line, call in self.calls
        ])
        return f'.source("{source}")'

    def save(self, root):
        if self.opts.trace or self.opts.explain:
            sys.setprofile(self.previous)
        if self.opts.explain:
            if self.opts.explain not in self.parts:
                raise SystemExit(f"No Python-generated part {self.opts.explain!r}. Native wheel components use .mesh provenance.")
            print(json.dumps(self.parts[self.opts.explain], indent=2))
            return
        if self.opts.trace == "-":
            sys.stdout.write(self.getvalue())
            return
        target = root / "Viper.mesh"
        if self.opts.trace:
            dest = Path(self.opts.trace).resolve()
            if dest.parent != root or dest.suffix != ".mesh" or dest.name.lower() == "viper.mesh":
                raise SystemExit("Use a separate .mesh path in examples/ so relative includes still resolve.")
            if dest.exists() and not dest.with_suffix(".trace.json").is_file():
                raise SystemExit("Use a new path or a previous traced output with its sidecar.")
            target = dest
            _publish(target.with_suffix(".trace.json"), json.dumps(self.parts, indent=2))
        _publish(target, self.getvalue())


def _publish(target, text):
    with tempfile.NamedTemporaryFile("w", dir=target.parent, encoding="utf-8", delete=False) as temp:
        path = Path(temp.name)
        try:
            temp.write(text)
            temp.close()
            path.replace(target)
        finally:
            path.unlink(missing_ok=True)
