//! T-M01-13: overlay α R8 + mode + `literaw://mask/…` (REQ-M01-21, AC-M01-16).
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // small pixel counts
#![allow(clippy::cast_sign_loss)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::mask_overlay::{
    MaskOverlays, OverlayMode, overlay_alpha, overlay_url, respond,
};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_core::compare::SourceFrame;
use literaw_core::graph::{Quality, Roi};
use literaw_core::mask::analytic::radial;
use literaw_core::nodes::local::{LocalPlan, LocalSources};
use literaw_core::params::SourceKind;
use literaw_core::params::mask::Mask;
use literaw_io::sidecar::{SidecarWriter, SourceInfo, sidecar_path};
use serde_json::{Value, json};
use tauri::http::Uri;
use tokio_util::sync::CancellationToken;

struct Fixture {
    dir: PathBuf,
    image: PathBuf,
    writer: Arc<SidecarWriter>,
    sessions: SessionRegistry,
    session: Arc<EditSession>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture() -> Fixture {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("literaw-m01-13-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let image = dir.join("IMG_0001.RAF");
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    open_session(
        &sessions,
        &writer,
        OpenRequest {
            session_id: "s1".into(),
            image_id: "img1".into(),
            image: &image,
            source: SourceInfo {
                filename: "IMG_0001.RAF".into(),
                size: 4,
                fast_hash: "blake3:abcd".into(),
                kind: SourceKind::Raw,
                camera: None,
                orientation: None,
                extra: serde_json::Map::new(),
            },
            view: (
                Roi {
                    x: 0,
                    y: 0,
                    w: 64,
                    h: 64,
                },
                1,
            ),
            stamp: "20261230T000000",
        },
        |_| {},
        |_| {},
        |_| {},
    )
    .unwrap();
    let session = sessions.get("s1").unwrap();
    session.set_source_frame(SourceFrame {
        size: (600, 400),
        exif: 1,
        focal_35mm: None,
    });
    Fixture {
        dir,
        image,
        writer,
        sessions,
        session,
    }
}

fn radial_mask() -> Value {
    json!({"type":"radial","c":[0.5,0.5],"rx":0.3,"ry":0.2,"angle_deg":0.0,"edge":0.8})
}

/// α of [`radial_mask`] on the 600×400 frame, straight from the reference formula.
fn expected() -> Vec<f32> {
    let alpha = radial([0.5, 0.5], [0.3, 0.2], 0.0, 0.8, [600, 400], 0);
    (0..400)
        .flat_map(|y| (0..600).map(move |x| (x, y)))
        .map(|(x, y)| alpha([(x as f32 + 0.5) / 600.0, (y as f32 + 0.5) / 400.0]))
        .collect()
}

fn decode(png: &[u8]) -> (u32, u32, png::ColorType, png::BitDepth, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    (
        info.width,
        info.height,
        info.color_type,
        info.bit_depth,
        data,
    )
}

fn assert_gray(data: &[u8], alpha: &[f32]) {
    assert_eq!(data.len(), alpha.len());
    for (i, (&g, &a)) in data.iter().zip(alpha).enumerate() {
        let want = (a * 255.0).round();
        assert!((f32::from(g) - want).abs() <= 1.0, "px {i}: {g} != {want}");
    }
}

// TC-INT-MASK-008
#[test]
fn overlay_png_is_round_255_alpha() {
    let f = fixture();
    let id = f.session.mask_create(&radial_mask()).unwrap().mask_id;

    let url = overlay_url(&f.sessions, "s1", &id).unwrap();
    assert_eq!(url, format!("literaw://mask/s1/{id}?v=1"));
    let response = respond(&f.sessions, &url.parse::<Uri>().unwrap());
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "image/png");
    assert_eq!(response.headers()["cache-control"], "no-cache");
    assert_eq!(response.headers()["etag"], "\"1\"");
    let (w, h, color, depth, data) = decode(response.body());
    assert_eq!((w, h), (600, 400));
    assert_eq!(color, png::ColorType::Grayscale);
    assert_eq!(depth, png::BitDepth::Eight);
    assert_gray(&data, &expected());
    assert!(data.contains(&0) && data.contains(&255));

    // The WebView2 form of the same URL.
    let windows: Uri = format!("http://literaw.localhost/mask/s1/{id}?v=1")
        .parse()
        .unwrap();
    assert_eq!(respond(&f.sessions, &windows).body(), response.body());
}

// TC-INT-MASK-008: components, invert and opacity follow REQ-M01-10/11.
#[test]
fn overlay_follows_components_invert_and_opacity() {
    let f = fixture();
    let s = &f.session;
    let id = s.mask_create(&radial_mask()).unwrap().mask_id;
    let linear = json!({"op":"subtract","type":"linear","p0":[0.0,0.5],"p1":[1.0,0.5]});
    s.mask_component_add(&id, &linear).unwrap();
    s.mask_update(&id, &json!({"invert": true, "opacity": 50}))
        .unwrap();
    let ramp = literaw_core::mask::analytic::linear([0.0, 0.5], [1.0, 0.5], [600, 400]);
    let want: Vec<f32> = expected()
        .iter()
        .enumerate()
        .map(|(i, &a)| {
            let uv = [
                ((i % 600) as f32 + 0.5) / 600.0,
                ((i / 600) as f32 + 0.5) / 400.0,
            ];
            (1.0 - a * (1.0 - ramp(uv))) * 0.5
        })
        .collect();
    let (w, h, data) = overlay_alpha(s, &id).unwrap();
    assert_eq!((w, h), (600, 400));
    assert_gray(&data, &want);

    // Feather softens the edge on the same grid.
    s.mask_update(&id, &json!({"feather": 100})).unwrap();
    let (w, h, soft) = overlay_alpha(s, &id).unwrap();
    assert_eq!((w, h), (600, 400));
    assert_ne!(soft, data);
}

// TC-INT-MASK-008: a brush mask shows its strokes; an AI plane that is not there is α = 0.
#[test]
fn overlay_of_brush_and_missing_ai_plane() {
    let f = fixture();
    let s = &f.session;
    let id = s.mask_create(&json!({"type":"brush"})).unwrap().mask_id;
    let stroke = s
        .mask_stroke_begin(
            &id,
            None,
            &json!({"r":0.05,"feather":0.0,"flow":1.0,"density":1.0}),
        )
        .unwrap()
        .stroke_id;
    s.mask_stroke_append(
        &stroke,
        &[[100.0, 200.0, 1.0, 0.0], [500.0, 200.0, 1.0, 8.0]],
    )
    .unwrap();
    s.mask_stroke_end(&stroke).unwrap();
    let (w, _, data) = overlay_alpha(s, &id).unwrap();
    assert_eq!(data[200 * w as usize + 300], 255);
    assert_eq!(data[0], 0);

    // An AI mask comes from the AI job, not from `mask_create`.
    let ai = json!({"id":"m7","type":"ai","ai":{"task":"sky","classes":[],"model":"classic@v1"}});
    s.set_params(&json!({ "masks": [ai] }), None, None).unwrap();
    let (_, _, data) = overlay_alpha(s, "m7").unwrap();
    assert!(data.iter().all(|&g| g == 0));

    let range = s
        .mask_create(&json!({"type":"luminance","lo":0.2,"hi":0.8,"smooth":0.1}))
        .unwrap()
        .mask_id;
    assert_eq!(
        overlay_alpha(s, &range).unwrap_err().code,
        ErrorCode::InvalidState
    );
}

fn export_bytes(masks: &[Value]) -> Vec<u8> {
    let masks: Vec<Mask> = masks
        .iter()
        .map(|m| serde_json::from_value(m.clone()).unwrap())
        .collect();
    let src = vec![[0.18f32, 0.2, 0.25]; 64 * 64];
    let alpha = vec![0.5f32; 64 * 64];
    LocalPlan::new(&masks, 64, 64, 0, Quality::Export)
        .unwrap()
        .render_cpu(
            &src,
            [64, 64],
            &[&alpha],
            LocalSources::default(),
            &CancellationToken::new(),
        )
        .unwrap()
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect()
}

// TC-INT-MASK-008: the overlay is not part of the document, so export is byte-identical.
#[test]
fn overlay_does_not_change_export() {
    let f = fixture();
    let s = &f.session;
    let id = s.mask_create(&radial_mask()).unwrap().mask_id;
    s.mask_set_adjust(&id, &json!({"exposure": 1.0})).unwrap();
    let state = || {
        f.writer
            .flush(&f.image, std::time::Duration::from_secs(5))
            .unwrap();
        let params = s.params().params.0;
        let export = export_bytes(params["masks"].as_array().unwrap());
        (
            s.version(),
            params,
            std::fs::read(sidecar_path(&f.image)).unwrap(),
            export,
        )
    };
    let before = state();

    let overlays = MaskOverlays::default();
    for mode in [OverlayMode::Red, OverlayMode::Bw, OverlayMode::ColorOnBw] {
        overlays.set(&f.sessions, "s1", Some(&id), mode).unwrap();
        assert_eq!(overlays.get("s1"), Some((id.clone(), mode)));
        overlay_alpha(s, &id).unwrap();
        assert_eq!(state(), before);
    }
    overlays
        .set(&f.sessions, "s1", Some(&id), OverlayMode::Off)
        .unwrap();
    assert_eq!(overlays.get("s1"), None);
}

// TC-INT-MASK-008: unknown ids and paths are refused (binary-frames §4).
#[test]
fn unknown_ids_are_not_found() {
    let f = fixture();
    let overlays = MaskOverlays::default();
    for (session, mask) in [("s1", "m9"), ("nope", "m1")] {
        let err = overlays
            .set(&f.sessions, session, Some(mask), OverlayMode::Bw)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::NotFound);
        assert_eq!(
            overlay_url(&f.sessions, session, mask).unwrap_err().code,
            ErrorCode::NotFound
        );
    }
    for url in [
        "literaw://mask/s1/m9",
        "literaw://mask/nope/m1",
        "literaw://mask/s1",
        "literaw://mask/s1/m1/x",
        "http://literaw.localhost/thumb/s1/m1",
    ] {
        assert_eq!(respond(&f.sessions, &url.parse().unwrap()).status(), 404);
    }
}
