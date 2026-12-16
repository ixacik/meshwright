# Meshwright after the AK-47 visual study

The material pass improved reflections, but I accepted the model without checking four things the user spotted immediately. The example had no sibling review plan. A successful build at three levels of detail gave no evidence that these visual checks had passed.

The images below are the user's screenshots of the model. They document the review findings. They cannot serve as independent references for the intended shape.

## Engine follow-up

The [Studio Radio](../examples/StudioRadio.mesh) now exercises [all four review categories](review.md#verify-a-design-at-every-detail-level) at three levels of detail. [Form study](viewer.md#study-the-form) shows the measured sculpt and section comparison. The examples below preserve the original feedback. The measurements in the new fixture are synthetic design targets and do not validate the original model.

## 1. Surface detail hides a flat form

![The wood grain gives a strong texture cue across a broad, simple surface](ak47-review/01-form.png)

The handle reads as flat even with visible grain. A straight side view also makes it hard to judge how much the surface actually curves. I should have checked the shape without the grain.

Meshwright already has [local sculpting](profiles.md#local-sculpting), [clay and moving reflection passes](diagnostics.md). A sculpt stroke can miss a sparsely sampled surface. The author needs to see which vertices moved and how the section changed.

**Proposed test.** Compare two wooden chair arms with the same side outline and finish. One has a flat side and the other a changing cross-section. Show a linked oblique clay view, a moving highlight and overlaid sections at the same locations. Flag strokes that move no vertices. A texture change alone should leave the section comparison unchanged.

## 2. Overall proportions went unchecked

![The full side view that prompted the proportion concern](ak47-review/02-proportions.png)

The user flagged the overall proportions. I had no measured comparison to show where they diverged. Matching the overall length would still leave the spacing and relative scale of the main shapes unconstrained.

**First priority.** Connect the [viewer overlay](viewer.md) to [shape matching](matching.md) and the [build review](review.md). Save the camera, reference, landmarks and approved tolerances together. Show the largest individual misses on the image alongside the average. Keep an independent view out of fitting. Report missing evidence as **unchecked**.

**Proposed test.** Shift a window on a radio cabinet without changing the outer outline. The silhouette comparison should pass, the window landmarks should fail, and the report should pinpoint the affected area. Removing the reference should give an unchecked result.

## 3. A reversed curve can look plausible in isolation

![Close-up of the curve the user reported as reversed](ak47-review/03-direction.png)

I missed a direction error during review. A smooth reflected curve can have the same size, length and number of bends. The existing rail check counts changes in turning direction. It does not specify which way the first bend should face.

**Proposed test.** Give a curved cabinet pull two ordered endpoints and a named reference direction in the cabinet's local frame. Draw the expected and observed bend directions on the review crop. Mirroring the curve across its chord should fail. Rotating the entire cabinet or orbiting the camera should still pass. Require the author to supply intent instead of guessing it from the part name.

## 4. A dark centre gives ambiguous depth

![End view with a uniformly dark centre](ak47-review/04-depth.png)

The opening reads like a flat disk. This image alone cannot distinguish a cap from a shaded interior. Meshwright already supports [open rings and through holes](AGENT.md). The review workflow should expose the difference between an intentional recess, an opening and a painted substitute.

**Proposed test.** Render a dark decal, a recessed socket and an open cable grommet under identical lighting. Pair an oblique view with a section and a [first-hit review](review.md#choosing-expected-first-hits). Show what the camera sees through the centre and where it first hits geometry. Repeat at each detail level. A colour change should never alter the geometric result.

## Delivery rule to try

Review the full silhouette and interior landmarks before finishing materials. Then inspect the close-ups in clay and in the final finish. For each requested check, report **passed**, **failed** or **unchecked**, with the saved view and evidence. Keep these proposals separate from the current compiler's guarantees.
