import Foundation
import MotionScene
import Observation
import RealityKit

/// アプリに入っている作例。
enum Sample: String, CaseIterable, Identifiable {
    case crane = "Crane", fridge = "Fridge"

    var id: Self { self }
    var name: String {
        switch self {
        case .fridge: "冷蔵庫"
        case .crane: "クレーンゲーム"
        }
    }
}

/// 開いているもの 1 つと、部屋に出ているかどうか。
@MainActor
@Observable
final class AppModel {
    private(set) var scene: MachineScene?
    /// 部屋に置く土台。替えるときは、この上の物を入れ替えるだけで、画面の更新を待たない
    @ObservationIgnored let stage = Entity()
    /// 画面の題名。作例の名前か、選んだファイルの名前
    private(set) var title = "AgentCAD"
    /// 読んでいるものの題名。読んでいなければ nil
    private(set) var loading: String?
    var error: String?
    private(set) var isInRoom = false
    /// 部屋を開いている途中。この間にもう一度開こうとすると、失敗したことにされる
    var isOpeningRoom = false
    /// 出ているウィンドウ。1 つだけにする
    @ObservationIgnored var window: UUID?
    /// 部屋に出ている間だけある
    private(set) var sensing: RoomSensing?
    /// 床からの高さ（m）。両手で持ち上げるか、ウィンドウで直す。床を読めないときや、読んだ床がずれているときにも使う
    var lift: Float = 0 { didSet { stand() } }
    /// `App/Models` に置いてビルドしたもの（名前の順）。題名はファイルの名前
    let bundled: [URL] = (Bundle.main.urls(forResourcesWithExtension: MachineScene.fileExtension, subdirectory: nil) ?? [])
        .filter { Sample(rawValue: $0.deletingPathExtension().lastPathComponent) == nil }
        .sorted { $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending }
    /// 受け取ったもの（新しい順）。次からは一覧で選べる
    private(set) var received: [URL] = []
    @ObservationIgnored private var file: URL?
    /// 最後に開こうとしたもの。先に始めた読み込みが後から終わっても、上書きしない
    @ObservationIgnored private var request = 0

    /// `.cadscene` を開く。今のものは、読めたときだけ替える。戻り値は、読めたかどうか。
    @discardableResult
    func open(_ url: URL, title: String? = nil) async -> Bool {
        let title = title ?? url.deletingPathExtension().lastPathComponent
        request += 1
        let mine = request
        loading = title
        defer { if mine == request { loading = nil } }
        // アプリの外のファイルは、読む間だけ許可を得る（アプリの中のものなら false が返るだけ）
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        do {
            let next = try await MachineScene(file: url)
            guard mine == request else { return false }
            scene?.letGo()
            scene?.root.removeFromParent()
            (scene, file, self.title) = (next, keep(url), title)
            stage.addChild(next.root)
            next.entered()
            lift = 0
            place()
            return true
        } catch {
            if mine == request { self.error = error.localizedDescription }
            return false
        }
    }

    func open(_ sample: Sample) async {
        guard let url = Bundle.main.url(forResource: sample.rawValue, withExtension: MachineScene.fileExtension) else {
            error = "作例「\(sample.name)」がアプリに入っていません"
            return
        }
        await open(url, title: sample.name)
    }

    /// 受け取ったファイルを、アプリの書類のフォルダに写す（同じ名前は新しいほうにする）。「ファイル」App からも見え、入れたり消したりできる。
    private func keep(_ url: URL) -> URL {
        let folder = URL.documentsDirectory, files = FileManager.default
        let from = url.resolvingSymlinksInPath(), home = folder.resolvingSymlinksInPath()
        defer { findReceived() }
        guard from.deletingLastPathComponent().path != home.path, !from.path.hasPrefix(Bundle.main.bundleURL.resolvingSymlinksInPath().path)
        else { return url }
        let kept = folder.appending(path: url.lastPathComponent), fresh = URL.temporaryDirectory.appending(path: UUID().uuidString)
        do {
            try files.copyItem(at: url, to: fresh)
            _ = try files.replaceItemAt(kept, withItemAt: fresh)
        } catch {
            return url  // 写せなくても、今は見られる
        }
        // AirDrop などが置いていった写し
        if from.path.hasPrefix(home.appending(path: "Inbox").path) { try? files.removeItem(at: url) }
        return kept
    }

    func findReceived() {
        let key = URLResourceKey.contentModificationDateKey
        let all = try? FileManager.default.contentsOfDirectory(at: .documentsDirectory, includingPropertiesForKeys: [key])
        func date(_ url: URL) -> Date { (try? url.resourceValues(forKeys: [key]).contentModificationDate) ?? .distantPast }
        received = (all ?? []).filter { $0.pathExtension == MachineScene.fileExtension }.sorted { date($0) > date($1) }
    }

    /// 開いたときの状態に戻す。ファイルを読み直すだけなので、置き場所も、物理も、残るものは無い。
    func reload() async {
        if let file { await open(file, title: title) }
    }

    /// 部屋に出している間、呼び続ける。
    func stayInRoom() async {
        let sensing = RoomSensing()
        (self.sensing, isInRoom) = (sensing, true)
        place()
        await sensing.run()
    }

    func leaveRoom() {
        scene?.letGo()
        (sensing, isInRoom) = (nil, false)
    }

    /// 1 コマ進める。
    func advance(_ seconds: Double) {
        guard let scene else { return }
        if let sensing, sensing.seesHands { for (side, pose) in sensing.poses { scene.follow(side, pose) } }
        scene.advance(seconds)
    }

    /// 正面のウィンドウの右、1.6 m 先に、こちらへ向けて置く。そこから、つまんで好きな所へ動かせる。
    private func place() {
        scene?.root.orientation = simd_quatf(angle: -.pi / 6, axis: [0, 1, 0])
        scene?.foot = [0.8, 0, -1.4]
        scene?.isPlacing = true
        stand()
    }

    /// 底の高さを、床に合わせる。
    func stand() { scene?.foot.y = (sensing?.floor ?? 0) + lift }

    /// 両手で変えた高さを覚える。床を測り直しても、床からの高さが変わらないように。
    func noteHeight() {
        guard let scene else { return }
        let now = scene.foot.y - (sensing?.floor ?? 0)
        if abs(now - lift) > 1e-4 { lift = now }
    }
}
