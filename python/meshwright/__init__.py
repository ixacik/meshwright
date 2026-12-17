"""Small Python front end for the Meshwright compiler. Requires Python 3.9+."""

import inspect
import json
import math
import os
import re
import subprocess
import tempfile
from decimal import Decimal
from functools import partial
from pathlib import Path

mm = 0.001
cm = 0.01
_SHAPES = frozenset("""
    box cylinder ring ellipsoid revolve loft plate patch network_surface surface
    bridge profile_loft profile_sweep blend sdf panel extrude sweep pipe parametric print_on
""".split())
_ANCHORS = frozenset("origin center top bottom left right front back rear start end".split())
_CLI = Path(__file__).resolve().parents[2] / "mw"


class MeshError(RuntimeError):
    """The Rust compiler rejected the model or the command."""

    def __init__(self, report):
        self.report = report
        super().__init__(report.get("error", str(report)))


def _identifier(name):
    if not isinstance(name, str) or not re.fullmatch(r"[a-zA-Z_][a-zA-Z_0-9]*", name):
        raise ValueError(f"Invalid Meshwright identifier {name!r}")
    return name


class _Expr:
    def __init__(self, text):
        self.text = text

    def __bool__(self):
        raise TypeError("Symbolic .mesh expressions cannot be Python conditions")

    def __add__(self, rhs):
        return _Expr(f"({self.text}+{_value(rhs)})")

    def __radd__(self, lhs):
        return _Expr(f"({_value(lhs)}+{self.text})")

    def __sub__(self, rhs):
        return _Expr(f"({self.text}-{_value(rhs)})")

    def __rsub__(self, lhs):
        return _Expr(f"({_value(lhs)}-{self.text})")

    def __mul__(self, rhs):
        return _Expr(f"({self.text}*{_value(rhs)})")

    def __rmul__(self, lhs):
        return _Expr(f"({_value(lhs)}*{self.text})")

    def __truediv__(self, rhs):
        return _Expr(f"({self.text}/{_value(rhs)})")

    def __rtruediv__(self, lhs):
        return _Expr(f"({_value(lhs)}/{self.text})")

    def __pow__(self, exponent):
        return expr("pow", self, exponent)

    def __neg__(self):
        return _Expr(f"(-{self.text})")

    def __abs__(self):
        return expr("abs", self)

    def __getitem__(self, index):
        return _Expr(f"{self.text}[{_value(index)}]")


def _value(value):
    if isinstance(value, _Expr):
        return value.text
    if isinstance(value, (tuple, list)):
        return "[" + ",".join(_value(v) for v in value) + "]"
    if isinstance(value, float):
        if not math.isfinite(value):
            raise ValueError("Non-finite number in model")
        # Meshwright's lexer accepts decimal notation without exponents.
        return format(Decimal(str(value)), "f")
    if isinstance(value, Path):
        value = str(value)
    if isinstance(value, (str, bool, int)):
        return json.dumps(value, ensure_ascii=False)
    raise TypeError(f"Unsupported Meshwright value {type(value).__name__}")


def _call(op, args, kwargs):
    values = [_value(v) for v in args]
    values.extend(f"{_identifier(k)}={_value(v)}" for k, v in kwargs.items())
    return f"{_identifier(op)}({','.join(values)})"


def expr(op, *args, **kwargs):
    """Build a native value expression, e.g. expr("rounded_rect", w, d, r)."""
    return _Expr(_call(op, args, kwargs))


class Function(_Expr):
    """A native function captured once, evaluated in Rust at each sample."""

    def __call__(self, *args, **kwargs):
        return expr(self.text, *args, **kwargs)

    def grid(self, nu, nv, *args):
        return expr("grid_sample", self, nu, nv, *args)

    def fair_grid(self, u_seed, v_seed, tolerance, turn, *args):
        return expr("fair_grid", self, u_seed, v_seed, tolerance, turn, *args)

    def fair_sample(self, seed, tolerance, turn, *args):
        return expr("fair_sample", self, seed, tolerance, turn, *args)

    def sample(self, start, end, steps, *args, closed=False):
        return expr("path_sample" if closed else "sample", self, start, end, steps, *args)


class _Declaration(_Expr):
    def __init__(self, name, definition):
        super().__init__(name)
        self.definition = definition

    def __str__(self):
        return f"{self.text} = {self.definition}"


class Material(_Declaration):
    def mask(self, *args, **kwargs):
        self.definition += "." + _call("mask", args, kwargs)
        return self


class Part(_Declaration):
    """A named .mesh part. Chain DSL modifiers and pass handles as references."""

    def anchor(self, name, *args):
        suffix = _call(name, args, {}) if args else _identifier(name)
        return _Expr(f"{self.text}.{suffix}")

    def __getitem__(self, index):
        if type(index) is not int or index < 0:
            raise ValueError("Expected a nonnegative radial copy index")
        return _Copy(f"{self.text}[{index}]")

    def __getattr__(self, name):
        if name in _ANCHORS:
            return self.anchor(name)
        if name in ("side", "surface", "edge"):
            return partial(self.anchor, name)
        if name.startswith("_"):
            raise AttributeError(name)
        return partial(self._modify, name)

    def _modify(self, op, *args, **kwargs):
        self.definition += "." + _call(op, args, kwargs)
        return self


class _Copy(_Expr):
    anchor = Part.anchor

    def __getattr__(self, name):
        if name in _ANCHORS:
            return self.anchor(name)
        if name in ("side", "surface", "edge"):
            return partial(self.anchor, name)
        raise AttributeError(name)


class Asset:
    """Collect a .mesh module and run the project's Rust CLI on demand."""

    def __init__(self, name, *, cli=None, capture_source=False, **settings):
        self.name = _identifier(name)
        self.cli = os.fspath(cli or os.environ.get("MESHWRIGHT_CLI") or _CLI)
        self._lines = []
        self._names = set()
        self._path = None
        self._saved = None
        self.capture_source = capture_source
        for key, value in settings.items():
            self.let(key, value)

    def _reserve(self, name):
        _identifier(name)
        if name in self._names:
            raise ValueError(f"Duplicate name {name}")
        self._names.add(name)

    def _add(self, kind, name, definition):
        self._reserve(name)
        item = kind(name, definition)
        self._lines.append(item)
        return item

    def let(self, name, value):
        return self._add(_Declaration, name, _value(value))

    def update(self, **values):
        """Change named controls together. Existing symbolic consumers keep their references."""
        controls = {item.text: item for item in self._lines if type(item) is _Declaration}
        unknown = values.keys() - controls.keys()
        if unknown:
            raise ValueError(f"Unknown control {sorted(unknown)[0]}")
        encoded = {name: _value(value) for name, value in values.items()}
        for name, definition in encoded.items():
            controls[name].definition = definition

    def include(self, path):
        self._lines.append("include " + _value(os.fspath(path)))

    def material(self, name, *args, **kwargs):
        return self._add(Material, name, _call("material", args, kwargs))

    def part(self, shape, name, *args, **kwargs):
        """Use any shape or included component by its DSL name."""
        part = self._add(Part, name, _call(shape, args, kwargs))
        if self.capture_source and shape in _SHAPES:
            frame = inspect.currentframe().f_back
            part.source(f"{frame.f_code.co_filename}:{frame.f_lineno}")
        return part

    @staticmethod
    def _parameters(func):
        params = inspect.signature(func).parameters.values()
        if any(p.kind != p.POSITIONAL_OR_KEYWORD or p.default is not p.empty for p in params):
            raise TypeError("Use simple positional parameters without defaults")
        return [_Expr(_identifier(p.name)) for p in params]

    def function(self, func):
        """Trace a Python expression over symbolic arguments to a native fn."""
        name = _identifier(func.__name__)
        args = self._parameters(func)
        body = _value(func(*args))
        self._reserve(name)
        self._lines.append(f"fn {_call(name, args, {})} = {body}")
        return Function(name)

    def component(self, func):
        """Declare a reusable assembly. The first argument receives a local builder."""
        name = _identifier(func.__name__)
        args = self._parameters(func)
        if not args:
            raise TypeError("A component requires a local builder as first parameter")
        local = Asset(name, cli=self.cli, capture_source=self.capture_source)
        if func(local, *args[1:]) is not None or not local._lines:
            raise ValueError("A component must add parts to the local builder and return None")
        self._reserve(name)
        body = "".join(f"\n        {line}" for line in local._lines)
        self._lines.append(f"component {_call(name, args[1:], {})}:{body}")
        return partial(self.part, name)

    def __getattr__(self, name):
        if name in _SHAPES:
            return partial(self.part, name)
        raise AttributeError(name)

    def constraint(self, start, end, **kwargs):
        self._lines.append(_call("check", [start, end], kwargs))

    def source(self):
        return f"asset {self.name}:\n" + "".join(f"    {x}\n" for x in self._lines)

    def save(self, path):
        """Atomically publish a snapshot. Later builds use this file and its folder."""
        path = Path(path).absolute()
        text = self.source()
        with tempfile.NamedTemporaryFile("w", dir=path.parent, encoding="utf-8",
                                         delete=False) as temp:
            try:
                temp.write(text)
                temp.close()
                os.replace(temp.name, path)
            except BaseException:
                Path(temp.name).unlink(missing_ok=True)
                raise
        self._path = path
        self._saved = text
        return path

    def _snapshot(self):
        text = self.source()
        if self._path is not None:
            if self._saved != text or self._path.read_text(encoding="utf-8") != text:
                raise RuntimeError("Model or source changed since save. Reconcile and save again.")
            return None
        return text

    def _saved_path(self):
        if self._snapshot() is not None:
            raise RuntimeError("Save the model before starting a persistent session or Blender export")
        return self._path

    def session(self):
        return Session(self._saved_path(), cli=self.cli)

    def blender(self, output=None, **options):
        """Compile this saved model into an editable, packed Blender scene."""
        from .blender import export
        return export(self._saved_path(), output, cli=self.cli, **options)

    def _run(self, command, *args):
        text = self._snapshot()
        proc = subprocess.run([self.cli, command, str(self._path or "-"), *map(str, args)],
                              input=text, capture_output=True, encoding="utf-8")
        # Strict checks put the structured fit report on stdout even on failure.
        stream = proc.stdout or proc.stderr
        try:
            report = json.loads(stream.strip().splitlines()[-1])
        except (IndexError, ValueError):
            raise MeshError({"error": stream.strip() or "Missing compiler output"}) from None
        if proc.returncode:
            raise MeshError(report)
        return report

    def check(self, *, lod=0, summary=False, strict=False):
        flags = ["--summary"] if summary or strict else []
        if strict:
            flags.append("--strict")
        return self._run("check", *flags, "--lod", lod)

    def audit(self, *, lod=0):
        return self._run("inspect", "--audit", "--lod", lod)

    def review(self, output=None, *, lod=0):
        return self._run("review", "--visual", *([] if output is None else [output]), "--lod", lod)

    def studio(self, output=None, *, preset="product", width=None, samples=None, angle=None,
               view=None, hdr=None, aperture=None, transparent=False, lod=0):
        args = [] if output is None else [output]
        args.extend(["--studio", preset])
        for key, value in [("width", width), ("samples", samples), ("view", view),
                           ("hdr", hdr), ("aperture", aperture)]:
            if value is not None:
                args.extend(["--" + key, value])
        if angle is not None:
            azimuth, elevation = angle
            args.extend(["--angle", azimuth, elevation])
        if transparent:
            args.append("--transparent")
        return self._run("render", *args, "--lod", lod)

    def inspect(self, anchor=None, *, lod=0):
        keys = [] if anchor is None else [_value(anchor) if isinstance(anchor, _Expr) else anchor]
        return self._run("inspect", *keys, "--lod", lod)

    def render(self, output, *, azimuth=33, elevation=19, width=900, mode="beauty",
               part=None, view=None, lod=0):
        camera = ["--view", view] if view is not None else [azimuth, elevation, width]
        target = [] if part is None else [part.text if isinstance(part, _Expr) else part]
        return self._run("render", output, *camera, mode, *target, "--lod", lod)

    def build(self, output=None, *, summary=False, strict=False, all_lods=False, texture_lod=False):
        args = [] if output is None else [output]
        if summary:
            args.append("--summary")
        if strict:
            args.append("--strict")
        if all_lods:
            args.append("--all-lods")
        if texture_lod:
            args.append("--texture-lod")
        return self._run("build", *args)


class Session:
    """One revisioned agent process. Use as a context manager for deterministic cleanup."""

    def __init__(self, source, *, cli=None):
        self.source = Path(source).absolute()
        self.revision = 0
        self._process = subprocess.Popen(
            [cli or os.environ.get("MESHWRIGHT_CLI") or _CLI, "agent", self.source],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8")
        try:
            self.initial = self.reload()
        except BaseException:
            self.close()
            raise

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def close(self):
        process = self._process
        if not process.stdin.closed:
            try:
                process.stdin.close()
            except BrokenPipeError:
                pass
        process.stdout.close()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()

    def request(self, op, **args):
        """Issue one agent request against the last successful reload."""
        payload = {"op": op, "revision": self.revision, **args}
        process = self._process
        if process.stdin.closed:
            raise RuntimeError("Agent session is closed")
        encoded = json.dumps(payload, allow_nan=False, default=self._encode)
        try:
            print(encoded, file=process.stdin, flush=True)
            reply = process.stdout.readline()
        except BrokenPipeError:
            reply = ""
        if not reply:
            raise MeshError({"error": "Meshwright agent closed without replying"})
        result = json.loads(reply)
        if "error" in result:
            raise MeshError(result)
        self.revision = result["revision"]
        return result

    @staticmethod
    def _encode(value):
        if isinstance(value, _Expr):
            return value.text
        return os.fspath(value)

    def reload(self, *, compact=True, lod=None):
        return self.request("reload", compact=compact, lod=lod)

    def batch(self, *requests):
        return self.request("batch", requests=requests)["results"]

    def inspect(self, part=None, **options):
        return self.request("inspect", part=part, **options)

    def pick(self, x, y, **options):
        return self.request("pick", x=x, y=y, **options)

    def render(self, views, out, *, mode=None, **options):
        if mode is not None:
            options["pass"] = mode
        return self.request("render", views=views, out=out, **options)

    def feedback(self, **options):
        return self.request("feedback", **options)

    def review(self, out, **options):
        return self.request("review", out=out, **options)

    def critique(self, out, *, part=None, plan=None, limit=None, closeups=True):
        opts = {"part": part} if part is not None else {}
        return self.request("critique", out=out, plan=plan, limit=limit, closeups=closeups, **opts)

    def understand(self, part=None, **options):
        return self.request("understand", part=part, **options)

    def neighbors(self, part, **options):
        return self.request("neighbors", part=part, **options)

    def space(self, part, **options):
        return self.request("space", part=part, **options)

    def explain(self, part):
        return self.request("explain", part=part)

    def compare(self, part, **options):
        return self.request("compare", part=part, **options)

    def influence(self, part, controls=(), **options):
        return self.request("influence", part=part, controls=controls, **options)

    def solve(self, plan):
        """Evaluate a constrained edit proposal without modifying the source."""
        return self.request("solve", plan=plan)
