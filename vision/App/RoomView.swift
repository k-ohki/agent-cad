import MotionScene
import RealityKit
import SwiftUI

/// 部屋に実寸で出す。両手の動きを、部屋の座標にして `MachineScene` に渡すだけ。
struct RoomView: View {
    static let id = "room"

    @Environment(AppModel.self) private var model
    @State private var frames: EventSubscription?
    /// 手の座標を、部屋の座標に直すためのもの
    @State private var space: RealityViewContent?
    @GestureState private var isTouching = false

    var body: some View {
        RealityView { content in
            show(in: content)
            space = content
            frames = content.subscribe(to: SceneEvents.Update.self) { event in
                model.scene?.advance(event.deltaTime)
            }
        } update: { content in
            show(in: content)
        }
        .gesture(hands)
        // 動作が途中で取り消されたときも、必ず離す
        .onChange(of: isTouching) { _, touching in if !touching { model.scene?.letGo() } }
        .onAppear { model.isInRoom = true }
        .onDisappear {
            model.scene?.letGo()
            model.isInRoom = false
        }
    }

    private func show(in content: RealityViewContent) {
        guard let root = model.scene?.root, root.scene == nil else { return }
        for old in Array(content.entities) { content.remove(old) }
        content.add(root)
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
            guard event.phase == .active else {
                scene.letGo(by: event.id)
                continue
            }
            guard let entity = event.targetedEntity else { continue }
            scene.touch(
                entity, at: space.convert(event.location3D, from: .local, to: .scene),
                turn: event.inputDevicePose.map { space.convert($0.pose3D.rotation, from: .local, to: .scene) }, by: event.id)
        }
    }
}
