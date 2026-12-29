import CoreGraphics
import Foundation
import ImageIO
import Metal
import RealityKit
import Room
import Testing
import UniformTypeIdentifiers
import simd

@testable import RoomScene

let sample = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "../../../samples/Walk/4LDK.roomwalk").standardizedFileURL

/// 画面なしの RealityKit で、部屋の中からの 1 コマを撮る。
@MainActor
struct Camera {
    static let folder = ProcessInfo.processInfo.environment["PICTURES"].map { URL(filePath: $0) }
    let renderer = try! RealityRenderer()
    let target: any MTLTexture
    let eye = PerspectiveCamera()

    init(_ stage: RoomStage, width: Int = 1200, height: Int = 900) throws {
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm_srgb, width: width, height: height, mipmapped: false)
        d.usage = [.renderTarget, .shaderRead]
        d.storageMode = .shared
        target = try #require(MTLCreateSystemDefaultDevice()?.makeTexture(descriptor: d))
        eye.camera.fieldOfViewInDegrees = 75
        renderer.entities.append(stage.root)
        renderer.entities.append(eye)
        renderer.activeCamera = eye
    }

    func shoot(_ name: String, from: SIMD3<Float>, at: SIMD3<Float>) async throws -> [UInt8] {
        eye.look(at: at, from: from, relativeTo: nil)
        for _ in 0..<3 {
            let output = try RealityRenderer.CameraOutput(.singleProjection(colorTexture: target))
            try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, any Error>) in
                do { try renderer.updateAndRender(deltaTime: 0, cameraOutput: output, onComplete: { _ in done.resume() }) } catch { done.resume(throwing: error) }
            }
        }
        var bytes = [UInt8](repeating: 0, count: target.width * target.height * 4)
        target.getBytes(&bytes, bytesPerRow: target.width * 4, from: MTLRegionMake2D(0, 0, target.width, target.height), mipmapLevel: 0)
        if let folder = Self.folder {
            let info = CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.noneSkipFirst.rawValue
            let image = try #require(CGContext(
                data: &bytes, width: target.width, height: target.height, bitsPerComponent: 8, bytesPerRow: target.width * 4,
                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: info)?.makeImage())
            let file = try #require(CGImageDestinationCreateWithURL(folder.appending(path: "\(name).png") as CFURL, UTType.png.identifier as CFString, 1, nil))
            CGImageDestinationAddImage(file, image, nil)
            #expect(CGImageDestinationFinalize(file))
        }
        return bytes
    }
}

@MainActor @Test func pictures() async throws {
    let clock = ContinuousClock(), begin = clock.now
    let stage = try await RoomStage(file: sample)
    print("出力 読み込み", clock.now - begin, "三角形", stage.triangles, "初め", stage.start as Any)
    try await Task.sleep(for: .seconds(1))
    let camera = try Camera(stage), start = try #require(stage.start), eye = start.at + [0, 1.5, 0]
    _ = try await camera.shoot("start", from: eye, at: eye + [-sin(start.yaw), -0.1, -cos(start.yaw)])
    _ = try await camera.shoot("living", from: [4.4, 1.6, -4.6], at: [3.6, 1.0, 0])
    _ = try await camera.shoot("kitchen", from: [4.2, 1.6, -1.0], at: [2.5, 1.1, -4.5])
    _ = try await camera.shoot("hall", from: [4.2, 1.6, -5.6], at: [4.2, 1.3, -11])
    _ = try await camera.shoot("japanese", from: [5.2, 1.5, -3.2], at: [7, 0.6, -6])
    _ = try await camera.shoot("bedroom", from: [3.2, 1.6, -11.8], at: [1.2, 0.8, -14])
}

@MainActor @Test func doorsAndFurnitureMove() async throws {
    let stage = try await RoomStage(file: sample)
    let door = try #require(stage.root.children.first { $0.name.hasPrefix("door") && stage.target($0) == .door(0) })
    stage.toggle(door: 0, from: [3, 1.6, -2])
    for _ in 0..<100 { stage.advance(0.01) }
    #expect(simd_length(door.position) > 0.6)
    stage.toggle(door: 0, from: [3, 1.6, -2])
    for _ in 0..<100 { stage.advance(0.01) }
    #expect(simd_length(door.position) < 1e-5)

    let sofa = try #require(stage.root.children.first { stage.target($0) == .furniture(1) }), before = sofa.position
    stage.move(1, to: [before.x + 0.4, before.z], angle: 0.3, group: stage.riders(1))
    #expect(abs(sofa.position.x - before.x - 0.4) < 0.05)
    #expect(stage.root.children.contains { $0.name == "room" && $0.components.has(CollisionComponent.self) })
}

/// 移るときの幕は、そこから見える景色と同じ明るさ（まわり 4 方向の絵の平均との差が 15 % 以内。画面の値で）。
@MainActor @Test func theVeilIsAsBrightAsTheView() async throws {
    let stage = try await RoomStage(file: sample), camera = try Camera(stage, width: 320, height: 240)
    try await Task.sleep(for: .seconds(1))
    for (name, eye) in [("LDK", SIMD3<Float>(5.7, 1.6, -2.66)), ("廊下", [4.2, 1.6, -7]), ("ベッドの上", [2.8, 1.33, -13.2]), ("ソファ", [3.2, 1.13, -1.22])] {
        var sum = 0.0
        for d in [SIMD3<Float>(0, 0, -1), [1, 0, 0], [0, 0, 1], [-1, 0, 0]] {
            let bytes = try await camera.shoot("veil", from: eye, at: eye + d)
            for i in stride(from: 0, to: bytes.count, by: 4) { sum += 0.0722 * Double(bytes[i]) + 0.7152 * Double(bytes[i + 1]) + 0.2126 * Double(bytes[i + 2]) }
        }
        let view = sum / Double(4 * camera.target.width * camera.target.height) / 255
        let c = stage.tone(from: eye), veil = Double(simd_dot(c, [0.2126, 0.7152, 0.0722])), shown = 1.055 * pow(veil, 1 / 2.4) - 0.055
        print("出力", name, "景色", view, "幕", shown)
        #expect(abs(shown - view) < 0.15 * view, "\(name)")
    }
}
