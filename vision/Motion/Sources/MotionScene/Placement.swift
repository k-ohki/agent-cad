import RealityKit
import simd

/// 部屋の中の置き場所。
public enum Placement {
    /// 立っている人の 1.6 m 先。正面の窓を隠さないように右へずらし、こちらへ向ける。
    private static let ahead = Transform(rotation: simd_quatf(angle: -.pi / 6, axis: [0, 1, 0]), translation: [0.8, 0, -1.4])

    /// `head` は、頭の位置と向き（部屋の座標）。見上げていても見下ろしていても、水平の向きだけを使う。`floor` は床の高さ。
    public static func inFront(of head: simd_float4x4, floor: Float) -> Transform {
        let back = SIMD3(head.columns.2.x, 0, head.columns.2.z), at = head.columns.3
        // 真上か真下を向いていると、水平の向きが決まらない。頭の上の向きから決める
        let up = SIMD3(head.columns.1.x, 0, head.columns.1.z) * (head.columns.2.y < 0 ? 1 : -1)
        let away = simd_length(back) > 0.2 ? back : up
        let facing = Transform(rotation: simd_quatf(angle: atan2(away.x, away.z), axis: [0, 1, 0]), translation: [at.x, floor, at.z])
        return Transform(matrix: facing.matrix * ahead.matrix)
    }
}
