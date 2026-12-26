//! SPEC-F06 T-F06-09: `app_log_frontend` records and rate limit.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use literaw_app::commands::diagnostics::{FrontendLevel, FrontendLog};

#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);

impl Buf {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl Write for Buf {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

// TC-UNIT-LOG-006 / AC-F06-10: 100 errors in a minute => 20 records + 1 "đã bỏ 80" summary,
// all with target `ui`; records are cut to 4 KB.
#[test]
fn tc_unit_log_006_rate_limit_summary_and_size() {
    let buf = Buf::default();
    let sink = buf.clone();
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_writer(move || sink.clone())
        .finish();
    tracing::subscriber::set_global_default(subscriber).unwrap();

    let log = FrontendLog::default();
    let t0 = Instant::now();
    let big = "ỗ".repeat(3000);
    let mut flush_requests = 0;
    for i in 0..100 {
        let at = t0 + Duration::from_millis(i * 10);
        let flush_at = log.record(at, FrontendLevel::Error, &big, Some(&big));
        flush_requests += u32::from(flush_at.is_some());
    }
    assert_eq!(flush_requests, 1);
    log.flush(t0 + Duration::from_secs(59));
    assert_eq!(buf.text().lines().count(), 20);
    log.flush(t0 + Duration::from_mins(1));
    log.flush(t0 + Duration::from_secs(61));

    let lines: Vec<serde_json::Value> = buf
        .text()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 21);
    assert!(lines.iter().all(|l| l["target"] == "ui"));
    for l in &lines[..20] {
        assert_eq!(l["level"], "ERROR");
        let f = &l["fields"];
        let size = f["message"].as_str().unwrap().len() + f["stack"].as_str().unwrap().len();
        assert!(size <= 4096, "{size}");
    }
    let summary = lines[20]["fields"]["message"].as_str().unwrap();
    assert!(summary.contains("đã bỏ 80"), "{summary}");

    // A new window admits records again.
    let at = t0 + Duration::from_secs(62);
    assert!(log.record(at, FrontendLevel::Info, "x", None).is_none());
    assert_eq!(buf.text().lines().count(), 22);
}
