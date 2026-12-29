import Foundation
import simd

/// 当たりの計算に使う、動かない三角形の集まり。水平の格子で引く（`walk/web/body.js` と同じ計算）。
public struct Solid: Sendable {
    private static let cell: Float = 0.5
    private let shape: Shape
    private var cells: [SIMD2<Int32>: [Int32]] = [:]

    public struct Hit: Sendable {
        public var distance: Float
        /// 面の法線の、上向きの成分
        public var up: Float
    }

    public init(_ shape: Shape) {
        self.shape = shape
        for t in 0..<shape.triangleCount {
            let (a, b, c) = shape.corners(t), low = Self.key(simd_min(a, simd_min(b, c))), high = Self.key(simd_max(a, simd_max(b, c)))
            for i in low.x...high.x { for j in low.y...high.y { cells[[i, j], default: []].append(Int32(t)) } }
        }
    }

    private static func key(_ p: SIMD3<Float>) -> SIMD2<Int32> { [Int32((p.x / cell).rounded(.down)), Int32((p.z / cell).rounded(.down))] }

    /// 点の真下で、`top` 以下のいちばん高い、上を向いた面の高さ。
    public func floor(_ x: Float, _ z: Float, below top: Float) -> Float? {
        var best: Float?
        for t in cells[Self.key([x, 0, z])] ?? [] {
            let (a, b, c) = shape.corners(Int(t)), u = b - a, v = c - a, det = u.z * v.x - u.x * v.z
            if det < 1e-12 { continue }  // 立った面と、下を向いた面
            let dx = x - a.x, dz = z - a.z, s = (dz * v.x - dx * v.z) / det, r = (dx * u.z - dz * u.x) / det
            if s < -1e-6 || r < -1e-6 || s + r > 1 + 1e-6 { continue }
            let y = a.y + s * u.y + r * v.y
            if y <= top, y > best ?? -.infinity { best = y }
        }
        return best
    }

    /// 半直線の、いちばん近い当たり。
    public func ray(_ o: SIMD3<Float>, _ d: SIMD3<Float>, limit: Float) -> Hit? {
        var best = limit, up: Float = 0, hit = false
        func test(_ list: [Int32]) {
            for t in list {
                let (p, q, r) = shape.corners(Int(t)), a = q - p, b = r - p, n = simd_cross(d, b), det = simd_dot(a, n)
                if abs(det) < 1e-12 { continue }
                let s = o - p, u = simd_dot(s, n) / det
                if u < 0 || u > 1 { continue }
                let m = simd_cross(s, a), v = simd_dot(d, m) / det
                if v < 0 || u + v > 1 { continue }
                let far = simd_dot(b, m) / det
                if far > 1e-6, far < best {
                    (best, hit) = (far, true)
                    up = simd_normalize(simd_cross(a, b)).y
                }
            }
        }
        var at = Self.key(o), now: Float = 0
        let flat = simd_length(SIMD2(d.x, d.z)), end = flat > 1e-9 ? 300 / flat : .infinity
        func first(_ o: Float, _ d: Float, _ i: Int32) -> Float { d == 0 ? .infinity : (Float(d > 0 ? i + 1 : i) * Self.cell - o) / d }
        var tx = first(o.x, d.x, at.x), tz = first(o.z, d.z, at.y)
        while now < min(best, end) {
            if let list = cells[at] { test(list) }
            if flat < 1e-9 { break }
            if tx < tz {
                (now, at.x) = (tx, at.x + (d.x > 0 ? 1 : -1))
                tx += abs(Self.cell / d.x)
            } else {
                (now, at.y) = (tz, at.y + (d.z > 0 ? 1 : -1))
                tz += abs(Self.cell / d.z)
            }
        }
        return hit ? Hit(distance: best, up: up) : nil
    }

    /// 水平の範囲に掛かる三角形を 1 回ずつ。
    private func near(_ low: SIMD2<Float>, _ high: SIMD2<Float>, _ visit: (Int) -> Void) {
        let a = Self.key([low.x, 0, low.y]), b = Self.key([high.x, 0, high.y])
        var seen = Set<Int32>()
        for i in a.x...b.x { for j in a.y...b.y { for t in cells[[i, j]] ?? [] where seen.insert(t).inserted { visit(Int(t)) } } }
    }

    /// 三角形を高さの範囲で切った形の、上から見た凸な多角形。掛からなければ nil。
    private func slice(_ t: Int, _ heights: ClosedRange<Float>) -> [SIMD2<Float>]? {
        let (a, b, c) = shape.corners(t)
        if max(a.y, b.y, c.y) < heights.lowerBound || min(a.y, b.y, c.y) > heights.upperBound { return nil }
        var poly = [a, b, c]
        for (y, s) in [(heights.lowerBound, Float(1)), (heights.upperBound, -1)] {
            var out: [SIMD3<Float>] = []
            for (i, p) in poly.enumerated() {
                let q = poly[(i + 1) % poly.count], dp = s * (p.y - y), dq = s * (q.y - y)
                if dp >= 0 { out.append(p) }
                if (dp >= 0) != (dq >= 0) { out.append(p + (q - p) * dp / (dp - dq)) }
            }
            poly = out
        }
        return poly.count > 1 ? poly.map { [$0.x, $0.z] } : nil
    }

    /// 半径 `r` の円柱（人の体）を、当たっている所から押し出した場所。
    func pushed(_ at: SIMD2<Float>, radius r: Float, _ heights: ClosedRange<Float>) -> SIMD2<Float> {
        var p = at
        near(at - r, at + r) { t in
            guard let poly = slice(t, heights) else { return }
            var least = r, way: SIMD2<Float>?
            for i in poly.indices {
                let a = poly[i], d = poly[(i + 1) % poly.count] - a, l = simd_length_squared(d)
                let s = l > 0 ? min(1, max(0, simd_dot(p - a, d) / l)) : 0, e = p - a - s * d, far = simd_length(e)
                if far < least, far > 1e-6 { (least, way) = (far, e / far) }
            }
            if let way { p += way * (r - least) }
        }
        return p
    }

    /// 凸な底の形を、当たっている所から押し出す。動かす量と、いちばん深かった食い込み。
    func push(_ base: [SIMD2<Float>], _ heights: ClosedRange<Float>) -> (by: SIMD2<Float>, deep: Float) {
        var by = SIMD2<Float>.zero, worst: Float = 0
        let low = base.reduce(base[0], simd_min), high = base.reduce(base[0], simd_max), center = base.reduce(.zero, +) / Float(base.count)
        near(low - 0.3, high + 0.3) { t in
            guard let poly = slice(t, heights) else { return }
            var least = Float.infinity, way = SIMD2<Float>.zero
            for ring in [base, poly] {
                for i in ring.indices {
                    let e = ring[(i + 1) % ring.count] - ring[i], l = simd_length(e)
                    if l < 1e-5 { continue }
                    let n = SIMD2(e.y, -e.x) / l
                    var (a0, a1, b0, b1) = (Float.infinity, -Float.infinity, Float.infinity, -Float.infinity)
                    for p in base { let v = simd_dot(p + by, n); (a0, a1) = (min(a0, v), max(a1, v)) }
                    for p in poly { let v = simd_dot(p, n); (b0, b1) = (min(b0, v), max(b1, v)) }
                    let plus = b1 - a0, minus = a1 - b0
                    if plus <= 1e-6 || minus <= 1e-6 { return }  // 離れている
                    let side: Float = simd_dot(center + by, n) >= (b0 + b1) / 2 ? 1 : -1, deep = side > 0 ? plus : minus
                    if deep < least { (least, way) = (deep, n * side) }
                }
            }
            if least < .infinity { worst = max(worst, least); by += way * least }
        }
        return (by, worst)
    }
}

/// 上から見た凸包。
func hull(_ points: [SIMD2<Float>]) -> [SIMD2<Float>] {
    let sorted = points.sorted { $0.x != $1.x ? $0.x < $1.x : $0.y < $1.y }
    guard sorted.count > 2 else { return sorted }
    func half(_ list: some Sequence<SIMD2<Float>>) -> [SIMD2<Float>] {
        var out: [SIMD2<Float>] = []
        for q in list {
            while out.count > 1 {
                let a = out[out.count - 2], b = out[out.count - 1] - a, c = q - a
                if b.x * c.y - b.y * c.x > 1e-9 { break }
                out.removeLast()
            }
            out.append(q)
        }
        return out.dropLast()
    }
    return half(sorted) + half(sorted.reversed())
}
