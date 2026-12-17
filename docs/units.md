# Check dimensions in .mesh expressions

Put `check_units()` first in the asset body. Includes inherit it. The directive only affects source analysis. Output asset JSON still contains metres and degrees as plain numbers, and existing files without the directive keep their usual behaviour.

```text
asset Bracket:
    check_units()
    paint = material("#516173")
    fn diagonal(a,b=40mm):
        area = a*a + b*b
        return sqrt(area)
    ratio = 60mm / 0.03m
    span = diagonal(30mm) + 1m
    plate = box(span*ratio,2cm,40mm).rotate(y=atan2(3mm,4mm)).material(paint)
```

The plate is 2.1 m wide. Change `1m` to `1deg` and the parser will identify the line and report incompatible length and angle. Inside a called function or component, diagnostics also include the call location, declaration and block line. Run the normal `./mw check FILE.mesh` command or leave live preview open.

The pass follows scalar parameters, defaults, locals and results of directly called functions and components through included files. Length suffixes are `mm`, `cm` and `m`. Angles use `deg`. Bare numbers remain compatible with either in addition and act as scale factors in products. Multiplication and division combine unit powers. Explicit length divided by length is a unitless ratio. Square roots require even powers. Common trig, min/max, clamp, absolute value and rounding operations, box, cylinder, ring, offset and rotation have scalar rules.

Array elements are inspected as expressions, but indexing, loop variables, callbacks and unrecognised built-in results have unknown units. Unknown results can hide a mismatch. A successful check only covers the supported expressions. For stricter coverage, write critical calculations as directly called scalar functions with explicit units. The pass is bounded to 100,000 expression visits per top-level declaration and depth 64.

Run `cargo test --lib --locked language::dimensions::tests` for arithmetic, include diagnostics and legacy syntax.
