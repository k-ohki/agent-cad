import Foundation
import simd

/// 家具の足もとの暗がり。部屋の光は家具を入れずに計算してあるので、これが無いと浮いて見える。
public struct Shadow: Sendable {
    public static let size = 64
    private static let margin: Float = 0.14
    /// 黒と、その濃さ
    public let bytes: [UInt8], low: SIMD2<Float>, high: SIMD2<Float>

    /// 床の近く（12 cm まで）の形を上から見て、ぼかす。ラグのように薄い物は nil。
    public init?(_ shape: Shape) {
        let box = shape.box, n = Self.size
        guard box.size.y > 0.05 else { return nil }
        (low, high) = ([box.low.x - Self.margin, box.low.z - Self.margin], [box.high.x + Self.margin, box.high.z + Self.margin])
        let cell = (high - low) / Float(n), low = low
        var on = [Float](repeating: 0, count: n * n)
        func fill(_ a: SIMD3<Float>, _ b: SIMD3<Float>, _ c: SIMD3<Float>, _ weight: Float) {
            let steps = max(1, Int(max(simd_distance(a, b), simd_distance(a, c), simd_distance(b, c)) / (min(cell.x, cell.y) * 0.8)))
            for i in 0...steps { for j in 0...(steps - i) {
                let p = a + (b - a) * Float(i) / Float(steps) + (c - a) * Float(j) / Float(steps)
                let q = (SIMD2(p.x, p.z) - low) / cell, x = Int(q.x), y = Int(q.y)
                if x >= 0, y >= 0, x < n, y < n { on[y * n + x] = max(on[y * n + x], weight) }
            } }
        }
        for t in 0..<shape.triangleCount {
            let (a, b, c) = shape.corners(t), y = min(a.y, b.y, c.y)
            if y < 0.12 { fill(a, b, c, 1) } else if y < 0.8 { fill(a, b, c, 0.45 * (1 - y)) }  // 天板の下も少し暗い
        }
        // 縦横に 3 回ずつならすと、なめらかな丸いぼかしになる
        for _ in 0..<3 {
            for (dx, dy, c) in [(1, 0, cell.x), (0, 1, cell.y)] {
                let r = max(1, Int((0.045 / c).rounded())), from = on
                for y in 0..<n { for x in 0..<n {
                    var sum: Float = 0
                    for k in -r...r { let p = x + k * dx, q = y + k * dy; if p >= 0, q >= 0, p < n, q < n { sum += from[q * n + p] } }
                    on[y * n + x] = sum / Float(2 * r + 1)
                } }
            }
        }
        bytes = on.flatMap { [0, 0, 0, UInt8(min(1, $0) * 0.5 * 255)] }
    }
}
