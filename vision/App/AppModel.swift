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
    private(set) var isLoading = false
    var error: String?
    var isInRoom = false

    /// `.cadscene` を開く。今のものは、読めたときだけ替える。戻り値は、読めたかどうか。
    @discardableResult
    func open(_ url: URL) async -> Bool {
        isLoading = true
        defer { isLoading = false }
        // アプリの外のファイルは、読む間だけ許可を得る（アプリの中のものなら false が返るだけ）
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        do {
            let next = try await MachineScene(file: url)
            next.root.transform = scene?.root.transform ?? Self.inFront
            scene = next
            return true
        } catch {
            self.error = error.localizedDescription
            return false
        }
    }

    func open(_ sample: Sample) async {
        guard let url = Bundle.main.url(forResource: sample.rawValue, withExtension: MachineScene.fileExtension) else { return }
        await open(url)
    }

    /// 立っている所から 1.6 m 先の床。正面の窓を隠さないように右へずらし、こちらへ向ける。
    private static let inFront = Transform(
        rotation: simd_quatf(angle: -.pi / 6, axis: [0, 1, 0]), translation: [0.8, 0, -1.4])
}
