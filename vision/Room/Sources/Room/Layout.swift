import Foundation
import simd

/// 床に立てた物の置き方: 底の中心と、縦の軸のまわりの角度（ラジアン）。
public struct Spot: Sendable, Codable, Equatable {
    public var at: SIMD3<Float>
    public var angle: Float

    public init(at: SIMD3<Float>, angle: Float = 0) { (self.at, self.angle) = (at, angle) }

    private func turned(_ v: SIMD3<Float>, _ a: Float) -> SIMD3<Float> { [cos(a) * v.x + sin(a) * v.z, v.y, cos(a) * v.z - sin(a) * v.x] }
    public func world(_ p: SIMD3<Float>) -> SIMD3<Float> { at + turned(p, angle) }
    public func local(_ p: SIMD3<Float>) -> SIMD3<Float> { turned(p - at, -angle) }
    func localDirection(_ v: SIMD3<Float>) -> SIMD3<Float> { turned(v, -angle) }
}

/// 家具の配置。壁と造り付けの家具で止まり、台の上の物は台といっしょに動く（`walk/web/layout.js` と同じ決まり）。
public struct Layout: Sendable {
    /// この差までの高さは同じ面とみなす（ラグの厚みなど）
    private static let step: Float = 0.03

    struct Piece: Sendable {
        var solid: Solid, base: [SIMD2<Float>], height: Float
        /// 花瓶のような、台の上にも載せられる小さな物
        var isSmall: Bool
    }

    public let fixed: Solid
    let pieces: [Piece]
    let first: [Spot]
    public private(set) var spots: [Spot]

    public init(_ room: Room) {
        fixed = Solid(room.fixed)
        pieces = room.furniture.map { f in
            let size = f.shape.box.size
            return Piece(
                solid: Solid(f.shape), base: hull(f.shape.positions.map { [$0.x, $0.z] }), height: size.y, isSmall: max(size.x, size.z) < 0.45 && size.y < 0.7)
        }
        first = room.furniture.map { Spot(at: $0.at) }
        spots = first
    }

    public mutating func reset() { spots = first }
    public var isChanged: Bool { spots != first }

    /// 覚えておいた配置に戻す。家具の数が違えば使わない。
    public mutating func restore(_ saved: [Spot]) {
        let good = saved.count == spots.count && saved.allSatisfy { $0.angle.isFinite && $0.at.x.isFinite && $0.at.y.isFinite && $0.at.z.isFinite }
        if good { spots = saved }
    }

    /// 点の真下の面の高さ（部屋と家具）。
    public func floor(_ x: Float, _ z: Float, below top: Float, without skip: [Int] = []) -> Float? {
        var best = fixed.floor(x, z, below: top)
        for i in spots.indices where !skip.contains(i) {
            let p = spots[i].local([x, top, z])
            if let y = pieces[i].solid.floor(p.x, p.z, below: p.y) { best = max(best ?? -.infinity, y + spots[i].at.y) }
        }
        return best
    }

    /// 半直線の先の、部屋か家具。
    public func ray(_ o: SIMD3<Float>, _ d: SIMD3<Float>, limit: Float) -> Solid.Hit? {
        var best = fixed.ray(o, d, limit: limit)
        for i in spots.indices {
            if let hit = pieces[i].solid.ray(spots[i].local(o), spots[i].localDirection(d), limit: best?.distance ?? limit) { best = hit }
        }
        return best
    }

    /// 人の体を、部屋と家具から押し出した場所。離しきれなければ nil。
    func pushed(_ at: SIMD2<Float>, radius: Float, _ heights: ClosedRange<Float>) -> SIMD2<Float>? {
        var p = at
        for _ in 0..<6 {
            let from = p
            p = fixed.pushed(p, radius: radius, heights)
            for i in spots.indices {
                let s = spots[i], q = s.local([p.x, 0, p.y])
                let r = pieces[i].solid.pushed([q.x, q.z], radius: radius, heights.lowerBound - s.at.y...heights.upperBound - s.at.y)
                if r != [q.x, q.z] { let w = s.world([r.x, 0, r.y]); p = [w.x, w.z] }
            }
            if simd_distance(p, from) < 1e-4 { return p }
        }
        return nil
    }

    private func base(_ i: Int, _ s: Spot, inset: Float = 0) -> [SIMD2<Float>] {
        pieces[i].base.map { b in
            let k = max(0, 1 - inset / max(1e-6, simd_length(b))), p = s.world([b.x * k, 0, b.y * k])
            return [p.x, p.z]
        }
    }

    /// `i` と、その上に載っている家具（さらにその上の物も）。
    public func riders(_ i: Int) -> [Int] {
        var out = [i], next = 0
        while next < out.count {
            let under = out[next]
            next += 1
            for o in spots.indices where !out.contains(o) && spots[o].at.y >= spots[under].at.y + 0.02 {
                let p = spots[under].local(spots[o].at + [0, Self.step, 0])
                if let y = pieces[under].solid.floor(p.x, p.z, below: p.y), abs(y + spots[under].at.y - spots[o].at.y) < Self.step { out.append(o) }
            }
        }
        return out
    }

    /// 壁や造り付けの家具から押し出す。離しきれなければ false。
    private func clear(_ i: Int, _ s: inout Spot) -> Bool {
        let low = s.at.y + 0.06, high = s.at.y + min(pieces[i].height, 2.2) - 0.03
        if high <= low { return true }  // ラグのような薄い物
        for _ in 0..<8 {
            let (by, deep) = fixed.push(base(i, s, inset: 0.001), low...high)
            if deep < 0.002 { return true }
            s.at += [by.x, 0, by.y]
        }
        return fixed.push(base(i, s, inset: 0.001), low...high).deep < 0.02
    }

    /// 底の点のうち、高さ `y` の面に載っている割合と、その高さ。
    private func support(_ i: Int, _ s: Spot, _ y: Float, without skip: [Int]) -> (share: Float, high: Float?) {
        let points = base(i, s, inset: 0.05) + [[s.at.x, s.at.z]]
        let on = points.compactMap { floor($0.x, $0.y, below: y + Self.step, without: skip) }.filter { abs($0 - y) <= Self.step }
        return (Float(on.count) / Float(points.count), on.max())
    }

    /// 家具を、水平の場所と角度を目指して動かす。置けなければ動かさない。戻り値は、動いた家具。
    ///
    /// `group` は、つかんだときの `riders`。
    @discardableResult
    public mutating func move(_ i: Int, to goal: SIMD2<Float>, angle: Float, group: [Int]) -> [Int] {
        let old = spots[i]
        var next = Spot(at: [goal.x, old.at.y, goal.y], angle: angle)
        // 小さな物は、台の上にも載る。ほかは、今の高さから下の床に置く
        let under = fixed.floor(goal.x, goal.y, below: old.at.y + Self.step) ?? old.at.y
        let top = pieces[i].isSmall ? under + 1.15 : old.at.y + Self.step
        guard var level = floor(goal.x, goal.y, below: top, without: group) else { return [] }
        if support(i, next, level, without: group).share < 0.7 {
            level = floor(goal.x, goal.y, below: min(level, old.at.y) + Self.step, without: group) ?? level
        }
        next.at.y = level
        guard clear(i, &next) else { return [] }
        // 押し出されて、床の無い所や段の下へ出たら置かない
        guard let high = support(i, next, level, without: group).high else { return [] }
        next.at.y = high
        for o in group {
            let p = next.world(old.local(spots[o].at))
            spots[o] = Spot(at: p, angle: spots[o].angle + next.angle - old.angle)
        }
        return group
    }
}
