import Motion
import MotionScene
import SwiftUI
import UniformTypeIdentifiers

/// ファイルを開く・部屋に出す・置き場所を決める窓。手の届かない所も、ここから動かせる。
struct ControlView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openImmersiveSpace) private var openRoom
    @Environment(\.dismissImmersiveSpace) private var closeRoom
    @State private var isChoosing = false

    var body: some View {
        @Bindable var model = model
        NavigationStack {
            Group {
                if let scene = model.scene {
                    MachineControls(scene: scene)
                } else {
                    ProgressView()
                }
            }
            .navigationTitle(model.scene?.machine.file.name ?? "AgentCAD")
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("開く…", systemImage: "folder") { isChoosing = true }.disabled(model.isLoading)
                }
                ToolbarItem(placement: .bottomOrnament) {
                    Button(model.isInRoom ? "片付ける" : "部屋に置く") {
                        Task { if model.isInRoom { await closeRoom() } else { await enterRoom() } }
                    }
                    .disabled(model.scene == nil)
                }
            }
        }
        .task { if model.scene == nil, !model.isLoading { await model.openSample() } }
        .onOpenURL(perform: show)
        .fileImporter(isPresented: $isChoosing, allowedContentTypes: [.cadScene, .folder]) { result in
            switch result {
            case .success(let url): show(url)
            case .failure(let error): model.error = error.localizedDescription
            }
        }
        .alert("開けません", isPresented: .init(get: { model.error != nil }, set: { if !$0 { model.error = nil } })) {
        } message: {
            Text(model.error ?? "")
        }
    }

    /// ファイルを選んだ・AirDrop などで受け取ったときは、そのまま部屋に出す。
    private func show(_ url: URL) {
        Task { if await model.open(url), !model.isInRoom { await enterRoom() } }
    }

    private func enterRoom() async {
        if case .error = await openRoom(id: RoomView.id) { model.error = "部屋に出せませんでした" }
    }
}

private struct MachineControls: View {
    @Bindable var scene: MachineScene

    var body: some View {
        Form {
            Section("置き場所") {
                Toggle("つまんで動かす", isOn: $scene.isPlacing)
                HStack {
                    Button("左へ回す", systemImage: "rotate.left") { scene.turn(degrees: 15) }
                    Button("右へ回す", systemImage: "rotate.right") { scene.turn(degrees: -15) }
                }
                .buttonStyle(.bordered)  // 付けないと、行を押したときに両方が効く
            }
            Section("動かす") {
                ForEach(scene.machine.file.joints) { JointRow(scene: scene, joint: $0) }
                Button("全部を元に戻す", systemImage: "arrow.counterclockwise") { scene.reset() }
            }
        }
    }
}

private struct JointRow: View {
    let scene: MachineScene
    let joint: Joint

    var body: some View {
        switch joint.kind {
        case .button:
            Button { scene.push(joint.id) } label: {
                LabeledContent(joint.name) {
                    if joint.latching == true { Text(scene.machine.isOn(joint.id) ? "入" : "切") }
                }
            }
        case .hinge, .slide:
            LabeledContent(joint.name) {
                Slider(value: .init(get: { scene.machine.value(joint.id) }, set: { scene.set(joint.id, to: $0) }),
                       in: joint.min...joint.max)
                .accessibilityLabel(joint.name)
                Text(scene.machine.value(joint.id), format: .number.precision(.fractionLength(0)))
                    + Text(joint.kind == .hinge ? "°" : " mm")
            }
        }
    }
}

extension UTType {
    /// Info.plist で宣言している、書き出したもの 1 つ（フォルダ）。
    static let cadScene = UTType(exportedAs: "io.github.agentcad.cadscene", conformingTo: .package)
}
