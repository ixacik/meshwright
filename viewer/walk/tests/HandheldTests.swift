// swiftc viewer/walk/Handheld.swift viewer/walk/tests/HandheldTests.swift -o target/handheld-tests && target/handheld-tests
import simd

@main
struct HandheldTests {
  static func main() {
    typealias V = SIMD3<Float>
    let forward = V(0, 0, -1)
    var a = Handheld(), b = Handheld(), flying = Handheld()
    var walkingPeak: Float = 0, idlePeak: Float = 0
    for frame in 0...180 {
      let seconds = Double(frame) / 60
      let eye = forward * (1.27 * Float(seconds))
      let pose = a.sample(eye: eye, dir: forward, seconds: seconds)
      let fly = flying.sample(eye: eye, dir: forward, seconds: seconds, walking: false)
      walkingPeak = max(walkingPeak, distance(pose.eye, eye))
      idlePeak = max(idlePeak, distance(fly.eye, eye))
      precondition(abs(length(pose.dir) - 1) < 0.00001 && abs(pose.roll!) < 0.02)
      if frame % 2 == 0 {
        let slower = b.sample(eye: eye, dir: forward, seconds: seconds)
        precondition(distance(slower.eye, pose.eye) < 0.0001)
        precondition(distance(slower.dir, pose.dir) < 0.0001)
      }
    }
    precondition(walkingPeak > 0.01 && walkingPeak < 0.023)
    precondition(idlePeak > 0.002 && idlePeak < 0.005)

    let turned = normalize(V(0.13, 0, -1))
    let start = forward * 3.81
    let pan = a.sample(eye: start, dir: turned, seconds: 3.016)
    precondition(pan.dir.x > 0 && pan.dir.x < turned.x)
    // Teleports and pauses clear all pan lag and previous footfalls.
    for time in [3.032, 4.0, 0.0] {
      var fresh = Handheld()
      let expected = fresh.sample(eye: .zero, dir: forward, seconds: time)
      let cut = a.sample(eye: .zero, dir: forward, seconds: time)
      precondition(cut.dir == expected.dir && cut.eye == expected.eye && cut.roll == expected.roll)
    }
    print("Handheld cadence, flight, stabilization and camera cuts passed")
  }
}
