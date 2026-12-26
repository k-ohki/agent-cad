import Foundation
import Testing
import simd

@testable import Motion

/// 右の縦軸（x = 300, z = 0）で開く扉に、手前へ押し出したボタンが付いたもの。正解はすべて寸法からの計算値。
private let door = Joint(
    id: "door", name: "扉", kind: .hinge, parts: ["Door"], origin: [300, 0, 0], axis: [0, 2, 0], max: 110)
private let drawer = Joint(id: "drawer", name: "引き出し", kind: .slide, parts: ["Drawer"], axis: [0, 0, 1], max: 400)
private let power = Joint(
    id: "power", name: "電源", kind: .button, parts: ["Power"], on: "door", axis: [0, 0, -1], max: 3, latching: true)
private let bell = Joint(id: "bell", name: "開く", kind: .button, parts: ["Bell"], axis: [0, 0, -1], max: 3)
private let sample = MotionFile(
    name: "試験", joints: [door, drawer, power, bell],
    lights: [
        Light(part: "Lamp", color: "#ff8000", when: Condition(button: "power")),
        Light(part: "Room", color: "#ffffff", when: Condition(open: "door")),
    ],
    actions: [Action(button: "bell", joint: "door")])
private let parts: Set = ["Body", "Door", "Drawer", "Power", "Bell", "Lamp", "Room"]

private func near(_ a: SIMD3<Double>, _ b: SIMD3<Double>) -> Bool { simd_distance(a, b) < 1e-9 }

/// 軸から `r` 離れて `degrees` 開いた所の手の位置。閉じた扉は軸から −x へ伸びる。
private func hand(_ degrees: Double, r: Double = 500, y: Double = 0) -> SIMD3<Double> {
    let a = degrees * .pi / 180
    return [300 - r * cos(a), y, r * sin(a)]
}

@Test func doorFollowsTheHandAroundItsAxis() {
    var m = Machine(sample)
    m.grab("door", at: hand(0))
    for a in stride(from: 5.0, through: 60, by: 5) { m.drag("door", to: hand(a, r: 500 + a, y: a)) }
    #expect(abs(m.value("door") - 60) < 1e-9)  // 近づく・上下する動きは効かない
    #expect(near(m.transform(of: "Door").point([-200, 7, 0]), hand(60, y: 7)))
    #expect(m.transform(of: "Body") == matrix_identity_double4x4)
}

@Test func doorWaitsAtTheEndUntilTheHandComesBack() {
    var m = Machine(sample)
    m.grab("door", at: hand(0))
    for a in stride(from: 10.0, through: 200, by: 10) { m.drag("door", to: hand(a)) }
    #expect(m.value("door") == 110)
    for a in stride(from: 190.0, through: 120, by: -10) { m.drag("door", to: hand(a)) }
    #expect(m.value("door") == 110)
    m.drag("door", to: hand(100))
    #expect(abs(m.value("door") - 100) < 1e-9)
}

@Test func handOnTheAxisDoesNotFlipTheDoor() {
    var m = Machine(sample)
    m.grab("door", at: hand(0))
    m.drag("door", to: hand(40))
    m.drag("door", to: [300, 50, 0.5])
    #expect(abs(m.value("door") - 40) < 1e-9)
    m.drag("door", to: hand(45))
    #expect(abs(m.value("door") - 45) < 1e-9)
}

@Test func drawerSlidesAndStops() {
    var m = Machine(sample)
    m.grab("drawer", at: [10, 20, 30])
    m.drag("drawer", to: [90, -20, 180])
    #expect(abs(m.value("drawer") - 150) < 1e-9)
    m.drag("drawer", to: [0, 0, 900])
    #expect(m.value("drawer") == 400)
    m.release("drawer")
    m.step(1)
    #expect(m.value("drawer") == 400)  // 開いた所で離せば、そのまま
}

@Test func nearlyClosedDoorCloses() {
    var m = Machine(sample)
    m.grab("door", at: hand(0))
    m.drag("door", to: hand(5))
    m.release("door")
    #expect(m.isMoving)
    m.step(1)
    #expect(m.value("door") == 0)
    #expect(!m.isMoving && !m.isOpen("door"))
}

@Test func buttonOnAnOpenDoorMovesWithIt() {
    var m = Machine(sample)
    m.move("door", to: 90)
    m.step(1)
    m.press("power")
    m.step(1)
    // 閉じた扉の (100, 0, 10) は、90° 開くと (310, 0, 200)。押し込みの向き −z は −x になる
    #expect(near(m.transform(of: "Power").point([100, 0, 10]), [310 - 3, 0, 200]))
    m.unpress("power")
    m.step(1)
    #expect(near(m.transform(of: "Power").point([100, 0, 10]), [310, 0, 200]))
}

@Test func latchingButtonKeepsItsLampLit() {
    var m = Machine(sample)
    let lamp = sample.lights[0]
    m.press("power")
    m.press("power")  // 押したままの重ねての知らせは、1 回と数える
    m.unpress("power")
    #expect(m.isLit(lamp))
    m.press("power")
    m.unpress("power")
    #expect(!m.isLit(lamp))
}

@Test func buttonOpensAndClosesTheDoor() {
    var m = Machine(sample)
    func push() { m.press("bell"); m.unpress("bell") }
    push()
    m.step(Machine.openingTime / 2)
    #expect(abs(m.value("door") - 55) < 1e-9)
    #expect(m.isLit(sample.lights[1]))
    push()  // 途中で押すと、戻る
    m.step(1)
    #expect(m.value("door") == 0)
    push()
    m.step(1)
    #expect(m.value("door") == 110)
    m.reset()
    #expect(m.value("door") == 0 && !m.isOn("power"))
}

@Test func readsWhatItWrote() throws {
    #expect(try MotionFile.read(JSONEncoder().encode(sample), parts: parts) == sample)
}

/// 正しいファイルを 1 か所だけ壊したものと、断るときの文面。
private struct Mistake: Sendable, CustomTestStringConvertible {
    let message: String
    let spoil: @Sendable (inout MotionFile, inout Set<String>) -> Void
    init(_ message: String, _ spoil: @escaping @Sendable (inout MotionFile, inout Set<String>) -> Void) {
        (self.message, self.spoil) = (message, spoil)
    }
    var testDescription: String { message }
}

private let mistakes = [
    Mistake("部品「Door」がモデルにありません", { _, p in _ = p.remove("Door") }),
    Mistake("両方", { f, _ in f.joints[1].parts = ["Door"] }),
    Mistake("重なって", { f, _ in f.joints[1].id = "door" }),
    Mistake("origin", { f, _ in f.joints[0].origin = nil }),
    Mistake("axis", { f, _ in f.joints[0].axis = .zero }),
    Mistake("範囲", { f, _ in f.joints[0].min = 10 }),
    Mistake("latching", { f, _ in f.joints[0].latching = true }),
    Mistake("「nothing」がありません", { f, _ in f.joints[2].on = "nothing" }),
    Mistake("自分に戻ります", { f, _ in f.joints[0].on = "power" }),
    Mistake("ボタンがありません", { f, _ in f.lights[0].when = Condition(button: "door") }),
    Mistake("どちらか 1 つ", { f, _ in f.lights[0].when = Condition() }),
    Mistake("色は", { f, _ in f.lights[0].color = "red" }),
    Mistake("扉・引き出しがありません", { f, _ in f.actions[0].joint = "power" }),
    Mistake("読めない形式", { f, _ in f.format = "agentcad.motion/2" }),
]

@Test(arguments: mistakes)
private func refusesMistakes(mistake: Mistake) throws {
    var file = sample, names = parts
    mistake.spoil(&file, &names)
    let data = try JSONEncoder().encode(file)
    let error = #expect(throws: MotionError.self) { try MotionFile.read(data, parts: names) }
    #expect(error?.message.contains(mistake.message) == true, "\(error?.message ?? "")")
}
