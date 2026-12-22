//! Which open images keep their pixels, and the idle trim (SPEC-P11 REQ-P11-12, -26; T-P11-08).

use std::sync::Arc;
use std::time::{Duration, Instant};

use literaw_core::graph::NodeCache;
use literaw_core::memory::MemoryBudget;
use literaw_io::sidecar::SidecarWriter;

use super::close::FLUSH_TIMEOUT;
use crate::ipc::version::SessionRegistry;

/// Time without any session before the caches are freed (`idle_release_s`).
const IDLE_RELEASE: Duration = Duration::from_mins(1);

/// REQ-P11-12 (`contracts/memory_budget.rs`).
pub trait SessionResidency {
    /// Makes `new_session` resident, for a new image or a return to a released one. Returns the
    /// sessions to [`release_gpu`](Self::release_gpu), already autosaved.
    fn on_open(&mut self, new_session: &str) -> Vec<String>;
    fn touch(&mut self, session: &str);
    /// Keeps the params and L4.
    fn release_gpu(&mut self, session: &str);
}

/// The buffers of the render side.
///
/// shortcut: nothing implements this in the app yet; the render thread that owns the pyramid,
/// mosaic and textures does when it is wired up (T-P11-15).
pub trait SessionBuffers: Send {
    /// Drops the mosaic, the textures and the pyramid below L4 of `session_id`.
    fn release(&mut self, session_id: &str);
    /// Drops everything left: pyramids and staging buffers (`Device::poll`).
    fn trim(&mut self);
}

/// LRU of the resident sessions. A released session stays in the [`SessionRegistry`].
pub struct Residency {
    max: usize,
    sessions: Arc<SessionRegistry>,
    writer: Arc<SidecarWriter>,
    cache: Arc<dyn NodeCache>,
    buffers: Box<dyn SessionBuffers>,
    /// Least recently used first.
    resident: Vec<String>,
    /// When the registry was first seen empty, and whether that spell was trimmed.
    idle: Option<(Instant, bool)>,
}

impl Residency {
    #[must_use]
    pub fn new(
        budget: &MemoryBudget,
        sessions: Arc<SessionRegistry>,
        writer: Arc<SidecarWriter>,
        cache: Arc<dyn NodeCache>,
        buffers: Box<dyn SessionBuffers>,
    ) -> Self {
        Self {
            max: usize::from(budget.max_sessions).max(1),
            sessions,
            writer,
            cache,
            buffers,
            resident: Vec::new(),
            idle: None,
        }
    }

    /// Call about once a second. Returns `true` when it freed the caches.
    pub fn poll_idle(&mut self, now: Instant) -> bool {
        if !self.sessions.briefs().is_empty() {
            self.idle = None;
            return false;
        }
        let (since, trimmed) = self.idle.get_or_insert((now, false));
        if *trimmed || now.saturating_duration_since(*since) < IDLE_RELEASE {
            return false;
        }
        *trimmed = true;
        self.resident.clear();
        self.cache.evict_to(0);
        self.buffers.trim();
        true
    }

    /// `false` if the edits of `session` could not be written.
    fn autosaved(&self, session: &str) -> bool {
        let Ok(open) = self.sessions.get(session) else {
            return true;
        };
        open.image_path()
            .is_none_or(|image| self.writer.flush(image, FLUSH_TIMEOUT).is_ok())
    }
}

impl SessionResidency for Residency {
    fn on_open(&mut self, new_session: &str) -> Vec<String> {
        self.idle = None;
        // Closed sessions take no slot.
        self.resident
            .retain(|id| id != new_session && self.sessions.get(id).is_ok());
        let mut excess = (self.resident.len() + 1).saturating_sub(self.max);
        let mut out = Vec::new();
        for id in std::mem::take(&mut self.resident) {
            if excess > 0 && self.autosaved(&id) {
                excess -= 1;
                out.push(id);
            } else {
                if excess > 0 {
                    tracing::warn!(session = %id, "not saved, kept resident");
                }
                self.resident.push(id);
            }
        }
        self.resident.push(new_session.to_owned());
        out
    }

    fn touch(&mut self, session: &str) {
        if let Some(i) = self.resident.iter().position(|id| id == session) {
            let id = self.resident.remove(i);
            self.resident.push(id);
        }
    }

    fn release_gpu(&mut self, session: &str) {
        self.resident.retain(|id| id != session);
        self.cache.clear_session(session);
        self.buffers.release(session);
    }
}
