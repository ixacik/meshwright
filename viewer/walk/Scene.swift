import Foundation
import MetalKit
import simd

// Same field order and alignment as the vertex and material structs in Metal.
private struct PackedVertex {
  let x, y, z: Float
  let color: UInt32
  let normal, tangent: SIMD4<Float16>
  let uv: SIMD2<Float>
}

struct WalkMaterial {
  let baseColor: SIMD4<Float>
  var emission: SIMD4<Float>  // RGB emission, occlusion strength
  let factors: SIMD4<Float>  // roughness, metallic, normal scale, alpha cutoff
  let extra: SIMD4<Float>  // transmission, IOR, coat, coat roughness
  let thickness: Float  // metres along the surface normal
  let oakFloor, cutPile, window: UInt32
}

private struct InstanceKey: Hashable {
  let name, block: String
  let position, basisX, basisY, basisZ: V
}

// Every batch is immutable. Old buffers remain valid for in-flight frames while
// the loader prepares only those groups whose membership or transform changed.
struct Geometry {
  static let vertexStride = MemoryLayout<PackedVertex>.stride
  let vertices, indices: MTLBuffer
  let count: Int
  let indexType: MTLIndexType
  let lower, upper: V
  let bounds: [String: (V, V)]
}

// Geometry is packed in world space at rest. Rotate it around the authored
// local Y axis in that same space, including children with other materials.
struct WalkSpin: Hashable {
  let pivot, axis: V
  let rpm: Float

  func transform(at seconds: Double) -> simd_float4x4 {
    let halfAngle =
      Float((seconds * Double(rpm) / 60).truncatingRemainder(dividingBy: 1)) * Float.pi
    let q = simd_quatf(vector: SIMD4(axis * sin(halfAngle), cos(halfAngle)))
    let r = simd_float3x3(q)
    return simd_float4x4(
      SIMD4(r[0], 0), SIMD4(r[1], 0), SIMD4(r[2], 0), SIMD4(pivot - r * pivot, 1))
  }
}

struct WalkBatch {
  let door: Int?
  let geometry: Geometry
  let spins: [WalkSpin]
  let name: String
  let twoSided: Bool
  let params: WalkMaterial
  let maps: [MTLTexture]  // albedo, normal, ORM, emissive
  let topNormal: V?  // Authored +Y, for a single panel with a top UV projection.
}

struct WalkScene {
  let reused: Int
  let batches: [WalkBatch]
  let bounds: [String: (SIMD3<Float>, SIMD3<Float>)]
}

// The wire format comes from packet() in viewer/web/model.mjs. A delta has
// complete metadata but omits blocks already held by the previous revision.
private struct Header: Decodable {
  let roots: [Int]
  let nodes: [Node]
  let meshes: [Mesh]
  let materials: [Material]
  let textures: [String]
  let offsets: [String: [Int]]

  struct Node: Decodable {
    struct Extras: Decodable { let spinRpm: Float? }
    let name: String
    let mesh: Int
    let translation: SIMD3<Float>
    let rotation: SIMD4<Float>
    let children: [Int]?
    let extras: Extras?
  }

  struct Mesh: Decodable {
    let key: String
    let material, vertices, count: Int
    let lightUV: Bool
  }

  struct Map: Decodable {
    let index: Int
    let scale, strength: Float?
  }

  struct PBR: Decodable {
    let baseColorFactor: SIMD4<Float>
    let metallicFactor, roughnessFactor: Float
    let baseColorTexture, metallicRoughnessTexture: Map?
  }

  struct Extensions: Decodable {
    struct Transmission: Decodable { let transmissionFactor: Float }
    struct Volume: Decodable { let thicknessFactor: Float? }
    struct IOR: Decodable { let ior: Float }
    struct Coat: Decodable { let clearcoatFactor, clearcoatRoughnessFactor: Float }
    let KHR_materials_transmission: Transmission?
    let KHR_materials_volume: Volume?
    let KHR_materials_ior: IOR?
    let KHR_materials_clearcoat: Coat?
  }

  struct Material: Decodable {
    let name: String
    let doubleSided: Bool
    let pbrMetallicRoughness: PBR
    let normalTexture, emissiveTexture, occlusionTexture: Map?
    let emissiveFactor: SIMD3<Float>
    let alphaCutoff: Float?
    let extensions: Extensions?

    var params: WalkMaterial {
      let pbr = pbrMetallicRoughness
      let coat = extensions?.KHR_materials_clearcoat
      return WalkMaterial(
        baseColor: pbr.baseColorFactor,
        emission: SIMD4(emissiveFactor, occlusionTexture.map { $0.strength ?? 1 } ?? 0),
        factors: SIMD4(
          pbr.roughnessFactor, pbr.metallicFactor,
          normalTexture.map { $0.scale ?? 1 } ?? 0, alphaCutoff ?? -1),
        extra: SIMD4(
          extensions?.KHR_materials_transmission?.transmissionFactor ?? 0,
          extensions?.KHR_materials_ior?.ior ?? 1.5,
          coat?.clearcoatFactor ?? 0, coat?.clearcoatRoughnessFactor ?? 0),
        thickness: extensions?.KHR_materials_volume?.thicknessFactor ?? 0,
        oakFloor: name == "oak_floor" ? 1 : 0, cutPile: name == "wool" ? 1 : 0,
        window: name == "nightpane" ? 1 : (name == "pleat" ? 2 : 0))
    }
  }
}

private struct SceneError: LocalizedError {
  let errorDescription: String?
  init(_ message: String) { errorDescription = message }
}

private struct Instance {
  let node: Header.Node
  let rotation: simd_float3x3
  let translation: SIMD3<Float>
}

// Load on one serial queue. Only a complete, validated scene replaces the
// cache, so the renderer can retain the previous frame on a failed edit.
final class SceneLoader {
  private let device: MTLDevice
  private let loader: MTKTextureLoader
  private var blocks = [String: Data]()
  private var geometry = [[InstanceKey]: Geometry]()
  private var images = [String: MTLTexture]()

  init(device: MTLDevice) {
    self.device = device
    loader = MTKTextureLoader(device: device)
  }

  func load(_ data: Data) throws -> WalkScene {
    guard data.count >= 4 else { throw SceneError("Missing Meshwright packet header") }
    let size = data.withUnsafeBytes { Int($0.loadUnaligned(as: UInt32.self).littleEndian) }
    guard size > 0, size <= data.count - 4 else { throw SceneError("Truncated header") }
    let start = data.startIndex + 4
    let payload = start + size
    let info = try JSONDecoder().decode(Header.self, from: data[start..<payload])
    var next = [String: Data]()
    // A cached slice must not retain an entire previous scene packet.
    for key in Set(info.meshes.map(\.key) + info.textures) {
      if let cached = blocks[key] {
        next[key] = cached
        continue
      }
      guard let span = info.offsets[key], span.count == 2,
        span[0] >= 0, span[1] > 0, span[1] <= data.endIndex - payload,
        span[0] <= data.endIndex - payload - span[1]
      else {
        throw SceneError("Missing or incomplete scene block \(key)")
      }
      let offset = payload + span[0]
      next[key] = data.subdata(in: offset..<offset + span[1])
    }

    let stride = MemoryLayout<PackedVertex>.stride
    let vertexLimit = min(Int(UInt32.max), device.maxBufferLength / stride)
    let indexLimit = device.maxBufferLength / MemoryLayout<UInt32>.stride
    var vertexCount = 0
    var indexCount = 0
    struct BatchKey: Hashable {
      let door: Int?
      let material: Int
      let spins: [WalkSpin]
    }
    var groups = [BatchKey: [Instance]]()
    var order = [BatchKey]()
    var visited = Set<Int>()
    var queue = info.roots.map { ($0, matrix_identity_float3x3, V.zero, [WalkSpin]()) }
    while let (id, parent, origin, inherited) = queue.popLast() {
      guard info.nodes.indices.contains(id), visited.insert(id).inserted else {
        throw SceneError("Invalid scene hierarchy at node \(id)")
      }
      let node = info.nodes[id]
      guard info.meshes.indices.contains(node.mesh) else {
        throw SceneError("Missing mesh for \(node.name)")
      }
      let mesh = info.meshes[node.mesh]
      guard info.materials.indices.contains(mesh.material),
        mesh.vertices > 0, mesh.vertices <= vertexLimit - vertexCount,
        mesh.count > 0, mesh.count % 3 == 0, mesh.count <= indexLimit - indexCount,
        next[mesh.key]?.count == 4 * (mesh.vertices * (mesh.lightUV ? 17 : 15) + mesh.count)
      else {
        throw SceneError("Invalid geometry for \(node.name)")
      }
      vertexCount += mesh.vertices
      indexCount += mesh.count
      let rotation = parent * simd_float3x3(simd_quatf(vector: node.rotation))
      let translation = parent * node.translation + origin
      var spins = inherited
      if let rpm = node.extras?.spinRpm, rpm != 0 {
        spins.append(WalkSpin(pivot: translation, axis: normalize(rotation[1]), rpm: rpm))
      }
      let door = livingRoomOnly ? nil : WalkDoor.flat.firstIndex { node.name.hasPrefix($0.prefix) }
      let batch = BatchKey(door: door, material: mesh.material, spins: spins)
      if groups[batch] == nil { order.append(batch) }
      groups[batch, default: []].append(
        Instance(node: node, rotation: rotation, translation: translation))
      for child in node.children ?? [] { queue.append((child, rotation, translation, spins)) }
    }

    guard vertexCount > 0, indexCount > 0 else { throw SceneError("Scene is empty") }
    var fresh = [[InstanceKey]: Geometry]()
    var reused = 0
    var bounds = [String: (SIMD3<Float>, SIMD3<Float>)]()
    var batches = [WalkBatch]()
    var nextImages = [String: MTLTexture]()

    func texture(_ map: Header.Map?, srgb: Bool = false, normal: Bool = false) throws -> MTLTexture
    {
      let key: String
      if let map = map {
        guard info.textures.indices.contains(map.index) else {
          throw SceneError("Unknown texture index")
        }
        key = info.textures[map.index]
      } else {
        key = normal ? "flat" : "white"
      }
      let id = (srgb ? "color:" : "linear:") + key
      if let hit = nextImages[id] { return hit }
      let result: MTLTexture
      if let old = images[id] {
        result = old
      } else if let png = next[key] {
        result = try autoreleasepool {
          try loader.newTexture(
            data: png,
            options: [
              .SRGB: srgb, .generateMipmaps: true,
              .origin: MTKTextureLoader.Origin.topLeft,
              .textureUsage: MTLTextureUsage.shaderRead.rawValue,
            ])
        }
      } else {
        let desc = MTLTextureDescriptor.texture2DDescriptor(
          pixelFormat: srgb ? .rgba8Unorm_srgb : .rgba8Unorm, width: 1, height: 1, mipmapped: false)
        guard let pixel = device.makeTexture(descriptor: desc) else {
          throw SceneError("Cannot allocate fallback texture")
        }
        var rgba: UInt32 = normal ? 0xffff_8080 : 0xffff_ffff
        pixel.replace(
          region: MTLRegionMake2D(0, 0, 1, 1), mipmapLevel: 0, withBytes: &rgba, bytesPerRow: 4)
        result = pixel
      }
      nextImages[id] = result
      return result
    }

    for batch in order.sorted(by: { $0.material < $1.material }) {
      let group = groups[batch]!
      let key = group.map { item in
        InstanceKey(
          name: item.node.name, block: info.meshes[item.node.mesh].key,
          position: item.translation, basisX: item.rotation[0],
          basisY: item.rotation[1], basisZ: item.rotation[2])
      }
      let geo: Geometry
      if let cached = geometry[key] {
        geo = cached
        reused += 1
      } else {
        let nv = group.reduce(0) { $0 + info.meshes[$1.node.mesh].vertices }
        let ni = group.reduce(0) { $0 + info.meshes[$1.node.mesh].count }
        let small = nv <= 65536
        guard let vb = device.makeBuffer(length: nv * stride, options: .storageModeShared),
          let ib = device.makeBuffer(length: ni * (small ? 2 : 4), options: .storageModeShared)
        else { throw SceneError("Could not allocate scene buffers for \(nv) vertices") }
        let vertices = vb.contents().bindMemory(to: PackedVertex.self, capacity: nv)
        var firstVertex = 0
        var firstIndex = 0
        var entries = [String: (V, V)]()
        var low = V(repeating: .infinity)
        var high = -low
        for instance in group {
          let mesh = info.meshes[instance.node.mesh]
          guard let bytes = next[mesh.key] else { throw SceneError("Missing mesh") }
          let box = try Self.pack(
            instance, mesh, bytes, firstVertex, vertices + firstVertex,
            ib.contents() + firstIndex * (small ? 2 : 4), small)
          entries[instance.node.name] = box
          low = min(low, box.0)
          high = max(high, box.1)
          firstVertex += mesh.vertices
          firstIndex += mesh.count
        }
        geo = Geometry(
          vertices: vb, indices: ib, count: ni, indexType: small ? .uint16 : .uint32,
          lower: low, upper: high, bounds: entries)
      }
      fresh[key] = geo
      bounds.merge(geo.bounds) { _, b in b }
      let material = info.materials[batch.material]
      let pbr = material.pbrMetallicRoughness
      let maps = try [
        texture(pbr.baseColorTexture, srgb: true),
        texture(material.normalTexture, normal: true),
        texture(pbr.metallicRoughnessTexture),
        texture(material.emissiveTexture, srgb: true),
      ]
      batches.append(
        WalkBatch(
          door: batch.door, geometry: geo, spins: batch.spins,
          name: material.name, twoSided: material.doubleSided,
          params: material.params, maps: maps,
          topNormal: group.count == 1 ? group[0].rotation[1] : nil))
    }
    blocks = next
    images = nextImages
    geometry = fresh
    return WalkScene(reused: reused, batches: batches, bounds: bounds)
  }

  // Geometry blocks are packed arrays: P3, N3, UV2, RGB3, T4, optional
  // lightmap UV2, then UInt32 indices. SIMD3 has a 16-byte stride in Swift.
  private static func pack(
    _ instance: Instance, _ mesh: Header.Mesh, _ bytes: Data, _ base: Int,
    _ vertices: UnsafeMutablePointer<PackedVertex>,
    _ indices: UnsafeMutableRawPointer, _ small: Bool
  ) throws -> (SIMD3<Float>, SIMD3<Float>) {
    try bytes.withUnsafeBytes { raw in
      let n = mesh.vertices
      @inline(__always) func vector(_ offset: Int) -> SIMD3<Float> {
        // All 3-channel streams have at least one full stream after them.
        let v = raw.loadUnaligned(fromByteOffset: offset * 4, as: SIMD4<Float>.self)
        return SIMD3(v.x, v.y, v.z)
      }
      var low = SIMD3<Float>(repeating: .infinity)
      var high = -low
      let r = instance.rotation
      for i in 0..<n {
        let p = r * vector(3 * i) + instance.translation
        let normal = r * vector(3 * n + 3 * i)
        let uv = raw.loadUnaligned(fromByteOffset: (6 * n + 2 * i) * 4, as: SIMD2<Float>.self)
        let color = vector(8 * n + 3 * i)
        let t = raw.loadUnaligned(fromByteOffset: (11 * n + 4 * i) * 4, as: SIMD4<Float>.self)
        low = simd_min(low, p)
        high = simd_max(high, p)
        let rgb = SIMD3<UInt32>(simd_clamp(color, .zero, V(repeating: 1)) * 255 + 0.5)
        let packed = rgb.x | (rgb.y << 8) | (rgb.z << 16)
        vertices[i] = PackedVertex(
          x: p.x, y: p.y, z: p.z, color: packed,
          normal: SIMD4<Float16>(SIMD4(normal, 0)),
          tangent: SIMD4<Float16>(SIMD4(r * V(t.x, t.y, t.z), t.w)), uv: uv)
      }
      let start = n * (mesh.lightUV ? 17 : 15)
      for i in 0..<mesh.count {
        let j = raw.loadUnaligned(fromByteOffset: (start + i) * 4, as: UInt32.self)
        guard j < UInt32(n) else { throw SceneError("Index outside \(instance.node.name)") }
        let index = UInt32(base) + j
        if small {
          indices.storeBytes(of: UInt16(index), toByteOffset: i * 2, as: UInt16.self)
        } else {
          indices.storeBytes(of: index, toByteOffset: i * 4, as: UInt32.self)
        }
      }
      return (low, high)
    }
  }
}

// Pick once on mouse-down against the same indexed triangles used by Walk.
// Check opaque foreground objects too, so pressing the laptop or laundry
// cannot grab the bedding behind it.
extension Geometry {
  func hit(from eye: V, direction: V, limit: Float) -> (depth: Float, normal: V)? {
    let inv = 1 / direction.replacing(with: 1e-8, where: abs(direction) .< 1e-8)
    let a = (lower - eye) * inv
    let b = (upper - eye) * inv
    guard max(0, simd_min(a, b).max()) <= min(limit, simd_max(a, b).min()) else { return nil }
    let verts = vertices.contents().assumingMemoryBound(to: PackedVertex.self)
    let raw = indices.contents()
    let small = indexType == .uint16
    func point(_ i: Int) -> V {
      let j =
        small
        ? Int(raw.load(fromByteOffset: i * 2, as: UInt16.self))
        : Int(raw.load(fromByteOffset: i * 4, as: UInt32.self))
      let p = verts[j]
      return V(p.x, p.y, p.z)
    }
    var depth = limit
    var normal = V.zero
    for i in stride(from: 0, to: count, by: 3) {
      let p = point(i)
      let u = point(i + 1) - p
      let v = point(i + 2) - p
      let h = cross(direction, v)
      let det = dot(u, h)
      if abs(det) < 1e-10 { continue }
      let s = eye - p
      let x = dot(s, h) / det
      if x < 0 || x > 1 { continue }
      let q = cross(s, u)
      let y = dot(direction, q) / det
      if y < 0 || x + y > 1 { continue }
      let t = dot(v, q) / det
      if t > 0.016 && t < depth {
        depth = t
        normal = normalize(cross(u, v)) * (det > 0 ? 1 : -1)
      }
    }
    return depth < limit ? (depth, normal) : nil
  }
}
