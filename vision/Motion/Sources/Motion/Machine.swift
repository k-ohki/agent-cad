import Foundation
import simd

/// 今の状態（開き具合・ボタンの入切・手順の進み）と、つまむ・押す・時間が進むときの変わり方。
///
/// 力の上限の付いた動き（`force`）だけは、位置を決めるのがこの外の物理になる: 物理は、毎回 `torque(of:)` の力を掛け、
/// 動いた結果を `observe` で返す。
/// 座標はすべて `MotionFile` と同じ（mm、上が +Y）。表示する側は、`transform(of:)` を部品に掛け、`isLit` で光らせるだけでよい。
public struct Machine: Sendable {
    public let file: MotionFile
    private let joints: [String: Joint]
    private let jointOfPart: [String: String]

    private var values: [String: Double]
    private var goals: [String: Double] = [:]
    /// ひとりでに動いているものの、今の速さ（向き付き）
    private var rates: [String: Double] = [:]
    private var latched: Set<String> = []
    private var pressed: Set<String> = []
    private var grabs: [String: Grab] = [:]
    /// 力で動くものの行き先と、今の速さ（1 秒あたり）、止まってからの秒数。
    private var drives: [String: Drive] = [:]
    /// 手順の何番目か（0 から）と、そこに来てからのこと。
    private var at = 0
    private var stage = Stage.arrived
    /// 入れたコインのうち、まだ使っていない数
    public private(set) var credits = 0

    /// ひとりでに動く速さ: 範囲の端から端までの秒数。
    static let openingTime = 0.8
    static let buttonTime = 0.08
    /// 動き出しと止まり際に、速さを変えるのにかける秒数。急に動くと、つかんだ物を落とす。
    static let ramp = 0.25
    /// この割合より閉じた所で手を離すと、最後まで閉まる（マグネットのパッキンの代わり）。
    static let closingPart = 0.06

    /// 力で動くものは、行き先のこの手前（度）から力を弱める。広く取ると、向かい合う爪が、つかんだ物を真ん中へ戻す。
    public static let easing = 20.0
    /// 着いたか、物に当たって止まったとみなす速さ（1 秒あたり）と、その秒数。
    static let still = 3.0, stillTime = 0.25
    /// クレジットの上限。表示は 2 桁
    public static let mostCredits = 99

    private enum Stage {
        case arrived, holding, moving
        case waiting(Double)
    }

    private struct Drive {
        var goal = 0.0, rate = 0.0, rest = 0.0
    }

    private struct Grab {
        var last: SIMD3<Double>  // 前の手の位置（載っている相手から見た座標）
        var value: Double  // 範囲で止めていない値。行きすぎた手が戻るまで、扉は端で待つ
    }

    public init(_ file: MotionFile) {
        self.file = file
        joints = Dictionary(uniqueKeysWithValues: file.joints.map { ($0.id, $0) })
        jointOfPart = Dictionary(uniqueKeysWithValues: file.joints.flatMap { j in j.parts.map { ($0, j.id) } })
        values = joints.mapValues { _ in 0 }
        drives = joints.filter { $0.value.force != nil }.mapValues { _ in Drive() }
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
        light.when.button.map(isOn) ?? light.when.turn.map { $0 == awaited } ?? light.when.open.map(isOpen) ?? false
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
    public var isMoving: Bool { !goals.isEmpty || !drives.isEmpty || (file.steps?.isEmpty == false && awaited == nil) }

    private var step: Step? { file.steps.flatMap { $0.isEmpty ? nil : $0[at] } }

    /// 手順が押されるのを待っているボタン。
    public var awaited: String? {
        guard case .arrived = stage else { return nil }
        if case .coin = step, credits > 0 { return nil }
        return step?.button
    }

    /// 押し続けて使うボタンか。
    public func isHeld(_ button: String) -> Bool {
        file.steps?.contains { if case .hold(button, _) = $0 { true } else { false } } ?? false
    }

    /// 手でつまんで動かせるか。力で動くものと、手順が動かすものは動かせない。
    public func isManual(_ id: String) -> Bool {
        joints[id].map { $0.kind != .button && $0.force == nil && !isAutomatic(id) } ?? false
    }

    private func isAutomatic(_ id: String) -> Bool {
        file.steps?.contains {
            switch $0 {
            case .hold(_, let joint): joint == id
            case .move(let to): to[id] != nil
            case .press, .wait, .coin: false
            }
        } ?? false
    }

    // MARK: 力で動くもの

    /// 載っている相手の動き。力で動くものの、回る軸がある所。
    public func base(of id: String) -> simd_double4x4 { chain(joints[id]?.on) }

    /// 今掛ける力（N·mm。値の増える向きが正）。モーターと同じで、止まっているときに最大（`force`）、`topSpeed` で 0 になる。
    public func torque(of id: String) -> Double {
        guard let joint = joints[id], let force = joint.force, let drive = drives[id] else { return 0 }
        let pull = ((drive.goal - value(id)) / Self.easing).clamped(-1, 1)
        return force * (pull - drive.rate / joint.topSpeed).clamped(-1, 1)
    }

    /// 物理で動いた結果の値。`seconds` は、前の結果からの時間。
    public mutating func observe(_ id: String, value new: Double, after seconds: Double) {
        guard var drive = drives[id], seconds > 0 else { return }
        drive.rate = (new - value(id)) / seconds
        drive.rest = abs(drive.rate) < Self.still ? drive.rest + seconds : 0
        drives[id] = drive
        values[id] = new
    }

    // MARK: 扉・引き出し

    /// 手の位置 `point` でつまむ。
    public mutating func grab(_ id: String, at point: SIMD3<Double>) {
        guard let joint = joints[id], isManual(id) else { return }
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
        if drives[id] != nil {
            drives[id]?.goal = value.clamped(joint)
            drives[id]?.rest = 0
        } else {
            goals[id] = value.clamped(joint)
        }
    }

    /// 決まった開き具合に、すぐ合わせる。
    public mutating func set(_ id: String, to value: Double) {
        guard let joint = joints[id], isManual(id) else { return }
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
        if isCoin(id) {
            credits = Swift.min(credits + 1, Self.mostCredits)
        } else if awaited == id {
            begin()
        }
    }

    public mutating func unpress(_ id: String) {
        guard pressed.remove(id) != nil else { return }
        goals[id] = 0
    }

    // MARK: 手順

    /// コインを入れるボタンか。
    private func isCoin(_ button: String) -> Bool {
        file.steps?.contains { if case .coin(button, _) = $0 { true } else { false } } ?? false
    }

    /// コインで動くものか。
    public var takesCoins: Bool { file.steps?.contains { if case .coin = $0 { true } else { false } } ?? false }

    /// 今の手順を始める。
    private mutating func begin() {
        switch step {
        case .hold(_, let joint):
            move(joint, to: joints[joint]?.max ?? 0)
            stage = .holding
        case .move(let to):
            to.forEach { move($0.key, to: $0.value) }
            stage = .moving
        case .wait(let seconds): stage = .waiting(seconds)
        case .press: next()
        case .coin, nil: break
        }
    }

    private mutating func next() {
        at = (at + 1) % (file.steps?.count ?? 1)
        stage = .arrived
    }

    private mutating func proceed(_ seconds: Double) {
        switch (stage, step) {
        case (.arrived, .coin) where credits > 0:
            credits -= 1
            next()
        case (.arrived, let step?) where step.button == nil: begin()
        case (.holding, .hold(let button, let joint)):
            if pressed.contains(button), goals[joint] != nil { return }
            goals[joint] = nil
            next()
        case (.moving, .move(let to)):
            if to.keys.allSatisfy({ goals[$0] == nil && drives[$0]?.rest ?? .infinity >= Self.stillTime }) { next() }
        case (.waiting(let left), _):
            stage = .waiting(left - seconds)
            if left <= seconds { next() }
        default: break
        }
    }

    // MARK: 時間

    /// `seconds` だけ進める。
    public mutating func step(_ seconds: Double) {
        proceed(seconds)
        rates = rates.filter { goals[$0.key] != nil }
        for (id, goal) in goals {
            guard let joint = joints[id] else { continue }
            let rest = goal - value(id), way = rest < 0 ? -1.0 : 1.0
            var speed = joint.topSpeed
            if joint.kind != .button {
                let gain = speed / Self.ramp
                let now = Swift.max(0, way * (rates[id] ?? 0)) + gain * seconds
                speed = Swift.min(speed, now, (2 * gain * abs(rest)).squareRoot())
            }
            if abs(rest) <= speed * seconds {
                values[id] = goal
                goals[id] = nil
            } else {
                values[id] = value(id) + way * speed * seconds
                rates[id] = way * speed
            }
        }
    }

    /// 全部を書き出したときの状態に戻す。
    public mutating func reset() { self = Machine(file) }

    /// 今の状態で、手順が何番目か（1 から）。手順が無ければ nil。
    public var stepNumber: Int? { step == nil ? nil : at + 1 }
}

extension Joint {
    /// ひとりでに動く速さ（1 秒に進む量）。
    public var topSpeed: Double {
        speed ?? (max - min) / (kind == .button ? Machine.buttonTime : Machine.openingTime)
    }
}

extension Double {
    fileprivate func clamped(_ low: Double, _ high: Double) -> Double { Swift.min(Swift.max(self, low), high) }
    fileprivate func clamped(_ joint: Joint) -> Double { clamped(joint.min, joint.max) }
}
