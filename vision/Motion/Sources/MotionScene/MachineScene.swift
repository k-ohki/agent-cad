import Combine
import Foundation
import Motion
import Observation
import RealityKit
import simd

/// 書き出したもの 1 つ（`.cadscene`）を RealityKit の物体にし、手の動きを `Machine` に伝えて、結果を物体に写す。
/// 状態は `machine` だけにあり、物体は毎回それに合わせる。
@MainActor
@Observable
public final class MachineScene {
    public static let fileExtension = "cadscene"
    /// RealityKit はメートル、AgentCAD は mm
    static let millimetres = 1000.0

    /// 部屋に置く物体。位置と向きは、置き場所を表す
    @ObservationIgnored public let root = Entity()
    public private(set) var machine: Machine
    /// true の間は、つまむと全体が動く。片手なら床に沿って、両手なら高さと向きも
    public var isPlacing = false { didSet { if isPlacing != oldValue { letGo() } } }
    /// 選べる大きさ（実寸の何倍か）
    public static let scales: [Float] = [10, 5, 2, 1, 1 / 2, 1 / 5, 1 / 10, 1 / 20, 1 / 50, 1 / 100, 1 / 200, 1 / 500]
    /// 開いたときに、これ（m）より大きいものは、入る大きさまで縮める。建物の中にウィンドウが埋まると、操作できない
    static let largest: Float = 2.5
    public private(set) var scale: Float = 1
    /// 大きさを変えられるか。物理は実寸でしか計算しない
    public var isScalable: Bool { world == nil }

    @ObservationIgnored private let model: Entity
    /// 底の真ん中（m、`root` の座標）
    @ObservationIgnored private let middle: SIMD3<Float>
    @ObservationIgnored private var parts: [String: Part] = [:]
    @ObservationIgnored private var held: [Hand: Held] = [:]
    /// 自由な部品か、力で動くものがあるときだけ使う
    @ObservationIgnored private var world: PhysicsWorld?
    @ObservationIgnored private var beats: (any Cancellable)?
    @ObservationIgnored private var displays: [CreditDisplay] = []
    /// 指で押すボタン
    @ObservationIgnored private var keys: [(joint: String, key: Key)] = []
    @ObservationIgnored private var grasps: [Side: Grasp] = [:]
    /// ボタンの表の側にある指先。横や裏から入ってきた指では押さない
    @ObservationIgnored private var hovering: Set<Finger> = []

    private struct Part {
        let entity: Entity
        let rest: simd_float4x4
        let materials: [ObjectIdentifier: [any Material]]
        var isLit = false
    }

    private struct Finger: Hashable { let side: Side, tip: Int, joint: String }

    /// 1 つの手がつかんでいるもの。
    private enum Held {
        case joint(String)
        case button(String)
        case loose
        /// つまんだ所と、手そのもののある所（部屋の座標）
        case whole(last: SIMD3<Float>, palm: SIMD3<Float>?)
        case nothing
    }

    public init(file url: URL) async throws {
        let scene = try CadScene(Data(contentsOf: url))
        let loaded = try await Self.load(scene.model)
        guard let model = loaded.findEntity(named: "Model") else {
            throw MotionError("model.usdz に部品の入れ物（Model）がありません")
        }
        let entities = model.children.filter { !$0.models.isEmpty }
        let file = try MotionFile.read(scene.motion, parts: Set(entities.map(\.name)))
        self.machine = Machine(file)
        self.model = model
        let bounds = loaded.visualBounds(relativeTo: nil)
        middle = bounds.isEmpty ? .zero : [bounds.center.x, bounds.min.y, bounds.center.z]
        let lights = Set(file.lights.map(\.part))
        for entity in entities {
            let materials = entity.models.map { (ObjectIdentifier($0), $0.components[ModelComponent.self]!.materials) }
            parts[entity.name] = Part(
                entity: entity, rest: entity.transform.matrix,
                materials: lights.contains(entity.name) ? Dictionary(uniqueKeysWithValues: materials) : [:])
        }
        try await makeTouchable(entities)
        root.addChild(loaded)
        keys = file.joints.filter { $0.kind == .button }.map { joint in
            (joint.id, Key(points: joint.parts.flatMap { parts[$0]!.entity.points(in: model) }, into: SIMD3<Float>(joint.direction)))
        }
        for case .coin(_, let display?) in file.steps ?? [] {
            guard let made = CreditDisplay(display, on: parts[display.part]!.entity, in: model) else {
                throw MotionError("クレジットを映す面が、部品「\(display.part)」にありません")
            }
            displays.append(made)
        }
        if file.bodies?.isEmpty == false || file.joints.contains(where: { $0.force != nil }) {
            world = try await PhysicsWorld(root: root, model: model, file: file, parts: parts.mapValues(\.entity))
        }
        let size = bounds.isEmpty ? 0 : bounds.extents.max()
        if isScalable { resize(to: Self.scales.first { $0 <= 1 && $0 * size <= Self.largest } ?? Self.scales.last!) }
    }

    /// RealityKit は USDZ をファイルからしか読まないので、いったん書き出す。
    private static func load(_ usdz: Data) async throws -> Entity {
        let url = URL.temporaryDirectory.appending(path: "\(UUID().uuidString).usdz")
        try usdz.write(to: url)
        defer { try? FileManager.default.removeItem(at: url) }
        return try await Entity(contentsOf: url)
    }

    /// 凸包でなくメッシュのまま当てる。箱の凸包は、中の引き出しや棚への手をさえぎるため。
    /// 1 つずつ待つと、部品の多いものでは読み込みのほとんどがこの時間になるので、まとめて頼む。
    private func makeTouchable(_ entities: [Entity]) async throws {
        let targets = entities.flatMap { entity in entity.models.map { (part: entity, target: $0) } }
        let shapes = targets.map { _, target in
            let mesh = target.components[ModelComponent.self]!.mesh
            return Task { try await ShapeResource.generateStaticMesh(from: mesh) }
        }
        for ((part, target), shape) in zip(targets, shapes) {
            target.components.set(CollisionComponent(shapes: [try await shape.value], isStatic: true))
            target.components.set(InputTargetComponent())
            if machine.joint(of: part.name) != nil { target.components.set(HoverEffectComponent()) }
        }
    }

    /// mm の動きを、m の動きに。
    static func metres(_ move: simd_double4x4) -> simd_float4x4 {
        var out = move
        out.columns.3 = SIMD4(move.columns.3.xyz / millimetres, 1)
        return simd_float4x4(out)
    }

    /// 自由な部品の、今の物体（位置は m、モデルの座標）。
    func body(of part: String) -> Entity? { world?.body(of: part) }

    // MARK: 手

    /// 手 `hand` が `entity` をつまんで（触れて）いて、今 `point`（m）にあり、`turn` を向いている（どちらも部屋の座標。
    /// 向きが分からなければ nil）。同じ動作の間、続けて呼ぶ。`palm` は手そのもののある所。離れた物を見てつまむと、`point` は物の上になり、
    /// 両手でも同じ所になりうるので、両手で回すときはこちらで測る（分からなければ回さない）。
    public func touch(
        _ entity: Entity, at point: SIMD3<Float>, turn: simd_quatf? = nil, palm: SIMD3<Float>? = nil, by hand: Hand = Hand(0)
    ) {
        let near = model.convert(position: point, from: nil)
        let facing = turn.map { model.orientation(relativeTo: nil).inverse * $0 }
        switch held[hand] {
        case nil:
            held[hand] = begin(entity, at: near, turn: facing, world: point, palm: palm, by: hand)
        case .joint(let id):
            machine.drag(id, to: SIMD3(near) * Self.millimetres)
        case .whole(let last, let lastPalm):
            let move = point - last
            if let (_, other) = wholes.first(where: { $0.hand != hand }) {
                root.position += move / 2  // 両手の真ん中に付いてくる
                if let lastPalm, let palm, let other { self.turn(degrees: Self.turning(from: lastPalm, to: palm, around: other)) }
            } else {
                root.position += SIMD3(move.x, 0, move.z)
            }
            held[hand] = .whole(last: point, palm: palm)
        case .loose:
            world?.carry(to: near, turn: facing, by: hand)
        case .button, .nothing:
            break
        }
        show()
    }

    /// 片方の手が `other` にあり、もう片方が `from` から `to` へ動いたとき、上から見て両手を結ぶ線が回った角度（度）。
    private static func turning(from: SIMD3<Float>, to: SIMD3<Float>, around other: SIMD3<Float>) -> Float {
        let a = from - other, b = to - other
        // 手が上下に重なっていると、少しの揺れで大きく回ってしまう
        guard min(simd_length(SIMD2(a.x, a.z)), simd_length(SIMD2(b.x, b.z))) > 0.05 else { return 0 }
        return atan2(a.x * -b.z + a.z * b.x, a.x * b.x + a.z * b.z) * 180 / .pi
    }

    private func begin(
        _ entity: Entity, at near: SIMD3<Float>, turn: simd_quatf?, world point: SIMD3<Float>, palm: SIMD3<Float>?, by hand: Hand
    ) -> Held {
        if let side = hand.side, isBusy(side) { return .nothing }
        if isPlacing { return wholes.count < 2 ? .whole(last: point, palm: palm) : .nothing }
        if world?.take(entity, at: near, turn: turn, by: hand) == true { return .loose }
        guard let joint = partName(of: entity).flatMap(machine.joint(of:)) else { return .nothing }
        if joint.kind == .button {
            machine.press(joint.id)
            return .button(joint.id)
        }
        // 扉は、先につまんだ手だけが動かす
        guard !isHeld(joint.id) else { return .nothing }
        machine.grab(joint.id, at: SIMD3(near) * Self.millimetres)
        return .joint(joint.id)
    }

    /// その手が、もう何かを持っているか。
    private func isBusy(_ side: Side) -> Bool {
        held.contains { hand, what in
            guard hand.side == side else { return false }
            switch what {
            case .joint, .loose, .whole: return true
            case .button, .nothing: return false
            }
        }
    }

    /// 全体をつまんでいる手（2 つまで）と、そのある所。
    private var wholes: [(hand: Hand, palm: SIMD3<Float>?)] {
        held.compactMap { if case .whole(_, let palm) = $1 { ($0, palm) } else { nil } }
    }

    private func isHeld(_ joint: String) -> Bool {
        held.values.contains {
            switch $0 {
            case .joint(let id), .button(let id): id == joint
            case .loose, .whole, .nothing: false
            }
        }
    }

    /// 全部の手を離した。
    public func letGo() {
        for hand in Array(held.keys) { letGo(by: hand) }
    }

    /// 手 `hand` を離した。
    public func letGo(by hand: Hand) {
        switch held.removeValue(forKey: hand) {
        case .joint(let id): machine.release(id)
        case .button(let id): if !isHeld(id) { machine.unpress(id) }  // 両手や 2 本の指で押していれば、最後の 1 つまで
        case .loose: world?.drop(by: hand)
        case .whole, .nothing, nil: break
        }
    }

    // MARK: 手の形

    /// 手の関節から分かった、今の手の形。毎コマ呼ぶ。指でボタンを押し、手でものをつかむ。見えなくなった手は nil。
    public func follow(_ side: Side, _ pose: HandPose?) {
        guard let pose, !isPlacing else {
            grasps[side] = nil
            hovering = hovering.filter { $0.side != side }
            for hand in held.keys where hand.side == side && hand.id is Finger { letGo(by: hand) }
            letGo(by: Self.graspHand(side))
            return
        }
        for (i, tip) in pose.tips.enumerated() { poke(tip, side, i) }
        grasp(pose, side)
    }

    private func poke(_ tip: SIMD3<Float>, _ side: Side, _ number: Int) {
        let near = SIMD4(model.convert(position: tip, from: nil), 1)
        for (joint, key) in keys {
            let finger = Finger(side: side, tip: number, joint: joint), hand = Hand(finger, side: side)
            let at = Self.metres(machine.base(of: joint)).inverse * near, isPressing = held[hand] != nil
            switch key.contact(SIMD3(at.x, at.y, at.z), wasPressed: isPressing) {
            case .above:
                letGo(by: hand)
                hovering.insert(finger)
            case .pressed where !isPressing && hovering.contains(finger):
                machine.press(joint)
                held[hand] = .button(joint)
            case .pressed: break
            case .away:
                letGo(by: hand)
                hovering.remove(finger)
            }
        }
    }

    private static func graspHand(_ side: Side) -> Hand { Hand("grasp", side: side) }

    private func grasp(_ pose: HandPose, _ side: Side) {
        let hand = Self.graspHand(side), fingers = [pose.index, pose.middle]
        var state = grasps[side] ?? Grasp()
        let between = state.isHolding ? nil : fingers.lazy.compactMap { self.graspable(between: pose.thumb, $0) }.first
        // すき間は、親指に近いほうの指で測る
        let finger = fingers.min { simd_distance($0, pose.thumb) < simd_distance($1, pose.thumb) }!, at = (pose.thumb + finger) / 2
        let changed = state.update(gap: simd_distance(pose.thumb, finger), isAround: between != nil)
        grasps[side] = state
        if changed, let between, !isBusy(side) {
            touch(between, at: at, turn: pose.turn, by: hand)
        } else if changed {
            letGo(by: hand)
        } else if held[hand] != nil {
            touch(model, at: at, turn: pose.turn, by: hand)
        }
    }

    /// 2 本の指先の間にある、つかめるもの。
    private func graspable(between a: SIMD3<Float>, _ b: SIMD3<Float>) -> Entity? {
        guard let scene = root.scene, simd_distance(a, b) > 1e-3 else { return nil }
        // 指先が物に少し入っていても当たるように、外から両向きに調べる
        let out = simd_normalize(b - a) * 0.01
        for (from, to) in [(a - out, b + out), (b + out, a - out)] {
            for hit in scene.raycast(from: from, to: to, query: .all).sorted(by: { $0.distance < $1.distance }) {
                if world?.isLoose(hit.entity) == true { return hit.entity }
                if let joint = partName(of: hit.entity).flatMap(machine.joint(of:)), machine.isManual(joint.id) { return hit.entity }
            }
        }
        return nil
    }

    /// 指で押すボタンか。
    public func isKey(_ entity: Entity) -> Bool { partName(of: entity).flatMap(machine.joint(of:))?.kind == .button }

    /// 当たったのは部品の中の物体かもしれないので、上へたどる。
    func partName(of entity: Entity) -> String? {
        var next: Entity? = entity
        while let e = next {
            if parts[e.name]?.entity === e { return e.name }
            next = e.parent
        }
        return nil
    }

    // MARK: 操作パネル

    /// つまみで、その値にすぐ合わせる。
    public func set(_ joint: String, to value: Double) {
        machine.set(joint, to: value)
        show()
    }

    /// 押して離すまでをまとめて行う。
    public func push(_ button: String) {
        press(button)
        release(button)
    }

    public func press(_ button: String) { machine.press(button) }

    public func release(_ button: String) { machine.unpress(button) }

    /// 底の真ん中の、部屋での位置（m）。向きや大きさを変えても、ここは動かない。
    public var foot: SIMD3<Float> {
        get { root.position + root.orientation.act(middle * scale) }
        set { root.position = newValue - root.orientation.act(middle * scale) }
    }

    public func turn(degrees: Float) {
        let foot = foot
        root.orientation = simd_quatf(angle: degrees * .pi / 180, axis: [0, 1, 0]) * root.orientation
        self.foot = foot
    }

    /// 実寸の `scale` 倍にする。
    public func resize(to scale: Float) {
        guard isScalable else { return }
        letGo()
        let foot = foot
        self.scale = scale
        root.scale = SIMD3(repeating: scale)
        self.foot = foot
    }

    // MARK: 表示

    /// 部屋に出した。出し直したときも呼ぶ。物理のつなぎは、部屋から出すと切れるので、作り直す。
    public func entered() {
        letGo()
        world?.detach()
        beats = nil
    }

    /// 1 コマ進める。物理を使うときは、画面のコマでなく、物理の計算の刻みに合わせて進める。
    public func advance(_ seconds: Double) {
        if let world {
            guard beats == nil, root.scene != nil else { return }
            beats = root.scene?.subscribe(to: PhysicsSimulationEvents.WillSimulate.self) { [weak self] event in
                guard let self, event.simulationEntity === self.root else { return }
                world.observe(&self.machine, after: event.deltaTime)
                self.machine.step(event.deltaTime)
                self.show()
                world.apply(self.machine)
            }
            return
        }
        guard machine.isMoving else { return }
        machine.step(seconds)
        show()
    }

    /// `machine` の状態を物体に写す。
    private func show() {
        for joint in machine.file.joints where joint.force == nil {
            for name in joint.parts {
                guard let part = parts[name] else { continue }
                part.entity.transform.matrix = Self.metres(machine.transform(of: name)) * part.rest
            }
        }
        for display in displays { display.show(machine.credits) }
        for light in machine.file.lights {
            let lit = machine.isLit(light)
            guard let part = parts[light.part], part.isLit != lit else { continue }
            parts[light.part]?.isLit = lit
            for target in part.entity.models {
                guard let original = part.materials[ObjectIdentifier(target)] else { continue }
                target.components[ModelComponent.self]?.materials = lit ? original.map { _ in light.material } : original
            }
        }
    }
}

extension Light {
    /// 部屋の明るさによらず、決めた色に見える材質。
    @MainActor fileprivate var material: any Material {
        let c = rgb ?? .one
        return UnlitMaterial(color: .init(red: c.x, green: c.y, blue: c.z, alpha: 1))
    }
}

extension Entity {
    /// 自分と子孫のうち、形を持つもの。
    var models: [Entity] {
        (components.has(ModelComponent.self) ? [self] : []) + children.flatMap(\.models)
    }

    /// 形の頂点。`other` の座標。
    func points(in other: Entity) -> [SIMD3<Float>] {
        models.flatMap { entity -> [SIMD3<Float>] in
            let place = entity.transformMatrix(relativeTo: other), mesh = entity.components[ModelComponent.self]?.mesh
            return (mesh?.contents.models.flatMap { $0.parts.flatMap { $0.positions.elements } } ?? []).map {
                let p = place * SIMD4($0, 1)
                return [p.x, p.y, p.z]
            }
        }
    }
}

extension SIMD4<Double> {
    fileprivate var xyz: SIMD3<Double> { SIMD3(x, y, z) }
}

extension simd_float4x4 {
    fileprivate init(_ m: simd_double4x4) {
        self.init(SIMD4(m.columns.0), SIMD4(m.columns.1), SIMD4(m.columns.2), SIMD4(m.columns.3))
    }
}
