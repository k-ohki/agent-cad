//! 位置の分かっているカメラで作った点から、元の位置が求まるか（正解は理論値）。

use agentcad_photo::{locate, solve, Camera, Error, Flat, Mark, Pair, Photo, P2, P3};

const SIZE: P2 = [3024.0, 4032.0];
const FOCAL: f64 = 3378.0;

fn sub(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] - b[k])
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: P3, b: P3) -> f64 {
    (0..3).map(|k| a[k] * b[k]).sum()
}

fn unit(a: P3) -> P3 {
    a.map(|v| v / dot(a, a).sqrt())
}

/// `eye` から `to` を見るカメラ。
fn camera(eye: P3, to: P3, focal: f64) -> Camera {
    let z = unit(sub(to, eye));
    let x = unit(cross(z, [0.0, 1.0, 0.0]));
    let turn = [x, cross(z, x), z];
    Camera {
        turn,
        shift: turn.map(|r| -dot(r, eye)),
        focal,
        center: [SIZE[0] / 2.0, SIZE[1] / 2.0],
    }
}

/// 種から決まる、−1〜1 の数。
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0
    }
}

/// 板（z = 0）と、手前・奥に出た点。
const POINTS: [P3; 12] = [
    [0.0, 0.0, 0.0],
    [50.0, 0.0, 0.0],
    [10.0, 40.0, 0.0],
    [-30.0, -20.0, 0.0],
    [35.0, -45.0, 0.0],
    [-40.0, 30.0, 0.0],
    [20.0, 15.0, 18.0],
    [-15.0, -50.0, 22.0],
    [5.0, -25.0, 10.0],
    [-35.0, 5.0, -15.0],
    [45.0, 30.0, -12.0],
    [0.0, 55.0, 25.0],
];

fn marks(cameras: &[Camera], noise: f64, seed: u64) -> Vec<Mark> {
    let mut random = Noise(seed);
    let known = |i: usize| match i {
        0 => [Some(0.0); 3],
        1 => [Some(50.0), Some(0.0), Some(0.0)],
        2 => [None, None, Some(0.0)],
        _ => [None; 3],
    };
    let mark = |(i, p): (usize, &P3)| Mark {
        seen: cameras
            .iter()
            .enumerate()
            .map(|(n, c)| {
                let q = c.project(*p).unwrap();
                (n, [q[0] + noise * random.next(), q[1] + noise * random.next()])
            })
            .collect(),
        known: known(i),
    };
    POINTS.iter().enumerate().map(mark).collect()
}

fn worst(found: &[Option<agentcad_photo::Placed>]) -> f64 {
    let gap = |(f, p): (&Option<agentcad_photo::Placed>, &P3)| {
        let d = sub(f.as_ref().unwrap().at, *p);
        dot(d, d).sqrt()
    };
    found.iter().zip(&POINTS).map(gap).fold(0.0, f64::max)
}

const VIEWS: [[P3; 3]; 4] = [
    [[-120.0, 20.0, 260.0], [90.0, -30.0, 270.0], [10.0, 150.0, 240.0]],
    [[-60.0, 10.0, 300.0], [60.0, 10.0, 300.0], [0.0, -140.0, 280.0]],
    [[0.0, 0.0, 280.0], [180.0, 60.0, 200.0], [-150.0, 90.0, 220.0]],
    [[200.0, 100.0, 180.0], [120.0, -80.0, 260.0], [-20.0, 10.0, 330.0]],
];

#[test]
fn a_front_photo_needs_two_points() {
    // 10 画素 = 1 mm、反時計回りに 30° 傾いた写真
    let (s, c) = 30f64.to_radians().sin_cos();
    let photo = |p: P2| {
        [
            500.0 + 10.0 * (c * p[0] - s * p[1]),
            800.0 - 10.0 * (s * p[0] + c * p[1]),
        ]
    };
    let pair = |plane: P2| Pair {
        plane,
        photo: photo(plane),
    };
    let flat = Flat::fit(&[pair([0.0, 0.0]), pair([40.0, 10.0])]).unwrap();
    for p in [[7.0, -3.0], [-20.0, 55.0]] {
        let q = flat.apply(p).unwrap();
        assert!((q[0] - photo(p)[0]).abs() < 1e-9 && (q[1] - photo(p)[1]).abs() < 1e-9);
        let back = flat.inverse().unwrap().apply(q).unwrap();
        assert!((back[0] - p[0]).abs() < 1e-9 && (back[1] - p[1]).abs() < 1e-9);
    }
    assert_eq!(Flat::fit(&[pair([1.0, 1.0]), pair([1.0, 1.0])]), Err(Error::Same));
    assert_eq!(Flat::fit(&[pair([1.0, 1.0])]), Err(Error::Count));
}

#[test]
fn four_corners_undo_the_slant() {
    for eye in [[-200.0, 80.0, 220.0], [250.0, -150.0, 120.0], [0.0, 0.0, 300.0]] {
        let c = camera(eye, [10.0, 5.0, 0.0], FOCAL);
        let pair = |p: P2| Pair {
            plane: p,
            photo: c.project([p[0], p[1], 0.0]).unwrap(),
        };
        let flat = Flat::fit(&[
            pair([0.0, 0.0]),
            pair([60.0, 0.0]),
            pair([60.0, 30.0]),
            pair([0.0, 30.0]),
        ])
        .unwrap();
        for p in [[-20.0, 10.0], [30.0, 15.0], [80.0, -25.0]] {
            let (q, want) = (flat.apply(p).unwrap(), pair(p).photo);
            assert!((q[0] - want[0]).hypot(q[1] - want[1]) < 1e-4, "{q:?} {want:?}");
        }
        // カメラから作った対応とも同じ
        let same = c.flat([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert!((same.apply([33.0, 7.0]).unwrap()[0] - pair([33.0, 7.0]).photo[0]).abs() < 1e-9);
    }
}

#[test]
fn points_in_a_line_are_refused() {
    let pair = |k: f64| Pair {
        plane: [k, 2.0 * k],
        photo: [100.0 * k, 50.0 * k + 7.0],
    };
    assert!(Flat::fit(&[pair(0.0), pair(1.0), pair(2.0), pair(3.0)]).is_err());
}

#[test]
fn photos_give_back_the_cameras_and_the_points() {
    for (n, eyes) in VIEWS.iter().enumerate() {
        for count in [2, 3] {
            let cameras: Vec<Camera> = eyes[..count]
                .iter()
                .map(|e| camera(*e, [5.0, -3.0, 0.0], FOCAL))
                .collect();
            let photos = vec![
                Photo {
                    size: SIZE,
                    focal: Some(FOCAL)
                };
                count
            ];
            let found = solve(&photos, &marks(&cameras, 0.0, 1)).unwrap();
            assert!(worst(&found.marks) < 1e-3, "{n} {count}: {}", worst(&found.marks));
            assert!(found.error < 1e-3 && !found.ambiguous, "{n} {count}");
            for (c, eye) in found.cameras.iter().zip(eyes) {
                let d = sub(c.position(), *eye);
                assert!(dot(d, d).sqrt() < 1e-2, "{n} {count}");
            }
        }
    }
}

#[test]
fn small_slips_stay_small_and_are_foretold() {
    let (mut inside, mut all) = (0, 0);
    for seed in 1..=8 {
        let cameras: Vec<Camera> = VIEWS[seed as usize % 4]
            .iter()
            .map(|e| camera(*e, [5.0, -3.0, 0.0], FOCAL))
            .collect();
        let photos = vec![
            Photo {
                size: SIZE,
                focal: Some(FOCAL * 1.01)
            };
            3
        ];
        let found = solve(&photos, &marks(&cameras, 4.0, seed)).unwrap();
        assert!(worst(&found.marks) < 2.0, "{seed}: {}", worst(&found.marks));
        for (f, p) in found.marks.iter().zip(&POINTS) {
            let f = f.as_ref().unwrap();
            assert!(!f.doubtful);
            for k in 0..3 {
                if f.deviation[k] > 0.0 {
                    all += 1;
                    inside += usize::from((f.at[k] - p[k]).abs() < 3.0 * f.deviation[k]);
                }
            }
        }
    }
    assert!(inside * 100 >= all * 90, "{inside} / {all}");
}

#[test]
fn a_wrong_point_is_pointed_out() {
    let cameras: Vec<Camera> = VIEWS[0]
        .iter()
        .map(|e| camera(*e, [5.0, -3.0, 0.0], FOCAL))
        .collect();
    let photos = vec![
        Photo {
            size: SIZE,
            focal: Some(FOCAL)
        };
        3
    ];
    let mut marks = marks(&cameras, 2.0, 3);
    marks[6].seen[1].1[0] += 150.0;
    let found = solve(&photos, &marks).unwrap();
    let doubtful: Vec<usize> = (0..12)
        .filter(|&i| found.marks[i].as_ref().unwrap().doubtful)
        .collect();
    assert_eq!(doubtful, [6]);
    for i in [3, 4, 7, 8] {
        let d = sub(found.marks[i].as_ref().unwrap().at, POINTS[i]);
        assert!(dot(d, d).sqrt() < 1.5);
    }
}

#[test]
fn the_focal_length_can_be_found_too() {
    let cameras: Vec<Camera> = VIEWS[0]
        .iter()
        .map(|e| camera(*e, [5.0, -3.0, 0.0], FOCAL))
        .collect();
    let photos = vec![
        Photo {
            size: SIZE,
            focal: None
        };
        3
    ];
    let found = solve(&photos, &marks(&cameras, 0.0, 1)).unwrap();
    assert!(
        (found.cameras[0].focal / FOCAL - 1.0).abs() < 0.02,
        "{}",
        found.cameras[0].focal
    );
}

#[test]
fn one_photo_of_a_measured_thing_is_enough() {
    let eye = [-150.0, 90.0, 260.0];
    let c = camera(eye, [5.0, -3.0, 0.0], FOCAL);
    let mut marks = marks(&[c], 0.0, 1);
    for (m, p) in marks.iter_mut().zip(&POINTS) {
        m.known = p.map(Some);
    }
    let found = solve(
        &[Photo {
            size: SIZE,
            focal: Some(FOCAL),
        }],
        &marks,
    )
    .unwrap();
    let d = sub(found.cameras[0].position(), eye);
    assert!(dot(d, d).sqrt() < 1e-2);
}

#[test]
fn too_little_is_refused() {
    let cameras: Vec<Camera> = VIEWS[0].iter().map(|e| camera(*e, [0.0; 3], FOCAL)).collect();
    let photos = vec![
        Photo {
            size: SIZE,
            focal: Some(FOCAL)
        };
        3
    ];
    let full = marks(&cameras, 0.0, 1);
    assert_eq!(solve(&photos, &full[..5]).unwrap_err(), Error::Count);
    let mut loose = full.clone();
    loose[2].known = [None; 3];
    assert_eq!(solve(&photos, &loose).unwrap_err(), Error::Known);
    // 数は足りていても、長さが 1 つも無ければ、大きさは決まらない
    let mut flat = full.clone();
    flat[1].known = [None, None, Some(0.0)];
    flat[3].known = [None, Some(0.0), Some(0.0)];
    flat[4].known = [None, None, Some(0.0)];
    assert_eq!(solve(&photos, &flat).unwrap_err(), Error::Known);
}

/// 大きさを決める点が、片方の写真にしか写っていない（実際の写真でよくある）。
#[test]
fn a_length_seen_in_one_photo_sets_the_size() {
    for view in VIEWS {
        let cameras: Vec<Camera> = view[..2].iter().map(|e| camera(*e, [0.0; 3], FOCAL)).collect();
        let photo = Photo {
            size: SIZE,
            focal: Some(FOCAL),
        };
        for (noise, limit) in [(0.0, 1e-3), (1.0, 2.0)] {
            let mut marks = marks(&cameras, noise, 5);
            marks[1].seen.pop();
            // 1 枚だけの点が決めるのは 2 つ分なので、これだけでは 1 つ足りない
            assert_eq!(solve(&[photo; 2], &marks).unwrap_err(), Error::Known);
            marks[3].known[2] = Some(0.0);
            let solved = solve(&[photo; 2], &marks).unwrap();
            let worst = worst(&solved.marks);
            assert!(worst < limit, "{view:?}: {worst}");
        }
    }
}

#[test]
fn rays_meet_at_the_point() {
    let cameras: Vec<Camera> = VIEWS[0].iter().map(|e| camera(*e, [0.0; 3], FOCAL)).collect();
    let p = [12.0, -7.0, 9.0];
    let rays: Vec<(Camera, P2)> = cameras.iter().map(|c| (*c, c.project(p).unwrap())).collect();
    let (at, gap) = locate(&rays).unwrap();
    assert!(dot(sub(at, p), sub(at, p)).sqrt() < 1e-9 && gap < 1e-9);
    assert!(locate(&rays[..1]).is_none());
}
