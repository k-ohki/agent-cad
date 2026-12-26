import Motion
import MotionScene
import SwiftUI
import UniformTypeIdentifiers

/// ファイルを開き、部屋に出す窓。部屋に出している間は閉じ、代わりに `RoomPanel` を部屋の中に出す。
struct ControlView: View {
    static let id = "controls"

    @Environment(AppModel.self) private var model
    @Environment(\.openImmersiveSpace) private var openRoom
    @Environment(\.dismissWindow) private var dismissWindow
    @State private var isChoosing = false

    var body: some View {
        @Bindable var model = model
        NavigationStack {
            Group {
                if let loading = model.loading {
                    ProgressView("「\(loading)」を読み込んでいます…")
                } else if let scene = model.scene {
                    MachineControls(model: model, scene: scene)
                } else {
                    ProgressView()
                }
            }
            .navigationTitle(model.title)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Menu("作例", systemImage: "shippingbox") {
                        ForEach(Sample.allCases) { sample in Button(sample.name) { Task { await model.open(sample) } } }
                    }
                    .disabled(model.isLoading)
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("開く…", systemImage: "folder") { isChoosing = true }.disabled(model.isLoading)
                }
                ToolbarItem(placement: .bottomOrnament) {
                    Button("部屋に置く") { Task { await enterRoom() } }
                    .disabled(model.scene == nil || model.isLoading)
                }
            }
        }
        .onAppear { model.hasWindow = true }
        .onDisappear { model.hasWindow = false }
        .task { if model.scene == nil, !model.isLoading { await model.open(.fridge) } }
        .onOpenURL(perform: show)
        .fileImporter(isPresented: $isChoosing, allowedContentTypes: [.cadScene]) { result in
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
        Task { if await model.open(url) { await enterRoom() } }
    }

    private func enterRoom() async {
        if !model.isInRoom {
            switch await openRoom(id: RoomView.id) {
            case .opened: break
            case .userCancelled: return
            default:
                model.error = "部屋に出せませんでした"
                return
            }
        }
        dismissWindow(id: Self.id)
    }
}

struct MachineControls: View {
    @Bindable var model: AppModel
    @Bindable var scene: MachineScene

    var body: some View {
        Form {
            Section("置き場所") {
                Button("目の前に置き直す", systemImage: "figure.stand") { model.bringInFront() }.disabled(!model.isInRoom)
                Stepper(value: $model.lift, in: -1...1, step: 0.01) {
                    LabeledContent("高さ") { Text("\(model.lift * 100, format: .number.precision(.fractionLength(0))) cm") }
                }
                Toggle("つまんで動かす", isOn: $scene.isPlacing)
                HStack {
                    Button("左へ回す", systemImage: "rotate.left") { scene.turn(degrees: 15) }
                    Button("右へ回す", systemImage: "rotate.right") { scene.turn(degrees: -15) }
                }
                .buttonStyle(.bordered)  // 付けないと、行を押したときに両方が効く
            }
            Section("動かす") {
                if scene.machine.takesCoins { LabeledContent("クレジット", value: scene.machine.credits, format: .number) }
                // 手順や力で動くものは、つまみでは動かせないので出さない
                ForEach(scene.machine.file.joints.filter { $0.kind == .button || scene.machine.isManual($0.id) }) {
                    JointRow(scene: scene, joint: $0)
                }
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
        case .button where scene.machine.isHeld(joint.id):
            Button {
            } label: {
                LabeledContent(joint.name) { if scene.machine.awaited == joint.id { Text("押している間、動く") } }
            }
            .buttonStyle(HoldStyle { $0 ? scene.press(joint.id) : scene.release(joint.id) })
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

/// 押している間と、離したときを知らせるボタン。
private struct HoldStyle: ButtonStyle {
    let changed: (Bool) -> Void

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .contentShape(.rect)
            .hoverEffect()
            .opacity(configuration.isPressed ? 0.6 : 1)
            .onChange(of: configuration.isPressed) { _, isPressed in changed(isPressed) }
    }
}

extension UTType {
    /// Info.plist で宣言している、書き出したもの 1 つ。
    static let cadScene = UTType(exportedAs: "io.github.agentcad.cadscene", conformingTo: .data)
}
