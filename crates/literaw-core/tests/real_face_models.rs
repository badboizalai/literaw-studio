//! T-M04-01: the shipped face models on a drawn portrait, through the repo lock under release rules.
//! Needs the converted files (`models/scripts/convert.py`) and ONNX Runtime, so it is `#[ignore]`d.
#![allow(
    clippy::unwrap_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use literaw_ai::{
    backend::OrtBackend,
    face::{
        Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, BlazeFaceShort, FaceAnalyzer,
        FaceError, FaceLandmarks478, FaceOptions, FacePipeline, PointN,
    },
    parsing::{
        Capability, LOW_CONFIDENCE_THRESHOLD, MaskClass, MaskPlane, ParseOptions, SelfieSegmenter,
    },
    provider::{AdapterInfo, HealthFile, ProviderPrefs, ProviderSelector, UserProviderPref},
    registry::{ModelRegistry, Policy},
    runtime::{AiError, BlocklistRule, BuildProfile, InferenceBackend, Precision, ResolvedModel},
    service::{Host, InferenceService, Priority, fallback::RuntimeChanged},
};
use literaw_core::analysis::parsing::{PersonParsingPipeline, PersonParsingService};
use tokio_util::sync::CancellationToken;

const LOCK: &[u8] = include_bytes!("../../../models/models.lock.json");
const SIDE: u32 = 1024;

struct RealHost {
    ort: PathBuf,
    health: PathBuf,
    registry: Arc<ModelRegistry>,
}

impl Host for RealHost {
    fn backend(&self) -> Result<Box<dyn InferenceBackend>, AiError> {
        Ok(Box::new(OrtBackend::new(self.ort.clone())))
    }

    fn selector(&self) -> ProviderSelector {
        ProviderSelector::new(
            Vec::<AdapterInfo>::new(),
            HealthFile::open(self.health.clone()),
        )
    }

    fn resolve(&self, model_id: &str, precision: Precision) -> Result<ResolvedModel, AiError> {
        self.registry.resolve(model_id, precision)
    }

    fn prefs(&self) -> ProviderPrefs {
        ProviderPrefs {
            pref: UserProviderPref::Cpu,
            ..ProviderPrefs::default()
        }
    }

    fn blocklist(&self) -> Vec<BlocklistRule> {
        Vec::new()
    }

    fn runtime_changed(&self, _: RuntimeChanged) {}
}

/// Head and shoulders in flat colours with soft edges and side light. `chroma` is the amplitude
/// (sRGB codes) of a slow red/blue variation over the skin, as blush or mixed light gives.
struct Portrait(Vec<u8>);

impl Portrait {
    fn draw(chroma: f32) -> Self {
        let (hair, skin) = ([0.12, 0.08, 0.06], [0.87, 0.68, 0.57]);
        let mut shapes = vec![
            // centre, radii, colour, is skin
            (0.5, 0.37, 0.18, 0.22, hair, false),
            (0.5, 1.05, 0.38, 0.36, [0.2, 0.28, 0.5], false),
            (0.5, 0.66, 0.075, 0.13, [0.74, 0.58, 0.48], true),
            (0.5, 0.42, 0.14, 0.19, skin, true),
            (0.5, 0.25, 0.15, 0.06, hair, false),
            (0.5, 0.47, 0.018, 0.012, [0.65, 0.5, 0.43], false),
            (0.5, 0.53, 0.045, 0.013, [0.7, 0.3, 0.3], false),
        ];
        for eye in [0.445, 0.555] {
            shapes.extend([
                (eye, 0.4, 0.027, 0.011, [0.93, 0.92, 0.9], false),
                (eye, 0.4, 0.011, 0.011, [0.15, 0.1, 0.08], false),
                (eye, 0.365, 0.034, 0.007, hair, false),
            ]);
        }
        let mut rgb = Vec::with_capacity((SIDE * SIDE * 3) as usize);
        for py in 0..SIDE {
            for px in 0..SIDE {
                let (x, y) = (px as f32 / SIDE as f32, py as f32 / SIDE as f32);
                let mut pixel = [0.75, 0.78, 0.8].map(|v: f32| v * (1.05 - 0.25 * y));
                for &(cx, cy, rx, ry, colour, is_skin) in &shapes {
                    let dist = ((x - cx) / rx).hypot((y - cy) / ry);
                    let alpha = ((1.0 - dist) * f32::min(rx, ry) / 0.004 + 0.5).clamp(0.0, 1.0);
                    let light = if is_skin {
                        1.05 - 0.15 * (x - cx) / rx
                    } else {
                        1.0
                    };
                    let wave = if is_skin {
                        chroma / 255.0 * (x * 40.0).sin() * (y * 30.0).cos()
                    } else {
                        0.0
                    };
                    for (i, v) in pixel.iter_mut().enumerate() {
                        let tint = [wave, 0.0, -wave][i];
                        *v = *v * (1.0 - alpha) + (colour[i] * light + tint) * alpha;
                    }
                }
                rgb.extend(pixel.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
            }
        }
        Self(rgb)
    }
}

impl AnalysisSource for Portrait {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
        Ok(AnalysisImage {
            w: SIDE,
            h: SIDE,
            rgb8: self.0.clone(),
            space: AnalysisSpace {
                width_px_full: SIDE,
                height_px_full: SIDE,
                orientation: 1,
                lens_profile_hash: [0; 32],
            },
            exposure_gain: 1.0,
            ctx_hash: [7; 32],
        })
    }

    fn sample_affine(
        &self,
        m: &Affine2,
        out_w: u32,
        out_h: u32,
        _: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        let at = |v: f32| ((v * SIDE as f32).max(0.0) as u32).min(SIDE - 1);
        let mut out = Vec::with_capacity((out_w * out_h * 3) as usize);
        for y in 0..out_h {
            for x in 0..out_w {
                let p = m.apply(PointN {
                    x: x as f32 + 0.5,
                    y: y as f32 + 0.5,
                });
                let i = ((at(p.y) * SIDE + at(p.x)) * 3) as usize;
                out.extend_from_slice(&self.0[i..i + 3]);
            }
        }
        Ok(out)
    }
}

fn registry(root: &Path, source: &Path, ids: &[&str]) -> Arc<ModelRegistry> {
    let policy = Policy {
        profile: BuildProfile::Release,
        dev_models: false,
        app_version: "1.0.0".into(),
        bundled_lock: LOCK.to_vec(),
        pubkeys: Vec::new(),
        today: || "2027-01-02".parse(),
    };
    let registry = ModelRegistry::open(root.join("bundled"), root.join("store"), policy).unwrap();
    for status in registry.list() {
        let entry = status.entry;
        if !ids.contains(&entry.id.as_str()) {
            continue;
        }
        let dir = root.join("bundled").join(&entry.id).join(&entry.version);
        fs::create_dir_all(&dir).unwrap();
        for file in entry.files.iter().filter(|f| f.bundled) {
            fs::copy(
                source.join(&entry.id).join(&file.name),
                dir.join(&file.name),
            )
            .unwrap();
        }
    }
    Arc::new(registry)
}

fn area(plane: &MaskPlane) -> f32 {
    plane.data.iter().filter(|&&a| a >= 128).count() as f32 / plane.data.len() as f32
}

// TC-INT-PARSE-001: detector, landmarks and segmenter from the repo lock give a Reduced skin plane.
#[test]
#[ignore = "needs LITERAW_MODELS_DIR and ORT_DYLIB_PATH"]
fn shipped_face_models_give_a_skin_plane_on_a_drawn_portrait() {
    let var = |name| PathBuf::from(std::env::var_os(name).unwrap());
    let (source, ort) = (var("LITERAW_MODELS_DIR"), var("ORT_DYLIB_PATH"));
    let cancel = CancellationToken::new();
    let faces_only = [BlazeFaceShort::MODEL_ID, FaceLandmarks478::MODEL_ID];
    let all = [faces_only[0], faces_only[1], SelfieSegmenter::MODEL_ID];
    for (ids, tier) in [
        (&faces_only[..], Capability::Basic),
        (&all[..], Capability::Reduced),
    ] {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("real_face_models_{tier:?}"));
        let registry = registry(&dir, &source, ids);
        let service = Arc::new(
            InferenceService::new(RealHost {
                ort: ort.clone(),
                health: dir.join("health.json"),
                registry: Arc::clone(&registry),
            })
            .unwrap(),
        );
        let analyzer = FacePipeline::from_registry(
            Arc::clone(&service),
            Arc::clone(&registry),
            Priority::Interactive,
            None,
        );
        let parser = PersonParsingPipeline::from_registry(service, registry, Priority::Interactive);
        for chroma in [0.0, 4.0, 8.0, 16.0, 24.0] {
            let image = Portrait::draw(chroma);
            let faces = analyzer
                .analyze(&image, &FaceOptions::default(), &cancel)
                .unwrap();
            assert_eq!(faces.faces.len(), 1, "{tier:?} chroma {chroma}");
            let face = &faces.faces[0];
            let analysis = image.analysis_image(SIDE, &cancel).unwrap();
            let set = parser
                .parse(&image, &analysis, &faces, &ParseOptions::default(), &cancel)
                .unwrap();
            assert_eq!(set.capability, tier);
            let skin = set.plane(MaskClass::FaceSkin, Some(&face.face_id)).unwrap();
            let person = set.plane(MaskClass::Person, None).map(|p| area(&p));
            println!(
                "{tier:?} chroma {chroma}: presence {:?}, quality {:?}, person area {person:?}, \
                 face_skin area {:.4}, confidence {:.3} (min {LOW_CONFIDENCE_THRESHOLD}), low {}",
                face.presence,
                face.quality,
                area(&skin),
                skin.confidence,
                skin.low_confidence
            );
            assert_eq!(person.is_some(), tier == Capability::Reduced);
            if chroma == 0.0 {
                assert!(area(&skin) > 0.03 && !skin.low_confidence);
            }
        }
    }
}
