import Foundation

/// 圧縮していない zip を読む。`.cadscene` は AgentCAD がこの形で書く（iOS・visionOS に、zip を読む公開の API は無い）。
struct Archive {
    private let bytes: Data
    private let entries: [String: Range<Int>]

    init(_ data: Data) throws {
        let bytes = Data(data)  // 添字を 0 から始める
        func number(_ at: Int, _ size: Int) throws -> Int {
            guard at >= 0, at + size <= bytes.count else { throw Archive.broken }
            return (0..<size).reduce(0) { $0 | Int(bytes[at + $1]) << (8 * $1) }
        }
        // 終わりの記録は、後ろから探す（後ろに付くコメントは 65,535 バイトまで）
        let last = bytes.count - 22
        guard last >= 0, let end = try stride(from: last, through: max(0, last - 0xffff), by: -1).first(where: { try number($0, 4) == 0x0605_4b50 })
        else { throw Archive.broken }
        var entries: [String: Range<Int>] = [:]
        var at = try number(end + 16, 4)
        for _ in 0..<(try number(end + 10, 2)) {
            guard try number(at, 4) == 0x0201_4b50 else { throw Archive.broken }
            guard try number(at + 10, 2) == 0 else { throw MotionError("圧縮した cadscene は読めません。AgentCAD で書き出し直してください") }
            let size = try number(at + 24, 4), nameLength = try number(at + 28, 2), head = try number(at + 42, 4)
            guard at + 46 + nameLength <= bytes.count, try number(head, 4) == 0x0403_4b50 else { throw Archive.broken }
            let name = String(decoding: bytes[at + 46..<at + 46 + nameLength], as: UTF8.self)
            let start = head + 30 + (try number(head + 26, 2)) + (try number(head + 28, 2))
            guard start + size <= bytes.count else { throw Archive.broken }
            entries[name] = start..<start + size
            at += 46 + nameLength + (try number(at + 30, 2)) + (try number(at + 32, 2))
        }
        self.bytes = bytes
        self.entries = entries
    }

    func file(_ name: String) throws -> Data {
        guard let range = entries[name] else { throw MotionError("ファイルに \(name) が入っていません") }
        return Data(bytes[range])
    }

    private static let broken = MotionError("cadscene のファイルが壊れています")
}

/// `.cadscene` 1 つの中身。
public struct CadScene: Sendable {
    /// `model.usdz`
    public let model: Data
    /// `motion.json`
    public let motion: Data

    public init(_ data: Data) throws {
        let archive = try Archive(data)
        model = try archive.file("model.usdz")
        motion = try archive.file("motion.json")
    }
}
