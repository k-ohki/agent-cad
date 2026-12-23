//! まとまった図形の作図: 矩形・中心矩形・長穴・正多角形。形を保つ拘束も付ける。

use std::f64::consts::TAU;

use super::{PointRef, Sketch, EPS};
use crate::curves2::distance;
use crate::error::{fail, Result};

impl Sketch {
    /// 矩形（4 線 + 水平 / 垂直）。線の ID を返す。
    pub fn rect(&mut self, a: &PointRef, b: &PointRef) -> Result<Vec<String>> {
        let ([ax, ay], [bx, by]) = (self.at(a), self.at(b));
        // 既にある点（原点など）に合わせた角は、その点をそのまま使う
        let corners =
            [a.clone(), [bx, ay].into(), b.clone(), [ax, by].into()].map(|p: PointRef| self.as_point(&p));
        let lines = self.ring(&corners);
        for i in [0, 2] {
            self.constrain("horizontal", &[&lines[i]], None)?;
        }
        for i in [1, 3] {
            self.constrain("vertical", &[&lines[i]], None)?;
        }
        Ok(lines)
    }

    /// 中心矩形（一般的な 3D CAD と同じ作り）: 矩形 + 対角の作図線 2 本 + 中心点が対角線の中点。
    /// 線の ID（4 辺, 対角 2 本）を返す。
    pub fn center_rect(&mut self, center: &PointRef, corner: &PointRef) -> Result<Vec<String>> {
        let (c, k) = (self.at(center), self.at(corner));
        let mut lines = self.rect(&[2.0 * c[0] - k[0], 2.0 * c[1] - k[1]].into(), corner)?;
        let corners: Vec<String> = lines
            .iter()
            .map(|l| self.entities[l].points()[0].into())
            .collect();
        let center = self.as_point(center);
        let diagonals = [0, 1].map(|i| self.line(&corners[i], &corners[i + 2], true));
        self.constrain("midpoint", &[&center, &diagonals[0]], None)?;
        lines.extend(diagonals);
        Ok(lines)
    }

    /// 直線スロット（長穴）: 中心線（作図線）+ 両端の半円 + 2 本の線。正接 ×4 と「半径が等しい」で形を保つ。
    /// [線, 円弧, 線, 円弧, 中心線] を返す。
    pub fn slot(&mut self, c1: &PointRef, c2: &PointRef, radius: f64) -> Result<Vec<String>> {
        let (c1, c2) = (self.as_point(c1), self.as_point(c2));
        let ([x1, y1], [x2, y2]) = (self.xy(&c1), self.xy(&c2));
        let length = distance([x1, y1], [x2, y2]);
        if length < EPS || radius < EPS {
            fail!("スロットの長さと幅は正の値にしてください");
        }
        let (nx, ny) = (-(y2 - y1) / length * radius, (x2 - x1) / length * radius);
        let [a1, a2] = [[x1 + nx, y1 + ny], [x2 + nx, y2 + ny]].map(|p| self.point(p));
        let [b1, b2] = [[x1 - nx, y1 - ny], [x2 - nx, y2 - ny]].map(|p| self.point(p));
        let (line_b, arc2) = (self.line(&b1, &b2, false), self.arc(&c2, &b2, &a2, false));
        let (line_a, arc1) = (self.line(&a2, &a1, false), self.arc(&c1, &a1, &b1, false));
        let axis = self.line(&c1, &c2, true);
        for (line, arc) in [
            (&line_b, &arc2),
            (&line_a, &arc2),
            (&line_a, &arc1),
            (&line_b, &arc1),
        ] {
            self.constrain("tangent", &[line, arc], None)?;
        }
        self.constrain("equal", &[&arc1, &arc2], None)?;
        Ok(vec![line_b, arc2, line_a, arc1, axis])
    }

    /// 正多角形: 頂点が作図線の円（外接円）に乗り、辺の長さが等しい。[辺…, 外接円] を返す。
    pub fn polygon(&mut self, center: &PointRef, vertex: &PointRef, sides: usize) -> Result<Vec<String>> {
        if !(3..=40).contains(&sides) {
            fail!("辺の数は 3〜40 にしてください");
        }
        let center = self.as_point(center);
        let (c, v) = (self.xy(&center), self.at(vertex));
        let (radius, start) = (distance(c, v), (v[1] - c[1]).atan2(v[0] - c[0]));
        if radius < EPS {
            fail!("大きさ 0 の多角形は作れません");
        }
        let circle = self.circle(&center, radius, true);
        let mut corners = vec![self.as_point(vertex)];
        for i in 1..sides {
            let (sin, cos) = (start + TAU * i as f64 / sides as f64).sin_cos();
            corners.push(self.point([c[0] + radius * cos, c[1] + radius * sin]));
        }
        let mut lines = self.ring(&corners);
        for p in &corners {
            self.constrain("point_on_circle", &[p, &circle], None)?;
        }
        for line in &lines[1..] {
            self.constrain("equal", &[&lines[0], line], None)?;
        }
        lines.push(circle);
        Ok(lines)
    }

    fn ring(&mut self, corners: &[String]) -> Vec<String> {
        let next = |i: usize| &corners[(i + 1) % corners.len()];
        (0..corners.len())
            .map(|i| self.line(&corners[i], next(i), false))
            .collect()
    }
}
