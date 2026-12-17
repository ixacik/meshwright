"""Small coupled point systems for placement studies. No scene writes.

Pass positions and distances in metres. Rank and conflict reports are local
diagnostics of a damped least-squares solve, never global feasibility claims.
"""
import argparse
import json
from math import hypot, isfinite
from pathlib import Path


def _number(value):
    if (type(value) not in (int, float) or not -1e12 <= value <= 1e12):
        raise ValueError("expected a finite number within +/-1e12")
    return float(value)


def _problem(points, constraints):
    if not isinstance(points, dict) or not 1 <= len(points) <= 24:
        raise ValueError("provide 1 to 24 named points")
    if not isinstance(constraints, list) or not 1 <= len(constraints) <= 64:
        raise ValueError("provide 1 to 64 named constraints")
    index, names, x, items = {}, set(), [], []
    dims = None
    for name, point in points.items():
        if not isinstance(name, str) or not name:
            raise ValueError("points need nonempty names")
        if not isinstance(point, (list, tuple)) or len(point) not in (2, 3):
            raise ValueError("expected 2D or 3D points")
        if dims is None:
            dims = len(point)
        if len(point) != dims:
            raise ValueError("mixed point dimensions")
        index[name] = len(x)
        x.extend(_number(v) for v in point)
    for c in constraints:
        if not isinstance(c, dict):
            raise ValueError("expected a named constraint")
        name, a, b = c.get("name"), c.get("a"), c.get("b")
        if not isinstance(name, str) or not name or name in names:
            raise ValueError("constraints need unique nonempty names")
        names.add(name)
        kinds = set(c) & {"pin", "offset", "distance"}
        if len(kinds) != 1:
            raise ValueError(f"{name} needs exactly one of pin, offset or distance")
        kind = kinds.pop()
        keys = {"a", "name", kind}
        if kind != "pin":
            keys.add("b")
            if not isinstance(b, str) or b not in index or b == a:
                raise ValueError(f"{name} needs two distinct points")
        if set(c) - {"weight"} != keys or not isinstance(a, str) or a not in index:
            raise ValueError(f"{name} has unexpected keys or an unknown point")
        weight = _number(c.get("weight", 1.))
        if not 1e-6 <= weight <= 1e6:
            raise ValueError("weight outside [1e-6,1e6]")
        target = c[kind]
        if kind == "distance":
            target = _number(target)
            if target < 0:
                raise ValueError(f"{name} needs a nonnegative distance")
            if not target:
                kind, target = "offset", [0.] * dims
        else:
            if (not isinstance(target, (list, tuple)) or len(target) != dims
                    or all(v is None for v in target)):
                raise ValueError(f"{name} needs at least one pinned axis in a {dims}D vector")
            target = [None if v is None else _number(v) for v in target]
        items.append((name, kind, index[a], index.get(b), target, weight))
    return dims, index, x, items


def _rows(x, dims, items):
    """Residual and sparse analytical Jacobian row for each scalar equation."""
    for name, kind, a, b, target, weight in items:
        if kind == "distance":
            delta = [x[b+i] - x[a+i] for i in range(dims)]
            length = hypot(*delta)
            # At a coincident start the distance has no unique derivative.
            # Seed a deterministic separation for the next iteration.
            row = {}
            for i, v in enumerate(delta):
                g = v / length if length else float(i == 0)
                row[b+i], row[a+i] = g, -g
            yield name, length-target, row, weight
        else:
            for i, v in enumerate(target):
                if v is not None:
                    if kind == "pin":
                        yield name, x[a+i]-v, {a+i: 1.}, weight
                    else:
                        yield name, x[b+i]-x[a+i]-v, {b+i: 1., a+i: -1.}, weight


def _eliminate(matrix, n, threshold):
    """Pivoted row reduction. The last column may be an augmented RHS."""
    rank = 0
    for col in range(n):
        if rank == len(matrix):
            break
        k = max(range(rank, len(matrix)), key=lambda r: abs(matrix[r][col]))
        if abs(matrix[k][col]) <= threshold:
            continue
        matrix[rank], matrix[k] = matrix[k], matrix[rank]
        pivot = matrix[rank]
        scale = pivot[col]
        pivot[col:] = [v / scale for v in pivot[col:]]
        for k, row in enumerate(matrix):
            if k != rank and row[col]:
                scale = row[col]
                row[col:] = [v-scale*p for v, p in zip(row[col:], pivot[col:])]
        rank += 1
    return rank


def _fit(initial, dims, items, tolerance, iterations):
    x, n, damping = initial, len(initial), 1e-4
    rows = list(_rows(x, dims, items))
    for _ in range(iterations):
        if all(abs(r) <= tolerance for _, r, _, _ in rows):
            break
        matrix = [[0.] * (n+1) for _ in x]
        for _, r, jac, w in rows:
            for i, u in jac.items():
                matrix[i][-1] -= w * r * u
                for j, v in jac.items():
                    matrix[i][j] += w * u * v
        for i in range(n):
            matrix[i][i] += damping
        if _eliminate(matrix, n, 0.) < n:
            break
        candidate = [v+row[-1] for v, row in zip(x, matrix)]
        if not all(isfinite(v) for v in candidate):
            break
        proposed = list(_rows(candidate, dims, items))
        if sum(w*r*r for _, r, _, w in proposed) < sum(w*r*r for _, r, _, w in rows):
            x, rows, damping = candidate, proposed, max(1e-9, damping*.2)
        else:
            damping *= 10
            if damping > 1e8:
                break
    return x, rows, all(abs(r) <= tolerance for _, r, _, _ in rows)


def solve(points, constraints, *, tolerance=1e-7, iterations=80, explain=True):
    """Return candidate coordinates, residuals, local freedom and a conflict hint."""
    dims, index, initial, items = _problem(points, constraints)
    tolerance = _number(tolerance)
    if tolerance <= 0 or type(iterations) is not int or not 1 <= iterations <= 256:
        raise ValueError("positive tolerance and 1 to 256 iterations required")
    if type(explain) is not bool:
        raise ValueError("explain must be boolean")
    x, rows, ok = _fit(initial, dims, items, tolerance, iterations)
    n = len(x)
    rank = _eliminate([[j.get(i, 0.) for i in range(n)] for _, _, j, _ in rows], n, 1e-9)
    residuals = {}
    for name, r, _, _ in rows:
        residuals[name] = max(residuals.get(name, 0.), abs(r))
    result = dict(ok=ok, points={k: x[i:i+dims] for k, i in index.items()},
                  max_error=max(residuals.values()), residuals=residuals,
                  jacobian_rank=rank, local_dof=n-rank if ok else None)
    if not ok and explain:
        # Keep a small set which still fails from the supplied initial pose.
        # Bounded by 16 extra solves. Don't claim a minimal unsatisfiable core.
        subset = items[:]
        for entry in items[:16]:
            trial = [c for c in subset if c != entry]
            if trial and not _fit(initial, dims, trial, tolerance, iterations)[2]:
                subset = trial
        result.update(conflict_candidates=[c[0] for c in subset],
                      explanation_truncated=len(items)>16,
                      note="Local solve missed tolerance. Try another starting pose or relax a listed constraint.")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plan", type=Path)
    try:
        answer = solve(**json.loads(parser.parse_args().plan.read_text(encoding="utf-8")))
    except (OSError, ValueError, TypeError) as error:
        parser.error(str(error))
    print(json.dumps(answer, indent=2, allow_nan=False))
    return 0 if answer["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
