//! SPEC-M01 T-M01-01 — mask types (`Mask`/`Component`/`LocalAdjust`), limits, `validate` and schema.
//! Source: `specs/features/SPEC-M01-mask-engine/contracts/mask_types.rs`. The document still stores
//! `masks: Vec<Value>` (P02) so unknown fields survive; these types are for validation/evaluation.
use schemars::{JsonSchema, generate::SchemaSettings};
use serde::{Deserialize, Serialize};

pub const MAX_MASKS: usize = 32; // REQ-P02-07
pub const MAX_COMPONENTS: usize = 15; // ngoài thành phần gốc (REQ-M01-01)
pub const MAX_POINTS_PER_STROKE: usize = 4096;
pub const MAX_STROKES_PER_COMPONENT: usize = 2000;
pub const MAX_COLOR_SAMPLES: usize = 5;
pub const STROKE_BUDGET_WARN: usize = 1_572_864; // 1,5 MiB
pub const STROKE_BUDGET_MAX: usize = 2_097_152; // 2 MiB (REQ-M01-18)

/// Toạ độ khung O chuẩn hóa [0,1]² (REQ-M01-02).
pub type UvO = [f32; 2];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
// Không `deny_unknown_fields`: serde không hỗ trợ cùng `flatten`, và trường lạ của bản mới phải giữ (REQ-M01-01);
// tài liệu vẫn lưu `masks: Vec<Value>` (P02) — kiểu này chỉ dùng để validate/đánh giá.
pub struct Mask {
    /// `^m[0-9a-z]{1,15}$` (phong bì P02).
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>, // ≤ 64 ký tự, do người dùng đặt
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_key: Option<String>, // tên mặc định qua i18n (DEC-007)
    /// Thành phần gốc (giữ `type` của phong bì P02).
    #[serde(flatten)]
    pub base: Shape,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<Component>, // ≤ 15
    #[serde(default)]
    pub refine: Refine,
    /// 0..=100 → σ = 0,02·(f/100)² ℓ (REQ-M01-12).
    #[serde(default)]
    pub feather: u8,
    #[serde(default)]
    pub invert: bool,
    /// 0..=100 (density của mask).
    #[serde(default = "d100")]
    pub opacity: u8,
    #[serde(default = "dtrue")]
    pub enabled: bool,
    #[serde(default)]
    pub adjust: LocalAdjust,
}
fn d100() -> u8 {
    100
}
fn dtrue() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Shape {
    /// `raster` = kết quả "Gộp nét" (REQ-M01-18), α khởi đầu A₀ của các nét sau; không phải `type`
    /// riêng để giữ enum `mask_envelope` P02 (CHG-0028).
    Brush {
        #[serde(default)]
        strokes: Vec<Stroke>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        raster: Option<RasterData>,
    },
    Linear {
        p0: UvO,
        p1: UvO,
    },
    Radial {
        c: UvO,
        rx: f32,
        ry: f32,
        angle_deg: f32,
        edge: f32,
    },
    Luminance {
        lo: f32,
        hi: f32,
        smooth: f32,
    },
    Color {
        samples: Vec<OklabSample>,
        range: f32,
        smooth: f32,
    },
    Ai {
        ai: AiRef,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        face_ref: Option<serde_json::Value>,
    }, // face_ref cấp mask (DEC-151)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
// Không `deny_unknown_fields` (dùng `flatten`) — xem `Mask`.
pub struct Component {
    /// `^c[0-9a-z]{1,15}$`
    pub cid: String,
    pub op: CombineOp,
    #[serde(flatten)]
    pub shape: Shape,
    #[serde(default)]
    pub invert: bool,
    #[serde(default = "d100")]
    pub opacity: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CombineOp {
    Add,
    Subtract,
    Intersect,
}

/// REQ-M01-10 — đại số xác suất.
#[inline]
#[must_use]
pub fn combine(op: CombineOp, a: f32, b: f32) -> f32 {
    let r = match op {
        CombineOp::Add => a + b - a * b,
        CombineOp::Subtract => a * (1.0 - b),
        CombineOp::Intersect => a * b,
    };
    r.clamp(0.0, 1.0)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    /// Bán kính đơn vị ℓ (theo cạnh dài khung O), (0, 0.25].
    pub r: f32,
    /// 0..=1: phần vành mềm (REQ-M01-08).
    pub feather: f32,
    /// (0, 1].
    pub flow: f32,
    /// (0, 1] — trần α trong một nét.
    pub density: f32,
    #[serde(default)]
    pub erase: bool,
    #[serde(default)]
    pub auto_mask: bool,
    #[serde(default)]
    pub pressure: PressureMap,
    /// `lrs1:<base64url>` — contracts/stroke-encoding.md.
    pub pts: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PressureMap {
    #[default]
    None,
    Size,
    Flow,
    SizeFlow,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RasterData {
    pub w: u32,
    pub h: u32,
    pub fmt: String,  /* "r8" */
    pub data: String, /* "zst1:" */
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OklabSample {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AiCapability {
    Full,
    Lite,
    Cpu,
}

/// Tham chiếu mask AI (M04 `mask-format.md` §6, M05 `ipc-seg.md`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AiRef {
    /// 'face_parts' | 'person' (M04) | 'subject' | 'sky' | 'person_seg' (M05)
    pub task: String,
    pub classes: Vec<String>,
    /// `id@version` khớp models.lock (DEC-001); `classic@<impl>` cho đường cổ điển.
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<AiCapability>,
    // `face_ref` không nằm ở đây: thuộc cấp mask (anh em `ai`) — DEC-151, REQ-P13-28.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maskset_hash: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Refine {
    #[serde(default)]
    pub contrast: f32, /* 0..1 */
    #[serde(default)]
    pub smooth: f32, /* 0..1 */
}

/// FR-072. Mọi trường mặc định trung tính (= identity, REQ-M01-14).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LocalAdjust {
    pub exposure: f32, // −4..=4 EV
    pub contrast: i16,
    pub highlights: i16,
    pub shadows: i16,
    pub whites: i16,
    pub blacks: i16, // −100..=100
    pub temp: i16,
    pub tint: i16,
    pub saturation: i16, // −100..=100
    pub texture: i16,
    pub clarity: i16,
    pub dehaze: i16, // −100..=100
    pub sharpness: u8,
    pub noise: u8, // 0..=100
    pub color: Option<ColorTint>,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ColorTint {
    pub h: f32, /* 0..360 */
    pub s: f32, /* 0..1 */
}

#[derive(Debug, thiserror::Error)]
pub enum MaskError {
    #[error("invalid argument at {path}: {reason}")]
    InvalidArg {
        path: String,
        reason: String,
        max: Option<u64>,
    },
    #[error("mask not found: {0}")]
    NotFound(String),
    #[error("stroke decode: {0}")]
    StrokeDecode(String),
    #[error("out of memory")]
    Oom,
}

// ---------- Validation (REQ-M01-01, REQ-M01-16) ----------

type R = Result<(), MaskError>;

fn bad(path: &str, reason: &str, max: Option<u64>) -> MaskError {
    MaskError::InvalidArg {
        path: path.into(),
        reason: reason.into(),
        max,
    }
}

/// `lo ≤ v ≤ hi` (or `lo < v` when `open_lo`); NaN/inf rejected.
fn rng(path: &str, v: f32, lo: f32, hi: f32, open_lo: bool) -> R {
    if !v.is_finite() {
        return Err(bad(path, "non-finite", None));
    }
    if v > hi || v < lo || (open_lo && v <= lo) {
        return Err(bad(path, "out of range", None));
    }
    Ok(())
}

fn limit(path: &str, len: usize, max: usize) -> R {
    if len > max {
        return Err(bad(path, "too many items", Some(max as u64)));
    }
    Ok(())
}

/// `^<prefix>[0-9a-z]{1,15}$`
fn id_ok(s: &str, prefix: char) -> bool {
    s.strip_prefix(prefix).is_some_and(|r| {
        (1..=15).contains(&r.len())
            && r.bytes()
                .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
    })
}

fn uv(path: &str, p: UvO) -> R {
    rng(&format!("{path}/0"), p[0], -1.0, 2.0, false)?;
    rng(&format!("{path}/1"), p[1], -1.0, 2.0, false)
}

fn shape(path: &str, s: &Shape) -> R {
    let f = |k: &str| format!("{path}/{k}");
    match s {
        Shape::Brush { strokes, raster } => {
            limit(&f("strokes"), strokes.len(), MAX_STROKES_PER_COMPONENT)?;
            for (i, st) in strokes.iter().enumerate() {
                let p = format!("{path}/strokes/{i}");
                rng(&format!("{p}/r"), st.r, 0.0, 0.25, true)?;
                rng(&format!("{p}/feather"), st.feather, 0.0, 1.0, false)?;
                rng(&format!("{p}/flow"), st.flow, 0.0, 1.0, true)?;
                rng(&format!("{p}/density"), st.density, 0.0, 1.0, true)?;
                if !st.pts.starts_with("lrs1:") {
                    return Err(bad(&format!("{p}/pts"), "expected lrs1: prefix", None));
                }
                if st.pts.len() > 32768 {
                    return Err(bad(&format!("{p}/pts"), "too long", Some(32768)));
                }
            }
            if let Some(r) = raster {
                if !(1..=2048).contains(&r.w) {
                    return Err(bad(&f("raster/w"), "out of range", Some(2048)));
                }
                if !(1..=2048).contains(&r.h) {
                    return Err(bad(&f("raster/h"), "out of range", Some(2048)));
                }
                if r.fmt != "r8" {
                    return Err(bad(&f("raster/fmt"), "expected r8", None));
                }
                if !r.data.starts_with("zst1:") {
                    return Err(bad(&f("raster/data"), "expected zst1: prefix", None));
                }
            }
        }
        Shape::Linear { p0, p1 } => {
            uv(&f("p0"), *p0)?;
            uv(&f("p1"), *p1)?;
        }
        Shape::Radial {
            c,
            rx,
            ry,
            angle_deg,
            edge,
        } => {
            uv(&f("c"), *c)?;
            rng(&f("rx"), *rx, 0.0, 2.0, true)?;
            rng(&f("ry"), *ry, 0.0, 2.0, true)?;
            rng(&f("angle_deg"), *angle_deg, -180.0, 180.0, false)?;
            rng(&f("edge"), *edge, 0.0, 1.0, false)?;
        }
        Shape::Luminance { lo, hi, smooth } => {
            rng(&f("lo"), *lo, 0.0, 1.0, false)?;
            rng(&f("hi"), *hi, 0.0, 1.0, false)?;
            if lo > hi {
                return Err(bad(&f("lo"), "lo must be <= hi", None));
            }
            rng(&f("smooth"), *smooth, 0.0, 1.0, false)?;
        }
        Shape::Color {
            samples,
            range,
            smooth,
        } => {
            if samples.is_empty() {
                return Err(bad(&f("samples"), "at least one sample", None));
            }
            limit(&f("samples"), samples.len(), MAX_COLOR_SAMPLES)?;
            for (i, s) in samples.iter().enumerate() {
                for (k, v) in [("l", s.l), ("a", s.a), ("b", s.b)] {
                    if !v.is_finite() {
                        return Err(bad(&format!("{path}/samples/{i}/{k}"), "non-finite", None));
                    }
                }
            }
            rng(&f("range"), *range, 0.0, 1.0, false)?;
            rng(&f("smooth"), *smooth, 0.0, 1.0, false)?;
        }
        Shape::Ai { ai, .. } => {
            const TASKS: [&str; 5] = ["face_parts", "person", "subject", "sky", "person_seg"];
            if !TASKS.contains(&ai.task.as_str()) {
                return Err(bad(&f("ai/task"), "unknown task", None));
            }
            limit(&f("ai/classes"), ai.classes.len(), 16)?;
        }
    }
    Ok(())
}

fn pct(path: &str, v: u8) -> R {
    if v > 100 {
        return Err(bad(path, "out of range", Some(100)));
    }
    Ok(())
}

fn adjust(path: &str, a: &LocalAdjust) -> R {
    rng(&format!("{path}/exposure"), a.exposure, -4.0, 4.0, false)?;
    let signed = [
        ("contrast", a.contrast),
        ("highlights", a.highlights),
        ("shadows", a.shadows),
        ("whites", a.whites),
        ("blacks", a.blacks),
        ("temp", a.temp),
        ("tint", a.tint),
        ("saturation", a.saturation),
        ("texture", a.texture),
        ("clarity", a.clarity),
        ("dehaze", a.dehaze),
    ];
    for (k, v) in signed {
        if !(-100..=100).contains(&v) {
            return Err(bad(&format!("{path}/{k}"), "out of range", Some(100)));
        }
    }
    pct(&format!("{path}/sharpness"), a.sharpness)?;
    pct(&format!("{path}/noise"), a.noise)?;
    if let Some(c) = &a.color {
        rng(&format!("{path}/color/h"), c.h, 0.0, 360.0, false)?;
        rng(&format!("{path}/color/s"), c.s, 0.0, 1.0, false)?;
    }
    Ok(())
}

impl Mask {
    /// Validates one mask; error `path` is a JSON Pointer relative to the mask (REQ-M01-01).
    ///
    /// # Errors
    /// [`MaskError::InvalidArg`] with the first violating path.
    pub fn validate(&self) -> R {
        self.validate_at("")
    }

    fn validate_at(&self, base: &str) -> R {
        let f = |k: &str| format!("{base}/{k}");
        if !id_ok(&self.id, 'm') {
            return Err(bad(&f("id"), "expected ^m[0-9a-z]{1,15}$", None));
        }
        if self.name.as_ref().is_some_and(|n| n.chars().count() > 64) {
            return Err(bad(&f("name"), "too long", Some(64)));
        }
        shape(base, &self.base)?;
        limit(&f("components"), self.components.len(), MAX_COMPONENTS)?;
        for (i, c) in self.components.iter().enumerate() {
            let p = format!("{base}/components/{i}");
            if !id_ok(&c.cid, 'c') {
                return Err(bad(&format!("{p}/cid"), "expected ^c[0-9a-z]{1,15}$", None));
            }
            shape(&p, &c.shape)?;
            pct(&format!("{p}/opacity"), c.opacity)?;
        }
        rng(&f("refine/contrast"), self.refine.contrast, 0.0, 1.0, false)?;
        rng(&f("refine/smooth"), self.refine.smooth, 0.0, 1.0, false)?;
        pct(&f("feather"), self.feather)?;
        pct(&f("opacity"), self.opacity)?;
        adjust(&f("adjust"), &self.adjust)
    }
}

/// Validates a whole `masks` array: ≤ 32 masks (REQ-P02-07); paths start with `/masks/<i>`.
///
/// # Errors
/// [`MaskError::InvalidArg`] with the first violating path.
pub fn validate_masks(masks: &[Mask]) -> R {
    limit("/masks", masks.len(), MAX_MASKS)?;
    masks
        .iter()
        .enumerate()
        .try_for_each(|(i, m)| m.validate_at(&format!("/masks/{i}")))
}

/// Draft 2020-12 schema of [`Mask`], written to `contracts/mask.schema.json` by `gen-contracts`.
#[must_use]
pub fn mask_schema_json() -> String {
    let schema = SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<Mask>();
    let mut out = serde_json::to_string_pretty(&schema).unwrap_or_default();
    out.push('\n');
    out
}
