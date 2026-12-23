//! 選んだ要素から、付ける拘束・寸法の種類を決める（スマート寸法など）。

use super::{owned, Sketch};
use crate::error::{fail, Error, Result};

impl Sketch {
    fn all_exist(&self, refs: &[String]) -> Result<()> {
        refs.iter().try_for_each(|r| self.entity(r).map(|_| ()))
    }

    fn is_line(&self, id: &str) -> bool {
        self.line_entity(id).is_some()
    }

    /// 要素の位置を表す点: 点はそのもの、円・円弧は中心。
    fn anchor(&self, id: &str) -> String {
        self.entities[id].center().unwrap_or(id).to_owned()
    }

    /// 拘束を付け、付けた拘束の ID を返す。参照の順は問わない（受け付ける順に並べ替える）。
    /// - 一致は、相手に合わせて 点-線上 / 点-円上 / 同心 にする
    /// - 固定は、線なら両端、円・円弧なら中心、スプライン・楕円・文字なら使っている点の固定にする
    /// - 複数の線の水平・垂直は、線ごとに付ける
    pub fn relate(&mut self, kind: &str, refs: &[String], value: Option<f64>) -> Result<Vec<String>> {
        self.all_exist(refs)?;
        let lines = refs.iter().filter(|r| self.is_line(r)).count();
        let points = refs.iter().filter(|r| self.entities[*r].is_point()).count();
        if kind == "fix" {
            let mut held = Vec::new();
            for r in refs {
                match self.entity(r).ok().filter(|e| e.is_line() || e.is_free()) {
                    Some(e) => held.extend(owned(e.points())),
                    None => held.push(self.anchor(r)),
                }
            }
            return held.iter().map(|p| self.constrain("fix", &[p], None)).collect();
        }
        if matches!(kind, "horizontal" | "vertical") && refs.len() > 1 && lines == refs.len() {
            return refs.iter().map(|r| self.constrain(kind, &[r], None)).collect();
        }
        let kind = match (kind, refs.len(), lines, points) {
            ("coincident", 2, 1.., 1..) => "point_on_line",
            ("coincident", 2, 0, 1) => "point_on_circle",
            ("coincident", 2, 0, 0) => "concentric",
            _ => kind,
        };
        let refs: Vec<&str> = refs.iter().map(String::as_str).collect();
        let mut refused = Error::new("拘束を付けられません");
        for order in permutations(&refs) {
            match self.constrain(kind, &order, value) {
                Ok(id) => return Ok(vec![id]),
                Err(e) => refused = e,
            }
        }
        Err(refused)
    }

    /// 選んだ要素に合う寸法を付け、その ID を返す。値を省くと今の値で作る。
    /// `kind`: 線・2 点の向き（"hdistance" 水平 / "vdistance" 垂直 / 省略で平行）、平行な 2 線の間隔（"distance"）、
    /// 円の "radius"（既定は 円 = 直径・円弧 = 半径）。円・円弧と、ほかの要素との距離は中心から測る。
    pub fn dimension(&mut self, refs: &[String], value: Option<f64>, kind: Option<&str>) -> Result<String> {
        self.all_exist(refs)?;
        let (kind, args) = self.choose(refs, kind)?;
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.constrain(&kind, &args, value)
    }

    fn choose(&self, refs: &[String], kind: Option<&str>) -> Result<(String, Vec<String>)> {
        let lines: Vec<String> = refs.iter().filter(|r| self.is_line(r)).cloned().collect();
        let points: Vec<String> = refs
            .iter()
            .filter(|r| !self.is_line(r))
            .map(|r| self.anchor(r))
            .collect();
        let first_end = |line: &str| self.entities[line].points()[0].to_owned();
        if let Some(kind @ ("hdistance" | "vdistance")) = kind {
            let ends = match (lines.as_slice(), points.is_empty()) {
                ([line], true) => owned(self.entities[line].points()),
                ([], _) => points,
                _ => Vec::new(),
            };
            let [a, b] = ends.as_slice() else {
                fail!("水平・垂直の寸法は、線 1 本か点（円の中心）2 つに付けます");
            };
            if a == b {
                fail!("同じ点どうしには寸法を付けられません");
            }
            return Ok((kind.into(), ends));
        }
        let (chosen, args) = match (lines.as_slice(), points.as_slice()) {
            ([_], []) => ("length", lines),
            ([a, b], []) if kind == Some("distance") => ("distance", vec![first_end(a), b.clone()]),
            ([_, _], []) => ("angle", lines),
            ([line], [point]) => ("distance", vec![point.clone(), line.clone()]),
            ([], [_, _]) => ("distance", points),
            ([], [_]) if self.entities[&refs[0]].is_round() => {
                let is_circle = self.entities[&refs[0]].type_name() == "circle";
                match kind.unwrap_or(if is_circle { "diameter" } else { "radius" }) {
                    "radius" => ("radius", refs.to_vec()),
                    "diameter" => ("diameter", refs.to_vec()),
                    other => fail!("円・円弧に {other} は付けられません"),
                }
            }
            _ => fail!("この組み合わせには寸法を付けられません（線 / 円 / 点と点 / 点と線 / 線と線）"),
        };
        Ok((chosen.into(), args))
    }
}

/// 並べ替えのすべて（元の順から）。拘束の参照は 3 つまでなので、それより多ければ元の順だけ。
fn permutations<'a>(items: &[&'a str]) -> Vec<Vec<&'a str>> {
    match *items {
        [a, b] => vec![vec![a, b], vec![b, a]],
        [a, b, c] => vec![
            vec![a, b, c],
            vec![a, c, b],
            vec![b, a, c],
            vec![b, c, a],
            vec![c, a, b],
            vec![c, b, a],
        ],
        _ => vec![items.to_vec()],
    }
}
