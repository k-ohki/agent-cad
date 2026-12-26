import Motion
import RealityKit
import simd

/// 自由な部品（`Body`）と、力で動くもの（`Joint.force`）の物理。形は RealityKit の物体、動かし方は `Machine` が決める。
///
/// - 動かない部品は、メッシュのまま当たる。決めたとおりに動く部品（扉・引き出しなど）は、表面の薄い板（`Plates`）で当たり、
///   載っているものを運ぶ。自由な部品と爪は、部品ごとの凸包で当たる
/// - 爪は、載っている相手に回転のジョイントでつなぎ、力を掛けて動かす。だから、物をつかむと、力の分だけ押して止まる
/// - 物理は `root` の中だけで完結する。`root` を動かして置き場所を変えても、中のものは崩れない
@MainActor
final class PhysicsWorld {
    private struct Arm {
        let joint: Joint
        let entity: ModelEntity
        /// 載っている相手と同じに動く、見えない土台
        let carrier: Entity
        let rest: simd_float4x4

        /// 付け根とのつなぎ。一度使ったものは、部屋に出し直すと効かないので、つなぐたびに作る。
        @MainActor func hinge() -> PhysicsRevoluteJoint {
            let turn = simd_quatf(from: [1, 0, 0], to: SIMD3<Float>(joint.direction))  // 回転のジョイントは、ピンの X のまわりに回る
            return PhysicsRevoluteJoint(
                pin0: carrier.pins.set(named: "base", position: .zero, orientation: turn),
                pin1: entity.pins.set(named: "arm", position: .zero, orientation: turn),
                angularLimit: Float(joint.min * .pi / 180)...Float(joint.max * .pi / 180))
        }
    }

    private struct Loose {
        let entity: ModelEntity
        let rest: Transform
    }

    @MainActor private enum Layer {
        static let fixed = CollisionGroup(rawValue: 1), moving = CollisionGroup(rawValue: 2)
        static let arm = CollisionGroup(rawValue: 4), loose = CollisionGroup(rawValue: 8)
        static let touch = CollisionGroup(rawValue: 16)
    }

    /// 手 1 つが持っているもの。座標はモデルのもの（m）。
    private struct Hold {
        let body: Int
        /// 手の位置と向き。向きが分からない間は nil
        var point: SIMD3<Float>, turn: simd_quatf?
        /// 手から見た物の中心の位置と、物の向き。手首を回すと、いっしょに回る
        var offset: SIMD3<Float>, facing: simd_quatf
    }

    /// 手に持ったものが、手を追う速さ（1 秒あたりの割合）と、その上限（m/s、rad/s）。
    private static let pull: Float = 20, fastest: Float = 4, fastestTurn: Float = 20
    /// 摩擦の係数。爪は、先にゴムの付いたものとみなす。
    private static let friction: Float = 0.8, grip: Float = 1.2

    private let model: Entity
    private var arms: [Arm] = []
    /// ジョイントを受け持っている物体（RealityKit が決める）
    private var joined: [Entity] = []
    /// 爪を外してから、付け根が 1 回の計算の間とどまったか
    private var isSettled = false
    private var loose: [Loose] = []
    private var bodyOfPart: [String: Int] = [:]
    private var holds: [Hand: Hold] = [:]

    /// `parts` は、触れるようにしたあと（当たり判定の形が付いたあと）のもの。
    init(root: Entity, model: Entity, file: MotionFile, parts: [String: Entity]) async throws {
        self.model = model
        var simulation = PhysicsSimulationComponent()
        simulation.solverIterations = .init(positionIterations: 20, velocityIterations: 4)
        root.components.set(simulation)

        let surface = Self.surface(Self.friction)
        for (i, body) in (file.bodies ?? []).enumerated() {
            let group = body.parts.compactMap { parts[$0] }
            let centre = group.map { $0.visualBounds(relativeTo: model) }.reduce(BoundingBox.empty) { $0.union($1) }.center
            let (entity, shapes) = try await Self.gathered(group, at: centre, in: model)
            entity.components.set(CollisionComponent(shapes: shapes, filter: .init(group: Layer.loose, mask: .all)))
            var physics = PhysicsBodyComponent(shapes: shapes, mass: Float(body.mass), material: surface, mode: .dynamic)
            physics.angularDamping = 0.5
            entity.components.set(physics)
            entity.components.set(PhysicsMotionComponent())
            entity.components.set(InputTargetComponent())
            entity.components.set(HoverEffectComponent())
            loose.append(Loose(entity: entity, rest: entity.transform))
            for part in body.parts { bodyOfPart[part] = i }
        }
        for joint in file.joints where joint.force != nil {
            try await add(joint, parts: joint.parts.compactMap { parts[$0] }, surface: Self.surface(Self.grip))
        }
        let taken = Set(bodyOfPart.keys).union(file.joints.filter { $0.force != nil }.flatMap(\.parts))
        let moving = Set(file.joints.flatMap(\.parts))
        for (name, entity) in parts where !taken.contains(name) {
            let moves = moving.contains(name)
            for target in entity.models {
                // 動く部品のメッシュは、手で触れるためだけに残す
                target.components[CollisionComponent.self]?.filter =
                    moves ? .init(group: Layer.touch, mask: []) : .init(group: Layer.fixed, mask: [Layer.loose, Layer.arm])
                if !moves {
                    target.components.set(PhysicsBodyComponent(massProperties: .default, material: surface, mode: .static))
                }
            }
            guard moves else { continue }
            let plates = Entity()
            plates.components.set(
                CollisionComponent(
                    shapes: try await Plates.shapes(of: entity.models, in: entity),
                    filter: .init(group: Layer.moving, mask: Layer.loose)))
            plates.components.set(PhysicsBodyComponent(massProperties: .default, material: surface, mode: .kinematic))
            entity.addChild(plates)
        }
        // 部屋の床。落ちたものを受け止める
        let floor = Entity(), slab = ShapeResource.generateBox(size: [40, 1, 40])
        floor.position.y = -0.5
        floor.components.set(CollisionComponent(shapes: [slab], filter: .init(group: Layer.fixed, mask: Layer.loose)))
        floor.components.set(PhysicsBodyComponent(massProperties: .default, material: surface, mode: .static))
        root.addChild(floor)
    }

    private static func surface(_ friction: Float) -> PhysicsMaterialResource {
        .generate(staticFriction: friction, dynamicFriction: friction, restitution: 0.1)
    }

    /// 部品をまとめて 1 つの物体にし、部品ごとの凸包を付ける。見た目の位置は変わらない。
    private static func gathered(
        _ parts: [Entity], at centre: SIMD3<Float>, in model: Entity
    ) async throws -> (ModelEntity, [ShapeResource]) {
        let entity = ModelEntity()
        entity.position = centre
        model.addChild(entity)
        var shapes: [ShapeResource] = []
        for part in parts {
            entity.addChild(part, preservingWorldTransform: true)
            for target in part.models {
                guard let mesh = target.components[ModelComponent.self]?.mesh else { continue }
                let place = Transform(matrix: target.transformMatrix(relativeTo: entity))
                let hull = try await ShapeResource.generateConvex(from: mesh)
                shapes.append(hull.offsetBy(rotation: place.rotation, translation: place.translation))
                target.components.remove(CollisionComponent.self)  // 当たるのも手で触れるのも、まとめた物体のほう
                target.components.remove(InputTargetComponent.self)
            }
        }
        return (entity, shapes)
    }

    private func add(_ joint: Joint, parts: [Entity], surface: PhysicsMaterialResource) async throws {
        let pivot = SIMD3<Float>((joint.origin ?? .zero) / MachineScene.millimetres), axis = SIMD3<Float>(joint.direction)
        let (entity, shapes) = try await Self.gathered(parts, at: pivot, in: model)
        entity.components.set(CollisionComponent(shapes: shapes, filter: .init(group: Layer.arm, mask: [Layer.fixed, Layer.loose])))
        var physics = PhysicsBodyComponent(shapes: shapes, density: 500, material: surface, mode: .dynamic)
        physics.isAffectedByGravity = false  // 決めた力だけで動くように
        physics.massProperties = Self.geared(physics.massProperties, about: axis, for: joint)
        entity.components.set(physics)

        let carrier = Entity(), dot = ShapeResource.generateSphere(radius: 0.001)
        carrier.position = pivot
        carrier.components.set(CollisionComponent(shapes: [dot], filter: .init(group: [], mask: [])))
        carrier.components.set(PhysicsBodyComponent(shapes: [dot], mass: 1, mode: .kinematic))
        model.addChild(carrier)

        arms.append(Arm(joint: joint, entity: entity, carrier: carrier, rest: carrier.transform.matrix))
    }

    /// モーターと減速機の慣性の分だけ、重くする。形だけの重さでは軽すぎて、`Machine.torque` の力が、計算の刻みの間に行きすぎて震える。
    private static func geared(_ own: PhysicsMassProperties, about axis: SIMD3<Float>, for joint: Joint) -> PhysicsMassProperties {
        let tick: Float = 1 / 60
        let force = (joint.force ?? 0) / MachineScene.millimetres, degree = Double.pi / 180
        let spring = Float(force / (Machine.easing * degree)), drag = Float(force / (joint.topSpeed * degree))  // N·m/rad、N·m·s/rad
        let local = own.centerOfMass.orientation.inverse.act(axis), at = own.centerOfMass.position
        let inertia = simd_dot(own.inertia * local, local) + own.mass * simd_length_squared(at - simd_dot(at, axis) * axis)
        let ratio = max(1, max(4 * spring * tick, 2 * drag) * tick / inertia)
        var out = own
        out.mass *= ratio
        out.inertia *= ratio
        return out
    }

    // MARK: 爪をつなぐ

    /// 爪が付け根からこれより離れたら、外れたとみなす（m）。
    private static let slack: Float = 0.01

    /// 爪を付け根から外す。次の計算から `connect` がつなぎ直す。
    ///
    /// - RealityKit は、物体を部屋から出すとジョイントを捨てる。部屋に出すたびに呼ぶ
    /// - 付け根が離れた所へ一度に移るときも、先に呼ぶ。つないだままだと、移った速さで爪がはじき飛ぶ
    func detach() {
        joined.forEach { $0.components.remove(PhysicsJointsComponent.self) }
        joined = []
        isSettled = false
    }

    /// 外れた爪があれば、`machine` の値の角度で付け根に置き、付け根が落ち着いた次の計算でつなぐ。
    private func connect(_ machine: Machine) {
        if arms.contains(where: { simd_distance($0.entity.position, $0.carrier.position) > Self.slack }) { detach() }
        guard joined.count < arms.count else { return }
        for arm in arms {
            let angle = Float(machine.value(arm.joint.id) * .pi / 180)
            arm.entity.position = arm.carrier.position
            arm.entity.orientation = arm.carrier.orientation * simd_quatf(angle: angle, axis: SIMD3<Float>(arm.joint.direction))
            arm.entity.components.set(PhysicsMotionComponent())
        }
        guard isSettled else { return isSettled = true }
        do { joined = try arms.map { try $0.hinge().addToSimulation() } } catch { print("爪をつなげません: \(error)") }
    }

    // MARK: 1 コマごと

    /// 前の 1 コマで爪が動いた角度を `machine` に返し、次に掛ける力を受け取る。
    func observe(_ machine: inout Machine, after seconds: Double) {
        for arm in arms {
            let q = arm.carrier.orientation.inverse * arm.entity.orientation
            let angle = 2 * atan2(simd_dot(q.imag, SIMD3<Float>(arm.joint.direction)), q.real)
            machine.observe(arm.joint.id, value: Double(remainder(angle, 2 * .pi)) * 180 / .pi, after: seconds)
        }
    }

    func apply(_ machine: Machine) {
        for arm in arms {
            let base = MachineScene.metres(machine.base(of: arm.joint.id))
            arm.carrier.transform.matrix = base * arm.rest
            let axis = arm.carrier.orientation.act(SIMD3<Float>(arm.joint.direction))
            arm.entity.addTorque(axis * Float(machine.torque(of: arm.joint.id) / MachineScene.millimetres), relativeTo: model)
        }
        connect(machine)
        for hold in holds.values {
            let entity = loose[hold.body].entity
            entity.components.set(
                PhysicsMotionComponent(
                    linearVelocity: Self.chase(hold.point + hold.offset - entity.position, upTo: Self.fastest),
                    angularVelocity: Self.chase(Self.turn(from: entity.orientation, to: hold.facing), upTo: Self.fastestTurn)))
        }
    }

    /// 残りの差を縮める速さ。
    private static func chase(_ gap: SIMD3<Float>, upTo limit: Float) -> SIMD3<Float> {
        let velocity = gap * pull, speed = simd_length(velocity)
        return speed > limit ? velocity * (limit / speed) : velocity
    }

    /// 近いほうに回る、軸 × 角度（rad）。
    private static func turn(from: simd_quatf, to: simd_quatf) -> SIMD3<Float> {
        var q = (to * from.inverse).normalized
        if q.real < 0 { q = simd_quatf(vector: -q.vector) }
        let sine = simd_length(q.imag)
        return sine < 1e-6 ? .zero : q.imag / sine * (2 * atan2(sine, q.real))
    }

    // MARK: 手

    /// 自由な部品なら、手に持つ（`point` は m、モデルの座標）。もう片方の手が持っていれば、持ち替える。
    func take(_ touched: Entity, at point: SIMD3<Float>, turn: simd_quatf?, by hand: Hand) -> Bool {
        guard let body = loose.firstIndex(where: { $0.entity === touched }) else { return false }
        let entity = loose[body].entity
        for (other, hold) in holds where hold.body == body { holds[other] = nil }
        holds[hand] = Hold(body: body, point: point, turn: turn, offset: entity.position - point, facing: entity.orientation)
        entity.components[PhysicsBodyComponent.self]?.isAffectedByGravity = false
        return true
    }

    func carry(to point: SIMD3<Float>, turn: simd_quatf?, by hand: Hand) {
        guard var hold = holds[hand] else { return }
        hold.point = point
        if let turn {
            if let last = hold.turn {
                let change = (turn * last.inverse).normalized
                hold.offset = change.act(hold.offset)
                hold.facing = (change * hold.facing).normalized
            }
            hold.turn = turn
        }
        holds[hand] = hold
    }

    /// 離す。動いていた速さと回る速さのまま飛ぶ。
    func drop(by hand: Hand) {
        guard let hold = holds.removeValue(forKey: hand) else { return }
        loose[hold.body].entity.components[PhysicsBodyComponent.self]?.isAffectedByGravity = true
    }

    func reset() {
        detach()
        for hand in Array(holds.keys) { drop(by: hand) }
        for body in loose {
            body.entity.transform = body.rest
            body.entity.components.set(PhysicsMotionComponent())
        }
    }

    func isLoose(_ entity: Entity) -> Bool { loose.contains { $0.entity === entity } }

    /// 自由な部品の、今の物体。
    func body(of part: String) -> Entity? { bodyOfPart[part].map { loose[$0].entity } }
}
