import Foundation
import simd

/// 書き出すときに計算した、部屋の光（`walk/src/light.rs`）。約 20 cm おきの点が、6 方向から来る明るさと、壁までの近さを持つ。
public struct Light: Sendable {
    let size: SIMD3<Int>
    let low: SIMD3<Float>
    let step: Float
    let near: [UInt32]
    /// 方向ごと・点ごとの明るさ。w は使える点なら 1
    private let data: [SIMD4<Float>]

    init(size: SIMD3<Int>, low: SIMD3<Float>, step: Float, near: [UInt32], data: [UInt16]) {
        (self.size, self.low, self.step, self.near) = (size, low, step, near)
        func half(_ h: UInt16) -> Float { h == 0 ? 0 : scalbn(Float(1024 + (h & 1023)), Int(h >> 10) - 25) }
        self.data = (0..<data.count / 4).map { SIMD4(half(data[4 * $0]), half(data[4 * $0 + 1]), half(data[4 * $0 + 2]), half(data[4 * $0 + 3])) }
    }

    private var count: Int { size.x * size.y * size.z }
    private func index(_ q: SIMD3<Int>) -> Int? {
        q.x < 0 || q.y < 0 || q.z < 0 || q.x >= size.x || q.y >= size.y || q.z >= size.z ? nil : q.x + size.x * (q.y + size.y * q.z)
    }

    /// 点 `p` で、`n` を向いた面が受ける光。計算した範囲の外は、空だけに照らされた明るさ。
    public func at(_ p: SIMD3<Float>, _ n: SIMD3<Float>) -> SIMD3<Float> {
        // 高さは、範囲のすぐ外（天井裏や床下に入った壁の端）なら、範囲の中の光にする
        let high = low + SIMD3<Float>(size) * step
        let p = SIMD3(p.x, min(max(p.y, min(low.y + 0.12, p.y + 0.6)), max(high.y - 0.12, p.y - 0.6)), p.z)
        let edge = simd_min(p - low, high - p).min(), t = min(1, max(0, edge + 0.9)), inside = t * t * (3 - 2 * t)
        let sky = Self.open(n)
        return inside <= 0 ? sky : simd_mix(sky, surface(p, n) ?? around(p, n), SIMD3(repeating: inside))
    }

    private static func open(_ n: SIMD3<Float>) -> SIMD3<Float> {
        let zenith = SIMD3<Float>(0.55, 0.95, 1.75), horizon = SIMD3<Float>(1.55, 1.75, 1.95), ground = SIMD3<Float>(0.36, 0.38, 0.34)
        return .pi * simd_mix(ground, simd_mix(horizon, zenith, SIMD3(repeating: 0.6)), SIMD3(repeating: n.y * 0.5 + 0.5))
    }

    /// 6 方向の明るさを、面の向きで混ぜる。
    private func toward(_ n: SIMD3<Float>, _ i: Int) -> SIMD4<Float> {
        var sum = SIMD4<Float>.zero
        for k in 0..<3 { sum += n[k] * n[k] * data[i + (2 * k + (n[k] < 0 ? 1 : 0)) * count] }
        return sum
    }

    /// まわりの 8 点のうち、間に壁の無いものだけを混ぜる（混ぜると、壁の向こうの光が漏れる）。
    private func surface(_ point: SIMD3<Float>, _ n: SIMD3<Float>) -> SIMD3<Float>? {
        let p = point + n * 0.02, g = (p + n * step * 0.35 - low) / step - 0.5, floor = g.rounded(.down), f = g - floor
        var sum = SIMD3<Float>.zero, all: Float = 0
        func smooth(_ a: Float, _ b: Float, _ x: Float) -> Float { let t = min(1, max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t) }
        for i in 0..<8 {
            let o = SIMD3(i & 1, i >> 1 & 1, i >> 2), q = SIMD3<Int>(floor) &+ o
            guard let at = index(q), near[at] != 0 else { continue }
            let d = p - (low + (SIMD3<Float>(q) + 0.5) * step)
            var t = 0.02 * smooth(-0.02, 0.06, -simd_dot(d, n))
            for k in 0..<3 where n[k] * n[k] < 0.5 {
                let clear = Float(near[at] >> UInt32(10 * k + (d[k] < 0 ? 5 : 0)) & 31) / 31 * 2 * step
                t *= 1 - smooth(0.045, 0.065, abs(d[k]) - clear)
            }
            let e = SIMD3<Float>(o.x == 1 ? f.x : 1 - f.x, o.y == 1 ? f.y : 1 - f.y, o.z == 1 ? f.z : 1 - f.z)
            t *= 50 * (e.x * e.y * e.z + 0.002)
            guard t >= 1e-5 else { continue }
            let c = toward(n, at)
            sum += t * SIMD3(c.x, c.y, c.z)
            all += t
        }
        return all > 0.0005 ? sum / all : nil
    }

    /// 近くに使える点が無い所（狭いすき間など）は、少し離れた点の明るさにする。
    private func around(_ p: SIMD3<Float>, _ n: SIMD3<Float>) -> SIMD3<Float> {
        for far in [Float(0.13), 0.3, 0.5] {
            let g = (p + n * far - low) / step - 0.5, floor = g.rounded(.down), f = g - floor
            var sum = SIMD4<Float>.zero
            for i in 0..<8 {
                let o = SIMD3(i & 1, i >> 1 & 1, i >> 2)
                guard let at = index(SIMD3<Int>(floor) &+ o) else { continue }
                sum += (o.x == 1 ? f.x : 1 - f.x) * (o.y == 1 ? f.y : 1 - f.y) * (o.z == 1 ? f.z : 1 - f.z) * toward(n, at)
            }
            if sum.w > 0.05 { return SIMD3(sum.x, sum.y, sum.z) / sum.w }
        }
        return SIMD3(repeating: 0.3)
    }
}
