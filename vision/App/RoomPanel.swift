import MotionScene
import SwiftUI

/// 部屋に出している間の操作パネル。ウィンドウはアプリから動かせないので、正面をふさがないよう、部屋の中のものとして左手側に置く。
struct RoomPanel: View {
    let model: AppModel
    let close: () -> Void

    var body: some View {
        VStack(spacing: 12) {
            HStack {
                Text(model.title).font(.title2)
                Spacer()
                Button("片付ける", systemImage: "xmark", action: close)
            }
            // メニューは、部屋の中のパネルからは開けないので、並べて出す
            HStack {
                ForEach(Sample.allCases) { sample in Button(sample.name) { Task { await model.open(sample) } } }
                Spacer()
            }
            .disabled(model.isLoading)
            if let error = model.error { Text(error).foregroundStyle(.red) }
            if let loading = model.loading {
                ProgressView("「\(loading)」を読み込んでいます…").frame(maxHeight: .infinity)
            } else if let scene = model.scene {
                MachineControls(model: model, scene: scene)
            }
        }
        .padding(20)
        .frame(width: 440, height: 600)
        .glassBackgroundEffect()
    }
}
