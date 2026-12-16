# Parallel model authoring

Use one entry file for units, agreed controls, shared helper includes and assembly order. Give each contributor an include file or set of files. A continuous shell can have one owner while several contributors consume its surface frames. A literal spatial split through a curved panel requires agreed boundary stations and derivatives on both sides.

```sh
./mw team examples/gt3rs-native.mesh
./mw team examples/gt3rs-native.mesh optics --glb /tmp/optics.glb
./mw build examples/gt3rs-native.mesh --strict --summary --texture-lod
```

A sibling `MODEL.team.json` declares ownership and dependency order. A focused check reads only the entry, shared files, the selected files and their transitive prerequisites. The optional GLB contains the selected section **with its prerequisites** so the author can judge fit. Use distinct output paths. The browser continues to show the assembled source and retains the last valid build during a broken edit.

```json
{
  "shared": ["materials.mesh"],
  "sections": [
    {"name":"base","files":["shell.mesh"],"triangles":50000,"exports":["body.top"]},
    {"name":"cap","files":["lid.mesh"],"needs":["base"],"triangles":10000,
     "bounds":[[-1,0,-1],[1,1,1]]}
  ]
}
```

All includes must have one owner or be shared. List paths relative to the entry, without parent traversal. The plan follows include order, dependencies first. The entry and shared files define reusable functions, materials, dimensions and named rails. Place every geometry declaration inside an owned include. Put nested files in the same section or declare the enclosing section as a prerequisite. Names share the ordinary asset namespace. Prefix private helpers to prevent collisions.

1. Agree on millimetre stations, coordinate frames, mount anchors, clearances and which owner may change each boundary. Keep shared files stable during a parallel round.
2. Run `team` with a section name before handoff. It reports actual world bounds, triangle use, part count and exported frames. Optional bounds are world-space [min,max] corners in metres. Rotations use XYZW quaternions. Generated pieces, patterns and mirror copies count against the declaring section's budget.
3. Run each section in isolation to expose undeclared dependencies. Run the combined command to catch missing outputs, name collisions, wrong ownership and geometry outside envelopes. These checks cover LOD 0. File ownership is a declaration and validation mechanism, without filesystem locks.
4. Require the complete strict build and a sibling review plan. Pair `clearance_groups` across modules with `contact` for required mounts and `smooth` for designed continuations. Review seams and silhouettes from saved cameras across all LODs. A successful focused build alone cannot certify fits against omitted neighbours.

The partition step is specific to native includes. It lowers to the same asset types and compiler as JSON. It never schedules agents or executes a script from the model.
