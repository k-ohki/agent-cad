import RealityKit
import simd

/// 部屋の中の置き場所。
public enum Placement {
    /// 人から、置いたものの前の面まで（m）。手を伸ばして一歩寄れば届く
    static let gap: Float = 1
    /// 正面の窓を隠さないように、右へずらす角度
    private static let aside = simd_quatf(angle: -.pi * 2 / 9, axis: [0, 1, 0])

    /// `head` は、頭の位置と向き（部屋の座標）。見上げていても見下ろしていても、水平の向きだけを使う。`floor` は床の高さ、
    /// `front` は、置くものの原点から手前の端まで（m）。奥行きのあるものでも、人が中に入らない。
    public static func inFront(of head: simd_float4x4, floor: Float, front: Float) -> Transform {
        let back = SIMD3(head.columns.2.x, 0, head.columns.2.z), at = head.columns.3
        // 真上か真下を向いていると、水平の向きが決まらない。頭の上の向きから決める
        let up = SIMD3(head.columns.1.x, 0, head.columns.1.z) * (head.columns.2.y < 0 ? 1 : -1)
        let away = simd_length(back) > 0.2 ? back : up
        let facing = Transform(rotation: simd_quatf(angle: atan2(away.x, away.z), axis: [0, 1, 0]), translation: [at.x, floor, at.z])
        let ahead = Transform(rotation: aside, translation: aside.act([0, 0, -(gap + front)]))
        return Transform(matrix: facing.matrix * ahead.matrix)
    }
}
