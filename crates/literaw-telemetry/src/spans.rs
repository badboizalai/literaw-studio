//! Span naming convention (SPEC-F06 REQ-F06-16) and the dev-only Tracy layer (REQ-F06-18).
//! Names and field sets are fixed so JSON logs and profiler views stay comparable.
use tracing::{Span, debug_span, info_span};

pub const IPC_COMMAND: &str = "ipc.command";
pub const JOB: &str = "job";
pub const RENDER: &str = "render";
pub const NODE: &str = "node";
pub const DECODE: &str = "decode";
pub const SIDECAR_WRITE: &str = "sidecar.write";

/// `ipc.command{name}`
#[must_use]
pub fn ipc_command(name: &str) -> Span {
    info_span!("ipc.command", name)
}

/// `job{id,kind}`
#[must_use]
pub fn job(id: u64, kind: &str) -> Span {
    info_span!("job", id, kind)
}

/// `render{session,gen,quality}`
#[must_use]
pub fn render(session: u64, generation: u64, quality: &str) -> Span {
    info_span!("render", session, generation, quality)
}

/// `node{id,level,cache}`; `cache` is `"hit"` or `"miss"`. Debug level: one per dispatch.
#[must_use]
pub fn node(id: u64, level: u32, cache_hit: bool) -> Span {
    let cache = if cache_hit { "hit" } else { "miss" };
    debug_span!("node", id, level, cache)
}

/// `decode{format}`
#[must_use]
pub fn decode(format: &str) -> Span {
    debug_span!("decode", format)
}

/// `sidecar.write`
#[must_use]
pub fn sidecar_write() -> Span {
    info_span!("sidecar.write")
}

/// Tracy layer for dev profiling (REQ-F06-18). Not wired into `init_logging` yet.
#[cfg(feature = "tracy")]
#[must_use]
pub fn tracy_layer() -> impl tracing_subscriber::Layer<tracing_subscriber::Registry> {
    tracing_tracy::TracyLayer::default()
}
