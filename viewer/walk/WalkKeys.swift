// Colemak-DH Matrix. Match the emitted letter so a firmware layout and
// a macOS input source both work. Only key-up tracking uses the physical
// identity of a letter key, since modifiers can change while it is held.
struct WalkKeys {
  enum Motion: String {
    case forward = "w"
    case left = "a"
    case back = "r"
    case right = "s"
    case down = "q"
    case up = "e"
    case crouch = "c"
    case lookLeft, lookRight, lookDown, lookUp
  }

  enum Action: Equatable {
    case held, release, fly, hints, stats, interact, phone
    case camera(Int)
  }

  private var active = [UInt16: Motion]()

  mutating func press(code: UInt16, characters: String?) -> Action? {
    let key = characters?.lowercased() ?? ""
    let motion: Motion?
    switch code {
    case 53: return .release
    case 123: motion = .lookLeft
    case 124: motion = .lookRight
    case 125: motion = .lookDown
    case 126: motion = .lookUp
    default: motion = Motion(rawValue: key)
    }
    if let motion {
      active[code] = motion
      return .held
    }
    switch key {
    case "f": return .interact
    case "t": return .fly
    case "h": return .hints
    case "g": return .stats
    case "v": return .phone
    case "p": return .camera(0)
    case "b": return .camera(10)
    default:
      // Also accept the number row with Shift held while sprinting.
      switch code {
      case 18: return .camera(0)
      case 19: return .camera(1)
      case 20: return .camera(2)
      case 21: return .camera(3)
      case 23: return .camera(4)
      case 22: return .camera(5)
      case 26: return .camera(6)
      case 28: return .camera(7)
      case 25: return .camera(8)
      case 29: return .camera(9)
      default: return nil
      }
    }
  }

  mutating func release(code: UInt16) { active[code] = nil }
  mutating func clear() { active.removeAll(keepingCapacity: true) }
  func contains(_ motion: Motion) -> Bool { active.values.contains(motion) }
  func axis(_ plus: Motion, _ minus: Motion) -> Float {
    (contains(plus) ? 1 : 0) - (contains(minus) ? 1 : 0)
  }
}
