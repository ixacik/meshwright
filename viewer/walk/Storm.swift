import Foundation
import simd

// One clock for the discharge, the illuminated clouds and the light entering the room.
// Jitter the onset within each interval so successive storms don't pulse on a metronome.
enum Storm {
  static func frame(_ seconds: Double) -> SIMD4<Float> {
    // A long dark interval between discharges, 12 to 28 seconds apart.
    let period = 20.0
    let cycle = floor(seconds / period)
    var seed = UInt32(truncatingIfNeeded: Int(cycle)) &* 2_654_435_769
    seed = (seed ^ (seed >> 16)) &* 0x7feb_352d
    seed ^= seed >> 15
    let shift = Float(seed & 65535) / 65535
    let age = Float(seconds - cycle * period) - (3 + 8 * shift)
    var flash: Float = 0
    var channel: Float = 0
    if age >= 0 && age < 1.6 {
      let echo = age - (0.15 + 0.13 * shift)
      let second: Float = echo < 0 ? 0 : 0.64 * exp(-echo * 12)
      channel = exp(-age * 9) + second
      flash = 0.73 * channel + 0.27 * exp(-age * 3.8)
    }
    return SIMD4(Float(seconds), flash, channel, Float(seed >> 16) / 65535)
  }
}

// Millimetres on the exposed upper glass, +y down. Volume is measured in units
// of one 1 mm radius cap. A spatial grid keeps contact tests local even in a downpour.
struct WindowRain {
  struct Bead {
    var p, v: SIMD2<Float>
    var radius, pin, life, trail: Float
    var next = -1
    var volume: Float { radius * radius * radius }
  }
  // Short-lived film in the exact path of a runner, before it contracts
  // into satellite beads. Store one segment per simulation step.
  private struct Film {
    let a, b: SIMD2<Float>
    let radius: Float
    var life: Float
  }
  private var tracks = [Film]()
  private(set) var beads = [Bead]()
  private var seed: UInt32 = 7189
  private var heads = [Int](repeating: -1, count: 152 * 42)
  private var tick = 0

  private mutating func random() -> Float {
    seed = seed &* 1_664_525 &+ 1_013_904_223
    return Float(seed >> 8) / 16_777_216
  }

  init() {
    for _ in 0..<4200 { impact() }
    for _ in 0..<100 { step() }
  }

  private mutating func impact() {
    let x = random() * 2304
    let runner = random() < 0.038
    let p = SIMD2(x, random() * (runner ? 85 : 576))
    let size = random()
    let radius = runner ? 3.2 + size * 1.25 : 0.48 + 2.45 * size * size
    let v = SIMD2<Float>(random() * 20, runner ? 64 : 0)
    beads.append(
      Bead(
        p: p, v: v, radius: radius, pin: 2.6 + random() * 1.2,
        life: 9 + random() * 22, trail: 0))
  }

  // Rewind for repeatable headless captures. After an offscreen pause, resume
  // with a bounded catch-up instead of simulating an unbounded queue of impacts.
  mutating func advance(to seconds: Double) {
    let goal = Int((seconds * 60).rounded(.down))
    if goal < tick { self = WindowRain() }
    tick = max(tick, goal - 12)
    while tick < goal {
      step()
      tick += 1
    }
  }

  private mutating func step() {
    let dt: Float = 1 / 60
    heads.withUnsafeMutableBufferPointer { $0.update(repeating: -1) }
    for i in tracks.indices { tracks[i].life -= dt }
    tracks.removeAll { $0.life <= 0 }
    for _ in 0..<6 { impact() }
    for i in beads.indices {
      var drop = beads[i]
      drop.life -= dt
      if drop.life <= 0 {
        beads[i].radius = 0
        continue
      }
      if drop.life < 1 { drop.radius *= 0.966 }
      // Gravity scales with volume, contact-line retention with radius.
      // Moving water has a lower release threshold than a pinned bead.
      let pin = drop.pin * (drop.v.y > 8 ? 0.72 : 1)
      let drive = 9810 * max(0, 1 - pin * pin / max(0.01, drop.radius * drop.radius))
      drop.v.y += (drive - 22 * drop.v.y) * dt
      if drop.v.y > 8 {
        drop.v.x += (drop.v.y * (0.028 + 0.68 * (random() - 0.5)) - drop.v.x) * 0.26
      } else {
        drop.v.x *= 0.6
      }
      drop.p += drop.v * dt
      if drop.p.y < -10 || drop.p.y > 590 || drop.p.x < -5 || drop.p.x > 2310 {
        beads[i].radius = 0
        continue
      }
      let cell = 153 + Int(drop.p.x / 16) + Int(drop.p.y / 16) * 152
      for dy in -1...1 {
        for dx in -1...1 {
          var j = heads[cell + dy * 152 + dx]
          while j >= 0 {
            let otherIndex = j
            let other = beads[j]
            j = other.next
            let reach = drop.radius + other.radius
            if other.radius == 0 || distance_squared(drop.p, other.p) > reach * reach { continue }
            let volume = drop.volume + other.volume
            let fraction = other.volume / volume
            drop.p = mix(drop.p, other.p, t: SIMD2(repeating: fraction))
            drop.v = mix(drop.v, other.v, t: SIMD2(repeating: fraction))
            drop.radius = cbrtf(volume)
            drop.life = max(drop.life, other.life)
            beads[otherIndex].radius = 0
          }
        }
      }
      if drop.v.y > 55 {
        let start = beads[i].p
        let width = min(1.05, drop.radius * 0.24)
        tracks.append(Film(a: start, b: drop.p, radius: width, life: 0.34 + 0.22 * random()))
      }
      drop.next = heads[cell]
      heads[cell] = i
      beads[i] = drop
    }
    beads.removeAll { $0.radius <= 0.12 }
    // A sliding cap sheds water in its wake. Debit each satellite from the
    // parent so runners eventually slow, re-pin and wait for another impact.
    for i in beads.indices where beads[i].v.y > 30 {
      beads[i].trail += beads[i].v.y * dt
      if beads[i].trail < 6 { continue }
      var drop = beads[i]
      let r = min(drop.radius * 0.57, 0.55 + 1.48 * random())
      let p = drop.p - SIMD2<Float>(0, drop.radius * 2.2 + 3)
      drop.radius = cbrtf(drop.volume - r * r * r)
      drop.trail = 2 - 16 * random()
      beads[i] = drop
      beads.append(Bead(p: p, v: .zero, radius: r, pin: 3, life: 0.8 + random() * 1.5, trail: 0))
    }
  }

  var instances: [SIMD4<Float>] {
    var caps = beads.map { SIMD4($0.p.x, $0.p.y, $0.radius, min(1, $0.v.y / 360)) }
    for t in tracks {
      let count = max(1, Int(ceil(distance(t.a, t.b) / t.radius)))
      let radius = t.radius * min(1, t.life * 3)
      for j in 0..<count {
        let p = t.a + (t.b - t.a) * (Float(j) / Float(count))
        caps.append(SIMD4(p.x, p.y, radius, 0))
      }
    }
    return caps
  }
}
