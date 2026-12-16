import AppKit
import MetalKit
import simd

// Coordinates follow the Meshwright source: Y up, X toward the window, Z toward the TV.
private struct WalkFloor {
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
    private var obstacles: [Footprint] = []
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
            "dt_oak_table_dt_face", "dt_near_dt_seat", "dt_far_dt_seat",
            "av_counter", "av_floor_av_mid", "av_fan_av_shaft",
            "door_pane_1", "door_stile_0", "door_stile_1", "sill"
        ]
        for (name, (a, b)) in bounds {
            guard bodies.contains(name) || name.hasPrefix("chair_pad_") ||
                    name.hasPrefix("av_fan_av_basket_av_ring") ||
                    name.hasPrefix("av_fan_av_foot") || name.hasPrefix("lr_")
                    else { continue }
            obstacles.append(Footprint(low: Point(a.x, a.z), high: Point(b.x, b.z)))
        }
    }

    func clear(_ p: Point) -> Bool {
        let r = Point(repeating: radius)
        return simd_clamp(p, low + r, high - r) == p &&
            !obstacles.contains { $0.contains(p, radius: radius) }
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

final class WalkView: MTKView {
    // Entry, workstation, bed and window, media wall, dining nook.
    private static let views: [(SIMD3<Float>, SIMD3<Float>)] = [
        ([-0.65, 1.56, 1.95], [0.32, 0.93, 0]),
        ([-0.29, 1.29, 0.92], [0, 0.94, -0.13]),
        ([0.57, 1.51, 1.67], [2.28, 1.02, 0.42]),
        ([0.88, 1.46, 1.28], [1.32, 1.01, 2.66]),
        ([-0.38, 1.51, 1.74], [-1.22, 0.86, 0.99])
    ]

    var eye = SIMD3<Float>(-0.65, 1.56, 1.95)
    var yaw: Float = atan2(0.97, 1.95)
    var pitch: Float = atan2(-0.63, hypot(0.97, 1.95))
    private(set) var looking = false
    private(set) var flying = false
    var onAction: ((String) -> Void)?
    private var floorPlan = WalkFloor()
    private var held: Set<UInt16> = []
    private var eyeHeight: Float = 1.56
    private var wasAcceptingMoves = false
    private var fast = false
    private var position: SIMD2<Float> {
        get { SIMD2(eye.x, eye.z) }
        set { eye.x = newValue.x; eye.z = newValue.y }
    }

    func setBounds(_ bounds: [String: (SIMD3<Float>, SIMD3<Float>)]) {
        floorPlan = WalkFloor(bounds)
        if !flying { position = floorPlan.landing(position) }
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
                center.addObserver(self, selector: #selector(lostFocus(_:)), name: notice, object: newWindow)
            }
            center.addObserver(self, selector: #selector(lostFocus(_:)),
                               name: NSApplication.didResignActiveNotification, object: nil)
        }
    }

    @objc private func lostFocus(_ note: Notification) { releaseLook() }

    override func resignFirstResponder() -> Bool {
        releaseLook()
        return super.resignFirstResponder()
    }

    override func mouseDown(with event: NSEvent) {
        guard let window, window.makeFirstResponder(self), !looking,
              CGAssociateMouseAndMouseCursorPosition(0) == .success else { return }
        wasAcceptingMoves = window.acceptsMouseMovedEvents
        window.acceptsMouseMovedEvents = true
        NSCursor.hide()
        looking = true
    }

    func releaseLook() {
        held.removeAll()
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
        guard looking else { super.mouseMoved(with: event); return }
        turn(Float(event.deltaX) * 0.0025, Float(event.deltaY) * -0.0025)
    }
    override func mouseDragged(with event: NSEvent) { mouseMoved(with: event) }
    override func rightMouseDragged(with event: NSEvent) { mouseMoved(with: event) }
    override func cancelOperation(_ sender: Any?) { releaseLook() }

    private func go(_ index: Int) {
        let (origin, target) = Self.views[index]
        flying = false
        held.removeAll()
        eye = origin
        position = floorPlan.landing(position)
        eyeHeight = eye.y
        let d = target - eye
        yaw = atan2(d.x, -d.z)
        pitch = atan2(d.y, hypot(d.x, d.z))
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if event.modifierFlags.contains(.command), event.keyCode == 15 {
            if !event.isARepeat { onAction?("reload") }
            return true
        }
        return super.performKeyEquivalent(with: event)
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
        // Hardware positions preserve movement bindings across keyboard layouts.
        switch event.keyCode {
        case 53: releaseLook() // Escape
        case 4: onAction?("hud") // H
        case 3: // F
            flying.toggle()
            if !flying {
                position = floorPlan.landing(position)
                eyeHeight = 1.56
            }
        case 15, 18: go(0) // R or 1
        case 19: go(1)
        case 20: go(2)
        case 21: go(3)
        case 23: go(4)
        case 0, 1, 2, 8, 12, 13, 14, 123...126: held.insert(event.keyCode)
        default: super.keyDown(with: event)
        }
    }

    override func keyUp(with event: NSEvent) {
        held.remove(event.keyCode)
    }

    func step(_ dt: Float) {
        guard dt.isFinite, dt > 0 else { return }
        let seconds = min(dt, 0.1)
        func axis(_ plus: UInt16, _ minus: UInt16) -> Float {
            (held.contains(plus) ? 1 : 0) - (held.contains(minus) ? 1 : 0)
        }
        turn(axis(124, 123) * 1.8 * seconds, axis(126, 125) * 1.4 * seconds)
        let crouching = held.contains(8) && !flying
        let speed: Float = fast ? 2.5 : (crouching ? 0.63 : 1.27)
        let stride = speed * seconds
        let right = SIMD3<Float>(cos(yaw), 0, sin(yaw))
        let tilt = flying ? pitch : 0
        let forward = SIMD3<Float>(sin(yaw) * cos(tilt), sin(tilt), -cos(yaw) * cos(tilt))
        var move = forward * axis(13, 1) + right * axis(2, 0)
        if flying { move.y += axis(14, 12) }
        move *= stride / max(1, simd_length(move))
        if flying {
            eye += move
        } else {
            let height: Float = crouching ? 0.98 : eyeHeight
            eye.y += (height - eye.y) * (1 - exp(-13 * seconds))
            position = floorPlan.walk(from: position, by: SIMD2(move.x, move.z))
        }
    }
}
