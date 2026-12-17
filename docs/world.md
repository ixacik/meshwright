# Spatial streaming for large scenes

## Native sectors

Declare each full-detail sector with a name, minimum and maximum XYZ coordinates, part selectors and a triangle reservation. A trailing `*` matches prefixes. Every expanded declaration must belong to exactly one sector. Keep linked parts together. A normal full build checks measured bounds and triangle counts. The same declarations are available in JSON as `sectors` with `name`, `lo`, `hi`, `parts` and `triangles`.

```mesh
    sector("bench",[-.12,.025,-.02],[.12,.10,.10],["rail","leg*","button*","seat"],10000)
```

```sh
./mw stream examples/FieldStudio.mesh -.13 .12 .05 .02 15000
./mw stream examples/FieldStudio.mesh 0 0 0 1 125000 --out target/garden
```

Supply eye X Y Z and radius in metres followed by the triangle budget. Selection orders sectors by nearest box distance with name as a tiebreaker. It skips a sector whose declared reservation does not fit. The search uses authored bounds, so check the whole scene before relying on them. A plan alone evaluates source but skips geometry and texture loading. With `--out` the compiler meshes selected sectors independently at full detail. Repeated exports verify the content of existing GLBs and leave matching files untouched. Sector exports omit global shots, review rules and cross-sector checks. Use full builds for those.

This provides files and a selection manifest for a client. Source evaluation still expands declarations across the project. CPU extraction runs again for selected sectors. The ordinary browser session shows the assembled scene. It does not automatically page sectors while navigating.

## Python client for existing builds

Use `meshwright.world` from Python 3.9 or later. Each registered build is an independently loadable GLB. Split a large project into regional builds with shared units and agreed origins. A region can represent one room, one block of terrain or one assembly. Keep components that must load together in the same build. The planner uses metres, Y up, and accepts translated placements.

## Plan before reading geometry

```sh
export PYTHONPATH="$PWD/python${PYTHONPATH:+:$PYTHONPATH}"
cargo build --release --locked
./mw build examples/motor.mesh target/world-motor --all-lods
```

```python
from meshwright.world import Cache, World

world = World()
world.add_build("west", "target/world-motor")
world.add_build("east", "target/world-motor", offset=(12, 0, 0))

eye = (0, 1, 2)
for distance, unit in world.nearby(eye, radius=25):
    print(unit.key, distance, unit.bounds)

plan = world.plan(eye, radius=25, triangles=250_000, bands=(5, 10))
print(plan.triangles, plan.skipped)
for request in plan.selected:
    print(request.key, request.level.lod, request.unit.offset)

cache = Cache()
while True:
    delta = cache.update(plan, max_loads=1)
    for key in delta.enter + delta.changed:
        print("ready", key, len(cache[key]))
    if not delta.pending:
        break
```

Registration reads `report.json` and stats the GLBs. It uses the union of full-detail part bounds for all levels of that region. Keep coarser shapes and animated motion inside those bounds or enlarge the search radius conservatively. A median-split bounding volume hierarchy prunes whole subtrees outside the query sphere. The first query after a registration or removal rebuilds the hierarchy. Later queries reuse it.

`nearby` measures shortest distance from the eye to each axis-aligned bounding box, including boundary contact. The planner uses nearest-first priority, breaking ties by region and part ID. In this example the preferred level is 0 within 5 m, 1 from 5 to 10 m, and 2 beyond. Distances are measured to bounds, so an eye inside a region selects full detail first. Bands must be strictly increasing and positive. The default thresholds are 10 m and 40 m.

The planner charges the actual triangle cost in the report for every selected placement. It tries the desired level, then progressively coarser available levels, then the closest available finer level. This also handles a single-level build. Units that still exceed the remaining budget appear in `skipped`. Later, cheaper units may fit. This is a deterministic admission rule, not a global quality optimizer. It limits triangles, not texture bytes, memory or draw calls.

## Process a moving view

For each new eye position call `plan` again, then `cache.update(plan, max_loads=...)`. The cache reads only admitted GLBs and returns their bytes via `cache[key]`. The application handles decoding, uploading and applying the unit offset. Use the same cache for subsequent frames. Omit `max_loads` to admit all selected units at once.

| Field | Meaning |
|---|---|
| `enter` | Newly loaded keys |
| `stay` | Reused keys with identical requests |
| `changed` | Replaced keys whose level, placement or metadata changed |
| `leave` | Evicted keys, including stale entries awaiting replacement |
| `pending` | Admitted by the plan but waiting on the per-update load limit |
| `triangles` | Current resident count in triangles |

Each key is a pair of region name and optional part ID. For whole builds the ID is `None`. Continue calling `update` until `pending` is empty. A zero load allowance permits eviction and reuse only. If a replacement cannot load this frame, its stale entry leaves and the new resource enters in a later frame. A loader exception leaves the old cache mapping intact. During loading both old and staged resources can consume memory. The caller owns cleanup of external handles and side effects.

Call `add_build` again after a rebuild or placement change and make a fresh plan. Build identity includes path, modification time in nanoseconds, file size and inode. Supply an explicit `version` such as a content hash for sources where those attributes can remain unchanged. The planner does not watch files. Use `world.remove("west")` to retire a region and update with a new plan.

## Select individual parts

An agent `inspect` reply contains IDs, materials, bounds and triangle counts. Supply one complete reply per desired detail level in ascending order, starting at level 0. Each part's bounds cover its available levels. A part absent from a level can fall back to another available one. A filtered inspection registers only the selected subset. Re-registering the same region replaces its inventory.

```python
import json
import subprocess
from meshwright.world import World, Cache

reply = json.loads(subprocess.check_output(
    ["./mw", "inspect", "examples/motor.mesh", "--group", "fins"]))
world = World()
world.add_inspect("motor", reply, version="build-1")
plan = world.plan((0, 0, 0), radius=1, triangles=20_000)
# Here the consumer retrieves per-part inspection records.
records = {part["id"]: part for part in reply["parts"]}
cache = Cache(lambda request: records[request.unit.part])
delta = cache.update(plan, max_loads=4)
for key in delta.enter:
    print(key, cache[key]["triangles"])
```

Use a custom loader backed by separately available part data for geometric streaming. A single GLB cannot be fetched part by part with this API. Inspection identity hashes each part's metadata plus the supplied version. An edit that preserves IDs, bounds, triangle counts and material labels can change the underlying geometry without changing inspection metadata. Pass a new `version` for such changes. Independent region names let you invalidate only affected areas.

Run `python3 -B scripts/test_world.py` after the release build for real report and inspection integration tests, hierarchy boundaries, level selection, progressive admission, invalidation and failed loads.
