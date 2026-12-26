//! 元に戻す・やり直す（操作の前の内容を丸ごと取っておく方式）。パート・アセンブリ・図面で共用する。

use crate::error::Result;

const MAX_UNDO: usize = 200;

/// 操作ごとの、名前と内容。
#[derive(Clone, Debug)]
pub struct History<S> {
    undo: Vec<(String, S)>,
    redo: Vec<(String, S)>,
    /// まとめて 1 つの操作にしている間の名前と、最初の操作を記録したか。
    group: Option<(String, bool)>,
}

impl<S> Default for History<S> {
    fn default() -> Self {
        History {
            undo: Vec::new(),
            redo: Vec::new(),
            group: None,
        }
    }
}

impl<S> History<S> {
    /// 次に元に戻す操作の名前。
    fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|(label, _)| label.as_str())
    }

    fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|(label, _)| label.as_str())
    }

    /// 次に元に戻す・やり直す操作の名前。
    pub fn labels(&self) -> [Option<&str>; 2] {
        [self.undo_label(), self.redo_label()]
    }

    /// 元に戻せる操作の数。
    pub fn len(&self) -> usize {
        self.undo.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }

    /// 最後の操作を、その前の操作に合わせて 1 つにする（名前は最後のもの）。
    pub fn merge_last(&mut self) {
        if self.group.is_some() {
            return; // もう 1 つになっている
        }
        if let [.., (first, _), (last, _)] = self.undo.as_mut_slice() {
            std::mem::swap(first, last);
            self.undo.pop();
        }
    }

    /// 元に戻した最後の操作を、やり直せなくする（取り消した操作を残さないとき）。
    pub fn drop_redo(&mut self) {
        self.redo.pop();
    }

    /// ここから先の操作を、`label` という 1 つの操作にまとめる。`None` でまとめるのをやめる。
    pub fn set_group(&mut self, label: Option<String>) {
        self.group = label.map(|label| (label, false));
    }

    fn record(&mut self, mut label: String, before: S) {
        if let Some((name, started)) = &mut self.group {
            if std::mem::replace(started, true) {
                self.redo.clear();
                return;
            }
            label = name.clone();
        }
        self.undo.push((label, before));
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
}

/// 元に戻せる CAD データ。
pub trait Undoable: Sized {
    type Snapshot;

    fn past(&self) -> &History<Self::Snapshot>;
    fn history(&mut self) -> &mut History<Self::Snapshot>;
    /// 今の定義。
    fn snapshot(&self) -> Self::Snapshot;
    fn restore(&mut self, snapshot: Self::Snapshot);
    /// 定義が変わった後の再計算（再生成・再求解）。
    fn changed(&mut self);

    /// `edit` を 1 つの操作として記録し、再計算する。失敗したら編集前に戻す。
    fn transaction<T>(&mut self, label: &str, edit: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let before = self.snapshot();
        match edit(self) {
            Ok(value) => {
                self.commit(label, before);
                Ok(value)
            }
            Err(e) => {
                self.restore(before);
                self.changed();
                Err(e)
            }
        }
    }

    /// もう済んでいる変更を 1 つの操作として記録する（ドラッグなど、途中の状態を何度も描く操作用）。
    /// `before` は変更前の [`Undoable::snapshot`]。
    fn commit(&mut self, label: &str, before: Self::Snapshot) {
        self.history().record(label.into(), before);
        self.changed();
    }

    /// 元に戻した操作の名前。戻すものが無ければ `None`。
    fn undo(&mut self) -> Option<String> {
        self.history().set_group(None);
        let (label, before) = self.history().undo.pop()?;
        let now = self.snapshot();
        self.history().redo.push((label.clone(), now));
        self.restore(before);
        self.changed();
        Some(label)
    }

    fn redo(&mut self) -> Option<String> {
        let (label, after) = self.history().redo.pop()?;
        let now = self.snapshot();
        self.history().undo.push((label.clone(), now));
        self.restore(after);
        self.changed();
        Some(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    #[derive(Default)]
    struct Doc {
        value: i32,
        recomputed: usize,
        history: History<i32>,
    }

    impl Undoable for Doc {
        type Snapshot = i32;
        fn past(&self) -> &History<i32> {
            &self.history
        }
        fn history(&mut self) -> &mut History<i32> {
            &mut self.history
        }
        fn snapshot(&self) -> i32 {
            self.value
        }
        fn restore(&mut self, value: i32) {
            self.value = value;
        }
        fn changed(&mut self) {
            self.recomputed += 1;
        }
    }

    fn set(doc: &mut Doc, value: i32) {
        let done = doc.transaction(&format!("{value} にする"), |d| {
            d.value = value;
            Ok(())
        });
        assert_eq!(done, Ok(()));
    }

    #[test]
    fn undo_and_redo_walk_through_the_edits() {
        let mut doc = Doc::default();
        set(&mut doc, 1);
        set(&mut doc, 2);
        assert_eq!(doc.undo().as_deref(), Some("2 にする"));
        assert_eq!((doc.value, doc.history.redo_label()), (1, Some("2 にする")));
        assert_eq!(doc.redo().as_deref(), Some("2 にする"));
        assert_eq!((doc.value, doc.redo()), (2, None));
    }

    #[test]
    fn merged_edits_are_undone_together() {
        let mut doc = Doc::default();
        (1..=3).for_each(|v| set(&mut doc, v));
        doc.history.merge_last();
        assert_eq!((doc.history.len(), doc.undo().as_deref()), (2, Some("3 にする")));
        assert_eq!(doc.value, 1);
        doc.history.drop_redo();
        assert_eq!(doc.redo(), None);
    }

    #[test]
    fn grouped_edits_are_undone_together() {
        let mut doc = Doc::default();
        set(&mut doc, 1);
        doc.history.set_group(Some("まとめ".into()));
        (2..=MAX_UNDO as i32 + 50).for_each(|v| set(&mut doc, v));
        doc.history.set_group(None);
        set(&mut doc, -1);
        assert_eq!(
            (doc.undo().as_deref(), doc.undo().as_deref()),
            (Some("-1 にする"), Some("まとめ"))
        );
        assert_eq!((doc.value, doc.history.undo_label()), (1, Some("1 にする")));
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut doc = Doc::default();
        set(&mut doc, 1);
        doc.undo();
        set(&mut doc, 3);
        assert_eq!(doc.redo(), None);
    }

    #[test]
    fn a_failed_edit_leaves_no_trace() {
        let mut doc = Doc::default();
        set(&mut doc, 1);
        let failed: Result<()> = doc.transaction("失敗", |d| {
            d.value = 9;
            Err(Error::new("だめ"))
        });
        assert_eq!(failed, Err(Error::new("だめ")));
        assert_eq!((doc.value, doc.history.undo_label()), (1, Some("1 にする")));
    }

    #[test]
    fn old_edits_are_dropped() {
        let mut doc = Doc::default();
        (1..=MAX_UNDO as i32 + 5).for_each(|v| set(&mut doc, v));
        while doc.undo().is_some() {}
        assert_eq!(doc.value, 5);
    }
}
