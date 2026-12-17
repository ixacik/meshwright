import MetalFX
import MetalKit
import simd

private typealias M = simd_float4x4
typealias V = SIMD3<Float>
private typealias Q = SIMD4<Float>
private struct Frame {
  var vp, inv, previous: M
  var eye, size: Q
  var lens: Q = .zero
  var storm = Q(-1, 0, 0, 0)
  var sensor: Q = .zero
}
private struct Light {
  var vp: M
  var pos, power: Q
  var source: Q  // projected radius, range squared, depth numerator, receiver slope factor
  var axis: Q  // emitter normal and physical radius
}
private let blackout = ProcessInfo.processInfo.environment["MW_BLACKOUT"] == "1"
extension WalkBatch {
  // Linear radiance relative to the camera exposure. Use the same values for
  // the visible diffuser, its area integral, secondary hits and reflections.
  var sampledEmitter: Bool {
    [
      "gy_opal", "fo_light", "kit_downlight", "br_glow", "av_led",
      "av_paper", "av_paper_core", "aura", "bias_led", "oled", "db_retina",
    ].contains(name)
  }
  var litMaterial: WalkMaterial {
    var material = params
    let gain: Float
    switch name {
    case "gy_opal": gain = 150
    case "fo_light": gain = 1030
    case "kit_downlight": gain = 1400
    case "br_glow": gain = 600
    case "av_led": gain = 260
    case "av_paper", "av_paper_core": gain = 7.5
    case "bias_led": gain = 65
    case "aura": gain = 215
    case "oled": gain = 1.65
    case "db_retina": gain = 3.2
    default: gain = 1
    }
    material.emission *= blackout ? Q(0, 0, 0, 1) : Q(gain, gain, gain, 1)
    return material
  }
}
private func viewProjection(
  _ eye: V, _ forward: V, _ fov: Float, _ aspect: Float = 1, near: Float = 0.016,
  phoneRoll: Float? = nil
) -> M {
  let n = normalize(forward)
  let up: V = abs(n.y) > (phoneRoll == nil ? 0.998 : 0.99999) ? [0, 0, 1] : [0, 1, 0]
  var r = normalize(cross(n, up))
  if let roll = phoneRoll { r = r * cos(roll) + cross(r, n) * sin(roll) }
  let u = cross(r, n)
  let v = M(rows: [Q(r, -dot(r, eye)), Q(u, -dot(u, eye)), Q(n, -dot(n, eye)), [0, 0, 0, 1]])
  let scale = 1 / tan(fov * .pi / 360)
  let z: Float = 25 / (25 - near)
  return M([scale / aspect, 0, 0, 0], [0, scale, 0, 0], [0, 0, z, 1], [0, 0, -near * z, 0]) * v
}
// Named emitters are sampled explicitly so even a small recessed lamp can
// light a large room. All other emissive triangles enter via the ray grid.
private func fixtures(_ scene: WalkScene, emissionMaps: inout [Int: MTLTexture]) -> [Light] {
  var sources = [String: (V, V, V)]()
  for batch in scene.batches {
    let e = batch.litMaterial.emission
    if !batch.sampledEmitter || e.x + e.y + e.z == 0 { continue }
    for (name, bounds) in batch.geometry.bounds {
      sources[name] = ((bounds.0 + bounds.1) / 2, (bounds.1 - bounds.0) / 2, V(e.x, e.y, e.z))
    }
  }
  var result = [Light]()
  func emitter(
    _ name: String, _ axis: V, _ radius: Float, offset: V = .zero,
    projectedArea: Float? = nil, range: Float = 5.2
  ) {
    // Missing or disabled fixture slots have zero power. Preserve the first
    // three indices used in the high-resolution receiver bake.
    let (center, _, radiance) = sources[name] ?? (.zero, .zero, .zero)
    let p = center + offset
    let near: Float = 0.024
    let angle: Float = radius < 0.05 ? 140 : 155
    let scale: Float = 25 / (25 - near)
    let cone = tan(angle * .pi / 360)
    let area = projectedArea ?? Float.pi * radius * radius
    let axis = normalize(axis)
    result.append(
      Light(
        vp: viewProjection(p, axis, angle, near: near),
        pos: Q(p, area / .pi), power: Q(radiance * (area / .pi), radius * 0.32),
        source: Q(0.5 * radius / cone, range * range, near * scale, 2 * near * scale * cone * cone),
        axis: Q(axis, radius)))
  }
  let down = V(0, -1, 0)
  // Four outward sectors integrate the cylindrical shade. The visibility
  // pass samples its height, including the upper and lower paper panels.
  let middle = "av_floor_av_mid"
  let width = (sources[middle]?.1.x ?? 0) * 2
  let panels = ["av_floor_av_lower", middle, "av_floor_av_upper"].compactMap { sources[$0] }
  let height = panels.reduce(Float(0)) { $0 + 2 * $1.1.y }
  if height > 0, let panel = sources[middle] {
    let mean = panels.reduce(V.zero) { $0 + $1.2 * (2 * $1.1.y / height) }
    sources[middle] = (panel.0, panel.1, mean)
  }
  // All three paper sections use the same transmission map. Integrate its
  // linear mean for every sector just as for the two display panels.
  emissionMaps.removeAll()
  let paperMap = scene.batches.first { $0.geometry.bounds[middle] != nil }?.maps[3]
  func paper(_ direction: V) {
    emissionMaps[result.count] = paperMap
    emitter(
      middle, direction, max(0.001, height * 0.32), offset: direction * (width / 2 + 0.003),
      projectedArea: width * height * 0.80)
  }
  paper([0, 0, -1])
  paper([0, 0, 1])
  // The collar and diffuser are coaxial, even when the head is tilted.
  var readingAxis = down
  if let collar = scene.bounds["av_collar"], let bulb = sources["av_bulb"] {
    let delta = bulb.0 - (collar.0 + collar.1) / 2
    if length_squared(delta) > 1e-8 { readingAxis = normalize(delta) }
  }
  emitter("av_bulb", readingAxis, 0.049)
  paper([1, 0, 0])
  paper([-1, 0, 0])
  // Reserve a shadow layer for the dominant sky direction. The static bake
  // sees zero power. Only camera and reflection rays see the transient light.
  let sky = V(10, 3.64, 1.29)
  let axis = normalize(V(3.15, 2.03, 1.29) - sky)
  let near: Float = 2
  let cone = tan(Float.pi / 8)
  let depth = near * 25 / (25 - near)
  result.append(
    Light(
      vp: viewProjection(sky, axis, 45, near: near), pos: Q(sky, 0.3), power: .zero,
      source: Q(0.15 / cone, 180, depth, 2 * depth * cone * cone), axis: Q(axis, 0.3)))
  // Equal-area disks for the two computer panels. Follow their actual tilt
  // and position on reload, and keep the sky and lamp slots stable.
  func display(_ part: String, area: Float, range: Float) {
    let panel = scene.batches.first { $0.geometry.bounds[part] != nil }
    let normal = panel?.topNormal ?? V(0, 0, 1)
    if let panel { emissionMaps[result.count] = panel.maps[3] }
    emitter(
      part, normal, sqrt(area / .pi), offset: normal * 0.001,
      projectedArea: area, range: range)
  }
  display("face", area: 0.69948 * 0.39473, range: 3.4)
  display("db_notebook_db_area", area: 0.303 * 0.197, range: 1.8)
  if livingRoomOnly { return result }
  for i in 0..<6 { emitter("fo_lens_\(i)", down, 0.042) }
  for i in 0..<3 { emitter("kit_bulb_\(i)", down, 0.034) }
  emitter("br_lampglass", down, 0.052, offset: down * 0.047)
  let taskAxis = normalize(V(0.99, -0.09, -0.05))
  emitter("br_light_bulb", taskAxis, 0.065, offset: taskAxis * 0.026)
  emitter("gy_lens", down, 0.096, offset: down * 0.009)
  return result
}
// Order matches the room boxes in Room.metal.
private let centers: [V] = [
  [0.69, 1.36, 1.37], [-2.71, 1.37, 4.46], [-5.43, 1.32, 5.077],
  [-4.1, 1.28, 1.067], [-5.81, 1.34, 3.457], [0.02, 1.27, 4.42],
]
private let faces = centers.prefix(livingRoomOnly ? 1 : centers.count).flatMap { center in
  [V(1, 0, 0), V(-1, 0, 0), V(0, 1, 0), V(0, -1, 0), V(0, 0, 1), V(0, 0, -1)].map {
    viewProjection(center, $0, 90.1)
  }
}

// Metal clips z to [0,w]. Reject a box only when every corner is outside
// the same plane. This is also used for the six shadow and reflection views.
private struct Frustum {
  let planes: [Q]
  init(_ vp: M) {
    let t = vp.transpose
    planes = [t[3] + t[0], t[3] - t[0], t[3] + t[1], t[3] - t[1], t[2], t[3] - t[2]]
  }
  func sees(_ g: Geometry, spins: [WalkSpin] = []) -> Bool {
    var low = g.lower
    var high = g.upper
    // Cover the entire orbit so a blade just outside the image can swing in
    // even after the camera stops and idle rendering would normally pause.
    for spin in spins.reversed() {
      let radius = length(simd_max(spin.pivot - low, high - spin.pivot))
      low = spin.pivot - radius
      high = spin.pivot + radius
    }
    for p in planes {
      let q = V(p.x, p.y, p.z)
      let corner = low.replacing(with: high, where: q .> 0)
      if dot(q, corner) + p.w < -0.00001 { return false }
    }
    return true
  }
}

final class WalkRenderer {
  private(set) var triangles = 0
  private(set) var draws = 0
  let device: MTLDevice
  let queue: MTLCommandQueue
  private(set) var bedding = Bedding()
  func touch(eye: V, dir: V, down: Bool, dt: Float) {
    guard let scene else { return }
    if bedding.active { still = 0 }
    bedding.step(scene, eye: eye, dir: dir, down: down, dt: dt)
  }
  private let pilePipeline, strandPipeline: MTLRenderPipelineState
  private let resetPile, plant, tuftRug: MTLComputePipelineState
  private var strands, arguments: MTLBuffer?
  private let shadowPipeline, solidPipeline, clearPipeline, composePipeline: MTLRenderPipelineState
  private let polishedPipeline, glassPipeline: MTLRenderPipelineState?
  private let writeDepth, readDepth: MTLDepthStencilState
  private let matrices: MTLBuffer
  private var lights: MTLBuffer!
  private var lighting = [Light]()
  private var emissionMaps = [Int: MTLTexture]()
  private let displayPower, meterPipeline: MTLComputePipelineState
  private let exposure: MTLBuffer
  private var lastTime: Double = 0
  private let indirect: IndirectLight
  private let resolvePipeline, displayPipeline: MTLRenderPipelineState
  private var scaler: MTLFXTemporalScaler?
  private var motion, input, output: MTLTexture!
  private var outputSize: CGSize = .zero
  private var lastZoom: Float = 1
  private var scene: WalkScene?
  private var applied = livingRoomOnly ? [] : WalkDoor.flat
  private var doorShadows: MTLTexture!
  private var dirtyDoors = true
  func setDoors(_ doors: [WalkDoor]) {
    guard doors.indices.contains(where: { applied[$0].fraction != doors[$0].fraction }) else {
      return
    }
    applied = doors
    // A changed leaf invalidates temporal history but keeps the static bake.
    dirtyDoors = true
    stamp = 0
    still = 0
  }
  private func doorPose(_ leaf: WalkDoor) -> M {
    let pivot = V(leaf.pivot.x, 0, leaf.pivot.y)
    let r = simd_float3x3(simd_quatf(angle: leaf.delta, axis: V(0, 1, 0)))
    return M(Q(r[0], 0), Q(r[1], 0), Q(r[2], 0), Q(pivot - r * pivot, 1))
  }
  var renderMode: String {
    let mode = scaler == nil ? "Native" : "MetalFX"
    guard indirect.active else { return mode }
    return mode + (polishedPipeline == nil ? " + RT" : " + RT + reflections")
  }
  private var shadows, reflections, depth, normals, hdr: MTLTexture!
  private var history = [MTLTexture]()
  private let startTime = CACurrentMediaTime()
  private var spinVisible = false
  private let rainPipeline: MTLRenderPipelineState
  private var rain = WindowRain()
  private var water: MTLTexture!
  private var pane: Geometry?
  private var rainVisible = false
  private var lastFlash: Float = 0
  private let lightning = ProcessInfo.processInfo.environment["MW_NO_LIGHTNING"] != "1"
  private var still = 0
  private var stamp = 0
  func settled(
    eye: V, dir: V, size: CGSize, zoom: Float = 1,
    seconds: Double? = nil
  ) -> Bool {
    if rainVisible || lastFlash > 0 { return false }
    if pane != nil && lightning && Storm.frame(seconds ?? (CACurrentMediaTime() - startTime)).y > 0
    {
      return false
    }
    return !refresh && !bedding.active && !spinVisible && eye == oldEye && dir == oldDir
      && zoom == lastZoom && still >= 16
      && outputSize == size
  }
  private var previous = matrix_identity_float4x4
  private var previousStable = matrix_identity_float4x4
  private var wasPhone = false
  private var oldEye = V.zero, oldDir = V.zero
  private var refresh = false
  init(_ device: MTLDevice, shader: URL) throws {
    self.device = device
    guard let queue = device.makeCommandQueue() else {
      throw WalkError("Metal command queue unavailable")
    }
    self.queue = queue
    let weather = shader.deletingLastPathComponent().appendingPathComponent("Storm.metal")
    let source = try String(contentsOf: shader, encoding: .utf8).replacingOccurrences(
      of: "#include \"Storm.metal\"", with: String(contentsOf: weather, encoding: .utf8))
      .replacingOccurrences(
        of: "#include \"Camera.metal\"", with: String(
          contentsOf: shader.deletingLastPathComponent().appendingPathComponent("Camera.metal"),
          encoding: .utf8))
    let trace =
      device.supportsRaytracing && device.argumentBuffersSupport == .tier2
      && ProcessInfo.processInfo.environment["MW_NO_RT"] != "1"
    let shaderCode =
      (livingRoomOnly ? "#define LIVING_ROOM 1\n" : "")
      + (trace ? "#define ROOM_TRACE 1\n" : "")
      + source
    let lib = try device.makeLibrary(source: shaderCode, options: nil)
    indirect = IndirectLight(device: device, library: lib)
    func pipeline(
      _ vertex: String, _ fragment: String? = nil, blend: Bool = false,
      library: MTLLibrary = lib
    ) throws
      -> MTLRenderPipelineState
    {
      let desc = MTLRenderPipelineDescriptor()
      desc.vertexFunction = library.makeFunction(name: vertex)
      let final = fragment == "display"
      if vertex != "fullscreen" { desc.depthAttachmentPixelFormat = .depth32Float }
      if let fragment {
        desc.fragmentFunction = library.makeFunction(name: fragment)
        desc.colorAttachments[0].pixelFormat = final ? .bgra8Unorm_srgb : .rgba16Float
        if !final && fragment != "finish" {
          desc.colorAttachments[1].pixelFormat =
            fragment == "resolveFX" ? .rg16Float : .rgba8Unorm
        }
        if blend {
          let color = desc.colorAttachments[0]!
          color.isBlendingEnabled = true
          color.sourceRGBBlendFactor = .sourceAlpha
          color.destinationRGBBlendFactor = .oneMinusSourceAlpha
          if fragment != "fiberLight" { desc.colorAttachments[1].writeMask = [] }
        }
      }
      return try device.makeRenderPipelineState(descriptor: desc)
    }
    let wet = MTLRenderPipelineDescriptor()
    wet.vertexFunction = lib.makeFunction(name: "beadQuad")
    wet.fragmentFunction = lib.makeFunction(name: "waterHeight")
    let channel = wet.colorAttachments[0]!
    channel.pixelFormat = .r16Float
    channel.isBlendingEnabled = true
    channel.rgbBlendOperation = .max
    channel.sourceRGBBlendFactor = .one
    channel.destinationRGBBlendFactor = .one
    rainPipeline = try device.makeRenderPipelineState(descriptor: wet)
    shadowPipeline = try pipeline("castShadow")
    displayPower = try device.makeComputePipelineState(
      function: lib.makeFunction(name: "displayPower")!)
    meterPipeline = try device.makeComputePipelineState(function: lib.makeFunction(name: "meter")!)
    exposure = device.makeBuffer(length: 32, options: .storageModePrivate)!
    resetPile = try device.makeComputePipelineState(function: lib.makeFunction(name: "resetPile")!)
    plant = try device.makeComputePipelineState(function: lib.makeFunction(name: "plant")!)
    tuftRug = try device.makeComputePipelineState(function: lib.makeFunction(name: "tuftRug")!)
    strandPipeline = try pipeline("filament", "fiberLight", blend: true)
    pilePipeline = try pipeline("loftPile", "shade")
    solidPipeline = try pipeline("transform", "shade")
    clearPipeline = try pipeline("transform", "shade", blend: true)
    // Keep ray queries out of the shader used for most of the room and
    // out of the six captures, even when the device supports them.
    if trace && device.supportsRaytracingFromRender
      && ProcessInfo.processInfo.environment["MW_NO_REFLECTION_RT"] != "1"
    {
      let gloss = try device.makeLibrary(
        source: "#define ROOM_GLOSS 1\n" + shaderCode, options: nil)
      polishedPipeline = try pipeline("transform", "shade", library: gloss)
      glassPipeline = try pipeline("transform", "shade", blend: true, library: gloss)
    } else {
      polishedPipeline = nil
      glassPipeline = nil
    }
    composePipeline = try pipeline("fullscreen", "finish")
    resolvePipeline = try pipeline("fullscreen", "resolveFX")
    displayPipeline = try pipeline("fullscreen", "display")
    let d = MTLDepthStencilDescriptor()
    d.depthCompareFunction = .lessEqual
    d.isDepthWriteEnabled = true
    writeDepth = device.makeDepthStencilState(descriptor: d)!
    d.isDepthWriteEnabled = false
    readDepth = device.makeDepthStencilState(descriptor: d)!
    matrices = device.makeBuffer(bytes: faces, length: MemoryLayout<M>.stride * faces.count)!
  }
  private func texture(
    _ format: MTLPixelFormat, _ width: Int, _ height: Int, layers: Int = 1, mips: Bool = false,
    usage: MTLTextureUsage = []
  ) -> MTLTexture {
    let d = MTLTextureDescriptor.texture2DDescriptor(
      pixelFormat: format, width: width, height: height, mipmapped: mips)
    d.storageMode = .private
    d.usage = [.renderTarget, .shaderRead, usage]
    if layers > 1 {
      d.textureType = .type2DArray
      d.arrayLength = layers
    }
    return device.makeTexture(descriptor: d)!
  }
  func update(_ scene: WalkScene) {
    dirtyDoors = true
    bedding = Bedding()
    self.scene = scene
    pane = blackout ? nil : scene.batches.first { $0.params.window == 1 }?.geometry
    if water == nil { water = texture(.r16Float, 4608, 1152) }
    lighting = fixtures(scene, emissionMaps: &emissionMaps)
    lights = device.makeBuffer(
      bytes: lighting, length: MemoryLayout<Light>.stride * lighting.count)!
    refresh = true
    stamp = 0
  }
  private func drawBatch(_ b: WalkBatch, _ e: MTLRenderCommandEncoder) {
    let g = b.geometry
    e.setVertexBuffer(g.vertices, offset: 0, index: 0)
    e.drawIndexedPrimitives(
      type: .triangle, indexCount: g.count, indexType: g.indexType, indexBuffer: g.indices,
      indexBufferOffset: 0)
  }
  private func drawRain(_ cmd: MTLCommandBuffer, seconds: Double) {
    rain.advance(to: seconds)
    let drops = rain.instances
    let pass = MTLRenderPassDescriptor()
    pass.colorAttachments[0].texture = water
    pass.colorAttachments[0].loadAction = .clear
    pass.colorAttachments[0].storeAction = .store
    let e = cmd.makeRenderCommandEncoder(descriptor: pass)!
    e.label = "Rain cap height in millimetres"
    if !drops.isEmpty,
      let data = device.makeBuffer(bytes: drops, length: drops.count * MemoryLayout<Q>.stride)
    {
      e.setRenderPipelineState(rainPipeline)
      e.setVertexBuffer(data, offset: 0, index: 0)
      e.drawPrimitives(
        type: .triangleStrip, vertexStart: 0, vertexCount: 4, instanceCount: drops.count)
    }
    e.endEncoding()
  }

  // Use the ray-capable shader for local area shadows only within reach
  // of the paper lamp. Leave the distant room on the shadow-map path.
  private func nearShade(_ batch: WalkBatch) -> Bool {
    guard batch.spins.isEmpty, batch.door == nil, lighting[0].power.x > 0 else { return false }
    let center = (lighting[0].pos + lighting[1].pos) * 0.5
    let p = V(center.x, center.y, center.z)
    let g = batch.geometry
    return distance_squared(p, simd_clamp(p, g.lower, g.upper)) < 1.55 * 1.55
  }

  private func drawWorld(
    _ cmd: MTLCommandBuffer, _ world: WalkScene, _ camera: Frame,
    _ target: MTLTexture, _ norm: MTLTexture, _ z: MTLTexture, _ face: Int? = nil,
    seconds: Double = 0
  ) {
    let pass = MTLRenderPassDescriptor()
    for (i, tex) in [target, norm].enumerated() {
      let c = pass.colorAttachments[i]!
      c.texture = tex
      c.slice = i == 0 ? face ?? 0 : 0
      c.loadAction = .clear
      c.storeAction = i == 1 && face != nil ? .dontCare : .store
      c.clearColor = MTLClearColorMake(0, 0, 0, 1)
    }
    pass.depthAttachment.texture = z
    pass.depthAttachment.loadAction = .clear
    pass.depthAttachment.storeAction = face == nil ? .store : .dontCare
    pass.depthAttachment.clearDepth = 1
    let e = cmd.makeRenderCommandEncoder(descriptor: pass)!
    var params = camera
    params.lens.z = indirect.active ? 1 : 0
    let frustum = Frustum(camera.vp)
    draws = 0
    triangles = 0
    e.setVertexBytes(&params, length: MemoryLayout<Frame>.stride, index: 1)
    var identity = matrix_identity_float4x4
    e.setVertexBytes(&identity, length: MemoryLayout<M>.stride, index: 2)
    spinVisible = false
    e.setFragmentBytes(&params, length: MemoryLayout<Frame>.stride, index: 1)
    e.setFragmentBuffer(lights, offset: 0, index: 3)
    e.setFragmentBuffer(matrices, offset: 0, index: 4)
    e.setFragmentTexture(doorShadows, index: 11)
    e.setFragmentTexture(shadows, index: 4)
    e.setFragmentTexture(reflections, index: 5)
    for (i, tex) in indirect.field.enumerated() { e.setFragmentTexture(tex, index: 6 + i) }
    e.setFragmentTexture(indirect.visibility, index: 10)
    e.setFragmentTexture(indirect.diffuse, index: 12)
    e.setFragmentTexture(water, index: 13)
    e.setFrontFacing(.counterClockwise)
    let reflect = face == nil && indirect.active && polishedPipeline != nil
    if reflect { indirect.bindReflections(e) }
    for glass in [false, true] {
      e.setDepthStencilState(glass ? readDepth : writeDepth)
      for batch in world.batches where (batch.params.extra.x > 0) == glass {
        let leaf = batch.door.map { applied[$0] }
        let swinging = leaf.map { $0.delta != 0 } ?? false
        guard swinging || frustum.sees(batch.geometry, spins: batch.spins) else { continue }
        draws += 1
        triangles += batch.geometry.count / 3
        e.setCullMode(batch.twoSided ? .none : .back)
        var material = batch.litMaterial
        e.setFragmentBytes(&material, length: MemoryLayout<WalkMaterial>.stride, index: 2)
        for (i, tex) in batch.maps.enumerated() { e.setFragmentTexture(tex, index: i) }
        if let leaf, swinging {
          var pose = doorPose(leaf)
          e.setVertexBytes(&pose, length: MemoryLayout<M>.stride, index: 2)
        } else if !batch.spins.isEmpty {
          spinVisible = true
          var pose = batch.spins.reduce(identity) { $0 * $1.transform(at: seconds) }
          e.setVertexBytes(&pose, length: MemoryLayout<M>.stride, index: 2)
        }
        if batch.name == "db_frote" && face == nil {
          e.setRenderPipelineState(pilePipeline)
          bedding.encode(e)
        } else if reflect && (material.factors.x < 0.19 || nearShade(batch)) {
          e.setRenderPipelineState(glass ? glassPipeline! : polishedPipeline!)
        } else {
          e.setRenderPipelineState(glass ? clearPipeline : solidPipeline)
        }
        drawBatch(batch, e)
        if swinging || !batch.spins.isEmpty {
          e.setVertexBytes(&identity, length: MemoryLayout<M>.stride, index: 2)
        }
      }
    }
    e.endEncoding()
  }
  // Light the backing first. The compute pass can then reject hidden roots and
  // inherit the exact room lighting at each surviving strand, including shadow.
  private func drawStrands(_ cmd: MTLCommandBuffer, _ world: WalkScene, _ frame: Frame) {
    for batch in world.batches where batch.name == "db_frote" || batch.params.cutPile != 0 {
      drawPile(cmd, batch, frame)
    }
  }
  private func drawPile(_ cmd: MTLCommandBuffer, _ batch: WalkBatch, _ frame: Frame) {
    let rug = batch.params.cutPile != 0
    let g = batch.geometry
    let eye = V(frame.eye.x, frame.eye.y, frame.eye.z)
    guard distance(eye, simd_clamp(eye, g.lower, g.upper)) < 1.32 * frame.lens.w,
      Frustum(frame.vp).sees(g)
    else { return }
    let capacity = 900_000
    if strands == nil {
      strands = device.makeBuffer(length: capacity * 48, options: .storageModePrivate)
      arguments = device.makeBuffer(length: 16, options: .storageModePrivate)
    }
    guard let strands, let arguments else { return }
    let compute = cmd.makeComputeCommandEncoder()!
    compute.setComputePipelineState(resetPile)
    compute.setBuffer(arguments, offset: 0, index: 0)
    let one = MTLSize(width: 1, height: 1, depth: 1)
    compute.dispatchThreads(one, threadsPerThreadgroup: one)
    var jobs = g.count / 3 * 4
    if rug {
      // Distribute roots on centimetre cells, independent of the triangulation
      // of the flat cap. Only the horizontal garden rug uses this pass.
      compute.setComputePipelineState(tuftRug)
      var low = Q(g.lower, 0)
      var high = Q(g.upper, 0)
      compute.setBytes(&low, length: 16, index: 0)
      compute.setBytes(&high, length: 16, index: 1)
      jobs = 192 * 136 * 8
    } else {
      compute.setComputePipelineState(plant)
      compute.setBuffer(g.vertices, offset: 0, index: 0)
      compute.setBuffer(g.indices, offset: 0, index: 1)
      bedding.samples.withUnsafeBytes { bytes in
        compute.setBytes(bytes.baseAddress!, length: bytes.count, index: 3)
      }
    }
    var camera = frame
    compute.setBytes(&camera, length: MemoryLayout<Frame>.stride, index: 2)
    compute.setBuffer(arguments, offset: 0, index: 4)
    compute.setBuffer(strands, offset: 0, index: 5)
    var limits = SIMD2<UInt32>(g.indexType == .uint16 ? 1 : 0, UInt32(capacity))
    compute.setBytes(&limits, length: 8, index: 6)
    compute.setTexture(hdr, index: 0)
    compute.setTexture(depth, index: 1)
    compute.setTexture(batch.maps[1], index: 2)
    compute.dispatchThreads(
      MTLSize(width: jobs, height: 1, depth: 1),
      threadsPerThreadgroup: MTLSize(width: 64, height: 1, depth: 1))
    compute.endEncoding()
    let pass = MTLRenderPassDescriptor()
    pass.colorAttachments[0].texture = hdr
    pass.colorAttachments[1].texture = normals
    for i in 0...1 {
      pass.colorAttachments[i].loadAction = .load
      pass.colorAttachments[i].storeAction = .store
    }
    pass.depthAttachment.texture = depth
    pass.depthAttachment.loadAction = .load
    pass.depthAttachment.storeAction = .store
    let e = cmd.makeRenderCommandEncoder(descriptor: pass)!
    e.setRenderPipelineState(strandPipeline)
    e.setDepthStencilState(writeDepth)
    e.setVertexBuffer(strands, offset: 0, index: 0)
    e.setVertexBytes(&camera, length: MemoryLayout<Frame>.stride, index: 1)
    e.drawPrimitives(type: .triangleStrip, indirectBuffer: arguments, indirectBufferOffset: 0)
    e.endEncoding()
    draws += 1
  }
  // Moving leaves cast into a separate small depth array. The light matrix
  // includes the hinge transform so the depth pipeline needs no second variant.
  private func updateDoorShadows(_ cmd: MTLCommandBuffer, _ world: WalkScene) {
    if doorShadows == nil {
      let side = livingRoomOnly ? 1 : 1024
      doorShadows = texture(.depth32Float, side, side, layers: lighting.count)
    }
    let leaves = world.batches.filter { $0.door != nil && $0.params.extra.x == 0 }
    let poses = applied.map(doorPose)
    for (i, light) in lighting.enumerated() {
      let pass = MTLRenderPassDescriptor()
      pass.depthAttachment.texture = doorShadows
      pass.depthAttachment.slice = i
      pass.depthAttachment.loadAction = .clear
      pass.depthAttachment.storeAction = .store
      pass.depthAttachment.clearDepth = 1
      let e = cmd.makeRenderCommandEncoder(descriptor: pass)!
      e.setRenderPipelineState(shadowPipeline)
      e.setDepthStencilState(writeDepth)
      e.setDepthBias(0.000008, slopeScale: 1.25, clamp: 0.00035)
      for b in leaves {
        guard let d = b.door else { continue }
        let offset = SIMD2(light.pos.x, light.pos.z) - applied[d].middle
        if length_squared(offset) > light.source.y + 6 { continue }
        var vp = light.vp * poses[d]
        e.setVertexBytes(&vp, length: MemoryLayout<M>.stride, index: 1)
        drawBatch(b, e)
      }
      e.endEncoding()
    }
    dirtyDoors = false
  }
  // Static lights and box-projected room reflections only change on a new revision.
  private func bake(_ cmd: MTLCommandBuffer, _ scene: WalkScene) {
    // The light buffer is fresh for each revision. Tint it before any
    // diffuse bounces, reflection captures or camera shading read it.
    let compute = cmd.makeComputeCommandEncoder()!
    compute.setComputePipelineState(displayPower)
    let one = MTLSize(width: 1, height: 1, depth: 1)
    for (slot, image) in emissionMaps {
      compute.setBuffer(lights, offset: slot * MemoryLayout<Light>.stride, index: 0)
      compute.setTexture(image, index: 0)
      compute.dispatchThreads(one, threadsPerThreadgroup: one)
    }
    compute.endEncoding()
    shadows = texture(.depth32Float, 1536, 1536, layers: lighting.count)
    for (i, light) in lighting.enumerated() {
      let pass = MTLRenderPassDescriptor()
      pass.depthAttachment.texture = shadows
      pass.depthAttachment.slice = i
      pass.depthAttachment.loadAction = .clear
      pass.depthAttachment.storeAction = .store
      pass.depthAttachment.clearDepth = 1
      let e = cmd.makeRenderCommandEncoder(descriptor: pass)!
      e.setRenderPipelineState(shadowPipeline)
      e.setDepthStencilState(writeDepth)
      e.setDepthBias(0.00001, slopeScale: 1.55, clamp: 0.00035)
      let frustum = Frustum(light.vp)
      var vp = light.vp
      e.setVertexBytes(&vp, length: 64, index: 1)
      for b in scene.batches
      where b.door == nil && b.params.extra.x == 0 && frustum.sees(b.geometry) {
        if i == 5 && b.params.window == 1 { continue }
        drawBatch(b, e)
      }
      e.endEncoding()
    }
    indirect.bake(cmd, world: scene, lights: lights, shadows: shadows)
    let side = livingRoomOnly ? 640 : 320
    let cube = texture(.rgba16Float, side, side, layers: faces.count, mips: true)
    let z = texture(.depth32Float, side, side)
    let norm = texture(.rgba8Unorm, side, side)
    reflections = texture(.rgba16Float, 1, 1, layers: 6)
    for (i, vp) in faces.enumerated() {
      let f = Frame(vp: vp, inv: vp.inverse, previous: vp, eye: Q(centers[i / 6], 0), size: .zero)
      drawWorld(cmd, scene, f, cube, norm, z, i)
    }
    let blit = cmd.makeBlitCommandEncoder()!
    blit.generateMipmaps(for: cube)
    blit.endEncoding()
    reflections = cube
    refresh = false
  }
  // The scaler owns its temporal history. Allocate once per drawable size and
  // reproject static geometry with the unjittered previous view-projection.
  private func resize(_ width: Int, _ height: Int) {
    outputSize = CGSize(width: width, height: height)
    scaler = nil
    motion = nil
    input = nil
    output = nil
    history.removeAll()
    if MTLFXTemporalScalerDescriptor.supportsDevice(device),
      ProcessInfo.processInfo.environment["MW_NATIVE_RESOLUTION"] != "1",
      width >= 320, height >= 180
    {
      let d = MTLFXTemporalScalerDescriptor()
      let scale: Double = width * height > 5_000_000 ? 0.70 : (width * height > 2_500_000 ? 0.82 : 1)
      d.inputWidth = Int((Double(width) * scale).rounded())
      d.inputHeight = Int((Double(height) * scale).rounded())
      d.outputWidth = width
      d.outputHeight = height
      d.colorTextureFormat = .rgba16Float
      d.outputTextureFormat = .rgba16Float
      d.depthTextureFormat = .depth32Float
      d.motionTextureFormat = .rg16Float
      d.isAutoExposureEnabled = false
      scaler = d.makeTemporalScaler(device: device)
    }
    let w = scaler?.inputWidth ?? width
    let h = scaler?.inputHeight ?? height
    hdr = texture(.rgba16Float, w, h, mips: true)
    depth = texture(.depth32Float, w, h, usage: scaler?.depthTextureUsage ?? [])
    normals = texture(.rgba8Unorm, w, h)
    if let fx = scaler {
      motion = texture(.rg16Float, w, h, usage: fx.motionTextureUsage)
      input = texture(.rgba16Float, w, h, usage: fx.colorTextureUsage)
      output = texture(.rgba16Float, width, height, usage: fx.outputTextureUsage)
      fx.colorTexture = input
      fx.motionTexture = motion
      fx.depthTexture = depth
      fx.outputTexture = output
      fx.motionVectorScaleX = Float(w)
      fx.motionVectorScaleY = Float(h)
      fx.isDepthReversed = false
      fx.preExposure = 1
    } else {
      history = (0...1).map { _ in texture(.rgba16Float, w, h) }
    }
    stamp = 0
  }

  var resolution: String {
    "\(renderMode) \(hdr?.width ?? 0)×\(hdr?.height ?? 0) → \(Int(outputSize.width))×\(Int(outputSize.height))"
  }
  func draw(
    _ target: MTLTexture, eye: V, dir: V, zoom: Float = 1, phoneRoll: Float? = nil,
    drawable: CAMetalDrawable? = nil,
    seconds: Double? = nil, finished: MTLCommandBufferHandler? = nil
  ) -> MTLCommandBuffer? {
    guard let scene, let cmd = queue.makeCommandBuffer() else { return nil }
    if dirtyDoors { updateDoorShadows(cmd, scene) }
    if refresh { bake(cmd, scene) }
    if outputSize != CGSize(width: target.width, height: target.height) {
      resize(target.width, target.height)
    }
    let w = hdr.width
    let h = hdr.height
    let aspect = Float(target.width) / Float(target.height)
    let jitter: [SIMD2<Float>] = [
      [0, -0.167], [-0.25, 0.167], [0.25, -0.389], [-0.375, -0.056], [0.125, 0.278],
      [-0.125, -0.278], [0.375, 0.056], [-0.4375, 0.389],
    ]
    let phone = phoneRoll != nil
    if phone != wasPhone { stamp = 0 }
    wasPhone = phone
    // Keep a consistent wide lens as the phone view is resized.
    let fov: Float = phone ? 54 : (aspect > 1.3 ? 66 : 78)
    let angle = atan(tan(fov * .pi / 360) / zoom) * 360 / .pi
    let stable = viewProjection(eye, dir, angle, aspect, phoneRoll: phoneRoll)
    var vp = stable
    let delta = jitter[stamp % 8]
    for i in 0..<4 {
      vp[i][0] -= vp[i][3] * delta.x * 2 / Float(w)
      vp[i][1] += vp[i][3] * delta.y * 2 / Float(h)
    }
    let movement = distance(oldEye, eye) + distance(oldDir, dir) + abs(zoom - lastZoom)
    // Negative weight requests a pixel-aligned eight-sample resolve at rest.
    still = phone || stamp == 0 || movement > 0 ? 0 : min(16, still + 1)
    let weight: Float =
      still > 0 ? -Float(still - 1) / Float(still) : (stamp == 0 || movement > 0.22 ? 0 : 0.52)
    var f = Frame(
      vp: vp, inv: vp.inverse, previous: stamp == 0 ? stable : previous, eye: Q(eye, 1),
      size: Q(1 / Float(w), 1 / Float(h), Float(stamp % 8) * 0.127, weight),
      lens: Q(delta.x, delta.y, stable[1][1], zoom))
    let elapsed = seconds ?? (CACurrentMediaTime() - startTime)
    let cut = stamp == 0 || movement > 0.28 || elapsed < lastTime || elapsed - lastTime > 0.18
    let dt = min(0.1, max(0, elapsed - lastTime))
    lastTime = elapsed
    let shutter = movement == 0 || cut ? 0 : min(0.65, 1 / (100 * max(dt, 0.001)))
    let noiseFrame = phone ? Int(elapsed * 30 + 0.0001) : stamp
    f.sensor = Q(cut ? -1 : Float(dt), Float(shutter), Float(noiseFrame % 65536), phone ? 1 : 0)
    rainVisible = false
    if let pane {
      f.storm = lightning ? Storm.frame(elapsed) : Q(Float(elapsed), 0, 0, 0)
      rainVisible = Frustum(vp).sees(pane)
      if rainVisible { drawRain(cmd, seconds: elapsed) }
    }
    let discharge = abs(lastFlash - f.storm.y) > 0.09
    lastFlash = f.storm.y
    drawWorld(cmd, scene, f, hdr, normals, depth, seconds: elapsed)
    drawStrands(cmd, scene, f)
    // The native resolve's long stationary history would smear moving blades.
    if (spinVisible || rainVisible || lastFlash > 0) && f.size.w < 0 { f.size.w = 0.52 }
    if discharge { f.size.w = 0 }
    let blit = cmd.makeBlitCommandEncoder()!
    blit.generateMipmaps(for: hdr)
    blit.endEncoding()
    let meter = cmd.makeComputeCommandEncoder()!
    meter.label = "Meter exposure, illuminant and focus"
    meter.setComputePipelineState(meterPipeline)
    meter.setBuffer(exposure, offset: 0, index: 0)
    meter.setBytes(&f, length: MemoryLayout<Frame>.stride, index: 1)
    meter.setTexture(hdr, index: 0)
    meter.setTexture(depth, index: 1)
    meter.dispatchThreadgroups(MTLSize(width: 1, height: 1, depth: 1),
                               threadsPerThreadgroup: MTLSize(width: 256, height: 1, depth: 1))
    meter.endEncoding()
    let post = MTLRenderPassDescriptor()
    post.colorAttachments[0].texture = scaler == nil ? history[stamp % 2] : input
    if scaler != nil { post.colorAttachments[1].texture = motion }
    for i in 0..<(scaler == nil ? 1 : 2) {
      post.colorAttachments[i].loadAction = .dontCare
      post.colorAttachments[i].storeAction = .store
    }
    let e = cmd.makeRenderCommandEncoder(descriptor: post)!
    e.setRenderPipelineState(scaler == nil ? composePipeline : resolvePipeline)
    e.setFragmentBytes(&f, length: MemoryLayout<Frame>.stride, index: 0)
    e.setFragmentTexture(hdr, index: 0)
    e.setFragmentTexture(normals, index: 1)
    e.setFragmentTexture(depth, index: 2)
    if scaler == nil { e.setFragmentTexture(history[1 - stamp % 2], index: 3) }
    e.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
    e.endEncoding()
    if let fx = scaler {
      fx.reset = cut || discharge
      fx.jitterOffsetX = delta.x
      fx.jitterOffsetY = delta.y
      fx.encode(commandBuffer: cmd)
    }
    let pass = MTLRenderPassDescriptor()
    pass.colorAttachments[0].texture = target
    pass.colorAttachments[0].loadAction = .dontCare
    pass.colorAttachments[0].storeAction = .store
    let display = cmd.makeRenderCommandEncoder(descriptor: pass)!
    display.setRenderPipelineState(displayPipeline)
    display.setFragmentTexture(scaler == nil ? history[stamp % 2] : output, index: 0)
    display.setFragmentTexture(hdr, index: 1)
    display.setFragmentTexture(depth, index: 2)
    // The native resolve needs its jittered history, but the shutter must
    // measure only physical motion, independently of reconstruction.
    if phone { f.previous = cut ? stable : previousStable }
    display.setFragmentBytes(&f, length: MemoryLayout<Frame>.stride, index: 0)
    display.setFragmentBuffer(exposure, offset: 0, index: 1)
    display.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
    display.endEncoding()
    if let drawable { cmd.present(drawable) }
    if let finished { cmd.addCompletedHandler(finished) }
    cmd.commit()
    previous = scaler == nil ? vp : stable
    previousStable = stable
    lastZoom = zoom
    oldEye = eye
    oldDir = dir
    stamp += 1
    return cmd
  }
}
