//! 段 4: セルが相手のどこにあるかを調べ、残すものを選ぶ。

use super::board::{Board, Cell, Half};
use super::Operation;
use crate::error::{Error, Result};
use crate::math::*;
use crate::query::locate::Place;

/// 相手の立体から見た、セルの場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Inside,
    Outside,
    /// 相手の面とぴったり重なり、外向きも同じ
    Same,
    /// 重なるが、外向きが逆（背中合わせ）
    Opposite,
}

/// 残すセル。
pub struct Kept {
    pub cell: Cell,
    /// できる立体の外向きが、曲面の法線と逆か
    pub flipped: bool,
}

impl Kept {
    /// できる立体の外から見て、左が面の内側になる向きの片側。
    pub fn outward(&self) -> impl Iterator<Item = Half> + '_ {
        let turn = |&h: &Half| if self.flipped { h.twin() } else { h };
        self.cell.halves.iter().map(turn)
    }
}

/// 演算の違いは、この表だけにある。`Some(true)` は裏返して残す。
fn rule(operation: Operation, solid: usize, side: Side) -> Option<bool> {
    use {Operation::*, Side::*};
    match (operation, solid, side) {
        (Union, _, Outside) | (Cut, 0, Outside) | (Common, _, Inside) => Some(false),
        (Cut, 1, Inside) => Some(true),
        // 重なった 2 枚からは、先の立体の 1 枚だけを残す
        (Union | Common, 0, Same) | (Cut, 0, Opposite) => Some(false),
        _ => None,
    }
}

pub fn keep(board: &Board, operation: Operation, cells: Vec<Cell>) -> Result<Vec<Kept>> {
    let whole = [0, 1].map(|k| {
        let boxes = board.scenes[k].patches.iter().map(|p| p.bounds);
        boxes.fold(Bounds::EMPTY, |a, b| a.join(&b))
    });
    let mut out = Vec::new();
    for cell in cells {
        let side = match whole[1 - cell.sheet.0].holds(cell.inside) {
            true => side(board, &cell)?,
            false => Side::Outside,
        };
        let flipped = board.patch(cell.sheet).flipped;
        if let Some(turned) = rule(operation, cell.sheet.0, side) {
            out.push(Kept {
                flipped: flipped != turned,
                cell,
            });
        }
    }
    Ok(out)
}

/// 背中合わせに重なるセルがあるか。
pub fn is_back_to_back(board: &Board, cells: &[Cell]) -> Result<bool> {
    for cell in cells {
        if side(board, cell)? == Side::Opposite {
            return Ok(true);
        }
    }
    Ok(false)
}

fn side(board: &Board, cell: &Cell) -> Result<Side> {
    let other = &board.scenes[1 - cell.sheet.0];
    let Some(under) = other.under(cell.inside) else {
        return Ok(match other.locate(cell.inside)? {
            Place::In => Side::Inside,
            _ => Side::Outside,
        });
    };
    let own = board.patch(cell.sheet);
    let facing = dot(own.outward(cell.inside), under.outward(cell.inside));
    match facing.abs() > 0.99 {
        true if facing > 0.0 => Ok(Side::Same),
        true => Ok(Side::Opposite),
        // 交わる線が刻まれていれば、中の点が相手の面を横切ることは無い
        false => Err(Error::Unsupported("ほとんど接する面")),
    }
}
