//! ファイルのパスの計算（ファイルを開かない）。パスは文字列で持つ（API でそのままやりとりするため）。

use std::path::{absolute, Component, Path, PathBuf};

/// `..` と `.` を畳む（シンボリックリンクはたどらない）。
fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if matches!(out.components().next_back(), Some(Component::Normal(_))) => {
                out.pop();
            }
            Component::ParentDir if out.has_root() => {}
            _ => out.push(part),
        }
    }
    out
}

fn text(path: PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

pub fn absolute_path(path: &str) -> String {
    let full = absolute(path).unwrap_or_else(|_| PathBuf::from(path));
    text(normalized(&full))
}

/// `base` のフォルダから見た `path`（`path` が絶対パスなら、そのまま）。
pub fn join(base: &str, path: &str) -> String {
    text(normalized(&Path::new(base).join(path)))
}

/// フォルダの部分。
pub fn folder(path: &str) -> String {
    Path::new(path)
        .parent()
        .map(|p| text(p.into()))
        .unwrap_or_default()
}

pub fn file_name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
}

/// 拡張子を除いたファイルの名前。
pub fn stem(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
}

/// 小文字の拡張子（点は無し）。
pub fn extension(path: &str) -> String {
    let ext = Path::new(path).extension().and_then(|e| e.to_str());
    ext.unwrap_or_default().to_lowercase()
}

/// 拡張子（点から後ろ）を除いたパス。
pub fn without_extension(path: &str) -> &str {
    let cut = Path::new(path).extension().map_or(0, |e| e.len() + 1);
    &path[..path.len() - cut]
}

/// 同じファイルを指すか（Windows では、大文字・小文字と区切りの違いを無視する）。
pub fn is_same(a: &str, b: &str) -> bool {
    let key = |p: &str| {
        let full = absolute_path(p);
        if cfg!(windows) {
            full.replace('/', "\\").to_lowercase()
        } else {
            full
        }
    };
    key(a) == key(b)
}

/// USD の asset のパス（区切りは /）。`folder` からの相対パス。別のドライブなら絶対パス。
pub fn relative(target: &str, folder: &str) -> String {
    let (target, folder) = (absolute_path(target), absolute_path(folder));
    let to: Vec<Component> = Path::new(&target).components().collect();
    let from: Vec<Component> = Path::new(&folder).components().collect();
    let common = to.iter().zip(&from).take_while(|(a, b)| a == b).count();
    let slashes = |p: String| p.replace('\\', "/");
    if common == 0 {
        return slashes(target);
    }
    let up = from[common..].iter().map(|_| "..".to_owned());
    let down = to[common..]
        .iter()
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    let parts: Vec<String> = up.chain(down).collect();
    match parts.first().is_some_and(|p| p == "..") {
        true => parts.join("/"),
        false => format!("./{}", parts.join("/")),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_lead_back_to_the_file() {
        assert_eq!(relative("/a/b/part.usda", "/a/b"), "./part.usda");
        assert_eq!(relative("/a/c/part.usda", "/a/b/d"), "../../c/part.usda");
        assert_eq!(join("/a/b/d", "../../c/part.usda"), "/a/c/part.usda");
        assert_eq!(join("/a/b", "./part.usda"), "/a/b/part.usda");
    }

    #[test]
    fn names_and_extensions() {
        assert_eq!(
            (stem("/a/b.c.USDA"), extension("/a/b.c.USDA")),
            ("b.c", "usda".into())
        );
        assert_eq!(without_extension("/a.b/c"), "/a.b/c");
        assert_eq!(without_extension("/a.b/c.usda"), "/a.b/c");
        assert!(is_same("/a/./b/../c", "/a/c"));
    }
}
