//! `render_thumbnail` at the lowest priority (SPEC-P11 REQ-P11-24; T-P11-15): it starts no pass
//! while a session is interacting.
//!
//! shortcut: CPU, on the session pyramid, with the passes passed in; decode by `imageId`, the
//! node graph for `params` and the U02 caller come when they exist.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use literaw_ai::parsing::ParseError;
use literaw_color::transfer::Transfer;
use literaw_core::analysis::seg::StageYield;
use literaw_core::graph::scheduler::SETTLE;
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use tokio_util::sync::CancellationToken;

/// Largest thumbnail edge (`thumb-protocol.md`).
const MAX_EDGE: u32 = 2560;

/// How often a waiting thumbnail looks at its cancel token.
const CANCEL_POLL: Duration = Duration::from_millis(10);

/// One render pass, in place. The last one must leave display-linear sRGB.
pub type Pass = Box<dyn Fn(&mut LinearImage)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ThumbError {
    #[error("cancelled")]
    Cancelled,
    #[error("thumbnail edge {0} out of range")]
    BadEdge(u32),
    #[error("no pyramid level resident")]
    NoLevel,
}

pub struct Rgba8Image {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

#[derive(Default)]
struct Busy {
    active: u32,
    /// The gap between two frames of a drag still counts as interacting.
    quiet_until: Option<Instant>,
}

/// One per process: interactive renders hold [`Self::interacting`], thumbnails wait for it.
#[derive(Default)]
pub struct PriorityGate {
    busy: Mutex<Busy>,
    idle: Condvar,
    /// Thumbnails run one at a time.
    turn: Mutex<()>,
}

/// Held for the length of an interactive render.
pub struct Interacting<'a>(&'a PriorityGate);

impl Drop for Interacting<'_> {
    fn drop(&mut self) {
        let mut busy = self.0.busy();
        busy.active -= 1;
        busy.quiet_until = Some(Instant::now() + SETTLE);
        drop(busy);
        self.0.idle.notify_all();
    }
}

impl PriorityGate {
    fn busy(&self) -> MutexGuard<'_, Busy> {
        self.busy.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn interacting(&self) -> Interacting<'_> {
        self.busy().active += 1;
        Interacting(self)
    }

    /// True while an interactive render is running or inside its [`SETTLE`] window.
    #[must_use]
    pub fn is_interacting(&self) -> bool {
        let busy = self.busy();
        busy.active > 0 || busy.quiet_until.is_some_and(|at| Instant::now() < at)
    }

    pub(crate) fn wait_idle(&self, cancel: &CancellationToken) -> Result<(), ThumbError> {
        let mut busy = self.busy();
        loop {
            if cancel.is_cancelled() {
                return Err(ThumbError::Cancelled);
            }
            let quiet = busy.quiet_until.is_none_or(|at| Instant::now() >= at);
            if busy.active == 0 && quiet {
                return Ok(());
            }
            busy = self
                .idle
                .wait_timeout(busy, CANCEL_POLL)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

impl StageYield for PriorityGate {
    fn is_interacting(&self) -> bool {
        Self::is_interacting(self)
    }

    fn wait_idle(&self, cancel: &CancellationToken) -> Result<(), ParseError> {
        Self::wait_idle(self, cancel).map_err(|_| ParseError::Cancelled)
    }
}

/// RGBA8 sRGB with a long edge of `edge`, from the coarsest resident level that is large enough.
///
/// # Errors
/// [`ThumbError`].
pub fn render_thumbnail(
    gate: &PriorityGate,
    pyramid: &PreviewPyramid,
    edge: u32,
    passes: &[Pass],
    cancel: &CancellationToken,
) -> Result<Rgba8Image, ThumbError> {
    if !(1..=MAX_EDGE).contains(&edge) {
        return Err(ThumbError::BadEdge(edge));
    }
    // shortcut: a request cancelled while queued returns only when its turn comes (it renders
    // nothing); use a priority queue if U02 needs the thread back sooner.
    let _turn = gate.turn.lock().unwrap_or_else(PoisonError::into_inner);
    gate.wait_idle(cancel)?;
    let levels = || (1..=4).rev().filter_map(|l| pyramid.level(l));
    let mut img = levels()
        .find(|img| img.w.max(img.h) >= edge)
        .or_else(|| levels().next_back())
        .ok_or(ThumbError::NoLevel)?
        .clone();
    for pass in passes {
        gate.wait_idle(cancel)?;
        pass(&mut img);
    }
    gate.wait_idle(cancel)?;
    Ok(encode(&img, edge))
}

/// Box filter to a long edge of `edge`, then the sRGB curve.
fn encode(src: &LinearImage, edge: u32) -> Rgba8Image {
    let long = u64::from(src.w.max(src.h).max(1));
    let side = |s: u32| {
        let scaled = (u64::from(s) * u64::from(edge) + long / 2) / long;
        u32::try_from(scaled).unwrap_or(edge).max(1)
    };
    let (w, h) = (side(src.w), side(src.h));
    // Source pixels `[from, to)` under destination pixel `i` of `n`.
    let span = |i: u32, n: u32, s: u32| {
        // At most `s`, which fits.
        let at = |i: u32| {
            usize::try_from(u64::from(i) * u64::from(s) / u64::from(n)).unwrap_or(usize::MAX)
        };
        let from = at(i);
        (from, at(i + 1).max(from + 1))
    };
    let mut data = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        let (y0, y1) = span(y, h, src.h);
        for x in 0..w {
            let (x0, x1) = span(x, w, src.w);
            let mut sum = [0.0_f64; 3];
            for row in y0..y1 {
                let start = row * src.w as usize;
                for px in &src.data[start + x0..start + x1] {
                    for (total, c) in sum.iter_mut().zip(px) {
                        *total += f64::from(*c);
                    }
                }
            }
            let n = f64::from(u32::try_from((x1 - x0) * (y1 - y0)).unwrap_or(u32::MAX));
            for total in sum {
                let v = (Transfer::Srgb.encode(total / n).min(1.0) * 255.0).round();
                // `encode` is never negative and `v` is capped at 255.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                data.push(v as u8);
            }
            data.push(255);
        }
    }
    Rgba8Image { w, h, data }
}
