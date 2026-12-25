//! 汎用の非線形拘束ソルバ（スケッチ 2D とアセンブリの合致 3D で共用。設計は docs/SPEC.md 2 章）。
//!
//! - 変数は 1 本のベクトル x。拘束は「種類 + 変数の番号 + 定数」
//! - 解法: 双対形式の Levenberg-Marquardt
//!   dx = W⁻¹Jᵀ (J W⁻¹ Jᵀ + λI)⁻¹ (−r)。
//!   λ→0 で「重み付き最小ノルム Newton」になり、自由度が残る系では今の形からの移動が最小の解へ動く
//! - ドラッグ: 掴んだ変数を目標値へ置き、その変数の移動コスト W を大きくして解く
//! - 診断: 自由度・冗長・矛盾の原因・まだ動ける変数

use std::collections::BTreeMap;

use crate::kinds::KindDef;
use crate::linalg::{dot, norm, rank, Skyline};

/// 少しずつ解くとき: 続けて 2 回の修正の長さの比がこれより小さければ、今の形とつながった解に向かっているとみなす。
const SMOOTH: f64 = 0.3;
/// 少しずつ解くときの、いちばん短い歩幅（全体を 1 として）。
const SHORTEST: f64 = 1.0 / 1024.0;

struct Constraint {
    kind: &'static KindDef,
    params: Vec<usize>,
    consts: Vec<f64>,
    /// 最初の残差の番号
    row: usize,
    /// 一時的に無効にしている（矛盾の原因を探すとき）
    off: bool,
}

#[derive(Default)]
pub struct System {
    pub x: Vec<f64>,
    pub fixed: Vec<bool>,
    cons: Vec<Constraint>,
    n_res: usize,
    /// 長さの目安（許容誤差の基準）。合致のように形の大きさが定数の側にあるときは、使う側が入れる（D70）
    pub length_scale: f64,
    /// 変数ごとの大きさの目安（空 = すべて 1）。長さと回転（四元数）が混ざるとき、長さの変数を length_scale で
    /// 割った単位で解く。部品の原点から遠い軸のまわりの回転（扉のヒンジ）が解けるように（D70）
    pub param_scale: Vec<f64>,
}

pub struct Solved {
    pub ok: bool,
    pub iterations: usize,
    pub residual: f64,
}

/// 自由な変数だけの、残差のヤコビアン。拘束ごとに、使う変数（重複なし）と、残差の数 × 変数の数の値を持つ。
struct Pattern {
    /// 自由な変数の番号
    free: Vec<usize>,
    /// 拘束 → 自由な変数の中での番号（重複なし）
    cols: Vec<Vec<usize>>,
    /// 拘束 → 局所変数ごとの、cols の中の位置（固定なら None）
    slots: Vec<Vec<Option<usize>>>,
}

struct Linear {
    r: Vec<f64>,
    /// 残差の番号 → cols に対応する値
    rows: Vec<Vec<f64>>,
}

/// つながった変数の組ごとの、ヤコビアンの行空間の正規直交基底。
struct Block {
    vars: Vec<usize>,
    basis: Vec<Sparse>,
}

/// 0 でない範囲だけを持つベクトル。
struct Sparse {
    start: usize,
    val: Vec<f64>,
}

impl Sparse {
    fn new(v: &[f64]) -> Self {
        let start = v.iter().position(|&a| a != 0.0).unwrap_or(0);
        let end = v.iter().rposition(|&a| a != 0.0).map_or(start, |i| i + 1);
        Self {
            start,
            val: v[start..end].to_vec(),
        }
    }
}

pub struct Diagnosis {
    pub dof: usize,
    /// 自由度を 1 つも奪わない拘束
    pub redundant: Vec<usize>,
    /// 矛盾の原因（後から追加した方を優先）
    pub conflicting: Vec<usize>,
    /// まだ動ける変数
    pub free_params: Vec<usize>,
    blocks: Vec<Block>,
}

impl Diagnosis {
    /// 定義状態: "under"（未定義） / "full"（完全定義） / "over"（過剰定義）。
    pub fn state(&self) -> &'static str {
        match self.dof {
            _ if !self.conflicting.is_empty() || !self.redundant.is_empty() => "over",
            0 => "full",
            _ => "under",
        }
    }

    /// 指定した変数だけを見たときの自由度（部品ごとの自由度の表示用）。
    pub fn dof_of(&self, params: &[usize]) -> usize {
        let count = |b: &Block| {
            let cols = (0..b.vars.len()).filter(|&i| params.contains(&b.vars[i]));
            rank(cols.map(|i| b.null_part(i)).collect(), 1e-6)
        };
        self.blocks
            .iter()
            .filter(|b| b.basis.len() < b.vars.len())
            .map(count)
            .sum()
    }
}

impl Block {
    /// i 番目の変数だけを動かす向きのうち、拘束に触れない成分（零空間への射影）。
    fn null_part(&self, i: usize) -> Vec<f64> {
        let mut v = vec![0.0; self.vars.len()];
        v[i] = 1.0;
        orthogonalize(&mut v, &self.basis);
        v
    }
}

/// v から、正規直交な basis の成分を除き、残りの長さを返す。
/// 1 回で長さが大きく減ったら桁落ちしているので、もう 1 回除く（2 回で十分なことが知られている）。
fn orthogonalize(v: &mut [f64], basis: &[Sparse]) -> f64 {
    let mut size = norm(v);
    for _ in 0..2 {
        // v の 0 でない範囲。basis を引くと広がる
        let (mut lo, mut hi) = (v.iter().position(|&a| a != 0.0).unwrap_or(0), v.len());
        while hi > lo && v[hi - 1] == 0.0 {
            hi -= 1;
        }
        for q in basis {
            let end = q.start + q.val.len();
            let (a, b) = (lo.max(q.start), hi.min(end));
            if a >= b {
                continue;
            }
            let s = dot(&q.val[a - q.start..b - q.start], &v[a..b]);
            if s != 0.0 {
                v[q.start..end]
                    .iter_mut()
                    .zip(&q.val)
                    .for_each(|(x, y)| *x -= s * y);
                (lo, hi) = (lo.min(q.start), hi.max(end));
            }
        }
        let rest = norm(v);
        if rest > 0.5 * size {
            return rest;
        }
        size = rest;
    }
    size
}

fn largest(r: &[f64]) -> f64 {
    r.iter().fold(0.0, |m, v| v.abs().max(m))
}

impl System {
    pub fn new() -> Self {
        Self {
            length_scale: 1.0,
            ..Self::default()
        }
    }

    pub fn add_param(&mut self, value: f64, fixed: bool) -> usize {
        self.x.push(value);
        self.fixed.push(fixed);
        self.x.len() - 1
    }

    /// 変数・定数の数は呼ぶ側で確かめておく。
    pub fn add(&mut self, kind: &'static KindDef, params: Vec<usize>, consts: Vec<f64>) -> usize {
        self.cons.push(Constraint {
            kind,
            params,
            consts,
            row: self.n_res,
            off: false,
        });
        self.n_res += kind.n_res;
        self.cons.len() - 1
    }

    pub fn n_constraints(&self) -> usize {
        self.cons.len()
    }

    // ------------------------------------------------------------ 評価
    fn pattern(&self) -> Pattern {
        let free: Vec<usize> = (0..self.x.len()).filter(|&i| !self.fixed[i]).collect();
        let mut place = vec![None; self.x.len()];
        free.iter().enumerate().for_each(|(k, &i)| place[i] = Some(k));
        let (mut cols, mut slots) = (Vec::new(), Vec::new());
        for c in &self.cons {
            let mut own: Vec<usize> = Vec::new();
            let mut slot = |p: &usize| {
                place[*p].map(|k| {
                    own.iter().position(|&o| o == k).unwrap_or_else(|| {
                        own.push(k);
                        own.len() - 1
                    })
                })
            };
            slots.push(c.params.iter().map(&mut slot).collect());
            cols.push(own);
        }
        Pattern { free, cols, slots }
    }

    fn linearize(&self, x: &[f64], pat: &Pattern) -> Linear {
        let mut out = Linear {
            r: vec![0.0; self.n_res],
            rows: Vec::with_capacity(self.n_res),
        };
        let (mut local, mut jac) = (Vec::new(), Vec::new());
        for ((c, cols), slots) in self.cons.iter().zip(&pat.cols).zip(&pat.slots) {
            let (n, m) = (c.kind.n_params, c.kind.n_res);
            if c.off {
                out.rows.extend((0..m).map(|_| vec![0.0; cols.len()]));
                continue;
            }
            local.clear();
            local.extend(c.params.iter().map(|&p| x[p]));
            jac.clear();
            jac.resize(n * m, 0.0);
            (c.kind.eval)(&local, &c.consts, &mut out.r[c.row..c.row + m], &mut jac);
            for g in jac.chunks_exact(n) {
                let mut row = vec![0.0; cols.len()];
                for (slot, v) in slots.iter().zip(g) {
                    if let Some(s) = slot {
                        row[*s] += v;
                    }
                }
                out.rows.push(row);
            }
        }
        out
    }

    fn scale(&self, x: &[f64]) -> f64 {
        largest(x).max(self.length_scale).max(1.0)
    }

    /// 拘束ごとの最大の残差（絶対値）。
    pub fn residuals(&self) -> Vec<f64> {
        let r = self.linearize(&self.x, &self.pattern()).r;
        self.cons
            .iter()
            .map(|c| largest(&r[c.row..c.row + c.kind.n_res]))
            .collect()
    }

    // ------------------------------------------------------------ 求解
    /// 解いて x を更新する（解けなくても、残差がいちばん小さい所まで動く）。
    pub fn solve(&mut self, max_iter: usize, drag: &BTreeMap<usize, f64>, drag_weight: f64) -> Solved {
        let mut x = self.x.clone();
        let mut winv = match self.param_scale.is_empty() {
            true => vec![1.0; x.len()],
            false => self.param_scale.iter().map(|s| s * s).collect(),
        };
        for (&p, &target) in drag {
            if !self.fixed[p] {
                x[p] = target;
                winv[p] = 1.0 / drag_weight;
            }
        }
        let pat = self.pattern();
        let winv: Vec<f64> = pat.free.iter().map(|&i| winv[i]).collect();
        let mut normal = Normal::new(self, &pat);
        let mut lin = self.linearize(&x, &pat);
        let size = self.scale(&x);
        let (converged, acceptable) = (1e-11 * size, 1e-7 * size);
        let mut err = norm(&lin.r);
        let (mut lam, mut iterations) = (1e-10_f64, 0);
        while iterations < max_iter && !pat.free.is_empty() && largest(&lin.r) > converged {
            iterations += 1;
            normal.assemble(&lin, &winv);
            let mean = (normal.a.trace() / lin.r.len() as f64).max(1e-30);
            let gradient = normal.back(&lin, &winv, &lin.r);
            if norm(&gradient) < 1e-12 * err.max(1e-300) * mean.sqrt() {
                break; // 最小二乗の停留点（矛盾）
            }
            let mut step = None;
            while lam < 1e9 {
                if let Some(y) = normal.solve(lam * mean, &lin.r) {
                    let mut xn = x.clone();
                    let dx = normal.back(&lin, &winv, &y);
                    pat.free.iter().zip(dx).for_each(|(&i, d)| xn[i] -= d);
                    let next = self.linearize(&xn, &pat);
                    let en = norm(&next.r);
                    if en.is_finite() && en < err {
                        step = Some((xn, next, en));
                        break;
                    }
                }
                lam = (lam * 10.0).max(1e-6);
            }
            let Some((xn, next, en)) = step else { break };
            let stalled = err - en < 1e-13 * err;
            (x, lin, err) = (xn, next, en);
            lam = (lam * 0.1).max(1e-10);
            if stalled {
                break;
            }
        }
        self.x = x;
        let residual = largest(&lin.r);
        Solved {
            ok: residual < acceptable,
            iterations,
            residual,
        }
    }

    /// 今の形とつながった解へ解く（寸法を大きく変えても、形が裏返らない）。
    ///
    /// 残差の目標を、今の値から 0 へ少しずつ動かす。寸法を少しずつ変えるのと同じで、成り立っている拘束は途中も成り立つ。
    /// 最初は全部を 1 歩で試し、素直に収束しなければ歩幅を半分にするので、小さな変更の手間は [`Self::solve`] と変わらない。
    /// 途中に解が無いときは、進めた所から、それでもだめなら元の形から、まとめて解く。
    pub fn follow(&mut self, max_iter: usize) -> Solved {
        let start = self.x.clone();
        let pat = self.pattern();
        let first = self.linearize(&start, &pat).r;
        let mut normal = Normal::new(self, &pat);
        let (mut done, mut step, mut iterations) = (0.0, 1.0_f64, 0);
        while step >= SHORTEST && !pat.free.is_empty() {
            let next = (done + step).min(1.0);
            let goal: Vec<f64> = first.iter().map(|r| r * (1.0 - next)).collect();
            let found = self.newton(&pat, &mut normal, &goal, &mut iterations);
            let Some((x, residual)) = found else {
                step *= 0.5;
                continue;
            };
            self.x = x;
            if next >= 1.0 {
                return Solved {
                    ok: true,
                    iterations,
                    residual,
                };
            }
            (done, step) = (next, step * 2.0);
        }
        let mut last = self.solve(max_iter, &BTreeMap::new(), 1.0);
        if !last.ok && done > 0.0 {
            self.x = start;
            last = self.solve(max_iter, &BTreeMap::new(), 1.0);
        }
        last.iterations += iterations;
        last
    }

    /// 残差が `goal` になる形を、今の形から減衰なしのニュートン法で求める。修正が素直に縮まなければ諦める。
    /// 縮み方は残差ではなく動く量で測る（残差には角度と長さが混ざっている）。
    fn newton(
        &self,
        pat: &Pattern,
        normal: &mut Normal,
        goal: &[f64],
        iterations: &mut usize,
    ) -> Option<(Vec<f64>, f64)> {
        let mut x = self.x.clone();
        let size = self.scale(&x);
        let winv = vec![1.0; pat.free.len()];
        let mut before = f64::INFINITY;
        loop {
            let mut lin = self.linearize(&x, pat);
            lin.r.iter_mut().zip(goal).for_each(|(r, g)| *r -= g);
            let residual = largest(&lin.r);
            let good = residual < 1e-7 * size;
            if residual <= 1e-11 * size {
                return Some((x, residual));
            }
            *iterations += 1;
            normal.assemble(&lin, &winv);
            let mean = (normal.a.trace() / lin.r.len() as f64).max(1e-30);
            let y = normal.solve(1e-12 * mean, &lin.r)?;
            let dx = normal.back(&lin, &winv, &y);
            let moved = norm(&dx);
            if moved.is_nan() || moved >= SMOOTH * before {
                return good.then_some((x, residual)); // 丸め誤差まで解けたか、素直に縮まない
            }
            pat.free.iter().zip(dx).for_each(|(&i, d)| x[i] -= d);
            before = moved;
        }
    }

    fn settle(&mut self) -> bool {
        self.solve(80, &BTreeMap::new(), 1.0).ok
    }

    /// 変数を目標値へ引っ張って解く。解けなければ元の状態に戻す。
    pub fn drag(&mut self, targets: &BTreeMap<usize, f64>, max_iter: usize) -> Solved {
        let backup = self.x.clone();
        let res = self.solve(max_iter, targets, 1e3);
        if !res.ok {
            self.x = backup;
        }
        res
    }

    // ------------------------------------------------------------ 診断
    /// 自由度・冗長・矛盾を判定する。x は変えない。
    pub fn diagnose(&mut self) -> Diagnosis {
        let saved = self.x.clone();
        let mut culprits = Vec::new();
        if largest(&self.residuals()) >= 1e-7 * self.scale(&self.x) && !self.settle() {
            culprits = self.find_culprits(&saved);
        }
        let mut d = self.rank_analysis();
        d.conflicting = culprits;
        self.x = saved;
        self.cons.iter_mut().for_each(|c| c.off = false);
        d
    }

    fn settles_from(&mut self, start: &[f64]) -> bool {
        self.x = start.to_vec();
        self.settle()
    }

    /// 矛盾の原因を探す。残差が残った拘束のうち、後に追加したものから順に外し、解けるようになる最小の組を返す。
    /// 終わったとき、原因の拘束は無効のままで、x は残りを解いた状態。
    fn find_culprits(&mut self, start: &[f64]) -> Vec<usize> {
        let mut off = Vec::new();
        'search: for _ in 0..4 {
            let tol = 1e-7 * self.scale(&self.x);
            let res = self.residuals();
            let group: Vec<usize> = (0..res.len())
                .rev()
                .filter(|&i| res[i] >= tol && !self.cons[i].off)
                .collect();
            if group.is_empty() {
                break;
            }
            for c in group {
                self.cons[c].off = true;
                off.push(c);
                if self.settles_from(start) {
                    for &c in &off[..off.len() - 1] {
                        // 外しすぎた分を戻す
                        self.cons[c].off = false;
                        self.cons[c].off = !self.settles_from(start);
                    }
                    self.settles_from(start);
                    break 'search;
                }
            }
        }
        (0..self.cons.len()).filter(|&i| self.cons[i].off).collect()
    }

    /// ヤコビアンの行を追加順に直交化して、ランクを増やす行かどうかを調べる。つながっていない変数の組は別々に扱う。
    fn rank_analysis(&self) -> Diagnosis {
        let pat = self.pattern();
        let lin = self.linearize(&self.x, &pat);
        let group = components(pat.free.len(), &pat.cols);
        let n_groups = group.iter().max().map_or(0, |g| g + 1);
        let mut blocks: Vec<Block> = (0..n_groups)
            .map(|_| Block {
                vars: Vec::new(),
                basis: Vec::new(),
            })
            .collect();
        let mut place = vec![0; pat.free.len()];
        for (k, &g) in group.iter().enumerate() {
            place[k] = blocks[g].vars.len();
            blocks[g].vars.push(pat.free[k]);
        }
        let tol = 1e-7 * self.scale(&self.x);
        let mut redundant = Vec::new();
        for (ci, (c, cols)) in self.cons.iter().zip(&pat.cols).enumerate() {
            let rows = c.row..c.row + c.kind.n_res;
            let mut independent = false;
            for row in &lin.rows[rows.clone()] {
                let size = norm(row);
                if size < 1e-12 {
                    continue;
                }
                let block = &mut blocks[group[cols[0]]];
                if block.basis.len() >= block.vars.len() {
                    continue;
                }
                let mut v = vec![0.0; block.vars.len()];
                cols.iter().zip(row).for_each(|(&k, a)| v[place[k]] = a / size);
                let rest = orthogonalize(&mut v, &block.basis);
                if rest > 1e-7 {
                    v.iter_mut().for_each(|a| *a /= rest);
                    block.basis.push(Sparse::new(&v));
                    independent = true;
                }
            }
            if !independent && !c.off && largest(&lin.r[rows]) < tol {
                redundant.push(ci);
            }
        }
        let dof = blocks.iter().map(|b| b.vars.len() - b.basis.len()).sum();
        let mut free_params: Vec<usize> = blocks
            .iter()
            .filter(|b| b.basis.len() < b.vars.len())
            .flat_map(|b| {
                (0..b.vars.len())
                    .filter(|&i| norm(&b.null_part(i)) > 1e-6)
                    .map(|i| b.vars[i])
            })
            .collect();
        free_params.sort_unstable();
        Diagnosis {
            dof,
            redundant,
            conflicting: Vec::new(),
            free_params,
            blocks,
        }
    }
}

/// 変数 → つながった組の番号（1 つの拘束が使う変数はつながっている）。
fn components(n: usize, cols: &[Vec<usize>]) -> Vec<usize> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..n).collect();
    for c in cols {
        for w in c.windows(2) {
            let (a, b) = (root(&mut parent, w[0]), root(&mut parent, w[1]));
            parent[a.max(b)] = a.min(b);
        }
    }
    let (mut number, mut next) = (vec![usize::MAX; n], 0);
    (0..n)
        .map(|i| {
            let r = root(&mut parent, i);
            if number[r] == usize::MAX {
                number[r] = next;
                next += 1;
            }
            number[r]
        })
        .collect()
}

/// 正規方程式 A = J W⁻¹ Jᵀ。行（残差）を、つながりの近い順に並べて持つ。
struct Normal<'a> {
    pat: &'a Pattern,
    /// 残差の番号 → 行列の行
    place: Vec<usize>,
    /// 拘束の、最初の残差の番号と残差の数
    spans: Vec<(usize, usize)>,
    /// 変数を共有する拘束の組 (a, b) と、共有する変数の (a の中の位置, b の中の位置)。a ≥ b
    pairs: Vec<Pair>,
    a: Skyline,
    work: Skyline,
}

struct Pair {
    a: usize,
    b: usize,
    shared: Vec<(usize, usize)>,
}

impl<'a> Normal<'a> {
    fn new(sys: &System, pat: &'a Pattern) -> Self {
        let n = sys.cons.len();
        let mut users: Vec<Vec<(usize, usize)>> = vec![Vec::new(); pat.free.len()];
        for (c, cols) in pat.cols.iter().enumerate() {
            cols.iter().enumerate().for_each(|(s, &k)| users[k].push((c, s)));
        }
        let mut pairs = Vec::new();
        let mut near: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (a, cols) in pat.cols.iter().enumerate() {
            let mut shared: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
            for (sa, &k) in cols.iter().enumerate() {
                for &(b, sb) in users[k].iter().take_while(|u| u.0 <= a) {
                    shared.entry(b).or_default().push((sa, sb));
                }
            }
            for (b, shared) in shared {
                if a != b {
                    near[a].push(b);
                    near[b].push(a);
                }
                pairs.push(Pair { a, b, shared });
            }
        }
        let spans: Vec<(usize, usize)> = sys.cons.iter().map(|c| (c.row, c.kind.n_res)).collect();
        let (mut place, mut next) = (vec![0; sys.n_res], 0);
        for c in narrow_order(&near) {
            let (row, count) = spans[c];
            for p in &mut place[row..row + count] {
                *p = next;
                next += 1;
            }
        }
        let mut first: Vec<usize> = (0..sys.n_res).collect();
        for p in &pairs {
            let low = place[spans[p.a].0].min(place[spans[p.b].0]);
            for (row, count) in [spans[p.a], spans[p.b]] {
                place[row..row + count]
                    .iter()
                    .for_each(|&i| first[i] = first[i].min(low));
            }
        }
        let a = Skyline::new(first);
        Self {
            pat,
            place,
            spans,
            pairs,
            work: a.clone(),
            a,
        }
    }

    fn assemble(&mut self, lin: &Linear, winv: &[f64]) {
        self.a.clear();
        for p in &self.pairs {
            let cols = &self.pat.cols[p.a];
            let ((ra, na), (rb, nb)) = (self.spans[p.a], self.spans[p.b]);
            for i in ra..ra + na {
                for j in rb..if p.a == p.b { i + 1 } else { rb + nb } {
                    let (x, y) = (&lin.rows[i], &lin.rows[j]);
                    let v = p.shared.iter().map(|&(s, t)| x[s] * winv[cols[s]] * y[t]).sum();
                    let (u, w) = (self.place[i], self.place[j]);
                    self.a.add(u.max(w), u.min(w), v);
                }
            }
        }
    }

    /// (A + μI) y = r。正定値でなければ None。
    fn solve(&mut self, mu: f64, r: &[f64]) -> Option<Vec<f64>> {
        let mut b = vec![0.0; r.len()];
        self.place.iter().zip(r).for_each(|(&p, v)| b[p] = *v);
        self.a
            .solve_shifted(mu, &mut b, &mut self.work)
            .then(|| self.place.iter().map(|&p| b[p]).collect())
    }

    /// W⁻¹ Jᵀ y。
    fn back(&self, lin: &Linear, winv: &[f64], y: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; winv.len()];
        for (cols, &(row, count)) in self.pat.cols.iter().zip(&self.spans) {
            for i in row..row + count {
                cols.iter()
                    .zip(&lin.rows[i])
                    .for_each(|(&k, v)| out[k] += v * y[i]);
            }
        }
        out.iter_mut().zip(winv).for_each(|(o, w)| *o *= w);
        out
    }
}

/// つながりの近いものが近くに並ぶ順（逆 Cuthill-McKee）。
fn narrow_order(near: &[Vec<usize>]) -> Vec<usize> {
    let degree = |i: &usize| near[*i].len();
    let mut seeds: Vec<usize> = (0..near.len()).collect();
    seeds.sort_by_key(degree);
    let (mut seen, mut order) = (vec![false; near.len()], Vec::with_capacity(near.len()));
    for s in seeds {
        if seen[s] {
            continue;
        }
        seen[s] = true;
        let mut head = order.len();
        order.push(s);
        while head < order.len() {
            let mut next: Vec<usize> = near[order[head]].iter().copied().filter(|&i| !seen[i]).collect();
            next.sort_by_key(degree);
            for i in next {
                if !seen[i] {
                    seen[i] = true;
                    order.push(i);
                }
            }
            head += 1;
        }
    }
    order.reverse();
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::{find, KINDS};

    fn params<const N: usize>(s: &mut System, values: [f64; N]) -> Vec<usize> {
        values.map(|v| s.add_param(v, false)).to_vec()
    }

    fn add(s: &mut System, kind: &str, params: Vec<usize>, consts: &[f64]) -> usize {
        s.add(find(kind).unwrap(), params, consts.to_vec())
    }

    fn solve(s: &mut System) -> bool {
        s.solve(100, &BTreeMap::new(), 1.0).ok
    }

    #[test]
    fn a_distance_is_reached() {
        let mut s = System::new();
        let p = [(0.0, true), (0.0, true), (3.0, false), (0.0, true)].map(|(v, f)| s.add_param(v, f));
        add(&mut s, "hdist", p.to_vec(), &[5.0, 1.0]);
        assert!(solve(&mut s) && (s.x[p[2]] - 5.0).abs() < 1e-9);
        let d = s.diagnose();
        assert_eq!((d.dof, d.state()), (0, "full"));
    }

    #[test]
    fn a_contradiction_is_blamed_on_the_later_constraint() {
        let mut s = System::new();
        let a = params(&mut s, [1.0]);
        add(&mut s, "param_value", a.clone(), &[1.0]);
        add(&mut s, "param_value", a, &[2.0]);
        assert!(!solve(&mut s));
        let x = s.x.clone();
        assert_eq!(s.diagnose().conflicting, [1]);
        assert_eq!(s.x, x);
    }

    /// 自動微分のヤコビアンを、中心差分と比べる。
    #[test]
    fn derivatives_of_every_kind() {
        let mut seed = 1u64;
        let mut random = |low: f64, high: f64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            low + (high - low) * (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        for kind in KINDS {
            for _ in 0..4 {
                let mut x: Vec<f64> = (0..kind.n_params).map(|_| random(-3.0, 3.0)).collect();
                x.iter_mut().skip(3).take(4).for_each(|v| *v += 2.0);
                let c: Vec<f64> = (0..kind.n_consts).map(|_| random(0.5, 2.0)).collect();
                let evaluate = |x: &[f64]| {
                    let mut r = vec![0.0; kind.n_res];
                    let mut j = vec![0.0; kind.n_res * kind.n_params];
                    (kind.eval)(x, &c, &mut r, &mut j);
                    (r, j)
                };
                let (_, jacobian) = evaluate(&x);
                let h = 1e-6;
                for p in 0..kind.n_params {
                    let moved = |by: f64| {
                        let mut x = x.clone();
                        x[p] += by;
                        evaluate(&x).0
                    };
                    let (up, down) = (moved(h), moved(-h));
                    for r in 0..kind.n_res {
                        let slope = (up[r] - down[r]) / (2.0 * h);
                        let found = jacobian[r * kind.n_params + p];
                        assert!((found - slope).abs() < 1e-5, "{} 残差 {r} 変数 {p}", kind.name);
                    }
                }
            }
        }
    }

    #[test]
    fn a_dragged_point_follows_the_cursor_as_far_as_it_can() {
        let mut s = System::new();
        let p = params(&mut s, [0.0, 0.0, 5.0, 0.0]);
        add(&mut s, "dist_pp", p.clone(), &[5.0]);
        assert!(s.drag(&BTreeMap::from([(p[2], 8.0), (p[3], 4.0)]), 100).ok);
        assert!((s.x[p[2]] - 8.0).abs() < 0.05 && (s.x[p[3]] - 4.0).abs() < 0.05);
        let length = (s.x[p[2]] - s.x[p[0]]).hypot(s.x[p[3]] - s.x[p[1]]);
        assert!((length - 5.0).abs() < 1e-6);
        // 相手を固定すると届かない → 円の上の近い点で止まる
        s.fixed[p[0]] = true;
        s.fixed[p[1]] = true;
        let (ax, ay) = (s.x[p[0]], s.x[p[1]]);
        s.drag(&BTreeMap::from([(p[2], ax + 30.0), (p[3], ay)]), 100);
        assert!((s.x[p[2]] - ax - 5.0).abs() < 1e-6 && (s.x[p[3]] - ay).abs() < 1e-6);
    }

    #[test]
    fn only_fully_dependent_constraints_are_redundant() {
        let mut s = System::new();
        let p = params(&mut s, [1.0, 2.0, 5.0]);
        add(&mut s, "fix", vec![p[0], p[1]], &[1.0, 2.0]);
        let same = add(&mut s, "param_value", vec![p[0]], &[1.0]);
        add(&mut s, "fix", vec![p[0], p[2]], &[1.0, 5.0]); // 一部だけ従属
        let d = s.diagnose();
        assert_eq!((d.redundant.as_slice(), d.dof), ([same].as_slice(), 0));
    }

    #[test]
    fn separate_groups_are_diagnosed_together() {
        let mut s = System::new();
        let a = params(&mut s, [0.0, 0.0, 3.0, 4.0]);
        let b = params(&mut s, [9.0, 9.0]);
        add(&mut s, "dist_pp", a.clone(), &[5.0]);
        add(&mut s, "fix", b.clone(), &[9.0, 9.0]);
        let lone = s.add_param(1.0, false);
        let d = s.diagnose();
        assert_eq!((d.dof, &d.free_params), (4, &[a.clone(), vec![lone]].concat()));
        assert_eq!([d.dof_of(&a), d.dof_of(&b), d.dof_of(&[lone])], [3, 0, 1]);
    }

    /// 2 本の線に接する円。線の間の角度を一度に大きく狭めても、円は線の間に残って遠ざかる。
    #[test]
    fn a_large_change_stays_on_the_same_branch() {
        let (radius, from) = (9.0, 43f64.to_radians());
        let center = |angle: f64| radius / (angle / 2.0).tan();
        for to in [170.0, 100.0, 20.0, 10.0, 5.0, 2.0].map(f64::to_radians) {
            let mut s = System::new();
            let o = [0.0, 0.0].map(|v| s.add_param(v, true));
            let a = [40.0, 0.0].map(|v| s.add_param(v, true));
            let b = params(&mut s, [40.0 * from.cos(), 40.0 * from.sin()]);
            let c = params(&mut s, [center(from), radius, radius]);
            let (floor, wall) = ([o, a].concat(), [&o[..], &b].concat());
            add(&mut s, "tangent", [&floor[..], &c].concat(), &[1.0]);
            add(&mut s, "tangent", [&wall[..], &c].concat(), &[-1.0]);
            add(&mut s, "length", wall.clone(), &[40.0]);
            add(&mut s, "param_value", vec![c[2]], &[radius]);
            add(&mut s, "angle", [floor, wall].concat(), &[to]);
            assert!(s.follow(80).ok, "{to}");
            assert!((s.x[c[0]] - center(to)).abs() < 1e-5, "{to}: {:?}", s.x);
        }
    }

    /// 解の無い寸法は、これまでどおり解けないと答える。
    #[test]
    fn an_impossible_change_is_reported() {
        let mut s = System::new();
        let o = [0.0, 0.0, 10.0, 0.0].map(|v| s.add_param(v, true));
        let p = params(&mut s, [5.0, 5.0]);
        add(&mut s, "dist_pp", [&o[..2], &p].concat(), &[2.0]);
        add(&mut s, "dist_pp", [&o[2..], &p].concat(), &[3.0]);
        assert!(!s.follow(80).ok);
    }
}
