//! SPEC-M05 T-M05-09 (REQ-M05-16, AC-M05-11): generating 20 M05 masks emits 0 network bytes
//! through a local proxy, logs no coordinates/color stats/full paths at `trace` level, and keeps
//! image/mask/PII payloads out of a simulated crash/diagnostics bundle.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

use std::{
    ffi::OsStr,
    fs,
    io::{self, Read},
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, SystemTime},
};

use literaw_ai::{
    cache::AiResultCache,
    face::{
        Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, Face, FaceError, FaceId,
        FaceQuality, FaceSet, FaceTimings, Keypoints6, PointN, Pose, RectN,
    },
    parsing::{ParseError, PersonSegmenter, SEGMENTER_INPUT_SIZE, SelfieSegmenter},
    runtime::{Precision, ProviderClass},
};
use literaw_app::{
    commands::diagnostics::create_bundle,
    ipc::{
        jobs::{JobEvent, JobEventSink, JobRegistry},
        mask_ai::{MaskAiOptions, MaskAiResult, MaskAiTask, SceneSegInput, generate_scene_mask},
        version::SessionRegistry,
    },
    session::open::{OpenRequest, open_session},
};
use literaw_core::{graph::Roi, params::SourceKind, settings::Settings};
use literaw_io::sidecar::{SidecarWriter, SourceInfo, load, sidecar_path};
use literaw_telemetry::{
    bundle::BundleInput,
    crash::CrashLedger,
    init::{LogOptions, build_subscriber},
    panic::{PanicContext, SystemSummary, install_panic_hook},
    redact::{PathField, Redactor},
    writer::SystemClock,
};
use tokio_util::sync::CancellationToken;

const FLOW_DIR: &str = "LITERAW_SEG_PRIVACY_DIR";
const CONTROL: &str = "LITERAW_SEG_PRIVACY_CONTROL";
const USER: &str = "minhnguyen";

const W: u32 = 64;
const H: u32 = 64;
const SPACE: AnalysisSpace = AnalysisSpace {
    width_px_full: W,
    height_px_full: H,
    orientation: 1,
    lens_profile_hash: [0; 32],
};

/// Distinctive PII, path segments, sentinel face coordinates, and forbidden color/mask keywords.
const FORBIDDEN_PII: &[&str] = &[
    USER,
    "Hạnh",
    "Cưới_KháchHàng",
    "Chị_Lan_01.ARW",
    "lan@example.com",
];

const FORBIDDEN_SEG_LEAKS: &[&str] = &[
    // Sentinel coordinates from `sentinel_face()` — must never appear in trace logs or bundle.
    "0.4173",
    "0.3829",
    "0.2641",
    "0.3197",
    "0.4819",
    "0.4367",
    // Coordinate / color-stat / tensor / raw-mask markers.
    "face_bbox",
    "keypoints",
    "landmarks",
    "oklab",
    "gmm_mean",
    "rgb8",
    "LRMK",
];

fn redactor() -> Redactor {
    Redactor::new([11; 16], Some(USER.into()))
}

struct SkyScene(u8);

impl AnalysisSource for SkyScene {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
        let mut rgb8 = vec![0u8; (W * H * 3) as usize];
        for y in 0..H {
            for x in 0..W {
                let idx = ((y * W + x) * 3) as usize;
                if y < H / 2 {
                    rgb8[idx] = 85;
                    rgb8[idx + 1] = 155;
                    rgb8[idx + 2] = 240;
                } else {
                    let tex = ((x.wrapping_mul(17) ^ y.wrapping_mul(31)) % 35) as u8;
                    rgb8[idx] = 45 + tex;
                    rgb8[idx + 1] = 75 + tex;
                    rgb8[idx + 2] = 35 + tex / 2;
                }
            }
        }
        Ok(AnalysisImage {
            w: W,
            h: H,
            rgb8,
            space: SPACE,
            exposure_gain: 1.0,
            ctx_hash: [self.0; 32],
        })
    }

    fn sample_affine(
        &self,
        _: &Affine2,
        w: u32,
        h: u32,
        _: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        Ok(vec![128; (w * h * 3) as usize])
    }
}

struct ProductScene(u8);

impl AnalysisSource for ProductScene {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
        let mut rgb8 = vec![118u8; (W * H * 3) as usize];
        for y in (H / 4)..(3 * H / 4) {
            for x in (W / 4)..(3 * W / 4) {
                let idx = ((y * W + x) * 3) as usize;
                let hi = u8::from((x + y) % 2 == 0) * 76;
                rgb8[idx] = 172 + hi;
                rgb8[idx + 1] = 44;
                rgb8[idx + 2] = 34;
            }
        }
        Ok(AnalysisImage {
            w: W,
            h: H,
            rgb8,
            space: SPACE,
            exposure_gain: 1.0,
            ctx_hash: [self.0; 32],
        })
    }

    fn sample_affine(
        &self,
        _: &Affine2,
        w: u32,
        h: u32,
        _: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        Ok(vec![128; (w * h * 3) as usize])
    }
}

struct LocalPersonSegmenter;

impl PersonSegmenter for LocalPersonSegmenter {
    fn model_id(&self) -> &'static str {
        SelfieSegmenter::MODEL_ID
    }

    fn infer(
        &self,
        _: &[u8],
        _: u32,
        _: u32,
        _: &CancellationToken,
    ) -> Result<Vec<f32>, ParseError> {
        let n = SEGMENTER_INPUT_SIZE as usize;
        let mut out = vec![0.0f32; n * n];
        for y in (n / 4)..(3 * n / 4) {
            for x in (n / 4)..(3 * n / 4) {
                out[y * n + x] = 0.92;
            }
        }
        Ok(out)
    }
}

struct Sink(mpsc::Sender<JobEvent>);

impl JobEventSink for Sink {
    fn emit(&self, event: JobEvent) {
        let _ = self.0.send(event);
    }
}

fn empty_faces() -> Arc<FaceSet> {
    Arc::new(FaceSet {
        faces: Vec::new(),
        space: SPACE,
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        models: Vec::new(),
        timings_ms: FaceTimings::default(),
        rejected_count: 0,
        impl_version: 1,
    })
}

fn sentinel_face() -> Arc<FaceSet> {
    Arc::new(FaceSet {
        faces: vec![Face {
            face_id: FaceId(1),
            bbox: RectN {
                x: 0.4173,
                y: 0.3829,
                w: 0.2641,
                h: 0.3197,
            },
            score: 0.99,
            presence: None,
            keypoints: Keypoints6(
                [PointN {
                    x: 0.4819,
                    y: 0.4367,
                }; 6],
            ),
            landmarks: None,
            iod_px: 13.7,
            face_w_px: 16.9,
            face_h_px: 20.5,
            pose: Pose {
                roll_deg: 3.5,
                yaw_deg: -2.0,
                pitch_deg: 1.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 0,
        }],
        space: SPACE,
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        models: Vec::new(),
        timings_ms: FaceTimings::default(),
        rejected_count: 0,
        impl_version: 1,
    })
}

fn wait_done(rx: &mpsc::Receiver<JobEvent>) {
    loop {
        let ev = rx.recv_timeout(Duration::from_secs(15)).unwrap();
        match ev {
            JobEvent::Done(_) => return,
            JobEvent::Failed(f) => panic!("unexpected job failure: {f:?}"),
            JobEvent::Cancelled(c) => panic!("unexpected job cancellation: {c:?}"),
            JobEvent::Progress(_) | JobEvent::QueueChanged(_) | JobEvent::Paused(_) => {}
        }
    }
}

type SegCase = (
    MaskAiTask,
    MaskAiOptions,
    Arc<dyn AnalysisSource>,
    Option<Arc<FaceSet>>,
    Option<(Arc<dyn PersonSegmenter>, String)>,
);

/// Runs 20 M05 mask generations under `trace` logging + local `AiResultCache`, then writes a
/// simulated crash/diagnostics bundle under `root`.
fn run_seg_privacy_flow(root: &Path) {
    let logs = root.join("logs");
    let crash = root.join("crash");
    let out = root.join("out");
    let ai_cache_dir = root.join("ai_cache");
    let photo_dir = root
        .join("Users")
        .join("Hạnh")
        .join("Pictures")
        .join("Cưới_KháchHàng");
    fs::create_dir_all(&out).unwrap();
    fs::create_dir_all(&photo_dir).unwrap();
    let image = photo_dir.join("Chị_Lan_01.ARW");
    fs::write(&image, b"stub").unwrap();

    let ledger = CrashLedger::new(crash.clone());
    ledger.record_start(SystemTime::now()).unwrap();

    // Use `set_global_default` so background job worker threads also emit `trace` events here.
    let (subscriber, log_handle) = build_subscriber(LogOptions {
        logs_dir: logs.clone(),
        directive: Some("trace".into()),
        console: false,
        clock: Arc::new(SystemClock),
        redactor: redactor(),
    })
    .unwrap();
    tracing::subscriber::set_global_default(subscriber).unwrap();

    let cache = Arc::new(
        AiResultCache::open(
            ai_cache_dir.join("blobs"),
            ai_cache_dir.join("index.db"),
            8_000_000,
        )
        .unwrap(),
    );
    let writer = Arc::new(SidecarWriter::start());
    let sessions = SessionRegistry::default();
    open_session(
        &sessions,
        &writer,
        OpenRequest {
            session_id: "seg-priv-s1".to_owned(),
            image_id: "seg-priv-img1".to_owned(),
            image: &image,
            source: SourceInfo {
                filename: "Chị_Lan_01.ARW".to_owned(),
                size: 4,
                fast_hash: "blake3:segpriv".to_owned(),
                kind: SourceKind::Raw,
                camera: None,
                orientation: None,
                extra: serde_json::Map::new(),
            },
            view: (
                Roi {
                    x: 0,
                    y: 0,
                    w: W,
                    h: H,
                },
                1,
            ),
            stamp: "20270102T000000",
        },
        |_| {},
        |_| {},
        |_| {},
    )
    .unwrap();
    let session = sessions.get("seg-priv-s1").unwrap();
    tracing::info!(file = %PathField(&image), "seg_privacy_session_open");
    let segmenter: Arc<dyn PersonSegmenter> = Arc::new(LocalPersonSegmenter);

    let (tx, rx) = mpsc::channel();
    let jobs = JobRegistry::with_sink(Arc::new(Sink(tx)));

    // Generate 20 distinct M05 masks covering all tasks:
    // 5 sky + 5 person + 5 subject (portrait) + 3 subject (classic saliency) + 2 background.
    for i in 0u8..20 {
        let seed = i.wrapping_add(1);
        let (task, options, source, faces, seg): SegCase = match i {
            0..=4 => (
                MaskAiTask::Sky,
                MaskAiOptions::default(),
                Arc::new(SkyScene(seed)),
                None,
                None,
            ),
            5..=9 => (
                MaskAiTask::Person,
                MaskAiOptions {
                    classes: Some(vec!["person".to_owned()]),
                    face_ref: None,
                },
                Arc::new(ProductScene(seed)),
                Some(sentinel_face()),
                Some((segmenter.clone(), "1.0.0".to_owned())),
            ),
            10..=14 => (
                MaskAiTask::Subject,
                MaskAiOptions::default(),
                Arc::new(ProductScene(seed)),
                Some(sentinel_face()),
                Some((segmenter.clone(), "1.0.0".to_owned())),
            ),
            15..=17 => (
                MaskAiTask::Subject,
                MaskAiOptions::default(),
                Arc::new(ProductScene(seed)),
                Some(empty_faces()),
                None,
            ),
            _ => (
                MaskAiTask::Background,
                MaskAiOptions::default(),
                Arc::new(ProductScene(seed)),
                Some(sentinel_face()),
                Some((segmenter.clone(), "1.0.0".to_owned())),
            ),
        };

        let res = generate_scene_mask(
            session.clone(),
            &jobs,
            task,
            &options,
            SceneSegInput {
                source,
                faces,
                segmenter: seg,
                cache: cache.clone(),
                ctx_hash: Some([seed; 32]),
            },
        )
        .unwrap();
        if matches!(res, MaskAiResult::Job(_)) {
            wait_done(&rx);
        }
    }

    writer.flush(&image, Duration::from_secs(5)).unwrap();
    let doc = load(&sidecar_path(&image), "blake3:segpriv", 4)
        .unwrap()
        .unwrap()
        .doc;
    assert_eq!(doc.params.masks.len(), 20, "expected 20 M05 masks saved");
    tracing::trace!(masks = 20usize, "seg_privacy_batch_done");

    // Flush trace logs before simulating a crash and creating the diagnostics bundle.
    drop(log_handle);

    install_panic_hook(PanicContext {
        crash_dir: crash.clone(),
        system: SystemSummary {
            app_version: "0.1.0".into(),
            build: "test".into(),
            api_version: "1".into(),
            safe_mode: false,
            os: "Windows 11".into(),
            cpu: "cpu".into(),
            ram_bucket_gb: 16,
            gpu: None,
            gpu_driver: Some("31.0.15.5222".into()),
            backend: None,
            locale: "vi-VN".into(),
        },
        redactor: redactor(),
        recent_log: Arc::new(|| {
            vec![format!(
                "seg panic near /home/{USER}/Cưới_KháchHàng/Chị_Lan_01.ARW"
            )]
        }),
    });
    let joined = std::thread::spawn(|| {
        panic!(r"simulated seg crash D:\Cưới_KháchHàng\Chị_Lan_01.ARW lan@example.com")
    })
    .join();
    assert!(joined.is_err());

    create_bundle(
        &BundleInput {
            logs_dir: logs,
            crash_dir: crash,
            app_version: "0.1.0".into(),
            system: serde_json::json!({ "gpu_driver": "31.0.15.5222" }),
            settings: serde_json::json!({
                "paths": { "cache_dir": ai_cache_dir.display().to_string() },
            }),
            redactor: redactor(),
            include_minidump: false,
        },
        out.to_str().unwrap(),
    )
    .unwrap();
    ledger.record_clean_exit().unwrap();
}

/// Runs only as the child process of `tc_int_seg_006_*`; a no-op when invoked directly.
#[test]
fn seg_privacy_child() {
    if std::env::var_os(CONTROL).is_some() {
        let _ = reqwest::blocking::get("http://literaw.invalid/");
    } else if let Some(dir) = std::env::var_os(FLOW_DIR) {
        run_seg_privacy_flow(Path::new(&dir));
    }
}

/// Spawns this test binary with all proxy env vars pointed at a local TCP listener and returns
/// `(accepted_connections, total_bytes_received)`.
fn network_activity_during_child(key: &str, value: &OsStr) -> (usize, usize) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = format!("http://{}", listener.local_addr().unwrap());
    let connections = Arc::new(AtomicUsize::new(0));
    let bytes = Arc::new(AtomicUsize::new(0));
    let seen_conn = Arc::clone(&connections);
    let seen_bytes = Arc::clone(&bytes);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            seen_conn.fetch_add(1, Ordering::SeqCst);
            let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
            let mut buf = [0u8; 4096];
            if let Ok(n) = stream.read(&mut buf) {
                seen_bytes.fetch_add(n, Ordering::SeqCst);
            }
        }
    });

    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "seg_privacy_child"])
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .env(key, value);
    for var in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        cmd.env(var, &proxy).env(var.to_lowercase(), &proxy);
    }
    let output = cmd.output().unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    std::thread::sleep(Duration::from_millis(200));
    (
        connections.load(Ordering::SeqCst),
        bytes.load(Ordering::SeqCst),
    )
}

fn collect_diagnostics_artefacts(dir: &Path, found: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_diagnostics_artefacts(&path, found);
        } else if path.extension() == Some(OsStr::new("zip")) {
            let mut zip = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
            for i in 0..zip.len() {
                let mut file = zip.by_index(i).unwrap();
                let mut text = String::new();
                file.read_to_string(&mut text).unwrap();
                let entry_name = file.name().unwrap().into_owned();
                for banned_ext in [".lrmk", ".arw", ".raw", ".png", "ai_cache"] {
                    assert!(
                        !entry_name.to_ascii_lowercase().contains(banned_ext),
                        "crash bundle must not include raw image/mask/cache entry: {entry_name}"
                    );
                }
                found.push((format!("zip!{entry_name}"), text));
            }
        } else {
            let name = path.display().to_string();
            found.push((name, fs::read_to_string(&path).unwrap()));
        }
    }
}

fn pii_scan(dir: &Path) -> Option<(Option<i32>, String)> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/ci/pii-scan.ps1");
    for shell in ["pwsh", "powershell.exe"] {
        let native = |p: &Path| -> PathBuf {
            if cfg!(windows) || shell == "pwsh" {
                return p.to_owned();
            }
            let out = Command::new("wslpath").arg("-w").arg(p).output().unwrap();
            PathBuf::from(String::from_utf8(out.stdout).unwrap().trim())
        };
        match Command::new(shell).arg("-Help").output() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            other => other.unwrap(),
        };
        let out = Command::new(shell)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(native(&script))
            .arg("-Path")
            .arg(native(dir))
            .args(["-UserName", USER])
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        return Some((out.status.code(), log));
    }
    eprintln!("no PowerShell: pii-scan.ps1 not run");
    None
}

// TC-INT-SEG-006
#[test]
fn tc_int_seg_006_twenty_m05_masks_zero_network_and_clean_trace_and_bundle() {
    // 1. Proxy canary must detect a real outbound HTTP request.
    let (canary_conns, canary_bytes) = network_activity_during_child(CONTROL, OsStr::new("1"));
    assert!(
        canary_conns > 0 && canary_bytes > 0,
        "proxy canary is blind: conns={canary_conns}, bytes={canary_bytes}"
    );

    // 2. Generate 20 M05 masks under `trace` logging + simulated crash bundle -> 0 network bytes.
    let dir = tempfile::tempdir().unwrap();
    let (conns, bytes) = network_activity_during_child(FLOW_DIR, dir.path().as_os_str());
    assert_eq!(conns, 0, "M05 mask generation opened {conns} connections");
    assert_eq!(bytes, 0, "M05 mask generation sent {bytes} network bytes");

    // 3. Verify local AiResultCache stored LRMK blobs locally on disk.
    let blobs_dir = dir.path().join("ai_cache").join("blobs");
    let blob_count = fs::read_dir(&blobs_dir)
        .unwrap()
        .filter_map(Result::ok)
        .count();
    assert!(
        blob_count > 0,
        "expected local AiResultCache blobs under {}",
        blobs_dir.display()
    );

    // 4. Scan trace logs, crash ledger/panic JSON, and simulated diagnostics zip bundle.
    let mut found = Vec::new();
    for sub in ["logs", "crash", "out"] {
        collect_diagnostics_artefacts(&dir.path().join(sub), &mut found);
    }
    for required in [
        "logs",
        "ledger.json",
        "-panic.json",
        "zip!manifest.json",
        "zip!logs/",
    ] {
        assert!(
            found.iter().any(|(name, _)| name.contains(required)),
            "missing expected diagnostics artefact {required}"
        );
    }

    let root_str = dir.path().to_str().unwrap();
    for (name, text) in &found {
        assert!(!text.is_empty(), "empty artefact {name}");
        assert!(
            !text.contains(root_str),
            "full temp root path leaked in {name}: {text}"
        );
        for pii in FORBIDDEN_PII {
            assert!(!text.contains(pii), "PII `{pii}` leaked in {name}: {text}");
        }
        for leak in FORBIDDEN_SEG_LEAKS {
            assert!(
                !text.contains(leak),
                "M05 coordinate/color/mask leak `{leak}` in {name}: {text}"
            );
        }
    }

    if let Some((code, log)) = pii_scan(&dir.path().join("out")) {
        assert_eq!(code, Some(0), "pii-scan failed on bundle: {log}");
    }
    eprintln!(
        "TC-INT-SEG-006: 20 M05 masks -> 0 connections, 0 network bytes, {} local cache blobs, {} artefacts clean",
        blob_count,
        found.len()
    );
}

// TC-INT-SEG-006
#[test]
fn tc_int_seg_006_core_seg_has_no_network_deps_and_telemetry_off_by_default() {
    let privacy = serde_json::to_value(Settings::default()).unwrap()["privacy"].clone();
    for consent in ["crash_reports", "telemetry"] {
        assert_ne!(privacy[consent], true, "{consent} must be off by default");
    }

    let out = Command::new(env!("CARGO"))
        .args(["tree", "--locked", "-p", "literaw-core"])
        .args(["-e", "normal", "--prefix", "none"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let tree = String::from_utf8(out.stdout).unwrap();
    for line in tree.lines() {
        let krate = line.split(' ').next().unwrap_or_default();
        for banned in [
            "reqwest",
            "hyper",
            "ureq",
            "curl",
            "sentry",
            "posthog",
            "opentelemetry",
        ] {
            assert!(
                !krate.starts_with(banned),
                "literaw-core must not depend on network crate {krate}"
            );
        }
    }
}
