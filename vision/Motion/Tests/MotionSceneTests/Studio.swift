import CoreGraphics
import Foundation
import ImageIO
import Metal
import RealityKit
import Testing
import UniformTypeIdentifiers
import simd

@testable import MotionScene

/// 画面なしの RealityKit で、1 コマを画像にする。
@MainActor
struct Studio {
    /// 画像を置くフォルダ。環境変数 PICTURES で渡したときだけ撮る。
    static let folder = ProcessInfo.processInfo.environment["PICTURES"].map { URL(filePath: $0) }

    let renderer: RealityRenderer
    private let target: any MTLTexture
    private let camera = PerspectiveCamera()

    init(_ renderer: RealityRenderer, width: Int = 900, height: Int = 1100) throws {
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm_srgb, width: width, height: height, mipmapped: false)
        d.usage = [.renderTarget, .shaderRead]
        d.storageMode = .shared
        target = try #require(MTLCreateSystemDefaultDevice()?.makeTexture(descriptor: d))
        self.renderer = renderer
        let sun = DirectionalLight(), fill = DirectionalLight()
        sun.light.intensity = 3000
        sun.look(at: .zero, from: [-1, 2, 3], relativeTo: nil)
        fill.light.intensity = 1200
        fill.look(at: .zero, from: [2, 1, 2], relativeTo: nil)
        for e in [camera, sun, fill] { renderer.entities.append(e) }
        renderer.activeCamera = camera
        renderer.lighting.resource = try Self.room()
        renderer.cameraSettings.colorBackground = .color(CGColor(gray: 0.55, alpha: 1))
    }

    /// 金属やガラスに映り込む部屋: 明るい天井、壁、暗めの床。
    private static func room() throws -> EnvironmentResource {
        let space = CGColorSpace(name: CGColorSpace.sRGB)!
        let info = CGImageAlphaInfo.premultipliedLast.rawValue
        let picture = try #require(
            CGContext(data: nil, width: 512, height: 256, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: info))
        for (gray, from, height) in [(0.35, 0, 110), (0.7, 110, 80), (0.95, 190, 66)] as [(CGFloat, Int, Int)] {
            picture.setFillColor(CGColor(gray: gray, alpha: 1))
            picture.fill(CGRect(x: 0, y: from, width: 512, height: height))
        }
        return try EnvironmentResource(equirectangular: #require(picture.makeImage()))
    }

    /// 動かしていないものを 1 枚撮る。
    static func shoot(_ scene: MachineScene, _ name: String, from eye: SIMD3<Float>, at centre: SIMD3<Float>) async throws {
        guard folder != nil else { return }
        scene.root.transform = .identity
        let renderer = try RealityRenderer()
        renderer.entities.append(scene.root)
        let studio = try Studio(renderer)
        for _ in 0..<2 { try await studio.draw() }  // 形と材質が GPU に届くまで
        try await studio.save(name, from: eye, at: centre)
    }

    /// 時間を進めずに撮る。
    func save(_ name: String, from eye: SIMD3<Float>, at centre: SIMD3<Float>) async throws {
        guard let folder = Self.folder else { return }
        camera.look(at: centre, from: eye, relativeTo: nil)
        try await draw()
        var bytes = [UInt8](repeating: 0, count: target.width * target.height * 4)
        target.getBytes(
            &bytes, bytesPerRow: target.width * 4, from: MTLRegionMake2D(0, 0, target.width, target.height), mipmapLevel: 0)
        let info = CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.noneSkipFirst.rawValue
        let image = try #require(
            CGContext(
                data: &bytes, width: target.width, height: target.height, bitsPerComponent: 8, bytesPerRow: target.width * 4,
                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: info)?.makeImage())
        let url = folder.appending(path: "\(name).png")
        let file = try #require(CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil))
        CGImageDestinationAddImage(file, image, nil)
        #expect(CGImageDestinationFinalize(file))
    }

    private func draw() async throws {
        let output = try RealityRenderer.CameraOutput(.singleProjection(colorTexture: target))
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, any Error>) in
            do {
                try renderer.updateAndRender(deltaTime: 0, cameraOutput: output, onComplete: { _ in done.resume() })
            } catch {
                done.resume(throwing: error)
            }
        }
    }
}
