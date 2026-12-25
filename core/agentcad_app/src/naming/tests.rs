use std::collections::BTreeSet;

use super::condition::{base_name, distinguish, Name, Traits};
use super::*;
use crate::curves2::P2;
use crate::geom::{standard_plane, Plane};
use crate::kernel::profile::{Profile, Segment};
use crate::kernel::{Boolean, Kernel};

fn piece<'a>(touches: &[&'a str], at: [f64; 3]) -> Traits<'a> {
    Traits {
        home: ["A"; 2],
        touches: touches.iter().copied().collect(),
        ends: None,
        part_of: BTreeSet::new(),
        at,
        tolerance: 1e-3,
    }
}

fn names(all: &[Traits]) -> Vec<String> {
    let name = |k| distinguish("A/end", all, k).to_string();
    (0..all.len()).map(name).collect()
}

fn found(name: &str, all: &[Traits]) -> Vec<usize> {
    let all: Vec<(usize, Traits)> = all.iter().cloned().enumerate().collect();
    Name::parse(name).condition.choose(&all)
}

#[test]
fn a_piece_is_told_by_its_original_neighbours_first() {
    // 溝 B で左右に分かれた上の面。前後の壁 1・3 は、どちらにも接する
    let left = piece(&["A/side/1", "A/side/3", "A/side/4", "B/side/1"], [0.0; 3]);
    let right = piece(&["A/side/1", "A/side/3", "A/side/2", "B/side/3"], [5.0, 0.0, 0.0]);
    let two = [left.clone(), right.clone()];
    assert_eq!(names(&two), ["A/end{A/side/4}", "A/end{A/side/2}"]);
    // 溝が増えて間に 1 枚できても、両端の名前は変わらない。間のものは、溝の壁で呼ぶ
    let middle = piece(&["A/side/1", "A/side/3", "B/side/3", "C/side/1"], [2.0, 0.0, 0.0]);
    let right = piece(&["A/side/1", "A/side/3", "A/side/2", "C/side/3"], [5.0, 0.0, 0.0]);
    let three = [left, middle, right];
    assert_eq!(
        names(&three),
        ["A/end{A/side/4}", "A/end{B/side/3}", "A/end{A/side/2}"]
    );
    assert_eq!(found("A/end{A/side/1}", &three), [0, 1, 2]);
    assert!(found("A/end{A/side/9}", &three).is_empty());
}

#[test]
fn a_piece_with_nothing_of_its_own_is_told_by_what_it_lacks() {
    let all = [
        piece(&["A/side/1"], [0.0; 3]),
        piece(&["A/side/1", "B/side/1"], [1.0; 3]),
    ];
    assert_eq!(names(&all), ["A/end{!B/side/1}", "A/end{B/side/1}"]);
    assert_eq!(found("A/end{!B/side/1}", &all), [0]);
}

#[test]
fn the_ends_of_an_edge_tell_two_parallel_edges_apart() {
    let ends = |a: &'static str, b: &'static str| Traits {
        ends: Some([BTreeSet::from([a]), BTreeSet::from([b])]),
        ..piece(&["A/end", "B/end"], [0.0; 3])
    };
    let all = [ends("A/end", "B/end"), ends("B/end", "A/end")];
    let names = names(&all);
    assert_eq!(names, ["A/end{<A/end}", "A/end{<B/end}"]);
    assert_eq!(
        (found(&names[0], &all), found(&names[1], &all)),
        (vec![0], vec![1])
    );
}

#[test]
fn position_is_the_last_resort_and_remembers_how_it_was_used() {
    let at = |p| piece(&["A/side/1"], p);
    let two = [at([1.0, 0.0, 5.0]), at([1.1, 0.0, -5.0])];
    assert_eq!(names(&two), ["A/end#2/2z", "A/end#1/2z"]);
    // 少し傾いても変わらない。個数が変わったり、並べる向きで重なったりしたら、選ばない
    let tilted = [at([1.0, 0.0, 5.0]), at([0.9, 0.0, -5.0])];
    assert_eq!(found("A/end#2/2z", &tilted), [0]);
    assert!(found("A/end#2/2z", &two[..1]).is_empty());
    let level = [at([1.0, 0.0, 5.0]), at([-1.0, 0.0, 5.0])];
    assert!(found("A/end#2/2z", &level).is_empty());
    let grid = [[0.0, 0.0], [0.0, 2.0], [3.0, 0.0], [3.0, 2.0]].map(|[x, y]| at([x, y, 0.0]));
    assert_eq!(
        names(&grid),
        ["A/end#1/4xy", "A/end#2/4xy", "A/end#3/4xy", "A/end#4/4xy"]
    );
}

#[test]
fn names_are_read_back_as_written() {
    for text in [
        "A/end",
        "E[A/end|A/side/L1]{!C/end,<B/side/L2}#2/3zx",
        "F/fillet/E[A/end|A/side/L1]{A/side/L2}",
        "Part#x/end",
    ] {
        assert_eq!(Name::parse(text).to_string(), text);
    }
}

#[test]
fn conditions_and_old_numbers_are_stripped_anywhere() {
    for (name, base) in [
        ("E[A/side/L1#2|B/start]#3", "E[A/side/L1|B/start]"),
        (
            "C<1>/E[A/end|A/side/L1]{A/side/L2,!B/end}#1/2x",
            "C<1>/E[A/end|A/side/L1]",
        ),
        ("F/fillet/E[A/end#2|A/side/L1]", "F/fillet/E[A/end|A/side/L1]"),
        ("A#x#12", "A#x"),
        ("日本#2", "日本"),
    ] {
        assert_eq!(base_name(name), base);
    }
}

// ---------------------------------------------------------------- 溝で升目に分けた板
// 外形が少しゆがんだ板の上の面を、縦横の溝で分ける。どの面・エッジが「どの升」のものかは、溝の位置と比べれば決まるので、
// 覚えた名前が、作り直したあとも同じ升を指すかを、名前を使わずに確かめられる。

const HIGH: f64 = 10.0;
const DEEP: f64 = 6.0; // 溝の底の高さ
const WIDE: f64 = 100.0;

struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }

    /// `slots` の溝（番号）の位置。並びは番号の順で、間は狭すぎない。
    fn slots(&mut self, slots: &[usize]) -> Vec<Slot> {
        let step = WIDE / slots.len() as f64;
        let place = |(k, &id): (usize, &usize)| {
            let at = step * k as f64 + self.between(0.25, 0.45) * step;
            Slot {
                id,
                range: [at, at + self.between(0.1, 0.3) * step],
            }
        };
        slots.iter().enumerate().map(place).collect()
    }
}

struct Slot {
    id: usize,
    range: [f64; 2],
}

struct Grid {
    corners: [P2; 4],
    /// x を横切る溝・y を横切る溝
    slots: [Vec<Slot>; 2],
}

/// 溝が増えても分かれないもの（外形の側面・下の面と、その間のエッジ、1 枚につながった溝の底）。どの升のものとも言えない。
fn is_whole(topo: Topo, base: &str) -> bool {
    match topo {
        Topo::Face => base != "A/end" && !base.contains("/side/") || base.starts_with("A/side/"),
        Topo::Edge => !base.contains(['X', 'Y']) && !base.contains("A/end"),
    }
}

/// 1 つの向きの中の場所。溝の番号で表すので、溝を増減しても比べられる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    /// 外形の壁の上（小さい側・大きい側）
    Wall(bool),
    /// 溝の壁の上（溝, 大きい側か）
    Side(usize, bool),
    Inside(usize),
    /// 溝と溝の間（すぐ手前の溝, すぐ先の溝）
    Between(Option<usize>, Option<usize>),
}

type Spot = ([Place; 2], Option<usize>, String);

impl Grid {
    fn random(random: &mut Random, slots: [&[usize]; 2]) -> Grid {
        let mut off = || random.between(-6.0, 6.0);
        let corners = [
            [off() - 20.0, off() - 20.0],
            [WIDE + 20.0 + off(), off() - 20.0],
            [WIDE + 20.0 + off(), WIDE + 20.0 + off()],
            [off() - 20.0, WIDE + 20.0 + off()],
        ];
        Grid {
            corners,
            slots: slots.map(|s| random.slots(s)),
        }
    }

    fn build(&self) -> TopoNames {
        let plane = standard_plane("Front").unwrap();
        let block = |tag: &str, corners: &[P2], plane: Plane, depth: f64| {
            let next = |i: usize| corners[(i + 1) % corners.len()];
            let side = |(i, &p): (usize, &P2)| Segment::line(&format!("{tag}{i}"), p, next(i));
            let loops = vec![corners.iter().enumerate().map(side).collect()];
            Kernel::Brep.extrude(&Profile { plane, loops }, depth).unwrap()
        };
        let made = block("L", &self.corners, plane, HIGH);
        let mut names = name_result("A", &made, &[]);
        let mut shape = made.shape;
        for (axis, slots) in self.slots.iter().enumerate() {
            for Slot { id, range: [a, b] } in slots {
                let (low, high) = (-50.0, WIDE + 50.0);
                let mut corners = [[*a, low], [*b, low], [*b, high], [*a, high]];
                if axis == 1 {
                    corners = [[low, *a], [high, *a], [high, *b], [low, *b]];
                }
                let tool = block("L", &corners, plane.raised(DEEP), HIGH);
                let id = format!("{}{id}", ["X", "Y"][axis]);
                let own = name_result(&id, &tool, &[]);
                let cut = Kernel::Brep
                    .boolean(Boolean::Cut, &[&shape, &tool.shape])
                    .unwrap();
                names = name_result(&id, &cut, &[&names, &own]);
                shape = cut.shape;
            }
        }
        names
    }

    fn place(&self, axis: usize, at: P3) -> Place {
        let on = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let [p, q, r, s] = self.corners;
        for (large, [a, b]) in [(false, [[p, s], [p, q]][axis]), (true, [[q, r], [s, r]][axis])] {
            let along = 1 - axis;
            let t = (at[along] - a[along]) / (b[along] - a[along]);
            if on(at[axis], a[axis] + t * (b[axis] - a[axis])) {
                return Place::Wall(large);
            }
        }
        let mut before = None;
        for Slot { id, range: [a, b] } in &self.slots[axis] {
            match at[axis] {
                v if on(v, *a) => return Place::Side(*id, false),
                v if on(v, *b) => return Place::Side(*id, true),
                v if v < *a => return Place::Between(before, Some(*id)),
                v if v < *b => return Place::Inside(*id),
                _ => before = Some(*id),
            }
        }
        Place::Between(before, None)
    }

    /// 点のある場所（高さは、下の面・溝の底・上の面・それ以外）と、そこにあるものの由来。
    fn spot(&self, at: P3, base: &str) -> Spot {
        let height = [0.0, DEEP, HIGH].iter().position(|z| (at[2] - z).abs() < 1e-6);
        ([0, 1].map(|axis| self.place(axis, at)), height, base.into())
    }

    /// 立体の面・エッジの全部: 名前と場所。
    fn items(&self, names: &TopoNames) -> Vec<(Topo, String, Spot)> {
        let shape = &names.shape;
        let faces = (0..shape.faces().len()).map(|f| {
            // 面の中の点（切り欠かれた面の重心は、面の外のことがある）
            let inside = shape.faces()[f].samples()[0];
            (
                Topo::Face,
                names.face_label(f).to_owned(),
                self.spot(inside, names.face_base(f)),
            )
        });
        let edges = shape.edges().iter().enumerate().map(|(e, edge)| {
            let base = &names.edge_bases()[e];
            (
                Topo::Edge,
                names.edge_label(e).to_owned(),
                self.spot(middle(&edge.segments), base),
            )
        });
        faces.chain(edges).collect()
    }
}

fn found_in(names: &TopoNames, topo: Topo, name: &str) -> Vec<usize> {
    let found = match topo {
        Topo::Face => names.find_faces(name),
        Topo::Edge => names.find_edges(name),
    };
    found
        .ok()
        .filter(|f| !f.mixed)
        .map(|f| f.items)
        .unwrap_or_default()
}

/// `was`（元の場所）のものが、溝を増減したあとに `now` にあってよいか。溝が消えれば広がり、増えれば分かれる。
fn may_be(was: Place, now: Place, order: &[usize]) -> bool {
    let rank = |id: usize| order.iter().position(|&o| o == id).unwrap() as i64;
    let span = |p: Place| match p {
        Place::Between(a, b) => Some((a.map_or(-1, rank), b.map_or(order.len() as i64, rank))),
        _ => None,
    };
    match (span(was), span(now)) {
        // 重なりのある区間なら、同じ升の一部か、それを含む升
        (Some((a, b)), Some((c, d))) => a.max(c) < b.min(d),
        _ => was == now,
    }
}

fn seeds() -> u64 {
    let given = std::env::var("AGENTCAD_SEEDS").ok();
    given.and_then(|s| s.parse().ok()).unwrap_or(12)
}

/// 溝の並びを変えずに寸法だけを変えたら、どの名前も、同じ場所の 1 つだけを指す。
#[test]
fn every_name_keeps_its_place_when_only_sizes_change() {
    for seed in 0..seeds() {
        let mut random = Random(seed);
        let slots = [
            &[1, 2, 3][..(seed % 4) as usize],
            &[1, 2][..(seed / 4 % 3) as usize],
        ];
        let (one, two) = (Grid::random(&mut random, slots), Grid::random(&mut random, slots));
        let (before, after) = (one.build(), two.build());
        let (was, now) = (one.items(&before), two.items(&after));
        assert_eq!(was.len(), now.len(), "種 {seed}");
        for (topo, name, spot) in &was {
            let first = if *topo == Topo::Face {
                0
            } else {
                before.shape.faces().len()
            };
            let found = found_in(&after, *topo, name);
            let [only] = found[..] else {
                panic!("種 {seed}: {name} が {found:?}");
            };
            let (_, label, place) = &now[first + only];
            assert_eq!((label, &place.2), (name, &spot.2), "種 {seed}");
            assert!(
                is_whole(*topo, &spot.2) || place == spot,
                "種 {seed}: {name} が {spot:?} から {place:?} へ移った"
            );
        }
    }
}

/// 溝を増減したら、名前は、同じ升の一部か、それを含む升だけを指す。でなければ、見つからないと答える。
#[test]
fn no_name_jumps_to_another_place_when_slots_come_and_go() {
    let (mut kept, mut lost) = (0, 0);
    for seed in 0..seeds() {
        let mut random = Random(seed + 1000);
        let mut some =
            |all: &[usize]| -> Vec<usize> { all.iter().copied().filter(|_| random.next() < 0.6).collect() };
        let (all_x, all_y) = ([1, 2, 3, 4], [1, 2, 3]);
        let sets = [[some(&all_x), some(&all_y)], [some(&all_x), some(&all_y)]];
        let [one, two] = sets.map(|[x, y]| Grid::random(&mut random, [&x, &y]));
        let (before, after) = (one.build(), two.build());
        let now = two.items(&after);
        for (topo, name, spot) in one.items(&before) {
            let first = if topo == Topo::Face {
                0
            } else {
                after.shape.faces().len()
            };
            let found = found_in(&after, topo, &name);
            *(if found.is_empty() { &mut lost } else { &mut kept }) += 1;
            if is_whole(topo, &spot.2) {
                continue;
            }
            for i in found {
                let place = &now[first + i].2;
                let near = may_be(spot.0[0], place.0[0], &all_x) && may_be(spot.0[1], place.0[1], &all_y);
                assert!(near, "種 {seed}: {name} が {spot:?} から {place:?} へ移った");
            }
        }
    }
    println!("見つかった名前 {kept}、見つからないと答えた名前 {lost}");
    assert!(kept > lost);
}
