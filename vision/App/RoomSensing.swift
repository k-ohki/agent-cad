import ARKit
import MotionScene
import Observation
import QuartzCore
import simd

/// 着けている人の頭と手、部屋の床を、ARKit から読む。一度止めたものは動かし直せないので、部屋に出すたびに新しく作る。
///
/// 手と床は、許可されたときだけ読む。許可が無い・シミュレータで動いているときは、見てつまむ操作だけになる。
@MainActor
@Observable
final class RoomSensing {
    /// 見つけた床の高さ（m）。まだ無ければ nil
    private(set) var floor: Float?
    /// 手の関節を読めているか。途中で許可が取り消されると false になる
    var seesHands: Bool { hands.state == .running }

    @ObservationIgnored private let session = ARKitSession()
    @ObservationIgnored private let world = WorldTrackingProvider()
    @ObservationIgnored private let hands = HandTrackingProvider()
    @ObservationIgnored private let planes = PlaneDetectionProvider(alignments: [.horizontal])
    /// 床に分類された面の、高さと広さ
    @ObservationIgnored private var floors: [UUID: (height: Float, area: Float)] = [:]

    /// 読み続ける。呼んだタスクが取り消されるまで戻らない。
    func run() async {
        let allowed = await session.requestAuthorization(for: [.handTracking, .worldSensing])
        var providers: [any DataProvider] = WorldTrackingProvider.isSupported ? [world] : []
        if HandTrackingProvider.isSupported, allowed[.handTracking] == .allowed { providers.append(hands) }
        let findsFloor = PlaneDetectionProvider.isSupported && allowed[.worldSensing] == .allowed
        if findsFloor { providers.append(planes) }
        guard !providers.isEmpty, !Task.isCancelled else { return }
        do { try await session.run(providers) } catch { return print("部屋を読めません: \(error)") }
        defer { session.stop() }
        if findsFloor { for await update in planes.anchorUpdates { note(update) } }
        // 床を読まないときも、呼んだ側が止めるまで続ける
        while !Task.isCancelled { try? await Task.sleep(for: .seconds(3600)) }
    }

    private func note(_ update: AnchorUpdate<PlaneAnchor>) {
        let plane = update.anchor
        if update.event == .removed || plane.classification != .floor {
            floors[plane.id] = nil
        } else {
            let size = plane.geometry.extent
            floors[plane.id] = (plane.originFromAnchorTransform.columns.3.y, size.width * size.height)
        }
        // 台や段差が混じっても、いちばん広い面を床とする
        guard let found = floors.values.max(by: { $0.area < $1.area })?.height else { return }
        if floor.map({ abs($0 - found) > 0.005 }) ?? true { floor = found }  // 測り直しの揺れでは動かさない
    }

    /// 頭の位置と向き（部屋の座標、m）。まだ分からなければ nil。動き出した直後は、測れていないのに原点の値が返ることがあるので、それも除く。
    var head: simd_float4x4? {
        guard world.state == .running, let device = world.queryDeviceAnchor(atTimestamp: CACurrentMediaTime()), device.trackingState == .tracked,
            device.originFromAnchorTransform != matrix_identity_float4x4
        else {
            return nil
        }
        return device.originFromAnchorTransform
    }

    /// 左右の手の、今の形。見えていない手は nil。
    var poses: [(Side, HandPose?)] {
        let (left, right) = hands.latestAnchors
        return [(.left, left.flatMap(Self.pose)), (.right, right.flatMap(Self.pose))]
    }

    private static func pose(_ hand: HandAnchor) -> HandPose? {
        guard hand.isTracked, let bones = hand.handSkeleton else { return nil }
        func at(_ name: HandSkeleton.JointName) -> SIMD3<Float> {
            let p = (hand.originFromAnchorTransform * bones.joint(name).anchorFromJointTransform).columns.3
            return [p.x, p.y, p.z]
        }
        return HandPose(
            thumb: at(.thumbTip), index: at(.indexFingerTip), middle: at(.middleFingerTip),
            turn: simd_quatf(hand.originFromAnchorTransform))
    }
}
