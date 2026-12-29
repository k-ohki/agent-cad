// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Room",
    platforms: [.macOS(.v15), .visionOS(.v2)],
    products: [.library(name: "RoomScene", targets: ["Room", "RoomScene"])],
    targets: [
        // 部屋のデータ・当たり・光・家具の配置。画面にも RealityKit にも依存しない。
        // 頂点ごとの計算が多く、最適化しないと開くのに何十秒もかかるので、Debug でも最適化する
        .target(name: "Room", swiftSettings: [.unsafeFlags(["-O"])]),
        // RealityKit の物体とのつなぎ。Mac の RealityKit でも動くので、`swift test` で確かめられる
        .target(name: "RoomScene", dependencies: ["Room"]),
        .testTarget(name: "RoomTests", dependencies: ["Room"]),
        .testTarget(name: "RoomSceneTests", dependencies: ["RoomScene"]),
    ]
)
