import Foundation
import RealityKit
import Testing
import simd

@testable import Motion
@testable import MotionScene

/// 作例の冷蔵庫を Mac の RealityKit で開き、手の動きを与えて、物体の位置を寸法からの値と比べる。
/// 環境変数 PICTURES にフォルダを渡すと、そのときの画像も置く。
@MainActor
@Suite(.serialized)
struct FridgeTests {
    static let file = URL(filePath: #filePath)
        .deletingLastPathComponent().appending(path: "../../../samples/Fridge/Fridge.cadscene").standardized

    /// 左の扉の蝶番のピン（build_fridge.py の PIN）と、ピンから取っ手の真ん中までの腕（m）。
    static let pivot = SIMD3<Float>(-0.331, 0, 0.282)
    static let arm = SIMD3<Float>(-0.04 + 0.331, 1.17, 0.376 - 0.282)
    static let eye = SIMD3<Float>(-0.9, 1.7, 2.6), centre = SIMD3<Float>(0, 0.95, 0.1)

    /// 閉じた扉のうえの点 `arm`（ピンから見た位置）が、開いたときに来る所。
    private func opened(_ arm: SIMD3<Float>, _ degrees: Float) -> SIMD3<Float> {
        Self.pivot + simd_quatf(angle: -degrees * .pi / 180, axis: [0, 1, 0]).act(arm)
    }

    /// 取っ手をつまんで、1 秒あたり `speed` 度で開く。
    private func openLeftDoor(_ play: Play, to degrees: Float, speed: Float = 90) throws {
        let s = play.scene, grip = try play.part("DoorL")
        for a in stride(from: 0, through: degrees, by: speed / 60) {
            s.touch(grip, at: s.root.convert(position: opened(Self.arm, a), to: nil))
            try play.run(1.0 / 60)
        }
        s.touch(grip, at: s.root.convert(position: opened(Self.arm, degrees), to: nil))
        s.letGo()
    }

    @Test func handOpensTheDoorWhereverTheFridgeStands() async throws {
        let play = try await Play(Self.file), s = play.scene
        s.root.position = [1, 0, -2]
        s.turn(degrees: 30)
        try openLeftDoor(play, to: 90)
        #expect(try abs(play.value("左の扉") - 90) < 1e-3)
        // パネルのガラス（x −237〜−113、y 1325〜1600、z 330〜332.3 mm）が、ピンのまわりに 90° 回った所
        let panel = try play.part("Panel").visualBounds(relativeTo: s.root)
        let (a, b) = (opened([0.094, 1.325, 0.048], 90), opened([0.218, 1.6, 0.0503], 90))
        #expect(simd_distance(panel.min, simd_min(a, b)) < 1e-3)
        #expect(simd_distance(panel.max, simd_max(a, b)) < 1e-3)
        #expect(try s.machine.isOpen(play.id("左の扉")))
    }

    @Test func foodStaysInTheDoorPocketsAndTheDrawer() async throws {
        let play = try await Play(Self.file), s = play.scene
        try play.run(1)
        for name in play.loose { #expect(play.at(name).y > 0.05, "\(name) が落ちた: \(play.at(name))") }
        try await play.studio.save("closed", from: Self.eye, at: Self.centre)
        try openLeftDoor(play, to: 100)
        s.push(try play.id("両開き"))  // 左は閉じ、右は開く
        try play.run(2.5)
        s.push(try play.id("両開き"))
        try play.run(2.5)
        try openLeftDoor(play, to: 100)
        let grip = try play.part("DrawerVegetable")
        for i in 0...60 {
            s.touch(grip, at: [0, 0.7, 0.37 + 0.4 * Float(i) / 60])
            try play.run(1.0 / 60)
        }
        s.letGo()
        try play.run(1)
        #expect(try abs(play.value("野菜室") - 400) < 1e-3)
        try await play.studio.save("open", from: Self.eye, at: Self.centre)
        for name in play.loose { #expect(play.at(name).y > 0.05, "\(name) が落ちた: \(play.at(name))") }
        #expect(play.at("Lettuce_1").z > 0.06 + 0.3)  // 引き出しといっしょに出てくる
    }

    /// 牛乳を扉から取り、部屋の床に置く。
    @Test func milkComesOutByHand() async throws {
        let play = try await Play(Self.file), s = play.scene
        try openLeftDoor(play, to: 100)
        let milk = try #require(s.body(of: "Milk_1")), start = milk.position
        // ポケットの縁（底から 120 mm）を越えるまで上げ、庫内の側へ抜いてから、手前の床へ
        let path = [start, start + [0, 0.13, 0], start + [0.3, 0.13, 0], [0, 1.0, 1.0], [0, 0.12, 1.0]]
        for (a, b) in zip(path, path.dropFirst()) {
            for i in 0...45 {
                s.touch(milk, at: mix(a, b, t: Float(i) / 45))
                try play.run(1.0 / 60)
            }
        }
        s.letGo()
        try play.run(1.5)
        #expect(simd_distance(milk.position, [0, 0.096, 1.0]) < 0.12, "\(milk.position)")
        try await play.studio.save("milk", from: Self.eye, at: Self.centre)
    }

    @Test func keysLightTheirLamps() async throws {
        let play = try await Play(Self.file), s = play.scene
        let key = try play.part("KeyCool"), lamp = try play.part("LampCool")
        func isLit() -> Bool {
            lamp.models.compactMap { $0.components[ModelComponent.self] }.allSatisfy { $0.materials.allSatisfy { $0 is UnlitMaterial } }
        }
        #expect(!isLit())
        let before = key.visualBounds(relativeTo: nil).center
        s.touch(key, at: before)
        try play.run(1)
        #expect(simd_distance(key.visualBounds(relativeTo: nil).center, before - [0, 0, 0.0025]) < 1e-5)
        s.letGo()
        try play.run(1)
        #expect(simd_distance(key.visualBounds(relativeTo: nil).center, before) < 1e-5)
        #expect(isLit())
        try await play.studio.save("lamp", from: [-0.3, 1.55, 0.95], at: [-0.17, 1.45, 0.3])
        s.push(try play.id("急冷"))
        try play.run(1)
        #expect(!isLit())
    }

    @Test func placingMovesTheWholeOnTheFloor() async throws {
        let play = try await Play(Self.file), s = play.scene
        s.isPlacing = true
        let door = try play.part("DoorL")
        s.touch(door, at: [0, 1, 0])
        s.touch(door, at: [0.4, 1.7, -0.2])
        s.letGo()
        #expect(simd_distance(s.root.position, [0.4, 0, -0.2]) < 1e-6)
        #expect(try play.value("左の扉") == 0)
    }

    /// 手前から棚の縁（y = 1336〜1350 mm）へ向かう光線が、閉じていれば扉に、開いていれば棚の縁に当たる（箱が手をさえぎらない）。
    @Test func handReachesInsideTheOpenDoor() async throws {
        let play = try await Play(Self.file), s = play.scene
        func hit() throws -> String? {
            try play.run(0.1)  // 当たり判定は、1 コマ進めたあとの位置で決まる
            let found = s.root.scene?.raycast(from: [-0.1, 1.343, 1], to: [-0.1, 1.343, 0], query: .nearest).first
            return found.flatMap { s.partName(of: $0.entity) }
        }
        #expect(try hit() == "DoorL_1" || hit() == "Panel_1")
        try openLeftDoor(play, to: 105)
        #expect(try hit() == "Rails_1")
    }
}
