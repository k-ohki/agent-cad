import Foundation
import MotionScene
import Observation
import RealityKit

/// アプリに入っている作例。
enum Sample: String, CaseIterable, Identifiable {
    case fridge = "Fridge", crane = "Crane"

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
    /// 画面の題名。作例の名前か、選んだファイルの名前
    private(set) var title = "AgentCAD"
    /// 読んでいるものの題名。読んでいなければ nil
    private(set) var loading: String?
    var isLoading: Bool { loading != nil }
    var error: String?
    private(set) var isInRoom = false
    /// 部屋に出ている間だけある
    private(set) var sensing: RoomSensing?
    /// 床からの高さを手で直した分（m）。床を読めないときや、読んだ床がずれているときに使う
    var lift: Float = 0 { didSet { stand() } }
    /// 頭の位置が分かり次第、目の前に置く
    @ObservationIgnored private var awaitsHead = false

    /// `.cadscene` を開く。今のものは、読めたときだけ替える。戻り値は、読めたかどうか。
    @discardableResult
    func open(_ url: URL, title: String? = nil) async -> Bool {
        let title = title ?? url.deletingPathExtension().lastPathComponent
        loading = title
        defer { loading = nil }
        // アプリの外のファイルは、読む間だけ許可を得る（アプリの中のものなら false が返るだけ）
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        do {
            let next = try await MachineScene(file: url)
            // 大きさが違うので、前のものと同じ所には出さない（人が中に入ることがある）
            next.root.transform = Placement.inFront(of: matrix_identity_float4x4, floor: lift, front: next.front)
            awaitsHead = true
            (scene, self.title) = (next, title)
            return true
        } catch {
            self.error = error.localizedDescription
            return false
        }
    }

    func open(_ sample: Sample) async {
        guard let url = Bundle.main.url(forResource: sample.rawValue, withExtension: MachineScene.fileExtension) else { return }
        await open(url, title: sample.name)
    }

    /// 部屋に出している間、呼び続ける。出すたびに、そのとき着けている人の目の前に置く。
    func stayInRoom() async {
        let sensing = RoomSensing()
        (self.sensing, isInRoom, awaitsHead) = (sensing, true, true)
        await sensing.run()
    }

    func leaveRoom() {
        scene?.letGo()
        (sensing, isInRoom) = (nil, false)
    }

    /// 今いる所の目の前に、置き直す。
    func bringInFront() { awaitsHead = true }

    /// 1 コマ進める。
    func advance(_ seconds: Double) {
        guard let scene else { return }
        if let sensing {
            if awaitsHead, let head = sensing.head {
                awaitsHead = false
                scene.letGo()
                scene.root.transform = Placement.inFront(of: head, floor: (sensing.floor ?? 0) + lift, front: scene.front)
            }
            if sensing.seesHands { for (side, pose) in sensing.poses { scene.follow(side, pose) } }
        }
        scene.advance(seconds)
    }

    /// 高さを、床に合わせる。
    func stand() { scene?.root.position.y = (sensing?.floor ?? 0) + lift }
}
