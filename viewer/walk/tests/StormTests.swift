// swiftc -O viewer/walk/Storm.swift viewer/walk/tests/StormTests.swift -o target/storm-tests && target/storm-tests
import Foundation

@main
struct StormTests {
  static func main() {
    precondition(Storm.frame(2.99).y == 0)
    precondition(Storm.frame(3).y == 1 && Storm.frame(3).z == 1)
    precondition(Storm.frame(3.16).y > Storm.frame(3.14).y)
    precondition(Storm.frame(5).y == 0)
    var onsets = [Int]()
    var previous: Float = 0
    for frame in 0..<14400 {
      let pulse = Storm.frame(Double(frame) / 60)
      precondition((0...1).contains(pulse.y) && (0...1).contains(pulse.z))
      if previous == 0 && pulse.y > 0 { onsets.append(frame) }
      previous = pulse.y
    }
    precondition(onsets.count == 12)
    let intervals = zip(onsets.dropFirst(), onsets).map { $0 - $1 }
    precondition(Set(intervals).count > 5 && intervals.allSatisfy { (720...1680).contains($0) })

    var a = WindowRain()
    var b = a
    let initial = a.instances
    for frame in 1...600 {
      a.advance(to: Double(frame) / 60)
      if frame % 2 == 0 { b.advance(to: Double(frame) / 60) }
    }
    precondition(a.instances == b.instances && a.instances != initial)
    precondition(a.beads.contains { $0.v.y > 60 })
    precondition(a.beads.contains { $0.v.y == 0 })
    precondition(a.beads.allSatisfy { $0.radius > 0 && $0.p.x.isFinite && $0.p.y.isFinite })
    precondition(a.instances.count > a.beads.count)
    a.advance(to: 0)
    precondition(a.instances == initial)
    print("Storm timing, rain motion, film and repeatability passed")
  }
}
