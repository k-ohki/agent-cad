import simd

/// 三角形の集まり。頂点ごとに、法線と質感の番号を持つ。長さはメートル、+Y が上。
public struct Shape: Sendable {
    public var positions: [SIMD3<Float>] = []
    public var normals: [SIMD3<Float>] = []
    public var materials: [UInt8] = []
    public var indices: [UInt32] = []

    public init() {}

    public var triangleCount: Int { indices.count / 3 }

    public func corners(_ t: Int) -> (SIMD3<Float>, SIMD3<Float>, SIMD3<Float>) {
        (positions[Int(indices[3 * t])], positions[Int(indices[3 * t + 1])], positions[Int(indices[3 * t + 2])])
    }

    public var box: Box { Box(positions) }

    /// 三角形 `list` だけを取り出す。
    func subset(_ list: some Sequence<Int>) -> Shape {
        var out = Shape(), seen: [UInt32: UInt32] = [:]
        for t in list {
            for k in 0..<3 {
                let v = indices[3 * t + k]
                if let at = seen[v] {
                    out.indices.append(at)
                } else {
                    let at = UInt32(out.positions.count)
                    seen[v] = at
                    out.positions.append(positions[Int(v)])
                    out.normals.append(normals[Int(v)])
                    out.materials.append(materials[Int(v)])
                    out.indices.append(at)
                }
            }
        }
        return out
    }

    /// つながった塊ごとの、三角形の番号（同じ位置の頂点はつながっているとみなす）。
    func islands() -> [[Int]] {
        var known: [SIMD3<Int32>: Int] = [:], up: [Int] = []
        func root(_ i: Int) -> Int {
            var i = i
            while up[i] != i { up[i] = up[up[i]]; i = up[i] }
            return i
        }
        let at = positions.map { p -> Int in
            let key = SIMD3<Int32>((p * 1e4).rounded(.toNearestOrAwayFromZero))
            if let i = known[key] { return i }
            known[key] = up.count
            up.append(up.count)
            return up.count - 1
        }
        for t in 0..<triangleCount {
            for k in 1...2 { up[root(at[Int(indices[3 * t + k])])] = root(at[Int(indices[3 * t])]) }
        }
        var order: [Int: Int] = [:], out: [[Int]] = []
        for t in 0..<triangleCount {
            let r = root(at[Int(indices[3 * t])])
            if let i = order[r] { out[i].append(t) } else { order[r] = out.count; out.append([t]) }
        }
        return out
    }

    /// どの辺も `longest` 以下になるまで三角形を分ける。光は頂点ごとに持つので、広い壁や床に要る。
    ///
    /// 分けるかどうかを辺の長さだけで決めるので、隣の三角形と必ず同じ所で分かれ、すき間ができない。
    ///
    /// `longest` は質感ごと（質感の番号を渡す）。質感の違う面は頂点を分け合わないので、境でも壊れない。
    public func divided(_ longest: (UInt8) -> Float) -> Shape {
        var out = self
        let limits = (0...255).map { longest(UInt8($0)) }.map { $0 * $0 }
        while true {
            var middle: [UInt64: UInt32] = [:], next: [UInt32] = []
            next.reserveCapacity(out.indices.count)
            func split(_ a: UInt32, _ b: UInt32) -> UInt32? {
                let p = out.positions[Int(a)], q = out.positions[Int(b)]
                guard simd_distance_squared(p, q) > limits[Int(out.materials[Int(a)])] else { return nil }
                let key = UInt64(min(a, b)) << 32 | UInt64(max(a, b))
                if let m = middle[key] { return m }
                let m = UInt32(out.positions.count)
                middle[key] = m
                out.positions.append((p + q) / 2)
                let n = out.normals[Int(a)] + out.normals[Int(b)]
                out.normals.append(simd_length(n) > 1e-4 ? simd_normalize(n) : out.normals[Int(a)])
                out.materials.append(out.materials[Int(a)])
                return m
            }
            for t in stride(from: 0, to: out.indices.count, by: 3) {
                let v = [out.indices[t], out.indices[t + 1], out.indices[t + 2]]
                let m = [split(v[0], v[1]), split(v[1], v[2]), split(v[2], v[0])]
                switch m.compactMap({ $0 }).count {
                case 0: next += v
                case 3: next += [v[0], m[0]!, m[2]!, m[0]!, v[1], m[1]!, m[2]!, m[1]!, v[2], m[0]!, m[1]!, m[2]!]
                case 1:
                    let k = m.firstIndex { $0 != nil }!, a = v[k], b = v[(k + 1) % 3], c = v[(k + 2) % 3]
                    next += [a, m[k]!, c, m[k]!, b, c]
                default:
                    // 分けない辺 a-b の向かいの角 c を切り落とし、残った四角を短い対角線で分ける
                    let k = m.firstIndex { $0 == nil }!, a = v[k], b = v[(k + 1) % 3], c = v[(k + 2) % 3]
                    let bc = m[(k + 1) % 3]!, ca = m[(k + 2) % 3]!
                    next += [ca, bc, c]
                    let p = out.positions
                    if simd_distance_squared(p[Int(a)], p[Int(bc)]) < simd_distance_squared(p[Int(b)], p[Int(ca)]) {
                        next += [a, b, bc, a, bc, ca]
                    } else {
                        next += [a, b, ca, b, bc, ca]
                    }
                }
            }
            out.indices = next
            if middle.isEmpty { return out }
        }
    }
}

/// 軸に沿った箱。
public struct Box: Sendable {
    public var low = SIMD3<Float>(repeating: .infinity), high = SIMD3<Float>(repeating: -.infinity)

    public init() {}
    public init(_ points: some Sequence<SIMD3<Float>>) { for p in points { add(p) } }

    public mutating func add(_ p: SIMD3<Float>) { (low, high) = (simd_min(low, p), simd_max(high, p)) }
    public var size: SIMD3<Float> { high - low }
    public var center: SIMD3<Float> { (low + high) / 2 }
}
