//! SPEC-U08 §2.3: coalesce absolute values without making the primary edit wait for I/O.

use std::cell::LazyCell;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use literaw_core::params::{ChangeSource, DevelopParams, ParamChange, SourceKind};
use serde_json::{Map, Value};
use tauri::async_runtime::spawn_blocking;
use tokio_util::sync::CancellationToken;

use super::{AutoSyncState, CopyGroup, ImageId, SettingsClipboard, copy_group_of};

const DEBOUNCE: Duration = Duration::from_millis(300);

type Submit = dyn Fn(SettingsClipboard, Vec<ImageId>, CancellationToken) + Send + Sync;

#[derive(PartialEq, Eq)]
pub(crate) struct Selection {
    pub primary: ImageId,
    pub targets: Vec<ImageId>,
    pub groups: Vec<CopyGroup>,
}

#[derive(Default)]
pub(crate) struct AutoSync {
    active: Mutex<Option<Arc<Scope>>>,
}

pub(crate) struct Scope {
    selection: Selection,
    pending: Mutex<Pending>,
    cancel: CancellationToken,
    submit: Box<Submit>,
}

#[derive(Default)]
struct Pending {
    values: Map<String, Value>,
    deadline: Option<Instant>,
    running: bool,
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AutoSync {
    pub(crate) fn set(&self, next: Option<Scope>) -> AutoSyncState {
        let mut active = lock(&self.active);
        if active.as_ref().map(|scope| &scope.selection)
            != next.as_ref().map(|scope| &scope.selection)
        {
            if let Some(previous) = active.take() {
                previous.cancel.cancel();
            }
            *active = next.map(Arc::new);
        }
        state(active.as_deref())
    }

    pub(crate) fn get(&self) -> AutoSyncState {
        state(lock(&self.active).as_deref())
    }

    pub(crate) fn record(&self, image_id: &str, kind: SourceKind, change: &ParamChange) {
        if !matches!(
            change.source,
            ChangeSource::Ui | ChangeSource::Preset | ChangeSource::Auto | ChangeSource::Reset
        ) {
            return;
        }
        let scope = lock(&self.active)
            .as_ref()
            .filter(|scope| scope.selection.primary == image_id)
            .cloned();
        if let Some(scope) = scope {
            scope.record(kind, change);
        }
    }
}

impl Drop for AutoSync {
    fn drop(&mut self) {
        self.set(None);
    }
}

fn state(scope: Option<&Scope>) -> AutoSyncState {
    scope.map_or_else(AutoSyncState::default, |scope| AutoSyncState {
        enabled: true,
        primary: Some(scope.selection.primary.clone()),
        targets: u32::try_from(scope.selection.targets.len()).unwrap_or(u32::MAX),
        groups: scope.selection.groups.clone(),
    })
}

impl Scope {
    pub(crate) fn new(
        selection: Selection,
        submit: impl Fn(SettingsClipboard, Vec<ImageId>, CancellationToken) + Send + Sync + 'static,
    ) -> Self {
        Self {
            selection,
            pending: Mutex::default(),
            cancel: CancellationToken::new(),
            submit: Box::new(submit),
        }
    }

    fn record(self: Arc<Self>, kind: SourceKind, change: &ParamChange) {
        let defaults = LazyCell::new(|| {
            serde_json::to_value(DevelopParams::defaults_for(kind)).unwrap_or_default()
        });
        let mut values = change
            .changed_paths
            .iter()
            .filter_map(|path| {
                let group = copy_group_of(path)?;
                if !self.selection.groups.contains(&group) {
                    return None;
                }
                // Sparse ParamChange omits a leaf when it goes back to its source-kind default.
                let value = change
                    .after
                    .pointer(path)
                    .or_else(|| defaults.pointer(path))?;
                Some((path.clone(), value.clone()))
            })
            .peekable();
        if values.peek().is_none() {
            return;
        }
        let mut pending = lock(&self.pending);
        pending.values.extend(values);
        pending.deadline = Some(Instant::now() + DEBOUNCE);
        if !pending.running {
            pending.running = true;
            drop(pending);
            spawn_blocking(move || self.drain());
        }
    }

    fn drain(&self) {
        while !self.cancel.is_cancelled() {
            let values = {
                let mut pending = lock(&self.pending);
                let Some(deadline) = pending.deadline else {
                    pending.running = false;
                    return;
                };
                let delay = deadline.saturating_duration_since(Instant::now());
                if !delay.is_zero() {
                    drop(pending);
                    std::thread::sleep(delay);
                    continue;
                }
                pending.deadline = None;
                std::mem::take(&mut pending.values)
            };
            (self.submit)(
                SettingsClipboard {
                    source_image: self.selection.primary.clone(),
                    groups: self.selection.groups.clone(),
                    values,
                },
                self.selection.targets.clone(),
                self.cancel.clone(),
            );
        }
    }
}
