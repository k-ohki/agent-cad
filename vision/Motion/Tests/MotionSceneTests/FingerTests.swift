import Foundation
import RealityKit
import Testing
import simd

@testable import Motion
@testable import MotionScene

/// 関節から分かった手の形だけで、ボタンを押し、ものをつかむ。
@MainActor
@Suite(.serialized)
struct FingerTests {
    private static let up = simd_quatf(angle: 0, axis: [0, 1, 0])

    /// モデルの座標（m）で表した、親指と人差し指の先。中指は、人差し指のとなり。
    private func pose(_ play: Play, thumb: SIMD3<Float>, index: SIMD3<Float>, middle: SIMD3<Float>) -> HandPose {
        let root = play.scene.root
        return HandPose(
            thumb: root.convert(position: thumb, to: nil), index: root.convert(position: index, to: nil),
            middle: root.convert(position: middle, to: nil), turn: root.orientation(relativeTo: nil) * Self.up)
    }

    /// 人差し指だけを伸ばし、先を `tip` に置く。ほかの指は手前の上に引いている。
    private func point(_ play: Play, _ tip: SIMD3<Float>) {
        play.scene.follow(.right, pose(play, thumb: tip + [-0.05, 0.08, 0.09], index: tip, middle: tip + [0.02, 0.08, 0.09]))
    }

    /// 人差し指の先を `from` から `to` へ動かす。
    private func slide(_ play: Play, _ from: SIMD3<Float>, _ to: SIMD3<Float>, _ seconds: Double) throws {
        let count = Int((seconds * 60).rounded())
        for i in 1...count {
            point(play, mix(from, to, t: Float(i) / Float(count)))
            try play.run(1.0 / 60)
        }
    }

    /// ボタン（build_crane.py の BUTTONS）の表面の真ん中。
    private static let coin = SIMD3<Float>(-0.25, 0.808, 0.54), right = SIMD3<Float>(0.09, 0.808, 0.54)

    /// 指を下ろしてコインを入れ、次のボタンは、台を突き抜けるほど深く押しても、指を上げるまで押したまま。
    @Test func aFingerHoldsTheButtonUntilItLifts() async throws {
        let play = try await Play(CraneTests.file), above = SIMD3<Float>(0, 0.06, 0), deep = SIMD3<Float>(0.01, -0.06, 0)
        play.scene.root.position = [1, 0.1, -2]
        play.scene.turn(degrees: 30)
        try play.run(0.1)
        try slide(play, Self.coin + above, Self.coin - above * 0.2, 0.2)
        #expect(try play.scene.machine.credits + #require(play.scene.machine.stepNumber) == 2)  // 1 枚だけ入った（もう使ったかもしれない）
        try slide(play, Self.coin - above * 0.2, Self.coin + above, 0.2)
        #expect(play.scene.machine.stepNumber == 2 && play.scene.machine.credits == 0)
        try slide(play, Self.right + above, Self.right + deep, 0.2)
        let start = try play.value("左右")
        for _ in 0..<60 {
            point(play, Self.right + deep)
            try play.run(1.0 / 60)
        }
        #expect(try abs(play.value("左右") - start - 150) < 5)  // 150 mm/s で 1 秒
        #expect(play.scene.machine.stepNumber == 2)
        try slide(play, Self.right + deep, Self.right + above, 0.1)
        #expect(play.scene.machine.stepNumber == 3)
    }

    /// 横や下から入ってきた指では押さない。見えなくなった手は、押すのをやめる。
    @Test func onlyAFingerFromTheFrontPresses() async throws {
        let play = try await Play(CraneTests.file), below = SIMD3<Float>(0, -0.02, 0), aside = SIMD3<Float>(0, -0.005, 0.1)
        try play.run(0.1)
        try slide(play, Self.coin + aside, Self.coin + below / 4, 0.3)
        try slide(play, Self.coin + below * 10, Self.coin + below, 0.3)
        #expect(play.scene.machine.stepNumber == 1 && play.scene.machine.credits == 0)
        play.scene.push(try play.id("コイン投入"))
        try play.run(0.1)
        try slide(play, Self.right - 3 * below, Self.right + below, 0.2)
        #expect(try play.scene.machine.isHeld(play.id("① 右へ")) && play.scene.machine.stepNumber == 2)
        play.scene.follow(.right, nil)
        try play.run(0.1)
        #expect(play.scene.machine.stepNumber == 3)
    }

    /// 親指を `at - half`、ほかの指を `at + half` に置く。
    private func pinch(_ play: Play, _ at: SIMD3<Float>, _ half: SIMD3<Float>) {
        let finger = at + half, above = SIMD3<Float>(0, 0.02, 0)
        play.scene.follow(.right, pose(play, thumb: at - half, index: finger, middle: finger + above))
    }

    /// `from` の幅から `to` の幅まで、`grip` を左右から挟む指を動かす。
    private func close(_ play: Play, _ grip: SIMD3<Float>, _ from: Float, _ to: Float) throws {
        for i in 0...15 {
            let gap: Float = from + (to - from) * Float(i) / 15
            pinch(play, grip, [gap / 2, 0, 0])
            try play.run(1.0 / 60)
        }
    }

    /// 指で挟むと持ち、手といっしょに動き、開くと落ちる。開いた手が触れただけでは、持たない。
    @Test func aHandTakesTheMilkAndLetsItGo() async throws {
        let play = try await Play(FridgeTests.file), start = SIMD3<Float>(0, 1.2, 1.5), aside = SIMD3<Float>(0.3, 0, 0)
        play.scene.root.position = [1, 0.1, -2]
        play.scene.turn(degrees: 30)
        let milk = try #require(play.scene.body(of: "Milk_1"))
        try play.run(0.1)
        milk.position = start
        try close(play, start, 0.12, 0.12)
        #expect(milk.position.y < start.y - 0.1, "閉じていないのに持った")
        milk.position = start
        milk.components.set(PhysicsMotionComponent())
        try close(play, start, 0.13, 0.08)
        let held = milk.position
        for i in 0...60 {
            let way: Float = min(1, Float(i) / 30), at = start + aside * way, half = SIMD3<Float>(0.04, 0, 0)
            pinch(play, at, half)
            try play.run(1.0 / 60)
        }
        #expect(simd_distance(milk.position, held + aside) < 0.02, "\(milk.position)")
        try close(play, start + aside, 0.08, 0.16)
        try play.run(0.2)
        #expect(milk.position.y < held.y - 0.1)
    }

    /// 扉の取っ手を握って引くと開き、手を開くと止まる。
    @Test func aHandPullsTheDoor() async throws {
        let play = try await Play(FridgeTests.file), grip = FridgeTests.pivot + FridgeTests.arm
        try play.run(0.1)
        try close(play, grip, 0.09, 0.03)
        for i in 0...60 {
            let a = Float(i) / 60 * .pi / 4, turn = simd_quatf(angle: -a, axis: [0, 1, 0])
            let at = FridgeTests.pivot + turn.act(FridgeTests.arm), half = turn.act([0.015, 0, 0])
            pinch(play, at, half)
            try play.run(1.0 / 60)
        }
        let opened = try play.value("左の扉")
        #expect(abs(opened - 45) < 3, "\(opened)")
        try close(play, [0, 1.17, 0.9], 0.03, 0.09)
        let left = try play.value("左の扉")
        try close(play, [0.3, 1.17, 1.2], 0.09, 0.09)
        #expect(try play.value("左の扉") == left)
    }

    /// 頭の向きによらず、床の上に、手前の面の真ん中が真正面の 35 cm 先になるように、こちらを向けて置く。原点が端にあるものでも同じ。
    @Test func thingsStandRightInFrontOfThePerson() {
        let looks: [(yaw: Float, pitch: Float)] = [(0, 0), (1.2, 0.5), (-2.5, -0.6), (3, -.pi / 2), (0.4, .pi / 2)]
        let fronts: [SIMD3<Float>] = [[0, 1, 0.3], [0, 1, 0.64], [2, 1, 4], [-0.5, 1, 0], [0, 1, -1]]
        for (look, front) in zip(looks, fronts) {
            let turn = simd_quatf(angle: look.yaw, axis: [0, 1, 0]), eye = SIMD3<Float>(2, 1.6, -3)
            let head = Transform(rotation: turn * simd_quatf(angle: look.pitch, axis: [1, 0, 0]), translation: eye).matrix
            let place = Placement.inFront(of: head, floor: 0.12, front: front)
            let middle = place.translation + place.rotation.act([front.x, 0, front.z])
            #expect(simd_distance(middle, [2, 0.12, -3] + turn.act([0, 0, -0.35])) < 1e-4, "\(middle)")
            #expect(simd_distance(place.rotation.act([0, 0, 1]), turn.act([0, 0, 1])) < 1e-4)
            // パネルは左の 75°、目の高さの少し下で、こちらを向く
            let panel = Placement.panel(of: head), seen = turn.inverse.act(panel.translation - eye), way = SIMD3<Float>(-sin(.pi * 5 / 12), 0, -cos(.pi * 5 / 12))
            #expect(simd_distance(seen, way * 0.7 - [0, 0.25, 0]) < 1e-4, "\(seen)")
            #expect(simd_distance(panel.rotation.act([0, 0, 1]), turn.act(-way)) < 1e-4)
        }
    }

    /// 手前の面は、寸法どおり（操作台の先。build_crane.py の deck）。
    @Test func theFrontIsMeasured() async throws {
        let front = try await MachineScene(file: CraneTests.file).front
        #expect(abs(front.z - 0.64) < 0.03 && abs(front.x) < 0.01, "\(front)")
    }
}
