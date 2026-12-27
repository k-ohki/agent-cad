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

/// 範囲がちょうど −180〜180° なら、何周でも回る。途中で止まる範囲なら、端で待つ（上の試験）。
@Test func aFullTurnGoesOnAndOn() {
    var wheel = door
    (wheel.min, wheel.max) = (-180, 180)
    var m = Machine(MotionFile(name: "車輪", joints: [wheel]))
    m.grab("door", at: hand(0))
    for a in stride(from: 10.0, through: 750, by: 10) { m.drag("door", to: hand(a)) }
    #expect(abs(m.value("door") - 30) < 1e-9)
    for a in stride(from: 740.0, through: 550, by: -10) { m.drag("door", to: hand(a)) }
    #expect(abs(m.value("door") + 170) < 1e-9)
}

/// 部品がすべて中の動きに分かれたサブアセンブリは、自分の部品が無い台になる。
@Test func aBaseMayHaveNoPartsOfItsOwn() throws {
    let base = Joint(id: "base", name: "台", kind: .slide, parts: [], axis: [0, 0, 1], max: 400)
    var top = door
    top.on = "base"
    let file = try MotionFile.read(JSONEncoder().encode(MotionFile(name: "台", joints: [base, top])), parts: parts)
    var m = Machine(file)
    m.set("base", to: 100)
    #expect(near(m.transform(of: "Door").point(.zero), [0, 0, 100]))
    #expect(throws: MotionError.self) {
        try MotionFile.read(JSONEncoder().encode(MotionFile(name: "空", joints: [base])), parts: parts)
    }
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
    m = Machine(m.file)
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
    Mistake("どれか 1 つ", { f, _ in f.lights[0].when = Condition() }),
    Mistake("2 回書かれています", { f, _ in f.lights.append(f.lights[0]) }),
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

/// zip の各部（圧縮なし）。CRC は読まないので 0。
private func zip(_ files: [(String, String)], method: UInt16 = 0) -> Data {
    func le(_ v: Int, _ n: Int) -> [UInt8] { (0..<n).map { UInt8(v >> (8 * $0) & 255) } }
    var body = [UInt8](), list = [UInt8]()
    for (name, text) in files {
        let n = Array(name.utf8), t = Array(text.utf8), head = body.count
        let sizes = le(0, 4) + le(t.count, 4) + le(t.count, 4) + le(n.count, 2)
        // 本体の前の余白（USDZ の 64 バイト合わせ）は、手前の見出しだけにある
        body += le(0x0403_4b50, 4) + le(20, 2) + le(0, 2) + le(Int(method), 2) + le(0, 4) + sizes + le(7, 2) + n + [UInt8](repeating: 0, count: 7) + t
        list += le(0x0201_4b50, 4) + le(20, 2) + le(20, 2) + le(0, 2) + le(Int(method), 2) + le(0, 4) + sizes + le(0, 2) + le(0, 2) + le(0, 2) + le(0, 2) + le(0, 4) + le(head, 4) + n
    }
    let end = le(0x0605_4b50, 4) + le(0, 4) + le(files.count, 2) + le(files.count, 2) + le(list.count, 4) + le(body.count, 4) + le(3, 2) + Array("end".utf8)
    return Data(body + list + end)
}

@Test func opensOneFileWithBothParts() throws {
    let files = [("model.usdz", "shape"), ("motion.json", "{}")]
    let scene = try CadScene(zip(files))
    #expect(scene.model == Data("shape".utf8) && scene.motion == Data("{}".utf8))
    let whole = zip(files)
    #expect(try CadScene((Data([1, 2, 3]) + whole).dropFirst(3)).motion == scene.motion)  // 途中から始まる Data でも同じ
    #expect(throws: MotionError("ファイルに motion.json が入っていません")) { try CadScene(zip([files[0]])) }
    #expect(throws: MotionError.self) { try CadScene(zip(files, method: 8)) }
    #expect(throws: MotionError.self) { try CadScene(Data("これは zip ではない".utf8)) }
    for cut in stride(from: 0, to: whole.count - 3, by: 5) {  // 途中で切れたファイルは、落ちずに断る
        #expect(throws: MotionError.self) { try CadScene(whole.prefix(cut)) }
    }
}

// MARK: 手順（D175）

/// `bell` を押している間だけ引き出しが 100 mm/s で動き、離すと 0.5 秒待って戻る。
private let sequence: MotionFile = {
    var file = sample
    file.joints[1].speed = 100
    file.steps = [.hold(button: "bell", joint: "drawer"), .wait(0.5), .move(["drawer": 0])]
    file.actions = []
    return file
}()

private func run(_ m: inout Machine, _ seconds: Double) {
    for _ in 0..<Int((seconds * 100).rounded()) { m.step(0.01) }
}

@Test func stepsFollowOneAnother() {
    var m = Machine(sequence)
    #expect(m.awaited == "bell" && m.isHeld("bell") && !m.isHeld("power"))
    #expect(!m.isManual("drawer") && m.isManual("door"))
    m.set("drawer", to: 50)  // 手順が動かすものは、手では動かない
    #expect(m.value("drawer") == 0)
    m.press("bell")
    run(&m, 1)
    m.unpress("bell")
    // 動き出しの 0.25 秒は平均で半分の速さなので、1 秒で 100 × (1 − 0.125) mm
    #expect(abs(m.value("drawer") - 87.5) < 1.5)
    run(&m, 0.4)
    #expect(m.stepNumber == 2 && m.awaited == nil && abs(m.value("drawer") - 87.5) < 3)
    run(&m, 2)
    #expect(m.value("drawer") == 0 && m.stepNumber == 1 && m.awaited == "bell")
}

/// 力はモーターと同じ: 止まっていれば上限いっぱい、`topSpeed` で 0。行き先の近くでは弱まる。
@Test func forceFadesWithSpeed() {
    var file = sample
    (file.joints[0].force, file.joints[0].speed) = (1000, 50)
    var m = Machine(file)
    m.move("door", to: 100)
    #expect(m.torque(of: "door") == 1000)
    m.observe("door", value: 0.5, after: 0.01)  // 50°/s
    #expect(abs(m.torque(of: "door")) < 1e-9)
    m.observe("door", value: 100 - Machine.easing / 2, after: 1e9)
    #expect(abs(m.torque(of: "door") - 500) < 1e-3)
}

private let stepMistakes = [
    Mistake("ボタンを待つ所", { f, _ in f.steps = [.wait(1)] }),
    Mistake("ボタンがありません", { f, _ in f.steps = [.press(button: "door")] }),
    Mistake("範囲の外", { f, _ in f.steps = [.press(button: "bell"), .move(["drawer": 500])] }),
    Mistake("seconds", { f, _ in f.steps = [.press(button: "bell"), .wait(0)] }),
    Mistake("force は hinge だけ", { f, _ in f.joints[1].force = 10 }),
    Mistake("両方", { f, _ in f.bodies = [Body(parts: ["Door"], mass: 1)] }),
    Mistake("mass", { f, _ in f.bodies = [Body(parts: ["Body"], mass: 0)] }),
]

@Test(arguments: stepMistakes)
private func refusesStepMistakes(mistake: Mistake) throws {
    var (file, names) = (sequence, parts)
    mistake.spoil(&file, &names)
    let data = try JSONEncoder().encode(file)
    let error = #expect(throws: MotionError.self) { try MotionFile.read(data, parts: names) }
    #expect(error?.message.contains(mistake.message) == true, "\(error?.message ?? "")")
}

// MARK: コイン（D177）

@Test func aCoinBuysOneTurn() {
    var file = sequence
    file.steps!.insert(.coin(button: "power", display: nil), at: 0)
    file.joints[2].latching = false
    file.lights = [Light(part: "Lamp", color: "#ffffff", when: Condition(turn: "power"))]
    var m = Machine(file)
    func push(_ id: String) { m.press(id); run(&m, 0.1); m.unpress(id); run(&m, 0.1) }
    #expect(m.takesCoins && m.awaited == "power" && m.isLit(file.lights[0]))
    push("bell")  // コインが無ければ動かない
    #expect(m.value("drawer") == 0 && m.awaited == "power")
    push("power")
    #expect(m.credits == 0 && m.awaited == "bell" && !m.isLit(file.lights[0]))
    push("power")  // 遊んでいる間に入れたコインは、残りになる
    push("power")
    #expect(m.credits == 2 && m.awaited == "bell")
    push("bell")
    run(&m, 3)
    #expect(m.credits == 1 && m.awaited == "bell")  // 次の回が、続けて始まる
    for _ in 0..<120 { push("power") }
    #expect(m.credits == Machine.mostCredits)
    m = Machine(m.file)
    #expect(m.credits == 0 && m.awaited == "power")
}
