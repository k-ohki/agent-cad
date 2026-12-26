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
    /// 部屋の中の操作パネルを付ける所
    @ObservationIgnored let panel = Entity()
    /// ウィンドウが出ているか
    @ObservationIgnored var hasWindow = false
    /// 最後に開こうとしたもの。先に始めた読み込みが後から終わっても、上書きしない
    @ObservationIgnored private var request = 0
    /// 頭の位置が分かり次第、目の前に置く
    @ObservationIgnored private var awaitsHead = false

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
            // 大きさが違うので、前のものと同じ所には出さない（人が中に入ることがある）
            (scene, self.title, error) = (next, title, nil)
            place(before: Self.standing)
            awaitsHead = true
            return true
        } catch {
            // 別のものを選んだ・画面を閉じたための中断は、失敗ではない
            if mine == request, !(error is CancellationError) { self.error = error.localizedDescription }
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
                place(before: head)
            }
            if sensing.seesHands { for (side, pose) in sensing.poses { scene.follow(side, pose) } }
        }
        scene.advance(seconds)
    }

    /// 頭の位置が分かるまでの仮の値: 部屋の原点に立ち、前を向いている
    private static let standing = Transform(translation: [0, 1.5, 0]).matrix

    /// 物は真正面に、操作パネルは左手側に置く。
    private func place(before head: simd_float4x4) {
        guard let scene else { return }
        scene.root.transform = Placement.inFront(of: head, floor: (sensing?.floor ?? 0) + lift, front: scene.front)
        panel.transform = Placement.panel(of: head)
    }

    /// 高さを、床に合わせる。
    func stand() { scene?.root.position.y = (sensing?.floor ?? 0) + lift }
}
