import Foundation
import MetalKit
import simd

// Same field order and alignment as the vertex and material structs in Metal.
private struct PackedVertex {
    let position, normal, tangent, uv, color: SIMD4<Float>
}

struct WalkMaterial {
    let baseColor: SIMD4<Float>
    let emission: SIMD4<Float> // RGB emission, occlusion strength
    let factors: SIMD4<Float>  // roughness, metallic, normal scale, alpha cutoff
    let extra: SIMD4<Float>    // transmission, IOR, coat, coat roughness
}

struct WalkBatch {
    let offset: Int // byte offset into the shared UInt32 index buffer
    let count: Int
    let name: String
    let twoSided: Bool
    let params: WalkMaterial
    let maps: [MTLTexture] // albedo, normal, ORM, emissive
}

struct WalkScene {
    let vertices: MTLBuffer
    let indices: MTLBuffer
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
        let name: String
        let mesh: Int
        let translation: SIMD3<Float>
        let rotation: SIMD4<Float>
        let children: [Int]?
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
        struct IOR: Decodable { let ior: Float }
        struct Coat: Decodable { let clearcoatFactor, clearcoatRoughnessFactor: Float }
        let KHR_materials_transmission: Transmission?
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
                emission: SIMD4(emissiveFactor, occlusionTexture?.strength ?? 0),
                factors: SIMD4(pbr.roughnessFactor, pbr.metallicFactor,
                               normalTexture?.scale ?? 0, alphaCutoff ?? -1),
                extra: SIMD4(extensions?.KHR_materials_transmission?.transmissionFactor ?? 0,
                             extensions?.KHR_materials_ior?.ior ?? 1.5,
                             coat?.clearcoatFactor ?? 0, coat?.clearcoatRoughnessFactor ?? 0))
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
                  span[0] <= data.endIndex - payload - span[1] else {
                throw SceneError("Missing or incomplete scene block \(key)")
            }
            let offset = payload + span[0]
            next[key] = data.subdata(in: offset..<offset + span[1])
        }

        let stride = MemoryLayout<PackedVertex>.stride
        let vertexLimit = min(Int(UInt32.max), device.maxBufferLength / stride)
        let indexLimit = device.maxBufferLength / MemoryLayout<UInt32>.stride
        var vertexCount = 0, indexCount = 0
        var groups = Array(repeating: [Instance](), count: info.materials.count)
        var visited = Set<Int>()
        var queue = info.roots.map { ($0, matrix_identity_float3x3, SIMD3<Float>.zero) }
        while let (id, parent, origin) = queue.popLast() {
            guard info.nodes.indices.contains(id), visited.insert(id).inserted else {
                throw SceneError("Invalid scene hierarchy at node \(id)")
            }
            let node = info.nodes[id]
            guard info.meshes.indices.contains(node.mesh) else { throw SceneError("Missing mesh for \(node.name)") }
            let mesh = info.meshes[node.mesh]
            guard groups.indices.contains(mesh.material),
                  mesh.vertices > 0, mesh.vertices <= vertexLimit - vertexCount,
                  mesh.count > 0, mesh.count % 3 == 0, mesh.count <= indexLimit - indexCount,
                  next[mesh.key]?.count == 4 * (mesh.vertices * (mesh.lightUV ? 17 : 15) + mesh.count) else {
                throw SceneError("Invalid geometry for \(node.name)")
            }
            vertexCount += mesh.vertices
            indexCount += mesh.count
            let rotation = parent * simd_float3x3(simd_quatf(vector: node.rotation))
            let translation = parent * node.translation + origin
            groups[mesh.material].append(Instance(node: node, rotation: rotation, translation: translation))
            for child in node.children ?? [] { queue.append((child, rotation, translation)) }
        }

        guard vertexCount > 0, indexCount > 0,
              let vb = device.makeBuffer(length: vertexCount * stride, options: .storageModeShared),
              let ib = device.makeBuffer(length: indexCount * 4, options: .storageModeShared) else {
            throw SceneError("Could not allocate scene buffers for \(vertexCount) vertices")
        }
        let vertices = vb.contents().bindMemory(to: PackedVertex.self, capacity: vertexCount)
        let indices = ib.contents().bindMemory(to: UInt32.self, capacity: indexCount)
        var bounds = [String: (SIMD3<Float>, SIMD3<Float>)]()
        var batches = [WalkBatch]()
        var nextImages = [String: MTLTexture]()
        var firstVertex = 0, firstIndex = 0

        func texture(_ map: Header.Map?, srgb: Bool = false, normal: Bool = false) throws -> MTLTexture {
            let key: String
            if let map = map {
                guard info.textures.indices.contains(map.index) else { throw SceneError("Unknown texture index") }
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
                    try loader.newTexture(data: png, options: [
                        .SRGB: srgb, .generateMipmaps: true,
                        .origin: MTKTextureLoader.Origin.topLeft,
                        .textureUsage: MTLTextureUsage.shaderRead.rawValue
                    ])
                }
            } else {
                let desc = MTLTextureDescriptor.texture2DDescriptor(
                    pixelFormat: srgb ? .rgba8Unorm_srgb : .rgba8Unorm, width: 1, height: 1, mipmapped: false)
                guard let pixel = device.makeTexture(descriptor: desc) else { throw SceneError("Cannot allocate fallback texture") }
                var rgba: UInt32 = normal ? 0xffff8080 : 0xffffffff
                pixel.replace(region: MTLRegionMake2D(0, 0, 1, 1), mipmapLevel: 0, withBytes: &rgba, bytesPerRow: 4)
                result = pixel
            }
            nextImages[id] = result
            return result
        }

        for (id, group) in groups.enumerated() where !group.isEmpty {
            let begin = firstIndex
            for instance in group {
                let mesh = info.meshes[instance.node.mesh]
                guard let bytes = next[mesh.key] else { throw SceneError("Missing mesh") }
                bounds[instance.node.name] = try Self.pack(instance, mesh, bytes, firstVertex,
                                                         vertices + firstVertex, indices + firstIndex)
                firstVertex += mesh.vertices
                firstIndex += mesh.count
            }
            let material = info.materials[id]
            let pbr = material.pbrMetallicRoughness
            let maps = try [
                texture(pbr.baseColorTexture, srgb: true),
                texture(material.normalTexture, normal: true),
                texture(pbr.metallicRoughnessTexture),
                texture(material.emissiveTexture, srgb: true)
            ]
            batches.append(WalkBatch(offset: begin * 4, count: firstIndex - begin,
                                     name: material.name, twoSided: material.doubleSided,
                                     params: material.params, maps: maps))
        }
        blocks = next
        images = nextImages
        return WalkScene(vertices: vb, indices: ib, batches: batches, bounds: bounds)
    }

    // Geometry blocks are packed arrays: P3, N3, UV2, RGB3, T4, optional
    // lightmap UV2, then UInt32 indices. SIMD3 has a 16-byte stride in Swift.
    private static func pack(_ instance: Instance, _ mesh: Header.Mesh, _ bytes: Data, _ base: Int,
                             _ vertices: UnsafeMutablePointer<PackedVertex>,
                             _ indices: UnsafeMutablePointer<UInt32>) throws -> (SIMD3<Float>, SIMD3<Float>) {
        try bytes.withUnsafeBytes { raw in
            let n = mesh.vertices
            @inline(__always) func vector(_ offset: Int) -> SIMD3<Float> {
                // All 3-channel streams have at least one full stream after them.
                let v = raw.loadUnaligned(fromByteOffset: offset * 4, as: SIMD4<Float>.self)
                return SIMD3(v.x, v.y, v.z)
            }
            var low = SIMD3<Float>(repeating: .infinity), high = -low
            let r = instance.rotation
            for i in 0..<n {
                let p = r * vector(3 * i) + instance.translation
                let normal = r * vector(3 * n + 3 * i)
                let uv = raw.loadUnaligned(fromByteOffset: (6 * n + 2 * i) * 4, as: SIMD2<Float>.self)
                let color = vector(8 * n + 3 * i)
                let t = raw.loadUnaligned(fromByteOffset: (11 * n + 4 * i) * 4, as: SIMD4<Float>.self)
                let light = mesh.lightUV
                    ? raw.loadUnaligned(fromByteOffset: (15 * n + 2 * i) * 4, as: SIMD2<Float>.self) : .zero
                low = simd_min(low, p)
                high = simd_max(high, p)
                vertices[i] = PackedVertex(position: SIMD4(p, 1), normal: SIMD4(normal, 0),
                                           tangent: SIMD4(r * SIMD3(t.x, t.y, t.z), t.w),
                                           uv: SIMD4(lowHalf: uv, highHalf: light), color: SIMD4(color, 1))
            }
            let start = n * (mesh.lightUV ? 17 : 15)
            for i in 0..<mesh.count {
                let j = raw.loadUnaligned(fromByteOffset: (start + i) * 4, as: UInt32.self)
                guard j < UInt32(n) else { throw SceneError("Index outside \(instance.node.name)") }
                indices[i] = UInt32(base) + j
            }
            return (low, high)
        }
    }
}
