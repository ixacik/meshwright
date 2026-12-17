# Solve a coupled layout

In a .mesh file use [layout](construction.md#coupled-mechanical-layout) to solve pins, offsets and distances directly, check local freedom, and constrain the final envelope of an insert. The Python interface below also accepts named constraints and reports conflict candidates.

Use this for small planar linkages or 3D anchor layouts before choosing dimensions for a model. The solver proposes coordinates in metres and leaves the source untouched. Check the resulting placement with Meshwright contact and fit tests.

Save this as `layout.json` and run `PYTHONPATH=python python3 -m meshwright.constraints layout.json` from the checkout. The Python entry point is `from meshwright.constraints import solve`, followed by `result = solve(**plan)`.

```json
{
  "points": {"A":[0,0], "B":[0.1,1.7], "C":[2.6,2.15], "D":[3,0]},
  "constraints": [
    {"name":"pivot", "a":"A", "pin":[0,0]},
    {"name":"support", "a":"D", "pin":[3,0]},
    {"name":"base", "a":"A", "b":"D", "distance":3},
    {"name":"rocker", "a":"A", "b":"B", "distance":2},
    {"name":"coupler", "a":"B", "b":"C", "distance":2},
    {"name":"arm", "a":"C", "b":"D", "distance":2}
  ]
}
```

The four-bar mechanism has one local degree of freedom. Add `{"name":"lock","a":"B","pin":[0.4,null]}` to the constraints to fix the remaining motion. Changing 0.4 to 3 makes the horizontal reach exceed the 2 m rocker length. The diagnostic isolates the pivot, rocker and lock in this example. Negating the two movable points’ initial y coordinates selects the other branch.

- Supply up to 24 named points, all 2D or all 3D, and 1 to 64 uniquely named constraints.
- A pin fixes coordinates on a point. An offset fixes coordinates of `b - a`. Use `null` for a free axis. A nonnegative distance fixes the length between two points. Zero requests coincidence.
- A constraint's optional `weight` scales its squared error, from 1e-6 to 1e6. Higher values favour it when goals conflict. Every equation must meet the same absolute `tolerance` for success. Defaults are 1e-7 m and 80 `iterations` (maximum 256).
- The CLI exits 0 on success, 1 on an unsatisfied proposal and 2 on invalid input. Check `ok` before using `points`. Each named residual is the greatest absolute scalar error in that constraint.
- `local_dof` is the number of coordinates minus the numerical Jacobian rank at a successful solution. Singular poses can overstate mobility. This is a local damped least-squares method. Flat starting poses or disconnected branches may require another seed.
- On failure, `conflict_candidates` reports a subset that still fails from the same starting pose after up to 16 deletion trials. A subset can reflect poor convergence. It does not establish mathematical impossibility. Set `explain` to false to skip those trials.

Run `python3 -B scripts/test_constraints.py` for two starting poses, locking, a contradictory layout, a coincident 3D joint and input validation.
