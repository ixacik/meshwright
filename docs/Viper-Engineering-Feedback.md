# What the Viper exposed in Meshwright

[Authoring script](../examples/viper/design.py) · [Generated model](../examples/Viper.mesh) · [Review plan](../examples/Viper.review.json) · [References](../examples/viper/README.md)

**Make it cheap to say which shapes must stay independent.** I could describe four intricate wheels in a few lines. I struggled to describe where a body panel ends, what shape the glass keeps inside its opening, and which details must survive a change to the fender. I made several of those decisions implicitly by reusing the nearest surface. That saved effort on the first pass and left the car looking melted up close.

The live viewer, shared finishes, components, symmetry and deterministic export worked well. Fold errors gave me a panel, row and column I could act on. I spent the most time iterating on shapes that compiled successfully. I also gave the overall view and the passing checks too much weight when deciding the model was finished.

## What the close-ups show

| Critique | What I authored | What I would want to express |
| --- | --- | --- |
| The painted window pillars and roof edges look like cylinders glued onto the body. | I literally swept [round sections](../examples/viper/design.py#L473) with radii of 15, 23 and 14 mm along the windshield, hatch and roof. The black seal and painted surround used the same construction. | A broad painted pillar between two rails, tapering into the roof and quarter panel. Give its glass edge a small return and a separate recessed rubber seal. Check sections at both ends and the middle. |
| The side glass and windshield look wavy. | The [side window](../examples/viper/design.py#L425) inherits an interpolated body surface with an extra bulge. The [windscreen and hatch](../examples/viper/design.py#L397) inherit roof contours and more hand-shaped offsets. Both side covers fit their hosts within 0.492 mm. A cover can faithfully reproduce a bad host. | Give the glass its own simple curvature and fit the aperture to its perimeter. Inspect reflected stripes on the outer face and a straight grid transmitted through the pane separately. That distinguishes shape, shading and refraction. |
| The whole body looks warped. The door, fender and vent seem to melt together. | I added broad overlapping depressions to [one continuous flank](../examples/viper/design.py#L238). The [outlet](../examples/viper/design.py#L361) is a dark strip on the depression. The door gaps are raised round strokes. | Define a clean primary skin, split the door, then cut a real outlet with a lip, inside wall and visible depth. Hold the surrounding surface fixed outside a named transition. A crease should terminate a highlight where the designer intends. |
| The rear looks stretched and the individual lamps have the wrong shapes. | The [tail](../examples/viper/design.py#L862) maps one vertical profile into a changing height. I made the lamps from scaled ovals on that same surface, then [bent the corner again](../examples/viper/design.py#L71) by matching part names, including the lights. | Give the deck lip, lamp panel and bumper separate sections. Trace each lamp silhouette in rear and oblique views. Let a lens wrap intentionally while the housing, divider and reflectors keep their local dimensions. Fit the body opening around that assembly. |
| The VIPER GTS lettering bends into the vent. | I placed [each stroke vertex](../examples/viper/design.py#L1146) on the already dented flank. The ends of one stroke in the S are 18.45 mm apart in the lettering plane and 23.35 mm apart in 3D, a 26.5% increase. | Place the entire emblem in one local plane with a straight baseline. Check the footprint against the vent boundary and report the worst stand-off. Move it or adjust the backing if it cannot sit there. |

These are identifiable authoring choices. The screenshots do not establish that the compiler applies unwanted smoothing globally. I would keep the existing shading defaults and improve the choices an author makes before tessellation.

## What “file as model” cost here

I counted each saved text selection with `o200k_base` using `encode_ordinary`. These numbers measure the cost of reading source back into context. They exclude conversation, images, tool output and retries. The wheel and panel rows are subsets of the generated file.

| Selection | Tokens |
| --- | ---: |
| One native wheel component and four calls, producing 652 instances | 995 |
| One sampled outer coachwork panel, `Coach0` | 220,162 |
| Python authoring script including its embedded Meshwright declarations | 15,860 |
| Generated Viper.mesh, 4,713,245 bytes | 2,616,629 |
| Separate review plan | 498 |

The 165-fold expansion was a consequence of my generator. Meshwright already supports [functions and grid sampling](curves.md), as the [native GT3 RS](../examples/gt3rs-native.mesh) demonstrates. Keeping the formula in the file would fix the expansion. Porting the same deformation formulas verbatim would preserve the visual mistakes.

## What I would build first

1. **Ship a compact example for a window, badge and outlet on one curved panel.** Start with library components using [shared rails and explicit joins](patch.md), [region cuts, returns and rigid inserts](regions.md), [variable sections](profiles.md) and [footprint checks](realism.md). Give the window an independently shaped pane. Offer a rigid emblem and a conforming print as separate examples. Put this example in the first screen of the vehicle guide. Find out which operations still require hand-written coordinate math before adding syntax.
2. **Make the default short report say what escaped review.** The Viper had zero build warnings. All 252 clearance pairs, eight contacts and four visibility zones passed. The report also had **876 of 876 skin edges unverified** under its full-span rules. That is a coverage gap, not 876 defects. The 76 review candidates included possible inflections on the windshield and hatch. I should have investigated those. Extend [brief feedback](feedback.md) to return one representative crop per affected feature, the relevant untested property and the responsible control. Group the two sides and paint bands together.
3. **Keep a pick connected to the expression that made it.** A pick on `RBrake2` leads to `Viper.mesh:4438`, a sampled grid. The useful answer is the lamp outline, the host mapping and the later corner bend. Extend existing `.source()` provenance through sampled functions and modifiers. Return the shortest editable chain with a local before/after section. This would save more context than abbreviating primitive names.
4. **Warn when an edit deforms something declared rigid.** Let an author nominate a few landmarks on an emblem or housing. Measure changes in pairwise distances after all transforms, separately from placement and gap. A whole-part rotation should pass. The Viper's stretched S should fail. For a pane, check section curvature and reflected line direction instead. Apply these checks only where the author specifies the intended behavior.

## A release exercise

Use the supplied close-ups as a failure list for a separate, small native fixture. Change the roof crown, move a vent toward a badge, then widen the rear shoulder. The pillar must taper into the roof, the pane must retain its intended curvature, the vent must show a wall, and the badge must stay rigid or produce a placement error. Lamp internals must retain their spacing. Compare fixed crops before and after each edit, including one oblique view withheld from fitting.

Measure source tokens, diagnostics read, repair turns and defects found only by a human. Count all fixture-specific includes. Record shared library cost separately. A useful first target is one small parameter edit per change, no pasted point grids, and one short diagnostic pointing to the offending control when a constraint fails.
