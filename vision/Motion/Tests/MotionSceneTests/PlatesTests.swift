import RealityKit
import Testing
import simd

@testable import MotionScene

/// 直方体の 6 面の三角形（外から見て反時計回り）。`skip` の番号の面は作らない。
private func box(_ low: SIMD3<Float>, _ high: SIMD3<Float>, skip: Int? = nil) -> [SIMD3<Float>] {
    let v = (0..<8).map { SIMD3<Float>($0 & 1 == 0 ? low.x : high.x, $0 & 2 == 0 ? low.y : high.y, $0 & 4 == 0 ? low.z : high.z) }
    let faces = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]]
    return faces.enumerated().filter { $0.offset != skip }.flatMap { _, f in [f[0], f[1], f[2], f[0], f[2], f[3]].map { v[$0] } }
}

private func bounds(_ hull: [SIMD3<Float>]) -> SIMD3<Float> { hull.reduce(hull[0], simd_max) - hull.reduce(hull[0], simd_min) }

@Test func aBoxBecomesSixPlates() {
    let hulls = Plates(triangles: box([0, 0, 0], [0.3, 0.2, 0.1])).hulls
    #expect(hulls.count == 6)
    #expect(hulls.allSatisfy { $0.count == 8 })
    // 板は表面から裏へ厚みが付くので、箱の外へは出ない
    #expect(hulls.flatMap { $0 }.allSatisfy { simd_clamp($0, .zero - 1e-6, [0.300001, 0.200001, 0.100001]) == $0 })
    #expect(hulls.allSatisfy { abs(bounds($0).min() - 0.003) < 1e-6 })
}

@Test func narrowFacesAreLeftOut() {
    // 厚さ 5 mm の板: 側面の 4 枚は細いので、表と裏だけが残る
    #expect(Plates(triangles: box([0, 0, 0], [0.3, 0.005, 0.2])).hulls.count == 2)
}

/// 上の開いた箱を水平に動かすと、摩擦で中の物が付いてくる（メッシュのままの当たり判定では、動かない）。
@MainActor
@Test func aMovingTrayCarriesItsLoad() throws {
    let renderer = try RealityRenderer(), root = Entity(), tray = Entity(), load = Entity()
    renderer.entities.append(root)
    root.components.set(PhysicsSimulationComponent())
    let hulls = Plates(triangles: box([-0.5, -0.1, -0.5], [0.5, 0, 0.5], skip: 2)).hulls
    let plates = hulls.map { ShapeResource.generateConvex(from: $0) }, cube = ShapeResource.generateBox(size: [0.1, 0.1, 0.1])
    tray.components.set(CollisionComponent(shapes: plates))
    tray.components.set(PhysicsBodyComponent(massProperties: .default, mode: .kinematic))
    load.position.y = 0.05
    load.components.set(CollisionComponent(shapes: [cube]))
    load.components.set(PhysicsBodyComponent(shapes: [cube], mass: 1, mode: .dynamic))
    root.addChild(tray)
    root.addChild(load)
    for _ in 0..<120 { try renderer.update(1.0 / 60) }  // 休んで、計算から外れてからでも起きる
    for i in 1...60 {
        tray.position.x = 0.3 * Float(i) / 60
        try renderer.update(1.0 / 60)
    }
    #expect(abs(load.position.x - 0.3) < 0.02, "\(load.position)")
}
