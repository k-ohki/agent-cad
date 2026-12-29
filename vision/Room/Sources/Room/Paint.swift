import Foundation
import simd

/// 光を当てた形: 同じ模様の面ごとの三角形と、頂点ごとの色・模様の座標。
public struct Painted: Sendable {
    public struct Vertex: BitwiseCopyable, Sendable {
        public var position: (Float, Float, Float)
        /// 光の当たった色（線形）
        public var color: (Float, Float, Float, Float)
        /// 模様の座標（1 で模様 1 枚。面の向きで、部屋の座標の 2 つを選ぶ）
        public var uv: (Float, Float)
    }

    public var vertices: [Vertex] = []
    public var indices: [UInt32] = []
    /// 模様ごとの、`indices` の範囲
    public var parts: [(kind: Kind, range: Range<Int>)] = []
    public var box = Box()
}

/// 光と質感から、頂点の色を決める。
public struct Painter: Sendable {
    let looks: [Look]
    let light: Light
    /// 部屋の中の、ふつうの明るさ
    let usual: Float

    public init(_ room: Room) {
        (looks, light) = (room.looks, room.light)
        // 上を向いた面（床や台）の明るさの、まん中の値
        let up = stride(from: 0, to: room.fixed.positions.count, by: 5).filter { room.fixed.normals[$0].y > 0.9 }
        let levels = up.map { Self.level(room.light.at(room.fixed.positions[$0], room.fixed.normals[$0])) }.sorted()
        usual = levels.isEmpty ? 3 : max(0.2, levels[levels.count / 2])
    }

    /// 光のために分ける細かさ（m）。カーテンのひだや葉は、もとの三角形が細かいので、あまり分けない。
    public func divided(_ shape: Shape) -> Shape {
        shape.divided { i in
            guard Int(i) < looks.count else { return 1 }
            return switch looks[Int(i)].kind {
            case .fabric, .leaf, .glass, .metal, .gloss, .lamp: 0.8
            default: 0.3
            }
        }
    }

    /// 隅や物のかげの暗がり: 頂点ごとに、近く（45 cm まで）がどれだけ空いているか（1 = 何も無い）。
    ///
    /// 部屋の光は 20 cm おきなので、細かい陰影はここで足す。
    public func openness(_ shape: Shape, in solid: Solid) -> [Float] {
        let far: Float = 0.45, rays = 14
        // 半球の上に、中心ほど多く散らした向き
        let ways = (0..<rays).map { i -> SIMD3<Float> in
            let u = (Float(i) + 0.5) / Float(rays), r = u.squareRoot(), a = Float(i) * 2.399963
            return [r * cos(a), (1 - u).squareRoot(), r * sin(a)]
        }
        return Self.each(shape.positions.count) { i in
            let m = shape.normals[i]
            guard simd_length(m) > 0.1 else { return 1 }
            let n = simd_normalize(m), side = simd_normalize(simd_cross(n, abs(n.y) < 0.9 ? [0, 1, 0] : [1, 0, 0])), other = simd_cross(n, side)
            let o = shape.positions[i] + n * 0.008
            var sum: Float = 0
            for w in ways {
                let hit = solid.ray(o, w.x * side + w.y * n + w.z * other, limit: far)
                sum += hit.map { $0.distance / far } ?? 1
            }
            return sum / Float(rays)
        }
    }

    /// 番号ごとの計算を、手分けして行う。
    private static func each<T: Sendable>(_ count: Int, _ make: @Sendable (Int) -> T) -> [T] {
        [T](unsafeUninitializedCapacity: count) { buffer, made in
            nonisolated(unsafe) let to = buffer
            let chunk = 1024
            DispatchQueue.concurrentPerform(iterations: (count + chunk - 1) / chunk) { k in
                for i in k * chunk..<min(count, (k + 1) * chunk) { (to.baseAddress! + i).initialize(to: make(i)) }
            }
            made = count
        }
    }

    private static func level(_ c: SIMD3<Float>) -> Float { simd_dot(c, [0.2126, 0.7152, 0.0722]) }

    /// 色のついた面が、目に届ける明るさ（線形）。
    ///
    /// 部屋ごとの明暗の差は縮める。目が慣れるのを待たずに見え、移ったときに明るさが急に変わらない。
    /// 真っ白な壁や照明も、画面のいちばん明るい所までは使わない。
    private func color(_ look: Look, lit e: SIMD3<Float>) -> SIMD3<Float> {
        if look.kind == .lamp { return [0.92, 0.85, 0.72] }
        let even = e / usual * pow(max(0.02, Self.level(e) / usual), -0.45)
        var c = look.kind == .mirror ? [0.45, 0.47, 0.48] : look.color
        if look.kind == .metal { c *= 0.9 }
        return Self.film(c * even * 0.8)
    }

    /// 明るい所をなめらかに抑える。
    static func film(_ x: SIMD3<Float>) -> SIMD3<Float> {
        let y = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)
        return simd_clamp(y, .zero, SIMD3(repeating: 1)) * 0.86
    }

    /// `spot` に置いた形の、頂点の色。`open` は `openness`。
    public func colors(_ shape: Shape, at spot: Spot = Spot(at: .zero), open: [Float]) -> [SIMD3<Float>] {
        let (c, s) = (cos(spot.angle), sin(spot.angle))
        var lit = Self.each(shape.positions.count) { i in
            let n = shape.normals[i], turned = SIMD3<Float>(c * n.x + s * n.z, n.y, c * n.z - s * n.x)
            return light.at(spot.world(shape.positions[i]), simd_length(turned) > 0.1 ? simd_normalize(turned) : [0, 1, 0])
        }
        // 天井裏や床下に入った壁の端は、外の光を拾って光の筋になる。ふさがった所で隣よりずっと明るければ、隣に合わせる
        let raw = lit
        for t in stride(from: 0, to: shape.indices.count, by: 3) {
            for k in 0..<3 {
                let a = Int(shape.indices[t + k])
                guard open[a] < 0.6 else { continue }
                for b in [Int(shape.indices[t + (k + 1) % 3]), Int(shape.indices[t + (k + 2) % 3])] where open[b] > open[a] {
                    if Self.level(raw[b]) * 1.8 < Self.level(lit[a]) { lit[a] = raw[b] }
                }
            }
        }
        let light = lit
        return Self.each(shape.positions.count) { i in
            color(looks[Int(shape.materials[i])], lit: light[i]) * (0.42 + 0.58 * min(1, open[i] * 1.15))
        }
    }

    public func paint(_ shape: Shape, at spot: Spot = Spot(at: .zero), open: [Float]) -> Painted {
        var out = Painted()
        out.box = shape.box
        let colors = colors(shape, at: spot, open: open)
        out.vertices = shape.positions.indices.map { i in
            let p = shape.positions[i], a = simd_abs(shape.normals[i]), c = colors[i]
            var uv = a.y > 0.7 ? SIMD2(p.x, p.z) : a.x > a.z ? SIMD2(p.z, p.y) : SIMD2(p.x, p.y)
            // 木目は、床や台では x、立った面では縦に流す
            let kind = looks[Int(shape.materials[i])].kind
            if kind == .wood, a.y <= 0.7 { uv = SIMD2(uv.y, uv.x) }
            uv /= kind.patternSize
            return .init(position: (p.x, p.y, p.z), color: (c.x, c.y, c.z, 1), uv: (uv.x, uv.y))
        }
        var groups = [[UInt32]](repeating: [], count: Kind.allCases.count)
        for t in stride(from: 0, to: shape.indices.count, by: 3) {
            groups[looks[Int(shape.materials[Int(shape.indices[t])])].kind.pattern.rawValue] += shape.indices[t..<t + 3]
        }
        for (k, list) in groups.enumerated() where !list.isEmpty {
            out.parts.append((Kind(rawValue: k)!, out.indices.count..<out.indices.count + list.count))
            out.indices += list
        }
        return out
    }
}

/// 目の位置から見える所の、およその色。移るときの幕を、景色と同じ明るさにするのに使う。
public struct Tone: Sendable {
    private var samples: [SIMD2<Int32>: [(at: SIMD3<Float>, normal: SIMD3<Float>, color: SIMD3<Float>)]] = [:]

    /// `painted` は `shape` を描いたもの（頂点の並びが同じ）。
    public init(_ painted: Painted, _ shape: Shape) {
        for i in stride(from: 0, to: painted.vertices.count, by: 2) {
            let v = painted.vertices[i], p = SIMD3(v.position.0, v.position.1, v.position.2)
            samples[Self.key(p), default: []].append((p, shape.normals[i], [v.color.0, v.color.1, v.color.2]))
        }
    }

    private static func key(_ p: SIMD3<Float>) -> SIMD2<Int32> { [Int32(p.x.rounded(.down)), Int32(p.z.rounded(.down))] }

    /// まわりへ視線を飛ばし、当たった所の色を平均する（線形の値を返す。平均は、目の感じ方に近い平方根で取る）。
    public func seen(from eye: SIMD3<Float>, in layout: Layout) -> SIMD3<Float> {
        var sum = SIMD3<Float>.zero, count: Float = 0
        for i in 0..<24 {
            for up in [Float(-0.45), -0.15, 0.15, 0.45] {
                let a = (Float(i) + up) * .pi / 12, d = simd_normalize(SIMD3(sin(a), up, cos(a)))
                var c = SIMD3<Float>(0.45, 0.56, 0.72)  // 何にも当たらなければ空
                if let hit = layout.fixed.ray(eye, d, limit: 30) {
                    let p = eye + d * hit.distance
                    // こちらを向いた、近い頂点の色を混ぜる。壁の裏や天井裏の頂点は、暗いので使わない
                    var mixed = SIMD3<Float>.zero, all: Float = 0
                    for s in samples[Self.key(p)] ?? [] where simd_dot(s.normal, d) < -0.1 {
                        let far = simd_distance_squared(s.at, p)
                        if far < 0.16 { let w = 1 / (far + 0.002); mixed += w * s.color; all += w }
                    }
                    if all == 0 { continue }
                    c = mixed / all
                }
                sum += SIMD3(c.x.squareRoot(), c.y.squareRoot(), c.z.squareRoot())
                count += 1
            }
        }
        let mean = sum / max(1, count)
        return mean * mean
    }
}

extension Kind {
    /// 同じ模様で描くものをまとめる。模様の無いものは `plain`。
    var pattern: Kind {
        switch self {
        case .planks, .wood, .tatami, .tile, .fabric, .glass: self
        default: .plain
        }
    }

    /// 模様の 1 枚が覆う大きさ（m）。
    var patternSize: SIMD2<Float> {
        switch self {
        case .planks: [3.6, 1.44]
        case .wood: [2, 1]
        case .tatami: [0.5, 0.5]
        case .tile: [1.2, 1.2]
        case .fabric: [0.25, 0.25]
        default: [1, 1]
        }
    }

    /// 模様の絵（4 バイトずつの灰色。128 が元の色で、端はつながる）。
    public func picture(width: Int, height: Int) -> [UInt8] {
        pattern(width: width, height: height).flatMap { v -> [UInt8] in
            let b = UInt8(min(255, max(0, v * 127.5 + 0.5)))
            return [b, b, b, 255]
        }
    }

    /// 模様の濃淡（1 が元の色）。
    private func pattern(width: Int, height: Int) -> [Float] {
        guard [.planks, .wood, .tatami, .tile, .fabric].contains(self) else { return .init(repeating: 1, count: width * height) }
        func hash(_ x: Int, _ y: Int, _ s: Int) -> Float {
            var h = UInt32(truncatingIfNeeded: x &* 374_761_393 &+ y &* 668_265_263 &+ s &* 1_274_126_177)
            h = (h ^ (h >> 13)) &* 1_274_126_177
            return Float((h ^ (h >> 16)) & 0xffff) / 65535
        }
        /// 縦横 `nx`・`ny` 個の升でくり返す、なめらかなむら（平均 0.5）
        func noise(_ u: Float, _ v: Float, _ nx: Int, _ ny: Int, _ s: Int) -> Float {
            let x = u * Float(nx), y = v * Float(ny), i = Int(x.rounded(.down)), j = Int(y.rounded(.down))
            var f = x - Float(i), g = y - Float(j)
            (f, g) = (f * f * (3 - 2 * f), g * g * (3 - 2 * g))
            func at(_ a: Int, _ b: Int) -> Float { hash(((a % nx) + nx) % nx, ((b % ny) + ny) % ny, s) }
            return (at(i, j) * (1 - f) + at(i + 1, j) * f) * (1 - g) + (at(i, j + 1) * (1 - f) + at(i + 1, j + 1) * f) * g
        }
        var out = [Float](repeating: 1, count: width * height)
        for py in 0..<height {
            for px in 0..<width {
                let u = (Float(px) + 0.5) / Float(width), v = (Float(py) + 0.5) / Float(height)
                var c: Float = 1
                switch self {
                case .planks:  // 幅 9 cm・長さ 90 cm の板を 16 列
                    let row = Int(v * 16), shift = hash(0, row, 3), x = u * 4 + shift, plank = Int(x) % 4
                    c = 0.9 + 0.2 * hash(plank, row, 5)
                    c *= 1 + (noise(u + Float(plank) * 0.37, v, 24, 240, 7) - 0.5) * 0.12 + (noise(u, v, 10, 60, 8) - 0.5) * 0.1
                    let gy = v * 16 - Float(row), gx = x - x.rounded(.down)
                    if min(gy, 1 - gy) * 0.09 < 0.0010 || min(gx, 1 - gx) * 0.9 < 0.0010 { c *= 0.72 }
                case .wood:
                    let w = noise(u, v, 3, 9, 1) * 0.03
                    c = 1 + (noise(u, v + w, 5, 60, 2) - 0.5) * 0.24 + (noise(u, v, 16, 210, 3) - 0.5) * 0.1
                case .tatami:
                    c = 1 + 0.07 * sin(v * 2 * .pi * 100) * (0.6 + 0.4 * sin(u * 2 * .pi * 25)) + (noise(u, v, 5, 20, 4) - 0.5) * 0.1
                case .tile:  // 30 cm 角
                    let i = Int(u * 4), j = Int(v * 4), fx = u * 4 - Float(i), fy = v * 4 - Float(j)
                    c = 0.96 + 0.07 * hash(i, j, 6)
                    if min(fx, 1 - fx, fy, 1 - fy) * 0.3 < 0.0018 { c *= 0.8 }
                default:
                    c = 1 + (noise(u, v, 100, 100, 9) - 0.5) * 0.22 + (noise(u, v, 6, 6, 10) - 0.5) * 0.07
                }
                out[py * width + px] = c
            }
        }
        return out
    }
}

/// 窓の外の空と、遠くの街並み（正距円筒の絵。sRGB の 4 バイト）。
public func skyPicture(width: Int, height: Int) -> [UInt8] {
    let zenith = SIMD3<Float>(0.24, 0.42, 0.72), horizon = SIMD3<Float>(0.62, 0.70, 0.78), town = SIMD3<Float>(0.42, 0.49, 0.58), ground = SIMD3<Float>(0.30, 0.32, 0.29)
    func hash(_ i: Int, _ s: Int) -> Float { let v = sin(Float(i) * 127.1 + Float(s) * 311.7) * 43758.5453; return v - v.rounded(.down) }
    var out = [UInt8](repeating: 255, count: 4 * width * height)
    for y in 0..<height {
        let up = sin((0.5 - (Float(y) + 0.5) / Float(height)) * .pi)
        for x in 0..<width {
            let a = Float(x) / Float(width) * 216
            let far = 0.018 + 0.045 * hash(Int(a), 3) * (hash(Int(a), 9) > 0.35 ? 1 : 0) + 0.012 * hash(Int(a * 3), 5)
            var c = simd_mix(horizon, zenith, SIMD3(repeating: max(0, up).squareRoot()))
            if up < far { c = simd_mix(horizon, town, SIMD3(repeating: 0.62)) }
            if up < 0 { c = simd_mix(simd_mix(horizon, town, SIMD3(repeating: 0.7)), ground, SIMD3(repeating: min(1, -up / 0.16))) }
            for k in 0..<3 {
                let v = c[k] <= 0.0031308 ? 12.92 * c[k] : 1.055 * pow(c[k], 1 / 2.4) - 0.055
                out[4 * (y * width + x) + k] = UInt8(min(255, max(0, v * 255 + 0.5)))
            }
        }
    }
    return out
}
