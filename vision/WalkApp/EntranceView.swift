import SwiftUI

/// 入口の窓。部屋に入ると閉じ、出ると戻る。
struct EntranceView: View {
    static let id = "entrance"

    @Environment(WalkModel.self) private var model
    @Environment(\.openImmersiveSpace) private var enter
    @Environment(\.dismissWindow) private var dismissWindow
    @State private var isEntering = false
    @State private var failed = false

    var body: some View {
        @Bindable var model = model
        VStack(spacing: 24) {
            Text("4LDK").font(.extraLargeTitle)
            Text("LDK・和室・洋室 3 部屋。実物の大きさで歩けます。").foregroundStyle(.secondary)
            VStack(alignment: .leading, spacing: 12) {
                Label("行きたい床・ソファ・ベッドを見て、短くつまむ", systemImage: "figure.walk")
                Label("ドア・引き戸・窓を見て、短くつまむと開閉", systemImage: "door.left.hand.open")
                Label("家具はつまんだまま動かす。両手でつまむと回る", systemImage: "sofa")
                Label("壁か天井をつまむと、メニュー", systemImage: "list.bullet")
            }
            Toggle("座って使う（立った目の高さで見る）", isOn: $model.isTall).frame(maxWidth: 400)
            if let error = model.error {
                Text(error).foregroundStyle(.red)
            } else {
                Button {
                    Task { await open() }
                } label: {
                    if model.stage == nil { ProgressView().padding(.horizontal, 40) } else { Text("部屋に入る").padding(.horizontal, 24) }
                }
                .controlSize(.extraLarge)
                .disabled(model.stage == nil || isEntering || model.isInside)
            }
        }
        .padding(40)
        .frame(width: 560)
        .task { await model.load() }
        .alert("部屋に入れませんでした", isPresented: $failed) {}
    }

    private func open() async {
        isEntering = true
        defer { isEntering = false }
        if case .opened = await enter(id: InsideView.id) { dismissWindow(id: Self.id) } else { failed = true }
    }
}
