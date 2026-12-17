# What a pick should tell the next author

2026-12-17 · [Source](../examples/Glock19.mesh) · [Roadmap](roadmap.md) · [Authoring goals](native-authoring-plan.md#token-budget-and-the-everyday-agent-interface)

I could describe the two main forms concisely. I spent more effort placing details, converting between image and local coordinates and checking the result by eye. The next author gets a file that rebuilds the scene. Finding the right number to change still takes detective work.

## One pick and a ten-token difference

On the original file, run the following at full detail.

```sh
./mw render examples/Glock19.mesh /tmp/g19-front.png 0 0 1440 beauty
./mw pick examples/Glock19.mesh 1009 739 0 0 1440
./mw handles examples/Glock19.mesh stamp_1_2_4_stud
```

The pick hit triangle 10. The path identified the loop, placement and component. The only offered control was the scene scale, `u`. The built-in trial affected all 1,235 instances. The relevant placement literal was visible in the [array declaration](../examples/Glock19.mesh#L150).

In a disposable copy I named that one literal `side_relief` at asset scope and used the name in the same expression. Entry cost rose from 5,423 to 5,433 tokens. ImageMagick compare with metric AE returned zero differing pixels at the same camera. The new handle affected the intended 588 side copies. Its triangle probe measured 0.152 mm local motion. The global control still ranked first by surface gap, with a much larger trial step. Those motions are responses to different probes, not comparable derivatives. I supplied no local control in the original file, so part of the failure was mine.

**First implementation.** Extend the existing pick path to return the literal span, array indices, host, scope and one measured response. For a request about surface relief, prefer a change along the normal with low motion outside the selected pattern. Offer a source-preserving promotion to a named control when needed. Preserve the global option. If the user wants just one copy, say that the offered change affects the whole pattern. A fresh session should reach the right control in two observations and demonstrate a fixed distant region. Repeat on the LineaBar grinder and a fabric seam before generalizing.

## When visible detail disappears

![Matched crop of the original, shortened pattern and buried pattern](glock19-detail.png)

Left to right, the [same pattern](../examples/Glock19.mesh#L146) in three independent builds. I ran `./mw build FILE DIR --summary --strict` and compared orthographic beauty crops at the same 1440 px camera, each 380 × 418 px from (858,655). For the edit summaries I ran `./mw check FILE --agent --brief --strict --since-last --out DIR` before and after each change on the same temporary path.

| Variant | Strict build | Evidence available to the author |
| --- | --- | --- |
| Original | Passed, zero warnings | One surface group. Two topology, ten contact, two separation and three self-intersection checks. |
| Side rows reduced from 21 to 10 | Passed, zero warnings | One group. The brief reported 308 removals, zero changed survivors and no close-up. |
| All side stamps moved inside the host | Passed with W403 | 589 surface groups. The brief identified 588 changed copies and zero visibility on a selected example. |

The tests had no requirement for visible pattern coverage. Intentional removal should remain possible. When instances disappear, use the previous revision's projected bounds to show a matched before/after crop, report visible affected area and let the author protect an accepted region. Test both a real deletion and equivalent regrouping with unchanged pixels. The latter should stay quiet. This also addresses the [espresso handle](LineaBar-Engineering-Feedback.md) and [earbud profile](roadmap.md) lessons. Each needs a view and a check that answer the actual criticism.

## Where the file budget went

Counts use o200k_base on contiguous lines of the delivered file. The 413 shared tokens count the whole imported library. Session context, browser latency and independent visual scores were not measured.

| Source lines | Contents | Tokens |
| --- | --- | ---: |
| 1–13 | Setup, references and finishes | 253 |
| 14–76 | Two main forms and adjacent pieces | 1,191 |
| 77–140 | Small fittings and controls | 1,860 |
| 141–171 | Surface pattern | 471 |
| 172–198 | Marks and badges | 872 |
| 199–220 | Studio and six cameras | 677 |
| 221–223 | Checks | 99 |
| Shared | electronics.mesh | 413 |
| **Total** | **As reported by mw cost** | **5,836** |

The 1,128 pattern pieces accounted for 91% of instances and 4.1% of triangles. Keep their geometry available for close-ups. Expose one selectable pattern with indexed exceptions and a host-relative layout. The expensive part in source was placing fittings. A reusable oriented face with a local sketch, depth, repetition, exclusions and contact intent would let one declaration drive placement and review. A scoped photo frame could also carry the scale, origin and downward image axis once. The entry contains 418 occurrences of `*u`. Removing those characters in a tokenizer experiment saved 425 tokens before any replacement syntax. That text was not a valid alternative model.

## What to measure next

Measure total input, images, tool responses, generated text, retries and elapsed time to a visually accepted edit. Record source size separately. At review time show reference, clay and final finish at the same crop. Mark estimated depth and unresolved surfaces. The browser looked darker than Cycles here, so compare a fixed camera with matched lighting before diagnosing a finish. Preserve the existing CLI and the editable file as the source of truth. A short agent response can link to the full reports.
