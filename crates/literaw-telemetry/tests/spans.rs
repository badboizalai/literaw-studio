#![allow(clippy::unwrap_used)]
//! Span convention tests (SPEC-F06 T-F06-04). TC-UNIT-LOG-009: node span count.
//! TC-UNIT-LOG-010 (no tracy in release) is checked with `cargo tree` in verification.md.
use std::sync::{Arc, Mutex};

use literaw_telemetry::spans;
use tracing::span::{Attributes, Id};
use tracing::{Subscriber, subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::{Layer, Registry};

/// (span name, recorded `cache` field) per new span.
type Log = Vec<(String, Option<String>)>;

#[derive(Default, Clone)]
struct Seen(Arc<Mutex<Log>>);

struct CacheVisitor(Option<String>);

impl tracing::field::Visit for CacheVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "cache" {
            self.0 = Some(format!("{value:?}").trim_matches('"').to_owned());
        }
    }
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "cache" {
            self.0 = Some(value.to_owned());
        }
    }
}

impl<S: Subscriber> Layer<S> for Seen {
    fn on_new_span(&self, attrs: &Attributes<'_>, _id: &Id, _ctx: Context<'_, S>) {
        let mut v = CacheVisitor(None);
        attrs.record(&mut v);
        self.0
            .lock()
            .unwrap()
            .push((attrs.metadata().name().to_owned(), v.0));
    }
}

// TC-UNIT-LOG-009
#[test]
fn node_span_is_counted_five_times_with_cache_field() {
    let seen = Seen::default();
    let subscriber = Registry::default().with(seen.clone());
    subscriber::with_default(subscriber, || {
        for i in 0..5_u64 {
            let span = spans::node(i, 0, i % 2 == 0);
            let _g = span.enter();
        }
    });
    let got = seen.0.lock().unwrap();
    let nodes: Vec<_> = got.iter().filter(|(n, _)| n == spans::NODE).collect();
    assert_eq!(nodes.len(), 5);
    for (_, cache) in nodes {
        let cache = cache.as_deref().expect("cache field recorded");
        assert!(
            cache == "hit" || cache == "miss",
            "unexpected cache={cache}"
        );
    }
}

#[test]
fn span_names_follow_convention() {
    assert_eq!(spans::IPC_COMMAND, "ipc.command");
    assert_eq!(spans::JOB, "job");
    assert_eq!(spans::RENDER, "render");
    assert_eq!(spans::NODE, "node");
    assert_eq!(spans::DECODE, "decode");
    assert_eq!(spans::SIDECAR_WRITE, "sidecar.write");
}
