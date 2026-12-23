//! スイープの経路: スケッチの線・円弧を、断面に近い端から順に並べて 1 本の経路にする（D58）。

use std::collections::HashMap;

use crate::curves2::{distance, P2};
use crate::error::{fail, Result};
use crate::geom::{Placement, P3};
use crate::kernel::profile::{Profile, Segment};
use crate::part::context::Context;
use crate::sketch::Entity;

/// 経路のスケッチ → 始点から順に並べ、向きをそろえた経路（`Kernel::sweep` の `path`）。
///
/// 経路 = 作図線でない線・円弧・円が 1 本につながったもの（開いていても閉じていてもよい）。
/// 始点は、開いた経路なら断面（`near`）に近い端、閉じた経路なら断面に近い頂点。
pub fn sweep_path(ctx: &Context, sketch: &str, placement: Option<&Placement>, near: P3) -> Result<Profile> {
    let (feature, data) = ctx.sketch(sketch, "経路のスケッチ")?;
    let curves = feature.sketch.entities.iter().filter(|(_, e)| !e.construction());
    if feature
        .sketch
        .entities
        .values()
        .any(|e| matches!(e, Entity::Text { .. }) && !e.construction())
    {
        fail!("文字は経路にできません");
    }
    let segments: Vec<Segment> = curves.filter_map(|(id, _)| feature.segment(id)).collect();
    if segments.is_empty() {
        fail!("経路のスケッチに線・円弧がありません");
    }
    let mut path = Profile {
        plane: data.profile.plane,
        loops: vec![segments],
    };
    if let Some(by) = placement {
        path = path.placed(by);
    }
    let segments = path.loops.remove(0);
    let round = segments.iter().any(|s| s.ends().is_none());
    if round && segments.len() > 1 {
        fail!(
            "円・楕円・閉じたスプラインは単独でだけ経路にできます（ほかの線とつなぐなら円弧にしてください）"
        );
    }
    path.loops.push(match round {
        true => segments,
        false => in_order(segments, path.plane.to_local(near))?,
    });
    Ok(path)
}

/// 1 本につながった線・円弧を、`near` に近い端から順にたどる。逆向きにたどる要素は反転する。
fn in_order(segments: Vec<Segment>, near: P2) -> Result<Vec<Segment>> {
    let sizes = segments.iter().flat_map(|s| &s.points).flatten();
    let grid = 1e-6 * sizes.fold(1.0f64, |a, v| a.max(v.abs()));
    let node = |p: P2| p.map(|v| (v / grid).round_ties_even() as i64);
    let ends = |s: &Segment| s.ends().unwrap_or_default();

    let points: Vec<P2> = segments.iter().flat_map(ends).collect();
    let mut degree: HashMap<[i64; 2], usize> = HashMap::new();
    points
        .iter()
        .for_each(|&p| *degree.entry(node(p)).or_default() += 1);
    if degree.values().any(|&n| n > 2) {
        fail!("経路が枝分かれしています（1 本につながった線にしてください）");
    }
    let loose: Vec<P2> = points
        .iter()
        .copied()
        .filter(|&p| degree[&node(p)] == 1)
        .collect();
    if !matches!(loose.len(), 0 | 2) {
        fail!("経路が途切れています（1 本につながった線にしてください）");
    }
    let candidates = if loose.is_empty() { &points } else { &loose };
    let nearest = candidates
        .iter()
        .min_by(|a, b| distance(**a, near).total_cmp(&distance(**b, near)));
    let mut here = node(nearest.copied().unwrap_or_default());
    let (mut left, mut path) = (segments, Vec::new());
    while !left.is_empty() {
        let Some(i) = left.iter().position(|s| ends(s).map(node).contains(&here)) else {
            fail!("経路が離れた線を含んでいます（1 本につながった線にしてください）");
        };
        let step = left.remove(i);
        let step = if node(ends(&step)[0]) == here {
            step
        } else {
            step.reversed()
        };
        here = node(ends(&step)[1]);
        path.push(step);
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_followed_from_the_near_end() {
        let lines = || {
            vec![
                Segment::line("L2", [10.0, 0.0], [10.0, 5.0]),
                Segment::line("L1", [10.0, 0.0], [0.0, 0.0]),
            ]
        };
        let path = in_order(lines(), [1.0, 0.0]).unwrap();
        let tags: Vec<&str> = path.iter().map(|s| s.tag.as_str()).collect();
        assert_eq!(
            (tags, path[0].ends()),
            (vec!["L1", "L2"], Some([[0.0, 0.0], [10.0, 0.0]]))
        );
        let mut broken = lines();
        broken.push(Segment::line("L3", [10.0, 0.0], [20.0, 0.0]));
        assert!(in_order(broken, [0.0, 0.0]).unwrap_err().0.contains("枝分かれ"));
    }
}
