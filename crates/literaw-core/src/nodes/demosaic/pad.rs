//! SPEC-P03 T-P03-04 — Phản xạ biên bảo toàn pha CFA (REQ-P03-10, plan §3.1).

/// shortcut: bản tạm của `literaw_raw::Cfa` (SPEC-P01 `contracts/raw_types.rs` chưa merge vào
/// `literaw-core`); thay bằng type đó khi SPEC-P01 hoàn tất.
/// Màu CFA: 0 = R, 1 = G, 2 = B.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cfa {
    Bayer([[u8; 2]; 2]),
    XTrans([[u8; 6]; 6]),
    None,
}

impl Cfa {
    /// Chu kỳ CFA: 2 (Bayer), 6 (X-Trans), 1 (None).
    #[must_use]
    pub const fn period(&self) -> usize {
        match self {
            Self::Bayer(_) => 2,
            Self::XTrans(_) => 6,
            Self::None => 1,
        }
    }

    /// Chu kỳ CFA dạng `u32` (tiện cho toán chỉ số).
    #[must_use]
    pub const fn period_u32(&self) -> u32 {
        match self {
            Self::Bayer(_) => 2,
            Self::XTrans(_) => 6,
            Self::None => 1,
        }
    }

    /// Màu CFA tại `(row, col)` (tuần hoàn theo `period`).
    #[must_use]
    pub fn color_at(&self, row: u32, col: u32) -> u8 {
        match self {
            Self::Bayer(m) => m[(row % 2) as usize][(col % 2) as usize],
            Self::XTrans(m) => m[(row % 6) as usize][(col % 6) as usize],
            Self::None => 0,
        }
    }

    /// Màu CFA tại toạ độ có dấu `(row, col)` (dùng `rem_euclid` cho biên ảo).
    #[must_use]
    pub fn color_at_signed(&self, row: i32, col: i32) -> u8 {
        match self {
            Self::Bayer(m) => m[row.rem_euclid(2) as usize][col.rem_euclid(2) as usize],
            Self::XTrans(m) => m[row.rem_euclid(6) as usize][col.rem_euclid(6) as usize],
            Self::None => 0,
        }
    }

    /// Dịch pha khi crop/tile: `shift(a).shift(b) == shift(a + b)` (SPEC-P01).
    #[must_use]
    pub fn shifted(&self, dy: u32, dx: u32) -> Self {
        match self {
            Self::Bayer(m) => {
                let oy = (dy % 2) as usize;
                let ox = (dx % 2) as usize;
                Self::Bayer([
                    [m[oy][ox], m[oy][(ox + 1) % 2]],
                    [m[(oy + 1) % 2][ox], m[(oy + 1) % 2][(ox + 1) % 2]],
                ])
            }
            Self::XTrans(m) => {
                let oy = (dy % 6) as usize;
                let ox = (dx % 6) as usize;
                let mut out = [[0u8; 6]; 6];
                for (r, row) in out.iter_mut().enumerate() {
                    for (c, cell) in row.iter_mut().enumerate() {
                        *cell = m[(r + oy) % 6][(c + ox) % 6];
                    }
                }
                Self::XTrans(out)
            }
            Self::None => Self::None,
        }
    }
}

/// Phản xạ toạ độ 1D `coord` vào `[0, len)` sao cho giữ nguyên pha CFA:
/// `(reflect_cfa(coord, len, period) as i32).rem_euclid(period) == coord.rem_euclid(period)`
/// với mọi `period >= 1` và `len >= period` (REQ-P03-10).
#[must_use]
pub fn reflect_cfa(coord: i32, len: u32, period: u32) -> u32 {
    if len <= 1 {
        return 0;
    }
    let per = i64::from(period.max(1));
    let len_i64 = i64::from(len);
    let pos = i64::from(coord);
    if pos >= 0 && pos < len_i64 {
        return coord.cast_unsigned();
    }
    if len_i64 < per {
        let span = 2 * len_i64;
        let rem = pos.rem_euclid(span);
        let folded = if rem < len_i64 { rem } else { span - 1 - rem };
        return u32::try_from(folded).unwrap_or(0);
    }
    let phase = pos.rem_euclid(per);
    let block = pos.div_euclid(per);
    let count = (len_i64 - 1 - phase) / per + 1;
    let span = 2 * count;
    let rem = block.rem_euclid(span);
    let block_ref = if rem < count { rem } else { span - 1 - rem };
    u32::try_from(block_ref * per + phase).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);
    const XTRANS: Cfa = Cfa::XTrans([
        [1, 2, 1, 1, 0, 1],
        [0, 1, 0, 2, 1, 2],
        [1, 2, 1, 1, 0, 1],
        [1, 0, 1, 1, 2, 1],
        [2, 1, 2, 0, 1, 0],
        [1, 0, 1, 1, 2, 1],
    ]);

    // TC-UNIT-DEMOS-003: pad bảo toàn pha CFA cho Bayer (P=2) và X-Trans (P=6), ảnh >= 2P
    proptest! {
        #[test]
        fn reflect_preserves_phase_bayer(
            len in 4u32..512,
            x in -200i32..712,
        ) {
            let rx = reflect_cfa(x, len, 2);
            prop_assert!(rx < len, "out of bounds: rx={rx}, len={len}");
            if x >= 0 && x.cast_unsigned() < len {
                prop_assert_eq!(rx, x.cast_unsigned());
            }
            prop_assert_eq!(rx.cast_signed().rem_euclid(2), x.rem_euclid(2));
            prop_assert_eq!(RGGB.color_at(0, rx), RGGB.color_at_signed(0, x));
            prop_assert_eq!(RGGB.color_at(1, rx), RGGB.color_at_signed(1, x));
        }

        #[test]
        fn reflect_preserves_phase_xtrans(
            len in 12u32..512,
            x in -200i32..712,
            y in -200i32..712,
        ) {
            let rx = reflect_cfa(x, len, 6);
            let ry = reflect_cfa(y, len, 6);
            prop_assert!(rx < len && ry < len);
            if x >= 0 && x.cast_unsigned() < len {
                prop_assert_eq!(rx, x.cast_unsigned());
            }
            prop_assert_eq!(rx.cast_signed().rem_euclid(6), x.rem_euclid(6));
            prop_assert_eq!(ry.cast_signed().rem_euclid(6), y.rem_euclid(6));
            prop_assert_eq!(XTRANS.color_at(ry, rx), XTRANS.color_at_signed(y, x));
        }

        #[test]
        fn cfa_shifted_composes(
            dy1 in 0u32..100,
            dx1 in 0u32..100,
            dy2 in 0u32..100,
            dx2 in 0u32..100,
        ) {
            prop_assert_eq!(RGGB.shifted(dy1, dx1).shifted(dy2, dx2), RGGB.shifted(dy1 + dy2, dx1 + dx2));
            prop_assert_eq!(XTRANS.shifted(dy1, dx1).shifted(dy2, dx2), XTRANS.shifted(dy1 + dy2, dx1 + dx2));
            prop_assert_eq!(XTRANS.shifted(dy1, dx1).color_at(dy2, dx2), XTRANS.color_at(dy1 + dy2, dx1 + dx2));
        }
    }

    // TC-UNIT-DEMOS-003: biên cụ thể x = -1, -2, len, len+1 cho P=2 và P=6
    #[test]
    fn reflect_boundary_examples() {
        // Bayer P=2, len=10: -1 -> 1 (phase 1), -2 -> 0 (phase 0), 10 -> 8 (phase 0), 11 -> 9 (phase 1)
        assert_eq!(reflect_cfa(-1, 10, 2), 1);
        assert_eq!(reflect_cfa(-2, 10, 2), 0);
        assert_eq!(reflect_cfa(10, 10, 2), 8);
        assert_eq!(reflect_cfa(11, 10, 2), 9);

        // X-Trans P=6, len=12: -1 -> 5 (phase 5), -6 -> 0 (phase 0), 12 -> 6 (phase 0), 17 -> 11 (phase 5)
        assert_eq!(reflect_cfa(-1, 12, 6), 5);
        assert_eq!(reflect_cfa(-6, 12, 6), 0);
        assert_eq!(reflect_cfa(12, 12, 6), 6);
        assert_eq!(reflect_cfa(17, 12, 6), 11);
    }
}
