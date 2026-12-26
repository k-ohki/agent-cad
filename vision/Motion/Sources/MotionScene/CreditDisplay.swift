import Motion
import RealityKit
import simd

/// クレジットの数を、部品の平らな面に 2 桁の 7 セグメントで映す。
@MainActor
final class CreditDisplay {
    /// 0〜9 で光るセグメント（上・右上・右下・下・左下・左上・真ん中の順）
    static let digits: [[Int]] = [
        [0, 1, 2, 3, 4, 5], [1, 2], [0, 1, 6, 4, 3], [0, 1, 6, 2, 3], [5, 6, 1, 2], [0, 5, 6, 2, 3], [0, 5, 6, 2, 3, 4], [0, 1, 2],
        [0, 1, 2, 3, 4, 5, 6], [0, 1, 2, 3, 5, 6],
    ]
    private static let on = UnlitMaterial(color: .init(red: 1, green: 0.16, blue: 0.1, alpha: 1))
    private static let off = UnlitMaterial(color: .init(red: 0.16, green: 0.03, blue: 0.03, alpha: 1))

    /// 桁（上の位が先）ごとのセグメント
    private let segments: [[ModelEntity]]
    private(set) var shown = -1

    /// `part` は、モデルの座標に置いた部品。面の大きさは、面の上にある頂点から測る。
    init?(_ display: Step.Display, on part: Entity, in model: Entity) {
        let normal = simd_normalize(SIMD3<Float>(display.normal)), origin = SIMD3<Float>(display.origin / MachineScene.millimetres)
        // 立った面では上を上に、寝た面では奥を上にする
        let above: SIMD3<Float> = abs(normal.y) < 0.9 ? [0, 1, 0] : [0, 0, -1]
        let up = simd_normalize(above - simd_dot(above, normal) * normal), right = simd_cross(up, normal)
        let onFace = part.points(in: model).filter { abs(simd_dot($0 - origin, normal)) < 1e-4 }
        guard let first = onFace.first else { return nil }
        let flat = onFace.map { SIMD2(simd_dot($0, right), simd_dot($0, up)) }
        let low = flat.reduce(flat[0], simd_min), high = flat.reduce(flat[0], simd_max), size = high - low
        guard size.min() > 0 else { return nil }

        let height = min(0.7 * size.y, 0.7 * size.x), width = 0.5 * height, line = 0.13 * height
        let holder = Entity(), middle = (low + high) / 2
        holder.transform = Transform(
            rotation: simd_quatf(simd_float3x3(right, up, normal)),
            translation: simd_float3x3(right, up, normal) * SIMD3(middle.x, middle.y, simd_dot(first, normal) + 0.0005))
        let long = MeshResource.generateBox(size: [width - line, line * 0.9, 0.0005])
        let tall = MeshResource.generateBox(size: [line * 0.9, height / 2 - line, 0.0005])
        let w = width / 2, h = height / 2, quarter = height / 4
        let places: [(mesh: MeshResource, x: Float, y: Float)] = [
            (long, 0, h), (tall, w, quarter), (tall, w, -quarter), (long, 0, -h), (tall, -w, -quarter), (tall, -w, quarter), (long, 0, 0),
        ]
        segments = [-0.8 * width, 0.8 * width].map { (offset: Float) in
            places.map { place in
                let entity = ModelEntity(mesh: place.mesh, materials: [Self.off])
                entity.position = [place.x + offset, place.y, 0]
                holder.addChild(entity)
                return entity
            }
        }
        part.addChild(holder)
        holder.setTransformMatrix(holder.transform.matrix, relativeTo: model)
    }

    func show(_ number: Int) {
        guard number != shown else { return }
        shown = number
        for (digit, group) in zip([number / 10 % 10, number % 10], segments) {
            for (i, segment) in group.enumerated() {
                segment.model?.materials = [Self.digits[digit].contains(i) ? Self.on : Self.off]
            }
        }
    }
}
