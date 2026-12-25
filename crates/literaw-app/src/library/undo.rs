//! Ngăn xếp hoàn tác/làm lại theo phiên của Thư viện (REQ-U02-13). `E` là một thao tác
//! đủ thông tin để áp dụng theo cả hai chiều (trước/sau).

use std::collections::VecDeque;
use std::sync::{MutexGuard, PoisonError};

use serde::Serialize;
use specta::Type;

use super::Library;
use crate::ipc::error::IpcError;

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

    /// [`Self::undo`] that moves the step only if `apply` succeeds.
    ///
    /// # Errors
    /// Whatever `apply` returns; the stack is then unchanged.
    pub fn try_undo<T, F>(
        &mut self,
        apply: impl FnOnce(&mut E) -> Result<T, F>,
    ) -> Result<Option<T>, F> {
        let Some(e) = self.undo.back_mut() else {
            return Ok(None);
        };
        let out = apply(e)?;
        self.undo();
        Ok(Some(out))
    }

    /// [`Self::redo`] that moves the step only if `apply` succeeds.
    ///
    /// # Errors
    /// Whatever `apply` returns; the stack is then unchanged.
    pub fn try_redo<T, F>(
        &mut self,
        apply: impl FnOnce(&mut E) -> Result<T, F>,
    ) -> Result<Option<T>, F> {
        let Some(e) = self.redo.last_mut() else {
            return Ok(None);
        };
        let out = apply(e)?;
        self.redo();
        Ok(Some(out))
    }
}

/// One library operation that can be applied both ways. A failed `undo`/`redo` must leave
/// files and index as they were, and neither may call [`Library::record`], `undo` or `redo`
/// (the stack is locked).
pub trait LibraryOp: Send {
    /// Suffix of the `library.undo.*` string: `rating`, `flag`, `label`, `delete`, `rename`,
    /// `move`.
    fn name(&self) -> &'static str;
    /// # Errors
    /// Why the previous state could not be restored.
    fn undo(&mut self, library: &Library) -> Result<(), IpcError>;
    /// # Errors
    /// Why the operation could not be applied again.
    fn redo(&mut self, library: &Library) -> Result<(), IpcError>;
}

/// Response of `lib_undo`/`lib_redo`; `op` is `None` when there was nothing to do.
#[derive(Debug, Clone, Serialize, Type)]
pub struct LibUndoResult {
    pub op: Option<String>,
}

impl Library {
    fn steps(&self) -> MutexGuard<'_, UndoStack<Box<dyn LibraryOp>>> {
        self.undo.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every successful library mutation command calls this once (REQ-U02-13).
    pub fn record(&self, op: impl LibraryOp + 'static) {
        self.steps().push(Box::new(op));
    }

    /// Reverts the latest operation.
    ///
    /// # Errors
    /// From [`LibraryOp::undo`]; the step stays undoable.
    // shortcut: a step that can never succeed blocks the older ones until restart; add a
    // way to drop it when real operations show that case.
    pub fn undo(&self) -> Result<LibUndoResult, IpcError> {
        let op = self
            .steps()
            .try_undo(|op| op.undo(self).map(|()| op.name().to_owned()))?;
        Ok(LibUndoResult { op })
    }

    /// Applies the latest undone operation again.
    ///
    /// # Errors
    /// From [`LibraryOp::redo`]; the step stays redoable.
    pub fn redo(&self) -> Result<LibUndoResult, IpcError> {
        let op = self
            .steps()
            .try_redo(|op| op.redo(self).map(|()| op.name().to_owned()))?;
        Ok(LibUndoResult { op })
    }
}
