import Foundation
import RealityKit
import Testing
import simd

@testable import Motion
@testable import MotionScene

/// 作例を開き、画面なしの RealityKit で、物理も含めて時間を進める。
@MainActor
final class Play {
    let scene: MachineScene
    let studio: Studio
    /// 自由な部品の名前
    let loose: [String]
    private let ids: [String: String]
    private(set) var seconds = 0.0

    init(_ file: URL) async throws {
        scene = try await MachineScene(file: file)
        let renderer = try RealityRenderer()
        renderer.entities.append(scene.root)
        studio = try Studio(renderer)
        scene.entered()
        loose = (scene.machine.file.bodies ?? []).flatMap(\.parts)
        ids = Dictionary(uniqueKeysWithValues: scene.machine.file.joints.map { ($0.name, $0.id) })
    }

    /// 画面の名前から、動く所の id。
    func id(_ name: String) throws -> String { try #require(ids[name], "\(name) がありません") }
    func value(_ name: String) throws -> Double { scene.machine.value(try id(name)) }
    func part(_ name: String) throws -> Entity { try #require(scene.root.findEntity(named: "\(name)_1")) }
    /// 自由な部品の、今の位置（m）。
    func at(_ loose: String) -> SIMD3<Float> { scene.body(of: loose)?.position ?? .zero }

    func run(_ time: Double) throws {
        for _ in 0..<Int((time * 60).rounded()) {
            scene.advance(1.0 / 60)
            try studio.renderer.update(1.0 / 60)
            seconds += 1.0 / 60
        }
    }

    /// 部屋の表示を閉じて、`seconds` 後に出し直す（着けている人が替わったとき）。
    func leaveAndReturn(after seconds: Double) throws {
        scene.root.removeFromParent()
        studio.renderer.entities.removeAll { $0 === scene.root }
        try run(seconds)
        studio.renderer.entities.append(scene.root)
        scene.entered()
    }

    /// 条件が成り立つまで進める。
    func run(until done: () throws -> Bool, limit: Double = 20) throws -> Bool {
        let end = seconds + limit
        while seconds < end {
            if try done() { return true }
            try run(1.0 / 60)
        }
        return false
    }
}
