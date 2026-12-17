# Repeated parts, assemblies and hinges

Use [trailing defaults and collection operators](construction.md#reusable-recipes) to specialize a component or derive its list of stations. For scattered populations, [sample a surface or box](construction.md#stable-populations) first.

One pitch controls all contacts below. Move the socket, and every contact follows it. The compiler expands these declarations to the same part and check records used by JSON. Picking a member returns its generated ID and the original declaration's source line.

```python
asset HingeDemo:
    shell = material("#9D9EA3",0.4,0.65)
    ink = material("#1C1C1E",0.5)
    gold = material("#E6BD75",0.25,0.9)
    pitch = 0.5mm

    component socket(w):
        body = box(w,2mm,4mm,0.2mm).material(ink)
        pin = box(0.2mm,0.15mm,2mm).material(gold)
            .attach(body.top).offset(x=-5.5*pitch)
            .array(12,step=[pitch,0,0])

    component panel(w,d):
        frame = box(w,3mm,d,0.6mm).material(shell)
        glass = box(w-4mm,0.5mm,d-4mm,0.15mm).material(ink)
            .attach(frame.top)

    deck = box(150mm,10mm,90mm,1mm).material(shell)
    for x in [-20mm,20mm]:
        port = socket(9mm).attach(deck.top).offset(x=x)

    lid = panel(150mm,90mm).pivot([0,0,45mm])
        .attach(deck.top).offset(z=-45mm,y=2mm).rotate(x=75deg)
        .hinge("x",from=0deg,to=20deg,duration=1.5,samples=33)
```

## Placing rigid rows on a curve

Give each row the same guide to control both its height and its tilt. In this example the middle row stays level and the rows on either side tilt in opposite directions. A single pivot carries the cap and any attached children.

```python
asset CurvedRows:
    finish = material()
    guide = [[0,4mm,-38mm],[0,1mm,-19mm],[0,0,0],[0,1mm,19mm],[0,4mm,38mm]]
    component row():
        cap = box(18mm,12mm,18mm,1mm).dish(0.45mm).material(finish)
            .offset(x=-19mm).array(3,[19mm,0,0])
    for station in [-38mm,-19mm,0,19mm,38mm]:
        bank = row().follow(guide,z=station).offset(y=2mm)
```

`.follow(path,at=distance)` measures distance along an XYZ polyline from its start. `.follow(path,z=coordinate)` samples a signed Z position along a path with strictly increasing Z. Choose exactly one. Use `at=arc_length(path)` for the end. Placement uses the attachment frame, or the world frame on a root.

Local +Z follows the tangent. With two points the tangent follows the line. At each knot on a longer guide it follows the slope through three adjacent knots, using a local quadratic even at the ends. For a row check, use one Z knot per row origin so its tangent matches the measured slope. Between knots the position is linear and the two knot tangents are interpolated and normalized. Local +Y follows `up=[0,1,0]` projected perpendicular to the tangent. Supply another up vector for a vertical path. Use `orient=false` to translate only. Apply `.offset()` and `.rotate()` in the sampled frame, for example a positive Y offset gives a constant lift normal to a guide in the YZ plane.

Use this placement on rigid parts or assemblies. Place radial copies and computed geometry such as pipes separately. JSON parts accept `"follow":{"path":[[0,0,-0.01],[0,0.002,0.01]],"z":0,"orient":true}` alongside ordinary `offset` and `rotate` fields.

## Choosing a pattern

- Use `.array(count,step=[dx,dy,dz])` on a part or assembly. The first instance stays at its authored position. Each copy advances by the step in its attachment frame.
- Use `.grid(columns,rows,step=[2mm,0,3mm],stagger=0.5)` for a staggered lattice. Supply exactly two nonzero components in X, Y, Z order. The first is the column step, the second is the row step. Odd rows shift by `stagger` column steps, default zero. Indices run along columns first.
- Put `.array` or `.grid` last on a call. A declaration named `pin` becomes `pin_0`, `pin_1`, etc. For individual parts, use `pin[0].top` after the pattern to attach to the first copy, even inside a reusable component. Existing `.radial` groups retain bracket indices such as `bolt[2]`.
- Use a loop when size, material or placement varies. The names below are `key_0` and `key_1`. Reusing a local name in a separate loop in the same scope risks an ID collision.

```python
    rows = [[-17mm,16mm],[4mm,22mm]]
    for x,w in rows:
        key = box(w,1mm,16mm,0.3mm).offset(x=x).material(ink)
    for i, row in enumerate(rows):
        dot = cylinder(0.5mm,0.1mm).offset(row[0],1mm,i*1mm).material(gold)
```

Lists support zero-based indexing including `rows[i][0]`. Use `range(stop)`, `range(start,stop,step)` with integer bounds and an exclusive stop, `len(list)` or `enumerate(list)`. Strings iterate by Unicode character. Part and material names receive their zero-based iteration number even for negative steps. Expression values stay local to the block. You can reuse a temporary such as `t` in independent loops without reserving `t_0`. A duplicate declaration in one block is an error. Nested loops append successive indices. Use bare names for local references and quoted anchor strings for literal IDs. Assembly member names start with the call ID, so the first pin in the second socket above is `port_1_pin_0`. Use a member such as `lid_frame.top` for attachments outside the component.

Define components and include files at module scope. An indented component may contain local constants, materials, checks, nested calls and forward member attachments. The call accepts `.offset`, `.rotate`, `.follow`, `.pivot`, `.attach`, `.material` (override all members), `.detail`, `.hinge` and a final array or grid. Place unattached root members in local space. Children attached to members inherit their parents' transforms. An external attachment written inside a component keeps that external frame. Attach radial patterns to a local root before rotating the component.

A one-line component can wrap a single part or specialize an assembly. It accepts the same modifiers as its target. The alias adds no level to member IDs. For example, the first housing below is `bank_0_body`, and its source remains the `body` declaration in `socket`.

```python
    component narrow() = socket(9mm)
    bank = narrow().offset(x=-12mm).array(3,[12mm,0,0])
```

Scene size is governed by geometry cost. The compiler accepts up to 3 million triangles per detail level, including repeated geometry. Both JSON and .mesh can describe more than 4,096 instances. Source expansion allows 16 nested blocks and 65,536 evaluation steps shared across loops, patterns and declarations. Large repeating graphic details are usually cheaper as material masks.

## Reflection

```python
    mirror(x):
        wedge = extrude([[0,0],[0,2mm],[4mm,0]],3mm)
            .offset(x=8mm).rotate(z=18deg).material(shell)
        tip = cylinder(0.3mm,1mm).attach(wedge.top).material(gold)
```

`mirror(x)` names the authored side `wedge_0` and reflects the solved geometry to `wedge_1` across local X = 0. Y and Z work the same way. The reflected mesh reverses triangle order and tangent handedness, carrying the original UVs. Printed lettering also reflects. Use a loop over `[-1,1]` for readable labels on both sides. The reflection plane follows the containing assembly. For linked patches, pipes, blends, mounted inserts or generated region parts, finish the operation separately and reflect the selected result explicitly.

A single counterpart can reference an existing part. The optional normal overrides the physical plane direction. The axis still selects which local coordinate is reversed to maintain a proper node rotation. Origin and normal are in the optional anchor frame, defaulting to world space.

```python
    twin = reflect(wedge_0,"x",origin=[0,0,0],normal=[1,0,0]).material(shell)
```

The corresponding JSON form is `{"reflect":{"source":"wedge_0","axis":"x","origin":[0,0,0],"normal":[1,0,0]}}`. A reflected part inherits the source's UVs, shading and world pose reflected in its plane. Adjust the plane or the source to move it.

## Hinge motion

For a point `p` in the local frame, placement is `offset + rotation * (p - pivot)`. Set `.pivot` in local coordinates and `.offset` to place that point at the hinge axis. Edit `.rotate` to change the static pose. This works on a single part and a multi-part component.

`.hinge(axis,from,to,duration=1,samples=33,clip="open")` exports signed rotations relative to that static pose. Axis is `"x"`, `"y"`, `"z"` or a nonzero local direction vector. Angles are degrees and duration is seconds. A component groups its roots into one GLB clip. Independent parts can share a clip name. Attached children follow the parent. Use a separate attached child for a second hinge. A rigid root cannot simultaneously spin and hinge. Attach a mirrored pair to a common rigid root before hinging the group.

The browser starts at rest. Open the inspector and choose **Play motion** to cycle between the endpoints and back. Stop to restore the authored pose. The GLB contains the one-way clip, with rotation and translation keys so ordinary importers can play it. Use 2–256 samples, with less than 180° per step. Increase samples to reduce linear translation interpolation error between keys. Checks and collision proxies describe only the authored pose.

In JSON the part's `offset` remains the placed origin. For a pivoted part set it to the desired axis location minus the rotated local pivot, then add `"hinge":{"axis":"x","pivot":[0,0,0.045],"from":0,"to":20,"duration":1.5,"samples":33}`. Lengths in JSON are metres.
