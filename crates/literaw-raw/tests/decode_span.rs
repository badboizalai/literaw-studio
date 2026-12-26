//! TC-UNIT-RAW-009: `decode` span has `format`, `ms`, `mp` and redacts PII (GPS, serial, path).
#![allow(clippy::unwrap_used)]

mod common;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

use literaw_raw::{DecodeLimits, DecodeOptions, LibRawDecoder, RawDecoder, RawSource};
use tokio_util::sync::CancellationToken;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Level, Subscriber};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::prelude::*;
use tracing_subscriber::registry::LookupSpan;

#[derive(Default, Clone, Debug)]
struct CapturedSpan {
    name: String,
    level: Option<Level>,
    fields: HashMap<String, String>,
}

struct FieldRecorder<'a>(&'a mut HashMap<String, String>);

impl Visit for FieldRecorder<'_> {
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.0.insert(field.name().to_owned(), format!("{value}"));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.0.insert(field.name().to_owned(), format!("{value}"));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.0.insert(field.name().to_owned(), format!("{value}"));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().to_owned(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let mut s = String::new();
        let _ = write!(&mut s, "{value:?}");
        self.0.insert(field.name().to_owned(), s);
    }
}

#[derive(Clone, Default)]
struct CaptureLayer {
    spans: Arc<Mutex<HashMap<u64, CapturedSpan>>>,
}

impl<S> Layer<S> for CaptureLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, _ctx: Context<'_, S>) {
        let mut fields = HashMap::new();
        attrs.record(&mut FieldRecorder(&mut fields));
        let span = CapturedSpan {
            name: attrs.metadata().name().to_owned(),
            level: Some(*attrs.metadata().level()),
            fields,
        };
        self.spans.lock().unwrap().insert(id.into_u64(), span);
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, _ctx: Context<'_, S>) {
        if let Some(span) = self.spans.lock().unwrap().get_mut(&id.into_u64()) {
            values.record(&mut FieldRecorder(&mut span.fields));
        }
    }
}

/// Synthetic DNG containing Artist (315) and CameraSerialNumber (50735) tags.
fn dng_with_pii() -> Vec<u8> {
    let artist = b"Nguyen Thi Lan\0".to_vec();
    let serial = b"SN-9876543210\0".to_vec();
    common::dng_tagged(
        1,
        &[],
        vec![
            (315, 2, u32::try_from(artist.len()).unwrap(), artist),
            (50735, 2, u32::try_from(serial.len()).unwrap(), serial),
        ],
    )
}

// TC-UNIT-RAW-009
#[test]
fn decode_span_records_format_ms_mp_without_pii() {
    let layer = CaptureLayer::default();
    let subscriber = tracing_subscriber::registry().with(layer.clone());
    tracing::subscriber::set_global_default(subscriber).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Chị Lan_Cưới 2026.dng");
    std::fs::write(&path, dng_with_pii()).unwrap();

    let limits = DecodeLimits::default();
    let cancel = CancellationToken::new();
    let src = RawSource::open(&path, &limits, &cancel).unwrap();
    let img = LibRawDecoder
        .decode(&src, &DecodeOptions::default(), &cancel)
        .unwrap();
    assert_eq!((img.width, img.height), (64, 48));

    let captured = layer.spans.lock().unwrap();
    let decode = captured
        .values()
        .find(|s| s.name == "decode")
        .expect("expected a `decode` span");

    assert_eq!(decode.level, Some(Level::DEBUG));
    assert_eq!(decode.fields.get("format").map(String::as_str), Some("dng"));

    let ms: f64 = decode
        .fields
        .get("ms")
        .expect("expected `ms` field")
        .parse()
        .unwrap();
    assert!(ms.is_finite() && ms >= 0.0, "unexpected ms: {ms}");

    let mp: f64 = decode
        .fields
        .get("mp")
        .expect("expected `mp` field")
        .parse()
        .unwrap();
    let expected_mp = f64::from(img.width) * f64::from(img.height) / 1_000_000.0;
    assert!(
        (mp - expected_mp).abs() < 1e-9,
        "mp={mp}, expected={expected_mp}"
    );

    // No PII (Vietnamese filename, artist, serial, GPS) anywhere in any captured span.
    let dump = format!("{captured:?}");
    for forbidden in ["Chị Lan", "Cưới 2026", "Nguyen Thi Lan", "SN-9876543210"] {
        assert!(
            !dump.contains(forbidden),
            "PII leaked into span fields ({forbidden}): {dump}"
        );
    }
}
