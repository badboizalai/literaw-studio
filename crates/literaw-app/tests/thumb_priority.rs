//! `render_thumbnail` (REQ-P11-24).
#![allow(clippy::expect_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use literaw_app::session::thumbnail::{Pass, PriorityGate, ThumbError, render_thumbnail};
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use tokio_util::sync::CancellationToken;

/// 6000×4000 half grey: L3 is 750×500, L4 375×250.
fn pyramid() -> PreviewPyramid {
    let mut p = PreviewPyramid::new(6000, 4000);
    let (w, h) = p.dims(2);
    let data = vec![[0.5, 0.5, 0.5, 1.0]; w as usize * h as usize];
    p.build_from(2, &LinearImage { w, h, data }).expect("build");
    p
}

// TC-INT-PYR-011: RGBA8 sRGB, long edge = `edge`, passes applied before encoding.
#[test]
fn thumbnail_is_srgb_rgba8_of_the_asked_edge() {
    let (gate, pyramid, cancel) = (PriorityGate::default(), pyramid(), CancellationToken::new());
    for edge in [1, 160, 256, 375, 700, 1000] {
        let img = render_thumbnail(&gate, &pyramid, edge, &[], &cancel).expect("thumb");
        assert_eq!(img.w, edge, "edge {edge}");
        assert!(
            img.h.abs_diff(edge * 2 / 3) <= 1,
            "edge {edge}: h {}",
            img.h
        );
        assert_eq!(img.data.len(), img.w as usize * img.h as usize * 4);
        // Linear 0.5 is 188 in sRGB.
        assert_eq!(&img.data[..4], [188, 188, 188, 255]);
    }
    let black: Pass = Box::new(|img| img.data.fill([0.0; 4]));
    let img = render_thumbnail(&gate, &pyramid, 256, &[black], &cancel).expect("thumb");
    assert_eq!(&img.data[..4], [0, 0, 0, 255]);
    for edge in [0, 2561] {
        let out = render_thumbnail(&gate, &pyramid, edge, &[], &cancel);
        assert_eq!(out.err(), Some(ThumbError::BadEdge(edge)));
    }
    let empty = PreviewPyramid::new(8, 8);
    let out = render_thumbnail(&gate, &empty, 4, &[], &cancel);
    assert_eq!(out.err(), Some(ThumbError::NoLevel));
}

// TC-INT-PYR-011: while a session interacts, 50 queued thumbnails run no pass at all; they all
// finish once it stops, one at a time.
#[test]
fn thumbnails_wait_while_a_session_interacts() {
    let gate = Arc::new(PriorityGate::default());
    let pyramid = Arc::new(pyramid());
    let passes_run = Arc::new(AtomicUsize::new(0));
    let running = Arc::new(AtomicUsize::new(0));
    let drag = gate.interacting();
    let workers: Vec<_> = (0..50)
        .map(|_| {
            let (gate, pyramid) = (Arc::clone(&gate), Arc::clone(&pyramid));
            let (count, running) = (Arc::clone(&passes_run), Arc::clone(&running));
            thread::spawn(move || {
                let pass: Pass = Box::new(move |_| {
                    count.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(running.fetch_add(1, Ordering::SeqCst), 0, "one at a time");
                    running.fetch_sub(1, Ordering::SeqCst);
                });
                render_thumbnail(&gate, &pyramid, 64, &[pass], &CancellationToken::new())
            })
        })
        .collect();
    thread::sleep(Duration::from_millis(100));
    assert_eq!(passes_run.load(Ordering::SeqCst), 0);
    let released = Instant::now();
    drop(drag);
    for w in workers {
        w.join().expect("worker").expect("thumb");
    }
    assert_eq!(passes_run.load(Ordering::SeqCst), 50);
    // The gap between two slider frames is not idle time.
    assert!(released.elapsed() >= literaw_core::graph::scheduler::SETTLE);
}

// TC-INT-PYR-011: an interaction that starts during a pass pauses the next one; cancel ends the
// wait.
#[test]
fn pauses_at_the_pass_boundary_and_cancels_while_waiting() {
    let gate = Arc::new(PriorityGate::default());
    let cancel = CancellationToken::new();
    let second = Arc::new(AtomicUsize::new(0));
    let worker = {
        let (gate, cancel, second) = (Arc::clone(&gate), cancel.clone(), Arc::clone(&second));
        thread::spawn(move || {
            let inner = Arc::clone(&gate);
            let first: Pass = Box::new(move |_| {
                // Held for good: never dropped.
                std::mem::forget(inner.interacting());
            });
            let next: Pass = Box::new(move |_| {
                second.fetch_add(1, Ordering::SeqCst);
            });
            render_thumbnail(&gate, &pyramid(), 64, &[first, next], &cancel)
        })
    };
    thread::sleep(Duration::from_millis(100));
    assert!(!worker.is_finished());
    cancel.cancel();
    assert_eq!(
        worker.join().expect("worker").err(),
        Some(ThumbError::Cancelled)
    );
    assert_eq!(second.load(Ordering::SeqCst), 0);
}
