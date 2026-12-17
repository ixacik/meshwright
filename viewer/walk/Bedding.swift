import Metal
import simd

// A local membrane tangent to the hand contact. Displacements are relative to
// the authored, gravity-settled folds. The outer ring stays pinned. W stores
// pile compression, which recovers more slowly than the cloth underneath.
struct Bedding {
  private typealias Q = SIMD4<Float>
  // Header and grid together fit in one inline Metal constant buffer.
  private(set) var samples = [SIMD4<Float>](repeating: .zero, count: 4 + 15 * 15)
  private var velocity = [V](repeating: .zero, count: 15 * 15)
  private var depth: Float = 0
  private var remainder: Float = 0
  private var center = V.zero, normal = V.zero
  private var right = V.zero, up = V.zero
  private var wasDown = false
  private(set) var held = false
  var active: Bool { samples[0].w > 0 }
  var travel: Float { dot(normal, xyz(samples[4 + 112])) }
  private func xyz(_ v: Q) -> V { V(v.x, v.y, v.z) }

  private mutating func begin(_ scene: WalkScene, _ eye: V, _ dir: V) {
    guard let cloth = scene.batches.first(where: { $0.name == "db_frote" }),
      let hit = cloth.geometry.hit(from: eye, direction: dir, limit: 1.22)
    else { return }
    for b in scene.batches where b.name != cloth.name && b.params.extra.x == 0 {
      if b.geometry.hit(from: eye, direction: dir, limit: hit.depth) != nil { return }
    }
    self = Bedding()
    held = true
    depth = hit.depth
    center = eye + dir * depth
    normal = hit.normal
    right = normalize(cross(abs(normal.y) > 0.9 ? V(0, 0, 1) : V(0, 1, 0), normal))
    up = cross(normal, right)
    samples[0] = Q(center, 25)  // 4 cm between masses
    samples[1] = Q(right, 0)
    samples[2] = Q(up, 0)
    samples[3] = Q(normal, 0)
  }

  mutating func step(_ scene: WalkScene, eye: V, dir: V, down: Bool, dt: Float) {
    if down && !wasDown { begin(scene, eye, dir) }
    wasDown = down
    guard active else { return }
    let drag = eye + dir * depth - center
    let amount = length(drag)
    if !down || amount > 0.42 { held = false }
    let pull = min(1, amount / 0.104)
    let tangent = drag - dot(normal, drag) * normal
    let target =
      tangent * min(0.65, 0.068 / max(0.001, length(tangent)))
      + normal * (-0.028 + 0.119 * pull)
    // The nap follows the hand and then combs back into place independently.
    let brush = tangent / max(0.06, length(tangent))
    let blend = 1 - exp(-(held ? 20 : 4) * max(0, dt))
    samples[1].w += blend * ((held ? dot(right, brush) : 0) - samples[1].w)
    samples[2].w += blend * ((held ? dot(up, brush) : 0) - samples[2].w)
    let step: Float = 1 / 120
    remainder += min(0.1, max(0, dt))
    while remainder >= step {
      remainder -= step
      advance(target: target, pull: pull, dt: step)
    }
  }

  private mutating func advance(target: V, pull: Float, dt: Float) {
    // Update all velocities before moving the nodes. Stretch springs resist
    // pulling across the fabric more strongly than lifting out of its plane.
    var moving = false
    for y in 1...13 {
      for x in 1...13 {
        let i = y * 15 + x
        let p = xyz(samples[4 + i])
        var force = -135 * p - 17 * velocity[i]
        for j in [i - 1, i + 1, i - 15, i + 15] {
          let offset = xyz(samples[4 + j]) - p
          let along = abs(i - j) == 1 ? right : up
          let edge = offset + along * (j > i ? 0.04 : -0.04)
          force += 720 * offset + 1160 * edge * (1 - 0.04 / max(0.004, length(edge)))
        }
        let r2 = Float((x - 7) * (x - 7) + (y - 7) * (y - 7))
        let grip: Float = held ? exp(-0.41 * r2) : 0
        force += grip * (1900 * (target - p) - 48 * velocity[i])
        velocity[i] += dt * force
        let pressure = grip * (1 - 0.64 * pull)
        let old = samples[4 + i].w
        let rate: Float = pressure > old ? 35 : 4.8
        samples[4 + i].w += (pressure - old) * rate * dt
        if length_squared(velocity[i]) > 1e-6 || samples[4 + i].w > 0.002 { moving = true }
      }
    }
    for i in velocity.indices { samples[4 + i] += Q(velocity[i] * dt, 0) }
    if !held && !moving { samples[0].w = 0 }
  }

  func encode(_ encoder: MTLRenderCommandEncoder) {
    samples.withUnsafeBytes { bytes in
      encoder.setVertexBytes(bytes.baseAddress!, length: bytes.count, index: 3)
    }
  }
}
