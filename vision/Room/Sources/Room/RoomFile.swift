import Foundation
import simd

public struct RoomError: LocalizedError {
    public var errorDescription: String?
    init(_ text: String) { errorDescription = text }
}

/// 部屋 1 つ: 動かない所・ドア・家具・光。データの並びは `walk/src/scene.rs`。
public struct Room: Sendable {
    /// 中身から決まる番号。家具の配置をこの名前で覚える
    public var id: String
    public var title: String
    public var looks: [Look] = []
    public var fixed = Shape()
    public var doors: [Door] = []
    public var furniture: [Furniture] = []
    public var light: Light

    /// 動かせる家具。形は、底の中心が原点。
    public struct Furniture: Sendable {
        public var name: String
        public var shape: Shape
        public var at: SIMD3<Float>
    }

    private struct Head: Decodable {
        struct Part: Decodable { var groups: [Group] }
        struct Group: Decodable { var name: String, color: String, stuff: String?, first: Int, count: Int }
        struct Item: Decodable { var name: String, part: Int, matrix: [Float], group: Int? }
        struct Light: Decodable { var size: [Int], low: [Float], step: Float }
        var format: Int, id: String, title: String, vertices: Int
        var parts: [Part], items: [Item], light: Light
    }

    public init(_ data: Data) throws {
        let broken = RoomError("部屋のデータが壊れています。もう一度書き出してください")
        var at = 0
        /// 次の `count` 個を読む
        func take<T: BitwiseCopyable>(_ count: Int, _: T.Type) throws -> [T] {
            let size = count.multipliedReportingOverflow(by: MemoryLayout<T>.stride)
            guard count >= 0, !size.overflow, size.partialValue <= data.count - at else { throw broken }
            defer { at += size.partialValue }
            return [T](unsafeUninitializedCapacity: count) { buffer, made in
                data.copyBytes(to: UnsafeMutableRawBufferPointer(buffer), from: data.startIndex + at..<data.startIndex + at + size.partialValue)
                made = count
            }
        }
        let length = Int(try take(1, UInt32.self)[0])
        let text = try take(length, UInt8.self)
        guard let head = try? JSONDecoder().decode(Head.self, from: Data(text)) else { throw broken }
        guard head.format == 3 else { throw RoomError("知らない形式のデータです。アプリか AgentCAD が古いかもしれません") }

        struct Vertex: BitwiseCopyable { var x: Float, y: Float, z: Float, a: Int8, b: Int8, c: Int8, rest: Int8 }
        let vertices = try take(head.vertices, Vertex.self)
        let groups = head.parts.flatMap(\.groups)
        let numbers = try take(groups.reduce(0) { $0 + max(0, $1.count) }, UInt32.self)
        guard numbers.allSatisfy({ $0 < vertices.count }),
            groups.allSatisfy({ $0.first >= 0 && $0.count >= 0 && $0.count % 3 == 0 && $0.first + $0.count <= numbers.count }),
            head.items.allSatisfy({ head.parts.indices.contains($0.part) && $0.matrix.count == 12 }),
            head.light.size.count == 3, head.light.low.count == 3, head.light.size.allSatisfy({ (1...4096).contains($0) }), head.light.step > 0
        else { throw broken }
        let points = head.light.size.reduce(1, *)
        light = Light(
            size: SIMD3(head.light.size[0], head.light.size[1], head.light.size[2]),
            low: SIMD3(head.light.low[0], head.light.low[1], head.light.low[2]), step: head.light.step,
            near: try take(points, UInt32.self), data: try take(24 * points, UInt16.self))
        (id, title) = (head.id, head.title)

        // 質感の表（255 種まで。あふれたら最後のものを使う）
        var known: [Look: UInt8] = [:], looks: [Look] = []
        func number(_ g: Head.Group) -> UInt8 {
            let c = rgb(g.color), look = Look(kind: Kind(name: g.name, color: c, stuff: g.stuff), color: linear(c))
            if let n = known[look] { return n }
            if looks.count == 255 { return 254 }
            looks.append(look)
            known[look] = UInt8(looks.count - 1)
            return UInt8(looks.count - 1)
        }
        func add(_ g: Head.Group, _ m: [Float], to shape: inout Shape) {
            let look = number(g)
            var seen: [UInt32: UInt32] = [:]
            for v in numbers[g.first..<g.first + g.count] {
                if let at = seen[v] {
                    shape.indices.append(at)
                    continue
                }
                let at = UInt32(shape.positions.count), p = vertices[Int(v)]
                seen[v] = at
                shape.indices.append(at)
                shape.materials.append(look)
                func row(_ r: Int, _ x: Float, _ y: Float, _ z: Float) -> Float { m[r] * x + m[r + 1] * y + m[r + 2] * z }
                shape.positions.append([row(0, p.x, p.y, p.z) + m[3], row(4, p.x, p.y, p.z) + m[7], row(8, p.x, p.y, p.z) + m[11]])
                let (a, b, c) = (Float(p.a) / 127, Float(p.b) / 127, Float(p.c) / 127)
                shape.normals.append([row(0, a, b, c), row(4, a, b, c), row(8, a, b, c)])
            }
        }
        var whole = Shape(), named: [(name: String, triangles: Range<Int>)] = []
        var sets: [Int: Int] = [:]
        for item in head.items {
            guard let group = item.group else {
                for g in head.parts[item.part].groups {
                    let first = whole.triangleCount
                    add(g, item.matrix, to: &whole)
                    named.append((g.name, first..<whole.triangleCount))
                }
                continue
            }
            let i = sets[group] ?? furniture.count
            if i == furniture.count {
                sets[group] = i
                furniture.append(Furniture(name: item.name.replacing(/<\d+>$/, with: ""), shape: Shape(), at: .zero))
            }
            for g in head.parts[item.part].groups { add(g, item.matrix, to: &furniture[i].shape) }
        }
        furniture.removeAll { $0.shape.indices.isEmpty }
        for i in furniture.indices {
            let box = furniture[i].shape.box
            furniture[i].at = [box.center.x, box.low.y, box.center.z]
            let base = furniture[i].at
            furniture[i].shape.positions = furniture[i].shape.positions.map { $0 - base }
        }
        self.looks = looks
        (doors, fixed) = Door.take(from: whole, named)
    }
}
