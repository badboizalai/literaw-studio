//! Benchmark + parity driver. One process = one (backend, precision); results are one JSON object per model.
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use anyhow::{Context, Result, anyhow};
use image::{Rgb, RgbImage};
use serde_json::{Value, json};

use crate::{
    AiError,
    backend::{BackendKind, FallbackFactory, FallbackSession, OrtRuntime, Session, load_tract},
    mp::{self, Letterbox},
    schema,
    stats::dist,
    sysinfo,
};

pub struct Config {
    pub models_dir: PathBuf,
    pub ref_dir: PathBuf,
    pub backend: BackendKind,
    pub fp16: bool,
    pub threads: usize,
    pub runs: usize,
    pub warmup: usize,
    pub ort_lib: Option<PathBuf>,
    pub machine: String,
    pub label: String,
    pub overlay_dir: Option<PathBuf>,
    /// `models/models.lock.json`: when set, every ONNX file must match its sha256 (NFR-045) before a session is created.
    pub lock: Option<PathBuf>,
    /// Optional explicit DXGI adapter index (overrides largest-VRAM auto-selection and `SPIKE_DML_DEVICE`).
    pub device: Option<u32>,
}

struct Reference {
    name: String,
    img: RgbImage,
    det_in: Vec<f32>,
    det_reg: Vec<f32>,
    det_cls: Vec<f32>,
    lm_in: Option<Vec<f32>>,
    lm_out: Option<Vec<f32>>,
    sel_in: Vec<f32>,
    sel_out: Vec<f32>,
}

fn read_f32(p: &Path) -> Result<Vec<f32>> {
    let b = fs::read(p).with_context(|| format!("read {}", p.display()))?;
    Ok(b.chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect())
}

fn load_refs(dir: &Path) -> Result<Vec<Reference>> {
    let idx: Vec<String> = serde_json::from_slice(&fs::read(dir.join("index.json"))?)?;
    idx.into_iter()
        .map(|n| {
            let f = |s: &str| dir.join(format!("{n}.{s}"));
            let lm_ok = f("lm_in.f32").exists();
            Ok(Reference {
                img: image::open(f("png"))?.to_rgb8(),
                det_in: read_f32(&f("det_in.f32"))?,
                det_reg: read_f32(&f("det_reg.f32"))?,
                det_cls: read_f32(&f("det_cls.f32"))?,
                lm_in: if lm_ok {
                    Some(read_f32(&f("lm_in.f32"))?)
                } else {
                    None
                },
                lm_out: if lm_ok {
                    Some(read_f32(&f("lm_out.f32"))?)
                } else {
                    None
                },
                sel_in: read_f32(&f("sel_in.f32"))?,
                sel_out: read_f32(&f("sel_out.f32"))?,
                name: n,
            })
        })
        .collect()
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

struct Loaded {
    sess: FallbackSession,
    path: PathBuf,
    effective_kind: BackendKind,
    create_ms: Vec<f64>,
    sha: String,
    nodes_per_provider: BTreeMap<String, u64>,
}

pub fn sha256_file(p: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(fs::read(p).with_context(|| format!("read {}", p.display()))?);
    Ok(d.iter().fold(String::new(), |mut acc, b| {
        let _ = write!(acc, "{b:02x}");
        acc
    }))
}

/// Look up `name` in the lock and compare sha256 (REQ-F03-02, contracts/inference-backend.md: `AiError::Integrity`).
pub fn verify_lock(lock: &Path, name: &str, sha: &str) -> Result<(), AiError> {
    let v: Value =
        serde_json::from_slice(&fs::read(lock).map_err(|e| AiError::Runtime(e.to_string()))?)
            .map_err(|e| AiError::Runtime(e.to_string()))?;
    let expected = v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|m| m["files"].as_array().into_iter().flatten())
        .find(|f| f["name"] == name)
        .and_then(|f| f["sha256"].as_str());
    match expected {
        Some(e) if e == sha => Ok(()),
        Some(e) => Err(AiError::Integrity(format!(
            "{name}: sha256 {sha} != lock {e}"
        ))),
        None => Err(AiError::Integrity(format!("{name}: not listed in lock"))),
    }
}

/// Verifies every file inside `models_dir` (recursing one level for `official/` / `onnx/`)
/// against `models.lock.json` (`verify-lock` subcommand, T-F03-03).
pub fn verify_lock_dir(lock: &Path, models_dir: &Path) -> Result<Vec<(String, String)>, AiError> {
    let v: Value =
        serde_json::from_slice(&fs::read(lock).map_err(|e| AiError::Runtime(e.to_string()))?)
            .map_err(|e| AiError::Runtime(e.to_string()))?;
    let mut expected: BTreeMap<String, String> = BTreeMap::new();
    for m in v["models"].as_array().into_iter().flatten() {
        for f in m["files"].as_array().into_iter().flatten() {
            if let (Some(n), Some(h)) = (f["name"].as_str(), f["sha256"].as_str()) {
                expected.insert(n.to_owned(), h.to_owned());
            }
        }
    }
    let mut files = Vec::new();
    collect_files(models_dir, 2, &mut files)?;
    let mut verified = Vec::new();
    for p in files {
        let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Some(want) = expected.get(name) {
            let got = sha256_file(&p).map_err(|e| AiError::Runtime(e.to_string()))?;
            if &got != want {
                return Err(AiError::Integrity(format!(
                    "{name}: sha256 {got} != lock {want}"
                )));
            }
            verified.push((name.to_owned(), got));
        }
    }
    if verified.is_empty() {
        return Err(AiError::Integrity(format!(
            "no lock-listed model files found in {}",
            models_dir.display()
        )));
    }
    Ok(verified)
}

fn collect_files(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) -> Result<(), AiError> {
    for entry in fs::read_dir(dir).map_err(|e| AiError::Runtime(e.to_string()))? {
        let p = entry.map_err(|e| AiError::Runtime(e.to_string()))?.path();
        if p.is_dir() && depth > 0 {
            collect_files(&p, depth - 1, out)?;
        } else if p.is_file() {
            out.push(p);
        }
    }
    Ok(())
}

fn load_winml_backend(path: &Path) -> Result<Box<dyn Session>, AiError> {
    #[cfg(feature = "winml")]
    {
        let pref = crate::backend::winml::WinMlDevicePref::from_env();
        crate::backend::winml::load_winml(path, pref).map(|(s, _)| s)
    }
    #[cfg(not(feature = "winml"))]
    {
        let _ = path;
        Err(AiError::ProviderUnavailable(
            "built without the `winml` feature (Windows only)".into(),
        ))
    }
}

fn load_model(
    cfg: &Config,
    rt: Option<&Arc<OrtRuntime>>,
    device_id: Option<u32>,
    file: &str,
    shape: [usize; 4],
) -> Result<Loaded> {
    let prec = if cfg.fp16 { "fp16" } else { "fp32" };
    let path = cfg.models_dir.join(format!("{file}.{prec}.onnx"));
    let sha = sha256_file(&path)?;
    if let Some(l) = &cfg.lock {
        verify_lock(l, &format!("{file}.{prec}.onnx"), &sha)?;
    }
    let mut create = Vec::new();
    let mut fallback = None;
    let mut kind = cfg.backend;
    let mut last: Option<Box<dyn Session>> = None;
    for _ in 0..3 {
        drop(last.take()); // release the previous session first
        let t = Instant::now();
        let r = match kind {
            BackendKind::Tract => load_tract(&path, shape),
            BackendKind::WinMl => load_winml_backend(&path),
            k => rt
                .ok_or_else(|| AiError::ProviderUnavailable("no ORT runtime".into()))
                .and_then(|r| r.load(&path, k, cfg.threads, device_id)),
        };
        match r {
            Ok(s) => {
                create.push(ms(t));
                last = Some(s);
            }
            Err(e) if kind == BackendKind::OrtDirectMl => {
                // REQ-F03-06: GPU session creation failed -> CPU EP, flagged.
                fallback = Some(e.to_string());
                kind = BackendKind::OrtCpu;
                let t = Instant::now();
                let s = rt.ok_or_else(|| anyhow!("no ORT runtime"))?.load(
                    &path,
                    kind,
                    cfg.threads,
                    None,
                )?;
                create.push(ms(t));
                last = Some(s);
            }
            #[cfg(feature = "winml")]
            Err(e)
                if kind == BackendKind::WinMl
                    && crate::backend::winml::WinMlDevicePref::from_env().is_gpu() =>
            {
                fallback = Some(e.to_string());
                let t = Instant::now();
                let (s, _) = crate::backend::winml::load_winml(
                    &path,
                    crate::backend::winml::WinMlDevicePref::Cpu,
                )?;
                create.push(ms(t));
                last = Some(s);
            }
            Err(e) => return Err(e.into()),
        }
    }
    let raw_sess = last.ok_or_else(|| anyhow!("no session"))?;
    let fallback_factory: Option<FallbackFactory> = if kind == BackendKind::OrtDirectMl {
        rt.cloned().map(|r| {
            let p = path.clone();
            let threads = cfg.threads;
            Box::new(move || r.load(&p, BackendKind::OrtCpu, threads, None)) as FallbackFactory
        })
    } else {
        None
    };
    Ok(Loaded {
        sess: FallbackSession::new(raw_sess, fallback, fallback_factory),
        path,
        effective_kind: kind,
        create_ms: create,
        sha,
        nodes_per_provider: BTreeMap::new(),
    })
}

fn max_abs(a: &[f32], b: &[f32]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| f64::from((x - y).abs()))
        .fold(0.0, f64::max)
}

struct Timings {
    pre: Vec<f64>,
    infer: Vec<f64>,
    post: Vec<f64>,
    total: Vec<f64>,
}

/// Detector + landmarks on a full image using the Rust pre/post-processing. Returns landmarks in crop space.
fn face_pipeline(
    det: &mut dyn Session,
    lm: &mut dyn Session,
    img: &RgbImage,
    t: &mut Timings,
) -> Result<Option<(Vec<f32>, mp::Roi)>> {
    let t0 = Instant::now();
    let (x, lb): (Vec<f32>, Letterbox) = mp::letterbox(img, mp::DET_SIZE, mp::NORM_DET);
    let pre1 = ms(t0);
    let t1 = Instant::now();
    let o = det.run(&x, [1, mp::DET_SIZE, mp::DET_SIZE, 3])?;
    let inf1 = ms(t1);
    let t2 = Instant::now();
    let dets = mp::decode_detections(&o[0], &o[1], &lb, 0.5);
    let Some(d) = dets.first() else {
        t.pre.push(pre1);
        t.infer.push(inf1);
        t.post.push(ms(t2));
        t.total.push(ms(t0));
        return Ok(None);
    };
    let roi = mp::roi_from_detection(d, img.width() as f32, img.height() as f32, 1.5);
    let post1 = ms(t2);
    let t3 = Instant::now();
    let crop = mp::warp_roi(img, &roi);
    let pre2 = ms(t3);
    let t4 = Instant::now();
    let l = lm.run(&crop, [1, mp::LM_SIZE, mp::LM_SIZE, 3])?;
    let inf2 = ms(t4);
    t.pre.push(pre1 + pre2);
    t.infer.push(inf1 + inf2);
    t.post.push(post1);
    t.total.push(ms(t0));
    Ok(Some((l.into_iter().next().unwrap_or_default(), roi)))
}

const PALETTE: [[u8; 3]; 6] = [
    [0, 0, 0],
    [255, 0, 255],
    [255, 160, 0],
    [0, 255, 0],
    [0, 128, 255],
    [255, 255, 0],
];

fn save_overlay(
    dir: &Path,
    name: &str,
    img: &RgbImage,
    mask: &[u8],
    face: Option<&(Vec<f32>, mp::Roi)>,
) -> Result<()> {
    let mut o = img.clone();
    let (w, h) = (o.width(), o.height());
    for y in 0..h {
        for x in 0..w {
            let c = mask[((y as usize * mp::SEL_SIZE) / h as usize) * mp::SEL_SIZE
                + (x as usize * mp::SEL_SIZE) / w as usize];
            if c != 0 {
                let p = o.get_pixel_mut(x, y);
                for (ch, pal) in p.0.iter_mut().zip(PALETTE[c as usize]) {
                    *ch = u16::midpoint(u16::from(*ch), u16::from(pal)) as u8;
                }
            }
        }
    }
    if let Some((lms, roi)) = face {
        for i in 0..mp::NUM_LANDMARKS {
            let (x, y) = roi.to_image(lms[i * 3], lms[i * 3 + 1]);
            if x >= 1.0 && y >= 1.0 && (x as u32) < w - 1 && (y as u32) < h - 1 {
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    o.put_pixel(x as u32 + dx, y as u32 + dy, Rgb([255, 0, 0]));
                }
            }
        }
    }
    fs::create_dir_all(dir)?;
    o.save(dir.join(format!("{name}.png")))?;
    Ok(())
}

pub fn run(cfg: &Config) -> Result<Vec<Value>> {
    let refs = load_refs(&cfg.ref_dir)?;
    let r0 = refs.first().ok_or_else(|| anyhow!("empty reference set"))?;
    let lm_in0 = r0
        .lm_in
        .as_ref()
        .ok_or_else(|| anyhow!("no face in first reference image"))?;

    let adapters = sysinfo::enumerate_dxgi_adapters();
    let device_override = cfg.device.or_else(|| {
        std::env::var("SPIKE_DML_DEVICE")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
    });
    let prefer_warp = std::env::var_os("SPIKE_DML_WARP").is_some_and(|v| v == "1");
    let selected_adapter = if cfg.backend == BackendKind::WinMl {
        #[cfg(feature = "winml")]
        {
            let pref = crate::backend::winml::WinMlDevicePref::from_env();
            crate::backend::winml::probe()
                .ok()
                .and_then(|rep| {
                    rep.devices
                        .into_iter()
                        .find(|d| d.kind == pref.label())
                        .and_then(|d| d.matched_adapter_index)
                })
                .and_then(|idx| adapters.iter().find(|a| a.index == idx).cloned())
                .or_else(|| sysinfo::select_best_adapter(&adapters, device_override, prefer_warp))
        }
        #[cfg(not(feature = "winml"))]
        {
            sysinfo::select_best_adapter(&adapters, device_override, prefer_warp)
        }
    } else {
        sysinfo::select_best_adapter(&adapters, device_override, prefer_warp)
    };
    let dml_device_id = match cfg.backend {
        BackendKind::OrtDirectMl => selected_adapter.as_ref().map(|a| a.index),
        BackendKind::WinMl => {
            #[cfg(feature = "winml")]
            {
                if crate::backend::winml::WinMlDevicePref::from_env().is_gpu() {
                    selected_adapter.as_ref().map(|a| a.index)
                } else {
                    None
                }
            }
            #[cfg(not(feature = "winml"))]
            {
                None
            }
        }
        _ => None,
    };

    let (rss0_mb, _) = sysinfo::process_ram_mb();
    let vram0_mb = dml_device_id.and_then(sysinfo::query_vram_usage_mb);

    let rt = if matches!(cfg.backend, BackendKind::Tract | BackendKind::WinMl) {
        None
    } else {
        Some(Arc::new(OrtRuntime::init(cfg.ort_lib.as_deref())?))
    };
    let (rss_env_mb, _) = sysinfo::process_ram_mb();

    let mut det = load_model(
        cfg,
        rt.as_ref(),
        dml_device_id,
        "face_detector",
        [1, mp::DET_SIZE, mp::DET_SIZE, 3],
    )?;
    let mut lm = load_model(
        cfg,
        rt.as_ref(),
        dml_device_id,
        "face_landmarks",
        [1, mp::LM_SIZE, mp::LM_SIZE, 3],
    )?;
    let mut sel = load_model(
        cfg,
        rt.as_ref(),
        dml_device_id,
        "selfie_multiclass_256x256",
        [1, mp::SEL_SIZE, mp::SEL_SIZE, 3],
    )?;
    let (rss_loaded_mb, _) = sysinfo::process_ram_mb();
    let vram_loaded_mb = dml_device_id.and_then(sysinfo::query_vram_usage_mb);

    // ---- first_run measured on the very first inference after session creation (before parity/warmup)
    let t_det0 = Instant::now();
    let _ = det
        .sess
        .run(&r0.det_in, [1, mp::DET_SIZE, mp::DET_SIZE, 3])?;
    let det_first = ms(t_det0);

    let t_lm0 = Instant::now();
    let _ = lm.sess.run(lm_in0, [1, mp::LM_SIZE, mp::LM_SIZE, 3])?;
    let lm_first = ms(t_lm0);

    let t_sel0 = Instant::now();
    let _ = sel
        .sess
        .run(&r0.sel_in, [1, mp::SEL_SIZE, mp::SEL_SIZE, 3])?;
    let sel_first = ms(t_sel0);

    let vram_after_first_mb = dml_device_id.and_then(sysinfo::query_vram_usage_mb);

    let mut nonfinite = [0_u32; 3];
    // ---- parity against the TFLite reference tensors (identical input tensors => isolates the runtime)
    let (mut det_max, mut lm_max, mut sel_max) = (0.0_f64, 0.0_f64, 0.0_f64);
    let mut nmes = Vec::new();
    let mut sel_iou_min = [1.0_f32; 6];
    let mut sel_iou_seen = [false; 6];
    for r in &refs {
        match det.sess.run(&r.det_in, [1, mp::DET_SIZE, mp::DET_SIZE, 3]) {
            Ok(o) => {
                det_max = det_max.max(max_abs(&o[0], &r.det_reg).max(max_abs(&o[1], &r.det_cls)));
            }
            Err(AiError::NonFinite) => nonfinite[0] += 1,
            Err(e) => return Err(e.into()),
        }
        if let (Some(i), Some(refo)) = (&r.lm_in, &r.lm_out) {
            match lm.sess.run(i, [1, mp::LM_SIZE, mp::LM_SIZE, 3]) {
                Ok(o) => {
                    lm_max = lm_max.max(max_abs(&o[0], refo));
                    nmes.extend(mp::nme(&o[0], refo).map(f64::from));
                }
                Err(AiError::NonFinite) => nonfinite[1] += 1,
                Err(e) => return Err(e.into()),
            }
        }
        match sel.sess.run(&r.sel_in, [1, mp::SEL_SIZE, mp::SEL_SIZE, 3]) {
            Ok(o) => {
                sel_max = sel_max.max(max_abs(&o[0], &r.sel_out));
                let (a, b) = (
                    mp::argmax_classes(&o[0], 6),
                    mp::argmax_classes(&r.sel_out, 6),
                );
                let iou = mp::iou_per_class(&a, &b, 6);
                for c in 0..6 {
                    let area =
                        b.iter().filter(|&&v| v as usize == c).count() as f32 / b.len() as f32;
                    if area >= 0.01 {
                        sel_iou_seen[c] = true;
                        sel_iou_min[c] = sel_iou_min[c].min(iou[c]);
                    }
                }
            }
            Err(AiError::NonFinite) => nonfinite[2] += 1,
            Err(e) => return Err(e.into()),
        }
    }

    // ---- warm latency on the first reference image (variant "orig")
    let warm = |s: &mut dyn Session, x: &[f32], shape: [usize; 4]| -> Result<Vec<f64>> {
        for _ in 0..cfg.warmup {
            s.run(x, shape)?;
        }
        let mut v = Vec::with_capacity(cfg.runs);
        for _ in 0..cfg.runs {
            let t = Instant::now();
            s.run(x, shape)?;
            v.push(ms(t));
        }
        Ok(v)
    };
    let det_w = warm(
        &mut det.sess,
        &r0.det_in,
        [1, mp::DET_SIZE, mp::DET_SIZE, 3],
    )?;
    let lm_w = warm(&mut lm.sess, lm_in0, [1, mp::LM_SIZE, mp::LM_SIZE, 3])?;
    let sel_w = warm(
        &mut sel.sess,
        &r0.sel_in,
        [1, mp::SEL_SIZE, mp::SEL_SIZE, 3],
    )?;

    // ---- end-to-end face pipeline with the Rust pre/post (pre/infer/post split) + overlays + pipeline NME
    let mut tm = Timings {
        pre: vec![],
        infer: vec![],
        post: vec![],
        total: vec![],
    };
    for _ in 0..cfg.warmup {
        face_pipeline(&mut det.sess, &mut lm.sess, &r0.img, &mut tm)?;
    }
    tm = Timings {
        pre: vec![],
        infer: vec![],
        post: vec![],
        total: vec![],
    };
    for _ in 0..cfg.runs {
        face_pipeline(&mut det.sess, &mut lm.sess, &r0.img, &mut tm)?;
    }
    let mut pipe_nme = Vec::new();
    let mut pipe_by_variant = serde_json::Map::new();
    let mut detected = 0;
    for r in &refs {
        let mut scratch = Timings {
            pre: vec![],
            infer: vec![],
            post: vec![],
            total: vec![],
        };
        let face = face_pipeline(&mut det.sess, &mut lm.sess, &r.img, &mut scratch)?;
        if let (Some((l, _)), Some(refo)) = (&face, &r.lm_out) {
            let v = mp::nme(l, refo).map(f64::from);
            pipe_nme.extend(v);
            pipe_by_variant.insert(r.name.clone(), json!(v));
        }
        detected += usize::from(face.is_some());
        if let Some(dir) = &cfg.overlay_dir {
            let x = mp::stretch(&r.img, mp::SEL_SIZE);
            let o = sel.sess.run(&x, [1, mp::SEL_SIZE, mp::SEL_SIZE, 3])?;
            save_overlay(
                dir,
                &format!("{}-{}", r.name, if cfg.fp16 { "fp16" } else { "fp32" }),
                &r.img,
                &mp::argmax_classes(&o[0], 6),
                face.as_ref(),
            )?;
        }
    }

    let vram_after_warm_mb = dml_device_id.and_then(sysinfo::query_vram_usage_mb);
    let (_, ram_hwm_mb) = sysinfo::process_ram_mb();
    let ram_delta = (ram_hwm_mb - rss0_mb).max(0.0);

    // ---- dedicated profiling pass for exact nodes_per_provider (separate from timed warm loop)
    if let Some(rt_ref) = rt.as_ref() {
        for (loaded, input, shape) in [
            (
                &mut det,
                r0.det_in.as_slice(),
                [1, mp::DET_SIZE, mp::DET_SIZE, 3],
            ),
            (&mut lm, lm_in0.as_slice(), [1, mp::LM_SIZE, mp::LM_SIZE, 3]),
            (
                &mut sel,
                r0.sel_in.as_slice(),
                [1, mp::SEL_SIZE, mp::SEL_SIZE, 3],
            ),
        ] {
            let prof_kind = if loaded.sess.fallback_reason().is_some() {
                BackendKind::OrtCpu
            } else {
                loaded.effective_kind
            };
            let prof_dev = if prof_kind == BackendKind::OrtDirectMl {
                dml_device_id
            } else {
                None
            };
            if let Ok(counts) =
                rt_ref.profile_nodes(&loaded.path, prof_kind, cfg.threads, prof_dev, input, shape)
            {
                loaded.nodes_per_provider = counts;
            }
        }
    }

    let vram_peak_mb = [vram_loaded_mb, vram_after_first_mb, vram_after_warm_mb]
        .into_iter()
        .flatten()
        .fold(None, |acc: Option<f64>, x| {
            Some(acc.map_or(x, |a| a.max(x)))
        });
    let vram_delta_mb = match (vram0_mb, vram_peak_mb) {
        (Some(v0), Some(vp)) => Some(((vp - v0).max(0.0) * 100.0).round() / 100.0),
        _ => None,
    };

    let sys = sysinfo::system_info();
    let (gpu_name, gpu_driver, vram_total_mb, adapter_luid) = match &selected_adapter {
        Some(a) => (
            a.name.clone(),
            a.driver_version.clone(),
            Some(a.dedicated_vram_mb),
            Some(a.luid.clone()),
        ),
        None => ("none (CPU-only)".to_owned(), "n/a".to_owned(), None, None),
    };
    let backend_schema_name = if cfg.backend == BackendKind::OrtDirectMl
        && selected_adapter.as_ref().is_some_and(|a| a.is_software)
    {
        "O1-ort-directml-warp"
    } else {
        cfg.backend.schema_name()
    };

    let mut env_obj = json!({
        "os": sys.os,
        "os_build": sys.os_build,
        "cpu": sys.cpu,
        "ram_gb": sys.ram_gb,
        "gpu": gpu_name,
        "gpu_driver": gpu_driver,
        "ort_crate": "2.0.0-rc.15",
        "ort_runtime": rt.as_ref().map_or("n/a".to_owned(), |r| r.version.clone()),
        "tract": "0.23.11"
    });
    if let Some(m) = env_obj.as_object_mut() {
        if let Some(v) = vram_total_mb {
            m.insert("vram_mb".into(), json!(v));
        }
        if let Some(luid) = adapter_luid {
            m.insert("adapter_luid".into(), json!(luid));
        }
        if cfg.backend == BackendKind::OrtDirectMl {
            m.insert("directml".into(), json!("1.15.4"));
        }
        #[cfg(feature = "winml")]
        if cfg.backend == BackendKind::WinMl {
            let pref = crate::backend::winml::WinMlDevicePref::from_env();
            m.insert(
                "winml".into(),
                json!(crate::backend::winml::env_winml_label(&sys, pref)),
            );
        }
    }

    let prec = if cfg.fp16 { "fp16" } else { "fp32" };
    let pipe_nodes = {
        let mut m = det.nodes_per_provider.clone();
        for (k, v) in &lm.nodes_per_provider {
            *m.entry(k.clone()).or_insert(0) += v;
        }
        m
    };
    let pipe_fallback = det
        .sess
        .fallback_reason()
        .or_else(|| lm.sess.fallback_reason())
        .map(str::to_owned);

    let mk = |model_id: &str,
              l: Option<&Loaded>,
              create: Vec<f64>,
              first: f64,
              w: &[f64],
              parity: Value,
              extra: Value|
     -> Result<Value> {
        let fb_reason = l.map_or_else(
            || pipe_fallback.clone(),
            |x| x.sess.fallback_reason().map(str::to_owned),
        );
        let provider_used = l.map_or_else(|| det.sess.provider(), |x| x.sess.provider());
        let nodes = l.map_or_else(|| &pipe_nodes, |x| &x.nodes_per_provider);
        let mut v = json!({
            "run_id": format!("{}-{}-{}-{}-t{}", cfg.machine, backend_schema_name, prec, model_id, cfg.threads),
            "spec": "SPEC-F03", "label": cfg.label, "machine": cfg.machine, "env": env_obj,
            "backend": backend_schema_name, "provider_used": provider_used,
            "model_id": model_id, "precision": prec,
            "fallback": fb_reason.is_some(), "fallback_reason": fb_reason,
            "error": null,
            "nodes_per_provider": nodes,
            "timing_ms": { "session_create": create, "first_run": first, "warm": dist(w) },
            "mem": { "vram_delta_mb": vram_delta_mb, "ram_delta_mb": ram_delta },
            "parity": parity,
        });
        if let (Some(l), Some(o)) = (l, v.as_object_mut()) {
            o.insert("model_sha256".into(), json!(l.sha));
        }
        // Extra fields stay inside the schema-defined sub-objects (top level is additionalProperties:false).
        for key in ["timing_ms", "mem", "parity"] {
            if let (Some(dst), Some(src)) = (v[key].as_object_mut(), extra[key].as_object()) {
                dst.extend(src.clone());
            }
        }
        if let Err(errs) = schema::validate_result(&v) {
            return Err(anyhow!("schema validation failed for {model_id}: {errs:?}"));
        }
        Ok(v)
    };
    let nme_mean = if nmes.is_empty() {
        0.0
    } else {
        nmes.iter().sum::<f64>() / nmes.len() as f64
    };
    let pn_mean = if pipe_nme.is_empty() {
        0.0
    } else {
        pipe_nme.iter().sum::<f64>() / pipe_nme.len() as f64
    };
    let iou_map: serde_json::Map<String, Value> = (0..6)
        .filter(|&c| sel_iou_seen[c])
        .map(|c| {
            (
                ["bg", "hair", "body_skin", "face_skin", "clothes", "others"][c].to_owned(),
                json!(sel_iou_min[c]),
            )
        })
        .collect();
    let n = refs.len();
    Ok(vec![
        mk(
            "face_detector",
            Some(&det),
            det.create_ms.clone(),
            det_first,
            &det_w,
            json!({"reference":"tflite","images":n,"max_abs":det_max,"nonfinite":nonfinite[0]}),
            json!({}),
        )?,
        mk(
            "face_landmarks",
            Some(&lm),
            lm.create_ms.clone(),
            lm_first,
            &lm_w,
            json!({"reference":"tflite","images":nmes.len(),"nme_iod_mean":nme_mean,"nme_iod_p95":crate::stats::percentile(&nmes,95.0),"max_abs":lm_max,"nonfinite":nonfinite[1]}),
            json!({}),
        )?,
        mk(
            "selfie_multiclass_256",
            Some(&sel),
            sel.create_ms.clone(),
            sel_first,
            &sel_w,
            json!({"reference":"tflite","images":n,"iou_per_class":iou_map,"max_abs":sel_max,"nonfinite":nonfinite[2]}),
            json!({}),
        )?,
        mk(
            "face_pipeline",
            None,
            vec![],
            det_first + lm_first,
            &tm.total,
            json!({"reference":"tflite","images":pipe_nme.len(),"nme_iod_mean":pn_mean,"nme_iod_p95":crate::stats::percentile(&pipe_nme,95.0),"nonfinite":0}),
            json!({
               "timing_ms": {"pre": dist(&tm.pre), "infer": dist(&tm.infer), "post": dist(&tm.post)},
               "mem": {
                   "ram_hwm_mb": ram_hwm_mb,
                   "rss_mb_before_env": rss0_mb,
                   "rss_mb_after_env": rss_env_mb,
                   "rss_mb_after_3_models": rss_loaded_mb,
                   "vram_mb_before": vram0_mb,
                   "vram_mb_after_3_models": vram_loaded_mb,
                   "vram_mb_peak": vram_peak_mb
               },
               "parity": {"detected_images": detected, "pipeline_nme_by_variant": pipe_by_variant}}),
        )?,
    ])
}

/// Runs the standalone O2 WinML probe (`TC-INT-SPKAI-005`): probes all `LearningModelDeviceKind`
/// variants, inspects loaded OS DLLs, and optionally runs a single-model benchmark (selfie_multiclass_256)
/// with parity vs TFLite reference tensors.
#[cfg(feature = "winml")]
pub fn run_winml_probe(
    model_path: Option<&Path>,
    ref_dir: Option<&Path>,
    pref: crate::backend::winml::WinMlDevicePref,
    warmup: usize,
    runs: usize,
) -> Result<Value> {
    let report = crate::backend::winml::probe()?;
    let Some(mpath) = model_path else {
        return Ok(json!({ "probe": report }));
    };
    let (rss0_mb, _) = sysinfo::process_ram_mb();
    let matched_idx = report
        .devices
        .iter()
        .find(|d| d.kind == pref.label())
        .and_then(|d| d.matched_adapter_index);
    let vram_idx = if pref.is_gpu() { matched_idx } else { None };
    let vram0_mb = vram_idx.and_then(sysinfo::query_vram_usage_mb);

    let mut create_ms = Vec::with_capacity(3);
    let mut last_sess: Option<(Box<dyn Session>, crate::backend::winml::WinMlSessionMeta)> = None;
    for _ in 0..3 {
        drop(last_sess.take());
        let t = Instant::now();
        let loaded = crate::backend::winml::load_winml(mpath, pref)?;
        create_ms.push(ms(t));
        last_sess = Some(loaded);
    }
    let (mut sess, meta) = last_sess.ok_or_else(|| anyhow!("no WinML session"))?;
    let vram_loaded_mb = vram_idx.and_then(sysinfo::query_vram_usage_mb);

    let shape = [1, mp::SEL_SIZE, mp::SEL_SIZE, 3];
    let (first_run_ms, warm_ms, parity_val) = if let Some(rdir) = ref_dir {
        let refs = load_refs(rdir)?;
        let r0 = refs.first().ok_or_else(|| anyhow!("empty reference set"))?;
        let t0 = Instant::now();
        let _ = sess.run(&r0.sel_in, shape)?;
        let first = ms(t0);

        let mut max_diff = 0.0_f64;
        let mut nonfinite = 0_u32;
        let mut iou_min = [1.0_f32; 6];
        let mut iou_seen = [false; 6];
        for r in &refs {
            match sess.run(&r.sel_in, shape) {
                Ok(o) => {
                    max_diff = max_diff.max(max_abs(&o[0], &r.sel_out));
                    let (a, b) = (
                        mp::argmax_classes(&o[0], 6),
                        mp::argmax_classes(&r.sel_out, 6),
                    );
                    let iou = mp::iou_per_class(&a, &b, 6);
                    for c in 0..6 {
                        let area =
                            b.iter().filter(|&&v| v as usize == c).count() as f32 / b.len() as f32;
                        if area >= 0.01 {
                            iou_seen[c] = true;
                            iou_min[c] = iou_min[c].min(iou[c]);
                        }
                    }
                }
                Err(AiError::NonFinite) => nonfinite += 1,
                Err(e) => return Err(e.into()),
            }
        }
        for _ in 0..warmup {
            let _ = sess.run(&r0.sel_in, shape)?;
        }
        let mut w = Vec::with_capacity(runs);
        for _ in 0..runs {
            let t = Instant::now();
            let _ = sess.run(&r0.sel_in, shape)?;
            w.push(ms(t));
        }
        let iou_map: serde_json::Map<String, Value> = (0..6)
            .filter(|&c| iou_seen[c])
            .map(|c| {
                (
                    ["bg", "hair", "body_skin", "face_skin", "clothes", "others"][c].to_owned(),
                    json!(iou_min[c]),
                )
            })
            .collect();
        (
            first,
            w,
            json!({
                "reference": "tflite",
                "images": refs.len(),
                "iou_per_class": iou_map,
                "max_abs": max_diff,
                "nonfinite": nonfinite,
            }),
        )
    } else {
        let dummy = vec![0.5_f32; mp::SEL_SIZE * mp::SEL_SIZE * 3];
        let t0 = Instant::now();
        let _ = sess.run(&dummy, shape)?;
        let first = ms(t0);
        for _ in 0..warmup {
            let _ = sess.run(&dummy, shape)?;
        }
        let mut w = Vec::with_capacity(runs);
        for _ in 0..runs {
            let t = Instant::now();
            let _ = sess.run(&dummy, shape)?;
            w.push(ms(t));
        }
        (first, w, json!({ "reference": "none", "nonfinite": 0 }))
    };

    let vram_after_mb = vram_idx.and_then(sysinfo::query_vram_usage_mb);
    let (_, ram_hwm_mb) = sysinfo::process_ram_mb();
    let ram_delta_mb = (ram_hwm_mb - rss0_mb).max(0.0);
    let vram_peak_mb = [vram_loaded_mb, vram_after_mb]
        .into_iter()
        .flatten()
        .fold(None, |acc: Option<f64>, x| {
            Some(acc.map_or(x, |a| a.max(x)))
        });
    let vram_delta_mb = match (vram0_mb, vram_peak_mb) {
        (Some(v0), Some(vp)) => Some(((vp - v0).max(0.0) * 100.0).round() / 100.0),
        _ => None,
    };

    Ok(json!({
        "probe": report,
        "selfie_run": {
            "model_file": mpath.file_name().and_then(|s| s.to_str()).unwrap_or("unknown"),
            "device_kind": meta.device_kind.label(),
            "provider_used": meta.provider_label,
            "adapter_luid": meta.adapter_luid,
            "matched_adapter": meta.matched_adapter,
            "loaded_modules_after_session": meta.loaded_modules,
            "timing_ms": {
                "session_create": create_ms,
                "first_run": first_run_ms,
                "warm": dist(&warm_ms),
            },
            "mem": {
                "vram_delta_mb": vram_delta_mb,
                "ram_delta_mb": ram_delta_mb,
            },
            "parity": parity_val,
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_lock_dir_accepts_matching_and_rejects_tampered() {
        let base = std::env::temp_dir().join(format!("spike_lock_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let sample = base.join("demo.fp32.onnx");
        fs::write(&sample, b"hello-onnx-bytes").unwrap();
        let sha = sha256_file(&sample).unwrap();

        let lock = base.join("models.lock.json");
        fs::write(
            &lock,
            serde_json::to_vec(&json!({
                "models": [{
                    "id": "demo",
                    "files": [{"name": "demo.fp32.onnx", "sha256": sha}]
                }]
            }))
            .unwrap(),
        )
        .unwrap();

        let ok = verify_lock_dir(&lock, &base).unwrap();
        assert_eq!(ok.len(), 1);
        assert_eq!(ok[0].0, "demo.fp32.onnx");

        fs::write(&sample, b"tampered-bytes").unwrap();
        assert!(matches!(
            verify_lock_dir(&lock, &base),
            Err(AiError::Integrity(_))
        ));
        let _ = fs::remove_dir_all(&base);
    }
}
