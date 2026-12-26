import Foundation
import simd

/// 今の状態（開き具合・ボタンの入切）と、つまむ・押す・時間が進むときの変わり方。
/// 座標はすべて `MotionFile` と同じ（mm、上が +Y）。表示する側は、`transform(of:)` を部品に掛け、`isLit` で光らせるだけでよい。
public struct Machine: Sendable {
    public let file: MotionFile
    private let joints: [String: Joint]
    private let jointOfPart: [String: String]

    private var values: [String: Double]
    private var goals: [String: Double] = [:]
    private var latched: Set<String> = []
    private var pressed: Set<String> = []
    private var grabs: [String: Grab] = [:]

    /// ひとりでに動く速さ: 範囲の端から端までの秒数。
    static let openingTime = 0.8
    static let buttonTime = 0.08
    /// この割合より閉じた所で手を離すと、最後まで閉まる（マグネットのパッキンの代わり）。
    static let closingPart = 0.06

    private struct Grab {
        var last: SIMD3<Double>  // 前の手の位置（載っている相手から見た座標）
        var value: Double  // 範囲で止めていない値。行きすぎた手が戻るまで、扉は端で待つ
    }

    public init(_ file: MotionFile) {
        self.file = file
        joints = Dictionary(uniqueKeysWithValues: file.joints.map { ($0.id, $0) })
        jointOfPart = Dictionary(uniqueKeysWithValues: file.joints.flatMap { j in j.parts.map { ($0, j.id) } })
        values = joints.mapValues { _ in 0 }
    }

    // MARK: 今の状態

    public func joint(of part: String) -> Joint? { jointOfPart[part].flatMap { joints[$0] } }

    public func value(_ id: String) -> Double { values[id] ?? 0 }

    public func isOn(_ button: String) -> Bool {
        joints[button]?.latching == true ? latched.contains(button) : pressed.contains(button)
    }

    public func isOpen(_ id: String) -> Bool {
        guard let joint = joints[id] else { return false }
        return abs(value(id)) > 1e-6 * joint.max
    }

    public func isLit(_ light: Light) -> Bool {
        light.when.button.map(isOn) ?? light.when.open.map(isOpen) ?? false
    }

    /// 部品に掛ける動き。動かない部品は単位行列。
    public func transform(of part: String) -> simd_double4x4 {
        jointOfPart[part].map(chain) ?? matrix_identity_double4x4
    }

    /// 載っている相手から順に、`id` までの動きを掛けたもの。
    private func chain(_ id: String?) -> simd_double4x4 {
        guard let id, let joint = joints[id] else { return matrix_identity_double4x4 }
        return chain(joint.on) * joint.transform(value(id))
    }

    /// まだ動いているか（表示を続ける必要があるか）。
    public var isMoving: Bool { !goals.isEmpty }

    // MARK: 扉・引き出し

    /// 手の位置 `point` でつまむ。
    public mutating func grab(_ id: String, at point: SIMD3<Double>) {
        guard let joint = joints[id], joint.kind != .button else { return }
        goals[id] = nil
        grabs[id] = Grab(last: chain(joint.on).inverse.point(point), value: value(id))
    }

    /// つまんだまま、手を `point` へ動かす。手の動きのうち、軸のまわりの角度・軸に沿った長さだけが効く。
    public mutating func drag(_ id: String, to point: SIMD3<Double>) {
        guard let joint = joints[id], var grab = grabs[id] else { return }
        let hand = chain(joint.on).inverse.point(point)
        switch joint.kind {
        case .hinge:
            guard let turn = turn(joint, from: grab.last, to: hand) else { return }
            grab.value += turn
        case .slide:
            grab.value += simd_dot(hand - grab.last, joint.direction)
        case .button:
            return
        }
        grab.last = hand
        grabs[id] = grab
        values[id] = grab.value.clamped(joint)
    }

    /// 前の位置からの角度（度）。毎回の差を足すので、180° を越えて回しても飛ばない。軸の近くでは角度が決まらないので nil。
    private func turn(_ joint: Joint, from: SIMD3<Double>, to: SIMD3<Double>) -> Double? {
        let axis = joint.direction, pivot = joint.origin ?? .zero
        func arm(_ p: SIMD3<Double>) -> SIMD3<Double> { (p - pivot) - simd_dot(p - pivot, axis) * axis }
        let a = arm(from), b = arm(to)
        guard simd_length(a) > 1, simd_length(b) > 1 else { return nil }
        return atan2(simd_dot(simd_cross(a, b), axis), simd_dot(a, b)) * 180 / .pi
    }

    public mutating func release(_ id: String) {
        guard let joint = joints[id], grabs.removeValue(forKey: id) != nil else { return }
        if joint.min == 0, value(id) > 0, value(id) < joint.max * Self.closingPart { goals[id] = 0 }
    }

    /// 決まった開き具合まで、ひとりでに動かす。
    public mutating func move(_ id: String, to value: Double) {
        guard let joint = joints[id], joint.kind != .button else { return }
        grabs[id] = nil
        goals[id] = value.clamped(joint)
    }

    /// 決まった開き具合に、すぐ合わせる。
    public mutating func set(_ id: String, to value: Double) {
        guard let joint = joints[id], joint.kind != .button else { return }
        (grabs[id], goals[id]) = (nil, nil)
        values[id] = value.clamped(joint)
    }

    // MARK: ボタン

    public mutating func press(_ id: String) {
        guard let joint = joints[id], joint.kind == .button, pressed.insert(id).inserted else { return }
        goals[id] = joint.max
        if joint.latching == true, latched.remove(id) == nil { latched.insert(id) }
        for action in file.actions where action.button == id {
            guard let target = joints[action.joint] else { continue }
            // 動いている途中なら、向かっている先と反対へ
            let opening = goals[target.id].map { $0 != 0 } ?? isOpen(target.id)
            move(target.id, to: opening ? 0 : target.max)
        }
    }

    public mutating func unpress(_ id: String) {
        guard pressed.remove(id) != nil else { return }
        goals[id] = 0
    }

    // MARK: 時間

    /// `seconds` だけ進める。
    public mutating func step(_ seconds: Double) {
        for (id, goal) in goals {
            guard let joint = joints[id] else { continue }
            let time = joint.kind == .button ? Self.buttonTime : Self.openingTime
            let reach = (joint.max - joint.min) / time * seconds
            let rest = goal - value(id)
            if abs(rest) <= reach {
                values[id] = goal
                goals[id] = nil
            } else {
                values[id] = value(id) + (rest > 0 ? reach : -reach)
            }
        }
    }

    /// 全部を書き出したときの状態に戻す。
    public mutating func reset() { self = Machine(file) }
}

extension Double {
    fileprivate func clamped(_ joint: Joint) -> Double { Swift.min(Swift.max(self, joint.min), joint.max) }
}
