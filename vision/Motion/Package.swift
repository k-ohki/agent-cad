// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Motion",
    platforms: [.macOS(.v15), .visionOS(.v2)],
    products: [.library(name: "MotionScene", targets: ["Motion", "MotionScene"])],
    targets: [
        // 動きの計算だけ。画面にも RealityKit にも依存しない
        .target(name: "Motion"),
        // RealityKit の物体とのつなぎ。Mac の RealityKit でも動くので、`swift test` で確かめられる
        .target(name: "MotionScene", dependencies: ["Motion"]),
        .testTarget(name: "MotionTests", dependencies: ["Motion"]),
        .testTarget(name: "MotionSceneTests", dependencies: ["MotionScene"]),
    ]
)
