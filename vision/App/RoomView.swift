import MotionScene
import RealityKit
import SwiftUI

/// 部屋に実寸で出す。両手の動きを、部屋の座標にして `MachineScene` に渡すだけ。
struct RoomView: View {
    static let id = "room"
    private static let panel = "panel"

    @Environment(AppModel.self) private var model
    @Environment(\.dismissImmersiveSpace) private var closeRoom
    @Environment(\.openWindow) private var openWindow
    @State private var frames: EventSubscription?
    /// 手の座標を、部屋の座標に直すためのもの
    @State private var space: RealityViewContent?
    @GestureState private var isTouching = false
    /// 今の動作で動かしている手
    @State private var touching: Set<Hand> = []

    var body: some View {
        RealityView { content, attachments in
            if let panel = attachments.entity(for: Self.panel) { model.panel.addChild(panel) }
            content.add(model.panel)
            show(in: content)
            space = content
            frames = content.subscribe(to: SceneEvents.Update.self) { event in
                model.advance(event.deltaTime)
            }
        } update: { content, _ in
            show(in: content)
        } attachments: {
            Attachment(id: Self.panel) { RoomPanel(model: model) { Task { await closeRoom() } } }
        }
        .gesture(hands)
        // 動作が途中で取り消されたときも、必ず離す
        .onChange(of: isTouching) { _, isOn in if !isOn { touching.forEach(letGo) } }
        .onChange(of: model.sensing?.floor) { model.stand() }
        .task { await model.stayInRoom() }
        .onOpenURL { url in Task { await model.open(url) } }  // 出している間はウィンドウが無いので、ここで受ける
        .onDisappear {
            model.leaveRoom()
            model.panel.children.removeAll()
            if !model.hasWindow { openWindow(id: ControlView.id) }
        }
    }

    private func show(in content: RealityViewContent) {
        guard let scene = model.scene, scene.root.scene == nil else { return }
        for old in Array(content.entities) where old !== model.panel { content.remove(old) }
        content.add(scene.root)
        scene.entered()
    }

    /// 触れた瞬間から始まる（ボタンは、触れたら押し込まれる）。指で直接触れても、見てつまんでもよい。両手の動きが、手ごとに届く。
    private var hands: some Gesture {
        SpatialEventGesture()
            .updating($isTouching) { _, touching, _ in touching = true }
            .onChanged(follow)
            .onEnded(follow)
    }

    private func follow(_ events: SpatialEventCollection) {
        guard let scene = model.scene, let space else { return }
        for event in events {
            let hand = Hand(event.id, side: event.chirality.map { $0 == .left ? .left : .right })
            guard event.phase == .active else {
                letGo(hand)
                continue
            }
            guard let entity = event.targetedEntity, scene.contains(entity) else { continue }
            // 指の関節が見えていれば、ボタンに触れたことは `MachineScene.follow` が決める。ここでも受けると、2 度押したことになる
            if model.sensing?.seesHands == true, !scene.isPlacing, event.kind != .indirectPinch, scene.isKey(entity) { continue }
            touching.insert(hand)
            scene.touch(
                entity, at: space.convert(event.location3D, from: .local, to: .scene),
                turn: event.inputDevicePose.map { space.convert($0.pose3D.rotation, from: .local, to: .scene) }, by: hand)
        }
    }

    private func letGo(_ hand: Hand) {
        touching.remove(hand)
        model.scene?.letGo(by: hand)
    }
}
