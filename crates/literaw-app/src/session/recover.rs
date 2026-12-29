//! Preview and export recovery (SPEC-P11 REQ-P11-21).

use literaw_core::export::{ExportStats, PyrError, RowInfo, RowSink, SinkErr};
use literaw_core::graph::ExecError;
use literaw_core::nodes::demosaic::normalize::RawMosaic;
use literaw_core::pyramid::{PreviewPyramid, build::build_from_mosaic};
use tokio_util::sync::CancellationToken;

use super::{edit_session::RenderOutcome, open::FrameJob};
use crate::ipc::events::{DegradeReason, DevDegraded};

/// Renders a frame, rebuilding L2 from the retained mosaic and retrying the same job on device loss.
/// The render worker supplies the replacement device and its device-local resources via `recreate`.
///
/// # Errors
/// A render, device recreation or pyramid build error, or cancellation of the frame.
pub fn render_with_recovery<G>(
    pyramid: &PreviewPyramid,
    frame: &FrameJob<'_>,
    raw: &RawMosaic<'_>,
    gpu: &mut G,
    recreate: impl FnOnce() -> Result<G, ExecError>,
    mut render: impl FnMut(&mut G, &PreviewPyramid, &FrameJob<'_>) -> Result<RenderOutcome, ExecError>,
    emit: impl FnOnce(DevDegraded),
) -> Result<RenderOutcome, ExecError> {
    match render(gpu, pyramid, frame) {
        Err(ExecError::DeviceLost) => {}
        result => return result,
    }
    let session_id = &frame.req.session_id;
    let _span = tracing::info_span!("gpu.recover", sessionId = %session_id).entered();
    emit(gpu_lost(session_id));
    *gpu = recreate()?;
    if frame.cancel.is_cancelled() {
        return Err(ExecError::Cancelled);
    }
    let pyramid = build_from_mosaic(raw).map_err(|error| ExecError::Other(error.to_string()))?;
    if frame.cancel.is_cancelled() {
        return Err(ExecError::Cancelled);
    }
    render(gpu, &pyramid, frame)
}

/// Runs one image through `TileExporter`, retrying once after device loss from tile zero.
/// `attempt` receives `true` on retry and must recreate all device-local resources while
/// using the same image, params and row shape. The sink is aborted once if the image fails.
///
/// # Errors
/// An export or sink failure, including a failed restart, or cancellation of the image.
pub fn export_with_recovery(
    session_id: &str,
    cancel: &CancellationToken,
    sink: &mut dyn RowSink,
    mut attempt: impl FnMut(&mut dyn RowSink, bool) -> Result<ExportStats, PyrError>,
    emit: impl FnOnce(DevDegraded),
) -> Result<ExportStats, PyrError> {
    let mut rows = ExportRows { sink, begun: false };
    let mut result = if cancel.is_cancelled() {
        Err(PyrError::Cancelled)
    } else {
        attempt(&mut rows, false)
    };
    if matches!(result, Err(PyrError::DeviceLost)) {
        let _span = tracing::info_span!("gpu.recover", sessionId = %session_id).entered();
        emit(gpu_lost(session_id));
        result = if cancel.is_cancelled() {
            Err(PyrError::Cancelled)
        } else {
            rows.restart().map_err(PyrError::from).and_then(|()| {
                if cancel.is_cancelled() {
                    return Err(PyrError::Cancelled);
                }
                attempt(&mut rows, true)
            })
        };
    }
    if result.is_err() {
        rows.sink.abort();
    }
    result
}

fn gpu_lost(session_id: &str) -> DevDegraded {
    DevDegraded {
        session_id: session_id.to_owned(),
        reason: DegradeReason::GpuLost,
        path: None,
    }
}

struct ExportRows<'a> {
    sink: &'a mut dyn RowSink,
    begun: bool,
}

impl RowSink for ExportRows<'_> {
    fn begin(&mut self, info: RowInfo) -> Result<(), SinkErr> {
        // Restart restores the original row shape and starts a fresh stream. The retry's
        // TileExporter still calls begin; forwarding it would write another encoder header.
        if !self.begun {
            self.sink.begin(info)?;
            self.begun = true;
        }
        Ok(())
    }

    fn push_band(&mut self, y0: u32, height: u32, rows: &[u8]) -> Result<(), SinkErr> {
        self.sink.push_band(y0, height, rows)
    }

    fn restart(&mut self) -> Result<(), SinkErr> {
        self.sink.restart()
    }

    fn finish(&mut self) -> Result<(), SinkErr> {
        self.sink.finish()
    }

    fn abort(&mut self) {
        // export_with_recovery owns cleanup, including errors before or between attempts.
    }
}
