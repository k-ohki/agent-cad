import RealityKit
import Room
import RoomScene
import SwiftUI

/// 部屋の中。つまんだものを見分けて、移る・開ける・動かす。
struct InsideView: View {
    static let id = "inside"

    @Environment(WalkModel.self) private var model
    @Environment(\.openWindow) private var openWindow
    @Environment(\.dismissImmersiveSpace) private var leave
    @State private var frames: EventSubscription?
    @State private var space: RealityViewContent?
    @GestureState private var isTouching = false
    @State private var pinches: [SpatialEventCollection.Event.ID: Pinch] = [:]
    @State private var carried: Carried?

    /// つまんでいる手 1 つ。
    private struct Pinch {
        var target: RoomStage.Target
        /// つまんだ点と、手の位置（どちらも部屋に入った所が原点の座標）
        var first: SIMD3<Float>, now: SIMD3<Float>, firstHand: SIMD3<Float>, hand: SIMD3<Float>
        var isIndirect: Bool
        var landing: Landing?
        var hasMoved = false
    }

    /// 動かしている家具。手が増減するたびに、そこから測り直す。
    private struct Carried {
        var item: Int, group: [Int], spot: Spot
        var hands: [SpatialEventCollection.Event.ID]
        var from: SIMD3<Float>, heading: Float?, gain: Float
    }

    var body: some View {
        RealityView { content, attachments in
            guard let stage = model.stage else { return }
            stage.root.isEnabled = false  // 頭の位置が分かるまで出さない
            content.add(stage.root)
            model.prepareVeil()
            content.add(model.veil)
            if let menu = attachments.entity(for: "menu") { content.add(menu) }
            space = content
            frames = content.subscribe(to: SceneEvents.Update.self) { event in model.advance(event.deltaTime) }
        } update: { _, attachments in
            guard let menu = attachments.entity(for: "menu") else { return }
            menu.isEnabled = model.showsMenu
            menu.transform = model.menuPlace
        } attachments: {
            Attachment(id: "menu") { menu }
        }
        .gesture(SpatialEventGesture().updating($isTouching) { _, on, _ in on = true }.onChanged(follow).onEnded(follow))
        // 動作が途中で取り消されたら、何もせずに離す
        .onChange(of: isTouching) { _, isOn in if !isOn { drop() } }
        .onAppear { model.isInside = true }
        .task { await model.track() }
        .onDisappear {
            model.leave()
            openWindow(id: EntranceView.id)
        }
    }

    private var menu: some View {
        @Bindable var model = model
        return VStack(spacing: 16) {
            HStack {
                Button("左を向く", systemImage: "arrow.counterclockwise") { model.turn(45) }
                Button("右を向く", systemImage: "arrow.clockwise") { model.turn(-45) }
            }
            Toggle("立った目の高さで見る", isOn: $model.isTall)
            Button("初めの場所へ", systemImage: "house") { model.goToStart() }
            Button("家具を初めの配置に戻す", systemImage: "sofa") { model.resetFurniture() }
            Divider()
            HStack {
                Button("閉じる") { model.showsMenu = false }
                Button("部屋を出る", role: .destructive) { Task { await leave() } }
            }
        }
        .padding(28)
        .frame(width: 400)
        .glassBackgroundEffect()
    }

    // ------------------------------------------------------------ つまむ

    private func follow(_ events: SpatialEventCollection) {
        guard let stage = model.stage, let space else { return }
        for event in events {
            let at: SIMD3<Float> = space.convert(event.location3D, from: .local, to: .scene)
            let hand = event.inputDevicePose.map { space.convert($0.pose3D.position, from: .local, to: .scene) } ?? at
            switch event.phase {
            case .active:
                if pinches[event.id] == nil {
                    guard let entity = event.targetedEntity, isPart(entity, of: stage) || carried != nil else { continue }
                    begin(event.id, Pinch(target: stage.target(entity), first: at, now: at, firstHand: hand, hand: hand, isIndirect: event.kind == .indirectPinch), stage)
                } else {
                    pinches[event.id]!.now = at
                    pinches[event.id]!.hand = hand
                    if simd_distance(hand, pinches[event.id]!.firstHand) > 0.025 { pinches[event.id]!.hasMoved = true }
                    update(event.id, stage)
                }
            case .ended: end(event.id, stage)
            default:
                pinches[event.id] = nil
                regrip(stage)
                stage.mark(nil)
            }
        }
    }

    private func isPart(_ entity: Entity, of stage: RoomStage) -> Bool {
        var e: Entity? = entity
        while let now = e { if now === stage.root { return true }; e = now.parent }
        return false
    }

    private func begin(_ id: SpatialEventCollection.Event.ID, _ pinch: Pinch, _ stage: RoomStage) {
        var pinch = pinch
        if carried == nil, !isDoor(pinch.target) {
            pinch.landing = stage.landing(at: stage.root.convert(position: pinch.first, from: nil), from: model.eyeInRoom)
            stage.mark(pinch.landing)
        }
        pinches[id] = pinch
        // 家具を持っている間に、もう片方の手でつまむと、どこを見ていても回せる
        if carried != nil { pinches[id]!.hasMoved = true; regrip(stage) }
    }

    private func isDoor(_ t: RoomStage.Target) -> Bool { if case .door = t { true } else { false } }

    private func update(_ id: SpatialEventCollection.Event.ID, _ stage: RoomStage) {
        guard let pinch = pinches[id], pinch.hasMoved else { return }
        if carried != nil { return carry(stage) }
        switch pinch.target {
        case .door: break
        case .furniture(let i):
            // つまんだまま動かしたら、運ぶ
            stage.mark(nil)
            pinches[id]!.landing = nil
            carried = Carried(item: i, group: stage.riders(i), spot: stage.spots[i], hands: [], from: .zero, heading: nil, gain: 1)
            for other in pinches.keys { pinches[other]!.hasMoved = true }
            regrip(stage)
        case .room:
            // 手を動かして、行き先を選び直す
            let eye = model.eyeInRoom, d = simd_normalize(stage.root.convert(position: pinch.now, from: nil) - eye)
            let landing = stage.layout.ray(eye, d, limit: 20).flatMap { stage.landing(at: eye + d * $0.distance, from: eye) }
            pinches[id]!.landing = landing
            stage.mark(landing)
        }
    }

    private func end(_ id: SpatialEventCollection.Event.ID, _ stage: RoomStage) {
        guard let pinch = pinches.removeValue(forKey: id) else { return }
        if carried != nil { return regrip(stage) }
        stage.mark(nil)
        switch pinch.target {
        case .door(let i): if !pinch.hasMoved { stage.toggle(door: i, from: model.eyeInRoom) }
        default:
            if let landing = pinch.landing { model.go(to: landing) } else if pinch.target == .room, !pinch.hasMoved { model.toggleMenu() }
        }
    }

    private func drop() {
        pinches = [:]
        guard let stage = model.stage else { return }
        stage.mark(nil)
        regrip(stage)
    }

    // ------------------------------------------------------------ 家具を運ぶ

    /// 持っている手が変わったら、今の置き方から測り直す。手が無くなれば、置いて覚える。
    private func regrip(_ stage: RoomStage) {
        guard var c = carried else { return }
        guard !pinches.isEmpty else {
            carried = nil
            return model.saveFurniture()
        }
        c.hands = Array(pinches.keys.prefix(2))
        c.spot = stage.spots[c.item]
        (c.from, c.heading) = grip(c.hands)
        // 遠い家具は、手の動きを大きくして届かせる。直接つまんだときは、手のとおりに動かす
        let far = simd_distance(stage.root.convert(position: c.spot.at, to: nil), stage.root.convert(position: model.eyeInRoom, to: nil))
        c.gain = pinches.values.contains { !$0.isIndirect } ? 1 : min(4, max(1, far / 0.7))
        carried = c
    }

    /// 手のまん中と、2 つの手を結ぶ線の向き（上から見て）。
    private func grip(_ hands: [SpatialEventCollection.Event.ID]) -> (SIMD3<Float>, Float?) {
        let at = hands.compactMap { pinches[$0]?.hand }
        guard at.count == 2 else { return (at.first ?? .zero, nil) }
        let d = at[1] - at[0]
        // 手が上下に重なっていると、向きが決まらない
        return ((at[0] + at[1]) / 2, simd_length(SIMD2(d.x, d.z)) > 0.05 ? atan2(-d.z, d.x) : nil)
    }

    private func carry(_ stage: RoomStage) {
        guard let c = carried else { return }
        let (now, heading) = grip(c.hands), by = stage.root.convert(direction: (now - c.from) * c.gain, from: nil)
        var turn: Float = 0
        if let heading, let first = c.heading { turn = remainder(heading - first, 2 * .pi) }
        stage.move(c.item, to: [c.spot.at.x + by.x, c.spot.at.z + by.z], angle: c.spot.angle + turn, group: c.group)
    }
}
