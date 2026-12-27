import Foundation
import RealityKit
import Testing
import simd

@testable import MotionScene

/// 縮めて置いたとき。作例の冷蔵庫から、物理を使う自由な部品を外したもので見る。
@MainActor
@Suite struct ScaleTests {
    private static func plainFridge() async throws -> MachineScene {
        var data = try Data(contentsOf: FridgeTests.file)
        let key = try #require(data.range(of: Data("\"bodies\"".utf8)))
        data.replaceSubrange(key, with: Data("\"nobody\"".utf8))  // 知らない項目は読み飛ばされる
        let url = URL.temporaryDirectory.appending(path: "\(UUID().uuidString).cadscene")
        try data.write(to: url)
        defer { try? FileManager.default.removeItem(at: url) }
        return try await MachineScene(file: url)
    }

    @Test func theFootStaysWhileTurningAndResizing() async throws {
        let s = try await Self.plainFridge()
        #expect(s.isScalable && s.scale == 1)  // 2.5 m より小さいので、実寸で始まる
        let full = s.root.visualBounds(relativeTo: nil).extents.y
        s.foot = [0.8, 0.1, -1.4]
        s.turn(degrees: 90)
        s.resize(to: 0.5)
        let now: BoundingBox = s.root.visualBounds(relativeTo: nil)
        #expect(simd_distance(s.foot, [0.8, 0.1, -1.4]) < 1e-5)
        #expect(simd_distance(SIMD3<Float>(now.center.x, now.min.y, now.center.z), [0.8, 0.1, -1.4]) < 1e-3)
        #expect(abs(now.extents.y - full / 2) < 1e-4)
    }

    /// 片手では床に沿って動くだけ。両手なら、高さと向きも手に付いてくる。
    @Test func twoHandsLiftAndTurn() async throws {
        let s = try await Self.plainFridge()
        s.foot = [0, 0, -2]
        s.isPlacing = true
        let left = Hand("l", side: .left), right = Hand("r", side: .right), spot: SIMD3<Float> = [0, 1, -1.7]
        // 離れた所から見てつまむ。つまんだ所は両手とも同じで、手は体の前にある
        func both(up: Float, degrees: Float) {
            let arm = simd_quatf(angle: degrees * .pi / 180, axis: [0, 1, 0]).act([0.2, 0, 0]), chest: SIMD3<Float> = [0, 1 + up, -0.4]
            s.touch(s.root, at: spot + [0, up, 0], palm: chest - arm, by: left)
            s.touch(s.root, at: spot + [0, up, 0], palm: chest + arm, by: right)
        }
        s.touch(s.root, at: spot, palm: [-0.2, 1, -0.4], by: left)
        s.touch(s.root, at: spot + [0.1, 0.3, 0], palm: [-0.1, 1.3, -0.4], by: left)
        #expect(simd_distance(s.foot, [0.1, 0, -2]) < 1e-5)
        s.letGo()

        both(up: 0, degrees: 0)
        for i in 1...50 { both(up: Float(i) * 0.01, degrees: Float(i) * 4) }  // 半回転を越えても、続けて回る
        #expect(simd_distance(s.foot, [0.1, 0.5, -2]) < 1e-4)
        let want = simd_quatf(angle: 200 * .pi / 180, axis: [0, 1, 0])
        #expect(simd_distance(s.root.orientation.act([1, 0, 0]), want.act([1, 0, 0])) < 1e-3)

        // 片手を離しても飛ばず、残った手は床に沿って動かすだけになる
        s.letGo(by: right)
        s.touch(s.root, at: spot + [0, 0.9, 0.2], palm: [0, 1.9, -0.2], by: left)
        #expect(simd_distance(s.foot, [0.1, 0.5, -1.8]) < 1e-4)
    }

    /// 1/2 に縮めても、扉は手に付いてくる。
    @Test func aSmallDoorFollowsTheHand() async throws {
        let s = try await Self.plainFridge()
        s.resize(to: 0.5)
        s.foot = [1, 0, -2]
        let joint = try #require(s.machine.file.joints.first { $0.name == "左の扉" })
        let door = try #require(s.root.findEntity(named: joint.parts[0])), pivot = SIMD3<Float>(joint.origin!) / 1000
        // 軸から 300 mm の所を、軸のまわりに 60° 回す
        let start = pivot + [joint.max > 0 && pivot.x < 0 ? 0.3 : -0.3, 1, 0]
        func hand(_ degrees: Float) -> SIMD3<Float> {
            let turn = simd_quatf(angle: degrees * .pi / 180, axis: SIMD3<Float>(joint.direction))
            return s.root.convert(position: pivot + turn.act(start - pivot), to: nil)
        }
        for a in stride(from: Float(0), through: 60, by: 5) { s.touch(door, at: hand(a)) }
        #expect(abs(s.machine.value(joint.id) - 60) < 0.01)
    }

    @Test func thingsWithPhysicsKeepTheirSize() async throws {
        let s = try await MachineScene(file: FridgeTests.file)
        s.resize(to: 0.5)
        #expect(!s.isScalable && s.scale == 1 && s.root.scale == .one)
    }
}
