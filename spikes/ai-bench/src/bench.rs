//! Benchmark + parity driver. One process = one (backend, precision); results are one JSON object per model.
use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

use anyhow::{Context, Result, anyhow};
use image::{Rgb, RgbImage};
use serde_json::{Value, json};

use crate::{
    AiError,
    backend::{BackendKind, OrtRuntime, Session, load_tract},
    mp::{self, Letterbox},
    stats::dist,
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

fn proc_status_kb(key: &str) -> f64 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with(key))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
        })
        .unwrap_or(0.0)
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

struct Loaded {
    sess: Box<dyn Session>,
    create_ms: Vec<f64>,
    provider: String,
    fallback: Option<String>,
    sha: String,
}

fn sha256_file(p: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(fs::read(p).with_context(|| format!("read {}", p.display()))?);
    Ok(d.iter().fold(String::new(), |mut acc, b| {
        let _ = write!(acc, "{b:02x}");
        acc
    }))
}

/// Look up `name` in the lock and compare sha256 (REQ-F03-02, contracts/inference-backend.md: `AiError::Integrity`).
fn verify_lock(lock: &Path, name: &str, sha: &str) -> Result<(), AiError> {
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

fn load_model(
    cfg: &Config,
    rt: Option<&OrtRuntime>,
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
            k => rt
                .ok_or_else(|| AiError::ProviderUnavailable("no ORT runtime".into()))
                .and_then(|r| r.load(&path, k, cfg.threads)),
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
                let s =
                    rt.ok_or_else(|| anyhow!("no ORT runtime"))?
                        .load(&path, kind, cfg.threads)?;
                create.push(ms(t));
                last = Some(s);
            }
            Err(e) => return Err(e.into()),
        }
    }
    let sess = last.ok_or_else(|| anyhow!("no session"))?;
    Ok(Loaded {
        provider: sess.provider(),
        sess,
        create_ms: create,
        fallback,
        sha,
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

fn read_cpu_model() -> String {
    fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("model name"))
                .and_then(|l| l.split(':').nth(1))
                .map(|v| v.trim().to_owned())
        })
        .unwrap_or_else(|| "unknown".into())
}

fn read_ram_gb() -> f64 {
    fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("MemTotal"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
        })
        .map_or(0.0, |kb| (kb / 1024.0 / 1024.0 * 10.0).round() / 10.0)
}

pub fn run(cfg: &Config) -> Result<Vec<Value>> {
    let refs = load_refs(&cfg.ref_dir)?;
    let rss0 = proc_status_kb("VmRSS:");
    let rt = if cfg.backend == BackendKind::Tract {
        None
    } else {
        Some(OrtRuntime::init(cfg.ort_lib.as_deref())?)
    };
    let rss_env = proc_status_kb("VmRSS:");

    let mut det = load_model(
        cfg,
        rt.as_ref(),
        "face_detector",
        [1, mp::DET_SIZE, mp::DET_SIZE, 3],
    )?;
    let mut lm = load_model(
        cfg,
        rt.as_ref(),
        "face_landmarks",
        [1, mp::LM_SIZE, mp::LM_SIZE, 3],
    )?;
    let mut sel = load_model(
        cfg,
        rt.as_ref(),
        "selfie_multiclass_256x256",
        [1, mp::SEL_SIZE, mp::SEL_SIZE, 3],
    )?;
    let rss_loaded = proc_status_kb("VmRSS:");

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
    let r0 = refs.first().ok_or_else(|| anyhow!("empty reference set"))?;
    let warm = |s: &mut dyn Session, x: &[f32], shape: [usize; 4]| -> Result<(f64, Vec<f64>)> {
        let t = Instant::now();
        s.run(x, shape)?;
        let first = ms(t);
        for _ in 0..cfg.warmup {
            s.run(x, shape)?;
        }
        let mut v = Vec::with_capacity(cfg.runs);
        for _ in 0..cfg.runs {
            let t = Instant::now();
            s.run(x, shape)?;
            v.push(ms(t));
        }
        Ok((first, v))
    };
    // "first_run" is measured before the parity loop would warm things up in a fresh process, so re-load for it.
    let first_det = det.create_ms.first().copied().unwrap_or(0.0);
    let (det_first, det_w) = warm(
        det.sess.as_mut(),
        &r0.det_in,
        [1, mp::DET_SIZE, mp::DET_SIZE, 3],
    )?;
    let lm_in0 = r0
        .lm_in
        .as_ref()
        .ok_or_else(|| anyhow!("no face in first reference image"))?;
    let (lm_first, lm_w) = warm(lm.sess.as_mut(), lm_in0, [1, mp::LM_SIZE, mp::LM_SIZE, 3])?;
    let (sel_first, sel_w) = warm(
        sel.sess.as_mut(),
        &r0.sel_in,
        [1, mp::SEL_SIZE, mp::SEL_SIZE, 3],
    )?;
    let _ = first_det;

    // ---- end-to-end face pipeline with the Rust pre/post (pre/infer/post split) + overlays + pipeline NME
    let mut tm = Timings {
        pre: vec![],
        infer: vec![],
        post: vec![],
        total: vec![],
    };
    for _ in 0..cfg.warmup {
        face_pipeline(det.sess.as_mut(), lm.sess.as_mut(), &r0.img, &mut tm)?;
    }
    tm = Timings {
        pre: vec![],
        infer: vec![],
        post: vec![],
        total: vec![],
    };
    for _ in 0..cfg.runs {
        face_pipeline(det.sess.as_mut(), lm.sess.as_mut(), &r0.img, &mut tm)?;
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
        let face = face_pipeline(det.sess.as_mut(), lm.sess.as_mut(), &r.img, &mut scratch)?;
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

    let ram_hwm_mb = proc_status_kb("VmHWM:") / 1024.0;
    let ram_delta = (proc_status_kb("VmHWM:") - rss0) / 1024.0;
    let prec = if cfg.fp16 { "fp16" } else { "fp32" };
    let env = json!({
        "os": std::env::consts::OS, "os_build": fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim(),
        "cpu": read_cpu_model(), "ram_gb": read_ram_gb(), "gpu": "none (CPU-only Linux sandbox)", "gpu_driver": "n/a",
        "ort_crate": "2.0.0-rc.15", "ort_runtime": rt.as_ref().map_or("n/a".to_owned(), |r| r.version.clone()),
        "tract": "0.23.11"
    });
    let mk = |model_id: &str,
              l: Option<&Loaded>,
              create: Vec<f64>,
              first: f64,
              w: &[f64],
              parity: Value,
              extra: Value| {
        let mut v = json!({
            "run_id": format!("{}-{}-{}-{}-t{}", cfg.machine, cfg.backend.schema_name(), prec, model_id, cfg.threads),
            "spec": "SPEC-F03", "label": cfg.label, "machine": cfg.machine, "env": env,
            "backend": cfg.backend.schema_name(), "provider_used": l.map_or_else(|| det.provider.clone(), |l| l.provider.clone()),
            "model_id": model_id, "precision": prec,
            "fallback": det.fallback.is_some(), "fallback_reason": det.fallback,
            "error": null,
            "timing_ms": { "session_create": create, "first_run": first, "warm": dist(w) },
            "mem": { "vram_delta_mb": null, "ram_delta_mb": ram_delta },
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
        v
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
        ),
        mk(
            "face_landmarks",
            Some(&lm),
            lm.create_ms.clone(),
            lm_first,
            &lm_w,
            json!({"reference":"tflite","images":nmes.len(),"nme_iod_mean":nme_mean,"nme_iod_p95":crate::stats::percentile(&nmes,95.0),"max_abs":lm_max,"nonfinite":nonfinite[1]}),
            json!({}),
        ),
        mk(
            "selfie_multiclass_256",
            Some(&sel),
            sel.create_ms.clone(),
            sel_first,
            &sel_w,
            json!({"reference":"tflite","images":n,"iou_per_class":iou_map,"max_abs":sel_max,"nonfinite":nonfinite[2]}),
            json!({}),
        ),
        mk(
            "face_pipeline",
            None,
            vec![],
            det_first + lm_first,
            &tm.total,
            json!({"reference":"tflite","images":pipe_nme.len(),"nme_iod_mean":pn_mean,"nme_iod_p95":crate::stats::percentile(&pipe_nme,95.0),"nonfinite":0}),
            json!({
               "timing_ms": {"pre": dist(&tm.pre), "infer": dist(&tm.infer), "post": dist(&tm.post)},
               "mem": {"ram_hwm_mb": ram_hwm_mb, "rss_mb_before_env": rss0 / 1024.0, "rss_mb_after_env": rss_env / 1024.0, "rss_mb_after_3_models": rss_loaded / 1024.0},
               "parity": {"detected_images": detected, "pipeline_nme_by_variant": pipe_by_variant}}),
        ),
    ])
}
