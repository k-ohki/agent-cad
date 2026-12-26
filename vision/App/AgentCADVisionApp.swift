import SwiftUI

@main
struct AgentCADVisionApp: App {
    @State private var model = AppModel()

    var body: some Scene {
        WindowGroup(id: ControlView.id) {
            ControlView().environment(model)
        }
        .defaultSize(width: 480, height: 640)

        ImmersiveSpace(id: RoomView.id) {
            RoomView().environment(model)
        }
        .immersionStyle(selection: .constant(.mixed), in: .mixed)
    }
}
