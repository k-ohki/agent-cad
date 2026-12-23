//! USD のテキスト形式。

/// 文字列リテラル（' " ''' """）から始まる text の、(値, リテラルの後の残り)。
pub fn read(text: &str) -> Result<(String, &str), &'static str> {
    const OPEN: &str = "文字列が閉じていません";
    let quote = text
        .chars()
        .next()
        .filter(|c| "\"'".contains(*c))
        .ok_or("文字列がありません")?;
    let triple: String = [quote; 3].iter().collect();
    let close = if text.starts_with(&triple) {
        triple
    } else {
        quote.to_string()
    };
    let mut rest = &text[close.len()..];
    let mut out = String::new();
    loop {
        // 特別な文字までは、まとめて写す
        let i = rest.find(['\\', quote]).ok_or(OPEN)?;
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some(escaped) = rest.strip_prefix('\\') {
            let c = escaped.chars().next().ok_or(OPEN)?;
            rest = &escaped[c.len_utf8()..];
            out.push(match c {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                '0' => '\0',
                'x' => {
                    let code = rest.get(..2).and_then(|h| u8::from_str_radix(h, 16).ok());
                    rest = rest.get(2..).ok_or(OPEN)?;
                    code.ok_or("\\x の後が 16 進数ではありません")?.into()
                }
                other => other,
            });
        } else if rest.starts_with(&close) {
            return Ok((out, &rest[close.len()..]));
        } else {
            out.push(quote);
            rest = &rest[1..];
        }
    }
}
