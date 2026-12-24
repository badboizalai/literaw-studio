//! N13 Look/LUT (SPEC-P08).
pub mod encode;
pub mod resolve;

use std::sync::{Arc, LazyLock};

use literaw_color::drt::DRT_V1;
use literaw_color::lut::{CubeFile, lerp1d, tetra};
use literaw_color::skin::protect_weight;

use encode::{Codec, InputSpace};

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
}

fn lookup(lut: &CubeFile, e: [f32; 3]) -> [f32; 3] {
    let e = lut.shaper.as_ref().map_or(e, |s| lerp1d(s, e));
    lut.lut3d.as_ref().map_or(e, |l| tetra(l, e))
}

impl LookResolved {
    /// `true` ⇒ DAG bỏ qua N13 (REQ-P08-08).
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.chain.is_empty() || self.amount == 0.0
    }

    /// CPU tham chiếu cho `skin_protect_scope = lut` (plan §2.2, §2.7, §2.8).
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
        let keep = if self.skin_protect > 0.0 {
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
}
