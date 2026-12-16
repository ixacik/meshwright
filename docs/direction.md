# Review the direction of a bend

Use a `bends` check when a mirrored curve would keep its size and smoothness but face the wrong way. Choose the frame of the parent object so the meaning of "out" follows the whole assembly. Orbiting the camera has no effect on the result.

For a cabinet with a pull that bows toward the cabinet's local +Z axis, add this to its [review plan](review.md).

```json
{
  "bends": [
    {
      "name": "Pull bows outward",
      "frame": "cabinet",
      "points": ["pull.start", "pull.waypoint(1)", "pull.end"],
      "toward": "+z",
      "min_rise": 0.012
    }
  ]
}
```

- **Frame and direction.** Use a retained instance name for `frame` and one of `+x`, `-x`, `+y`, `-y`, `+z`, `-z` for `toward`. Choose the cabinet as the frame to catch a pull installed upside down. Using the pull itself would rotate the expected direction along with it.
- **Points.** Give three distinct anchor names in start, sample, end order. Standard [anchors](AGENT.md) can belong to different instances. Within this check, `part.waypoint(i)` also selects a zero-based control point on the retained route of a sweep, profile sweep or pipe. The waypoint describes the route before corner rounding. For a test on the finished skin, use surface anchors instead. A bounds centre may fall in empty space.
- **Rise.** The line between the endpoints defines the chord. The reviewer removes any component of the requested direction parallel to the chord and normalizes the remainder. It measures the signed distance from the chord to the sample along this direction. The projected sample must fall strictly between the endpoints. Its rise must exceed 0.0001 mm and meet `min_rise` within 0.0001 mm. Plan distances are in metres. The minimum defaults to zero.
- **Coverage.** A single sample tests one location. To check several bends on one part, give each its own name and points. Each plan accepts up to 64 named bends.

## Reading the evidence

Run `./mw review FILE`. Inspect the `bends` array in the full report. Each measured bend has an orthographic clay PNG and a saved camera. The PNG isolates the instances listed in `isolated`. The white line joins the two endpoints. The cyan arrow shows the requested direction at a fixed display length. The amber arrow shows the measured rise at the sample. An amber dot marks a rise too small to draw as an arrow. For a single instance, replay the background with `./mw render FILE pull.png --view PATH/TO/bend-001.json clay pull`.

The report gives `rise_mm`, the sample's `fraction` along the chord and the world-space points. The `expected` and `observed` pairs store the arrow endpoints in metres. A reversed bend, flat sample, insufficient rise or sample beyond the endpoints **fails**. A missing instance at the current detail level, coincident endpoints or a direction parallel to the chord leaves the check **unchecked**. Both outcomes block a strict build. Invalid syntax and unknown anchors on existing instances are plan errors.
