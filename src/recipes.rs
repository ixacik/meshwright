//! Small offline task index. Each answer includes a runnable example.
const RECIPES: &[(&str, &str)] = &[
    (
        "organic continuous skin branch root implicit cat sculpt ear eyelid aperture tail seamless field blend",
        "Compose egg and tube in a fn. Blend with smin(a,b,width). Use implicit with refine near a small opening and topology(skin) to reject tunnels. Pick the actual surface for its active controls.\n./mw check examples/BranchStudy.mesh\n./mw guide implicit",
    ),
    (
        "fur hair strand groom carpet paint tabby pigment portrait studio shot light photography appearance",
        "Drive paint and strands with shared local functions. Use avoid to exclude a region and density to keep distant roots stable. Reuse a studio across shots.\n./mw render examples/ScottishFoldNative.mesh --engine cycles --shot portrait --groom-scale .05 --samples 8\n./mw guide appearance",
    ),
    (
        "cloth drape settle gravity rope cable catenary sag pinned leaf forest scatter joints skinning sheet construction layout",
        "Build a grid with grid_sample, settle it against supports and use sheet for thickness. Use sprout and skin for branches with attached leaves.\n./mw check examples/FieldStudio.mesh\n./mw guide construction",
    ),
    (
        "stream sector tile distance budget large landscape world",
        "Keep independent parts in named sectors with bounds and triangle limits. Compare the selected resource paths after a local change.\n./mw stream examples/FieldStudio.mesh -.13 .12 .05 .02 15000\n./mw guide world",
    ),
    (
        "vehicle car glass window pane windshield roof pillar glazing wavy refraction taper seal",
        "Shape the glass independently. Give the painted skin a .region and use .pane to blend the opening toward the glass. Leave a strip of the skin between windows for a tapered pillar. Inspect reflected stripes separately from transmitted lines.\n./mw critique examples/CoachworkStudy.mesh --part window_cover --limit 1\n./mw guide regions",
    ),
    (
        "badge stretch lettering emblem rigid insert vent cavity opening stamp decal recess recesses",
        "Keep raised letters in one tangent frame. Declare .rigid and measure their bearing land with .seat. Use print_on for a conforming transfer. A recessed outlet needs a region with a wall, lip and floor.\n./mw explore examples/CoachworkStudy.mesh vent=.08,.14,.17 --out target/vents --view front\n./mw guide realism",
    ),
    (
        "lamp wrap lens housing led optics rear taillight lights reflector",
        "Wrap the lens on a region. Attach the rigid internals to one carrier so a shoulder edit preserves emitter spacing. See lamp_bank in examples/components/coachwork.mesh.\n./mw explain examples/CoachworkStudy.mesh rear_carrier\n./mw guide regions",
    ),
    (
        "smooth fair polish surfacing panel sculpt crease crown dent bodywork transition protect",
        "Start with rails and a patch. Polish only the area that needs it and protect the surrounding features. Compare reflected light bands from a fixed angle.\n./mw explore examples/CoachworkStudy.mesh roof=14,23 haunch=24,36 --out target/shoulders --pass zebra\n./mw guide patch",
    ),
    (
        "jack screw connector pocket socket fit interference mount seat collision clip clipping floating contact",
        "Derive a matching pocket with .nest. Check the footprint with .seat, then inspect the whole assembly for crossings and access.\n./mw critique examples/stratocaster.mesh --part guitar_output_cup --limit 1\n./mw guide realism",
    ),
    (
        "spacing constraint constrain solve align distance offset angle position preserve protect automatic fit",
        "Set an anchor target and bound the editable controls. Distances use mm, angles use degrees and axes follow the first anchor. Freeze unrelated parts with protect.\n./mw solve examples/motor.mesh examples/motor.solve.json\n./mw guide intelligence",
    ),
    (
        "where nearby space local frame spatial attached attach neighbor find memory hierarchy",
        "Start with large groups. Focus on an individual part, then probe another surface along a local axis.\n./mw understand examples/motor.mesh --part body --limit 4\n./mw space examples/motor.mesh body --anchor top",
    ),
    (
        "reference trace image photo outline silhouette contour mask match camera calibrate inverse",
        "Use trace on a rectified mask to extract an editable outline. Keep a second angle outside the fit. Use scripts/trace.html to identify landmarks in photographs.\n./mw guide intelligence\n./mw guide matching",
    ),
    (
        "why source explain influence dependency generator parameter expression modifier change control edit",
        "Read the declaration chain, then perturb controls independently and compare projected movement with changes elsewhere.\n./mw explain examples/motor.mesh shoulder\n./mw influence examples/motor.mesh body.top length=2 radius=1 --view front",
    ),
    (
        "variants explore compare move pixel nudge alternative version edit choose",
        "Compare candidates from one camera, then use apply with the chosen literals and a new sibling path. For a known pixel correction, solve directly.\n./mw nudge examples/motor.mesh body.top 3 0 length=300,340 --view front --protect rail\n./mw guide intelligence",
    ),
    (
        "python formula math numpy generator script session api parametric",
        "Use native fn blocks for expressions and reusable .mesh operators. Run mw ops to inspect signatures. The optional Python Session supports existing automation.\n./mw guide construction\n./mw guide python",
    ),
    (
        "blender cycles lighting realistic render studio live",
        "Use the managed Blender scene for Cycles and preserve local look development with --update.\n./mw render examples/motor.mesh --engine cycles --studio product --samples 8\n./mw blender --help",
    ),
    (
        "defect inspect quality critique coverage verify error hidden wrong check review zebra",
        "Read failed constraints first, then the untested categories. Compare the highest ranked feature in isolation and in the assembly.\n./mw critique examples/motor.mesh --limit 2\n./mw guide doctor",
    ),
    (
        "library component reuse reusable fastener bracket hardware electronics hinge articulated span flexible",
        "Look in examples/components for assembly, coachwork, controls and electronics. Make repeated members a component and keep moving parts on named axes.\n./mw guide assembly\n./mw guide composition",
    ),
];
pub fn lookup(query: &str) -> Option<String> {
    let s = query.to_ascii_lowercase();
    let words = s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<std::collections::BTreeSet<_>>();
    let mut ranked = RECIPES
        .iter()
        .filter_map(|(keys, answer)| {
            let score = keys
                .split_whitespace()
                .filter(|k| {
                    words.contains(k) || words.iter().any(|w| w.strip_suffix('s') == Some(*k))
                })
                .count();
            (score > 0).then_some((score, *answer))
        })
        .collect::<Vec<_>>();
    ranked.sort_by_key(|row| std::cmp::Reverse(row.0));
    (!ranked.is_empty()).then(|| {
        ranked
            .into_iter()
            .take(3)
            .map(|row| row.1)
            .collect::<Vec<_>>()
            .join("\n\n")
    })
}
