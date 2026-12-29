import Foundation
import RealityKit
import Room

extension Shadow {
    @MainActor func entity() async throws -> Entity {
        let texture = try await TextureResource(
            image: Surface.picture(bytes, Self.size, Self.size, alpha: true), options: .init(semantic: .color))
        var material = UnlitMaterial(applyPostProcessToneMap: false)
        material.color = .init(tint: .black, texture: .init(texture))
        material.blending = .transparent(opacity: .init(texture: .init(texture)))
        let size = high - low, e = ModelEntity(mesh: .generatePlane(width: size.x, depth: size.y), materials: [material])
        e.position = [(low.x + high.x) / 2, 0.004, (low.y + high.y) / 2]
        return e
    }
}
