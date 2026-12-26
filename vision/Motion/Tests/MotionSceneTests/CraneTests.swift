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

    private func insertCoin(_ play: Play) throws {
        play.scene.push(try play.id("コイン投入"))
        try play.run(0.1)
    }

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
        try insertCoin(play)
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
        try insertCoin(play)
        let target = "MendakoBlue_1"
        let start = play.at(target)
        try await shoot(play, "ready")
        // 値 0 の爪の真ん中は (-300, 240) mm（build_crane.py の HOME）
        try aim(play, right: Double(start.x + 0.3) * 1000, back: Double(0.24 - start.z) * 1000)
        #expect(try play.run(until: { play.scene.machine.stepNumber == 9 }))  // 爪が上がりきった
        #expect(play.at(target).y > start.y + 0.35, "持ち上がっていない: \(play.at(target))")
        try await shoot(play, "lifted")
        #expect(try play.run(until: { play.scene.machine.stepNumber == 1 }, limit: 40))
        let end = play.at(target)
        #expect(end.x < -0.15 && end.z > 0.09 && end.y < 0.7, "取り出し口に無い: \(end)")
        try await shoot(play, "won")
        #expect(try play.scene.machine.awaited == play.id("コイン投入"))
    }

    /// 部屋の表示を閉じて出し直しても、爪は付いたままで、続きを遊べる。
    @Test func theClawsStayOnAfterTheRoomIsLeft() async throws {
        let play = try await Play(Self.file)
        try play.run(1)
        try play.leaveAndReturn(after: 1)
        try play.run(1)
        try insertCoin(play)
        let target = "MendakoBlue_1", start = play.at(target)
        try aim(play, right: Double(start.x + 0.3) * 1000, back: Double(0.24 - start.z) * 1000)
        #expect(try play.run(until: { play.scene.machine.stepNumber == 9 }))
        #expect(play.at(target).y > start.y + 0.35, "持ち上がっていない: \(play.at(target))")
    }

    /// 遊びの途中で出し直しても、爪は外れず、クレーンに付いて動く。
    @Test func theClawsFollowAfterTheRoomIsLeft() async throws {
        let play = try await Play(Self.file), claws = ["Left1", "Right1"]
        try play.run(0.5)
        func places() throws -> [SIMD3<Float>] { try claws.map { try play.part($0).visualBounds(relativeTo: play.scene.root).center } }
        let before = try places()
        try insertCoin(play)
        play.scene.press(try play.id("① 右へ"))
        try play.run(1)
        try play.leaveAndReturn(after: 0.5)
        for _ in 0..<30 {
            try play.run(1.0 / 60)
            let gap = try play.part("Left1").visualBounds(relativeTo: play.scene.root).center.x - before[0].x
            #expect(try abs(gap - Float(play.value("左右") / 1000)) < 0.005, "動いている間、爪が付け根から遅れる")
        }
        play.scene.release(try play.id("① 右へ"))
        try play.run(0.1)
        let moved = Float(try play.value("左右") / 1000)
        #expect(moved > 0.1)
        for (now, first) in zip(try places(), before) { #expect(simd_distance(now, first + [moved, 0, 0]) < 0.005, "\(now)、初め \(first)") }
    }

    /// 配置中は、どこをつまんでも（ガラスでも）全体が動く。爪も景品も崩れない。切ると、また中の部品に触れる。
    @Test func theWholeMovesWhereverItIsPinched() async throws {
        let play = try await Play(Self.file), s = play.scene
        try play.run(0.5)
        let prizes = play.loose.map(play.at), claw = try play.part("Left1").visualBounds(relativeTo: s.root).center
        func hit(_ x: Float, _ y: Float) throws -> Entity {
            let from = s.root.convert(position: [x, y, 3], to: nil), to = s.root.convert(position: [x, y, 0], to: nil)
            return try #require(s.root.scene?.raycast(from: from, to: to, query: .nearest).first?.entity)
        }
        s.isPlacing = true
        try play.run(0.1)
        for (x, y) in [(-0.4, 0.3), (0, 0.8), (0.1, 1.2), (0.4, 1.7)] as [(Float, Float)] {
            let target = try hit(x, y), before = s.root.position
            #expect(target.components.has(InputTargetComponent.self))
            for i in 0...30 {  // 0.5 秒で 0.3 m
                s.touch(target, at: before + [x, y, 0.7] + [0, 0.1, -0.3] * (Float(i) / 30), by: Hand("pinch", side: .right))
                try play.run(1.0 / 60)
            }
            s.letGo()
            #expect(simd_distance(s.root.position, before + [0, 0, -0.3]) < 1e-4)
        }
        s.isPlacing = false
        try play.run(0.5)
        #expect(try s.partName(of: hit(0.1, 1.2)) == "Glass_1")
        #expect(try simd_distance(play.part("Left1").visualBounds(relativeTo: s.root).center, claw) < 0.005)
        for (now, first) in zip(play.loose.map(play.at), prizes) { #expect(simd_distance(now, first) < 0.02) }
    }

    /// 何かにはじかれて付け根から外れた爪は、自分で戻る。
    @Test func aBrokenClawComesBack() async throws {
        let play = try await Play(Self.file)
        try play.run(0.5)
        let claw = try play.part("Left1"), before = claw.visualBounds(relativeTo: play.scene.root).center
        try #require(claw.parent).position += [0.3, 0.2, 0]
        try play.run(1)
        let now = claw.visualBounds(relativeTo: play.scene.root).center
        #expect(simd_distance(now, before) < 0.005, "\(now)、初め \(before)")
    }

    /// クレジットは、2 桁の 7 セグメントで映る。
    @Test func creditsShowOnTheDisplay() async throws {
        let play = try await Play(Self.file), window = try play.part("Credit")
        func lit() -> Int {
            window.models.filter { entity in
                guard let paint = entity.components[ModelComponent.self]?.materials.first as? UnlitMaterial else { return false }
                return paint.color.tint.redComponent > 0.5
            }.count
        }
        try play.run(0.1)
        for _ in 0..<13 { play.scene.push(try play.id("コイン投入")) }
        try play.run(0.1)
        #expect(play.scene.machine.credits == 12)  // 1 枚は、もう使った
        #expect(lit() == 2 + 5)  // 「1」は 2 本、「2」は 5 本
        try await play.studio.save("credits", from: [-0.12, 1.35, 1.15], at: [-0.05, 0.8, 0.52])
    }
}
