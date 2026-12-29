import Foundation
import simd

/// 移る先。
public struct Landing: Sendable, Equatable {
    /// 足もと、または座る面
    public var at: SIMD3<Float>
    /// ソファやベッドの上。座った目の高さになる
    public var isSeat: Bool

    public init(at: SIMD3<Float>, isSeat: Bool) { (self.at, self.isSeat) = (at, isSeat) }
}

/// 立つ所・座る所を決める。
public struct Walker: Sendable {
    /// 座る面から目までの高さ（m）
    public static let sittingEye: Float = 0.75
    /// 立ったときの目の高さ
    public static let standingEye: Float = 1.5
    private static let girth: Float = 0.17

    /// つまんだ点 `p` に移れるか。家具の側面や背もたれをつまんだときは、その座面を探す。
    public static func landing(at p: SIMD3<Float>, from eye: SIMD3<Float>, in layout: Layout) -> Landing? {
        // 点の真下の面。つまんだ点は面の上なので、少し上から探す
        if let y = layout.floor(p.x, p.z, below: p.y + 0.02), p.y - y < 0.04, let spot = settle([p.x, y, p.z], in: layout) { return spot }
        guard let ground = ground(around: p, in: layout), p.y - ground < 1.1 else { return nil }
        // こちらから見て奥にある座面のうち、いちばん近いもの。間に壁があれば、隣の部屋なので選ばない
        let ahead = simd_normalize(SIMD2(p.x - eye.x, p.z - eye.z) + 1e-6)
        for far in stride(from: Float(0.1), through: 0.7, by: 0.1) {
            for turn in [Float(0), 0.6, -0.6, 1.2, -1.2, 2, -2, .pi] {
                let d = SIMD2(cos(turn) * ahead.x - sin(turn) * ahead.y, sin(turn) * ahead.x + cos(turn) * ahead.y)
                let x = p.x + d.x * far, z = p.z + d.y * far
                guard let y = layout.floor(x, z, below: ground + 0.65), let spot = settle([x, y, z], in: layout), spot.isSeat else { continue }
                let start = SIMD3(p.x - ahead.x * 0.05, max(p.y, y) + 0.3, p.z - ahead.y * 0.05), way = SIMD3(x, y + 0.3, z) - start
                let wall = layout.fixed.ray(start, simd_normalize(way), limit: simd_length(way))
                if wall == nil { return spot }
            }
        }
        return nil
    }

    /// まわりでいちばん低い床（1 段ぶんより下は見ない）。
    private static func ground(around p: SIMD3<Float>, in layout: Layout) -> Float? {
        var low: Float?
        for i in 0..<36 {
            let a = Float(i % 12) * .pi / 6, r = [Float(0.5), 1.1, 1.6][i / 12]
            guard let y = layout.floor(p.x + r * cos(a), p.z + r * sin(a), below: p.y + 0.02), y > p.y - 1.2 else { continue }
            low = min(low ?? .infinity, y)
        }
        return low
    }

    private static func settle(_ p: SIMD3<Float>, in layout: Layout) -> Landing? {
        let rise = p.y - (ground(around: p, in: layout) ?? p.y), isSeat = rise > 0.24
        if rise > 0.65 { return nil }  // 食卓や棚の上
        let room = isSeat ? sittingEye + 0.15 : standingEye + 0.1
        if layout.ray(p + [0, 0.03, 0], [0, 1, 0], limit: room) != nil { return nil }
        if isSeat { return Landing(at: p, isSeat: true) }
        guard let q = layout.pushed([p.x, p.z], radius: girth, p.y + 0.28...p.y + 1.55), simd_distance(q, [p.x, p.z]) < 0.35,
            let y = layout.floor(q.x, q.y, below: p.y + 0.1), abs(y - p.y) < 0.1
        else { return nil }
        return Landing(at: [q.x, y, q.y], isSeat: false)
    }

    /// 初めの場所と向き: 屋根の下で、まわりがいちばん開けた所。いちばん遠くまで見えるほうを向く（ラジアン。0 = -Z、増えると左）。
    public static func start(in layout: Layout, _ light: Light) -> (at: SIMD3<Float>, yaw: Float)? {
        let low = light.low, high = light.low + SIMD3<Float>(light.size) * light.step
        let gap = max(0.4, ((high.x - low.x) * (high.z - low.z) / 900).squareRoot())
        var best: (score: Float, at: SIMD3<Float>, yaw: Float)?
        for x in stride(from: low.x + gap / 2, to: high.x, by: gap) {
            for z in stride(from: low.z + gap / 2, to: high.z, by: gap) {
                guard let y = (0..<6).lazy.compactMap({ i -> Float? in
                    let top = low.y + 0.6 + 1.2 * Float(i)
                    guard let y = layout.fixed.floor(x, z, below: top), y >= top - 1.2, layout.floor(x, z, below: y + 0.5) ?? y <= y + 0.05 else { return nil }
                    return layout.fixed.ray([x, y + 0.02, z], [0, 1, 0], limit: 1.9) == nil ? y : nil
                }).first else { continue }
                guard let free = layout.pushed([x, z], radius: girth, y + 0.28...y + 1.65), simd_distance(free, [x, z]) < 1e-3 else { continue }
                let ways = (0..<16).map { i -> SIMD3<Float> in let a = Float(i) * .pi / 8; return [-sin(a), 0, -cos(a)] }
                // 台や棚の上でない、広い床か
                let flat = ways.count { d in abs((layout.fixed.floor(x + 0.4 * d.x, z + 0.4 * d.z, below: y + 0.1) ?? -9) - y) < 0.06 }
                guard flat >= 13, y - (ground(around: [x, y, z], in: layout) ?? y) < 0.03 else { continue }
                let sight = ways.map { layout.ray([x, y + 1.2, z], $0, limit: 12)?.distance ?? 12 }
                let roof = layout.fixed.ray([x, y + 0.02, z], [0, 1, 0], limit: 30) != nil
                let score = (roof ? 100 : 0) + Float(sight.count { $0 < 12 }) * 3 + min(0.8, sight.min()!) * 10 + sight.reduce(0) { $0 + min($1, 6) * min($1, 6) } / 16
                if score > best?.score ?? -1 {
                    best = (score, [x, y, z], Float(sight.firstIndex(of: sight.max()!)!) * .pi / 8)
                }
            }
        }
        return best.map { ($0.at, $0.yaw) }
    }
}
