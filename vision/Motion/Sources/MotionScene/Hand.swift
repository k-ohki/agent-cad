import simd

public enum Side: Sendable, Hashable, CaseIterable { case left, right }

/// 何かを動かしている手。同じ動作の間は同じ値にする。`side` は、分かれば左右。片方の手が、違う動作で 2 つのものを持つことは無い。
public struct Hand: Hashable {
    let id: AnyHashable
    let side: Side?

    public init(_ id: AnyHashable, side: Side? = nil) { (self.id, self.side) = (id, side) }
}

/// 関節から見た手の形（部屋の座標、m）。
public struct HandPose: Sendable {
    /// 指先
    public var thumb: SIMD3<Float>, index: SIMD3<Float>, middle: SIMD3<Float>
    /// 手首の向き
    public var turn: simd_quatf

    public init(thumb: SIMD3<Float>, index: SIMD3<Float>, middle: SIMD3<Float>, turn: simd_quatf) {
        (self.thumb, self.index, self.middle, self.turn) = (thumb, index, middle, turn)
    }

    var tips: [SIMD3<Float>] { [thumb, index, middle] }
}

/// 親指とほかの指の間に物を挟んで閉じたら、つかむ。開いたら、離す。
///
/// 物に触った感じは無いので、指が物の表面で止まるとは限らない。すき間の大きさそのものでなく、閉じ始めてからの変わり方で決める。
struct Grasp {
    /// これだけ閉じたらつかみ、いちばん閉じた所からこれだけ開いたら離す（m）
    static let closing: Float = 0.012, opening: Float = 0.025

    private(set) var isHolding = false
    /// つかむ前は、物を挟んでからいちばん開いたすき間。つかんだあとは、いちばん閉じたすき間
    private var extreme: Float = 0

    /// `gap` は指のすき間、`isAround` は間に物があるか。つかんだ・離したときに true。
    mutating func update(gap: Float, isAround: Bool) -> Bool {
        if isHolding {
            extreme = min(extreme, gap)
            guard gap > extreme + Self.opening else { return false }
            (isHolding, extreme) = (false, gap)
            return true
        }
        extreme = isAround ? max(extreme, gap) : gap
        guard isAround, gap < extreme - Self.closing else { return false }
        (isHolding, extreme) = (true, gap)
        return true
    }
}

/// 指で押すボタンの、押していないときの表面（m、モデルの座標）。
struct Key {
    /// 触れたとみなす、指先の関節から皮膚まで
    static let skin: Float = 0.007
    /// 押したとみなす深さ
    static let deep: Float = 0.002
    /// 押している間の余裕: 横のずれと、突き抜けてよい深さ。台を突き抜けても、押したままにする
    static let slip: Float = 0.015, through: Float = 0.12

    /// 押し込む向きと、それに直角な 2 つ
    private let axes: simd_float3x3
    /// `axes` で測った範囲
    private let low: SIMD3<Float>, high: SIMD3<Float>

    /// `points` は形の頂点。
    init(points: [SIMD3<Float>], into way: SIMD3<Float>) {
        let side = simd_normalize(simd_cross(way, abs(way.x) < 0.7 ? [1, 0, 0] : [0, 1, 0]))
        axes = simd_float3x3(rows: [way, side, simd_cross(way, side)])
        let measured = points.map { [axes] in axes * $0 }
        low = measured.reduce(SIMD3(repeating: .infinity), simd_min)
        high = measured.reduce(SIMD3(repeating: -.infinity), simd_max)
    }

    enum Contact { case away, above, pressed }

    /// 指先 `tip`（ボタンの載っている相手から見た座標）のいる所。
    func contact(_ tip: SIMD3<Float>, wasPressed: Bool) -> Contact {
        let p = axes * tip, slip = wasPressed ? Self.slip : 0, depth = p.x + Self.skin - low.x
        guard p.y > low.y - slip, p.y < high.y + slip, p.z > low.z - slip, p.z < high.z + slip, depth < Self.through else { return .away }
        return depth > (wasPressed ? 0 : Self.deep) ? .pressed : .above
    }
}
