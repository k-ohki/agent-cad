import Motion
import MotionScene
import SwiftUI
import UniformTypeIdentifiers

/// ファイルを開く・部屋に出す・置き場所を決める窓。手の届かない所も、ここから動かせる。
struct ControlView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openImmersiveSpace) private var openRoom
    @Environment(\.dismissImmersiveSpace) private var closeRoom
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    @State private var isChoosing = false
    @State private var id = UUID()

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
                    Menu("モデル", systemImage: "shippingbox") {
                        Section("作例") {
                            ForEach(Sample.allCases) { sample in Button(sample.name) { Task { await model.open(sample) } } }
                            files(model.bundled)
                        }
                        if !model.received.isEmpty {
                            Section("受け取ったもの") {
                                files(model.received)
                            }
                        }
                    }
                    .disabled(model.loading != nil)
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("開く…", systemImage: "folder") { isChoosing = true }.disabled(model.loading != nil)
                }
                ToolbarItem(placement: .bottomOrnament) {
                    Button(model.isInRoom ? "片付ける" : model.isOpeningRoom ? "部屋に出しています…" : "部屋に置く") {
                        Task { if model.isInRoom { await closeRoom() } else { await enterRoom() } }
                    }
                    .disabled(model.scene == nil || model.loading != nil || model.isOpeningRoom)
                }
            }
        }
        .task { if model.scene == nil, model.loading == nil { await model.open(.crane) } }
        .onChange(of: phase, initial: true) { model.findReceived() }  // 「ファイル」App で出し入れしたあとも合わせる
        // ファイルを開いたときなどに 2 つめのウィンドウができたら、閉じる
        .onAppear { if model.window == nil { model.window = id } else if model.window != id { dismiss() } }
        .onDisappear { if model.window == id { model.window = nil } }
        .handlesExternalEvents(preferring: ["*"], allowing: ["*"])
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

    private func files(_ urls: [URL]) -> some View {
        ForEach(urls, id: \.self) { url in
            Button(url.deletingPathExtension().lastPathComponent) { Task { await model.open(url) } }
        }
    }

    /// ファイルを選んだ・AirDrop などで受け取ったときは、そのまま部屋に出す。
    private func show(_ url: URL) {
        Task { if await model.open(url), !model.isInRoom { await enterRoom() } }
    }

    private func enterRoom() async {
        guard !model.isInRoom, !model.isOpeningRoom else { return }
        model.isOpeningRoom = true
        defer { model.isOpeningRoom = false }
        guard case .error = await openRoom(id: RoomView.id) else { return }
        // 重いものでは、失敗という返事が先に来て、そのあとで開くことがある。開き直しも読み直しもせず、待つ
        for _ in 0..<200 where !model.isInRoom { try? await Task.sleep(for: .milliseconds(100)) }
        if !model.isInRoom { model.error = "部屋に出せませんでした" }
    }
}

private struct MachineControls: View {
    @Bindable var model: AppModel
    @Bindable var scene: MachineScene

    var body: some View {
        Form {
            Section("置き場所") {
                Stepper(value: $model.lift, in: -3...3, step: 0.01) {
                    LabeledContent("高さ") { Text("\(model.lift * 100, format: .number.precision(.fractionLength(0))) cm") }
                }
                if scene.isScalable {
                    Picker("大きさ", selection: .init(get: { scene.scale }, set: { scene.resize(to: $0) })) {
                        ForEach(MachineScene.scales, id: \.self) { Text(Self.name(ofScale: $0)) }
                    }
                }
                Toggle(isOn: $scene.isPlacing) {
                    Text("つまんで配置")
                    Text(scene.isPlacing ? "片手でつまむと床に沿って動き、両手でつまむと高さと向きも変わります。置けたら切ると、操作できます" : "入れると、全体をつまんで動かせます")
                }
                HStack {
                    Button("左へ回す", systemImage: "rotate.left") { scene.turn(degrees: 15) }
                    Button("右へ回す", systemImage: "rotate.right") { scene.turn(degrees: -15) }
                }
                .buttonStyle(.bordered)  // 付けないと、行を押したときに両方が効く
            }
            Section("動かす") {
                if scene.machine.takesCoins { LabeledContent("クレジット", value: scene.machine.credits, format: .number) }
                if scene.machine.file.joints.isEmpty, scene.machine.file.bodies?.isEmpty != false {
                    Text("手で動かせる所はありません").foregroundStyle(.secondary)
                }
                // 手順や力で動くものは、つまみでは動かせないので出さない
                ForEach(scene.machine.file.joints.filter { $0.kind == .button || scene.machine.isManual($0.id) }) {
                    JointRow(scene: scene, joint: $0)
                }
                Button("リセット（読み込み直す）", systemImage: "arrow.counterclockwise") { Task { await model.reload() } }
            }
        }
    }
}

extension MachineControls {
    private static func name(ofScale scale: Float) -> String {
        scale == 1 ? "実寸" : scale > 1 ? "\(Int(scale)) 倍" : "1/\(Int((1 / scale).rounded()))"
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
