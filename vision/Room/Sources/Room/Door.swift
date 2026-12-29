import simd

/// 開け閉めできる板（ドア・引き戸・ふすま・掃き出し窓）。見分け方と開く向きは、`walk/web/room.js`・`walk.js` と同じ。
public struct Door: Sendable {
    public var name: String
    /// 横に滑る。違えば回る
    public var slides: Bool
    public var shape: Shape
    public var box: Box
    /// 厚さの向きと、幅の向き（0 = x、2 = z）
    var thin: Int, wide: Int
    /// 取っ手の反対側が回る軸。true なら、幅の大きいほうの端
    var hingeIsHigh: Bool

    /// 開いたときの動き。
    public enum Motion: Sendable, Equatable {
        case slide(SIMD3<Float>)
        /// `axis` を通る縦の軸のまわりに回る（ラジアン）
        case turn(axis: SIMD3<Float>, angle: Float)
    }

    /// 開き戸は `eye` にいる人から離れる向き、引き戸は邪魔な物の少ないほうへ開く。
    public func motion(from eye: SIMD3<Float>, in solid: Solid) -> Motion {
        let mid = box.center[thin]
        if slides {
            let width = box.size[wide]
            func room(_ side: Float) -> Float {
                var o = box.center, d = SIMD3<Float>.zero
                o[wide] = side > 0 ? box.high[wide] + 0.01 : box.low[wide] - 0.01
                d[wide] = side
                return solid.ray(o, d, limit: width)?.distance ?? width
            }
            var by = SIMD3<Float>.zero
            by[wide] = (room(1) >= room(-1) ? 1 : -1) * width * 0.94
            return .slide(by)
        }
        var axis = SIMD3<Float>.zero
        axis[thin] = mid
        axis[wide] = hingeIsHigh ? box.high[wide] : box.low[wide]
        let s: Float = (eye[thin] > mid ? -1 : 1) * (hingeIsHigh ? -1 : 1)
        return .turn(axis: axis, angle: 1.5 * (thin == 0 ? s : -s))
    }

    /// 人が通れる大きさの、薄く立った板: その厚さと幅の向き。
    private static func panel(_ b: Box) -> (thin: Int, wide: Int)? {
        let s = b.size, thin = s.x < s.z ? 0 : 2, wide = 2 - thin
        return s.y > 1.6 && s.y < 3 && s[thin] < 0.09 && s[wide] > 0.45 && s[wide] < 1.5 ? (thin, wide) : nil
    }

    /// 部屋の形からドアを抜き出す。
    static func take(from whole: Shape, _ groups: [(name: String, triangles: Range<Int>)]) -> ([Door], Shape) {
        struct Piece { var name: String, triangles: [Int], box: Box, panel: (thin: Int, wide: Int)? }
        let pieces = groups.flatMap { g in
            let shape = whole.subset(g.triangles), isDoor = g.name.matches(#"(ドア|扉|戸|ふすま|襖|障子|door)\s*\d*$"#)
            return shape.islands().map { list in
                let box = shape.subset(list).box
                return Piece(name: g.name, triangles: list.map { $0 + g.triangles.lowerBound }, box: box, panel: isDoor ? panel(box) : nil)
            }
        }
        var doors: [Door] = [], taken = Set<Int>()
        for leaf in pieces {
            guard let at = leaf.panel else { continue }
            // 板の中と表に付いた物（ガラス・取っ手・溝）は、いっしょに動く
            var slack = SIMD3<Float>(repeating: 0.004)
            slack[at.thin] = 0.09
            let low = leaf.box.low - slack, high = leaf.box.high + slack
            let own = pieces.filter { $0.panel == nil && all($0.box.low .> low) && all($0.box.high .< high) }
            let list = (leaf.triangles + own.flatMap(\.triangles)).filter { taken.insert($0).inserted }
            guard !list.isEmpty else { continue }
            let handle = own.first { $0.name.matches("取っ手|引き手|ノブ|handle|knob") }
            doors.append(
                Door(
                    name: leaf.name, slides: leaf.name.matches("引き?戸|ふすま|襖|障子|スライド|slid"), shape: whole.subset(list), box: leaf.box,
                    thin: at.thin, wide: at.wide, hingeIsHigh: handle.map { $0.box.center[at.wide] < leaf.box.center[at.wide] } ?? false))
        }
        return (doors, taken.isEmpty ? whole : whole.subset((0..<whole.triangleCount).lazy.filter { !taken.contains($0) }))
    }
}
