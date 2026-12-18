# literaw-telemetry

Logging support for LiteRAW Studio (SPEC-F06): PII redaction, the rotating JSON writer, `init_logging`, and the span convention.

## Span convention (REQ-F06-16)

Use the helpers in `literaw_telemetry::spans`. Do not write span names by hand, so JSON logs (`span` field) and profiler views stay comparable.

| Helper | Span | Fields | Level |
|---|---|---|---|
| `ipc_command(name)` | `ipc.command` | `name` | info |
| `job(id, kind)` | `job` | `id`, `kind` | info |
| `render(session, generation, quality)` | `render` | `session`, `generation`, `quality` | info |
| `node(id, level, cache_hit)` | `node` | `id`, `level`, `cache` = `hit`\|`miss` | debug |
| `decode(format)` | `decode` | `format` | debug |
| `sidecar_write()` | `sidecar.write` | — | info |

Constants `spans::IPC_COMMAND`, `JOB`, `RENDER`, `NODE`, `DECODE`, `SIDECAR_WRITE` hold the same names.

```rust
use literaw_telemetry::spans;

let _g = spans::node(node_id, level, cache_hit).entered();
```

`node` and `decode` are debug-level so one span per dispatch does not flood the default `info` log. Enable them with `LITERAW_LOG=debug` (or the verbose toggle, which lasts 24 h).

Fields are not PII. Never put paths or image data in span fields; use `PathField` from `redact` for paths.

## Tracy profiling (REQ-F06-18)

`--features tracy` adds `tracing-tracy` and exposes `spans::tracy_layer()`. It is dev-only: release builds do not depend on `tracing-tracy`, so the default build stays free of it.

Status: `tracy_layer()` is not yet wired into `init_logging`. Add it to the subscriber stack in `init.rs` under `#[cfg(feature = "tracy")]` when profiling is needed.
