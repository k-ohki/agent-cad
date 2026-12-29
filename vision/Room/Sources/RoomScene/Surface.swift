import CoreGraphics
import Foundation
import Metal
import RealityKit
import Room

/// 光を当てた形を描く材質。頂点の色に、模様の濃淡を掛けるだけ。光の計算は済んでいるので、部屋の広さで重くならない。
@MainActor
struct Surface {
    private var materials: [Kind: any RealityKit.Material] = [:]

    /// 頂点の色と模様を読むために、材質を文字で書く（`UnlitMaterial` は頂点の色を使えない）。
    private static let graph = """
        #usda 1.0
        (
            defaultPrim = "Root"
            metersPerUnit = 1
            upAxis = "Y"
        )
        def Xform "Root"
        {
            def Material "Paint"
            {
                asset inputs:pattern (colorSpace = "raw")
                token outputs:mtlx:surface.connect = </Root/Paint/Surface.outputs:out>
                def Shader "Surface"
                {
                    uniform token info:id = "ND_realitykit_unlit_surfaceshader"
                    color3f inputs:color.connect = </Root/Paint/Mix.outputs:out>
                    bool inputs:applyPostProcessToneMap = 0
                    token outputs:out
                }
                def Shader "Mix"
                {
                    uniform token info:id = "ND_multiply_color3"
                    color3f inputs:in1.connect = </Root/Paint/Light.outputs:out>
                    color3f inputs:in2.connect = </Root/Paint/Twice.outputs:out>
                    color3f outputs:out
                }
                def Shader "Twice"
                {
                    uniform token info:id = "ND_multiply_color3FA"
                    color3f inputs:in1.connect = </Root/Paint/Pattern.outputs:out>
                    float inputs:in2 = 2
                    color3f outputs:out
                }
                def Shader "Light"
                {
                    uniform token info:id = "ND_geomcolor_color3"
                    color3f outputs:out
                }
                def Shader "Pattern"
                {
                    uniform token info:id = "ND_RealityKitTexture2D_color3"
                    asset inputs:file.connect = </Root/Paint.inputs:pattern>
                    string inputs:u_wrap_mode = "repeat"
                    string inputs:v_wrap_mode = "repeat"
                    int inputs:max_anisotropy = 8
                    color3f outputs:out
                }
            }
        }
        """

    init() async throws {
        let base = try await ShaderGraphMaterial(named: "/Root/Paint", from: Data(Self.graph.utf8))
        for kind in [Kind.plain, .planks, .wood, .tatami, .tile, .fabric] {
            var material = base
            // 部屋の中からは、薄い板の裏も見える
            material.faceCulling = .none
            try material.setParameter(name: "pattern", value: .textureResource(await Self.texture(kind)))
            materials[kind] = material
        }
        var glass = UnlitMaterial(applyPostProcessToneMap: false)
        glass.color = .init(tint: .init(red: 0.80, green: 0.88, blue: 0.92, alpha: 1))
        glass.blending = .transparent(opacity: 0.10)
        glass.faceCulling = .none
        materials[.glass] = glass
    }

    /// 模様。細かい所は遠くではならして（ミップマップ）、ちらつかせない。
    private static func texture(_ kind: Kind) async throws -> TextureResource {
        let (w, h) = kind == .plain ? (4, 4) : kind == .planks ? (2048, 1024) : (1024, 1024)
        let bytes = await Task.detached { kind.picture(width: w, height: h) }.value
        return try await TextureResource(image: picture(bytes, w, h, linear: true), options: .init(semantic: .raw, mipmapsMode: .allocateAndGenerateAll))
    }

    static func picture(_ bytes: [UInt8], _ width: Int, _ height: Int, linear: Bool = false, alpha: Bool = false) throws -> CGImage {
        let space = CGColorSpace(name: linear ? CGColorSpace.linearSRGB : CGColorSpace.sRGB)!
        let info = CGBitmapInfo(rawValue: (alpha ? CGImageAlphaInfo.premultipliedLast : .noneSkipLast).rawValue)
        guard let data = CGDataProvider(data: Data(bytes) as CFData),
            let image = CGImage(
                width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: 4 * width, space: space, bitmapInfo: info,
                provider: data, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
        else { throw CocoaError(.coderInvalidValue) }
        return image
    }

    func model(_ painted: Painted) throws -> (ModelComponent, LowLevelMesh) {
        typealias V = Painted.Vertex
        let mesh = try LowLevelMesh(
            descriptor: .init(
                vertexCapacity: painted.vertices.count,
                vertexAttributes: [
                    .init(semantic: .position, format: .float3, offset: MemoryLayout<V>.offset(of: \.position)!),
                    .init(semantic: .color, format: .float4, offset: MemoryLayout<V>.offset(of: \.color)!),
                    .init(semantic: .uv0, format: .float2, offset: MemoryLayout<V>.offset(of: \.uv)!),
                ],
                vertexLayouts: [.init(bufferIndex: 0, bufferStride: MemoryLayout<V>.stride)],
                indexCapacity: painted.indices.count, indexType: .uint32))
        mesh.withUnsafeMutableBytes(bufferIndex: 0) { to in
            painted.vertices.withUnsafeBytes { to.copyMemory(from: $0) }
        }
        mesh.withUnsafeMutableIndices { to in painted.indices.withUnsafeBytes { to.copyMemory(from: $0) } }
        let bounds = BoundingBox(min: painted.box.low, max: painted.box.high)
        mesh.parts.replaceAll(
            painted.parts.enumerated().map { i, part in
                .init(indexOffset: part.range.lowerBound * 4, indexCount: part.range.count, topology: .triangle, materialIndex: i, bounds: bounds)
            })
        return (ModelComponent(mesh: try MeshResource(from: mesh), materials: painted.parts.map { materials[$0.kind]! }), mesh)
    }

    /// 動かした家具の色だけを替える。
    static func recolor(_ mesh: LowLevelMesh, _ colors: [SIMD3<Float>]) {
        mesh.withUnsafeMutableBytes(bufferIndex: 0) { to in
            let v = to.bindMemory(to: Painted.Vertex.self)
            for (i, c) in colors.enumerated() { v[i].color = (c.x, c.y, c.z, 1) }
        }
    }
}
