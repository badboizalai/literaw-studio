//! Sinh bộ fixture SYN-CC (mosaic Bayer RGGB + DNG tags + Lab D50 tham chiếu + manifest).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use literaw_color::ColorError;
use literaw_color::cat::bradford;
use literaw_color::dng::D50_PCS_XYZ;
use literaw_color::measure::xyz_to_lab;
use literaw_color::primaries::{Mat3, Vec3, mat_vec};
use literaw_testkit::mosaic_synth::{Pattern, remosaic};
use serde::{Deserialize, Serialize};

use crate::camera::{FittedDngMatrices, VirtualCamera, fit_dng_matrices};
use crate::spectral::{IlluminantKind, N_BANDS, PatchSpec, colorchecker_24, reflectance_to_xyz};

/// Seed cố định để kết quả sinh SYN-CC tất định (golden-manifest.json).
pub const SYN_CC_SEED: u64 = 0x5359_4E43_435F_3031;

/// Bố cục bảng ColorChecker 6×4 ô.
pub const COLS: usize = 6;
pub const ROWS: usize = 4;
/// Kích thước mỗi ô (px); trung tâm 12×12 cách mép ô 10 px (= bán kính phụ thuộc thật của HQ).
pub const PATCH_PX: usize = 32;
/// Viền tối ngoài cùng (px) để mọi ô cách biên ảnh ≥ 26 px (vượt HALO_HQ = 16).
pub const MARGIN_PX: usize = 16;
pub const ROI_INSET_PX: usize = 10;
pub const WIDTH: usize = COLS * PATCH_PX + 2 * MARGIN_PX;
pub const HEIGHT: usize = ROWS * PATCH_PX + 2 * MARGIN_PX;

/// Phơi sáng mục tiêu cho ô trắng 19: ~75% bão hòa (plan §3.11: 70–80%).
const WHITE_TARGET_LEVEL: f64 = 0.75;
/// Phản xạ viền tối quanh bảng.
const BORDER_REFLECTANCE: f64 = 0.04;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct PatchRoi {
    pub index: usize,
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DngMeta {
    pub illum1_cct: f64,
    pub illum2_cct: f64,
    pub cm1: Mat3,
    pub cm2: Mat3,
    pub fm1: Mat3,
    pub fm2: Mat3,
}

impl From<FittedDngMatrices> for DngMeta {
    fn from(m: FittedDngMatrices) -> Self {
        Self {
            illum1_cct: m.illum1_cct,
            illum2_cct: m.illum2_cct,
            cm1: m.cm1_stda,
            cm2: m.cm2_d65,
            fm1: m.fm1_stda,
            fm2: m.fm2_d65,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraMeta {
    pub dng: DngMeta,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SynCcCase {
    pub id: String,
    pub camera: String,
    pub illuminant: String,
    pub illuminant_cct: f64,
    pub mosaic_file: String,
    pub blake3: String,
    pub ref_lab_d50: Vec<Vec3>,
    pub ref_y_d50: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SynCcManifest {
    pub version: u32,
    pub seed: u64,
    pub pattern: String,
    pub width: usize,
    pub height: usize,
    pub patch_names: Vec<String>,
    pub patch_rois: Vec<PatchRoi>,
    pub cameras: BTreeMap<String, CameraMeta>,
    pub cases: Vec<SynCcCase>,
}

/// Một bộ dữ liệu SYN-CC đã sinh trong bộ nhớ: manifest + các tệp mosaic `.f32` (LE).
#[derive(Debug, Clone)]
pub struct SynCcBundle {
    pub manifest: SynCcManifest,
    pub mosaics: BTreeMap<String, Vec<u8>>,
}

/// Danh sách 24 ROI trung tâm tương ứng bố cục `COLS × ROWS`.
#[must_use]
pub fn patch_rois() -> Vec<PatchRoi> {
    let mut rois = Vec::with_capacity(24);
    for row in 0..ROWS {
        for col in 0..COLS {
            let x0 = MARGIN_PX + col * PATCH_PX;
            let y0 = MARGIN_PX + row * PATCH_PX;
            rois.push(PatchRoi {
                index: row * COLS + col + 1,
                x: x0 + ROI_INSET_PX,
                y: y0 + ROI_INSET_PX,
                w: PATCH_PX - 2 * ROI_INSET_PX,
                h: PATCH_PX - 2 * ROI_INSET_PX,
            });
        }
    }
    rois
}

/// Tính `(Lab D50, Y D50)` tham chiếu cho 24 ô dưới nguồn sáng `illum` (thích ứng Bradford về D50).
///
/// # Errors
/// Trả `ColorError` nếu ma trận Bradford lỗi.
pub fn reference_lab_d50(
    patches: &[PatchSpec; 24],
    illum: IlluminantKind,
) -> Result<(Vec<Vec3>, Vec<f64>), ColorError> {
    let spd = illum.spd();
    let white_xyz = illum.white_xyz();
    let cat = bradford(white_xyz, D50_PCS_XYZ)?;
    let mut labs = Vec::with_capacity(24);
    let mut ys = Vec::with_capacity(24);
    for p in patches {
        let xyz = reflectance_to_xyz(&p.reflectance, &spd);
        let xyz_d50 = mat_vec(&cat, xyz);
        labs.push(xyz_to_lab(xyz_d50, D50_PCS_XYZ));
        ys.push(xyz_d50[1]);
    }
    Ok((labs, ys))
}

/// Vẽ bảng 24 ô tuyến tính rồi re-mosaic thành Bayer RGGB (`Pattern::Rggb`).
#[allow(clippy::cast_possible_truncation)]
#[must_use]
pub fn render_bayer_mosaic(
    cam: VirtualCamera,
    patches: &[PatchSpec; 24],
    illum: IlluminantKind,
) -> Vec<f32> {
    let spd = illum.spd();
    let white_patch = cam.response(&patches[18].reflectance, &spd);
    let max_white = white_patch[0].max(white_patch[1]).max(white_patch[2]);
    let gain = WHITE_TARGET_LEVEL / max_white;

    let patch_rgb: [[f32; 3]; 24] = std::array::from_fn(|i| {
        cam.response(&patches[i].reflectance, &spd)
            .map(|v| (v * gain) as f32)
    });
    let border_rgb = cam
        .response(&[BORDER_REFLECTANCE; N_BANDS], &spd)
        .map(|v| (v * gain) as f32);

    let mut img = vec![border_rgb; WIDTH * HEIGHT];
    for row in 0..ROWS {
        for col in 0..COLS {
            let color = patch_rgb[row * COLS + col];
            let x0 = MARGIN_PX + col * PATCH_PX;
            let y0 = MARGIN_PX + row * PATCH_PX;
            for y in y0..y0 + PATCH_PX {
                for x in x0..x0 + PATCH_PX {
                    img[y * WIDTH + x] = color;
                }
            }
        }
    }
    remosaic(&img, WIDTH, HEIGHT, Pattern::Rggb)
}

/// Sinh toàn bộ tập SYN-CC (2 camera × 2 nguồn sáng = 4 trường hợp).
///
/// # Errors
/// Trả `ColorError` nếu khớp ma trận hoặc tính Bradford lỗi.
pub fn generate_syn_cc() -> Result<SynCcBundle, ColorError> {
    let patches = colorchecker_24();
    let mut cameras = BTreeMap::new();
    for cam in VirtualCamera::ALL {
        let fitted = fit_dng_matrices(cam, &patches)?;
        cameras.insert(cam.id().to_owned(), CameraMeta { dng: fitted.into() });
    }

    let mut cases = Vec::with_capacity(4);
    let mut mosaics = BTreeMap::new();

    for cam in VirtualCamera::ALL {
        for illum in IlluminantKind::ALL {
            let (ref_lab_d50, ref_y_d50) = reference_lab_d50(&patches, illum)?;
            let mosaic = render_bayer_mosaic(cam, &patches, illum);
            let mut bytes = Vec::with_capacity(mosaic.len() * 4);
            for v in mosaic {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            let hash = blake3::hash(&bytes).to_hex().to_string();
            let id = format!("{}_{}", cam.id(), illum.id());
            let mosaic_file = format!("{id}.f32");
            cases.push(SynCcCase {
                id,
                camera: cam.id().to_owned(),
                illuminant: illum.id().to_owned(),
                illuminant_cct: illum.cct_k(),
                mosaic_file: mosaic_file.clone(),
                blake3: hash,
                ref_lab_d50,
                ref_y_d50,
            });
            mosaics.insert(mosaic_file, bytes);
        }
    }

    let manifest = SynCcManifest {
        version: 1,
        seed: SYN_CC_SEED,
        pattern: "rggb".to_owned(),
        width: WIDTH,
        height: HEIGHT,
        patch_names: patches.iter().map(|p| p.name.to_owned()).collect(),
        patch_rois: patch_rois(),
        cameras,
        cases,
    };
    Ok(SynCcBundle { manifest, mosaics })
}

/// Ghi bộ SYN-CC ra thư mục đích (`manifest.json` + các tệp `.f32`).
///
/// # Errors
/// Trả `io::Error` nếu không tạo/ghi được tệp hoặc tuần tự hóa JSON lỗi.
pub fn write_syn_cc(out_dir: &Path, bundle: &SynCcBundle) -> io::Result<()> {
    fs::create_dir_all(out_dir)?;
    for (name, bytes) in &bundle.mosaics {
        fs::write(out_dir.join(name), bytes)?;
    }
    let json = serde_json::to_string_pretty(&bundle.manifest)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    fs::write(out_dir.join("manifest.json"), format!("{json}\n"))?;
    Ok(())
}
