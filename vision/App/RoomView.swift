import MotionScene
import RealityKit
import SwiftUI

/// 部屋に実寸で出す。扉・ボタンへの手の動きは、部屋の座標にして `MachineScene` に渡すだけ。
struct RoomView: View {
    static let id = "room"

    @Environment(AppModel.self) private var model
    @State private var frames: EventSubscription?
    @GestureState private var isTouching = false

    var body: some View {
        RealityView { content in
            show(in: content)
            frames = content.subscribe(to: SceneEvents.Update.self) { event in
                model.scene?.advance(event.deltaTime)
            }
        } update: { content in
            show(in: content)
        }
        .gesture(hand)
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

    /// 触れた瞬間から始まる（ボタンは、触れたら押し込まれる）。指で直接触れても、見てつまんでもよい。
    private var hand: some Gesture {
        DragGesture(minimumDistance: 0)
            .targetedToAnyEntity()
            .updating($isTouching) { _, touching, _ in touching = true }
            .onChanged { value in
                let point = value.convert(value.location3D, from: .local, to: .scene)
                model.scene?.touch(value.entity, at: point)
            }
    }
}
