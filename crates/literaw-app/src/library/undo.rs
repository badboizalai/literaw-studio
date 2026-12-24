//! Ngăn xếp hoàn tác/làm lại theo phiên của Thư viện (REQ-U02-13). `E` là một thao tác
//! đủ thông tin để áp dụng theo cả hai chiều (trước/sau).

use std::collections::VecDeque;

/// Số bước tối đa giữ lại (REQ-U02-13: ≥ 50). Bước cũ nhất bị bỏ khi vượt quá.
pub const MAX_STEPS: usize = 50;

#[derive(Debug)]
pub struct UndoStack<E> {
    undo: VecDeque<E>,
    redo: Vec<E>,
}

impl<E> Default for UndoStack<E> {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
        }
    }
}

impl<E> UndoStack<E> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Thao tác mới làm mất chuỗi làm lại.
    pub fn push(&mut self, e: E) {
        if self.undo.len() == MAX_STEPS {
            self.undo.pop_front();
        }
        self.undo.push_back(e);
        self.redo.clear();
    }

    /// Chuyển bước gần nhất sang chuỗi làm lại và trả về để người gọi áp dụng "trước".
    pub fn undo(&mut self) -> Option<&E> {
        let e = self.undo.pop_back()?;
        self.redo.push(e);
        self.redo.last()
    }

    /// Chuyển bước vừa hoàn tác trở lại và trả về để người gọi áp dụng "sau".
    pub fn redo(&mut self) -> Option<&E> {
        let e = self.redo.pop()?;
        self.undo.push_back(e);
        self.undo.back()
    }
}
