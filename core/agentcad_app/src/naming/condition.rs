//! 同じ由来の面・エッジを見分ける条件。
//!
//! 書き方は `<由来>{<条件>,…}#<順番>/<個数><軸>`。どちらの部分も、要るときだけ付く。
//! - `{A}` … 面 A に接する（エッジなら、どちらかの端が面 A に接する）
//! - `{=A}` … 面 A に接する。まとまった面のうち、A を作ったフィーチャーの部分にあることを表す
//! - `{!A}` … 面 A に接しない
//! - `{<A}`・`{>A}` … エッジの始まり・終わりが面 A に接する。向きは、名前の小さいほうの面を左に見て進む向き
//! - `#2/3z` … ここまでで見分けられない 3 つを、z の小さい順に並べた 2 つ目。個数が変わったら、合うものは無いとする
//!
//! 条件は「まわりに何があるか」だけで決まる。寸法を変えても、つながり方が同じなら同じものを指す。位置に頼るのは最後だけで、
//! そのときも、どの軸で並べたかと個数を書いておき、当てはまらなくなったら分かるようにする。

use std::collections::BTreeSet;
use std::fmt;

use crate::geom::P3;

/// 面・エッジの、見分けるのに使う特徴。
#[derive(Clone, Debug)]
pub struct Traits<'a> {
    /// 自分を作ったフィーチャー（エッジは両側の面の）。
    pub home: [&'a str; 2],
    /// 接している面の由来。
    pub touches: BTreeSet<&'a str>,
    /// エッジの始まり・終わりで接している面の由来。
    pub ends: Option<[BTreeSet<&'a str>; 2]>,
    /// まとまった面の、名前に残らなかったほうの部分にあるなら、それを作ったフィーチャー。条件に必ず書く。
    pub part_of: BTreeSet<&'a str>,
    /// 位置（重心）。
    pub at: P3,
    /// 位置が同じとみなす距離。
    pub tolerance: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Test {
    PartOf,
    Touches,
    Avoids,
    Starts,
    Ends,
}

const MARKS: [(char, Test); 4] = [
    ('=', Test::PartOf),
    ('!', Test::Avoids),
    ('<', Test::Starts),
    ('>', Test::Ends),
];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Atom {
    test: Test,
    base: String,
}

impl Atom {
    fn parse(text: &str) -> Atom {
        let mark = MARKS
            .iter()
            .find_map(|&(c, test)| Some((test, text.strip_prefix(c)?)));
        let (test, base) = mark.unwrap_or((Test::Touches, text));
        Atom {
            test,
            base: base.into(),
        }
    }

    fn tells_part(&self, of: &Traits) -> bool {
        self.test == Test::PartOf && of.part_of.contains(super::feature_of(&self.base))
    }

    fn holds(&self, of: &Traits) -> bool {
        let base = self.base.as_str();
        let end = |k: usize| of.ends.as_ref().is_some_and(|ends| ends[k].contains(base));
        match self.test {
            Test::Touches | Test::PartOf => of.touches.contains(base),
            Test::Avoids => !of.touches.contains(base),
            Test::Starts => end(0),
            Test::Ends => end(1),
        }
    }
}

/// ほかに違いの無いものの中の順番。
#[derive(Clone, Debug, PartialEq)]
struct Rank {
    /// 0 から
    index: usize,
    count: usize,
    /// 並べる軸（0 = x）。前の軸で同じ位置なら、次の軸で比べる。
    axes: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Condition {
    atoms: Vec<Atom>,
    rank: Option<Rank>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub base: String,
    pub condition: Condition,
}

const AXES: &str = "xyz";

impl Name {
    /// 条件として読めない書き方は、由来の一部とみなす（見つからないので、エラーになる）。
    pub fn parse(text: &str) -> Name {
        let ranked = text
            .rsplit_once('#')
            .and_then(|(rest, rank)| Some((rest, parse_rank(rank)?)));
        let (rest, rank) = ranked.map_or((text, None), |(rest, rank)| (rest, Some(rank)));
        let (base, atoms) = match rest.strip_suffix('}').and_then(|r| r.split_once('{')) {
            Some((base, atoms)) => (base, atoms.split(',').map(Atom::parse).collect()),
            None => (rest, vec![]),
        };
        Name {
            base: base.into(),
            condition: Condition { atoms, rank },
        }
    }
}

fn parse_rank(text: &str) -> Option<Rank> {
    let (index, rest) = text.split_once('/')?;
    let digits = rest.trim_end_matches(|c| AXES.contains(c));
    let axes: Vec<usize> = rest[digits.len()..]
        .chars()
        .filter_map(|c| AXES.find(c))
        .collect();
    let (index, count): (usize, usize) = (index.parse().ok()?, digits.parse().ok()?);
    (1..=count).contains(&index).then_some(Rank {
        index: index - 1,
        count,
        axes,
    })
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.base)?;
        for (i, atom) in self.condition.atoms.iter().enumerate() {
            f.write_str(if i == 0 { "{" } else { "," })?;
            if let Some((mark, _)) = MARKS.iter().find(|(_, test)| *test == atom.test) {
                write!(f, "{mark}")?;
            }
            f.write_str(&atom.base)?;
        }
        if !self.condition.atoms.is_empty() {
            f.write_str("}")?;
        }
        if let Some(rank) = &self.condition.rank {
            write!(f, "#{}/{}", rank.index + 1, rank.count)?;
            for &axis in &rank.axes {
                f.write_str(&AXES[axis..=axis])?;
            }
        }
        Ok(())
    }
}

/// 名前から、条件を全部除いた由来。以前の番号（`#2`。名前の途中にもある）も除く。
pub fn base_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut depth = 0;
    let mut chars = name.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            '#' => {
                let rest = &name[i + 1..];
                let end = rest.find([']', '|', '#', '{', '}']).unwrap_or(rest.len());
                let number = &rest[..end];
                let is_number = !number.is_empty() && number.chars().all(|c| c.is_ascii_digit());
                if is_number || parse_rank(number).is_some() {
                    while chars.next_if(|&(j, _)| j <= i + number.len()).is_some() {}
                } else {
                    out.push(c);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

impl Condition {
    /// まとまった面の、名前に残らなかったほうの部分にあるものを、そうと分かって指しているか。
    pub fn tells_part(&self, of: &Traits) -> bool {
        of.part_of.is_empty() || self.atoms.iter().any(|a| a.tells_part(of))
    }

    pub fn is_ranked(&self) -> bool {
        self.rank.is_some()
    }

    /// エッジの向きを使うか。
    pub fn is_directed(&self) -> bool {
        self.atoms
            .iter()
            .any(|a| matches!(a.test, Test::Starts | Test::Ends))
    }

    /// `all`（同じ由来のもの全部）のうち、合うもの。
    pub fn choose(&self, all: &[(usize, Traits)]) -> Vec<usize> {
        let holds = |t: &Traits| self.atoms.iter().all(|a| a.holds(t));
        let left: Vec<&(usize, Traits)> = all.iter().filter(|(_, t)| holds(t)).collect();
        let Some(rank) = &self.rank else {
            return left.iter().map(|(i, _)| *i).collect();
        };
        let traits: Vec<&Traits> = left.iter().map(|(_, t)| t).collect();
        let order = Some(&traits)
            .filter(|t| t.len() == rank.count)
            .and_then(|t| sorted(t, &rank.axes));
        order.into_iter().map(|order| left[order[rank.index]].0).collect()
    }

    /// `gone` の面についての条件を除いたもの。どの部分のものかと、位置の順番（除く前の個数で決めたもの）は、除くと別のものを
    /// 指しかねないので、そのときは `None`。
    pub fn without(&self, gone: impl Fn(&str) -> bool) -> Option<Condition> {
        let (gone, atoms): (Vec<_>, Vec<_>) = self.atoms.iter().cloned().partition(|a| gone(&a.base));
        let fixed = self.rank.is_some() || gone.iter().any(|a| a.test == Test::PartOf);
        (!fixed && !gone.is_empty()).then_some(Condition { atoms, rank: None })
    }
}

/// `axes` の順に比べて並べた番号。同じ位置のものがあれば `None`。
fn sorted(all: &[&Traits], axes: &[usize]) -> Option<Vec<usize>> {
    // 軸ごとに、離れたところで区切った段の番号にする（わずかな傾きで、比べる順が変わらないように）
    let mut keys = vec![Vec::with_capacity(axes.len()); all.len()];
    for &axis in axes {
        let mut order: Vec<usize> = (0..all.len()).collect();
        order.sort_by(|&a, &b| all[a].at[axis].total_cmp(&all[b].at[axis]));
        let mut step = 0;
        for (k, &i) in order.iter().enumerate() {
            if k > 0 && all[i].at[axis] - all[order[k - 1]].at[axis] > all[i].tolerance {
                step += 1;
            }
            keys[i].push(step);
        }
    }
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by(|&a, &b| keys[a].cmp(&keys[b]));
    order
        .windows(2)
        .all(|w| keys[w[0]] != keys[w[1]])
        .then_some(order)
}

/// 並べる軸: 広がりの大きい軸から、見分けられるまで。
fn axes_for(all: &[&Traits]) -> Vec<usize> {
    let spread = |axis: usize| {
        let values = all.iter().map(|t| t.at[axis]);
        values.clone().fold(f64::MIN, f64::max) - values.fold(f64::MAX, f64::min)
    };
    let mut axes = vec![0, 1, 2];
    axes.sort_by(|&a, &b| spread(b).total_cmp(&spread(a)));
    let enough = (1..=3).find(|&n| sorted(all, &axes[..n]).is_some());
    axes.truncate(enough.unwrap_or(3));
    axes
}

/// `all[own]` を、ほかの全部から見分ける名前。
///
/// 使う条件は、確かなものから順に足していく: 自分を作ったフィーチャーの面に接する → ほかのフィーチャーの面（切り込みの壁など）に
/// 接する → 接しない → エッジの向き → 位置の順番。元からある隣は、あとから切り込みが増えても変わらない。
pub fn distinguish(base: &str, all: &[Traits], own: usize) -> Name {
    let me = &all[own];
    let at_home = |b: &&&str| me.home.contains(&super::feature_of(b));
    let atom = |test: Test, base: &str| Atom {
        test,
        base: base.into(),
    };
    let elsewhere: BTreeSet<&str> = all.iter().flat_map(|t| &t.touches).copied().collect();
    let ends = |k: usize, test: Test| {
        let faces = me.ends.iter().flat_map(move |ends| &ends[k]);
        faces.map(move |b| atom(test, b))
    };
    let tiers: [Vec<Atom>; 4] = [
        me.touches
            .iter()
            .filter(at_home)
            .map(|b| atom(Test::Touches, b))
            .collect(),
        me.touches
            .iter()
            .filter(|b| !at_home(b))
            .map(|b| atom(Test::Touches, b))
            .collect(),
        elsewhere
            .difference(&me.touches)
            .map(|b| atom(Test::Avoids, b))
            .collect(),
        ends(0, Test::Starts).chain(ends(1, Test::Ends)).collect(),
    ];
    let others = || (0..all.len()).filter(|&i| i != own);
    let mut pool: Vec<Atom> = Vec::new();
    for tier in tiers {
        pool.extend(tier);
        if others().all(|i| pool.iter().any(|a| !a.holds(&all[i]))) {
            break;
        }
    }
    // 自分がどの部分のものかは、いつも書く
    let mut atoms: Vec<Atom> = Vec::new();
    let part = me.touches.iter().map(|b| atom(Test::PartOf, b));
    atoms.extend(part.filter(|a| a.tells_part(me)).take(1));
    // 集めた条件のうち、残りをいちばん多く除けるものから選ぶ（同じなら、確かなほう）
    let mut left: Vec<usize> = others()
        .filter(|&i| atoms.iter().all(|a| a.holds(&all[i])))
        .collect();
    loop {
        let excluded = |a: &Atom| left.iter().filter(|&&i| !a.holds(&all[i])).count();
        let mut best: Option<(usize, &Atom)> = None;
        for a in &pool {
            let n = excluded(a);
            if n > best.map_or(0, |(most, _)| most) {
                best = Some((n, a));
            }
        }
        let Some((_, a)) = best else { break };
        let a = a.clone();
        left.retain(|&i| a.holds(&all[i]));
        atoms.push(a);
    }
    atoms.sort();
    left.push(own);
    left.sort_unstable();
    let rank = (left.len() > 1).then(|| {
        let same: Vec<&Traits> = left.iter().map(|&i| &all[i]).collect();
        let axes = axes_for(&same);
        let place = left.iter().position(|&i| i == own).unwrap_or_default();
        let order = sorted(&same, &axes);
        let index = order.and_then(|order| order.iter().position(|&k| k == place));
        Rank {
            index: index.unwrap_or(place),
            count: left.len(),
            axes,
        }
    });
    Name {
        base: base.into(),
        condition: Condition { atoms, rank },
    }
}
