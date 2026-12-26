//! 中心線から、幅と厚さのあるテープの形（三角形）を作る。
//!
//! - テープは伸び縮みしない帯として置く。円筒に斜めに掛かる所では、触れ始める線は軸に平行で、テープの幅に対して斜めになる
//! - プーリーの間のひねりは、円筒に触れている所を除いた直線の部分で、一定の割合で回す
//! - 画面のプーリーは多角形で、面が円筒より少し内側に入る。テープは逆に、三角形の面が円筒に外から接するようにするので、
//!   薄くてもプーリーに沈まない（すき間は [`GAP`] 以下）

use std::f64::consts::TAU;

use crate::path::Contact;
use crate::vec3::{add, along, cross, dot, norm, scale, sub, unit, V3};
use crate::Mesh;

/// 三角形 1 枚が円筒のまわりに張る角度の上限（約 3°）と、面を外に出す量の上限（mm）。
const STEP: f64 = 0.052;
const GAP: f64 = 0.05;

/// プーリーの間。
struct Span {
    from: V3,
    direction: V3,
    length: f64,
    /// 初めの表の向きと、終わりまでに回る角度。
    face: V3,
    twist: f64,
    /// 両端の、まだ円筒に触れている所の長さ。
    clear: [f64; 2],
}

pub struct Strip {
    contacts: Vec<Contact>,
    /// プーリーに触れるのが、テープの表（+1）か裏（-1）か。
    faces: Vec<f64>,
    spans: Vec<Span>,
    /// 触れ始める所までの長さ。
    starts: Vec<f64>,
    width: f64,
    thickness: f64,
}

/// `n` を軸 `axis`（単位ベクトル。`n` に垂直）のまわりに回す。
fn turned(n: V3, axis: V3, angle: f64) -> V3 {
    add(scale(n, angle.cos()), scale(cross(axis, n), angle.sin()))
}

/// 円筒のまわりの分け方の細かさ（ラジアン）。
fn step(radius: f64) -> f64 {
    STEP.min(2.0 * (radius / (radius + GAP)).acos())
}

impl Strip {
    /// `flips` は、そのプーリーの手前で裏返すか。
    pub fn new(contacts: Vec<Contact>, flips: &[bool], width: f64, thickness: f64) -> Result<Strip, String> {
        let clear = |c: &Contact| width / 2.0 * c.lean.tan().abs();
        let (mut faces, mut spans, mut starts, mut at) = (vec![1.0], Vec::new(), vec![0.0], 0.0);
        for (i, pair) in contacts.windows(2).enumerate() {
            let [a, b] = pair else { continue };
            let (from, to) = (a.exit_point(), b.entry_point());
            let (direction, length) = (unit(sub(to, from)), norm(sub(to, from)));
            let face = scale(a.frame.normal(a.end()[0]), faces[i]);
            let next = b.frame.normal(b.start[0]);
            let angle = |f: V3| dot(cross(face, f), direction).atan2(dot(face, f));
            // ひねりの少ない向き。ちょうど 90° では、丸めの誤差で左右が入れ替わらないように、片側へ寄せる
            let same = angle(next);
            let near = (-90.5f64.to_radians()..89.5f64.to_radians()).contains(&same);
            let outside = if near != flips[i + 1] { 1.0 } else { -1.0 };
            let twist = angle(scale(next, outside));
            let room = [clear(a), clear(b)];
            if room[0] + room[1] > 1e-6 && room[0] + room[1] >= length {
                return Err(format!(
                    "{} 番目と {} 番目のプーリーが近すぎて、斜めに掛けたテープが通りません（間は {:.0} mm、必要なのは {:.0} mm 以上）",
                    i + 1,
                    i + 2,
                    length,
                    room[0] + room[1]
                ));
            }
            at += a.length();
            at += length;
            starts.push(at);
            faces.push(outside);
            spans.push(Span {
                from,
                direction,
                length,
                face,
                twist,
                clear: room,
            });
        }
        Ok(Strip {
            contacts,
            faces,
            spans,
            starts,
            width,
            thickness,
        })
    }

    /// プーリーの手前でのひねり（ラジアン）。初めのリールは 0。
    pub fn twists(&self) -> Vec<f64> {
        let spans = self.spans.iter().map(|s| s.twist);
        std::iter::once(0.0).chain(spans).collect()
    }

    /// 中心線の長さ。
    pub fn length(&self) -> f64 {
        let last = self.contacts.len() - 1;
        self.starts[last] + self.contacts[last].length()
    }

    /// 初めのリールを離れる所までの長さ。
    pub fn exit(&self) -> f64 {
        self.contacts[0].length()
    }

    /// 長さ `s` の所で幅を横切る線（表と裏）。
    pub fn line_across(&self, s: f64) -> Vec<[V3; 2]> {
        let n = self.across();
        let push = self.pushes(n);
        let at = |h: f64, k: usize| {
            self.point(
                s,
                self.width * (k as f64 / n as f64 - 0.5),
                h * self.thickness,
                &push,
            )
        };
        let side = |h: f64| (0..n).map(move |k| [at(h, k), at(h, k + 1)]);
        [0.5, -0.5].into_iter().flat_map(side).collect()
    }

    /// プーリー `i` のまわりに巻いた帯の上の点。中心線に沿った長さ `s`・幅の方向 `v`・厚さの方向 `h`。
    /// `push` は、面を外に出す量。返すのは、点と、円筒を離れた向き（-1 = 触れる前、0 = 触れている、1 = 離れた後）。
    fn on_pulley(&self, i: usize, s: f64, v: f64, h: f64, push: f64) -> (V3, i8) {
        let c = &self.contacts[i];
        let across = v * self.faces[i] * c.side;
        let s = s - self.starts[i];
        // 円筒を平らに広げた座標
        let x = s * c.lean.cos() - across * c.lean.sin();
        let z = c.start[1] + s * c.lean.sin() + across * c.lean.cos();
        let round = c.radius * c.wrap;
        let on = x.clamp(0.0, round);
        let t = c.start[0] + c.side * on / c.radius;
        let touching = -1e-9 <= x && x <= round + 1e-9;
        let p = c.frame.point(c.radius + self.faces[i] * h + push, t, z);
        let place = if touching {
            0
        } else if x < 0.0 {
            -1
        } else {
            1
        };
        (along(p, c.frame.around(t), c.side * (x - on)), place)
    }

    fn point(&self, s: f64, v: f64, h: f64, push: &[f64]) -> V3 {
        let i = self.starts.partition_point(|&start| start <= s + 1e-9).max(1) - 1;
        let from = s - self.starts[i] - self.contacts[i].length();
        let (p, place) = self.on_pulley(i, s, v, h, push[i]);
        if from <= 1e-9 || place == 0 || i == self.spans.len() {
            return p;
        }
        let (q, place) = self.on_pulley(i + 1, s, v, h, push[i + 1]);
        if place == 0 {
            return q;
        }
        let span = &self.spans[i];
        let free = span.length - span.clear[0] - span.clear[1];
        let part = ((from - span.clear[0]) / free).clamp(0.0, 1.0);
        let m = turned(span.face, span.direction, span.twist * part);
        // 外に出した分は、次のプーリーまでに少しずつ移り変わる
        let h = h + self.faces[i] * push[i] * (1.0 - part) + self.faces[i + 1] * push[i + 1] * part;
        let w = cross(m, span.direction);
        add(
            along(span.from, span.direction, from),
            add(scale(w, v), scale(m, h)),
        )
    }

    /// 幅の分け方の数。
    fn across(&self) -> usize {
        let need = |c: &Contact| self.width * c.lean.sin().abs() / (c.radius * step(c.radius));
        self.contacts.iter().map(need).fold(1.0, f64::max).ceil() as usize
    }

    /// 長さに沿って切る位置。
    fn cuts(&self) -> Vec<f64> {
        let mut cuts = vec![0.0];
        let mut even = |a: f64, b: f64, n: f64| {
            let n = n.ceil().max(1.0) as usize;
            (1..=n).for_each(|k| cuts.push(a + (b - a) * k as f64 / n as f64));
        };
        let fine = |c: &Contact, length: f64| length * c.lean.cos() / (c.radius * step(c.radius));
        for (i, c) in self.contacts.iter().enumerate() {
            let end = self.starts[i] + c.length();
            even(self.starts[i], end, fine(c, c.length()));
            if let Some(span) = self.spans.get(i) {
                let [a, b] = span.clear;
                let free = [end + a, end + span.length - b];
                even(end, free[0], fine(c, a));
                even(free[0], free[1], span.twist.abs() / STEP);
                even(free[1], end + span.length, fine(&self.contacts[i + 1], b));
            }
        }
        let mut out: Vec<f64> = Vec::with_capacity(cuts.len());
        for s in cuts {
            if out.last().is_none_or(|&before| s > before + 1e-6) {
                out.push(s);
            }
        }
        out
    }

    /// 面を外に出す量（プーリーごと）。
    fn pushes(&self, n: usize) -> Vec<f64> {
        self.contacts
            .iter()
            .map(|c| {
                let across = self.width * c.lean.sin().abs() / n as f64 / c.radius;
                (c.radius + self.thickness) * (1.0 / ((step(c.radius) + across) / 2.0).cos() - 1.0)
            })
            .collect()
    }

    /// テープの両側の線（厚さの中央）。
    pub fn rails(&self) -> [Vec<V3>; 2] {
        let (cuts, push) = (self.cuts(), self.pushes(self.across()));
        [-0.5, 0.5].map(|k| {
            cuts.iter()
                .map(|&s| self.point(s, k * self.width, 0.0, &push))
                .collect()
        })
    }

    pub fn mesh(&self) -> Mesh {
        let (cuts, n) = (self.cuts(), self.across());
        let push = self.pushes(n);
        let mut mesh = Mesh::default();
        for &s in &cuts {
            for h in [0.5, -0.5] {
                for k in 0..=n {
                    let v = self.width * (k as f64 / n as f64 - 0.5);
                    mesh.positions.push(self.point(s, v, h * self.thickness, &push));
                }
            }
        }
        // 切り口ごとに、表の n + 1 点、裏の n + 1 点
        let ring = 2 * (n + 1);
        let at = |i: usize, back: usize, k: usize| i * ring + back * (n + 1) + k;
        let mut quad = |a: usize, b: usize, c: usize, d: usize| mesh.triangles.extend([[a, b, c], [a, c, d]]);
        let last = cuts.len() - 1;
        for i in 0..last {
            for k in 0..n {
                quad(at(i, 0, k), at(i + 1, 0, k), at(i + 1, 0, k + 1), at(i, 0, k + 1));
                quad(at(i, 1, k), at(i, 1, k + 1), at(i + 1, 1, k + 1), at(i + 1, 1, k));
            }
            quad(at(i, 0, n), at(i + 1, 0, n), at(i + 1, 1, n), at(i, 1, n));
            quad(at(i, 0, 0), at(i, 1, 0), at(i + 1, 1, 0), at(i + 1, 0, 0));
        }
        for k in 0..n {
            quad(at(0, 0, k), at(0, 0, k + 1), at(0, 1, k + 1), at(0, 1, k));
            quad(
                at(last, 0, k),
                at(last, 1, k),
                at(last, 1, k + 1),
                at(last, 0, k + 1),
            );
        }
        mesh
    }
}

/// リールに巻いたテープ（筒）を加える。
pub fn add_roll(mesh: &mut Mesh, c: &Contact, inner: f64, outer: f64, width: f64) {
    let n = (TAU / step(outer)).ceil() as usize;
    let push = 1.0 / (TAU / n as f64 / 2.0).cos();
    let first = mesh.positions.len();
    for k in 0..n {
        // 離れる・着く所に頂点を置く
        let t = c.start[0] + TAU * k as f64 / n as f64;
        for (r, z) in [(inner, -0.5), (outer, -0.5), (outer, 0.5), (inner, 0.5)] {
            mesh.positions.push(c.frame.point(r * push, t, z * width));
        }
    }
    for k in 0..n {
        let next = (k + 1) % n;
        for j in 0..4 {
            let at = |k: usize, j: usize| first + 4 * k + j % 4;
            let [a, b, c, d] = [at(k, j), at(next, j), at(next, j + 1), at(k, j + 1)];
            mesh.triangles.extend([[a, b, c], [a, c, d]]);
        }
    }
}
