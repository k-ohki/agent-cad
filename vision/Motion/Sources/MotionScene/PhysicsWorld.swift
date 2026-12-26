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

    /// 手に持ったものが、手を追う速さ（1 秒あたりの割合）と、その上限（m/s）。
    private static let pull: Float = 20, fastest: Float = 4
    /// 摩擦の係数。爪は、先にゴムの付いたものとみなす。
    private static let friction: Float = 0.8, grip: Float = 1.2

    private let model: Entity
    private var arms: [Arm] = []
    private var loose: [Loose] = []
    private var bodyOfPart: [String: Int] = [:]
    private var hand: (body: Int, target: SIMD3<Float>, offset: SIMD3<Float>)?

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

        let turn = simd_quatf(from: [1, 0, 0], to: axis)  // 回転のジョイントは、ピンの X のまわりに回る
        let limits = Float(joint.min * .pi / 180)...Float(joint.max * .pi / 180)
        let hinge = PhysicsRevoluteJoint(
            pin0: carrier.pins.set(named: "base", position: .zero, orientation: turn),
            pin1: entity.pins.set(named: "arm", position: .zero, orientation: turn), angularLimit: limits)
        try hinge.addToSimulation()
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
        if let hand {
            let entity = loose[hand.body].entity
            var velocity = (hand.target + hand.offset - entity.position) * Self.pull
            let speed = simd_length(velocity)
            if speed > Self.fastest { velocity *= Self.fastest / speed }
            entity.components.set(PhysicsMotionComponent(linearVelocity: velocity, angularVelocity: .zero))
        }
    }

    // MARK: 手

    /// 自由な部品なら、手に持つ（`point` は m、モデルの座標）。
    func take(_ touched: Entity, at point: SIMD3<Float>) -> Bool {
        guard let body = loose.firstIndex(where: { $0.entity === touched }) else { return false }
        let entity = loose[body].entity
        hand = (body, point, entity.position - point)
        entity.components[PhysicsBodyComponent.self]?.isAffectedByGravity = false
        return true
    }

    func carry(to point: SIMD3<Float>) { hand?.target = point }

    /// 離す。動いていた速さのまま飛ぶ。
    func drop() {
        guard let body = hand?.body else { return }
        loose[body].entity.components[PhysicsBodyComponent.self]?.isAffectedByGravity = true
        hand = nil
    }

    func reset() {
        drop()
        for body in loose {
            body.entity.transform = body.rest
            body.entity.components.set(PhysicsMotionComponent())
        }
    }

    /// 自由な部品の、今の物体。
    func body(of part: String) -> Entity? { bodyOfPart[part].map { loose[$0].entity } }
}
