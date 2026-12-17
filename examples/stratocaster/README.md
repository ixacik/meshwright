# Player Stratocaster in Buttercream

The [editable model](../stratocaster.mesh) depicts the exterior of Fender's right-handed Player Stratocaster, model 0144502534. The geometry is in metres with the strings facing +Z. Inside the player assembly, +Y points out of the body and −Z runs from the strap button toward the nut. The neck uses its own frame for the cross sections.

## References

- The [front photograph](https://www.fmicassets.com/Damroot/ZoomJpg/10001/0144502534_gtr_frt_001_rr.jpg) gives the body, guard and headstock curves. The drawing uses a 1600-pixel-wide reference and a transverse centre line at 258 pixels. The fret spacing takes priority over perspective in the photograph.
- The [rear photograph](https://www.fmicassets.com/Damroot/ZoomJpg/10001/0144502534_gtr_back_001_rl.jpg) guides the body relief, neck joint and rear plates.
- Fender's [front](https://www.fmicassets.com/Damroot/ZoomJpg/10001/0144502534_gtr_hdstckfrt_001_nr.jpg) and [rear](https://www.fmicassets.com/Damroot/ZoomJpg/10001/0144502534_gtr_hdstckbck_001_nr.jpg) headstock photographs guide the machine heads and markings. The script is drawn with material masks. The back carries a generic series marking to avoid copying an individual instrument's serial number.
- The [Fender service manual](https://www.fmicassets.com/Damroot/Original/10001/SM_014450XXXX_Player_Stratocaster_Rev_A.pdf) gives the hardware layout and nominal fret and neck dimensions. The [model specifications](https://www.scan.co.uk/products/fender-guitars-player-stratocaster-buttercream-sss-non-locking-tremolo-maple-fingerboard) identify the maple fingerboard, radius, finish and pickup configuration.

The finish and carved transitions are visual estimates. The controls and tremolo are static. Only the visible hardware and surfaces are modeled.

The shaft, square heel, fretboard extension and peghead share a continuous maple loft. The body route and heel use the same seat plane. Edit `heel_half` to widen the neck, route and pickguard opening together. The heel and both strap buttons have sampled seat checks. The upper button follows the local body normal. The two headstock transfers use `print_on` to keep the artwork independent of the maple grain. The saddle stamps use material relief on the saddle itself. See the [authoring notes](../../docs/Stratocaster-Engineering-Feedback.md) for what the checks cover.

## Rebuild

Run from the repository root.

```sh
./mw preview examples/stratocaster.mesh
./mw check examples/stratocaster.mesh --agent --brief --strict
./mw build examples/stratocaster.mesh --strict --summary
./mw doctor examples/stratocaster.mesh --require fits,visibility,contact,clearance,no_self_intersections,sculpts
```

For the optional studio images run `python examples/stratocaster/studio.py front 2800 20` with bpy installed. The other views are `body`, `bridge`, `head`, `rear` and `keys`. Use `heel`, `transition`, `profile`, `strap` and `saddles` to inspect the joints and markings. Lighting and a backdrop are added in the render scene. The GLB contains the guitar alone.
