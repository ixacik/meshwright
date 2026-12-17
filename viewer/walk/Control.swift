import AppKit
import MetalKit
import simd

// Coordinates follow the Meshwright source: Y up, X toward the window, Z toward the TV.
struct WalkFloor {
  typealias Point = SIMD2<Float>
  private struct Footprint {
    let low: Point
    let high: Point
    func contains(_ p: Point, radius: Float) -> Bool {
      let nearest = simd_clamp(p, low, high)
      return simd_distance_squared(nearest, p) < radius * radius
    }
  }

  private var low = Point(-1.70, -0.403)
  private var high = Point(3.12, 2.98)
  var doors = livingRoomOnly ? [] : WalkDoor.flat
  // Thresholds overlap the adjoining rooms by more than the player radius.
  private let spaces: [(Point, Point)] = [
    ([-2.08, 1.97], [-1.42, 2.77]), ([-3.65, 2.587], [-1.77, 5.36]),
    ([-6.72, 4.557], [-3.23, 5.36]), ([-5.95, -0.393], [-2.41, 2.517]),
    ([-7.10, 2.587], [-4.56, 4.487]), ([-4.92, 3.487], [-3.72, 4.487]),
    ([-4.1, 3.706], [-3.23, 4.487]), ([-4.076, 5.43], [-3.204, 6.66]),
    ([-4.03, 5.05], [-3.25, 5.76]), ([-1.70, 3.06], [1.75, 5.62]),
    ([-2.05, 4.69], [-1.39, 5.47]),
  ]
  private var obstacles: [Footprint] = []
  private var table: (Point, Float)?
  private let radius: Float = 0.105

  // Only solid furniture and the door block walking. Rugs, small items, cable
  // loops and the patterned floor must not accidentally close the aisle.
  init(_ bounds: [String: (SIMD3<Float>, SIMD3<Float>)] = [:]) {
    low.x = bounds["diningwall"]?.1.x ?? low.x
    low.y = bounds["wall"]?.1.z ?? low.y
    high.x = bounds["window_apron"]?.0.x ?? high.x
    high.y = bounds["tvwall"]?.0.z ?? high.y
    let bodies: Set<String> = [
      "desk", "chair_seat", "chair_lumbar", "guitar_body",
      "db_base", "db_core", "db_lip", "db_arm_0", "db_arm_1",
      "dt_near_dt_seat", "dt_far_dt_seat",
      "av_counter", "av_floor_av_mid", "av_fan_av_shaft",
      "ct_tower_deck", "ct_roller", "ct_tote_contents",
      "sill", "fo_wc_porcelain", "fo_wc_cistern", "fo_laundry_machine", "ba_sink", "fo_rack_bench",
      "kit_counter", "kit_dish", "kit_aisle_rad_cap", "kit_aisle_caddy", "gy_loftset_bed",
      "gy_trainerset_bike", "gy_storageset_shelf",
      "gy_loftset_bench", "gy_storageset_wardrobe", "gy_stepsset_steps",
    ]
    let furniture = [
      "br_desk", "br_cart", "br_chair", "br_mirror", "br_hamper",
      "br_bed", "br_wardrobe", "br_lounge", "br_storage", "br_tote", "br_curtain",
      "ba_trolley", "ba_chair", "ba_table", "ba_hamper", "kit_pantry_cart", "kit_base",
      "kit_aisle_bin",
      "gy_trainerset_base", "gy_stepsset_ladder", "gy_trainerset_postseat", "gy_stepsset_plank",
      "gy_trainerset_pedal",
    ]
    for (name, (a, b)) in bounds {
      if name == "dt_oak_table_dt_face" {
        table = (Point(a.x + b.x, a.z + b.z) * 0.5, (b.x - a.x) * 0.5)
      }
      guard
        bodies.contains(name) || name.hasPrefix("chair_pad_")
          || name.hasPrefix("av_fan_av_basket_av_ring") || name.hasPrefix("av_fan_av_foot")
          || name.hasPrefix("lr_")
          || (a.y < 1.38 && b.y > 0.12 && furniture.contains { name.hasPrefix($0) })
      else { continue }
      obstacles.append(Footprint(low: Point(a.x, a.z), high: Point(b.x, b.z)))
    }
  }

  // Fly over furniture while staying on the inside of the walls and trim.
  func flightPosition(_ eye: V) -> V {
    guard livingRoomOnly else { return eye }
    let r = Point(repeating: radius)
    var p = simd_clamp(Point(eye.x, eye.z), low + r, high - r)
    let inset = -1.423 + radius * sqrt(2)
    if p.x + p.y < inset { p += Point(repeating: (inset - p.x - p.y) / 2) }
    return V(p.x, min(2.62, max(0.06, eye.y)), p.y)
  }

  func clear(_ p: Point) -> Bool {
    let r = Point(repeating: radius)
    if let (center, size) = table, simd_distance(p, center) < size + radius { return false }
    // The chair and the guitar back onto a 45 degree return.
    let insideLiving =
      simd_clamp(p, low + r, high - r) == p
      && p.x + p.y >= -1.423 + radius * sqrt(2)
    if livingRoomOnly {
      return insideLiving && !obstacles.contains { $0.contains(p, radius: radius) }
    }
    // The bedroom and hall share a diagonal threshold with no wall on its east end.
    let bedroom = p - Point(-2.09, 2.267)
    let along = (bedroom.x - bedroom.y) / sqrt(2)
    let across = (bedroom.x + bedroom.y) / sqrt(2)
    let insideBedroom =
      p.x >= -5.95 + radius && p.x <= -1.77 - radius
      && p.y >= -0.393 + radius && p.y <= 2.517 - radius && across < -0.035 - radius
    let insideBevel = abs(along) < 0.39 - radius && abs(across) < 0.34
    let insideTurn = p.x > -2.41 && p.x < -1.77 - radius && across > 0.035 + radius && p.y < 2.85

    // Resolve the front recess in its local frame, including the narrower door stops.
    let entry = p - Point(-2.455, 5.93942)
    let side = dot(entry, Point(0.906308, -0.422618))
    let depth = dot(entry, Point(0.422618, 0.906308))
    let insideApproach =
      p.x >= -3.14 + radius && p.x <= -1.77 - radius
      && p.y >= 5.1 && depth < 0
    let insideLanding = abs(side) < 0.756 - radius && depth > -0.23 && depth < 1.195 - radius
    if depth > -0.035 && depth < 0.285 && abs(side) >= 0.471 - radius
      && (insideApproach || insideLanding)
    {
      return false
    }
    if !insideLiving && !insideBedroom && !insideBevel && !insideTurn
      && !insideApproach && !insideLanding
      && !spaces.contains(where: { simd_clamp(p, $0.0 + r, $0.1 - r) == p })
    {
      return false
    }
    if p.y >= 2.587 && p.x < -4.56 && simd_distance(p, Point(-4.571, 2.597)) < 1.006 {
      return false
    }
    if p.x < -4.14 && p.y > 5.36 { return false }
    if doors.contains(where: { $0.distance(p) < radius + 0.024 }) { return false }
    return !obstacles.contains { $0.contains(p, radius: radius) }
  }

  // Substeps stop a fast move crossing a thin surface. Resolving each axis
  // independently preserves motion parallel to an obstacle.
  func walk(from start: Point, by offset: Point) -> Point {
    let steps = max(1, Int(ceil(simd_length(offset) / 0.035)))
    let step = offset / Float(steps)
    var p = start
    for _ in 0..<steps {
      if clear(Point(p.x + step.x, p.y)) { p.x += step.x }
      if clear(Point(p.x, p.y + step.y)) { p.y += step.y }
    }
    return p
  }

  // Fly mode and live rebuilds can put the eye over furniture. Land on the
  // nearest clear floor instead of trapping the player or teleporting home.
  func landing(_ p: Point) -> Point {
    if clear(p) { return p }
    for i in 1...64 {
      for j in 0..<32 {
        let angle = Float(j) * Float.pi / 16
        let candidate = p + Point(cos(angle), sin(angle)) * (Float(i) * 0.04)
        if clear(candidate) { return candidate }
      }
    }
    return Point(-0.65, 1.95)
  }
}

// The GPU regression run and the keyboard shortcuts share the same cameras.
private let walkingHeight: Float = 1.40
let walkCameras: [(name: String, eye: V, focus: V)] = [
  ("Entrance", [-1.42, walkingHeight, 2.24], [0.65, 0.84, 0.43]),
  ("Desk", [-0.29, 1.18, 0.965], [0, 0.94, -0.06]),
  ("Window", [-0.55, walkingHeight, 1.36], [2.5, 0.84, 1.29]),
  ("Media", [0.96, walkingHeight, 1.20], [1.32, 1.06, 2.70]),
  ("Table", [-0.35, 1.24, 1.62], [-1.26, 0.8, 1.04]),
  ("Hall", [-2.63, walkingHeight, 2.82], [-2.59, 1.1, 5.98]),
  ("Kitchen", [-3.78, walkingHeight, 5.03], [-5.64, 1.1, 5.18]),
  ("Bedroom", [-3.17, walkingHeight, 1.81], [-4.62, 0.93, 0.99]),
  ("Bathroom", [-4.15, walkingHeight, 4.11], [-6.19, 1.05, 3.43]),
  ("Workout", [-1.57, walkingHeight, 5.07], [0.1, 1.1, 4.45]),
  ("Bedside", [2.51, 1.05, 1.21], [2.15, 0.53, 0.88]),
]

// Preserve the full-flat shortcut indices, including B for the bedside.
let livingCameraIndices = [0, 1, 2, 3, 4, 10]

final class WalkView: MTKView {
  var eye = walkCameras[0].eye
  var yaw: Float = 0
  var pitch: Float = 0
  private(set) var pressing = false
  private var zoomHeld = false
  private(set) var zoom: Float = 1
  private var initialized = false
  private(set) var looking = false
  private(set) var flying = false
  var onAction: ((String) -> Void)?
  private var floorPlan = WalkFloor()
  private var held = WalkKeys()
  private var eyeHeight = walkingHeight
  private var wasAcceptingMoves = false
  private var fast = false
  private var position: SIMD2<Float> {
    get { SIMD2(eye.x, eye.z) }
    set {
      eye.x = newValue.x
      eye.z = newValue.y
    }
  }

  func setBounds(_ bounds: [String: (SIMD3<Float>, SIMD3<Float>)]) {
    let existing = doors
    floorPlan = WalkFloor(bounds)
    floorPlan.doors = existing
    if !initialized {
      go(0)
      initialized = true
    } else if !flying {
      position = floorPlan.landing(position)
    }
  }

  var doors: [WalkDoor] { floorPlan.doors }
  private var selectedDoor: Int? {
    doors.candidate(from: position, heading: SIMD2(sin(yaw), -cos(yaw)))
  }
  var prompt: String? {
    guard !flying, let index = selectedDoor else { return nil }
    let door = doors[index]
    return "F  ·  " + (door.target == 0 ? "Open " : "Close ") + door.label.lowercased()
  }

  override var acceptsFirstResponder: Bool { true }
  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

  override func viewWillMove(toWindow newWindow: NSWindow?) {
    releaseLook()
    let center = NotificationCenter.default
    if let oldWindow = window {
      center.removeObserver(self, name: NSWindow.didResignKeyNotification, object: oldWindow)
      center.removeObserver(self, name: NSWindow.willCloseNotification, object: oldWindow)
      center.removeObserver(self, name: NSApplication.didResignActiveNotification, object: nil)
    }
    super.viewWillMove(toWindow: newWindow)
    if let newWindow {
      for notice in [NSWindow.didResignKeyNotification, NSWindow.willCloseNotification] {
        center.addObserver(
          self, selector: #selector(lostFocus(_:)), name: notice, object: newWindow)
      }
      center.addObserver(
        self, selector: #selector(lostFocus(_:)),
        name: NSApplication.didResignActiveNotification, object: nil)
    }
  }

  @objc private func lostFocus(_ note: Notification) { releaseLook() }

  override func resignFirstResponder() -> Bool {
    releaseLook()
    return super.resignFirstResponder()
  }

  override func mouseUp(with event: NSEvent) { pressing = false }
  override func mouseDown(with event: NSEvent) {
    if looking {
      pressing = true
      return
    }
    guard let window, window.makeFirstResponder(self), !looking,
      CGAssociateMouseAndMouseCursorPosition(0) == .success
    else { return }
    wasAcceptingMoves = window.acceptsMouseMovedEvents
    window.acceptsMouseMovedEvents = true
    NSCursor.hide()
    looking = true
  }

  override func rightMouseDown(with event: NSEvent) {
    window?.makeFirstResponder(self)
    zoomHeld = true
  }

  override func rightMouseUp(with event: NSEvent) { zoomHeld = false }

  func releaseLook() {
    pressing = false
    zoomHeld = false
    held.clear()
    fast = false
    guard looking else { return }
    looking = false
    window?.acceptsMouseMovedEvents = wasAcceptingMoves
    CGAssociateMouseAndMouseCursorPosition(1)
    NSCursor.unhide()
  }

  private func turn(_ dx: Float, _ dy: Float) {
    yaw = (yaw + dx).truncatingRemainder(dividingBy: 2 * .pi)
    pitch = min(1.54, max(-1.54, pitch + dy))
  }

  override func mouseMoved(with event: NSEvent) {
    guard looking else {
      super.mouseMoved(with: event)
      return
    }
    let sensitivity = 0.0025 / zoom
    turn(Float(event.deltaX) * sensitivity, -Float(event.deltaY) * sensitivity)
  }
  override func mouseDragged(with event: NSEvent) { mouseMoved(with: event) }
  override func rightMouseDragged(with event: NSEvent) { mouseMoved(with: event) }
  override func cancelOperation(_ sender: Any?) { releaseLook() }

  private func go(_ index: Int) {
    if livingRoomOnly && !livingCameraIndices.contains(index) { return }
    let (_, origin, target) = walkCameras[index]
    flying = false
    pressing = false
    zoomHeld = false
    zoom = 1
    held.clear()
    eye = origin
    position = floorPlan.landing(position)
    eyeHeight = eye.y
    let d = target - eye
    yaw = atan2(d.x, -d.z)
    pitch = atan2(d.y, hypot(d.x, d.z))
  }

  override func flagsChanged(with event: NSEvent) {
    fast = event.modifierFlags.contains(.shift)
    super.flagsChanged(with: event)
  }

  override func keyDown(with event: NSEvent) {
    guard !event.modifierFlags.contains(.command) else {
      super.keyDown(with: event)
      return
    }
    guard !event.isARepeat else { return }
    fast = event.modifierFlags.contains(.shift)
    switch held.press(code: event.keyCode, characters: event.charactersIgnoringModifiers) {
    case .release: releaseLook()
    case .stats: onAction?("stats")
    case .phone: onAction?("phone")
    case .hints: onAction?("hud")
    case .interact:
      if !flying, let i = selectedDoor { floorPlan.doors[i].target = 1 - doors[i].target }
    case .fly:
      flying.toggle()
      if !flying {
        position = floorPlan.landing(position)
      }
    case .camera(let index): go(index)
    case .held: break
    case nil: super.keyDown(with: event)
    }
  }

  override func keyUp(with event: NSEvent) {
    held.release(code: event.keyCode)
  }

  func step(_ dt: Float) {
    guard dt.isFinite, dt > 0 else { return }
    let seconds = min(dt, 0.1)
    let player = flying ? nil : position
    for i in floorPlan.doors.indices { floorPlan.doors[i].step(seconds, avoiding: player) }
    let goal: Float = zoomHeld ? 2.5 : 1
    zoom += (goal - zoom) * (1 - exp(-22 * seconds))
    if abs(goal - zoom) < 0.001 { zoom = goal }
    turn(
      held.axis(.lookRight, .lookLeft) * 1.8 * seconds / zoom,
      held.axis(.lookUp, .lookDown) * 1.4 * seconds / zoom)
    let crouching = held.contains(.crouch) && !flying
    let speed: Float = fast ? 2.5 : (crouching ? 0.63 : 1.27)
    let stride = speed * seconds
    let right = SIMD3<Float>(cos(yaw), 0, sin(yaw))
    let tilt = flying ? pitch : 0
    let forward = SIMD3<Float>(sin(yaw) * cos(tilt), sin(tilt), -cos(yaw) * cos(tilt))
    var move = forward * held.axis(.forward, .back) + right * held.axis(.right, .left)
    if flying { move.y += held.axis(.up, .down) }
    move *= stride / max(1, simd_length(move))
    if flying {
      eye = floorPlan.flightPosition(eye + move)
    } else {
      if !crouching {
        let adjustment = held.axis(.up, .down) * 0.25 * seconds
        eyeHeight = min(1.85, max(1.05, eyeHeight + adjustment))
      }
      let height: Float = crouching ? 0.98 : eyeHeight
      eye.y += (height - eye.y) * (1 - exp(-13 * seconds))
      position = floorPlan.walk(from: position, by: SIMD2(move.x, move.z))
    }
  }
}
