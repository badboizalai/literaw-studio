//! SPEC-P10 REQ-P10-01, -02: the lens database shipped with the app reaches N02 and N17 of the
//! frames an opened image renders.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // small test image
#![allow(clippy::format_collect)] // short digests

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use literaw_app::ipc::events::{DevRenderState, RenderPhase, RenderQuality};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::edit_session::RenderOutcome;
use literaw_app::session::lens_db::LensDbHandle;
use literaw_app::session::open::{Decoded, FrameJob, ImageLoad, OpenRequest, open_image};
use literaw_core::geom::VignetteParamsGpu;
use literaw_core::graph::Roi;
use literaw_core::nodes::demosaic::normalize::RawMosaic;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::geometry::{WarpFilter, warp_cpu};
use literaw_core::nodes::lens_vignette::apply_vignette_cfa;
use literaw_core::optics::DistortionModel;
use literaw_core::optics::db::LensDb;
use literaw_core::optics::{ExifLensQuery, VignetteModel};
use literaw_core::params::SourceKind;
use literaw_core::pyramid::PreviewPyramid;
use literaw_core::pyramid::build::build_from_mosaic;
use literaw_io::sidecar::{SidecarWriter, SourceInfo};
use serde_json::json;
use sha2::{Digest, Sha256};

const WAIT: Duration = Duration::from_secs(20);
const SIZE: (u32, u32) = (1200, 800);

fn shipped_db() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/lensfun-db")
}

/// EXIF of a 5D Mark III with the EF 24-105 at 24 mm f/4.
fn shot() -> ExifLensQuery {
    ExifLensQuery {
        cam_maker: "Canon".into(),
        cam_model: "Canon EOS 5D Mark III".into(),
        lens_model: Some("EF24-105mm f/4L IS USM".into()),
        focal_mm: Some(24.0),
        focal35_mm: None,
        aperture: Some(4.0),
        distance_m: None,
    }
}

/// A grey wall through that lens: the falloff the database gives for 24 mm f/4 at infinity.
fn vignetted_wall() -> PreviewPyramid {
    let falloff = VignetteModel {
        k: [-0.5460, -0.2245, -0.0825],
    };
    let (w, h) = (f64::from(SIZE.0), f64::from(SIZE.1));
    let mosaic: Vec<u16> = (0..SIZE.1)
        .flat_map(|y| (0..SIZE.0).map(move |x| (x, y)))
        .map(|(x, y)| {
            let (dx, dy) = (f64::from(x) + 0.5 - w / 2.0, f64::from(y) + 0.5 - h / 2.0);
            let r = dx.hypot(dy) / (w.hypot(h) / 2.0);
            (falloff.eval(r) * 32768.0).round() as u16
        })
        .collect();
    build_from_mosaic(&RawMosaic {
        mosaic: &mosaic,
        width: SIZE.0,
        height: SIZE.1,
        cfa: &Cfa::Bayer([[0, 1], [1, 2]]),
        black_per_cfa: &[0.0; 4],
        white: 65535.0,
        wb_ref: [1.0; 3],
    })
    .unwrap()
}

#[derive(Debug)]
struct Frame {
    level: u8,
    // `has_lens`: a lens profile is applied; auto TCA alone (REQ-P10-06) does not count.
    has_lens: bool,
    /// Corner brightness of the rendered frame over its centre.
    corner: f32,
    /// How far N17 moves the middle of the left edge, px of the level.
    shift: f64,
    out_of_bounds: bool,
}

/// N02 on the pyramid level, then N17, as a renderer does with `job.map`.
fn render(pyramid: &PreviewPyramid, job: &FrameJob<'_>) -> Frame {
    let level = job.req.level;
    let mut image = pyramid.level(level).unwrap().clone();
    let (w, h) = (image.w as usize, image.h as usize);
    let vignette = VignetteParamsGpu::of_lens(job.map.lens.as_ref(), (image.w, image.h));
    for c in 0..3 {
        let mut plane: Vec<f32> = image.data.iter().map(|p| p[c]).collect();
        apply_vignette_cfa(&mut plane, w, h, &vignette);
        for (p, v) in image.data.iter_mut().zip(plane) {
            p[c] = v;
        }
    }
    let out = warp_cpu(job.map, &image, WarpFilter::Bilinear);
    let out_of_bounds = out.out_of_bounds;
    let out = out.image;
    let mid = (out.h / 2 * out.w + out.w / 2) as usize;
    let edge = [0.5, f64::from(out.h) / 2.0];
    let from = job.map.view_to_source(edge).unwrap();
    Frame {
        level,
        has_lens: job
            .map
            .lens
            .as_ref()
            .is_some_and(|l| l.vignette.is_some() || l.distortion != DistortionModel::None),
        corner: out.data[0][1] / out.data[mid][1],
        shift: (from[0] - edge[0]).hypot(from[1] - edge[1]),
        out_of_bounds,
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    sessions: SessionRegistry,
    frames: Receiver<Frame>,
    states: Arc<std::sync::Mutex<Vec<DevRenderState>>>,
    _writer: Arc<SidecarWriter>,
}

fn open(lens_dir: PathBuf, exif: ExifLensQuery) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let (tx, frames) = channel();
    let states = Arc::new(std::sync::Mutex::new(Vec::new()));
    let state_sink = states.clone();
    let view = Roi {
        x: 0,
        y: 0,
        w: SIZE.0 / 4,
        h: SIZE.1 / 4,
    };
    open_image(
        &sessions,
        &writer,
        OpenRequest {
            session_id: "s1".into(),
            image_id: "img1".into(),
            image: &dir.path().join("IMG_0001.CR2"),
            source: SourceInfo {
                filename: "IMG_0001.CR2".into(),
                size: 4,
                fast_hash: "blake3:abcd".into(),
                kind: SourceKind::Raw,
                camera: None,
                orientation: None,
                extra: serde_json::Map::new(),
            },
            view: (view, 2),
            stamp: "20261224T000000",
        },
        |_| {},
        |_| {},
        |_| {},
        ImageLoad {
            lens_db: LensDbHandle::start(vec![lens_dir]),
            decode: move |_: &_| {
                Ok(Decoded {
                    pyramid: vignetted_wall(),
                    exif,
                })
            },
            render: move |pyramid: &PreviewPyramid, job: &FrameJob<'_>| {
                let frame = render(pyramid, job);
                let out_of_bounds = frame.out_of_bounds;
                let _ = tx.send(frame);
                Ok(RenderOutcome { out_of_bounds })
            },
            on_render_state: move |e| state_sink.lock().unwrap().push(e),
            on_failed: |e| panic!("{e:?}"),
        },
    )
    .unwrap();
    Fixture {
        _dir: dir,
        sessions,
        frames,
        states,
        _writer: writer,
    }
}

impl Fixture {
    /// The interactive frame, then the settled one.
    fn next_two(&self) -> [Frame; 2] {
        [(); 2].map(|()| self.frames.recv_timeout(WAIT).unwrap())
    }

    fn patch(&self, lens: &serde_json::Value) -> [Frame; 2] {
        let session = self.sessions.get("s1").unwrap();
        session
            .set_params(&json!({ "lens": lens }), None, None)
            .unwrap();
        self.next_two()
    }
}

fn assert_uncorrected(frames: &[Frame]) {
    for f in frames {
        assert!(!f.has_lens && f.corner < 0.2 && f.shift < 1e-9, "{f:?}");
    }
}

// The files in the repo are the pinned release, and every one of them loads (AC-P10-01).
#[test]
fn shipped_database_is_the_pinned_release() {
    let dir = shipped_db();
    let sums = std::fs::read_to_string(dir.join("SHA256SUMS")).unwrap();
    for line in sums.lines() {
        let (want, name) = line.split_once("  ").unwrap();
        let digest = Sha256::digest(std::fs::read(dir.join(name)).unwrap());
        let got: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(got, want, "{name}");
    }
    let xml = std::fs::read_dir(&dir)
        .unwrap()
        .filter(|e| e.as_ref().unwrap().path().extension() == Some("xml".as_ref()))
        .count();
    assert_eq!(xml, sums.lines().count(), "every file is pinned");
    for name in ["ATTRIBUTION.md", "LICENSE.txt"] {
        assert!(dir.join(name).is_file(), "{name}");
    }

    let (db, errors) = LensDb::load(&[dir]);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(db.profiles().len() > 1000 && db.cameras().len() > 800);
}

#[test]
fn opened_image_is_corrected_with_the_shipped_profile() {
    let f = open(shipped_db(), shot());
    let frames = f.next_two();
    assert_eq!([frames[0].level, frames[1].level], [3, 2]);
    for frame in &frames {
        assert!(frame.has_lens && !frame.out_of_bounds, "{frame:?}");
        assert!((frame.corner - 1.0).abs() < 0.02, "N02: {frame:?}");
        assert!(frame.shift > 0.5, "N17: {frame:?}");
    }

    assert_uncorrected(&f.patch(&json!({"enable": false})));
    assert_uncorrected(&f.patch(&json!({"enable": true, "profile_id": "none"})));
    // The user's own choice does not need a match.
    let id = "lf:Canon/Canon EF 24-105mm f/4L IS USM";
    assert!(
        f.patch(&json!({"profile_id": id}))
            .iter()
            .all(|f| f.has_lens)
    );
}

#[test]
fn without_a_database_or_a_match_the_image_opens_uncorrected() {
    let missing = open(PathBuf::from("/nonexistent/lensfun"), shot());
    assert_uncorrected(&missing.next_two());

    let mut unknown = shot();
    unknown.lens_model = Some("Unknown 24mm f/4".into());
    assert_uncorrected(&open(shipped_db(), unknown).next_two());
}

// CHG-0059 / CHG-0060: N17 out_of_bounds from a settled render flows into `dev://render-state`.
#[test]
fn settled_n17_out_of_bounds_flows_to_render_state() {
    let f = open(PathBuf::from("/nonexistent/lensfun"), shot());
    let initial = f.next_two();
    assert!(initial.iter().all(|fr| !fr.out_of_bounds));

    // Rotating 5° with full [0,1] crop samples outside the source image.
    let session = f.sessions.get("s1").unwrap();
    session
        .set_params(
            &json!({ "geometry": { "perspective": { "rotate": 5.0 } } }),
            None,
            None,
        )
        .unwrap();
    let rotated = f.next_two();
    assert!(rotated.iter().all(|fr| fr.out_of_bounds));

    let deadline = std::time::Instant::now() + WAIT;
    while !f.states.lock().unwrap().iter().any(|s| {
        s.version == 1
            && s.state == RenderPhase::Idle
            && s.quality == RenderQuality::Settled
            && s.out_of_bounds
    }) && std::time::Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(5));
    }
    let states = f.states.lock().unwrap();
    // Interactive Idle for version 1 must still keep the previous settled false.
    let inter_idle = states
        .iter()
        .find(|s| {
            s.version == 1
                && s.state == RenderPhase::Idle
                && s.quality == RenderQuality::Interactive
        })
        .expect("interactive idle");
    assert!(!inter_idle.out_of_bounds);
    let settled_idle = states
        .iter()
        .find(|s| {
            s.version == 1 && s.state == RenderPhase::Idle && s.quality == RenderQuality::Settled
        })
        .expect("settled idle");
    assert!(settled_idle.out_of_bounds);
}
