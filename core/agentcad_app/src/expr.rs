//! 式（グローバル変数と寸法の連動）。
//!
//! 使えるもの: 数値、+ - * / ** %、括弧、変数名、`フィーチャーID.パラメータ`（スケッチの寸法は `Sketch1.K5`）、
//! 関数 sin cos tan asin acos atan atan2 sqrt abs min max floor ceil round、定数 pi、rad()（度 → ラジアン）、deg()。
//! 三角関数はラジアン。優先順位は Python と同じ（`-2 ** 2` は -4、`2 ** 3 ** 2` は 2 ** 9）。

use std::collections::{BTreeSet, HashMap};
use std::f64::consts::PI;

use indexmap::IndexMap;

use crate::error::{fail, Error, Result};

const FUNCTIONS: [&str; 16] = [
    "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "sqrt", "abs", "min", "max", "floor", "ceil",
    "round", "rad", "deg",
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
}

#[derive(Debug)]
enum Node {
    Number(f64),
    Name(String),
    Negative(Box<Node>),
    Binary(Op, Box<Node>, Box<Node>),
    Call(String, Vec<Node>),
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Op(Op),
    Open,
    Close,
    Comma,
}

struct Parser<'a> {
    text: &'a str,
    tokens: Vec<Token>,
    at: usize,
}

fn starts_name(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

fn continues_name(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

pub fn is_identifier(name: &str) -> bool {
    name.starts_with(starts_name) && name.chars().all(continues_name)
}

fn unreadable(text: &str) -> Error {
    Error(format!("式が読めません: {text}"))
}

fn tokens(text: &str) -> Result<Vec<Token>> {
    let mut found = Vec::new();
    let mut rest = text.trim();
    while let Some(c) = rest.chars().next() {
        let (token, length) = if c.is_whitespace() {
            rest = &rest[c.len_utf8()..];
            continue;
        } else if c.is_ascii_digit() || (c == '.' && rest[1..].starts_with(|d: char| d.is_ascii_digit())) {
            let length = number_length(rest);
            let value = rest[..length].replace('_', "").parse();
            (Token::Number(value.map_err(|_| unreadable(text))?), length)
        } else if starts_name(c) {
            let word = |s: &str| s.find(|c| !continues_name(c)).unwrap_or(s.len());
            let mut length = word(rest);
            if let Some(after) = rest[length..].strip_prefix('.') {
                if !after.starts_with(starts_name) {
                    return Err(unreadable(text));
                }
                length += 1 + word(after);
            }
            (Token::Name(rest[..length].into()), length)
        } else if rest.starts_with("**") {
            (Token::Op(Op::Pow), 2)
        } else if rest.starts_with("//") {
            fail!("使えない書き方です: //");
        } else {
            let token = match c {
                '+' => Token::Op(Op::Add),
                '-' => Token::Op(Op::Sub),
                '*' => Token::Op(Op::Mul),
                '/' => Token::Op(Op::Div),
                '%' => Token::Op(Op::Mod),
                '(' => Token::Open,
                ')' => Token::Close,
                ',' => Token::Comma,
                _ => return Err(unreadable(text)),
            };
            (token, 1)
        };
        found.push(token);
        rest = &rest[length..];
    }
    Ok(found)
}

/// 数値（`12`・`1.5`・`.5`・`1e-3`）の長さ。
fn number_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    let digits = |mut i: usize| {
        while bytes.get(i).is_some_and(|b| b.is_ascii_digit() || *b == b'_') {
            i += 1;
        }
        i
    };
    let mut end = digits(0);
    if bytes.get(end) == Some(&b'.') {
        end = digits(end + 1);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits(end + 1 + sign);
        if exponent > end + 1 + sign {
            end = exponent;
        }
    }
    end
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn next_if(&mut self, wanted: &Token) -> bool {
        let found = self.peek() == Some(wanted);
        self.at += usize::from(found);
        found
    }

    fn operator(&mut self, among: &[Op]) -> Option<Op> {
        let Some(&Token::Op(op)) = self.peek() else {
            return None;
        };
        among.contains(&op).then(|| {
            self.at += 1;
            op
        })
    }

    fn left_to_right(&mut self, among: &[Op], part: fn(&mut Self) -> Result<Node>) -> Result<Node> {
        let mut left = part(self)?;
        while let Some(op) = self.operator(among) {
            left = Node::Binary(op, left.into(), part(self)?.into());
        }
        Ok(left)
    }

    fn sum(&mut self) -> Result<Node> {
        self.left_to_right(&[Op::Add, Op::Sub], Self::product)
    }

    fn product(&mut self) -> Result<Node> {
        self.left_to_right(&[Op::Mul, Op::Div, Op::Mod], Self::signed)
    }

    fn signed(&mut self) -> Result<Node> {
        match self.operator(&[Op::Add, Op::Sub]) {
            Some(Op::Sub) => Ok(Node::Negative(self.signed()?.into())),
            Some(_) => self.signed(),
            None => self.power(),
        }
    }

    fn power(&mut self) -> Result<Node> {
        let base = self.atom()?;
        Ok(match self.operator(&[Op::Pow]) {
            Some(op) => Node::Binary(op, base.into(), self.signed()?.into()),
            None => base,
        })
    }

    fn atom(&mut self) -> Result<Node> {
        let token = self.peek().cloned();
        self.at += 1;
        match token {
            Some(Token::Number(v)) => Ok(Node::Number(v)),
            Some(Token::Name(name)) if self.next_if(&Token::Open) => {
                let mut arguments = Vec::new();
                while !self.next_if(&Token::Close) {
                    arguments.push(self.sum()?);
                    if !self.next_if(&Token::Comma) && self.peek() != Some(&Token::Close) {
                        return Err(unreadable(self.text));
                    }
                }
                Ok(Node::Call(name, arguments))
            }
            Some(Token::Name(name)) => Ok(Node::Name(name)),
            Some(Token::Open) => {
                let inside = self.sum()?;
                match self.next_if(&Token::Close) {
                    true => Ok(inside),
                    false => Err(unreadable(self.text)),
                }
            }
            _ => Err(unreadable(self.text)),
        }
    }
}

fn parse(text: &str) -> Result<Node> {
    /// 括弧・符号・べき乗の重なりの上限（これより深い式は、読む途中でスタックがあふれるおそれがある）
    const MAX_TOKENS: usize = 2000;
    let tokens = tokens(text)?;
    if tokens.len() > MAX_TOKENS {
        fail!("式が長すぎます");
    }
    let mut parser = Parser { text, tokens, at: 0 };
    let node = parser.sum()?;
    match parser.at == parser.tokens.len() {
        true => Ok(node),
        false => Err(unreadable(text)),
    }
}

/// 式が参照している名前（変数名、`Feature.param`）。
pub fn references(text: &str) -> Result<BTreeSet<String>> {
    fn walk(node: &Node, out: &mut BTreeSet<String>) {
        match node {
            Node::Number(_) => {}
            Node::Name(name) => {
                if name != "pi" {
                    out.insert(name.clone());
                }
            }
            Node::Negative(a) => walk(a, out),
            Node::Binary(_, a, b) => {
                walk(a, out);
                walk(b, out);
            }
            Node::Call(_, arguments) => arguments.iter().for_each(|a| walk(a, out)),
        }
    }
    let mut out = BTreeSet::new();
    walk(&parse(text)?, &mut out);
    Ok(out)
}

/// 式の値。`lookup` は名前の値を返す。
pub fn evaluate(text: &str, lookup: &mut dyn FnMut(&str) -> Result<f64>) -> Result<f64> {
    let value = value_of(&parse(text)?, text, lookup)?;
    match value.is_finite() {
        true => Ok(value),
        false => Err(Error(format!("計算できません: {text}"))),
    }
}

fn value_of(node: &Node, text: &str, lookup: &mut dyn FnMut(&str) -> Result<f64>) -> Result<f64> {
    let refuse = |why: &str| Err(Error(format!("計算できません: {text}（{why}）")));
    Ok(match node {
        Node::Number(v) => *v,
        Node::Name(name) if name == "pi" => PI,
        Node::Name(name) => lookup(name)?,
        Node::Negative(a) => -value_of(a, text, lookup)?,
        Node::Binary(op, a, b) => {
            let (a, b) = (value_of(a, text, lookup)?, value_of(b, text, lookup)?);
            match op {
                Op::Add => a + b,
                Op::Sub => a - b,
                Op::Mul => a * b,
                Op::Div | Op::Mod if b == 0.0 => return refuse("0 では割れません"),
                Op::Div => a / b,
                Op::Mod => modulo(a, b),
                Op::Pow => {
                    let v = a.powf(b);
                    if !v.is_finite() {
                        return refuse("べき乗の値が決まりません");
                    }
                    v
                }
            }
        }
        Node::Call(name, arguments) => {
            if !FUNCTIONS.contains(&name.as_str()) {
                fail!("使えない関数です: {name}");
            }
            let mut v = Vec::with_capacity(arguments.len());
            for a in arguments {
                v.push(value_of(a, text, lookup)?);
            }
            match (name.as_str(), v.as_slice()) {
                ("sin", &[x]) => x.sin(),
                ("cos", &[x]) => x.cos(),
                ("tan", &[x]) => x.tan(),
                ("asin" | "acos", &[x]) if x.abs() > 1.0 => return refuse("範囲は -1〜1 です"),
                ("asin", &[x]) => x.asin(),
                ("acos", &[x]) => x.acos(),
                ("atan", &[x]) => x.atan(),
                ("atan2", &[y, x]) => y.atan2(x),
                ("sqrt", &[x]) if x < 0.0 => return refuse("負の数の平方根です"),
                ("sqrt", &[x]) => x.sqrt(),
                ("abs", &[x]) => x.abs(),
                ("floor", &[x]) => x.floor(),
                ("ceil", &[x]) => x.ceil(),
                ("round", &[x]) => x.round_ties_even(),
                ("rad", &[x]) => x.to_radians(),
                ("deg", &[x]) => x.to_degrees(),
                ("min", &[_, _, ..]) => v.iter().copied().fold(f64::INFINITY, f64::min),
                ("max", &[_, _, ..]) => v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                _ => return refuse(&format!("{name} の引数の数が違います")),
            }
        }
    })
}

/// 割る数と同じ符号の余り。
fn modulo(a: f64, b: f64) -> f64 {
    let r = a % b;
    if r != 0.0 && (r < 0.0) != (b < 0.0) {
        r + b
    } else {
        r
    }
}

/// グローバル変数（名前 → 式）。変数どうしは参照でき、循環はエラーにする。
pub type Variables = IndexMap<String, String>;

/// 変数の値と、値の決まらない変数のエラー。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values {
    pub values: IndexMap<String, f64>,
    pub errors: IndexMap<String, String>,
}

pub fn evaluate_all(variables: &Variables) -> Values {
    struct Work<'a> {
        variables: &'a Variables,
        values: HashMap<&'a str, f64>,
        errors: IndexMap<String, String>,
        stack: Vec<&'a str>,
    }

    impl<'a> Work<'a> {
        fn get(&mut self, name: &str) -> Result<f64> {
            if let Some(&value) = self.values.get(name) {
                return Ok(value);
            }
            if let Some(error) = self.errors.get(name) {
                fail!("{name} がエラーです（{error}）");
            }
            let Some((name, text)) = self.variables.get_key_value(name) else {
                fail!("{name} は未定義です");
            };
            if let Some(i) = self.stack.iter().position(|s| s == name) {
                let around: Vec<&str> = self.stack[i..].iter().copied().chain([name.as_str()]).collect();
                fail!("循環参照: {}", around.join(" → "));
            }
            if !is_identifier(name) || FUNCTIONS.contains(&name.as_str()) || name == "pi" {
                fail!("変数名に使えません: {name}");
            }
            self.stack.push(name);
            let value = evaluate(text, &mut |n| self.get(n));
            self.stack.pop();
            self.values.insert(name, value.clone()?);
            value
        }
    }

    let mut work = Work {
        variables,
        values: HashMap::new(),
        errors: IndexMap::new(),
        stack: Vec::new(),
    };
    let mut values = IndexMap::new();
    for name in variables.keys() {
        match work.get(name) {
            Ok(value) => {
                values.insert(name.clone(), value);
            }
            Err(e) => {
                work.errors.insert(name.clone(), e.0);
            }
        }
    }
    Values {
        values,
        errors: work.errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calc(text: &str) -> Result<f64> {
        evaluate(text, &mut |name| match name {
            "width" => Ok(100.0),
            "Extrude1.distance" => Ok(10.0),
            _ => Err(Error(format!("{name} は未定義です"))),
        })
    }

    #[test]
    fn precedence_is_the_same_as_python() {
        for (text, value) in [
            ("1 + 2 * 3", 7.0),
            ("(1 + 2) * 3", 9.0),
            ("-2 ** 2", -4.0),
            ("2 ** -1", 0.5),
            ("2 ** 3 ** 2", 512.0),
            ("10 - 4 - 3", 3.0),
            ("-7 % 3", 2.0),
            ("7 % -3", -2.0),
            ("1e3 + .5 + 1_000", 2000.5),
            ("--3", 3.0),
            ("width - 2 * Extrude1.distance", 80.0),
            ("max(1, width, 3) + min(4, 5,)", 104.0),
            ("round(2.5) + round(3.5)", 6.0),
        ] {
            assert_eq!(calc(text), Ok(value), "{text}");
        }
        assert!((calc("sin(rad(30)) + deg(pi) / 180").unwrap() - 1.5).abs() < 1e-12);
    }

    #[test]
    fn broken_or_impossible_expressions_are_refused() {
        for text in [
            "",
            "1 +",
            "(1",
            "1)",
            "1 2",
            "2x",
            "a.",
            "1 < 2",
            "[1]",
            "min(1 2)",
            "f(,)",
            "1 // 2",
            "open(1)",
            "1 / 0",
            "5 % 0",
            "sqrt(-1)",
            "(-8) ** 0.5",
            "10 ** 999",
            "sin()",
            "min(1)",
            "missing",
            "width.x",
        ] {
            assert!(calc(text).is_err(), "{text}");
        }
        assert!(calc(&"(".repeat(100_000)).is_err());
    }

    #[test]
    fn references_are_names_but_not_functions() {
        let found = references("sin(角度) + width / 2 - Sketch1.K5 * pi").unwrap();
        assert_eq!(Vec::from_iter(found), ["Sketch1.K5", "width", "角度"]);
    }

    fn variables(list: &[(&str, &str)]) -> Values {
        evaluate_all(&list.iter().map(|&(n, e)| (n.into(), e.into())).collect())
    }

    #[test]
    fn variables_refer_to_each_other_in_any_order() {
        let found = variables(&[("height", "width / 2"), ("width", "100")]);
        assert_eq!(found.values["height"], 50.0);
        assert!(found.errors.is_empty());
    }

    #[test]
    fn errors_stay_with_their_variable() {
        let found = variables(&[
            ("a", "b"),
            ("b", "a"),
            ("c", "a + 1"),
            ("sin", "1"),
            ("ok", "2"),
            ("bad name", "1"),
        ]);
        assert_eq!(found.errors["a"], "循環参照: a → b → a");
        assert_eq!(found.errors["b"], "a がエラーです（循環参照: a → b → a）");
        assert!(found.errors["c"].starts_with("a がエラーです"));
        assert_eq!(found.errors["sin"], "変数名に使えません: sin");
        assert!(found.errors.contains_key("bad name"));
        assert_eq!(Vec::from_iter(found.values.keys()), ["ok"]);
    }
}
