import ARKit
import Foundation
import Observation
import QuartzCore
import RealityKit
import Room
import RoomScene

/// 部屋の中のどこにいるか。人は動かさず、まわりの部屋を動かす。
@MainActor
@Observable
final class WalkModel {
    private(set) var stage: RoomStage?
    private(set) var error: String?
    var isInside = false
    /// 立った目の高さで見る。座って使うとき
    var isTall = UserDefaults.standard.bool(forKey: "isTall") {
        didSet {
            UserDefaults.standard.set(isTall, forKey: "isTall")
            if let here { go(to: here) }
        }
    }
    var showsMenu = false
    /// メニューを出した場所と向き
    private(set) var menuPlace = Transform.identity

    /// 部屋のほかに、いつも同じ所にある物（幕）
    @ObservationIgnored let veil = ModelEntity()
    @ObservationIgnored private var here: Landing?
    @ObservationIgnored private var yaw: Float = 0
    /// 移っている途中: 経った時間と、入れ替える中身。色は、今いる所と行き先の明るさ
    @ObservationIgnored private var passing: (time: Double, change: (() -> Void)?, from: SIMD3<Float>, to: SIMD3<Float>)?
    @ObservationIgnored private let session = ARKitSession()
    @ObservationIgnored private var tracking = WorldTrackingProvider()

    func load() async {
        guard stage == nil, error == nil else { return }
        guard let url = Bundle.main.url(forResource: "4LDK", withExtension: RoomStage.fileExtension) else {
            error = "作例の部屋がアプリに入っていません"
            return
        }
        do {
            let next = try await RoomStage(file: url)
            if let data = UserDefaults.standard.data(forKey: key(next)), let spots = try? JSONDecoder().decode([Spot].self, from: data) { next.restore(spots) }
            stage = next
        } catch { self.error = error.localizedDescription }
    }

    // ------------------------------------------------------------ 頭

    /// 頭の位置と向きを読む。部屋に入っている間、呼び続ける。許可は要らない。
    func track() async {
        tracking = WorldTrackingProvider()
        do { try await session.run([tracking]) } catch { print("頭の位置を読めません: \(error)") }
        // 読み始めは、まだ場所が決まっていない
        for _ in 0..<40 where head == nil { try? await Task.sleep(for: .milliseconds(50)) }
        guard !Task.isCancelled, let stage else { return }
        yaw = 0
        if let start = stage.start {
            // 部屋の「いちばん遠くまで見えるほう」を、今向いているほうに合わせる
            yaw = facing - start.yaw
            arrive(Landing(at: start.at, isSeat: false))
        }
        stage.root.isEnabled = true
        // 入るときの幕を開く
        veil.scale = .one
        let tone = stage.tone(from: eyeInRoom)
        passing = (Self.fade.close, nil, tone, tone)
        while !Task.isCancelled { try? await Task.sleep(for: .seconds(3600)) }
    }

    func leave() {
        session.stop()
        (isInside, showsMenu, passing) = (false, false, nil)
        veil.isEnabled = false
        stage?.mark(nil)
    }

    private var head: simd_float4x4? {
        guard tracking.state == .running, let anchor = tracking.queryDeviceAnchor(atTimestamp: CACurrentMediaTime()), anchor.isTracked else { return nil }
        return anchor.originFromAnchorTransform
    }
    /// 目の位置（部屋に入った所が原点の座標）。読めなければ、立っている人とみなす
    private var eye: SIMD3<Float> { head.map { [$0.columns.3.x, $0.columns.3.y, $0.columns.3.z] } ?? [0, 1.5, 0] }
    /// 上から見た、顔の向き（0 = -Z、増えると左）
    private var facing: Float { head.map { atan2($0.columns.2.x, $0.columns.2.z) } ?? 0 }
    /// 目の位置（部屋の座標）
    var eyeInRoom: SIMD3<Float> { stage?.root.convert(position: eye, from: nil) ?? .zero }

    // ------------------------------------------------------------ 移る

    /// 今の頭の真下に `landing` が来るように、部屋を置く。
    private func arrive(_ landing: Landing) {
        guard let root = stage?.root else { return }
        let turn = simd_quatf(angle: yaw, axis: [0, 1, 0]), p = turn.act(landing.at), eye = eye
        // 床なら、本物の床に合わせる（目の高さは自分の背のまま）。座る所と「立った目の高さ」は、目の高さを合わせる
        let height: Float = landing.isSeat ? eye.y - Walker.sittingEye : isTall ? eye.y - Walker.standingEye : 0
        root.orientation = turn
        root.position = [eye.x - p.x, height - p.y, eye.z - p.z]
        here = landing
    }

    func go(to landing: Landing) {
        pass(to: landing.at + [0, landing.isSeat ? Walker.sittingEye : Walker.standingEye, 0]) { self.arrive(landing) }
    }

    /// その場で向きを変える（度。左が正）。
    func turn(_ degrees: Float) {
        guard let root = stage?.root else { return }
        pass(to: eyeInRoom) {
            let eye = self.eye, by = simd_quatf(angle: -degrees * .pi / 180, axis: [0, 1, 0])
            self.yaw -= degrees * .pi / 180
            root.position = eye + by.act(root.position - eye)
            root.orientation = simd_quatf(angle: self.yaw, axis: [0, 1, 0])
        }
    }

    func goToStart() {
        if let start = stage?.start { go(to: Landing(at: start.at, isSeat: false)) }
    }

    /// 景色を入れ替える。暗転させず、部屋と同じ明るさの幕を、まばたきほどの間だけ掛ける。景色が流れる所は見せない。
    private func pass(to place: SIMD3<Float>, _ change: @escaping () -> Void) {
        guard passing == nil, let stage else { return }
        passing = (0, change, stage.tone(from: eyeInRoom), stage.tone(from: place))
    }

    /// 幕が閉じる時間・閉じている時間・開く時間（秒）
    private static let fade = (close: 0.12, hold: 0.04, open: 0.2)

    /// 1 コマ進める。
    func advance(_ seconds: Double) {
        stage?.advance(seconds)
        guard var now = passing else { return }
        // 読み込みなどで 1 コマが長引いても、幕を飛ばさない
        now.time += min(seconds, 0.034)
        let (close, hold, open) = Self.fade
        if now.time >= close, let change = now.change {
            change()
            now.change = nil
        }
        passing = now.time < close + hold + open ? now : nil
        let cover = passing == nil ? 0 : now.time < close ? now.time / close : min(1, (close + hold + open - now.time) / open)
        let c = simd_mix(now.from, now.to, SIMD3(repeating: Float(min(1, now.time / (close + hold)))))
        veil.isEnabled = cover > 0
        veil.position = eye
        veil.components.set(OpacityComponent(opacity: Float(cover * cover * (3 - 2 * cover))))
        paintVeil(c)
    }

    /// 部屋に入るときの用意。頭の場所が分かるまでは真っ暗になるので、部屋と同じ明るさの大きな幕で覆っておく。
    func prepareVeil() {
        veil.model = ModelComponent(mesh: .generateSphere(radius: 0.3), materials: [])
        if let stage, let start = stage.start { paintVeil(stage.tone(from: start.at + [0, Walker.standingEye, 0])) }
        (veil.position, veil.scale, veil.isEnabled) = ([0, 1.3, 0], SIMD3(repeating: 20), true)
        veil.components.set(OpacityComponent(opacity: 1))
    }

    private func paintVeil(_ c: SIMD3<Float>) {
        var material = UnlitMaterial(applyPostProcessToneMap: false)
        let space = CGColorSpace(name: CGColorSpace.linearSRGB)!
        material.color.tint = .init(cgColor: CGColor(colorSpace: space, components: [CGFloat(c.x), CGFloat(c.y), CGFloat(c.z), 1])!)
        material.faceCulling = .none
        veil.model?.materials = [material]
    }

    // ------------------------------------------------------------ メニュー

    /// 目の前に出す。壁の中には入れない。
    func toggleMenu() {
        showsMenu.toggle()
        guard showsMenu, let stage else { return }
        let a = facing, ahead = SIMD3<Float>(-sin(a), -0.2, -cos(a)), way = simd_normalize(ahead)
        let hit = stage.layout.ray(eyeInRoom, stage.root.convert(direction: way, from: nil), limit: 2)
        let far = max(0.35, min(0.8, (hit?.distance ?? 2) - 0.1))
        menuPlace = Transform(rotation: simd_quatf(angle: a, axis: [0, 1, 0]), translation: eye + way * far)
    }

    // ------------------------------------------------------------ 家具

    private func key(_ stage: RoomStage) -> String { "layout/\(stage.id)" }

    func saveFurniture() {
        guard let stage else { return }
        UserDefaults.standard.set(try? JSONEncoder().encode(stage.spots), forKey: key(stage))
    }

    func resetFurniture() {
        guard let stage else { return }
        stage.resetFurniture()
        UserDefaults.standard.removeObject(forKey: key(stage))
    }
}
