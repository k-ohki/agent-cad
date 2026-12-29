import Foundation
import Testing
import simd

@testable import Room

/// 作例の 4LDK（`Data/Unit/build_corner.py`・`build_layout.py`）。寸法はそのスクリプトのもの。
let sample = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "../../../samples/Walk/4LDK.roomwalk").standardizedFileURL
let room = try! Room(Data(contentsOf: sample))
let layout = Layout(room)

/// LD の床の高さ（`build_unit.FL` = 100 mm。板の床の厚みを含む）
let ground: Float = 0.1

@Test func readsTheApartment() {
    #expect(room.furniture.map(\.name) == ["ラグ", "ソファ", "ローテーブル", "テレビ台", "テレビ", "食卓", "椅子", "椅子", "椅子", "椅子", "花瓶", "観葉植物"])
    #expect(room.doors.count == 23)
    #expect(room.doors.filter(\.slides).count == 14)
    // 部屋・ドア・家具に分けても、三角形は減らない（書き出しは 73,216。椅子 4 脚は同じ形）
    let all = room.fixed.triangleCount + room.doors.reduce(0) { $0 + $1.shape.triangleCount } + room.furniture.reduce(0) { $0 + $1.shape.triangleCount }
    #expect(all == 73216)
}

@Test func refusesBrokenFiles() throws {
    let data = try Data(contentsOf: sample)
    for bad in [Data(), data.prefix(3), data.prefix(1000), data.prefix(data.count - 1), Data(repeating: 255, count: 5000)] {
        #expect(throws: RoomError.self) { try Room(Data(bad)) }
    }
}

@Test func dividingKeepsTheSurface() {
    func area(_ s: Shape) -> Float { (0..<s.triangleCount).reduce(0) { let (a, b, c) = s.corners($1); return $0 + simd_length(simd_cross(b - a, c - a)) / 2 } }
    let sofa = room.furniture[1].shape, fine = sofa.divided { _ in 0.1 }
    #expect(abs(area(fine) - area(sofa)) < 1e-3 * area(sofa))
    for t in 0..<fine.triangleCount {
        let (a, b, c) = fine.corners(t)
        #expect(max(simd_distance(a, b), simd_distance(b, c), simd_distance(c, a)) < 0.1001)
    }
}

@Test func landsOnTheFloor() throws {
    // LD のまん中の、何も置いていない床
    let there = try #require(Walker.landing(at: [5.4, ground, -2.4], from: [4.3, 1.6, -4], in: layout))
    #expect(!there.isSeat)
    #expect(abs(there.at.y - ground) < 0.02)
    // 壁のすぐ手前をつまむと、体が入る所まで離れる（隣の住戸との境の壁の内側は x = 7.5 m）
    let wall = try #require(Walker.landing(at: [7.45, ground, -1.5], from: [5, 1.6, -1.5], in: layout))
    #expect(wall.at.x < 7.5 - 0.16)
}

@Test func sitsOnTheSofaAndTheBed() throws {
    // ソファ: 座面・背もたれ・前の面のどれをつまんでも、座面に移る
    let sofa = layout.spots[1].at
    let seat = try #require(Walker.landing(at: [3.3, 0.55, sofa.z], from: [4.8, 1.6, sofa.z], in: layout) ?? Walker.landing(at: [3.3, 0.5, sofa.z], from: [4.8, 1.6, sofa.z], in: layout))
    #expect(seat.isSeat)
    #expect((0.35...0.65).contains(seat.at.y))
    // 洋室 1 のベッド（造り付けなので家具ではない）: 上でも、横の面でも
    let y = try #require(layout.floor(2.8, -13.2, below: 1.2)), eye = SIMD3<Float>(1.5, 1.6, -12.9)
    for p in [SIMD3(2.8, y, -13.2), [2.13, 0.3, -13.2]] {
        let bed = try #require(Walker.landing(at: p, from: eye, in: layout))
        #expect(bed.isSeat && abs(bed.at.y - y) < 0.03 && bed.at.x > 2.13)
    }
}

@Test func refusesPlacesWithoutRoom() {
    // 食卓の上・壁の高い所・天井
    let table = layout.spots[5].at, top = layout.floor(table.x, table.z, below: 1.2)!
    #expect(Walker.landing(at: [table.x, top, table.z], from: [4.3, 1.6, -1.6], in: layout) == nil)
    #expect(Walker.landing(at: [7.5, 1.5, -1.5], from: [5, 1.6, -1.5], in: layout) == nil)
    #expect(Walker.landing(at: [4.3, 2.6, -1.6], from: [4.3, 1.6, -1.6], in: layout) == nil)
}

@Test func startsInTheLivingRoom() throws {
    let start = try #require(Walker.start(in: layout, room.light))
    // LDK: x 1.03〜7.5、北の壁 5 m・和室の南の壁 2.7 m まで
    #expect(start.at.z > -5 && start.at.z < 0 && start.at.x > 1)
    #expect(abs(start.at.y - ground) < 0.03)
}

@Test func furnitureStopsAtWalls() throws {
    var here = layout
    // ソファを、東の壁（x = 7.5）の向こうへ動かそうとする
    here.move(1, to: [7.4, -1.2], angle: 0, group: here.riders(1))
    let sofa = room.furniture[1].shape.positions.map { here.spots[1].world($0) }
    #expect(sofa.map(\.x).max()! < 7.5 + 0.02)
    #expect(here.spots[1] != layout.spots[1])
    here.reset()
    #expect(!here.isChanged)
}

@Test func thingsOnATableComeAlong() {
    var here = layout
    // 花瓶をローテーブルに載せ、テーブルを動かして回す
    let table = here.spots[2].at
    here.move(10, to: [table.x, table.z], angle: 0, group: here.riders(10))
    #expect(here.spots[10].at.y > table.y + 0.3)
    #expect(here.riders(2).contains(10))
    here.move(2, to: [4.6, -1.5], angle: 1, group: here.riders(2))
    #expect(abs(here.spots[10].at.x - here.spots[2].at.x) < 1e-3)
    #expect(abs(here.spots[10].angle - 1) < 1e-4)
}

@Test func doorsOpenAwayFromThePerson() throws {
    let door = try #require(room.doors.first { $0.name == "LDK のドア" })
    let ldk = door.motion(from: [4.0, 1.6, -4.6], in: layout.fixed), other = door.motion(from: [5.4, 1.6, -4.6], in: layout.fixed)
    guard case .turn(let axis, let a) = ldk, case .turn(_, let b) = other else { Issue.record("開き戸のはず"); return }
    #expect(a == -b)
    // 板の中心は、人のいない側へ動く
    let r = door.box.center - axis, moved = axis.x + cos(a) * r.x + sin(a) * r.z
    #expect(moved > door.box.center.x + 0.2)
}
