//! SYN-LINES: cảnh chân dung tổng hợp trước khung cửa dọc (0,05·W, 0,2·W, 0,5·W) và đường chéo,
//! kèm các vạch tương phản trên mặt/cổ/vai để kiểm tra loại người (AC-R05-09, SPEC-R05).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used
)]

use std::sync::Arc;

use literaw_ai::face::{Affine2, regions as r};
use literaw_ai::parsing::{MaskPlane, MaskSource};

/// Đoạn thẳng chuẩn trong toạ độ pixel ảnh analysis.
#[derive(Debug, Clone, Copy)]
pub struct TruthLine {
    pub name: &'static str,
    pub a: [f64; 2],
    pub b: [f64; 2],
}

/// Cảnh SYN-LINES hoàn chỉnh cho test phát hiện đoạn thẳng, độ cong và `protect_lines`.
pub struct SynLinesScene {
    pub w: u32,
    pub h: u32,
    pub export_w: u32,
    pub export_h: u32,
    pub analysis_to_export: f64,
    pub luma: Vec<f32>,
    pub person_mask: MaskPlane,
    pub landmarks_analysis: Vec<[f64; 3]>,
    pub landmarks_export: Vec<[f64; 3]>,
    pub bg_lines: Vec<TruthLine>,
    pub person_lines: Vec<TruthLine>,
}

/// Dựng cảnh SYN-LINES từ `canonical_face` (export px, gốc ở tâm đầu, như `syn_face::canonical`).
///
/// Mặc định `export = 6000×4000`, `analysis = 2048×1365` (cạnh dài 2048 như SPEC-R05 §5).
#[must_use]
pub fn build(
    canonical_face: &[[f64; 3]],
    w: u32,
    h: u32,
    export_w: u32,
    export_h: u32,
) -> SynLinesScene {
    build_with_near_line(canonical_face, w, h, export_w, export_h, 0.05)
}

/// Thay khoảng cách của cửa gần nhất (đơn vị face_w) để đo CHG-0098.
#[must_use]
pub fn build_with_near_line(
    canonical_face: &[[f64; 3]],
    w: u32,
    h: u32,
    export_w: u32,
    export_h: u32,
    near_gap: f64,
) -> SynLinesScene {
    let analysis_to_export = f64::from(export_w) / f64::from(w);
    let export_to_analysis = 1.0 / analysis_to_export;

    // Đặt tâm mặt tại (0,50·W_img, 0,43·H_img) để chừa đủ chỗ cho cổ và nền hai bên.
    let center = [0.50 * f64::from(export_w), 0.43 * f64::from(export_h)];
    let landmarks_export: Vec<[f64; 3]> = canonical_face
        .iter()
        .map(|&[x, y, z]| [x + center[0], y + center[1], z])
        .collect();
    let landmarks_analysis: Vec<[f64; 3]> = landmarks_export
        .iter()
        .map(|&[x, y, z]| {
            [
                x * export_to_analysis,
                y * export_to_analysis,
                z * export_to_analysis,
            ]
        })
        .collect();

    let pt = |i: u16| {
        let p = landmarks_analysis[usize::from(i)];
        [p[0], p[1]]
    };
    let face_w = hypot2(pt(r::CHEEK_LEFT), pt(r::CHEEK_RIGHT));
    let chin = pt(152);
    let forehead = pt(r::FACE_OVAL[0]);
    let face_h = hypot2(forehead, chin);
    let face_cx = r::FACE_OVAL.iter().map(|&i| pt(i)[0]).sum::<f64>() / r::FACE_OVAL.len() as f64;

    let face_oval: Vec<[f64; 2]> = r::FACE_OVAL.iter().map(|&i| pt(i)).collect();
    let face_left = face_oval.iter().map(|p| p[0]).fold(f64::MAX, f64::min);
    let face_right = face_oval.iter().map(|p| p[0]).fold(f64::MIN, f64::max);

    let wf = f64::from(w);
    let hf = f64::from(h);

    // Khung cửa dọc cách viền mặt 0,05·W (phải), 0,2·W (trái), 0,5·W (phải).
    let x_005 = (face_right + near_gap * face_w).round();
    let x_020 = (face_left - 0.20 * face_w).round();
    let x_050 = (face_right + 0.50 * face_w).round();

    let y_top = 0.0;
    let y_bot = f64::from(h - 1);
    let (diag_a, diag_normal, diag_truth) = diagonal_line(face_left, face_w, x_020, wf, hf, y_bot);

    // Đường trên người (không được coi là đường nền):
    // 1) trong mặt, 2) trong dải cổ hình học, 3) trên vai ngoài dải cổ (chỉ MaskClass::Person phủ).
    let stripes = PersonStripes {
        face_x: face_cx.round(),
        neck_x: (face_cx + 0.15 * face_w).round(),
        neck_y0: (chin[1] + 0.06 * face_h).round(),
        neck_y1: (chin[1] + 0.48 * face_h).min(hf - 10.0).round(),
        shoulder_x: (face_cx - 0.66 * face_w).max(0.05 * wf).round(),
        shoulder_y0: (chin[1] + 0.28 * face_h).round(),
        shoulder_y1: (hf - 10.0).round(),
    };

    let n = (w as usize) * (h as usize);
    let mut luma = vec![0.78f32; n];
    let mut person_u8 = vec![0u8; n];
    render_background(&mut luma, w, h, x_020, x_005, x_050, diag_a, diag_normal);
    render_person(
        &mut luma,
        &mut person_u8,
        w,
        h,
        &face_oval,
        chin[1],
        face_cx,
        face_w,
        face_h,
        &stripes,
    );

    let person_mask = MaskPlane::new(
        w,
        h,
        Affine2 {
            m: [[1.0 / w as f32, 0.0, 0.0], [0.0, 1.0 / h as f32, 0.0]],
        },
        Arc::from(person_u8),
        0.95,
        MaskSource::Segmenter,
    );

    let (bg_lines, person_lines) = build_truth_lines(
        [x_005, x_020, x_050],
        [y_top, y_bot],
        diag_truth,
        forehead[1],
        chin[1],
        face_h,
        &stripes,
    );

    SynLinesScene {
        w,
        h,
        export_w,
        export_h,
        analysis_to_export,
        luma,
        person_mask,
        landmarks_analysis,
        landmarks_export,
        bg_lines,
        person_lines,
    }
}

fn diagonal_line(
    face_left: f64,
    face_w: f64,
    x_020: f64,
    wf: f64,
    hf: f64,
    y_bot: f64,
) -> ([f64; 2], [f64; 2], [[f64; 2]; 2]) {
    let diag_a = [
        (face_left - 0.58 * face_w).max(0.04 * wf),
        (0.08 * hf).round(),
    ];
    let diag_b = [
        (face_left - 0.24 * face_w).max(0.10 * wf),
        (0.40 * hf).round(),
    ];
    let delta = [diag_b[0] - diag_a[0], diag_b[1] - diag_a[1]];
    let len = delta[0].hypot(delta[1]);
    let normal = [-delta[1] / len, delta[0] / len];
    let at_x = |x: f64| diag_a[1] + (x - diag_a[0]) * delta[1] / delta[0];
    let x0 = if at_x(0.0) >= 0.0 {
        0.0
    } else {
        diag_a[0] - diag_a[1] * delta[0] / delta[1]
    };
    let x1 = if at_x(x_020) <= y_bot {
        x_020
    } else {
        diag_a[0] + (y_bot - diag_a[1]) * delta[0] / delta[1]
    };
    (diag_a, normal, [[x0, at_x(x0)], [x1, at_x(x1)]])
}

fn build_truth_lines(
    xs: [f64; 3],
    ys: [f64; 2],
    diag: [[f64; 2]; 2],
    forehead_y: f64,
    chin_y: f64,
    face_h: f64,
    stripes: &PersonStripes,
) -> (Vec<TruthLine>, Vec<TruthLine>) {
    let bg = vec![
        TruthLine {
            name: "door_005w",
            a: [xs[0], ys[0]],
            b: [xs[0], ys[1]],
        },
        TruthLine {
            name: "door_020w",
            a: [xs[1], ys[0]],
            b: [xs[1], ys[1]],
        },
        TruthLine {
            name: "door_050w",
            a: [xs[2], ys[0]],
            b: [xs[2], ys[1]],
        },
        TruthLine {
            name: "diagonal",
            a: diag[0],
            b: diag[1],
        },
    ];
    let person = vec![
        TruthLine {
            name: "face_stripe",
            a: [stripes.face_x, forehead_y + 0.1 * face_h],
            b: [stripes.face_x, chin_y - 0.1 * face_h],
        },
        TruthLine {
            name: "neck_stripe",
            a: [stripes.neck_x, stripes.neck_y0],
            b: [stripes.neck_x, stripes.neck_y1],
        },
        TruthLine {
            name: "shoulder_stripe",
            a: [stripes.shoulder_x, stripes.shoulder_y0],
            b: [stripes.shoulder_x, stripes.shoulder_y1],
        },
    ];
    (bg, person)
}

struct PersonStripes {
    face_x: f64,
    neck_x: f64,
    neck_y0: f64,
    neck_y1: f64,
    shoulder_x: f64,
    shoulder_y0: f64,
    shoulder_y1: f64,
}

#[allow(clippy::too_many_arguments)]
fn render_background(
    luma: &mut [f32],
    w: u32,
    h: u32,
    x_020: f64,
    x_005: f64,
    x_050: f64,
    diag_a: [f64; 2],
    diag_normal: [f64; 2],
) {
    for y in 0..h {
        let yf = f64::from(y);
        let row = (y as usize) * (w as usize);
        for x in 0..w {
            let xf = f64::from(x);
            let mut v = 0.78f32;
            if xf < x_020 {
                v = 0.30;
                let signed = (xf - diag_a[0]) * diag_normal[0] + (yf - diag_a[1]) * diag_normal[1];
                if signed < 0.0 {
                    v = 0.62;
                }
            } else if xf >= x_005 && xf < x_050 {
                v = 0.28;
            }
            luma[row + x as usize] = v;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_person(
    luma: &mut [f32],
    person_u8: &mut [u8],
    w: u32,
    h: u32,
    face_oval: &[[f64; 2]],
    chin_y: f64,
    face_cx: f64,
    face_w: f64,
    face_h: f64,
    stripes: &PersonStripes,
) {
    let neck_half_w = 0.42 * face_w;
    let shoulder_half_w = 0.78 * face_w;
    let shoulder_top = chin_y + 0.22 * face_h;
    for y in 0..h {
        let yf = f64::from(y);
        let row = (y as usize) * (w as usize);
        for x in 0..w {
            let xf = f64::from(x);
            let in_face = point_in_poly([xf, yf], face_oval);
            let in_neck = yf >= chin_y - 0.08 * face_h
                && yf <= chin_y + 0.55 * face_h
                && (xf - face_cx).abs() <= neck_half_w;
            let in_shoulder = yf >= shoulder_top && (xf - face_cx).abs() <= shoulder_half_w;
            if in_face || in_neck || in_shoulder {
                person_u8[row + x as usize] = 255;
                let mut v = 0.56f32;
                if in_face && xf >= stripes.face_x {
                    v = 0.22;
                } else if in_neck
                    && !in_face
                    && yf >= stripes.neck_y0
                    && yf <= stripes.neck_y1
                    && xf >= stripes.neck_x
                {
                    v = 0.18;
                } else if in_shoulder && !in_face && !in_neck && xf <= stripes.shoulder_x {
                    v = 0.20;
                }
                luma[row + x as usize] = v;
            }
        }
    }
}

fn hypot2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn point_in_poly(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if ((a[1] > p[1]) != (b[1] > p[1]))
            && (p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0])
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}
