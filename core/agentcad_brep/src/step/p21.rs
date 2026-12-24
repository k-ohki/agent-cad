//! STEP の本文（ISO 10303-21）。形のことは何も知らず、文字と「番号つきの記録」の間だけを行き来する。
//!
//! ```text
//! #12=CARTESIAN_POINT('',(0.,0.,5.));          1 つの記録
//! #15=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));   いくつもの記録が 1 つの番号を分け合う
//! ```

use std::collections::HashMap;
use std::fmt::{Display, Write};

use crate::error::{Error, Result};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Id(u64),
    Number(f64),
    Text(String),
    /// `.T.` のような、決まった語
    Word(String),
    List(Vec<Value>),
    /// `LENGTH_MEASURE(25.4)` のような、種類の付いた値
    Typed(Record),
    /// `$`（値が無い）と `*`（ほかから決まる）
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub kind: String,
    pub args: Vec<Value>,
}

/// 読んだファイル。番号 → 記録。
#[derive(Debug, Default)]
pub struct File {
    entities: HashMap<u64, Vec<Record>>,
}

fn damaged(what: impl Display) -> Error {
    Error::File(format!("STEP: {what}"))
}

impl Record {
    pub fn arg(&self, i: usize) -> Result<&Value> {
        let missing = || damaged(format!("{} の {} 番目の値がありません", self.kind, i + 1));
        self.args.get(i).ok_or_else(missing)
    }

    fn wrong<T>(&self, i: usize, what: &str) -> Result<T> {
        Err(damaged(format!(
            "{} の {} 番目の値が{what}ではありません",
            self.kind,
            i + 1
        )))
    }

    pub fn id(&self, i: usize) -> Result<u64> {
        match self.arg(i)? {
            Value::Id(id) => Ok(*id),
            _ => self.wrong(i, "番号"),
        }
    }

    pub fn number(&self, i: usize) -> Result<f64> {
        match self.arg(i)?.number() {
            Some(v) => Ok(v),
            None => self.wrong(i, "数"),
        }
    }

    /// 名前など。書いていなければ空。
    pub fn text(&self, i: usize) -> &str {
        match self.args.get(i) {
            Some(Value::Text(text)) => text,
            _ => "",
        }
    }

    pub fn word(&self, i: usize) -> &str {
        match self.args.get(i) {
            Some(Value::Word(word)) => word,
            _ => "",
        }
    }

    /// `.T.` か。
    pub fn flag(&self, i: usize) -> bool {
        self.word(i) == "T"
    }

    pub fn list(&self, i: usize) -> Result<&[Value]> {
        match self.arg(i)? {
            Value::List(list) => Ok(list),
            _ => self.wrong(i, "並び"),
        }
    }

    pub fn ids(&self, i: usize) -> Result<Vec<u64>> {
        self.list(i)?
            .iter()
            .map(|v| v.id().ok_or(()))
            .collect::<std::result::Result<_, _>>()
            .or_else(|()| self.wrong(i, "番号の並び"))
    }

    pub fn numbers(&self, i: usize) -> Result<Vec<f64>> {
        self.list(i)?
            .iter()
            .map(|v| v.number().ok_or(()))
            .collect::<std::result::Result<_, _>>()
            .or_else(|()| self.wrong(i, "数の並び"))
    }
}

impl Value {
    pub fn id(&self) -> Option<u64> {
        match self {
            Value::Id(id) => Some(*id),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Value::Number(v) => Some(*v),
            Value::Typed(r) => r.args.first()?.number(),
            _ => None,
        }
    }
}

impl File {
    pub fn parse(text: &str) -> Result<File> {
        if !text.trim_start().starts_with("ISO-10303-21") {
            return Err(damaged("STEP のファイルではありません"));
        }
        let mut at = Cursor {
            text: text.as_bytes(),
            at: 0,
        };
        let mut out = File::default();
        let mut in_data = false;
        while let Some(c) = at.peek() {
            if c == b'#' && in_data {
                let (id, records) = at.entity()?;
                out.entities.insert(id, records);
                continue;
            }
            match at.word().as_str() {
                "DATA" => in_data = true,
                "ENDSEC" => in_data = false,
                "END-ISO-10303-21" => break,
                _ => {}
            }
            at.skip_statement();
        }
        if out.entities.is_empty() {
            return Err(damaged("中身がありません"));
        }
        Ok(out)
    }

    /// 番号の指す記録（いくつも分け合っていれば、全部）。
    pub fn records(&self, id: u64) -> Result<&[Record]> {
        let missing = || damaged(format!("#{id} がありません"));
        self.entities.get(&id).map(Vec::as_slice).ok_or_else(missing)
    }

    /// 番号の指す記録のうち、`kind` のもの。
    pub fn part(&self, id: u64, kind: &str) -> Option<&Record> {
        self.entities.get(&id)?.iter().find(|r| r.kind == kind)
    }

    /// 記録が 1 つだけの番号の、その記録。いくつもあれば先頭。
    pub fn record(&self, id: u64) -> Result<&Record> {
        self.records(id)?
            .first()
            .ok_or_else(|| damaged(format!("#{id} が空です")))
    }

    /// `kind` の記録を持つ番号と、その記録（番号の順）。
    pub fn all<'a>(&'a self, kind: &'a str) -> Vec<(u64, &'a Record)> {
        let found = self.entities.iter();
        let mut out: Vec<_> = found
            .flat_map(|(&id, all)| all.iter().filter(|r| r.kind == kind).map(move |r| (id, r)))
            .collect();
        out.sort_by_key(|r| r.0);
        out
    }
}

/// 読んでいる所。
struct Cursor<'a> {
    text: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    /// 空白と注釈を飛ばした、次の文字。
    fn peek(&mut self) -> Option<u8> {
        loop {
            let c = *self.text.get(self.at)?;
            if c.is_ascii_whitespace() {
                self.at += 1;
            } else if self.text[self.at..].starts_with(b"/*") {
                let rest = &self.text[self.at + 2..];
                let end = rest.windows(2).position(|w| w == b"*/");
                self.at = end.map_or(self.text.len(), |e| self.at + e + 4);
            } else {
                return Some(c);
            }
        }
    }

    fn expect(&mut self, c: u8) -> Result<()> {
        if self.peek() == Some(c) {
            self.at += 1;
            return Ok(());
        }
        let line = 1 + self.text[..self.at].iter().filter(|&&c| c == b'\n').count();
        Err(damaged(format!("{line} 行目に「{}」がありません", char::from(c))))
    }

    fn eat(&mut self, c: u8) -> bool {
        let found = self.peek() == Some(c);
        self.at += usize::from(found);
        found
    }

    fn take(&mut self, is_part: impl Fn(u8) -> bool) -> String {
        self.peek();
        let rest = &self.text[self.at..];
        let n = rest.iter().position(|&c| !is_part(c)).unwrap_or(rest.len());
        self.at += n;
        String::from_utf8_lossy(&rest[..n]).into_owned()
    }

    fn word(&mut self) -> String {
        self.take(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
            .to_ascii_uppercase()
    }

    /// 次の `;` の先へ。
    fn skip_statement(&mut self) {
        while let Some(c) = self.peek() {
            if c == b'\'' {
                self.string();
                continue;
            }
            self.at += 1;
            if c == b';' {
                return;
            }
        }
    }

    fn number_after_hash(&mut self) -> Result<u64> {
        self.expect(b'#')?;
        let digits = self.take(|c| c.is_ascii_digit());
        digits.parse().map_err(|_| damaged("番号を読めません"))
    }

    fn entity(&mut self) -> Result<(u64, Vec<Record>)> {
        let id = self.number_after_hash()?;
        self.expect(b'=')?;
        let mut records = Vec::new();
        if self.eat(b'(') {
            while !self.eat(b')') {
                records.push(self.record()?);
            }
        } else {
            records.push(self.record()?);
        }
        self.expect(b';')?;
        Ok((id, records))
    }

    fn record(&mut self) -> Result<Record> {
        self.eat(b'!'); // 使う側で足した種類の印
        let kind = self.word();
        Ok(Record {
            kind,
            args: self.list()?,
        })
    }

    fn list(&mut self) -> Result<Vec<Value>> {
        self.expect(b'(')?;
        let mut out = Vec::new();
        if self.eat(b')') {
            return Ok(out);
        }
        loop {
            out.push(self.value()?);
            if !self.eat(b',') {
                self.expect(b')')?;
                return Ok(out);
            }
        }
    }

    fn value(&mut self) -> Result<Value> {
        let c = self.peek().ok_or_else(|| damaged("途中で終わっています"))?;
        Ok(match c {
            b'#' => Value::Id(self.number_after_hash()?),
            b'\'' => Value::Text(self.string()),
            b'(' => Value::List(self.list()?),
            b'$' | b'*' => {
                self.at += 1;
                Value::Nothing
            }
            b'"' => {
                self.at += 1;
                self.take(|c| c != b'"');
                self.expect(b'"')?;
                Value::Nothing // ビットの列は使わない
            }
            b'.' if self.text.get(self.at + 1).is_some_and(u8::is_ascii_alphabetic) => {
                self.at += 1;
                let word = self.word();
                self.expect(b'.')?;
                Value::Word(word)
            }
            b'+' | b'-' | b'.' | b'0'..=b'9' => {
                let digits = self.take(|c| c.is_ascii_digit() || b"+-.eE".contains(&c));
                let number = digits
                    .parse()
                    .map_err(|_| damaged(format!("数を読めません: {digits}")))?;
                Value::Number(number)
            }
            _ => Value::Typed(self.record()?),
        })
    }

    fn string(&mut self) -> String {
        self.at += 1;
        let mut raw = Vec::new();
        while let Some(&c) = self.text.get(self.at) {
            self.at += 1;
            if c == b'\'' {
                if self.text.get(self.at) != Some(&b'\'') {
                    break;
                }
                self.at += 1; // '' は ' 1 つ
            }
            if c != b'\n' && c != b'\r' {
                raw.push(c);
            }
        }
        decoded(&String::from_utf8_lossy(&raw))
    }
}

/// `\X2\7BB1\X0\` のように書いた、英数字でない文字を戻す。
fn decoded(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let wide = [("\\X2\\", 4), ("\\X4\\", 8)]
            .into_iter()
            .find(|(mark, _)| rest.starts_with(mark));
        if let Some((mark, digits)) = wide {
            let body = &rest[mark.len()..];
            let end = body.find("\\X0\\").unwrap_or(body.len());
            let codes: Vec<u32> = body.as_bytes()[..end]
                .chunks(digits)
                .filter_map(|c| u32::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
                .collect();
            if digits == 4 {
                let units: Vec<u16> = codes.iter().map(|&c| c as u16).collect();
                out.push_str(&String::from_utf16_lossy(&units));
            } else {
                out.extend(codes.into_iter().filter_map(char::from_u32));
            }
            rest = body.get(end + 4..).unwrap_or("");
        } else if let Some(code) = rest.strip_prefix("\\X\\").and_then(|r| r.get(..2)) {
            out.extend(u8::from_str_radix(code, 16).ok().map(char::from));
            rest = &rest[5..];
        } else if let Some(c) = rest.strip_prefix("\\S\\").and_then(|r| r.chars().next()) {
            out.extend(char::from_u32(u32::from(c) + 128));
            rest = &rest[3 + c.len_utf8()..];
        } else {
            // 2 つ続きは \ 1 つ
            out.push('\\');
            rest = rest.strip_prefix("\\\\").unwrap_or(&rest[1..]);
        }
    }
    out.push_str(rest);
    out
}

/// 書いた記録の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Id(u64);

impl Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// 書いている本文。
#[derive(Default)]
pub struct Sheet {
    body: String,
    last: u64,
}

impl Sheet {
    /// 記録を 1 つ足す。
    pub fn add(&mut self, record: impl Display) -> Id {
        self.last += 1;
        // 文字列への書き足しは失敗しない
        let _ = writeln!(self.body, "#{}={record};", self.last);
        Id(self.last)
    }

    /// 頭書きを付けて、ファイルの中身にする。
    pub fn finish(self, name: &str, schema: &str) -> String {
        let name = text(name);
        format!(
            "ISO-10303-21;\nHEADER;\n\
             FILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME({name},'',(''),(''),'AgentCAD','AgentCAD','');\n\
             FILE_SCHEMA(('{schema}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
            self.body
        )
    }
}

/// 数。小数点が必ず要る。
pub fn real(v: f64) -> String {
    let plain = format!("{:?}", if v == 0.0 { 0.0 } else { v });
    match plain.split_once('e') {
        Some((digits, power)) if digits.contains('.') => format!("{digits}E{power}"),
        Some((digits, power)) => format!("{digits}.E{power}"),
        None => plain,
    }
}

/// 文字列。英数字でない文字は符号で書く。
pub fn text(raw: &str) -> String {
    let mut out = String::from("'");
    let mut wide = false;
    for c in raw.chars() {
        let is_plain = (' '..='~').contains(&c);
        if is_plain == wide {
            out.push_str(if wide { "\\X0\\" } else { "\\X2\\" });
            wide = !wide;
        }
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            _ if is_plain => out.push(c),
            _ => c.encode_utf16(&mut [0; 2]).iter().for_each(|unit| {
                let _ = write!(out, "{unit:04X}");
            }),
        }
    }
    out.push_str(if wide { "\\X0\\'" } else { "'" });
    out
}

pub fn list<T: Display>(items: impl IntoIterator<Item = T>) -> String {
    let items: Vec<String> = items.into_iter().map(|i| i.to_string()).collect();
    format!("({})", items.join(","))
}

pub fn flag(yes: bool) -> &'static str {
    if yes {
        ".T."
    } else {
        ".F."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_back() {
        let mut sheet = Sheet::default();
        let names = ["plain", "it's", "箱<1>", "a\\b", "𠮷野"];
        for name in names {
            sheet.add(format!(
                "THING({},{},$,{})",
                text(name),
                real(-1.5e-9),
                flag(true)
            ));
        }
        let file = File::parse(&sheet.finish("箱", "AP242")).unwrap();
        for (i, name) in names.iter().enumerate() {
            let r = file.record(i as u64 + 1).unwrap();
            assert_eq!(
                (r.text(0), r.number(1).unwrap(), r.flag(3)),
                (*name, -1.5e-9, true)
            );
            assert_eq!(r.args[2], Value::Nothing);
        }
        for v in [0.0, -0.0, 1.0, 1e-7, 123456789.125, 1e300, 0.1 + 0.2] {
            assert!(real(v).contains('.'));
            assert_eq!(real(v).parse::<f64>().unwrap(), v);
        }
    }

    #[test]
    fn comments_shared_numbers_and_typed_values() {
        let text = "ISO-10303-21;HEADER;FILE_NAME('a;b');ENDSEC;\nDATA;/* ; */\n\
                    #1=(A() B(*,.X.));#2=C((#1,\n2.),LENGTH_MEASURE(25.4),'\\X\\E9');\nENDSEC;";
        let file = File::parse(text).unwrap();
        assert_eq!(file.part(1, "B").unwrap().word(1), "X");
        let c = file.record(2).unwrap();
        assert_eq!((c.number(1).unwrap(), c.text(2)), (25.4, "é"));
        assert_eq!(c.list(0).unwrap().len(), 2);
        for bad in [
            "hello",
            "ISO-10303-21;DATA;ENDSEC;",
            "ISO-10303-21;DATA;#1=A(1;ENDSEC;",
        ] {
            assert!(matches!(File::parse(bad), Err(Error::File(_))), "{bad}");
        }
    }
}
