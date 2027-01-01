//! The preview, the export and the self-test open their devices on their own threads (T-P12-11).

use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use literaw_gpu::selftest::{SelftestConfig, acquire_adapter};

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return out;
        }
        std::thread::yield_now();
    }
}

// TC-INT-EXP-001: a failure here is a SIGSEGV of the whole binary inside the Vulkan loader.
#[test]
fn devices_open_on_several_threads_at_once() {
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..10 {
                    let Ok((adapter, _)) = acquire_adapter(&SelftestConfig::default()) else {
                        eprintln!("SKIP devices_open_on_several_threads_at_once: no adapter");
                        return;
                    };
                    let (device, _queue) =
                        block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                            .unwrap();
                    drop(
                        device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("named"),
                        }),
                    );
                }
            });
        }
    });
}
