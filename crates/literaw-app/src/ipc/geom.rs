//! IPC SPEC-P10 (kiểu, không chứa `u64`/`i64` — DEC-162). Command đăng ký ở `ipc::commands` ở task sau.

use std::time::Instant;

use literaw_core::geom::crop::{fit_crop, rotate_crop};
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::optics::LensMatchReason;
use literaw_core::optics::db::LensDb;
use literaw_core::params::Aspect;
use literaw_io::sidecar::{ParamChangeLite, SidecarDoc};

use super::error::{ErrorCode, IpcError};
use super::events::{ParamsVersion, SessionVersions};

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct GeomMapRequest {
    pub session_id: String,
    pub points: Vec<[f64; 2]>,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct GeomMapResponse {
    pub points: Vec<Option<[f64; 2]>>,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct GeomRotateRequest {
    pub session_id: String,
    pub delta: u16,
    pub flip_h: bool,
    pub flip_v: bool,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct GeomFitCropRequest {
    pub session_id: String,
    pub aspect: Option<f64>,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct LensListRequest {
    pub session_id: String,
    pub mount: Option<String>,
    pub query: Option<String>,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct LensProfileItem {
    pub profile_id: String,
    pub display_name: String,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct LensListResponse {
    pub profiles: Vec<LensProfileItem>,
}

/// `geom_fit_crop` trả `CropRect`; `LensMatchReason` dùng chung với `LensMatch` ở core.
#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct GeomFitCropResponse {
    pub crop: CropRect,
    pub reason: Option<LensMatchReason>,
}

/// `lens_list_profiles`: lens dùng được trên `mount` (thiếu ⇒ tất cả), lọc theo `query`.
///
/// Chưa đăng ký thành `#[tauri::command]`: core chưa nạp DB lensfun vào state và chưa có kho phiên
/// để suy mount từ `session_id`.
///
/// # Errors
/// `E_INVALID_ARG` nếu `query` dài hơn 128 ký tự.
pub fn lens_list_profiles(
    db: &LensDb,
    req: &LensListRequest,
) -> Result<LensListResponse, IpcError> {
    let query = req.query.as_deref().unwrap_or("");
    if query.chars().count() > 128 {
        return Err(IpcError::new(ErrorCode::InvalidArg));
    }
    let query = query.trim().to_lowercase();
    let profiles = db
        .list_for_mount(req.mount.as_deref())
        .into_iter()
        .filter(|(_, name)| name.to_lowercase().contains(&query))
        .map(|(profile_id, display_name)| LensProfileItem {
            profile_id,
            display_name,
        })
        .collect();
    Ok(LensListResponse { profiles })
}

/// REQ-P10-15 `geom_map_view_to_source`: điểm V (px liên tục) → S kênh G; `null` nếu không hợp lệ.
///
/// Chưa đăng ký thành `#[tauri::command]`: core chưa có kho phiên dựng `GeomMap` từ `session_id`.
#[must_use]
pub fn geom_map_view_to_source(map: &GeomMap, req: &GeomMapRequest) -> GeomMapResponse {
    GeomMapResponse {
        points: req.points.iter().map(|&p| map.view_to_source(p)).collect(),
    }
}

/// REQ-P10-15 `geom_map_source_to_view`: điểm S → V (nghịch Newton); `null` nếu không hợp lệ.
///
/// Chưa đăng ký thành `#[tauri::command]` (như `geom_map_view_to_source`).
#[must_use]
pub fn geom_map_source_to_view(map: &GeomMap, req: &GeomMapRequest) -> GeomMapResponse {
    GeomMapResponse {
        points: req.points.iter().map(|&p| map.source_to_view(p)).collect(),
    }
}

/// REQ-P10-13 `geom_fit_crop`: khung lớn nhất không lấy mẫu ngoài ảnh nguồn; `aspect` thiếu ⇒ giữ
/// tỉ lệ crop hiện tại. Không sửa params: UI gộp `geometry.crop` này với tham số nguồn vào một
/// `dev_set_params` cùng `coalesce_key` (1 bước undo, Q-P10-07).
///
/// Chưa đăng ký thành `#[tauri::command]` (như `geom_map_view_to_source`).
///
/// # Errors
/// `E_INVALID_ARG` nếu `aspect` không hữu hạn hoặc ≤ 0.
pub fn geom_fit_crop(map: &GeomMap, req: &GeomFitCropRequest) -> Result<CropRect, IpcError> {
    let aspect = req.aspect.unwrap_or_else(|| {
        let (w, h) = (f64::from(map.src_size.0), f64::from(map.src_size.1));
        let (wo, ho) = if map.orient.swaps_axes() {
            (h, w)
        } else {
            (w, h)
        };
        (map.crop.w * wo) / (map.crop.h * ho)
    });
    if !(aspect.is_finite() && aspect > 0.0) {
        return Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", "aspect"));
    }
    Ok(fit_crop(map, aspect))
}

/// REQ-P10-09: quay (`delta`,theo chiều kim đồng hồ) rồi lật ảnh đang hiển thị; `rotate`,
/// `flip_h`, crop, θ, tỉ lệ và phối cảnh đổi trong đúng một entry History.
///
/// Chưa đăng ký thành `#[tauri::command]`: core chưa có kho phiên giữ `SidecarDoc`.
///
/// # Errors
/// `E_INVALID_ARG` nếu `delta` ∉ {0, 90, 180, 270}.
pub fn geom_rotate(
    doc: &mut SidecarDoc,
    versions: &SessionVersions,
    req: &GeomRotateRequest,
    now: Instant,
) -> Result<ParamsVersion, IpcError> {
    if !matches!(req.delta, 0 | 90 | 180 | 270) {
        return Err(IpcError::new(ErrorCode::InvalidArg));
    }
    let quarters = u8::try_from(req.delta / 90).unwrap_or(0);
    let current = versions.current(&req.session_id);
    let before = doc.params.to_sparse_json(doc.source.kind);
    let mut target = doc.params.clone();
    let geo = &mut target.geometry;

    let omega = |quarters: u8, flip: bool| {
        let r = Orientation::rotate_cw(quarters);
        if flip {
            Orientation::flip_h().compose(r)
        } else {
            r
        }
    };
    let from = omega(u8::try_from(geo.rotate / 90).unwrap_or(0), geo.flip_h);
    let flip_v = Orientation::rotate_cw(2).compose(Orientation::flip_h());
    let mut to = Orientation::rotate_cw(quarters).compose(from);
    // Phối cảnh sống trên khung O nên đi theo cùng phép biến đổi.
    let p = &mut geo.perspective;
    for _ in 0..quarters {
        (p.v, p.h) = (-p.h, p.v);
    }
    if req.flip_h {
        to = Orientation::flip_h().compose(to);
        (p.h, p.rotate) = (-p.h, -p.rotate);
    }
    if req.flip_v {
        to = flip_v.compose(to);
        (p.v, p.rotate) = (-p.v, -p.rotate);
    }
    if to == from {
        return Ok(ParamsVersion {
            params_version: current,
        });
    }
    // Ω người dùng luôn viết được dạng F^f·R^r (8 phần tử D4).
    for (r, f) in (0..4u8).flat_map(|r| [(r, false), (r, true)]) {
        if omega(r, f) == to {
            (geo.rotate, geo.flip_h) = (u16::from(r) * 90, f);
        }
    }

    let c = &geo.crop;
    let new = rotate_crop(
        &CropRect {
            x: c.x.into(),
            y: c.y.into(),
            w: c.w.into(),
            h: c.h.into(),
            angle_deg: c.angle.into(),
        },
        from,
        to,
    );
    #[allow(clippy::cast_possible_truncation)] // tham số lưu f32
    {
        geo.crop.x = new.x as f32;
        geo.crop.y = new.y as f32;
        geo.crop.w = new.w as f32;
        geo.crop.h = new.h as f32;
        geo.crop.angle = new.angle_deg as f32;
    }
    if to.compose(from.inverse()).swaps_axes() {
        geo.crop.aspect = transposed(geo.crop.aspect);
    }

    let change = ParamChangeLite {
        changed_paths: vec!["/geometry".to_owned()],
        before,
        after: target.to_sparse_json(doc.source.kind),
        label: Some("edit.crop.rotate_flip".to_owned()),
        // Khóa riêng từng lần gọi: không để History gộp hai lần quay thành một bước undo.
        coalesce_key: Some(format!("geom_rotate:{current}")),
        source: "ui",
    };
    doc.history.record(&change, now);
    doc.params = target;
    Ok(versions.next(&req.session_id))
}

/// Tỉ lệ a:b → b:a khi khung quay 90°, nếu không `output_size` sẽ cắt lại nội dung.
fn transposed(a: Aspect) -> Aspect {
    match a {
        Aspect::R4x5 => Aspect::R5x4,
        Aspect::R5x4 => Aspect::R4x5,
        Aspect::R3x2 => Aspect::R2x3,
        Aspect::R2x3 => Aspect::R3x2,
        Aspect::R4x3 => Aspect::R3x4,
        Aspect::R3x4 => Aspect::R4x3,
        Aspect::R16x9 => Aspect::R9x16,
        Aspect::R9x16 => Aspect::R16x9,
        Aspect::Free | Aspect::Original | Aspect::R1x1 | Aspect::Custom => a,
    }
}

// TC-UNIT-GEO-001: `geom_rotate` — một patch, undo một bước, crop/tỉ lệ/phối cảnh đi cùng.
#[cfg(test)]
mod rotate_tests {
    use super::*;
    use literaw_core::params::{DevelopParams, SourceKind};
    use literaw_io::sidecar::{History, Meta, SIDECAR_SCHEMA_VERSION, SourceInfo};

    fn doc() -> SidecarDoc {
        let mut params = DevelopParams::defaults_for(SourceKind::Raw);
        let g = &mut params.geometry;
        (g.crop.x, g.crop.y, g.crop.w, g.crop.h) = (0.1, 0.25, 0.4, 0.3);
        g.crop.angle = 7.0;
        g.crop.aspect = Aspect::R3x2;
        (g.perspective.v, g.perspective.h, g.perspective.rotate) = (10, 20, 3.0);
        SidecarDoc {
            raw: serde_json::Value::Object(serde_json::Map::new()),
            schema_version_on_disk: SIDECAR_SCHEMA_VERSION,
            process_version: 1,
            source: SourceInfo {
                filename: "IMG_0001.CR3".to_owned(),
                size: 1,
                fast_hash: "0123456789abcdef".to_owned(),
                kind: SourceKind::Raw,
                camera: None,
                orientation: None,
                extra: serde_json::Map::new(),
            },
            meta: Meta::default(),
            params,
            history: History::default(),
            snapshots: Vec::new(),
        }
    }

    fn req(delta: u16, flip_h: bool, flip_v: bool) -> GeomRotateRequest {
        GeomRotateRequest {
            session_id: "s".into(),
            delta,
            flip_h,
            flip_v,
        }
    }

    #[test]
    fn rotate_then_flip_is_one_undo_step_each() {
        let (mut d, versions, now) = (doc(), SessionVersions::new(), Instant::now());
        let start = d.params.clone();

        let v = geom_rotate(&mut d, &versions, &req(90, false, false), now).expect("rotate");
        assert_eq!(v.params_version, 1);
        let g = &d.params.geometry;
        assert_eq!(
            (g.rotate, g.flip_h, g.crop.aspect),
            (90, false, Aspect::R2x3)
        );
        assert_eq!((g.crop.w, g.crop.h), (0.3, 0.4));
        assert_eq!((g.perspective.v, g.perspective.h), (-20, 10));
        let rotated = d.params.clone();

        geom_rotate(&mut d, &versions, &req(0, true, false), now).expect("flip");
        let g = &d.params.geometry;
        assert_eq!((g.rotate, g.flip_h, g.crop.angle), (90, true, -7.0));
        assert_eq!((g.perspective.h, g.perspective.rotate), (-10, -3.0));

        assert_eq!(d.history.len(), 2);
        assert!(d.undo().expect("undo"));
        assert_eq!(d.params, rotated);
        assert!(d.undo().expect("undo"));
        assert_eq!(d.params, start);
    }

    #[test]
    fn four_quarter_turns_restore_params() {
        let (mut d, versions, now) = (doc(), SessionVersions::new(), Instant::now());
        let start = d.params.geometry.clone();
        for _ in 0..4 {
            geom_rotate(&mut d, &versions, &req(90, false, false), now).expect("rotate");
        }
        let g = &d.params.geometry;
        assert_eq!(d.history.len(), 4);
        assert_eq!((g.rotate, g.flip_h, g.perspective.v), (0, false, 10));
        assert!((g.crop.x - start.crop.x).abs() < 1e-6 && (g.crop.y - start.crop.y).abs() < 1e-6);
        assert_eq!(g.crop.aspect, start.crop.aspect);
    }

    #[test]
    fn invalid_delta_and_noop_leave_document_untouched() {
        let (mut d, versions, now) = (doc(), SessionVersions::new(), Instant::now());
        let start = d.params.clone();
        assert!(geom_rotate(&mut d, &versions, &req(45, false, false), now).is_err());
        let v = geom_rotate(&mut d, &versions, &req(180, true, true), now).expect("noop");
        assert_eq!(v.params_version, 0);
        assert_eq!(d.params, start);
        assert!(d.history.is_empty());
    }
}

// TC-UNIT-GEO-006: tên trường IPC khớp contract `geom_ipc.schema.json` (camelCase).
#[cfg(test)]
mod tests {
    use super::*;
    use literaw_core::geom::frames::{Homography, perspective_homography};
    use literaw_core::params::{ChangeSource, DevelopParams, ParamStore, SourceKind};

    #[test]
    fn lens_list_filters_by_mount_and_query() {
        let db = LensDb::parse(
            br"<lensdatabase>
              <lens><maker>A</maker><model>A 35mm f/2</model><mount>m</mount><cropfactor>1</cropfactor></lens>
              <lens><maker>A</maker><model>A 50mm f/2</model><mount>m</mount><cropfactor>1</cropfactor></lens>
            </lensdatabase>",
        )
        .expect("db");
        let mut req = LensListRequest {
            session_id: "s".into(),
            mount: Some("m".into()),
            query: Some(" 50MM ".into()),
        };
        let out = lens_list_profiles(&db, &req).expect("list");
        assert_eq!(out.profiles.len(), 1);
        assert_eq!(out.profiles[0].profile_id, "lf:A/A 50mm f/2");
        req.query = Some("x".repeat(129));
        assert!(lens_list_profiles(&db, &req).is_err());
    }

    // TC-UNIT-GEO-003 (AC-P10-08): tỉ lệ mặc định = tỉ lệ hiện tại; phối cảnh + crop đã fit đi
    // trong một patch ⇒ đúng một thay đổi (một bước undo).
    #[test]
    fn tc_unit_geo_003_fit_crop_merges_into_one_change() {
        let mut params = DevelopParams::defaults_for(SourceKind::Raw);
        params.geometry.perspective.v = 60;
        let Homography { h, h_inv } =
            perspective_homography(&params.geometry.perspective, (600, 400), None, true);
        let map = GeomMap {
            src_size: (600, 400),
            out_size: (600, 400),
            out_scale: 1.0,
            lens: None,
            orient: Orientation::from_exif(1),
            h,
            h_inv,
            crop: CropRect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
                angle_deg: 0.0,
            },
        };
        let mut req = GeomFitCropRequest {
            session_id: "s".into(),
            aspect: None,
        };
        let c = geom_fit_crop(&map, &req).expect("fit");
        assert!(c.w < 1.0 && (c.w - c.h).abs() < 1e-9, "{c:?}");

        let mut store = ParamStore::new(
            DevelopParams::defaults_for(SourceKind::Raw),
            SourceKind::Raw,
        );
        let patch = serde_json::json!({"geometry": {
            "perspective": {"v": 60},
            "crop": {"x": c.x, "y": c.y, "w": c.w, "h": c.h},
        }});
        let change = store
            .apply_merge_patch(&patch, None, Some("constrain".into()), ChangeSource::Ui)
            .expect("valid patch")
            .expect("changed");
        assert_eq!(change.rev, 1);
        assert!(
            change
                .changed_paths
                .iter()
                .any(|p| p.contains("perspective"))
        );
        assert!(change.changed_paths.iter().any(|p| p.contains("crop")));

        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            req.aspect = Some(bad);
            assert!(geom_fit_crop(&map, &req).is_err(), "{bad}");
        }
    }

    // TC-UNIT-GEO-004: IPC 1 000 điểm ≤ 1 ms, điểm không hợp lệ ⇒ null, cùng thứ tự.
    #[test]
    fn geom_map_ipc_round_trips_within_1ms() {
        let i = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let map = GeomMap {
            src_size: (600, 400),
            out_size: (300, 200),
            out_scale: 0.5,
            lens: None,
            orient: Orientation::from_exif(6),
            h: i,
            h_inv: i,
            crop: CropRect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
                angle_deg: 10.0,
            },
        };
        #[allow(clippy::cast_precision_loss)]
        let points: Vec<[f64; 2]> = (0..1_000)
            .map(|k| [f64::from(k % 30) * 10.0, f64::from(k / 30) * 6.0])
            .chain([[-1e6, 0.0]])
            .collect();
        let req = GeomMapRequest {
            session_id: "s".into(),
            points,
        };
        let t = Instant::now();
        let s = geom_map_view_to_source(&map, &req);
        let v = geom_map_source_to_view(
            &map,
            &GeomMapRequest {
                session_id: "s".into(),
                points: s.points.iter().flatten().copied().collect(),
            },
        );
        let elapsed = t.elapsed();
        // The 1 ms per call budget is for release; unoptimised builds on shared CI only guard regressions.
        let budget_s = if cfg!(debug_assertions) { 100e-3 } else { 2e-3 };
        assert!(
            elapsed.as_secs_f64() <= budget_s,
            "{elapsed:?} cho 2 × 1 000 điểm"
        );
        assert_eq!(s.points.len(), 1_001);
        assert_eq!(s.points[1_000], None);
        let valid: Vec<_> = req
            .points
            .iter()
            .zip(&s.points)
            .filter(|(_, s)| s.is_some())
            .collect();
        assert!(valid.len() > 500);
        for ((p, _), back) in valid.iter().zip(&v.points) {
            let back = back.expect("valid");
            assert!((back[0] - p[0]).hypot(back[1] - p[1]) < 0.01);
        }
        let json = serde_json::to_value(&s).expect("serialize");
        assert!(json["points"][1_000].is_null());
    }

    #[test]
    fn ipc_request_keys_are_camel_case() {
        let req = GeomRotateRequest {
            session_id: "s".into(),
            delta: 90,
            flip_h: true,
            flip_v: false,
        };
        let v = serde_json::to_value(&req).expect("serialize");
        for key in ["sessionId", "delta", "flipH", "flipV"] {
            assert!(v.get(key).is_some(), "missing key {key}");
        }
    }
}
