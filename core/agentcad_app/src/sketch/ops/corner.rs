//! 角の処理: フィレットと面取り。どちらも 2 本の線を縮めて、間を円弧・線でつなぐ。

use std::f64::consts::PI;

use super::{Sketch, EPS};
use crate::curves2::{distance, P2};
use crate::error::{fail, Result};
use crate::sketch::Constraint;

/// 角に集まる 2 本の線の片方。
struct Side {
    line: String,
    /// 角の側の端（0 = 始点、1 = 終点）。
    end: usize,
    corner: String,
    /// 反対側の端点。
    far: String,
    /// 角の座標。
    origin: P2,
    /// 角から反対側への単位ベクトル。
    direction: P2,
    length: f64,
}

impl Side {
    /// 角から `distance` だけ離れた線の上の点。
    fn at(&self, distance: f64) -> P2 {
        [0, 1].map(|k| self.origin[k] + self.direction[k] * distance)
    }
}

/// 点を端点として共有する 2 本の線（角）。フィレット・面取りを「角の点」で指定するときに使う。
pub fn corner_lines(sk: &Sketch, point: &str) -> Result<(String, String)> {
    let mut lines = sk
        .entities
        .iter()
        .filter(|(_, e)| e.is_line() && e.has_end(point));
    match (lines.next(), lines.next(), lines.next()) {
        (Some((a, _)), Some((b, _)), None) => Ok((a.clone(), b.clone())),
        _ => fail!("2 本の線が交わる角の点を選んでください"),
    }
}

fn joins(c: &Constraint, p: &str, q: &str) -> bool {
    c.kind == "coincident" && (c.refs == [p, q] || c.refs == [q, p])
}

impl Sketch {
    /// 角を共有する 2 本の線を半径 `radius` の円弧でつなぐ。円弧の ID を返す。
    /// - 線は接点まで縮め、正接 ×2 と半径寸法を付ける
    /// - 元の角の点は、寸法などから参照されていれば「仮想交点」として残す（両線の延長上に拘束）
    /// - 線の長さ寸法は「仮想交点から反対側の端点までの距離」に付け替える（一般的な 3D CAD と同じ見え方）
    pub fn fillet(&mut self, l1: &str, l2: &str, radius: f64) -> Result<String> {
        if radius <= 0.0 {
            fail!("半径は正の値にしてください");
        }
        let (a, b) = self.sides(l1, l2, "フィレット")?;
        let cos = a.direction[0] * b.direction[0] + a.direction[1] * b.direction[1];
        let theta = cos.clamp(-1.0, 1.0).acos(); // 2 本の線の間の角
        if !(1e-6..=PI - 1e-6).contains(&theta) {
            fail!("線が平行なのでフィレットできません");
        }
        let setback = radius / (theta / 2.0).tan();
        if setback >= a.length.min(b.length) - EPS {
            fail!("半径が大きすぎます");
        }
        let middle = [0, 1].map(|k| a.direction[k] + b.direction[k]);
        let k = radius / (theta / 2.0).sin() / middle[0].hypot(middle[1]); // 中心は角の二等分線の上
        let (t1, t2) = (a.at(setback), b.at(setback));
        let c = [0, 1].map(|i| a.origin[i] + middle[i] * k);
        let [p1, p2, center] = [t1, t2, c].map(|p| self.point(p));
        self.shorten(&a, &b, &p1, &p2);
        let ccw = (t1[0] - c[0]) * (t2[1] - c[1]) - (t1[1] - c[1]) * (t2[0] - c[0]) > 0.0;
        let (from, to) = if ccw { (&p1, &p2) } else { (&p2, &p1) };
        let arc = self.arc(&center, from, to, false);
        if a.corner != b.corner {
            // 別々の点だった角は、一致拘束を外す
            self.constraints.retain(|_, c| !joins(c, &a.corner, &b.corner));
        }
        self.constrain("tangent", &[l1, &arc], None)?;
        self.constrain("tangent", &[l2, &arc], None)?;
        self.constrain("radius", &[&arc], Some(radius))?;
        let corners = if a.corner == b.corner {
            vec![a.corner]
        } else {
            vec![a.corner, b.corner]
        };
        for corner in corners {
            if self.users(&corner) > 0 {
                continue;
            }
            if self.is_constrained(&corner) {
                self.virtual_corner(&corner, l1, l2)?;
            } else {
                self.delete(&corner)?;
            }
        }
        Ok(arc)
    }

    /// 角を共有する 2 本の線を、角から `d1` / `d2` の位置で切り落とす。面取りの線の ID を返す。
    /// 元の角の点は「仮想交点」として残し（両線の延長上）、そこからの距離寸法 2 つで大きさを決める。
    pub fn chamfer(&mut self, l1: &str, l2: &str, d1: f64, d2: Option<f64>) -> Result<String> {
        let d2 = d2.unwrap_or(d1);
        if d1 <= 0.0 || d2 <= 0.0 {
            fail!("距離は正の値にしてください");
        }
        let (a, b) = self.sides(l1, l2, "面取り")?;
        if a.corner != b.corner {
            fail!("2 本の線が角を共有していません");
        }
        if d1 >= a.length - EPS || d2 >= b.length - EPS {
            fail!("距離が大きすぎます");
        }
        let (p1, p2) = (self.point(a.at(d1)), self.point(b.at(d2)));
        self.shorten(&a, &b, &p1, &p2);
        let cut = self.line(&p1, &p2, false);
        let corner = match self.users(&a.corner) {
            0 => a.corner,
            _ => self.point(a.origin), // ほかの要素も使っている点は動かさず、新しい仮想交点を作る
        };
        self.virtual_corner(&corner, l1, l2)?;
        self.constrain("distance", &[&corner, &p1], Some(d1))?;
        self.constrain("distance", &[&corner, &p2], Some(d2))?;
        Ok(cut)
    }

    /// 2 本の線が共有する角（同じ点か、一致拘束でつながった 2 点）を探す。
    fn sides(&self, l1: &str, l2: &str, name: &str) -> Result<(Side, Side)> {
        let ends = |id: &str| self.line_entity(id).and_then(|e| e.ends());
        let (Some(first), Some(second)) = (ends(l1), ends(l2)) else {
            fail!("{name}は線と線に対して行います");
        };
        if l1 == l2 {
            fail!("{name}は線と線に対して行います");
        }
        for (i, p) in first.into_iter().enumerate() {
            for (j, q) in second.into_iter().enumerate() {
                if p == q || self.constraints.values().any(|c| joins(c, p, q)) {
                    return Ok((self.side(l1, first, i, p)?, self.side(l2, second, j, p)?));
                }
            }
        }
        fail!("2 本の線が角を共有していません")
    }

    fn side(&self, line: &str, ends: [&str; 2], end: usize, origin: &str) -> Result<Side> {
        let (corner, far) = (ends[end], ends[1 - end]);
        let (o, f) = (self.xy(origin), self.xy(far));
        let length = distance(o, f);
        if length < EPS {
            fail!("長さ 0 の線があります");
        }
        Ok(Side {
            line: line.into(),
            end,
            corner: corner.into(),
            far: far.into(),
            origin: o,
            direction: [0, 1].map(|k| (f[k] - o[k]) / length),
            length,
        })
    }

    /// 線の角の側の端を `p1` / `p2` に移し、長さ寸法を仮想交点からの距離に付け替える。
    fn shorten(&mut self, a: &Side, b: &Side, p1: &str, p2: &str) {
        for (side, p) in [(a, p1), (b, p2)] {
            self.entities[&side.line].set_end(side.end, p.into());
            for c in self.constraints.values_mut() {
                if c.kind == "length" && c.refs[0] == side.line {
                    c.kind = "distance".into();
                    c.refs = vec![a.corner.clone(), side.far.clone()];
                }
            }
        }
    }

    fn virtual_corner(&mut self, point: &str, l1: &str, l2: &str) -> Result<()> {
        self.constrain("point_on_line", &[point, l1], None)?;
        self.constrain("point_on_line", &[point, l2], None)?;
        Ok(())
    }
}
