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
    /// true の間は、つまむと全体が床の上を動く
    public var isPlacing = false

    @ObservationIgnored private let model: Entity
    @ObservationIgnored private var parts: [String: Part] = [:]
    @ObservationIgnored private var held: Held?
    /// 自由な部品か、力で動くものがあるときだけ使う
    @ObservationIgnored private var world: PhysicsWorld?
    @ObservationIgnored private var beats: (any Cancellable)?

    private struct Part {
        let entity: Entity
        let rest: simd_float4x4
        let materials: [ObjectIdentifier: [any Material]]
        var isLit = false
    }

    /// 手がつかんでいるもの。
    private enum Held {
        case joint(String)
        case button(String)
        case loose
        case whole(last: SIMD3<Float>)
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
        let lights = Set(file.lights.map(\.part))
        for entity in entities {
            let materials = entity.models.map { (ObjectIdentifier($0), $0.components[ModelComponent.self]!.materials) }
            parts[entity.name] = Part(
                entity: entity, rest: entity.transform.matrix,
                materials: lights.contains(entity.name) ? Dictionary(uniqueKeysWithValues: materials) : [:])
            try await makeTouchable(entity, highlighted: machine.joint(of: entity.name) != nil)
        }
        root.addChild(loaded)
        if file.bodies?.isEmpty == false || file.joints.contains(where: { $0.force != nil }) {
            world = try await PhysicsWorld(root: root, model: model, file: file, parts: parts.mapValues(\.entity))
        }
    }

    /// RealityKit は USDZ をファイルからしか読まないので、いったん書き出す。
    private static func load(_ usdz: Data) async throws -> Entity {
        let url = URL.temporaryDirectory.appending(path: "\(UUID().uuidString).usdz")
        try usdz.write(to: url)
        defer { try? FileManager.default.removeItem(at: url) }
        return try await Entity(contentsOf: url)
    }

    /// 凸包でなくメッシュのまま当てる。箱の凸包は、中の引き出しや棚への手をさえぎるため。
    private func makeTouchable(_ entity: Entity, highlighted: Bool) async throws {
        for target in entity.models {
            guard let mesh = target.components[ModelComponent.self]?.mesh else { continue }
            target.components.set(CollisionComponent(shapes: [try await .generateStaticMesh(from: mesh)], isStatic: true))
            target.components.set(InputTargetComponent())
            if highlighted { target.components.set(HoverEffectComponent()) }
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

    /// 手が `entity` をつまんで（触れて）いて、今 `point`（部屋の座標、m）にある。同じ動作の間、続けて呼ぶ。
    public func touch(_ entity: Entity, at point: SIMD3<Float>) {
        let near = model.convert(position: point, from: nil)
        let hand = SIMD3<Double>(near) * Self.millimetres
        switch held {
        case nil:
            held = begin(entity, at: hand, near: near, world: point)
        case .joint(let id):
            machine.drag(id, to: hand)
        case .whole(let last):
            root.position += SIMD3(point.x - last.x, 0, point.z - last.z)
            held = .whole(last: point)
        case .loose:
            world?.carry(to: near)
        case .button, .nothing:
            break
        }
        show()
    }

    private func begin(_ entity: Entity, at hand: SIMD3<Double>, near: SIMD3<Float>, world point: SIMD3<Float>) -> Held {
        if isPlacing { return .whole(last: point) }
        if world?.take(entity, at: near) == true { return .loose }
        guard let joint = partName(of: entity).flatMap(machine.joint(of:)) else { return .nothing }
        if joint.kind == .button {
            machine.press(joint.id)
            return .button(joint.id)
        }
        machine.grab(joint.id, at: hand)
        return .joint(joint.id)
    }

    /// 手を離した。
    public func letGo() {
        switch held {
        case .joint(let id): machine.release(id)
        case .button(let id): machine.unpress(id)
        case .loose: world?.drop()
        case .whole, .nothing, nil: break
        }
        held = nil
    }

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

    public func turn(degrees: Float) {
        root.orientation = simd_quatf(angle: degrees * .pi / 180, axis: [0, 1, 0]) * root.orientation
    }

    public func reset() {
        held = nil
        machine.reset()
        world?.reset()
        show()
    }

    // MARK: 表示

    /// 1 コマ進める。物理を使うときは、画面のコマでなく、物理の計算の刻みに合わせて進める。
    public func advance(_ seconds: Double) {
        if let world {
            guard beats == nil else { return }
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
}

extension SIMD4<Double> {
    fileprivate var xyz: SIMD3<Double> { SIMD3(x, y, z) }
}

extension simd_float4x4 {
    fileprivate init(_ m: simd_double4x4) {
        self.init(SIMD4(m.columns.0), SIMD4(m.columns.1), SIMD4(m.columns.2), SIMD4(m.columns.3))
    }
}
