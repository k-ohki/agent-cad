import SwiftUI

@main
struct WalkApp: App {
    @State private var model = WalkModel()
    /// 初めは周りをすべて部屋にする。本体のつまみ（Digital Crown）で、いつでも現実の景色を戻せる
    @State private var style: any ImmersionStyle = .progressive(0.3...1, initialAmount: 1)

    var body: some Scene {
        WindowGroup(id: EntranceView.id) {
            EntranceView().environment(model)
        }
        .defaultSize(width: 560, height: 460)
        .windowResizability(.contentSize)

        ImmersiveSpace(id: InsideView.id) {
            InsideView().environment(model)
        }
        .immersionStyle(selection: $style, in: .progressive(0.3...1, initialAmount: 1))
    }
}
