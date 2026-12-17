import simd

// A leaf rotates from its authored pose. The same segment controls picking,
// player clearance, and the transform for the entire assembly including glass.
struct WalkDoor {
  typealias Point = SIMD2<Float>
  let prefix: String
  let label: String
  let pivot: Point
  let width: Float
  let closed, opened, authored: Float
  var fraction: Float
  var target: Float

  init(
    _ prefix: String, _ label: String, _ hinge: Point, _ shut: Float, _ open: Float,
    width: Float = 0.787, startsOpen: Bool = true
  ) {
    self.prefix = prefix + "_"
    self.label = label
    pivot = hinge
    self.width = width
    closed = shut * .pi / 180
    opened = open * .pi / 180
    authored = startsOpen ? opened : closed
    fraction = startsOpen ? 1 : 0
    target = startsOpen ? 1 : 0
  }

  static let flat = [
    WalkDoor("door", "Living room", [-1.673, 2.785], 90, 13, width: 0.8),
    WalkDoor("fo_bathdoor", "Bathroom", [-3.654, 3.702], -90, 1, startsOpen: false),
    WalkDoor("fo_beddoor", "Bedroom", [-1.83261, 1.97588], 225, 160),
    WalkDoor("fo_utilitydoor", "Laundry", [-3.654, 2.655], -90, -4, startsOpen: false),
    WalkDoor("fo_wcdoor", "WC", [-3.244, 5.363], 180, 270, startsOpen: false),
    WalkDoor("fo_gymdoor", "Workout room", [-1.685, 4.687], -90, -3),
    WalkDoor(
      "fo_frontdoor", "Front door", [-2.83448, 6.25430], 25, -64, width: 0.95, startsOpen: false),
  ]

  var angle: Float { closed + (opened - closed) * fraction * fraction * (3 - 2 * fraction) }
  var axis: Point { Point(cos(angle), -sin(angle)) }
  var middle: Point { pivot + axis * (width / 2) }
  var delta: Float { angle - authored }
  func distance(_ p: Point) -> Float {
    let v = axis
    return simd_length(p - pivot - v * min(width, max(0, dot(p - pivot, v))))
  }

  mutating func step(_ seconds: Float, avoiding player: Point?) {
    // Limit angular advance even if the window lost frames. Resume as soon as
    // the player backs out of the swing, or let a second press reverse it.
    var time = min(seconds, 0.1)
    while target != fraction && time > 0 {
      let previous = fraction
      let step = min(time, 0.008) / 0.62
      fraction = target > previous ? min(target, previous + step) : max(target, previous - step)
      if let player, distance(player) < 0.129 {
        fraction = previous
        return
      }
      time -= 0.008
    }
  }
}

extension Array where Element == WalkDoor {
  func candidate(from eye: SIMD2<Float>, heading: SIMD2<Float>) -> Int? {
    var best: Float = 0.53
    var index: Int?
    for (i, door) in enumerated() {
      let v = door.middle - eye
      let d = simd_length(v)
      guard d < 1.65 else { continue }
      let score = dot(v, heading) / Swift.max(0.001, d) - d * 0.19
      if score > best {
        best = score
        index = i
      }
    }
    return index
  }
}
