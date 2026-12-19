//! SPEC-P03 T-P03-04 — `TilePlan` chia ảnh/ROI thành tile + halo + pha CFA (REQ-P03-11, plan §4.2).

use super::pad::Cfa;

/// shortcut: bản tạm của `literaw_core::graph::Roi` (SPEC-P02 `contracts/graph_types.rs` chưa merge);
/// thay bằng type đó khi graph module được merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Roi {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Một tile trong `TilePlan` (contracts/demosaic_types.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileRect {
    /// Vùng lõi ghi ra (toạ độ L0).
    pub core: Roi,
    /// `core ± halo` cắt theo ảnh; phần ngoài ảnh được pad ảo bằng phản xạ CFA.
    pub padded: Roi,
    /// Số pixel pad ảo: `[top, right, bottom, left]`.
    pub pad: [u32; 4],
    /// Pha CFA tại góc trên-trái của `padded`: `(padded.y % P, padded.x % P)`.
    pub cfa_phase: (u8, u8),
}

impl TileRect {
    /// Gốc vùng padded (kể cả pad ảo) trong toạ độ L0 — khớp `DemosaicParams::tile_origin`.
    #[must_use]
    pub const fn tile_origin(&self) -> [i32; 2] {
        [
            self.padded.x.cast_signed() - self.pad[3].cast_signed(),
            self.padded.y.cast_signed() - self.pad[0].cast_signed(),
        ]
    }

    /// Kích thước vùng padded (kể cả pad ảo): `(core.w + 2*halo, core.h + 2*halo)`.
    #[must_use]
    pub const fn padded_extent(&self) -> [u32; 2] {
        [
            self.pad[3] + self.padded.w + self.pad[1],
            self.pad[0] + self.padded.h + self.pad[2],
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TilePlan {
    pub tiles: Vec<TileRect>,
    pub tile: u32,
    pub halo: u32,
}

impl TilePlan {
    /// Chia `roi` (đã cắt theo `image_w × image_h`) thành lưới tile kích thước `tile` với `halo`.
    /// Nếu `tile == 0` thì gom toàn bộ `roi` thành 1 tile duy nhất (dùng cho half-size).
    #[must_use]
    pub fn new(image_w: u32, image_h: u32, roi: Roi, tile: u32, halo: u32, cfa: &Cfa) -> Self {
        let x0 = roi.x.min(image_w);
        let y0 = roi.y.min(image_h);
        let x1 = roi.x.saturating_add(roi.w).min(image_w);
        let y1 = roi.y.saturating_add(roi.h).min(image_h);
        if x0 >= x1 || y0 >= y1 {
            return Self {
                tiles: Vec::new(),
                tile,
                halo,
            };
        }
        let step_x = if tile == 0 { x1 - x0 } else { tile };
        let step_y = if tile == 0 { y1 - y0 } else { tile };
        let period = cfa.period_u32();

        let nx = (x1 - x0).div_ceil(step_x) as usize;
        let ny = (y1 - y0).div_ceil(step_y) as usize;
        let mut tiles = Vec::with_capacity(nx.saturating_mul(ny));

        let mut cy = y0;
        while cy < y1 {
            let ch = (y1 - cy).min(step_y);
            let py0 = cy.saturating_sub(halo);
            let py1 = cy.saturating_add(ch).saturating_add(halo).min(image_h);
            let pad_top = halo.saturating_sub(cy - py0);
            let pad_bottom = halo.saturating_sub(py1 - (cy + ch));

            let mut cx = x0;
            while cx < x1 {
                let cw = (x1 - cx).min(step_x);
                let px0 = cx.saturating_sub(halo);
                let px1 = cx.saturating_add(cw).saturating_add(halo).min(image_w);
                let pad_left = halo.saturating_sub(cx - px0);
                let pad_right = halo.saturating_sub(px1 - (cx + cw));

                tiles.push(TileRect {
                    core: Roi {
                        x: cx,
                        y: cy,
                        w: cw,
                        h: ch,
                    },
                    padded: Roi {
                        x: px0,
                        y: py0,
                        w: px1 - px0,
                        h: py1 - py0,
                    },
                    pad: [pad_top, pad_right, pad_bottom, pad_left],
                    cfa_phase: (
                        u8::try_from(py0 % period).unwrap_or(0),
                        u8::try_from(px0 % period).unwrap_or(0),
                    ),
                });
                cx += cw;
            }
            cy += ch;
        }

        Self { tiles, tile, halo }
    }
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

    // TC-UNIT-PIPE-004: proptest phủ kín, không chồng, halo >= H_algo, pha CFA khớp Cfa::shifted
    proptest! {
        #[test]
        fn tile_plan_covers_roi_without_overlap(
            image_w in 12u32..256,
            image_h in 12u32..256,
            rx in 0u32..128,
            ry in 0u32..128,
            rw in 1u32..256,
            rh in 1u32..256,
            tile in 1u32..128,
            halo in 0u32..32,
            use_xtrans in any::<bool>(),
        ) {
            let cfa = if use_xtrans { &XTRANS } else { &RGGB };
            let roi = Roi { x: rx, y: ry, w: rw, h: rh };
            let plan = TilePlan::new(image_w, image_h, roi, tile, halo, cfa);

            let cx0 = rx.min(image_w);
            let cy0 = ry.min(image_h);
            let cx1 = rx.saturating_add(rw).min(image_w);
            let cy1 = ry.saturating_add(rh).min(image_h);
            let exp_w = cx1.saturating_sub(cx0);
            let exp_h = cy1.saturating_sub(cy0);

            if exp_w == 0 || exp_h == 0 {
                prop_assert!(plan.tiles.is_empty());
                return Ok(());
            }

            let mut covered = vec![0u8; (exp_w * exp_h) as usize];
            let period = cfa.period_u32();

            for t in &plan.tiles {
                prop_assert!(t.core.w > 0 && t.core.h > 0);
                prop_assert!(t.core.w <= tile && t.core.h <= tile);
                prop_assert!(t.core.x >= cx0 && t.core.x + t.core.w <= cx1);
                prop_assert!(t.core.y >= cy0 && t.core.y + t.core.h <= cy1);

                // Phủ kín & không chồng
                for y in t.core.y..(t.core.y + t.core.h) {
                    for x in t.core.x..(t.core.x + t.core.w) {
                        let idx = ((y - cy0) * exp_w + (x - cx0)) as usize;
                        covered[idx] += 1;
                    }
                }

                // padded == (core ± halo) ∩ image
                let want_px0 = t.core.x.saturating_sub(halo);
                let want_py0 = t.core.y.saturating_sub(halo);
                let want_px1 = (t.core.x + t.core.w + halo).min(image_w);
                let want_py1 = (t.core.y + t.core.h + halo).min(image_h);
                prop_assert_eq!(t.padded.x, want_px0);
                prop_assert_eq!(t.padded.y, want_py0);
                prop_assert_eq!(t.padded.w, want_px1 - want_px0);
                prop_assert_eq!(t.padded.h, want_py1 - want_py0);

                // Tổng kích thước padded + pad ảo = core + 2*halo
                prop_assert_eq!(t.padded_extent(), [t.core.w + 2 * halo, t.core.h + 2 * halo]);
                prop_assert_eq!(
                    t.tile_origin(),
                    [
                        t.core.x.cast_signed() - halo.cast_signed(),
                        t.core.y.cast_signed() - halo.cast_signed()
                    ]
                );

                // Pha CFA khớp Cfa::shifted
                prop_assert_eq!(
                    t.cfa_phase,
                    (
                        u8::try_from(t.padded.y % period).unwrap(),
                        u8::try_from(t.padded.x % period).unwrap()
                    )
                );
                let shifted = cfa.shifted(t.padded.y, t.padded.x);
                prop_assert_eq!(shifted.color_at(0, 0), cfa.color_at(t.padded.y, t.padded.x));
            }

            prop_assert!(covered.iter().all(|&c| c == 1), "ROI must be covered exactly once");
        }
    }

    // TC-UNIT-PIPE-004: tile = 0 (toàn ROI trong 1 tile) và ROI rỗng
    #[test]
    fn tile_plan_special_cases() {
        let full = Roi {
            x: 0,
            y: 0,
            w: 64,
            h: 48,
        };
        let single = TilePlan::new(64, 48, full, 0, 8, &RGGB);
        assert_eq!(single.tiles.len(), 1);
        assert_eq!(single.tiles[0].core, full);
        assert_eq!(single.tiles[0].padded, full);
        assert_eq!(single.tiles[0].pad, [8, 8, 8, 8]);

        let empty = TilePlan::new(
            64,
            48,
            Roi {
                x: 64,
                y: 0,
                w: 10,
                h: 10,
            },
            32,
            8,
            &RGGB,
        );
        assert!(empty.tiles.is_empty());
    }
}
