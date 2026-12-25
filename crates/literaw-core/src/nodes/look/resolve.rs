//! SPEC-P08 T-P08-10, REQ-P08-11/12: phân giải `look.film_sim` → `look.lut_id` thành chuỗi LUT.
//! Thiếu ⇒ bỏ phần đó (passthrough) và trả JSON Pointer để lớp app phát `dev://degraded`.
//! Không sửa params; việc tải/giải mã `.lutbin` nằm ở lớp gọi qua `load`.

use std::sync::Arc;

use literaw_color::lut::CubeFile;

use super::LookResolved;
use super::encode::InputSpace;
use crate::params::SkinProtectScope;

/// JSON Pointer báo `film_sim` thiếu (`dev://degraded.path`).
pub const FILM_SIM_PTR: &str = "/look/film_sim";
/// JSON Pointer báo `lut_id` thiếu (`dev://degraded.path`).
pub const LUT_ID_PTR: &str = "/look/lut_id";

/// `load(id)` trả LUT đã giải mã cùng không gian nhập, hoặc `None` nếu thiếu.
/// Trả `LookResolved` (chuỗi đã lọc phần thiếu) và danh sách JSON Pointer thiếu.
pub fn resolve_look(
    film_sim: Option<&str>,
    lut_id: Option<&str>,
    amount: i16,
    skin_protect: i16,
    load: impl Fn(&str) -> Option<(Arc<CubeFile>, InputSpace)>,
) -> (LookResolved, Vec<&'static str>) {
    let mut chain = Vec::new();
    let mut missing = Vec::new();
    for (id, ptr) in [(film_sim, FILM_SIM_PTR), (lut_id, LUT_ID_PTR)] {
        let Some(id) = id else { continue };
        match load(id) {
            Some(entry) => chain.push(entry),
            None => missing.push(ptr),
        }
    }
    let look = LookResolved {
        chain,
        amount: f32::from(amount) / 100.0,
        skin_protect: f32::from(skin_protect) / 100.0,
        skin_scope: SkinProtectScope::Lut,
    };
    (look, missing)
}
