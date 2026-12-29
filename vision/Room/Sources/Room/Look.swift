import Foundation

/// 面の見え方。決まりは `walk/README.md` の表と同じ（`walk/web/room.js` の `kindOf`）。
public enum Kind: Int, Sendable, CaseIterable {
    case plain, planks, wood, tatami, tile, fabric, leaf, mirror, metal, gloss, lamp, glass

    init(name: String, color: SIMD3<Float>, stuff: String?) {
        self = switch stuff {
        case "glass": .glass
        case "lamp": .lamp
        default: Kind.named(name, color)
        }
    }

    private static func named(_ name: String, _ c: SIMD3<Float>) -> Kind {
        func has(_ pattern: String) -> Bool { name.matches(pattern) }
        let high = c.max(), low = c.min(), saturation = high > 0 ? (high - low) / high : 0
        if has("鏡|mirror") { return .mirror }
        if has("畳|tatami"), !has("縁") { return .tatami }
        if has("フローリング|板の床|wood floor") { return .planks }
        if has("床$|土間|タイル|tile|floor") { return .tile }
        if has("ソファ|クッション|カーテン|ラグ|カーペット|布団|枕|マットレス|長椅子|シーツ|の座|sofa|curtain|rug|carpet|cushion|mattress|pillow"),
            !has("脚|足|棚|レール|leg|rail") { return .fabric }
        if c.y > c.x * 1.1, c.y > c.z * 1.1, has("葉|花|植物|木|草|leaf|plant|tree") { return .leaf }
        if saturation < 0.12, has("取っ手|水栓|蛇口|シンク|レール|パイプ|handle|faucet|sink|steel|metal") { return .metal }
        let hue = high == c.x && high > low ? 60 * (c.y - c.z) / (high - low) : -1
        if hue > 18, hue < 43, saturation > 0.18, saturation < 0.68 { return .wood }
        if high < 0.16 || (low > 0.94 && !has("壁|天井|wall|ceiling")) { return .gloss }
        return .plain
    }
}

/// 質感と色（光を返す割合）。
public struct Look: Sendable, Hashable {
    public var kind: Kind
    public var color: SIMD3<Float>
}

extension String {
    func matches(_ pattern: String) -> Bool { range(of: pattern, options: [.regularExpression, .caseInsensitive]) != nil }
}

/// `#rrggbb` の 3 つの値（0〜1）。
func rgb(_ text: String) -> SIMD3<Float> {
    let v = UInt32(text.dropFirst().prefix(6), radix: 16) ?? 0x808080
    return SIMD3(Float(v >> 16 & 255), Float(v >> 8 & 255), Float(v & 255)) / 255
}

func linear(_ c: SIMD3<Float>) -> SIMD3<Float> {
    func one(_ v: Float) -> Float { v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4) }
    return [one(c.x), one(c.y), one(c.z)]
}
