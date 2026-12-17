import Foundation
import simd

// Residual motion after stabilization. The controller still owns collision and
// aim. Feed the resulting optical axis to both the touch ray and the renderer.
struct Handheld {
  typealias Vector = SIMD3<Float>
  struct Pose {
    let eye, dir: Vector
    var roll: Float? = nil  // nil selects the steady inspection camera
  }

  private var lastTime: Double?
  private var position = Vector.zero, heading = Vector.zero
  private var stridePhase: Float = 0
  private var gait: Float = 0
  private var pan: Float = 0
  private var aim = Vector.zero

  mutating func sample(
    eye: Vector, dir: Vector, seconds: Double, zoom: Float = 1, walking: Bool = true
  ) -> Pose {
    let dt = Float(seconds - (lastTime ?? seconds))
    let delta = eye - position
    let right = normalize(cross(dir, abs(dir.y) < 0.99999 ? Vector(0, 1, 0) : Vector(0, 0, 1)))
    let up = cross(right, dir)
    if dt <= 0 || dt > 0.18 || length(delta) > 0.36 || distance(heading, dir) > 0.28 {
      // Presets, pauses and new takes must not sweep through the previous shot.
      gait = 0
      pan = 0
      stridePhase = 0
      aim = dir
    } else {
      let speed = walking ? hypot(delta.x, delta.z) / dt : 0
      gait += (min(1.35, speed / 1.27) - gait) * (1 - exp(-10 * dt))
      stridePhase += dt * min(8.3, 5.65 * pow(max(0, speed / 1.27), 0.48))
      if stridePhase > 2 * .pi { stridePhase -= 2 * .pi }
      let turn = dot(dir - heading, right) / dt
      pan += (min(2, max(-2, turn)) - pan) * (1 - exp(-8 * dt))
      aim = normalize(aim + (dir - aim) * (1 - exp(-30 * dt)))
    }
    position = eye
    heading = dir
    lastTime = seconds

    // Slow wrist corrections, breathing and a little higher frequency tremor.
    let t = Float(seconds)
    let sway = sin(stridePhase), step = sin(2 * stridePhase - 0.65)
    let breath = sin(t * 1.67 + 0.32 * sin(t * 0.83))
    let x = 0.0048 * sin(1.23 * t) + 0.0016 * sin(4.84 * t) + 0.00032 * sin(37 * t)
    let y = 0.0038 * breath + 0.0014 * sin(6.7 * t) + 0.00025 * sin(45.1 * t)
    let roll = 0.007 * sin(t * 1.49) + 0.0026 * sin(t * 4.7) - 0.009 * pan + 0.006 * gait * sway
    let shift = right * (0.003 * sin(2.31 * t) + 0.012 * gait * sway)
      + up * (0.003 * breath + 0.009 * gait * step)
    let tilt = right * (x + 0.0025 * gait * sway) + up * (y - 0.002 * gait * step)
    return Pose(eye: eye + shift, dir: normalize(aim + tilt / sqrt(zoom)), roll: roll)
  }
}
