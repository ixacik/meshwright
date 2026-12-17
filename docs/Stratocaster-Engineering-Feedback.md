# What the Stratocaster exposed in Meshwright

[Source](../examples/stratocaster.mesh) · [Review plan](../examples/stratocaster.review.json) · [Reference photos and rebuild](../examples/stratocaster/README.md)

## What worked

A single saddle definition carries both stamps through all six instances. The string and fret layout follows dimensions and formulas. The original instrument took 394 lines of guitar-specific Meshwright source across eight files, including comments. That produced 426 instances and 635,178 triangles at full detail. This is a useful scale comparison. It excludes shared materials, the review plan and the work of inspecting the result.

The expensive part was recovering the intended relationship between surfaces after an edit. My first version passed 298 review checks. Most covered the paths of strings over hardware. A neck that entered the body still satisfied contact. A strap button could touch the horn at an angle. A little rectangle around each stamp was perfectly legal geometry.

## Changes tried on this model

- **Keep the wood continuous.** One loft runs from the square bolt-on heel through the C grip into the peghead. The shoulders and centre change at different rates. A grazing light in the side view reveals a sudden flattening that is easy to miss from the front.
- **Test both sides of the joint.** The neck and body share a seat plane. The review requires contact, checks four possible crossings against the body and guard, and checks for maple and paint in adjacent views. Clearance checks detect transverse triangle crossings. A pass cannot certify full bearing across a surface.
- **Use existing surface attachment.** I placed the first strap button by hand. The revised one uses the body's side normal. That one call moves the entire assembly.
- **Mark the host.** I used twelve unnecessary boxes. Existing engrave support plus a new physical text offset places both marks directly on the chrome. This is material relief. A true cut would need geometry.
- **Identify the bad edge.** A self-crossing pocket loop and a reversed edge both took trial and error to locate. E200 now gives edge indices and the relevant sections or samples. The guide also puts direct marking and attachment in the first authoring steps.

## Changes now available in Meshwright

The [realism guide](realism.md) includes runnable examples. The revised instrument takes 410 lines across eight files. It produces 428 instances and 638,157 triangles at full detail. The review covers 307 checks, including three new seats. The model still has 18 W301 advisories for thin triangles.

1. **Check a mounting footprint.** `.seat` tests the centre and perimeter against both triangle meshes. It reports gaps, compression, angular error and missed samples. This exposed a second problem with the lower strap button. I moved it out of the paint and adjusted the felt. For a closed top pocket, `.nest` derives a cut, attachment and fit test from the insert. The open-sided guitar heel uses shared dimensions instead. The heel, body and guard all respond to `heel_half`.
2. **Control cross sections by name.** Loft and sweep landmarks preserve correspondence across sections. Tangent scales control how quickly a feature changes and grain can follow the path. On this instrument the maple has straight grain. The rear neck landmark has a 5° slope limit through the headstock transition. The body route finds its corner by proximity so an edit to the outline sampling can preserve the joint.
3. **Review the riskiest edits first.** [Feedback](feedback.md) prioritizes problems with fit, tight spacing, artwork and abrupt normal changes. Repeated parts share a representative crop. Pin a camera to catch visibility regressions. Compare against a cached previous view or keep the agent running to render the previous scene from a new angle.
4. **Allocate texels locally.** `print_on` projects the two headstock marks onto the wood with separate, rimless alpha masks. Edits to the wood texture leave the lettering in place. The saddle stamps still use direct material relief. Ink coverage, resolution and overlap checks help locate clipped or doubled text.

## Repeat the release exercise

```sh
cargo build --release --locked
node scripts/bench_stratocaster.mjs
```

Open `target/stratocaster-benchmark/index.html` to compare each edit to a fixed-camera original and the linked Fender photos. The script edits a temporary copy. It checks each case in both report modes and runs full strict builds on both accepted cases.

| Edit | Expected result |
| --- | --- |
| Original instrument | Pass |
| Widen heel by 1 mm | Pass with a matching route and guard opening |
| Shorten the headstock carve | W317 for the steep back |
| Tilt the horn fitting by 14° | Strict fit failure |
| Move a stamp into the string slot | W314 for missing ink |

The test counts fit and W31x alerts. Ink and slope findings are advisory. A clean run means all expected alerts were found without additional alerts in these categories. Inspect the images for shape and finish.

`results.json` records the replacement text, compact and summary report sizes, check time, compilation count excluding renders, and rendered bytes and pixels. With the optional Node package `tiktoken` available, the script also counts text tokens using `o200k_base`. Without it, token counts are null. The measurements exclude prompts, image interpretation and any manual iterations.
