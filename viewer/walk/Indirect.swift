import Metal
import simd

// Tier 2 argument buffers give a ray hit access to its original vertex and
// texture data. Index order matches the acceleration structure's geometry IDs.
private struct HitSurface {
  var vertices, indices: UInt64
  var albedo, emission: MTLResourceID
  var base, glow: SIMD4<Float>
  var roughness: Float
  var window: UInt32
}

final class IndirectLight {
  private let device: MTLDevice
  private let pipeline, shadowKernel, diffuseKernel: MTLComputePipelineState?
  let visibility, diffuse: MTLTexture
  private(set) var field = [MTLTexture]()
  private var scratchField = [MTLTexture]()
  private var worldRays: MTLAccelerationStructure?
  private var hitTable: MTLBuffer?
  private var resources = [MTLResource]()
  private(set) var active = false
  private let grid =
    livingRoomOnly
    ? MTLSize(width: 60, height: 34, depth: 42)
    : MTLSize(width: 64, height: 18, depth: 66)

  init(device: MTLDevice, library: MTLLibrary) {
    self.device = device
    if device.supportsRaytracing, device.argumentBuffersSupport == .tier2,
      ProcessInfo.processInfo.environment["MW_NO_RT"] != "1",
      let function = library.makeFunction(name: "traceIrradiance")
    {
      pipeline = try? device.makeComputePipelineState(function: function)
      shadowKernel = library.makeFunction(name: "areaVisibility").flatMap {
        try? device.makeComputePipelineState(function: $0)
      }
      diffuseKernel = library.makeFunction(name: "filterReceivers").flatMap {
        try? device.makeComputePipelineState(function: $0)
      }
    } else {
      pipeline = nil
      shadowKernel = nil
      diffuseKernel = nil
    }
    let atlas = MTLTextureDescriptor.texture2DDescriptor(
      pixelFormat: .rgba16Float, width: 384, height: 256, mipmapped: true)
    atlas.textureType = .type2DArray
    // Eight receivers, the desk LEDs, then one light direction integral per receiver.
    atlas.arrayLength = 17
    atlas.storageMode = .private
    atlas.usage = [.shaderRead, .shaderWrite]
    visibility = device.makeTexture(descriptor: atlas)!
    atlas.width = 96
    atlas.height = 64
    atlas.mipmapLevelCount = 1
    atlas.arrayLength = 8
    diffuse = device.makeTexture(descriptor: atlas)!
    let d = MTLTextureDescriptor()
    d.textureType = .type3D
    d.pixelFormat = .rgba16Float
    d.storageMode = .private
    d.usage = [.shaderRead, .shaderWrite]
    d.mipmapLevelCount = 3
    d.width = grid.width
    d.height = grid.height
    d.depth = grid.depth
    for _ in 0..<4 {
      field.append(device.makeTexture(descriptor: d)!)
      scratchField.append(device.makeTexture(descriptor: d)!)
    }
  }

  func bindReflections(_ encoder: MTLRenderCommandEncoder) {
    encoder.setFragmentAccelerationStructure(worldRays, bufferIndex: 5)
    encoder.setFragmentBuffer(hitTable, offset: 0, index: 6)
    encoder.useResources(resources, usage: .read, stages: .fragment)
  }

  func bake(_ cmd: MTLCommandBuffer, world: WalkScene, lights: MTLBuffer, shadows: MTLTexture) {
    active = false
    worldRays = nil
    hitTable = nil
    resources.removeAll()
    guard let pipeline, let shadowKernel, let diffuseKernel else { return }
    let opaque = world.batches.filter { $0.door == nil && $0.params.extra.x == 0 }
    guard !opaque.isEmpty else { return }
    let desc = MTLPrimitiveAccelerationStructureDescriptor()
    desc.usage = .preferFastBuild
    desc.geometryDescriptors = opaque.map { b in
      let g = MTLAccelerationStructureTriangleGeometryDescriptor()
      g.vertexFormat = .float3
      g.vertexStride = Geometry.vertexStride
      g.vertexBuffer = b.geometry.vertices
      g.indexType = b.geometry.indexType
      g.indexBuffer = b.geometry.indices
      g.triangleCount = b.geometry.count / 3
      g.opaque = true
      return g
    }
    let sizes = device.accelerationStructureSizes(descriptor: desc)
    let surfaces = opaque.map { b in
      var base = b.params.baseColor
      base.w = b.geometry.indexType == .uint16 ? 1 : 0
      if b.sampledEmitter { base.w += 2 }
      var glow = b.litMaterial.emission
      glow.w = b.params.factors.y
      return HitSurface(
        vertices: b.geometry.vertices.gpuAddress, indices: b.geometry.indices.gpuAddress,
        albedo: b.maps[0].gpuResourceID, emission: b.maps[3].gpuResourceID, base: base, glow: glow,
        roughness: b.params.factors.x, window: b.params.window)
    }
    guard
      let table = device.makeBuffer(
        bytes: surfaces, length: MemoryLayout<HitSurface>.stride * surfaces.count),
      let accel = device.makeAccelerationStructure(size: sizes.accelerationStructureSize),
      let scratch = device.makeBuffer(
        length: sizes.buildScratchBufferSize, options: .storageModePrivate),
      let build = cmd.makeAccelerationStructureCommandEncoder()
    else { return }
    build.label = "Build room ray intersections"
    build.build(
      accelerationStructure: accel, descriptor: desc, scratchBuffer: scratch, scratchBufferOffset: 0
    )
    build.endEncoding()
    guard let compute = cmd.makeComputeCommandEncoder() else { return }
    compute.label = "Trace indirect room lighting"
    compute.setAccelerationStructure(accel, bufferIndex: 0)
    compute.setBuffer(table, offset: 0, index: 1)
    compute.setBuffer(lights, offset: 0, index: 2)
    for b in opaque {
      resources.append(contentsOf: [b.geometry.vertices, b.geometry.indices, b.maps[0], b.maps[3]])
    }
    compute.useResources(resources, usage: .read)
    // Narrow emitters are easy to miss from the volume. Integrate their
    // direct contribution on the wall first so it participates in all bounces.
    var emitters = [SIMD4<Float>]()
    for name in ["bias_strip", "halo"] {
      guard let b = opaque.first(where: { $0.geometry.bounds[name] != nil }),
        let (lo, hi) = b.geometry.bounds[name]
      else {
        emitters += [.zero, .zero]
        continue
      }
      let center = (lo + hi) / 2
      let extent = (hi - lo) / 2
      let e = b.litMaterial.emission
      emitters.append([center.x, center.y, lo.z, extent.x])
      emitters.append([e.x, e.y, e.z, name == "halo" ? 0.012 : 2 * extent.y])
    }
    compute.setComputePipelineState(shadowKernel)
    emitters.withUnsafeBytes { bytes in
      compute.setBytes(bytes.baseAddress!, length: bytes.count, index: 3)
    }
    compute.setTexture(visibility, index: 0)
    compute.dispatchThreads(
      MTLSize(width: visibility.width, height: visibility.height, depth: diffuse.arrayLength + 1),
      threadsPerThreadgroup: MTLSize(width: 8, height: 8, depth: 1))
    compute.setComputePipelineState(pipeline)
    compute.setTexture(shadows, index: 0)
    compute.setTexture(visibility, index: 9)
    // Each pass reads a completed volume. Never propagate between cells in
    // the same dispatch, which would make the result depend on GPU scheduling.
    for pass in 0...2 {
      var bounce = UInt32(pass)
      compute.setBytes(&bounce, length: MemoryLayout<UInt32>.stride, index: 3)
      let output = pass == 1 ? scratchField : field
      let previous = pass == 1 ? field : scratchField
      for i in 0..<4 {
        compute.setTexture(output[i], index: 1 + i)
        compute.setTexture(previous[i], index: 5 + i)
      }
      compute.dispatchThreadgroups(
        grid, threadsPerThreadgroup: MTLSize(width: 64, height: 1, depth: 1))
    }
    compute.endEncoding()
    guard let mip = cmd.makeBlitCommandEncoder() else { return }
    for tex in field { mip.generateMipmaps(for: tex) }
    mip.generateMipmaps(for: visibility)
    mip.endEncoding()
    // Denoise only the indirect term, in each receiver's own plane.
    guard let filter = cmd.makeComputeCommandEncoder() else { return }
    filter.setComputePipelineState(diffuseKernel)
    for (i, tex) in field.enumerated() { filter.setTexture(tex, index: i) }
    filter.setTexture(diffuse, index: 4)
    filter.dispatchThreads(
      MTLSize(width: diffuse.width, height: diffuse.height, depth: diffuse.arrayLength),
      threadsPerThreadgroup: MTLSize(width: 8, height: 8, depth: 1))
    filter.endEncoding()
    worldRays = accel
    hitTable = table
    active = true
  }
}
