import Foundation
import RealityKit
import Testing
import simd

@testable import Motion
@testable import MotionScene

/// 作例のクレーンゲームを Mac の RealityKit で遊ぶ。物理の計算も本物なので、景品をつかめるか・落ちるかまで確かめられる。
@MainActor
@Suite(.serialized)
struct CraneTests {
    static let file = URL(filePath: #filePath)
        .deletingLastPathComponent().appending(path: "../../../samples/Crane/Crane.cadscene").standardized
    static let floor: Float = 0.82

    /// 爪の真ん中が、値 0 の位置から x・z（mm）だけ動くまで、ボタンを押す。
    private func aim(_ play: Play, right x: Double, back z: Double) throws {
        for (button, axis, goal) in [("① 右へ", "左右", x), ("② 奥へ", "前後", z)] {
            play.scene.press(try play.id(button))
            #expect(try play.run(until: { try play.value(axis) >= goal }))
            play.scene.release(try play.id(button))
            try play.run(0.1)
        }
    }

    private func shoot(_ play: Play, _ name: String) async throws {
        try await play.studio.save(name, from: [-0.9, 1.75, 2.1], at: [-0.05, 1.05, 0])
    }

    /// 並べた景品は、崩れたり飛び出したりせず、置いた所の近くで落ち着く。
    @Test func prizesSettle() async throws {
        let play = try await Play(Self.file)
        let before = play.loose.map(play.at)
        try play.run(4)
        for (name, start) in zip(play.loose, before) {
            let now = play.at(name)
            #expect(simd_distance(now, start) < 0.09, "\(name): \(start) → \(now)")
            #expect(now.y > Self.floor, "\(name) が床を抜けた")
        }
    }

    /// ボタンを押している間だけ動き、離すと次の手順へ進む。
    @Test func buttonsDriveTheCraneInTurn() async throws {
        let play = try await Play(Self.file)
        let (one, two) = (try play.id("① 右へ"), try play.id("② 奥へ"))
        #expect(play.scene.machine.awaited == one)
        play.scene.press(two)  // 番でないボタンは効かない
        try play.run(0.5)
        play.scene.release(two)
        #expect(try play.value("前後") == 0 && play.value("左右") == 0)
        play.scene.press(one)
        try play.run(1)
        play.scene.release(one)
        try play.run(0.5)
        // 150 mm/s で 1 秒。動き出しの 0.25 秒は、平均で半分の速さ
        #expect(try abs(play.value("左右") - 150 * (1 - 0.25 / 2)) < 5)
        #expect(play.scene.machine.awaited == two)
    }

    /// 1 回遊ぶ: 狙った景品を爪がつかんで運び、取り出し口に落とす。終わると、また 1 つめのボタンを待つ。
    @Test func aPrizeIsGrabbedAndDelivered() async throws {
        let play = try await Play(Self.file)
        try play.run(1)
        let target = "MendakoBlue_1"
        let start = play.at(target)
        try await shoot(play, "ready")
        // 値 0 の爪の真ん中は (-300, 240) mm（build_crane.py の HOME）
        try aim(play, right: Double(start.x + 0.3) * 1000, back: Double(0.24 - start.z) * 1000)
        #expect(try play.run(until: { play.scene.machine.stepNumber == 8 }))  // 爪が上がりきった
        #expect(play.at(target).y > start.y + 0.35, "持ち上がっていない: \(play.at(target))")
        try await shoot(play, "lifted")
        #expect(try play.run(until: { play.scene.machine.stepNumber == 1 }, limit: 40))
        let end = play.at(target)
        #expect(end.x < -0.15 && end.z > 0.09 && end.y < 0.7, "取り出し口に無い: \(end)")
        try await shoot(play, "won")
        #expect(try play.scene.machine.awaited == play.id("① 右へ"))
    }
}
