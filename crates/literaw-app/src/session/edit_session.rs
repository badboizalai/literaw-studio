//! Render side of one edit session (SPEC-P02 REQ-P02-16): settle timer + `dev://render-state`.
//!
//! shortcut: the `EditSession` actor is T-P02-05; its render thread will loop on [`render_step`].

use std::time::{Duration, Instant};

use literaw_core::graph::{ExecError, Job, Quality, RenderScheduler};

use crate::ipc::events::{DevRenderState, RenderPhase, RenderQuality};

/// Fires the settle timer if due, then renders at most one job, waiting up to `max_wait` (less if
/// the timer is due sooner). Emits `rendering`/`refining` at the start and `idle` when the frame
/// is still the latest; a superseded one emits nothing more.
///
/// # Errors
/// Any [`ExecError`] from `render` except `Cancelled`.
pub fn render_step(
    session_id: &str,
    scheduler: &RenderScheduler,
    now: Instant,
    max_wait: Duration,
    render: impl FnOnce(&Job) -> Result<(), ExecError>,
    mut emit: impl FnMut(DevRenderState),
) -> Result<(), ExecError> {
    scheduler.poll_settle(now);
    let wait = scheduler.settle_deadline().map_or(max_wait, |at| {
        max_wait.min(at.saturating_duration_since(now))
    });
    let Some(job) = scheduler.next(wait) else {
        return Ok(());
    };
    let (state, quality) = match job.req.quality {
        Quality::Interactive => (RenderPhase::Rendering, RenderQuality::Interactive),
        // Export does not go through the preview scheduler.
        Quality::Settled | Quality::Export => (RenderPhase::Refining, RenderQuality::Settled),
    };
    let mut event = DevRenderState {
        session_id: session_id.to_owned(),
        state,
        quality,
        generation: u32::try_from(job.generation).unwrap_or(u32::MAX),
        version: job.req.rev,
        ms: 0,
    };
    emit(event.clone());
    let started = Instant::now();
    let out = render(&job);
    if matches!(out, Err(ExecError::Cancelled)) {
        return Ok(());
    }
    // A failed render also returns to idle, so the UI does not stay busy.
    if scheduler.is_latest(job.generation) {
        event.state = RenderPhase::Idle;
        event.ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
        emit(event);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use literaw_core::graph::{RenderRequest, Roi};

    fn req(rev: u32) -> RenderRequest {
        RenderRequest {
            session_id: "s".into(),
            rev,
            roi: Roi {
                x: 0,
                y: 0,
                w: 64,
                h: 64,
            },
            level: 1,
            quality: Quality::Settled,
            first_dirty: None,
        }
    }

    fn step(
        s: &RenderScheduler,
        now: Instant,
        render: impl FnOnce(&Job) -> Result<(), ExecError>,
    ) -> Vec<(RenderPhase, RenderQuality, u32)> {
        let mut seen = Vec::new();
        let _ = render_step("s", s, now, Duration::ZERO, render, |e| {
            seen.push((e.state, e.quality, e.version));
        });
        seen
    }

    // TC-UNIT-PIPE-012: `dev://render-state` reports interactive frames while patches arrive and a
    // settled one 120 ms after the last patch (fake clock).
    #[test]
    fn render_state_follows_the_settle_timer() {
        use RenderPhase::{Idle, Refining, Rendering};
        use RenderQuality::{Interactive, Settled};
        let s = RenderScheduler::new();
        let t0 = Instant::now();
        let mut last = t0;
        for r in 0..3 {
            last = t0 + Duration::from_millis(30) * r;
            s.on_patch(req(r), last);
            assert_eq!(
                step(&s, last, |_| Ok(())),
                [(Rendering, Interactive, r), (Idle, Interactive, r)]
            );
        }
        let early = last + Duration::from_millis(119);
        assert!(step(&s, early, |_| Ok(())).is_empty());
        assert_eq!(
            step(&s, last + Duration::from_millis(120), |_| Ok(())),
            [(Refining, Settled, 2), (Idle, Settled, 2)]
        );
    }

    #[test]
    fn superseded_render_stays_quiet_and_failed_render_goes_idle() {
        let s = RenderScheduler::new();
        s.submit(req(1));
        let seen = step(&s, Instant::now(), |_| {
            s.submit(req(2));
            Err(ExecError::Cancelled)
        });
        assert_eq!(seen.len(), 1);
        let seen = step(&s, Instant::now(), |_| Err(ExecError::Oom));
        assert_eq!(seen.last().map(|e| e.0), Some(RenderPhase::Idle));
    }
}
