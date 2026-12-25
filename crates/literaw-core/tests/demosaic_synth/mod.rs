//! Mosaic → demosaic ảnh tổng hợp, dùng chung cho `denoise_demosaic` và `detail_preview`.

use literaw_core::nodes::demosaic::DemosaicAlgo;
use literaw_core::nodes::demosaic::hq::hq_cpu;
use literaw_core::nodes::demosaic::markesteijn::{markesteijn1_cpu, markesteijn3_cpu};
use literaw_core::nodes::demosaic::normalize::NormMosaic;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::rcd::rcd_cpu;
use literaw_testkit::mosaic_synth::{Pattern, remosaic};

type Px = [f32; 3];

/// Lấy mẫu CFA rồi demosaic; kernel chạy trên dữ liệu đã nhân `wb` như sau N01.
pub fn demosaic(algo: DemosaicAlgo, rgb: &[Px], (w, h): (usize, usize), wb: Px) -> Vec<Px> {
    let balanced: Vec<Px> = rgb
        .iter()
        .map(|p| std::array::from_fn(|c| p[c] * wb[c]))
        .collect();
    let bayer = matches!(algo, DemosaicAlgo::Rcd | DemosaicAlgo::Hq);
    let pattern = if bayer {
        Pattern::Rggb
    } else {
        Pattern::XTrans0
    };
    let c = |x, y| pattern.color_at(x, y) as u8;
    let cfa = if bayer {
        Cfa::Bayer([[c(0, 0), c(1, 0)], [c(0, 1), c(1, 1)]])
    } else {
        Cfa::XTrans(std::array::from_fn(|y| std::array::from_fn(|x| c(x, y))))
    };
    let m = NormMosaic {
        data: &remosaic(&balanced, w, h, pattern),
        width: w as u32,
        height: h as u32,
        cfa: &cfa,
        wb_ref: wb,
    };
    let out = match algo {
        DemosaicAlgo::Rcd => rcd_cpu(&m).expect("rcd"),
        DemosaicAlgo::Hq => hq_cpu(&m).expect("hq"),
        DemosaicAlgo::Markesteijn1 => markesteijn1_cpu(&m).expect("m1"),
        DemosaicAlgo::Markesteijn3 => markesteijn3_cpu(&m).expect("m3"),
        DemosaicAlgo::HalfSize => unreachable!("half-size không cùng cỡ"),
    };
    out.iter()
        .map(|p| std::array::from_fn(|c| p[c] / wb[c]))
        .collect()
}
