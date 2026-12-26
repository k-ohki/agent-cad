import RealityKit
import simd

/// 動く部品の当たり判定: 表面の平らな所ごとの、薄い凸の板の集まり。
///
/// 三角形のメッシュのままの形は、動かしても、載っているものを運ばず、押しもしない（RealityKit で確かめた）。
/// 部品全体の凸包では、引き出しや扉のポケットの中が埋まる。そこで、表面を平らな所に分け、裏へ少し厚みを付けて、1 枚ずつを凸の形にする。
struct Plates {
    /// 板の厚み（m）
    private static let thickness: Float = 0.003
    /// これより細い所（文字・縁の丸みなど）は、物を支えないので除く（m）
    private static let narrow: Float = 0.008
    /// 分けた三角形がこれより細ければ、凸の形を作れないので除く（m）。空くすき間も、この幅まで
    private static let sliver: Float = 0.0005

    /// 板ごとの頂点。
    private(set) var hulls: [[SIMD3<Float>]] = []

    /// `points` の 3 つずつが三角形（表から見て反時計回り）。
    init(triangles points: [SIMD3<Float>]) {
        for region in Self.regions(points) {
            let outline = Self.hull(region.corners, normal: region.normal)
            guard Self.width(outline) >= Self.narrow else { continue }
            // へこんだ所のある平面は、三角形のまま使う
            let isConvex = region.area > 0.98 * Self.area(outline)
            let pieces = isConvex ? [outline] : region.triangles.map { Self.hull($0, normal: region.normal) }
            for face in pieces.filter({ Self.width($0) >= Self.sliver }).map({ $0.map(\.point) }) {
                hulls.append(face + face.map { $0 - region.normal * Self.thickness })
            }
        }
    }

    /// `models`（部品の中の、形を持つ物体）の表面を、`part` から見た位置で集める。
    @MainActor
    static func shapes(of models: [Entity], in part: Entity) async throws -> [ShapeResource] {
        var points: [SIMD3<Float>] = []
        for target in models {
            guard let mesh = target.components[ModelComponent.self]?.mesh else { continue }
            let place = target.transformMatrix(relativeTo: part)
            for instance in mesh.contents.instances {
                guard let model = mesh.contents.models[instance.model] else { continue }
                for piece in model.parts {
                    let at = piece.positions.elements.map { p in
                        let q = place * instance.transform * SIMD4(p, 1)
                        return SIMD3(q.x, q.y, q.z)
                    }
                    points += (piece.triangleIndices?.elements).map { $0.map { at[Int($0)] } } ?? at
                }
            }
        }
        var hulls = Plates(triangles: points).hulls
        if hulls.isEmpty { hulls = [points] }  // 細かい部品は、全体を 1 つの凸の形にする
        // 1 つずつ待つと、そのたびに画面の 1 コマ分かかるので、まとめて頼む
        return try await withThrowingTaskGroup(of: (Int, ShapeResource).self) { group in
            for (i, hull) in hulls.enumerated() { group.addTask { (i, try await .generateConvex(from: hull)) } }
            var shapes: [Int: ShapeResource] = [:]
            for try await (i, shape) in group { shapes[i] = shape }
            return hulls.indices.map { shapes[$0]! }  // 並びも、いつも同じにする
        }
    }

    // MARK: 平らな所

    private struct Region {
        let normal: SIMD3<Float>
        var triangles: [[SIMD3<Float>]] = []
        var area: Float = 0
        var corners: [SIMD3<Float>] { triangles.flatMap { $0 } }
    }

    /// 辺でつながった、同じ平面の三角形をまとめる。
    private static func regions(_ points: [SIMD3<Float>]) -> [Region] {
        typealias Key = SIMD3<Int32>
        func key(_ p: SIMD3<Float>) -> Key { Key(p * 1e5, rounding: .toNearestOrEven) }  // 0.01 mm まで同じなら、同じ点
        struct Edge: Hashable { let a, b: Key }
        struct Face { let corners: [SIMD3<Float>]; let normal: SIMD3<Float>; let area: Float }
        var faces: [Face] = []
        var sides: [Edge: [Int]] = [:]
        for i in stride(from: 0, to: points.count - 2, by: 3) {
            let c = Array(points[i..<i + 3]), n = simd_cross(c[1] - c[0], c[2] - c[0]), size = simd_length(n)
            guard size > 1e-12 else { continue }
            for k in 0..<3 { sides[Edge(a: key(c[k]), b: key(c[(k + 1) % 3])), default: []].append(faces.count) }
            faces.append(Face(corners: c, normal: n / size, area: size / 2))
        }
        var seen = [Bool](repeating: false, count: faces.count), out: [Region] = []
        for first in faces.indices where !seen[first] {
            let normal = faces[first].normal, level = simd_dot(normal, faces[first].corners[0])
            var region = Region(normal: normal), queue = [first]
            seen[first] = true
            while let i = queue.popLast() {
                let c = faces[i].corners
                region.triangles.append(c)
                region.area += faces[i].area
                for k in 0..<3 {
                    for j in sides[Edge(a: key(c[(k + 1) % 3]), b: key(c[k]))] ?? []
                    where !seen[j] && simd_dot(faces[j].normal, normal) > 0.9999
                        && faces[j].corners.allSatisfy({ abs(simd_dot($0, normal) - level) < 2e-5 })
                    {
                        seen[j] = true
                        queue.append(j)
                    }
                }
            }
            out.append(region)
        }
        return out
    }

    // MARK: 平面の上の凸包

    private struct Corner {
        let at: SIMD2<Float>
        let point: SIMD3<Float>
    }

    /// 反時計回りの凸包。
    private static func hull(_ points: [SIMD3<Float>], normal: SIMD3<Float>) -> [Corner] {
        let u = simd_normalize(simd_cross(abs(normal.x) < 0.9 ? [1, 0, 0] : [0, 1, 0], normal)), v = simd_cross(normal, u)
        let sorted = points.map { Corner(at: [simd_dot($0, u), simd_dot($0, v)], point: $0) }
            .sorted { ($0.at.x, $0.at.y) < ($1.at.x, $1.at.y) }
        func half(_ corners: [Corner]) -> [Corner] {
            var out: [Corner] = []
            for c in corners {
                while out.count > 1, turn(out[out.count - 2].at, out[out.count - 1].at, c.at) <= 1e-10 { out.removeLast() }
                out.append(c)
            }
            return out.dropLast()
        }
        return half(sorted) + half(sorted.reversed())
    }

    private static func turn(_ a: SIMD2<Float>, _ b: SIMD2<Float>, _ c: SIMD2<Float>) -> Float {
        (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    }

    private static func area(_ outline: [Corner]) -> Float {
        zip(outline, outline.dropFirst() + outline.prefix(1)).reduce(0) { $0 + $1.0.at.x * $1.1.at.y - $1.1.at.x * $1.0.at.y } / 2
    }

    /// いちばん狭い向きの幅。
    private static func width(_ outline: [Corner]) -> Float {
        guard outline.count > 2 else { return 0 }
        return zip(outline, outline.dropFirst() + outline.prefix(1)).map { a, b in
            outline.map { turn(a.at, b.at, $0.at) }.max()! / simd_distance(a.at, b.at)
        }.min()!
    }
}
