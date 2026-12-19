//! IPC performance benchmarks (SPEC-F04 §5, AC-F04-07).
//! - TC-PERF-IPC-002: `ipc_guard` overhead (excluding handler) ≤ 20 µs/call.
//! - TC-PERF-IPC-003: `Channel<Bin>` 4 MB raw frame throughput ≥ 200 MB/s (100 packets).

use std::hint::black_box;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use literaw_app::ipc::error::IpcError;
use literaw_app::ipc::frames::{Bin, FLAG_LAST, KIND_HISTOGRAM, frame};
use literaw_app::ipc::guard::{ipc_guard, ipc_guard_with_request};
use tauri::ipc::{Channel, InvokeResponseBody};

const PACKET_BYTES: usize = 4 * 1024 * 1024;
const PACKET_COUNT: usize = 100;

// TC-PERF-IPC-002
fn bench_ipc_guard(c: &mut Criterion) {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    else {
        panic!("failed to build tokio runtime");
    };

    let mut group = c.benchmark_group("ipc_guard");
    group.bench_function("noop_handler", |b| {
        b.iter(|| {
            rt.block_on(async {
                let res = ipc_guard("app_ping", || async { Ok::<_, IpcError>("pong") }).await;
                let _ = black_box(res);
            });
        });
    });

    let req = serde_json::json!({ "ping": true });
    group.bench_function("with_request_payload", |b| {
        b.iter(|| {
            rt.block_on(async {
                let res = ipc_guard_with_request("app_ping", black_box(&req), || async {
                    Ok::<_, IpcError>("pong")
                })
                .await;
                let _ = black_box(res);
            });
        });
    });
    group.finish();
}

// TC-PERF-IPC-003
fn bench_channel_4mb(c: &mut Criterion) {
    let payload = vec![0x5Au8; PACKET_BYTES];
    let received = Arc::new(AtomicUsize::new(0));
    let sink = Arc::clone(&received);
    let channel = Channel::<Bin>::new(move |body| {
        if let InvokeResponseBody::Raw(bytes) = body {
            sink.fetch_add(bytes.len(), Ordering::Relaxed);
        }
        Ok(())
    });

    let mut group = c.benchmark_group("channel_raw");
    group.throughput(Throughput::Bytes((PACKET_BYTES * PACKET_COUNT) as u64));
    group.sample_size(10);
    group.bench_function("send_100x4mb", |b| {
        b.iter(|| {
            for seq in 0..PACKET_COUNT {
                let Ok(seq_u32) = u32::try_from(seq) else {
                    panic!("seq overflow");
                };
                let Some(bin) = frame(KIND_HISTOGRAM, FLAG_LAST, seq_u32, black_box(&payload))
                else {
                    panic!("4 MB frame must fit in MAX_FRAME_LEN");
                };
                assert!(channel.send(bin).is_ok());
            }
            black_box(received.load(Ordering::Relaxed));
        });
    });
    group.finish();
}

criterion_group!(benches, bench_ipc_guard, bench_channel_4mb);
criterion_main!(benches);
