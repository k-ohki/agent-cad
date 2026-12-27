import Foundation
import simd

/// `motion.json` の中身（AgentCAD の `cadscene.rs` が書く）。書き方は vision/README.md。
/// 座標は AgentCAD のアセンブリと同じ（mm、上が +Y）で、部品が書き出したときの位置にある状態を値 0 とする。
public struct MotionFile: Codable, Sendable, Equatable {
    public static let currentFormat = "agentcad.motion/1"

    public var format: String
    public var name: String
    public var joints: [Joint]
    public var lights: [Light]
    public var actions: [Action]
    /// 手順（無ければ、扉やボタンを自由に動かすだけ）
    public var steps: [Step]?
    /// 自由に動く部品（無ければ、物理は使わない）
    public var bodies: [Body]?

    public init(
        name: String, joints: [Joint], lights: [Light] = [], actions: [Action] = [], steps: [Step]? = nil, bodies: [Body]? = nil
    ) {
        self.format = Self.currentFormat
        self.name = name
        self.joints = joints
        self.lights = lights
        self.actions = actions
        self.steps = steps
        self.bodies = bodies
    }

    /// 読んで、決まりに合うことを確かめる。`parts` はモデルにある部品の名前。
    public static func read(_ data: Data, parts: Set<String>) throws -> MotionFile {
        let file: MotionFile
        do {
            file = try JSONDecoder().decode(MotionFile.self, from: data)
        } catch let error as DecodingError {
            throw MotionError("motion.json を読めません: \(describe(error))")
        }
        try file.check(parts: parts)
        return file
    }
}

/// 動く所 1 つ。`parts` がいっしょに動く。`on` は載っている相手（扉に付いたボタンなら、その扉）。
public struct Joint: Codable, Sendable, Equatable, Identifiable {
    public enum Kind: String, Codable, Sendable {
        /// 軸のまわりに回る。値は度
        case hinge
        /// 軸の向きに滑る。値は mm
        case slide
        /// 軸の向きに `max` まで押し込める。離すと戻る。値は mm
        case button
    }

    public var id: String
    public var name: String
    public var kind: Kind
    public var parts: [String]
    public var on: String?
    /// 回転軸の通る点。`hinge` だけが使う
    public var origin: SIMD3<Double>?
    /// 値が増える向き。長さは問わない。回転は右ねじの向き
    public var axis: SIMD3<Double>
    public var min: Double
    public var max: Double
    /// ひとりでに動く速さ（1 秒に進む量）。無ければ、端から端まで決まった時間で動く
    public var speed: Double?
    /// 押しつける力の上限（N·mm。`hinge` だけ）。付いていれば、部品は力で動き、物に当たると止まる
    public var force: Double?
    /// `button` だけ。true なら、押すたびに入・切が替わる
    public var latching: Bool?

    public init(
        id: String, name: String, kind: Kind, parts: [String], on: String? = nil, origin: SIMD3<Double>? = nil,
        axis: SIMD3<Double>, min: Double = 0, max: Double, speed: Double? = nil, force: Double? = nil, latching: Bool? = nil
    ) {
        (self.id, self.name, self.kind, self.parts, self.on) = (id, name, kind, parts, on)
        (self.origin, self.axis, self.min, self.max, self.latching) = (origin, axis, min, max, latching)
        (self.speed, self.force) = (speed, force)
    }

    public var direction: SIMD3<Double> { simd_normalize(axis) }

    /// ちょうど −180〜180° なら、両端が同じ姿勢なので、止まらずに回り続ける（車輪・歯車）
    var isEndless: Bool { kind == .hinge && min == -180 && max == 180 }

    /// 自分だけの動き（載っている相手の動きは含まない）。
    func transform(_ value: Double) -> simd_double4x4 {
        switch kind {
        case .hinge:
            let turn = simd_double4x4(simd_quatd(angle: value * .pi / 180, axis: direction))
            let pivot = origin ?? .zero
            return .shift(pivot) * turn * .shift(-pivot)
        case .slide, .button:
            return .shift(direction * value)
        }
    }
}

/// 光る部品。`when` のとき、その色で光る。
public struct Light: Codable, Sendable, Equatable {
    public var part: String
    /// "#rrggbb"
    public var color: String
    public var when: Condition

    public init(part: String, color: String, when: Condition) {
        (self.part, self.color, self.when) = (part, color, when)
    }
}

/// `button` が入っている（押すたびに替わるボタンなら入、そうでなければ押している間）か、
/// `turn` のボタンを手順が待っているか、`open` が開いている（0 から動いている）。どれか 1 つを書く。
public struct Condition: Codable, Sendable, Equatable {
    public var button: String?
    public var turn: String?
    public var open: String?

    public init(button: String? = nil, turn: String? = nil, open: String? = nil) {
        (self.button, self.turn, self.open) = (button, turn, open)
    }
}

/// ボタンを押すと、`joint` が開いていれば 0 に閉じ、閉じていれば `max` まで開く。
public struct Action: Codable, Sendable, Equatable {
    public var button: String
    public var joint: String

    public init(button: String, joint: String) {
        (self.button, self.joint) = (button, joint)
    }
}

/// 手順の 1 つ。上から順に進み、最後まで行くと初めに戻る。`{"do": "press", "button": …}` のように書く。
public enum Step: Codable, Sendable, Equatable {
    /// ボタンが押されるのを待つ
    case press(button: String)
    /// ボタンが押されるのを待ち、押している間だけ `max` へ動かす。離すか、端に着くと次へ
    case hold(button: String, joint: String)
    /// 同時に動かし、全部が着くまで待つ
    case move([String: Double])
    /// 決まった時間だけ待つ
    case wait(Double)
    /// クレジット（入れたコインの数）が 1 以上になるのを待ち、1 つ使って次へ。`button` はコインを入れるボタンで、いつ押しても
    /// クレジットが増える。`display` に残りの数を映す
    case coin(button: String, display: Display?)

    /// 数を映す平らな面
    public struct Display: Codable, Sendable, Equatable {
        public var part: String
        /// 面の上の点と、面の外を向く向き
        public var origin: SIMD3<Double>, normal: SIMD3<Double>

        public init(part: String, origin: SIMD3<Double>, normal: SIMD3<Double>) {
            (self.part, self.origin, self.normal) = (part, origin, normal)
        }
    }

    private enum Key: String, CodingKey { case kind = "do", button, motion, to, seconds, display }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        switch try c.decode(String.self, forKey: .kind) {
        case "press": self = .press(button: try c.decode(String.self, forKey: .button))
        case "hold":
            self = .hold(button: try c.decode(String.self, forKey: .button), joint: try c.decode(String.self, forKey: .motion))
        case "move": self = .move(try c.decode([String: Double].self, forKey: .to))
        case "wait": self = .wait(try c.decode(Double.self, forKey: .seconds))
        case "coin":
            self = .coin(button: try c.decode(String.self, forKey: .button), display: try c.decodeIfPresent(Display.self, forKey: .display))
        default:
            throw DecodingError.dataCorruptedError(forKey: .kind, in: c, debugDescription: "知らない手順")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var c = encoder.container(keyedBy: Key.self)
        switch self {
        case .press(let button):
            try c.encode("press", forKey: .kind)
            try c.encode(button, forKey: .button)
        case .hold(let button, let joint):
            try c.encode("hold", forKey: .kind)
            try c.encode(button, forKey: .button)
            try c.encode(joint, forKey: .motion)
        case .move(let to):
            try c.encode("move", forKey: .kind)
            try c.encode(to, forKey: .to)
        case .wait(let seconds):
            try c.encode("wait", forKey: .kind)
            try c.encode(seconds, forKey: .seconds)
        case .coin(let button, let display):
            try c.encode("coin", forKey: .kind)
            try c.encode(button, forKey: .button)
            try c.encodeIfPresent(display, forKey: .display)
        }
    }
}

/// 自由に動く部品。`parts` が 1 つの塊として、物理で転がる。
public struct Body: Codable, Sendable, Equatable {
    public var parts: [String]
    /// kg
    public var mass: Double

    public init(parts: [String], mass: Double) { (self.parts, self.mass) = (parts, mass) }
}

public struct MotionError: LocalizedError, Equatable {
    public let message: String
    public init(_ message: String) { self.message = message }
    public var errorDescription: String? { message }
}

extension MotionFile {
    /// 黙って動かないものを残さないよう、おかしな所は読むときに断る。
    func check(parts: Set<String>) throws {
        guard format == Self.currentFormat else {
            throw MotionError("この版では読めない形式です: \(format)（読めるのは \(Self.currentFormat)）")
        }
        var known: [String: Joint] = [:]
        var owner: [String: String] = [:]
        for joint in joints {
            guard known.updateValue(joint, forKey: joint.id) == nil else {
                throw MotionError("動く所の id「\(joint.id)」が重なっています")
            }
            // 載っているものだけがある台は、自分の部品が無くてもよい（部品がすべて動くサブアセンブリ）
            guard !joint.parts.isEmpty || joints.contains(where: { $0.on == joint.id }) else {
                throw MotionError("\(joint.id): parts が空です")
            }
            for part in joint.parts {
                guard parts.contains(part) else { throw MotionError("\(joint.id): 部品「\(part)」がモデルにありません") }
                if let other = owner.updateValue(joint.id, forKey: part) {
                    throw MotionError("部品「\(part)」が \(other) と \(joint.id) の両方にあります")
                }
            }
            guard simd_length(joint.axis) > 1e-9 else { throw MotionError("\(joint.id): axis の長さが 0 です") }
            guard joint.min <= 0, joint.max > 0 else {
                throw MotionError("\(joint.id): 範囲は min ≦ 0 < max にしてください（書き出したときの位置が 0）")
            }
            if joint.kind == .hinge, joint.origin == nil { throw MotionError("\(joint.id): hinge には origin が要ります") }
            if joint.kind == .button, joint.min != 0 { throw MotionError("\(joint.id): button の min は 0 にしてください") }
            guard joint.speed ?? 1 > 0, joint.force ?? 1 > 0 else {
                throw MotionError("\(joint.id): speed と force は 0 より大きくしてください")
            }
            if joint.force != nil, joint.kind != .hinge { throw MotionError("\(joint.id): force は hinge だけに書けます") }
            if joint.kind != .button, joint.latching != nil {
                throw MotionError("\(joint.id): latching は button だけに書けます")
            }
        }
        for joint in joints {
            var seen: Set = [joint.id]
            var next = joint.on
            while let id = next {
                guard let base = known[id] else { throw MotionError("\(joint.id): 載っている相手「\(id)」がありません") }
                guard seen.insert(id).inserted else { throw MotionError("\(joint.id): on をたどると自分に戻ります") }
                guard base.force == nil else { throw MotionError("\(joint.id): force の付いた「\(id)」には載せられません") }
                next = base.on
            }
        }
        func need(_ id: String, button: Bool, _ place: String) throws {
            guard let joint = known[id], (joint.kind == .button) == button else {
                throw MotionError("\(place): 「\(id)」という\(button ? "ボタン" : "扉・引き出し")がありません")
            }
        }
        var lamps: Set<String> = []
        for light in lights {
            let place = "ランプ \(light.part)"
            guard lamps.insert(light.part).inserted else { throw MotionError("\(place): 2 回書かれています") }
            guard parts.contains(light.part) else { throw MotionError("\(place): モデルにありません") }
            guard light.rgb != nil else { throw MotionError("\(place): 色は \"#rrggbb\" で書いてください（\(light.color)）") }
            switch (light.when.button, light.when.turn, light.when.open) {
            case (let id?, nil, nil), (nil, let id?, nil): try need(id, button: true, place)
            case (nil, nil, let id?): try need(id, button: false, place)
            default: throw MotionError("\(place): when には button・turn・open のどれか 1 つを書いてください")
            }
        }
        for action in actions {
            try need(action.button, button: true, "action")
            try need(action.joint, button: false, "action")
        }
        for (i, step) in (steps ?? []).enumerated() {
            let place = "手順 \(i + 1)"
            switch step {
            case .press(let button): try need(button, button: true, place)
            case .hold(let button, let joint):
                try need(button, button: true, place)
                try need(joint, button: false, place)
                if known[joint]?.force != nil { throw MotionError("\(place): force の付いた「\(joint)」は使えません") }
            case .move(let to):
                if to.isEmpty { throw MotionError("\(place): to が空です") }
                for (id, value) in to {
                    try need(id, button: false, place)
                    guard let joint = known[id], (joint.min...joint.max).contains(value) else {
                        throw MotionError("\(place): 「\(id)」の行き先が範囲の外です")
                    }
                }
            case .wait(let seconds):
                guard seconds > 0 else { throw MotionError("\(place): seconds は 0 より大きくしてください") }
            case .coin(let button, let display):
                try need(button, button: true, place)
                guard let display else { continue }
                guard parts.contains(display.part) else { throw MotionError("\(place): 部品「\(display.part)」がモデルにありません") }
                guard simd_length(display.normal) > 1e-9 else { throw MotionError("\(place): normal の長さが 0 です") }
            }
        }
        if let steps, !steps.isEmpty, steps.allSatisfy({ $0.button == nil }) {
            throw MotionError("手順には、ボタンを待つ所が 1 つは要ります")
        }
        for (i, body) in (bodies ?? []).enumerated() {
            let place = "bodies \(i + 1)"
            guard !body.parts.isEmpty, body.mass > 0 else { throw MotionError("\(place): parts と、0 より大きい mass が要ります") }
            for part in body.parts {
                guard parts.contains(part) else { throw MotionError("\(place): 部品「\(part)」がモデルにありません") }
                if let other = owner.updateValue(place, forKey: part) {
                    throw MotionError("部品「\(part)」が \(other) と \(place) の両方にあります")
                }
            }
        }
    }
}

extension Step {
    /// 待っているボタン。
    var button: String? {
        switch self {
        case .press(let button), .hold(let button, _), .coin(let button, _): button
        case .move, .wait: nil
        }
    }
}

extension Light {
    /// 0〜1 の赤・緑・青（sRGB）。
    public var rgb: SIMD3<Double>? {
        guard color.count == 7, color.first == "#", let value = UInt32(color.dropFirst(), radix: 16) else { return nil }
        return SIMD3(Double(value >> 16 & 255), Double(value >> 8 & 255), Double(value & 255)) / 255
    }
}

private func describe(_ error: DecodingError) -> String {
    func at(_ context: DecodingError.Context) -> String {
        let path = context.codingPath.map { $0.intValue.map { "[\($0)]" } ?? $0.stringValue }
        return path.isEmpty ? "全体" : path.joined(separator: " ")
    }
    switch error {
    case .keyNotFound(let key, let context): return "\(at(context)) に \(key.stringValue) がありません"
    case .typeMismatch(_, let context), .valueNotFound(_, let context): return "\(at(context)) の書き方が違います"
    case .dataCorrupted(let context): return "\(at(context)) が壊れています"
    @unknown default: return error.localizedDescription
    }
}

extension simd_double4x4 {
    static func shift(_ v: SIMD3<Double>) -> simd_double4x4 {
        var out = matrix_identity_double4x4
        out.columns.3 = SIMD4(v, 1)
        return out
    }

    func point(_ p: SIMD3<Double>) -> SIMD3<Double> {
        let q = self * SIMD4(p, 1)
        return SIMD3(q.x, q.y, q.z)
    }
}
