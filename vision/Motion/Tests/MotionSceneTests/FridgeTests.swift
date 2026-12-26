import CoreGraphics
import Foundation
import ImageIO
import Metal
import RealityKit
import Testing
import UniformTypeIdentifiers
import simd

@testable import MotionScene

/// 作例の冷蔵庫を Mac の RealityKit で開き、手の動きを与えて、物体の位置を寸法からの値と比べる。
/// 環境変数 PICTURES にフォルダを渡すと、そのときの画像も置く。
@MainActor
@Suite(.serialized)
struct FridgeTests {
    static let file = URL(filePath: #filePath)
        .deletingLastPathComponent().appending(path: "../../../samples/Fridge/Fridge.cadscene").standardized

    /// 扉の軸（build_fridge.py の蝶番のピン）と、軸から取っ手の中心までの腕（m）。
    static let pivot = SIMD3<Float>(0.338, 0, 0.282)
    static let arm = SIMD3<Float>(-0.315 - 0.338, 1.075, 0.367 - 0.282)

    private func scene() async throws -> MachineScene { try await MachineScene(file: Self.file) }

    private func handle(_ degrees: Float) -> SIMD3<Float> {
        Self.pivot + simd_quatf(angle: degrees * .pi / 180, axis: [0, 1, 0]).act(Self.arm)
    }

    private func part(_ name: String, _ s: MachineScene) throws -> Entity { try #require(s.root.findEntity(named: "\(name)_1")) }

    private func openDoor(_ s: MachineScene, to degrees: Float) throws {
        let grip = try part("DoorHandle", s)
        for a in stride(from: 0, through: degrees, by: 5) { s.touch(grip, at: s.root.convert(position: handle(a), to: nil)) }
        s.letGo()
    }

    @Test func handOpensTheDoorWhereverTheFridgeStands() async throws {
        let s = try await scene()
        s.root.position = [1, 0, -2]
        s.turn(degrees: 30)
        try openDoor(s, to: 90)
        #expect(abs(s.machine.value("Motion1") - 90) < 1e-3)
        let panel = try part("Panel", s).visualBounds(relativeTo: s.root)
        // パネル（x ±125、y 1345〜1500、z 325〜329.4 mm）が、軸のまわりに 90° 回った所
        #expect(simd_distance(panel.min, [0.338 + 0.043, 1.345, 0.282 + 0.213]) < 1e-3)
        #expect(simd_distance(panel.max, [0.338 + 0.0474, 1.5, 0.282 + 0.463]) < 1e-3)
        #expect(s.machine.isOpen("Motion1"))
        try await picture(s, "door")
    }

    @Test func drawerComesOut() async throws {
        let s = try await scene()
        let grip = try part("DrawerHandle", s)
        let before = grip.visualBounds(relativeTo: nil).center
        s.touch(grip, at: before)
        s.touch(grip, at: before + [0.1, 0.05, 0.3])
        s.letGo()
        #expect(simd_distance(grip.visualBounds(relativeTo: nil).center, before + [0, 0, 0.3]) < 1e-4)
        try await picture(s, "drawer")
    }

    @Test func keysLightTheirLamps() async throws {
        let s = try await scene()
        let key = try part("KeyCool", s), lamp = try part("LampCool", s)
        func isLit() -> Bool {
            lamp.descendants.compactMap { $0.components[ModelComponent.self] }.allSatisfy { $0.materials.allSatisfy { $0 is UnlitMaterial } }
        }
        #expect(!isLit())
        let before = key.visualBounds(relativeTo: nil).center
        s.touch(key, at: before)
        s.advance(1)
        #expect(simd_distance(key.visualBounds(relativeTo: nil).center, before - [0, 0, 0.004]) < 1e-5)
        s.letGo()
        s.advance(1)
        #expect(simd_distance(key.visualBounds(relativeTo: nil).center, before) < 1e-5)
        #expect(isLit())
        try await picture(s, "lamp", from: [0.1, 1.45, 0.9], at: [0, 1.42, 0.3])
        s.push("Motion3")
        s.advance(1)
        #expect(!isLit())
    }

    @Test func placingMovesTheWholeOnTheFloor() async throws {
        let s = try await scene()
        s.isPlacing = true
        let door = try part("Door", s)
        s.touch(door, at: [0, 1, 0])
        s.touch(door, at: [0.4, 1.7, -0.2])
        s.letGo()
        #expect(simd_distance(s.root.position, [0.4, 0, -0.2]) < 1e-6)
        #expect(s.machine.value("Motion1") == 0)
    }

    /// 手前から棚の上面（y = 968 mm）へ向かう光線が、閉じていれば扉に、開いていれば棚に当たる（箱が手をさえぎらない）。
    @Test func handReachesInsideTheOpenDoor() async throws {
        let s = try await scene()
        let renderer = try RealityRenderer()
        renderer.entities.append(s.root)
        func hit() throws -> String? {
            try renderer.update(0.1)  // 当たり判定は、1 コマ進めたあとの位置で決まる
            let found = s.root.scene?.raycast(from: [0, 1.2, 1], to: [0, 0.93, -0.144], query: .nearest).first
            return found.flatMap { s.partName(of: $0.entity) }
        }
        #expect(try hit() == "Door_1")
        try openDoor(s, to: 105)
        #expect(try hit() == "Shelves_1")
    }

    // MARK: 画像

    private func texture(_ w: Int = 900, _ h: Int = 1100) throws -> any MTLTexture {
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm_srgb, width: w, height: h, mipmapped: false)
        d.usage = [.renderTarget, .shaderRead]
        d.storageMode = .shared
        return try #require(MTLCreateSystemDefaultDevice()?.makeTexture(descriptor: d))
    }

    private func draw(_ renderer: RealityRenderer, _ t: any MTLTexture) async throws {
        let output = try RealityRenderer.CameraOutput(.singleProjection(colorTexture: t))
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, any Error>) in
            do {
                try renderer.updateAndRender(deltaTime: 0.1, cameraOutput: output, onComplete: { _ in done.resume() })
            } catch {
                done.resume(throwing: error)
            }
        }
    }

    private func picture(
        _ s: MachineScene, _ name: String, from eye: SIMD3<Float> = [-1.5, 1.9, 2.6], at target: SIMD3<Float> = [0.1, 0.9, 0.2]
    ) async throws {
        guard let folder = ProcessInfo.processInfo.environment["PICTURES"] else { return }
        let renderer = try RealityRenderer(), t = try texture()
        s.root.transform = .identity
        renderer.entities.append(s.root)
        let camera = PerspectiveCamera(), sun = DirectionalLight(), fill = DirectionalLight()
        camera.look(at: target, from: eye, relativeTo: nil)
        sun.light.intensity = 3000
        sun.look(at: .zero, from: [-1, 2, 3], relativeTo: nil)
        fill.light.intensity = 1200
        fill.look(at: .zero, from: [2, 1, 2], relativeTo: nil)
        for e in [camera, sun, fill] { renderer.entities.append(e) }
        renderer.activeCamera = camera
        renderer.cameraSettings.colorBackground = .color(CGColor(gray: 0.55, alpha: 1))
        for _ in 0..<3 { try await draw(renderer, t) }  // 形と材質が GPU に届くまで
        var bytes = [UInt8](repeating: 0, count: t.width * t.height * 4)
        t.getBytes(&bytes, bytesPerRow: t.width * 4, from: MTLRegionMake2D(0, 0, t.width, t.height), mipmapLevel: 0)
        let info = CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.noneSkipFirst.rawValue
        let image = try #require(
            CGContext(
                data: &bytes, width: t.width, height: t.height, bitsPerComponent: 8, bytesPerRow: t.width * 4,
                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: info)?.makeImage())
        let url = URL(filePath: folder).appending(path: "\(name).png")
        let file = try #require(CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil))
        CGImageDestinationAddImage(file, image, nil)
        #expect(CGImageDestinationFinalize(file))
    }
}

extension Entity {
    fileprivate var descendants: [Entity] { [self] + children.flatMap(\.descendants) }
}
