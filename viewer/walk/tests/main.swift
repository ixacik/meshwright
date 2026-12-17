// Run from the checkout with
// swiftc viewer/walk/WalkKeys.swift viewer/walk/tests/main.swift -o target/walk-keys && target/walk-keys
var keys = WalkKeys()
// Corne firmware sends the HID codes for the resulting characters.
// An OS-level layout translates the corresponding matrix positions.
for (back, right, interact, up, fly, reset) in [(15, 1, 3, 14, 17, 35), (1, 2, 14, 40, 3, 15)]
  as [(UInt16, UInt16, UInt16, UInt16, UInt16, UInt16)]
{
  precondition(keys.press(code: 13, characters: "W") == .held)
  precondition(keys.press(code: right, characters: "s") == .held)
  precondition(keys.axis(.forward, .back) == 1 && keys.axis(.right, .left) == 1)
  precondition(keys.press(code: back, characters: "R") == .held)
  precondition(keys.press(code: 0, characters: "a") == .held)
  precondition(keys.axis(.forward, .back) == 0 && keys.axis(.right, .left) == 0)
  keys.release(code: 13)
  keys.release(code: right)
  precondition(keys.axis(.forward, .back) == -1 && keys.axis(.right, .left) == -1)
  precondition(keys.press(code: interact, characters: "f") == .interact)
  precondition(keys.press(code: interact, characters: "F") == .interact)
  precondition(!keys.contains(.up))
  precondition(keys.press(code: up, characters: "e") == .held && keys.contains(.up))
  keys.release(code: up)
  precondition(!keys.contains(.up))
  precondition(keys.press(code: 12, characters: "q") == .held && keys.contains(.down))
  precondition(keys.press(code: 8, characters: "c") == .held && keys.contains(.crouch))
  precondition(keys.press(code: fly, characters: "t") == .fly)
  precondition(keys.press(code: reset, characters: "P") == .camera(0))
  keys.clear()
  precondition(keys.axis(.forward, .back) == 0 && !keys.contains(.crouch))
}
precondition(keys.press(code: 11, characters: "b") == .camera(10))
precondition(keys.press(code: 2, characters: "d") == nil)
precondition(keys.press(code: 53, characters: nil) == .release)
precondition(keys.press(code: 124, characters: nil) == .held && keys.contains(.lookRight))
precondition(keys.press(code: 5, characters: "G") == .stats)
precondition(keys.press(code: 9, characters: "V") == .phone)
precondition(keys.press(code: 46, characters: "h") == .hints)
for (index, code) in ([18, 19, 20, 21, 23, 22, 26, 28, 25, 29] as [UInt16]).enumerated() {
  precondition(keys.press(code: code, characters: nil) == .camera(index))
}
print("Colemak-DH Matrix controls passed")
