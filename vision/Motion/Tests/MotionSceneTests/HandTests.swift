import Foundation
import RealityKit
import Testing
import simd

@testable import Motion
@testable import MotionScene

/// 自由な部品を、手で回す・投げる・両手で持つ。冷蔵庫の食べ物を、手前の何も無い所に出して使う。
/// 冷蔵庫は向きを変えて置き、部屋の座標とモデルの座標の取り違えも見つける。
@MainActor
@Suite(.serialized)
struct HandTests {
    static let gravity: Float = 9.81

    private func open() async throws -> Play {
        let play = try await Play(FridgeTests.file)
        play.scene.root.position = [1, 0, -2]
        play.scene.turn(degrees: 30)
        return play
    }

    /// 食べ物を `place`（モデルの座標、m）に出す。
    private func bring(_ play: Play, _ name: String, to place: SIMD3<Float>) throws -> Entity {
        let body = try #require(play.scene.body(of: name))
        body.position = place
        return body
    }

    /// モデルの座標で表した手の位置と向きで、つまむ。
    private func hold(_ play: Play, _ body: Entity, _ point: SIMD3<Float>, _ turn: simd_quatf? = nil, by hand: Hand = Hand(0)) {
        let root = play.scene.root
        play.scene.touch(
            body, at: root.convert(position: point, to: nil), turn: turn.map { root.orientation(relativeTo: nil) * $0 }, by: hand)
    }

    private func angle(_ a: simd_quatf, _ b: simd_quatf) -> Float { 2 * acos(min(1, abs(simd_dot(a.vector, b.vector)))) }

    /// 動かしながら離すと、その速さのまま、放物線を描いて飛ぶ。
    @Test func aThrownThingFliesOn() async throws {
        let play = try await open(), start = SIMD3<Float>(-1, 1.2, 1.5), speed = SIMD3<Float>(2, 1, 0.5)
        let milk = try bring(play, "Milk_1", to: start)
        for i in 0...30 {
            hold(play, milk, start + speed * Float(i) / 60)
            try play.run(1.0 / 60)
        }
        play.scene.letGo()
        let from = milk.position, time: Float = 0.4
        try play.run(Double(time))
        let ideal = from + speed * time - [0, Self.gravity * time * time / 2, 0]
        #expect(simd_distance(milk.position, ideal) < 0.05, "\(milk.position)、理論値 \(ideal)")
    }

    /// 手を止めてから離すと、その場で落ちる。
    @Test func aThingLetGoAtRestFallsStraight() async throws {
        let play = try await open(), start = SIMD3<Float>(0, 1.2, 1.5)
        let milk = try bring(play, "Milk_1", to: start)
        for i in 0...60 {
            hold(play, milk, start + [0.5 * min(1, Float(i) / 30), 0, 0])
            try play.run(1.0 / 60)
        }
        play.scene.letGo()
        try play.run(0.3)
        #expect(simd_distance(milk.position, start + [0.5, -Self.gravity * 0.09 / 2, 0]) < 0.03, "\(milk.position)")
    }

    /// 手首を回すと、つまんだ点を中心に、物も回る。回しながら離すと、回り続ける。
    @Test func theWristTurnsTheThing() async throws {
        let play = try await open(), start = SIMD3<Float>(0, 1.2, 1.5), axis = SIMD3<Float>(0, 0, 1)
        let milk = try bring(play, "Milk_1", to: start), grip = start + [0, 0.08, 0]
        let before = milk.orientation
        func turned(_ degrees: Float) -> simd_quatf { simd_quatf(angle: degrees * .pi / 180, axis: axis) }
        for i in 0...90 {
            hold(play, milk, grip, turned(min(90, Float(i) * 1.5)))
            try play.run(1.0 / 60)
        }
        #expect(angle(milk.orientation, turned(90) * before) < 0.02)
        #expect(simd_distance(milk.position, grip + turned(90).act([0, -0.08, 0])) < 0.005, "\(milk.position)")
        // 1 秒に 180° で回しながら離す
        for i in 1...30 {
            hold(play, milk, grip, turned(90 + Float(i) * 3))
            try play.run(1.0 / 60)
        }
        play.scene.letGo()
        let last = milk.orientation, spin = try #require(milk.components[PhysicsMotionComponent.self]).angularVelocity
        #expect(simd_distance(spin, .pi * axis) < 0.05, "\(spin)")
        try play.run(0.2)
        // 転がるものを落ち着かせる減衰（`angularDamping`）があるので、離したあとは少しずつ遅くなる
        let after = (milk.orientation * last.inverse).normalized
        #expect(after.angle > 0.3 && after.angle < 0.2 * .pi && simd_dot(after.axis, axis) > 0.99, "\(after)")
    }

    /// 向きが分からない間は回さず、分かったときに急に回ることもない。
    @Test func anUnknownWristKeepsTheThingStill() async throws {
        let play = try await open(), start = SIMD3<Float>(0, 1.2, 1.5)
        let milk = try bring(play, "Milk_1", to: start), before = milk.orientation
        for turn in [nil, simd_quatf(angle: 1, axis: [1, 0, 0]), nil, simd_quatf(angle: 1, axis: [1, 0, 0])] {
            hold(play, milk, start, turn)
            try play.run(0.2)
        }
        #expect(angle(milk.orientation, before) < 0.01)
    }

    /// 両手に 1 つずつ持ち、片方を離しても、もう片方は手に残る。
    @Test func eachHandHoldsItsOwn() async throws {
        let play = try await open(), a = SIMD3<Float>(-0.4, 1.2, 1.5), b = SIMD3<Float>(0.4, 1.2, 1.5)
        let milk = try bring(play, "Milk_1", to: a), lettuce = try bring(play, "Lettuce_1", to: b)
        for i in 0...60 {
            let up = SIMD3<Float>(0, 0.2 * min(1, Float(i) / 30), 0)
            hold(play, milk, a + up, by: Hand("left"))
            hold(play, lettuce, b - up, by: Hand("right"))
            try play.run(1.0 / 60)
        }
        #expect(simd_distance(milk.position, a + [0, 0.2, 0]) < 0.01)
        #expect(simd_distance(lettuce.position, b - [0, 0.2, 0]) < 0.01)
        play.scene.letGo(by: Hand("left"))
        try play.run(0.3)
        #expect(milk.position.y < a.y - 0.1)
        #expect(simd_distance(lettuce.position, b - [0, 0.2, 0]) < 0.01)
    }

    /// もう片方の手でつまむと持ち替えになり、先の手を離しても落ちない。
    @Test func aThingPassesFromHandToHand() async throws {
        let play = try await open(), start = SIMD3<Float>(0, 1.2, 1.5)
        let milk = try bring(play, "Milk_1", to: start)
        hold(play, milk, start, by: Hand("left"))
        try play.run(0.2)
        hold(play, milk, start, by: Hand("right"))
        play.scene.letGo(by: Hand("left"))
        try play.run(0.5)
        #expect(simd_distance(milk.position, start) < 0.01)
        play.scene.letGo(by: Hand("right"))
        try play.run(0.3)
        #expect(milk.position.y < start.y - 0.3)
    }

    /// 片手で扉を開けたまま、もう片方の手で物を持てる。同じ扉は、先につまんだ手だけが動かす。
    @Test func oneHandKeepsTheDoorWhileTheOtherCarries() async throws {
        let play = try await open(), grip = try play.part("DoorL"), start = SIMD3<Float>(0.8, 1.2, 1.5)
        let milk = try bring(play, "Milk_1", to: start)
        for i in 0...60 {
            let q = simd_quatf(angle: -Float(i) * .pi / 180, axis: [0, 1, 0])
            hold(play, grip, FridgeTests.pivot + q.act(FridgeTests.arm), by: Hand("left"))
            hold(play, milk, start, by: Hand("right"))
            hold(play, grip, [0, 1, 1], by: Hand("third"))
            try play.run(1.0 / 60)
        }
        #expect(try abs(play.value("左の扉") - 60) < 1e-3)
        #expect(simd_distance(milk.position, start) < 0.01)
    }

    /// 上限の速さで閉じた扉に投げつけても、すり抜けない。
    @Test func aFastThrowDoesNotPassThroughTheDoor() async throws {
        for name in ["Milk_1", "Lettuce_1", "Apple_1"] {
            let play = try await open(), start = SIMD3<Float>(-0.15, 1.5, 1.6)
            let body = try bring(play, name, to: start)
            for i in 0...12 {
                hold(play, body, start - [0, 0, 6 * Float(i) / 60])
                try play.run(1.0 / 60)
            }
            play.scene.letGo()
            var nearest = body.position.z
            for _ in 0..<60 {
                try play.run(1.0 / 60)
                nearest = min(nearest, body.position.z)
            }
            #expect(nearest > 0.3 && nearest < 0.6, "\(name): 扉の前の面は z = 0.33。\(nearest)")
        }
    }
}
