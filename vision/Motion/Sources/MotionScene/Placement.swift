import RealityKit
import simd

/// 部屋の中の置き場所。
public enum Placement {
    /// 人から、置いたものの前の面まで（m）。立ったまま、ボタンや取っ手に手が届く
    static let gap: Float = 0.35
    /// 操作パネルの場所: 正面のものに重ならない左手側で、手が届くくらい近く、目より少し下
    static let panelAngle: Float = .pi * 5 / 12, panelDistance: Float = 0.7, panelDrop: Float = 0.25

    /// 人の真正面に、こちらを向けて置く。`head` は、頭の位置と向き（部屋の座標）、`floor` は床の高さ、
    /// `front` は、置くものの手前の面の真ん中（原点から、m）。原点が端にあっても、奥行きがあっても、手前の面が正面に来る。
    public static func inFront(of head: simd_float4x4, floor: Float, front: SIMD3<Float>) -> Transform {
        var place = facing(head)
        place.translation.y = floor
        place.translation += place.rotation.act([-front.x, 0, -(gap + front.z)])
        return place
    }

    /// 操作パネルを、人の左手側に、こちらを向けて置く。
    public static func panel(of head: simd_float4x4) -> Transform {
        var place = facing(head)
        place.rotation *= simd_quatf(angle: panelAngle, axis: [0, 1, 0])
        place.translation += place.rotation.act([0, -panelDrop, -panelDistance])
        return place
    }

    /// 頭の位置と、水平の向き。見上げていても見下ろしていても、傾けない。
    private static func facing(_ head: simd_float4x4) -> Transform {
        let back = SIMD3(head.columns.2.x, 0, head.columns.2.z), at = head.columns.3
        // 真上か真下を向いていると、水平の向きが決まらない。頭の上の向きから決める
        let up = SIMD3(head.columns.1.x, 0, head.columns.1.z) * (head.columns.2.y < 0 ? 1 : -1)
        let away = simd_length(back) > 0.2 ? back : up
        return Transform(rotation: simd_quatf(angle: atan2(away.x, away.z), axis: [0, 1, 0]), translation: [at.x, at.y, at.z])
    }
}
