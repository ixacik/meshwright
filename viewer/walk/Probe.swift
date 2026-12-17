import CoreImage
import Foundation
import MetalKit

// Headless regression path uses the same feed, material batches, camera, shaders
// and temporal history as the window, without displaying a desktop window.
func probe(root: URL, file: URL, output: URL, width: Int, changes: Int) throws {
  guard let device = MTLCreateSystemDefaultDevice() else { throw WalkError("Metal unavailable") }
  let renderer = try WalkRenderer(
    device, shader: root.appendingPathComponent("viewer/walk/Room.metal"))
  let live = LiveFeed(root: root, file: file, device: device)
  let height = width * 9 / 16
  let d = MTLTextureDescriptor.texture2DDescriptor(
    pixelFormat: .bgra8Unorm_srgb, width: width, height: height, mipmapped: false)
  d.usage = [.renderTarget, .shaderRead]
  let target = device.makeTexture(descriptor: d)!
  let ctx = CIContext(mtlDevice: device)
  try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
  var done = 0
  var failure: Error?
  live.onScene = { [weak live] scene in
    do {
      renderer.update(scene)
      var timings = [Double]()
      let plan = WalkFloor(scene.bounds)
      let presets = livingRoomOnly ? livingCameraIndices.map { walkCameras[$0] } : walkCameras
      var views =
        presets + [
          ("Finishes", V(0.19, 1.335, 1.966), V(0.672, 0.924, 2.682)),
          ("Purifier", V(0.855, 1.265, 1.79), V(0.772, 0.96, 2.671)),
          ("Rain", V(2.77, 1.99, 1.29), V(3.15, 2.05, 1.29)),
          ("Storm", V(1.48, 1.69, 1.37), V(3.15, 2.00, 1.29)),
          ("Lightning", V(1.48, 1.69, 1.37), V(3.15, 2.00, 1.29)),
          ("Flash", walkCameras[2].eye, walkCameras[2].focus),
          ("DeskFlash", walkCameras[1].eye, walkCameras[1].focus),
          ("Daybed", V(2.53, 1.47, 1.36), V(1.81, 0.57, 0.53)),
          ("Laptop", V(1.41, 0.91, 0.42), V(1.94, 0.67, 0.19)),
          ("Folds", V(2.27, 0.69, 1.18), V(2.07, 0.54, 0.8)),
          ("Pile", V(2.19, 0.626, 0.962), V(2.124, 0.542, 0.832)),
          ("Garden", V(0.31, 1.4, 1.76), V(1.37, 0, 1.76)),
          ("Wool", V(0.493, 0.072, 1.19), V(0.659, 0.009, 1.298)),
          ("Oak", V(-0.43, 0.245, 1.39), V(0.08, 0, 2.22)),
          ("Ceiling", V(-0.54, 1.4, 1.63), V(1.49, 2.71, 1.59)),
          // Look across the table to keep the backlight and both lamps in one frame.
          ("Evening", V(-1.54, 1.48, 1.24), V(1.46, 0.87, 1.18)),
          ("Lantern", V(1.42, 1.41, 1.73), V(0.218, 0.95, 2.74)),
          ("Corner", V(-0.49, 1.56, 1.47), V(-1.25, 1.06, 0.02)),
          ("EntryGlass", V(-0.49, 1.41, 1.91), V(-1.67, 1.1, 2.385)),
        ]
      if !livingRoomOnly {
        views += [
          ("Mirror", V(-5.65, 1.57, 3.58), V(-5.86, 1.58, 4.46)),
          ("BedroomDoor", V(-2.12, 1.52, 3.02), V(-2.03, 0.96, 2.14)),
          ("Front", V(-2.87, 1.50, 4.43), V(-2.94, 1.14, 5.92)),
        ]
      }
      let selection = ProcessInfo.processInfo.environment["MW_PROBE_VIEWS"]?.split(separator: ",")
        .map(String.init)
      if let selection {
        views = views.filter { selection.contains($0.0) }
        guard !views.isEmpty else { throw WalkError("No matching probe views") }
      }
      func save(_ filename: String) throws {
        let space = CGColorSpace(name: CGColorSpace.sRGB)!
        // Reading the sRGB Metal texture already decodes it to linear values.
        let linear = CGColorSpace(name: CGColorSpace.linearSRGB)!
        let image = CIImage(mtlTexture: target, options: [.colorSpace: linear])!.oriented(
          .downMirrored)
        try ctx.writePNGRepresentation(
          of: image, to: output.appendingPathComponent(filename), format: .RGBA8,
          colorSpace: space)
      }
      for (name, origin, focus) in views.prefix(changes > 1 ? 1 : views.count) {
        let start = plan.landing(SIMD2(origin.x, origin.z))
        guard plan.clear(start) else { throw WalkError("Blocked camera " + name) }
        let closeUp = ["Pile", "Wool", "Laptop", "Purifier", "Finishes"].contains(name)
        let zoom: Float = closeUp ? 2.5 : (name == "Evening" ? 0.82 : 1)
        let strike = ["Lightning", "Flash", "DeskFlash"].contains(name)
        let fixedEye =
          name == "Lightning" || name == "Storm" || name == "Rain" || closeUp || name == "Oak"
          || name == "Evening"
        let eye = fixedEye ? origin : V(start.x, origin.y, start.y)
        let end = plan.walk(from: start, by: SIMD2(0, -6))
        guard plan.clear(end) else { throw WalkError("Passed the wall") }
        let first = timings.count
        let env = ProcessInfo.processInfo.environment
        let take = name == "Purifier" && env["MW_PHONE_FRAMES"] == "1"
        let tour = name == "Entrance" && env["MW_PHONE_FRAMES"] == "1"
        let phone = env["MW_PHONE"] == "1" || ((tour || take) && env["MW_PHONE"] != "0")
        var handheld = Handheld()
        let movie = take || tour ||
          ProcessInfo.processInfo.environment["MW_STORM_FRAMES"] == "1"
          && ["Rain", "Lightning", "Flash"].contains(name)
        let steps = tour ? 240 : (movie ? 151 : 26)
        for step in 0..<steps {
          let t = Float(step) / 30
          var p = eye + V(Float(min(0, step - 7)) * 0.008, 0, 0)
          var aim = focus
          if take {
            // A short hand-held move along the front of the cabinet.
            let pan = sin(t * 0.86 - 1.45)
            p = eye + V(0.255 * pan, 0.09 * cos(t * 1.27), (phone ? -0.37 : -0.15) - 0.14 * pan)
            aim += V(0.007 * sin(t * 3.17), 0.005 * sin(t * 4.1), 0)
          }
          if tour {
            // Walk in, pause by the monitor, then turn toward the floor lamp.
            func ramp(_ a: Float, _ b: Float) -> Float {
              let u = min(1, max(0, (t - a) / (b - a)))
              return u * u * (3 - 2 * u)
            }
            let advance = ramp(0.35, 2.85)
            let turn = ramp(2.4, 6.6)
            let here = plan.walk(from: start, by: SIMD2(1.02, -0.81) * advance)
            p = V(here.x, eye.y - 0.1 * advance, here.y)
            let yaw = 0.78 - 0.39 * advance + 2.39 * turn - 0.12 * ramp(6.7, 7.9)
            aim = p + V(sin(yaw), -0.26 + 0.12 * sin(turn * .pi), -cos(yaw))
          }
          let seconds = movie
            ? Double(step) / 30 : (strike ? 3 + Double(step - 25) / 60 : Double(step) / 60)
          let dir = normalize(aim - p)
          let pose = phone
            ? handheld.sample(eye: p, dir: dir, seconds: seconds, zoom: zoom, walking: !take)
            : Handheld.Pose(eye: p, dir: dir)
          guard
            let command = renderer.draw(
              target, eye: pose.eye, dir: pose.dir, zoom: zoom, phoneRoll: pose.roll,
              seconds: seconds)
          else {
            throw WalkError("No command buffer")
          }
          command.waitUntilCompleted()
          if let error = command.error { throw error }
          if movie { try save(String(format: "%@-%03d.png", name, step)) }
          if step == 0, name == "Entrance", let live, done > 0 {
            let time = Date().timeIntervalSince1970 * 1000 - live.saved
            print("save to first rendered frame ms", Int(time), "of which build ms", live.buildMS)
          }
          if step > 1 { timings.append((command.gpuEndTime - command.gpuStartTime) * 1000) }
        }
        if movie { continue }
        if name == "Rain", ProcessInfo.processInfo.environment["MW_BLACKOUT"] != "1",
          renderer.settled(
            eye: eye, dir: normalize(focus - eye),
            size: CGSize(width: width, height: height), seconds: 0.5)
        {
          throw WalkError("Idle frame froze the rain")
        }
        print(
          renderer.resolution, name, renderer.draws, "draws", renderer.triangles,
          "submitted triangles")
        if ["Pile", "Folds", "Daybed", "Wool", "Garden", "Oak", "Rain", "Storm"].contains(name) {
          print(name, "median GPU ms", timings[first...].sorted()[12])
        }
        try save(name + ".png")
      }
      if selection == nil && changes == 1 {
        let camera = walkCameras[1]
        let direction = normalize(camera.focus - camera.eye)
        for step in 0..<38 {
          let factor: Float = step < 20 ? 2.5 : 1
          guard
            let cmd = renderer.draw(
              target, eye: camera.eye, dir: direction, zoom: factor, seconds: 0.5)
          else { throw WalkError("Zoom failed") }
          cmd.waitUntilCompleted()
          if let error = cmd.error { throw error }
          if step == 19 {
            let frame = CIImage(
              mtlTexture: target,
              options: [.colorSpace: CGColorSpace(name: CGColorSpace.linearSRGB)!])!.oriented(
                .downMirrored)
            try ctx.writePNGRepresentation(
              of: frame, to: output.appendingPathComponent("Zoom.png"), format: .RGBA8,
              colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!)
          }
        }
        guard
          renderer.settled(
            eye: camera.eye, dir: direction, size: CGSize(width: width, height: height),
            seconds: 0.5),
          !renderer.settled(
            eye: camera.eye, dir: direction, size: CGSize(width: width, height: height), zoom: 2.5,
            seconds: 0.5)
        else { throw WalkError("Zoom did not invalidate the idle frame") }
        let env = ProcessInfo.processInfo.environment
        if env["MW_BLACKOUT"] != "1" && env["MW_NO_LIGHTNING"] != "1",
          renderer.settled(
            eye: camera.eye, dir: direction,
            size: CGSize(width: width, height: height), seconds: 3)
        {
          throw WalkError("Lightning failed to wake the idle camera")
        }
        // The same idle camera must keep drawing while the fan is in view.
        let hub = "av_fan_av_basket_av_hub"
        if scene.bounds[hub] != nil {
          let rotor = scene.batches.filter { $0.geometry.bounds[hub] != nil }.first?.spins
          guard let rotor, let spin = rotor.last else { throw WalkError("Missing fan motion") }
          let moving = scene.batches.filter { $0.spins == rotor }.flatMap {
            $0.geometry.bounds.keys
          }
          guard moving.count == 6,
            moving.filter({ $0.hasPrefix("av_fan_av_basket_av_blades[") }).count == 5
          else { throw WalkError("Expected the hub and five blades to spin together") }
          let eye = spin.pivot + spin.axis * 0.6
          for step in 0..<20 {
            guard
              let cmd = renderer.draw(target, eye: eye, dir: -spin.axis, seconds: Double(step) / 60)
            else { throw WalkError("Fan draw failed") }
            cmd.waitUntilCompleted()
            if let error = cmd.error { throw error }
          }
          if renderer.settled(eye: eye, dir: -spin.axis, size: CGSize(width: width, height: height))
          {
            throw WalkError("Idle frame froze the fan")
          }
        }
      }
      if changes == 1 { try checkWalkthrough(scene) }
      if selection == nil && changes == 1 && !livingRoomOnly {
        let eye = V(-2.70, 1.41, 4.42)
        var doors = WalkDoor.flat
        doors[1].target = 1
        for step in 0...58 {
          doors[1].step(1 / 60, avoiding: nil)
          renderer.setDoors(doors)
          guard let cmd = renderer.draw(target, eye: eye, dir: normalize(V(-1.3, -0.32, -0.38)))
          else {
            throw WalkError("Door draw failed")
          }
          cmd.waitUntilCompleted()
          if let error = cmd.error { throw error }
          if [0, 18, 58].contains(step) {
            let frame = CIImage(
              mtlTexture: target,
              options: [.colorSpace: CGColorSpace(name: CGColorSpace.linearSRGB)!])!.oriented(
                .downMirrored)
            try ctx.writePNGRepresentation(
              of: frame,
              to: output.appendingPathComponent("Door-\(step).png"), format: .RGBA8,
              colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!)
          }
        }
      }
      if selection == nil && changes == 1, scene.bounds["db_fitted"] != nil {
        // Keep the camera fixed to compare the same patch through contact,
        // drag, release and recovery. Use the same input ray as the mouse.
        let eye = V(2.31, 0.79, 1.18)
        let center = V(2.15, 0.53, 0.88)
        let dir = normalize(center - eye)
        let movie = ProcessInfo.processInfo.environment["MW_BEDDING_FRAMES"] == "1"
        var press: Float = 0
        var lift: Float = 0
        for step in 0...148 {
          let slide = min(1, max(0, Float(step - 39) / 25))
          let ray = normalize(center + V(0.113, 0.037, 0) * slide - eye)
          renderer.touch(eye: eye, dir: ray, down: step >= 18 && step < 78, dt: 1 / 60)
          if step == 36 { press = renderer.bedding.travel }
          if step == 74 { lift = renderer.bedding.travel }
          if !movie && ![17, 36, 74, 148].contains(step) { continue }
          guard let cmd = renderer.draw(target, eye: eye, dir: dir, zoom: 1.55)
          else { throw WalkError("Sheet draw failed") }
          cmd.waitUntilCompleted()
          if let error = cmd.error { throw error }
          let frame = CIImage(
            mtlTexture: target, options: [.colorSpace: CGColorSpace(name: CGColorSpace.linearSRGB)!]
          )!.oriented(.downMirrored)
          try ctx.writePNGRepresentation(
            of: frame, to: output.appendingPathComponent(String(format: "Touch-%03d.png", step)),
            format: .RGBA8, colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!)
        }
        print(
          "Bedding press, lift, release (mm)", press * 1000, lift * 1000,
          renderer.bedding.travel * 1000)
        guard press < -0.01, lift > 0.035, !renderer.bedding.active,
          abs(renderer.bedding.travel) < 0.0002
        else {
          throw WalkError("Sheet did not press, lift and recover")
        }
      }
      timings.sort()
      done += 1
      print(
        "revision", done, scene.bounds.count, "parts", scene.batches.count, "batches", scene.reused,
        "reused",
        scene.batches.reduce(0) { $0 + $1.geometry.vertices.length + $1.geometry.indices.length },
        "geometry bytes", device.name, width, height, "median GPU ms", timings[timings.count / 2],
        "p95", timings[timings.count * 95 / 100])
      fflush(stdout)
    } catch { failure = error }
  }
  live.onStatus = { msg in
    print(["waiting", "building", "live"].contains(msg) ? msg : "error: " + msg)
    fflush(stdout)
    if changes == 1 && !["waiting", "building", "live"].contains(msg) { failure = WalkError(msg) }
  }
  live.start()
  let timeout = Date().addingTimeInterval(105)
  while failure == nil && done < changes && Date() < timeout {
    RunLoop.main.run(until: Date().addingTimeInterval(0.06))
  }
  live.stop()
  if let failure { throw failure }
  if done < changes { throw WalkError("Timed out waiting for scene") }
}

// Exercise the actual collision map, including the narrow turn past the
// utility cupboard. Require one continuous route, without flight or presets.
private func checkWalkthrough(_ scene: WalkScene) throws {
  typealias Point = SIMD2<Float>
  var plan = WalkFloor(scene.bounds)
  // Check the bevel independently of any furniture in the corner.
  let shell = WalkFloor()
  guard !shell.clear([-1.45, -0.12]), shell.clear([-1.23, 0.05]) else {
    throw WalkError("Dining corner does not follow the angled wall")
  }
  if livingRoomOnly {
    let exterior = ["fo_", "kit_", "ba_", "br_", "gy_"]
    guard plan.doors.isEmpty, scene.bounds["entry_return"] != nil,
      scene.bounds["entrance_foot"] != nil,
      !scene.bounds.keys.contains(where: { key in exterior.contains { key.hasPrefix($0) } }),
      !plan.clear([-1.85, 2.37]), !plan.clear([-2.71, 3.17]),
      plan.flightPosition([-3, 5, 2.37]).x > -1.70
    else { throw WalkError("Living room is not isolated") }
    for i in livingCameraIndices {
      let eye = walkCameras[i].eye
      let start = plan.landing(Point(eye.x, eye.z))
      guard plan.clear(start), plan.walk(from: start, by: [-6, 0]).x > -1.70 else {
        throw WalkError("Invalid living room route from " + walkCameras[i].name)
      }
    }
    print("Living room isolated, closed entrance and", livingCameraIndices.count, "presets checked")
    return
  }
  for i in plan.doors.indices {
    var door = plan.doors[i]
    guard scene.batches.contains(where: { $0.door == i }) else {
      throw WalkError("Missing door geometry for " + door.label)
    }
    door.fraction = 0
    door.target = 0
    let center = door.middle
    plan.doors[i] = door
    guard !plan.clear(center) else { throw WalkError("Walked through " + door.label) }
    door.fraction = 0.5
    let blocking = door.middle
    door.fraction = 0
    door.target = 1
    for _ in 0..<90 { door.step(1 / 60, avoiding: blocking) }
    guard door.fraction < 0.5 && door.distance(blocking) >= 0.129 else {
      throw WalkError("Swing crossed the player at " + door.label)
    }
    for _ in 0..<60 { door.step(1 / 60, avoiding: nil) }
    guard door.fraction == 1 else { throw WalkError("Door failed to resume") }
    plan.doors[i] = door
    if door.label != "Laundry", !plan.clear(center) {
      throw WalkError("Open doorway blocked at " + door.label)
    }
    door.target = 0
    for _ in 0..<60 { door.step(1 / 60, avoiding: nil) }
    guard door.fraction == 0 else { throw WalkError("Door failed to shut") }
  }
  // Walk the last metre through the front door in both directions.
  let startEntry = Point(-2.655, 5.51)
  let crossing = Point(0.55, 1.18)
  let closedDoors = WalkDoor.flat
  guard let selected = closedDoors.candidate(from: startEntry, heading: normalize(crossing)),
    closedDoors[selected].prefix == "fo_frontdoor_"
  else { throw WalkError("Front door cannot be selected from the hallway") }
  var entryPlan = WalkFloor(scene.bounds)
  entryPlan.doors[selected].target = 1
  for _ in 0..<60 { entryPlan.doors[selected].step(1 / 60, avoiding: startEntry) }
  let outside = entryPlan.walk(from: startEntry, by: crossing)
  guard distance(outside, startEntry + crossing) < 0.002,
    distance(entryPlan.walk(from: outside, by: -crossing), startEntry) < 0.002
  else { throw WalkError("Front door is inaccessible") }
  typealias Cell = SIMD2<Int32>
  let spacing: Float = 0.05
  let start = Cell(-28, 45)
  var queue = [start]
  var visited: Set<Cell> = [start]
  var examined = visited
  var head = 0
  while head < queue.count {
    let c = queue[head]
    head += 1
    for delta in [Cell(-1, 0), Cell(1, 0), Cell(0, -1), Cell(0, 1)] {
      let next = c &+ delta
      if !examined.insert(next).inserted { continue }
      let p = Point(c) * spacing
      let q = Point(next) * spacing
      if plan.clear(q), distance(plan.walk(from: p, by: q - p), q) < 0.001 {
        visited.insert(next)
        queue.append(next)
      }
    }
  }
  let destinations = walkCameras.dropFirst(5).map { ($0.name, Point($0.eye.x, $0.eye.z)) }
  for (name, p) in destinations + [
    ("WC", Point(-3.64, 5.85)), ("Landing", Point(-2.06, 6.79)),
    ("Kitchen window", Point(-6.13, 5.07)), ("Laundry", Point(-3.32, 3.05)),
  ] {
    guard visited.contains(where: { distance(Point($0) * spacing, p) < 0.16 }) else {
      throw WalkError(
        "No walking route to " + name + " nearest "
          + String(
            describing: visited.map { Point($0) * spacing }.min {
              distance($0, p) < distance($1, p)
            }))
    }
  }
  print("Connected walkable cells", visited.count, "tested doors", plan.doors.count)
}
