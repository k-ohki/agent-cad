import Foundation
import RealityKit
import Room
import simd

/// 部屋 1 つを RealityKit に出し、移動・ドア・家具を受け持つ。
///
/// `root` を動かして、着けている人のまわりの部屋のほうを動かす。
@MainActor
public final class RoomStage {
    public nonisolated static let fileExtension = "roomwalk"

    public let root = Entity()
    public private(set) var layout: Layout
    public let title: String, id: String
    public let start: (at: SIMD3<Float>, yaw: Float)?
    /// 部屋の三角形の数（光のために分けたあと）
    public let triangles: Int

    /// 手でつまんだもの。
    public enum Target: Equatable, Sendable { case room, door(Int), furniture(Int) }

    private let painter: Painter
    private struct Panel { var door: Door, entity: Entity, opened: Double = 0, isOpen = false, motion: Door.Motion? = nil }
    private var panels: [Panel] = []
    private struct Item { var entity: Entity, shadow: Entity?, mesh: LowLevelMesh, shape: Shape, open: [Float] }
    private var items: [Item] = []
    /// 光を計算し直している家具と、その間に動いた家具
    private var painting: Set<Int> = [], stale: Set<Int> = []
    private let ring = ModelEntity()
    private let tones: Tone

    private struct Prepared: Sendable {
        var room: Room, layout: Layout, painter: Painter, start: (at: SIMD3<Float>, yaw: Float)?
        var fixed: Painted, doors: [Painted], furniture: [(shape: Shape, open: [Float], painted: Painted)], shadows: [Shadow?], sky: [UInt8], tones: Tone
    }

    public convenience init(file: URL) async throws {
        try await self.init(Data(contentsOf: file, options: .mappedIfSafe))
    }

    public init(_ data: Data) async throws {
        let made = try await Task.detached(priority: .userInitiated) { try Self.prepare(data) }.value
        (layout, painter, start, title, id) = (made.layout, made.painter, made.start, made.room.title, made.room.id)
        triangles = (made.fixed.indices.count + made.doors.reduce(0) { $0 + $1.indices.count } + made.furniture.reduce(0) { $0 + $1.painted.indices.count }) / 3
        tones = made.tones
        let surface = try await Surface()

        let fixed = Entity()
        fixed.name = "room"
        fixed.components.set(try surface.model(made.fixed).0)
        fixed.components.set(CollisionComponent(shapes: [try await Self.touchable(made.room.fixed)], isStatic: true))
        fixed.components.set(InputTargetComponent())
        root.addChild(fixed)

        for (i, door) in made.room.doors.enumerated() {
            let e = Entity()
            e.name = "door \(i)"
            e.components.set(try surface.model(made.doors[i]).0)
            let size = simd_max(door.box.size, SIMD3(repeating: 0.03))
            e.components.set(CollisionComponent(shapes: [.generateBox(size: size).offsetBy(translation: door.box.center)]))
            e.components.set([InputTargetComponent(), HoverEffectComponent(.highlight(.init(strength: 0.25)))])
            root.addChild(e)
            panels.append(Panel(door: door, entity: e))
        }
        for (i, (shape, open, painted)) in made.furniture.enumerated() {
            let e = Entity(), (model, mesh) = try surface.model(painted)
            e.name = "furniture \(i)"
            e.components.set(model)
            e.components.set(CollisionComponent(shapes: [try await Self.touchable(shape)]))
            e.components.set([InputTargetComponent(), HoverEffectComponent(.highlight(.init(strength: 0.25)))])
            root.addChild(e)
            var shadow: Entity?
            if let s = made.shadows[i] {
                let under = try await s.entity()
                e.addChild(under)
                shadow = under
            }
            items.append(Item(entity: e, shadow: shadow, mesh: mesh, shape: shape, open: open))
        }
        root.addChild(try await Self.sky(made.sky))
        try makeRing()
        settle()
    }

    private nonisolated static func prepare(_ data: Data) throws -> Prepared {
        let room = try Room(data), layout = Layout(room), painter = Painter(room)
        let furniture = room.furniture.map { f in
            let shape = painter.divided(f.shape), open = painter.openness(shape, in: Solid(f.shape))
            return (shape, open, painter.paint(shape, at: Spot(at: f.at), open: open))
        }
        func paint(_ shape: Shape) -> (Shape, Painted) {
            let shape = painter.divided(shape)
            return (shape, painter.paint(shape, open: painter.openness(shape, in: layout.fixed)))
        }
        let (shape, fixed) = paint(room.fixed)
        return Prepared(
            room: room, layout: layout, painter: painter, start: Walker.start(in: layout, room.light),
            fixed: fixed, doors: room.doors.map { paint($0.shape).1 },
            furniture: furniture, shadows: room.furniture.map { Shadow($0.shape) }, sky: skyPicture(width: 2048, height: 1024), tones: Tone(fixed, shape))
    }

    private static func touchable(_ shape: Shape) async throws -> ShapeResource {
        // 当たりは 16 ビットの番号しか使えないので、大きな形は分けずに三角形のまま渡す
        try await ShapeResource.generateStaticMesh(from: MeshResource(from: [descriptor(shape)]))
    }

    private static func descriptor(_ shape: Shape) -> MeshDescriptor {
        var d = MeshDescriptor()
        d.positions = .init(shape.positions)
        d.primitives = .triangles(shape.indices)
        return d
    }

    private static func sky(_ bytes: [UInt8]) async throws -> Entity {
        let texture = try await TextureResource(image: Surface.picture(bytes, 2048, 1024), options: .init(semantic: .color))
        var material = UnlitMaterial(applyPostProcessToneMap: false)
        material.color = .init(texture: .init(texture))
        material.faceCulling = .none
        let e = ModelEntity(mesh: .generateSphere(radius: 200), materials: [material])
        e.name = "sky"
        return e
    }

    private func makeRing() throws {
        // 行き先の輪。平らな帯
        let count = UInt32(48)
        var d = MeshDescriptor()
        d.positions = .init((0..<count).flatMap { i -> [SIMD3<Float>] in
            let a = Float(i) / Float(count) * 2 * .pi, v = SIMD3<Float>(cos(a), 0, sin(a))
            return [v * 0.19, v * 0.235]
        })
        d.primitives = .triangles((0..<count).flatMap { i in
            let a = 2 * i, b = 2 * ((i + 1) % count)
            return [a, b, a + 1, a + 1, b, b + 1]
        })
        var material = UnlitMaterial(applyPostProcessToneMap: false)
        material.color = .init(tint: .init(red: 0.25, green: 0.62, blue: 0.95, alpha: 1))
        material.blending = .transparent(opacity: 0.85)
        material.faceCulling = .none
        ring.model = ModelComponent(mesh: try .generate(from: [d]), materials: [material])
        ring.isEnabled = false
        root.addChild(ring)
    }

    // ------------------------------------------------------------ 見分ける・行き先

    public func target(_ entity: Entity) -> Target {
        let words = entity.name.split(separator: " ")
        guard words.count == 2, let i = Int(words[1]) else { return .room }
        return words[0] == "door" ? .door(i) : words[0] == "furniture" ? .furniture(i) : .room
    }

    /// 部屋の座標の点に移れるか。
    public func landing(at p: SIMD3<Float>, from eye: SIMD3<Float>) -> Landing? { Walker.landing(at: p, from: eye, in: layout) }

    /// 部屋の座標の `eye` から見える所の、およその色（線形）。
    public func tone(from eye: SIMD3<Float>) -> SIMD3<Float> { tones.seen(from: eye, in: layout) }

    /// 行き先の輪を出す・消す。
    public func mark(_ landing: Landing?) {
        ring.isEnabled = landing != nil
        if let landing { ring.position = landing.at + [0, 0.012, 0] }
    }

    // ------------------------------------------------------------ ドア

    public func toggle(door i: Int, from eye: SIMD3<Float>) {
        if panels[i].opened == 0 { panels[i].motion = panels[i].door.motion(from: eye, in: layout.fixed) }
        panels[i].isOpen.toggle()
    }

    public func isOpen(door i: Int) -> Bool { panels[i].isOpen }

    /// 1 コマ進める。
    public func advance(_ seconds: Double) {
        for i in panels.indices where panels[i].opened != (panels[i].isOpen ? 1 : 0) {
            // 0.7 秒かけて、初めと終わりをゆっくり動かす
            let t = min(1, max(0, panels[i].opened + (panels[i].isOpen ? seconds : -seconds) / 0.7)), e = Float(t * t * (3 - 2 * t))
            panels[i].opened = t
            switch panels[i].motion {
            case .slide(let by): panels[i].entity.position = by * e
            case .turn(let axis, let angle):
                let turn = simd_quatf(angle: angle * e, axis: [0, 1, 0])
                panels[i].entity.orientation = turn
                panels[i].entity.position = axis - turn.act(axis)
            case nil: break
            }
        }
    }

    // ------------------------------------------------------------ 家具

    public var furnitureCount: Int { items.count }
    public var spots: [Spot] { layout.spots }
    public func riders(_ i: Int) -> [Int] { layout.riders(i) }

    public func move(_ i: Int, to goal: SIMD2<Float>, angle: Float, group: [Int]) {
        settle(layout.move(i, to: goal, angle: angle, group: group))
    }

    public func resetFurniture() { layout.reset(); settle() }
    public func restore(_ spots: [Spot]) { layout.restore(spots); settle() }

    private func settle(_ which: [Int]? = nil) {
        for i in which ?? Array(items.indices) {
            let s = layout.spots[i]
            items[i].entity.position = s.at
            items[i].entity.orientation = simd_quatf(angle: s.angle, axis: [0, 1, 0])
            stale.insert(i)
        }
        repaint()
    }

    /// 動いた家具に、その場所の光を当て直す。計算は裏で行い、間に合わない分はとばす。
    private func repaint() {
        for i in stale.subtracting(painting) {
            stale.remove(i)
            painting.insert(i)
            let shape = items[i].shape, open = items[i].open, spot = layout.spots[i], painter = painter
            Task {
                let colors = await Task.detached { painter.colors(shape, at: spot, open: open) }.value
                Surface.recolor(items[i].mesh, colors)
                painting.remove(i)
                repaint()
            }
        }
    }
}
