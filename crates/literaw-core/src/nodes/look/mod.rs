//! N13 Look/LUT (SPEC-P08).
pub mod encode;
pub mod resolve;

use std::sync::{Arc, LazyLock};

use literaw_color::drt::DRT_V1;
use literaw_color::lut::{CubeFile, lerp1d, tetra};
use literaw_color::skin::protect_weight;

use crate::graph::registry::NodeId;
use crate::params::{Look, SkinProtectScope};
use encode::{Codec, InputSpace};

/// Phiên bản thuật toán N13 cho khóa cache (`contracts/lut_types.rs`).
pub const LOOK_IMPL_VERSION: &str = "look-v1.0";

/// `None` không xảy ra với ma trận primaries cố định; nếu có thì N13 passthrough.
static CODEC: LazyLock<Option<Codec>> = LazyLock::new(|| Codec::new(DRT_V1).ok());

/// `look.*` đã phân giải qua thư viện LUT.
pub struct LookResolved {
    /// `film_sim` trước, LUT người dùng sau.
    pub chain: Vec<(Arc<CubeFile>, InputSpace)>,
    /// a = `look.amount`/100 ∈ [0, 2].
    pub amount: f32,
    /// k = `look.skin_protect`/100 ∈ [0, 1].
    pub skin_protect: f32,
    /// Phạm vi bảo vệ da (`look.skin_protect_scope`, REQ-P08-10/30, CHG-007).
    pub skin_scope: SkinProtectScope,
}

fn finite_or_zero(x: [f32; 3]) -> [f32; 3] {
    x.map(|v| if v.is_finite() { v } else { 0.0 })
}

fn hash_opt_str(h: &mut blake3::Hasher, value: Option<&str>) {
    match value {
        None => {
            h.update(&[0]);
        }
        Some(s) => {
            h.update(&[1]);
            h.update(&(s.len() as u64).to_le_bytes());
            h.update(s.as_bytes());
        }
    }
}

/// Khóa mở rộng cho N13 (plan §2.11, REQ-P08-30):
/// `(lut_id, film_sim, amount, skin_protect, skin_protect_scope, mask_gen)`.
#[must_use]
pub fn key_ext(look: &Look, mask_gen: u64) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(LOOK_IMPL_VERSION.as_bytes());
    hash_opt_str(&mut h, look.lut_id.as_deref());
    hash_opt_str(&mut h, look.film_sim.as_deref());
    h.update(&look.amount.to_le_bytes());
    h.update(&look.skin_protect.to_le_bytes());
    h.update(&[match look.skin_protect_scope {
        SkinProtectScope::Lut => 0,
        SkinProtectScope::ColorStack => 1,
    }]);
    h.update(&mask_gen.to_le_bytes());
    *h.finalize().as_bytes()
}

/// Các node đầu vào mà N13 phụ thuộc (REQ-P08-30): `lut` chỉ cần N12; `color_stack` cần thêm đầu
/// vào N11 (đầu ra N10D).
#[must_use]
pub fn input_nodes(scope: SkinProtectScope) -> &'static [NodeId] {
    const LUT_INPUTS: [NodeId; 1] = [NodeId("N12")];
    const COLOR_STACK_INPUTS: [NodeId; 2] = [NodeId("N12"), NodeId("N10D")];
    match scope {
        SkinProtectScope::Lut => &LUT_INPUTS,
        SkinProtectScope::ColorStack => &COLOR_STACK_INPUTS,
    }
}

/// Điều chỉnh `first_dirty` khi `skin_protect_scope = color_stack` (REQ-P08-30, plan §2.11):
/// thay đổi ở N12 hoặc N13 kéo dirty về N11 để giữ `x₁₁` (đầu vào N11) tới N13.
#[must_use]
pub fn effective_dirty(first_dirty: Option<NodeId>, scope: SkinProtectScope) -> Option<NodeId> {
    match (first_dirty, scope) {
        (Some(NodeId("N12" | "N13")), SkinProtectScope::ColorStack) => Some(NodeId("N11")),
        _ => first_dirty,
    }
}

fn lookup(lut: &CubeFile, e: [f32; 3]) -> [f32; 3] {
    let e = lut.shaper.as_ref().map_or(e, |s| lerp1d(s, e));
    lut.lut3d.as_ref().map_or(e, |l| tetra(l, e))
}

impl LookResolved {
    /// Key the rendered chain by its decoded tables and encodings, independently of the IDs
    /// in params. A local built-in can be updated under the same ID.
    pub(crate) fn render_key(&self, look: &Look, skin_key: Option<&[u8; 32]>) -> [u8; 32] {
        let mut hash = blake3::Hasher::new();
        hash.update(&key_ext(look, 0));
        hash.update(&[u8::from(skin_key.is_some())]);
        if let Some(skin_key) = skin_key {
            hash.update(skin_key);
        }
        hash.update(&(self.chain.len() as u64).to_le_bytes());
        for (lut, space) in &self.chain {
            hash.update(&[match space {
                InputSpace::DisplaySrgb => 0,
                InputSpace::DisplayRec709G24 => 1,
                InputSpace::SceneLogLiteraw => 2,
            }]);
            let shaper = lut
                .shaper
                .as_ref()
                .map(|l| (l.size, l.domain_min, l.domain_max, &l.data));
            let cube = lut
                .lut3d
                .as_ref()
                .map(|l| (l.size, l.domain_min, l.domain_max, &l.data));
            for table in [shaper, cube] {
                if let Some((size, lo, hi, data)) = table {
                    hash.update(&size.to_le_bytes());
                    hash.update(bytemuck::bytes_of(&lo));
                    hash.update(bytemuck::bytes_of(&hi));
                    hash.update(bytemuck::cast_slice(data));
                } else {
                    hash.update(&0u32.to_le_bytes());
                }
            }
        }
        *hash.finalize().as_bytes()
    }

    /// Phân giải trực tiếp từ `DevelopParams.look`, giữ nguyên `look.skin_protect_scope`.
    pub fn from_look(
        look: &Look,
        load: impl Fn(&str) -> Option<(Arc<CubeFile>, InputSpace)>,
    ) -> (Self, Vec<&'static str>) {
        let (mut resolved, missing) = resolve::resolve_look(
            look.film_sim.as_deref(),
            look.lut_id.as_deref(),
            look.amount,
            look.skin_protect,
            load,
        );
        resolved.skin_scope = look.skin_protect_scope;
        (resolved, missing)
    }

    /// `true` ⇒ DAG bỏ qua N13 (REQ-P08-08, REQ-P08-30).
    /// Ở `color_stack` với `skin_protect > 0`, N13 vẫn trộn về đầu vào N11 kể cả khi không có LUT.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        let has_lut = !self.chain.is_empty() && self.amount != 0.0;
        let has_color_stack_skin =
            self.skin_scope == SkinProtectScope::ColorStack && self.skin_protect > 0.0;
        !has_lut && !has_color_stack_skin
    }

    /// CPU tham chiếu cho `skin_protect_scope = lut` (plan §2.2, §2.7, §2.8).
    /// Khi `skin_scope = ColorStack`, không áp thêm trộn không gian mã hóa (REQ-P08-30) mà chỉ
    /// trả kết quả LUT + Amount để [`Self::apply_with_color_stack`] trộn về đầu vào N11.
    #[must_use]
    pub fn apply(&self, x: [f32; 3], mask_ai: Option<f32>) -> [f32; 3] {
        let (Some(codec), Some(((first, s0), rest))) = (CODEC.as_ref(), self.chain.split_first())
        else {
            return x;
        };
        if self.amount == 0.0 {
            return x;
        }
        let (e, by) = codec.encode(*s0, x);
        // Đầu ra mã hóa của LUT cuối; giữa hai LUT giải về working rồi mã hóa lại.
        let (mut o, mut by_o, mut space) = (lookup(first, e), by, *s0);
        for (lut, next) in rest {
            let (e_next, by_next) = codec.encode(*next, codec.decode(space, o, by_o));
            (o, by_o, space) = (lookup(lut, e_next), by_next, *next);
        }
        let keep = if self.skin_protect > 0.0 && self.skin_scope == SkinProtectScope::Lut {
            self.skin_protect * protect_weight(x, mask_ai)
        } else {
            0.0
        };
        if space != *s0 {
            let out = codec.decode(space, o, by_o);
            // Không trộn gì: trả thẳng kết quả chuỗi, không qua vòng mã hóa thừa.
            #[allow(clippy::float_cmp)]
            if self.amount == 1.0 && keep == 0.0 {
                return out;
            }
            (o, by_o) = codec.encode(*s0, out);
        }
        let mut oh = [0, 1, 2].map(|c| e[c] + self.amount * (o[c] - e[c]));
        if self.amount > 1.0 {
            oh = oh.map(|v| v.clamp(0.0, 1.0));
        }
        oh = [0, 1, 2].map(|c| oh[c] + (e[c] - oh[c]) * keep);
        let out = codec.decode(*s0, oh, by_o);
        if by_o == by {
            return out;
        }
        // Chuỗi đổi phần đi vòng (ρ/δ): chuyển dần từ phần của đầu vào để a → 0 không nhảy bậc.
        let t = self.amount.min(1.0) * (1.0 - keep);
        let base = codec.decode(*s0, oh, by);
        [0, 1, 2].map(|c| base[c] + (out[c] - base[c]) * t)
    }

    /// CPU tham chiếu cho cả hai phạm vi; khi `skin_scope = ColorStack` và `skin_protect > 0`,
    /// trộn ở không gian working về `x11_in` (đầu vào N11) theo REQ-P08-30 (CHG-007):
    /// `x_out = x₁₃ + (x₁₁ − x₁₃)·(P/100)·w(x₁₁)`.
    #[must_use]
    pub fn apply_with_color_stack(
        &self,
        x13_in: [f32; 3],
        x11_in: [f32; 3],
        mask_ai: Option<f32>,
    ) -> [f32; 3] {
        let x13 = self.apply(x13_in, mask_ai);
        if self.skin_scope != SkinProtectScope::ColorStack || self.skin_protect <= 0.0 {
            return x13;
        }
        let x13 = finite_or_zero(x13);
        let x11 = finite_or_zero(x11_in);
        let w11 = protect_weight(x11, mask_ai);
        if w11 == 0.0 {
            return x13;
        }
        let k = self.skin_protect * w11;
        [0, 1, 2].map(|c| x13[c] + (x11[c] - x13[c]) * k)
    }
}
