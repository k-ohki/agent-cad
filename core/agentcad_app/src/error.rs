//! 利用者に見せるエラー。

use std::fmt;

/// 操作ができなかった理由（画面にそのまま出す文）。
#[derive(Clone, Debug, PartialEq)]
pub struct Error(pub String);

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Error(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// 理由を付けて関数を抜ける（書き方は `format!` と同じ）。
macro_rules! fail {
    ($($message:tt)*) => {
        return Err($crate::error::Error(format!($($message)*)))
    };
}
pub(crate) use fail;
