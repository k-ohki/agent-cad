//! カーネルのエラー。「まだできない」と「入力がおかしい」と「カーネルの間違い」を混ぜない。

#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// 正しい入力だが、まだ作れない。呼ぶ側は別のカーネルに回してよい。
    Unsupported(&'static str),
    /// 入力が形にならない（閉じていない輪郭など）。どのカーネルでも作れない。
    Invalid(&'static str),
    /// できた形が検査に落ちた。カーネルの不具合。
    Broken(String),
    /// 読もうとしたファイルが、決まりどおりに書かれていない。
    File(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unsupported(what) => write!(f, "自前のカーネルはまだ{what}に対応していません"),
            Error::Invalid(why) => write!(f, "{why}"),
            Error::File(why) => write!(f, "{why}"),
            Error::Broken(what) => write!(f, "カーネルの内部エラー（できた形が正しくありません）: {what}"),
        }
    }
}

impl std::error::Error for Error {}
