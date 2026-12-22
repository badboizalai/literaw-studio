//! Sinh `regions.rs`, `regions.json` và overlay PNG từ bảng kết nối + canonical model MediaPipe
//! (Apache-2.0, commit `4cf89a70942ca3252e46ace7e4552f53be9bef2e` = v0.10.14, xem `data/`).
//! Chạy: `cargo run -p gen-landmark-regions`.

#![allow(clippy::many_single_char_names)] // hình học: a, b, o, x, y

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};

const CONNECTIONS: &str = include_str!("../data/face_mesh_connections.py");
const OBJ: &str = include_str!("../data/canonical_face_model.obj");
const COMMIT: &str = "4cf89a70942ca3252e46ace7e4552f53be9bef2e";

/// Chọn tay trên canonical model (MediaPipe không công bố tập cho các vùng này);
/// test bất biến + overlay do Imaging duyệt là cách kiểm.
const NOSTRIL_RIGHT: [u16; 5] = [20, 60, 75, 166, 79];
const NOSTRIL_LEFT: [u16; 5] = [250, 290, 305, 392, 309];
const PATCH_RIGHT: [u16; 3] = [101, 50, 205];
const PATCH_LEFT: [u16; 3] = [330, 280, 425];
const PATCH_FOREHEAD: [u16; 4] = [108, 151, 337, 9];

type P = [f32; 2];

struct Regions {
    polygons: Vec<(&'static str, Vec<u16>)>,
    lids: [Vec<u16>; 2],
    iris: [(u16, Vec<u16>); 2],
    cheek: [u16; 2],
    outer_corner: [u16; 2],
    nme34: Vec<(&'static str, u16)>,
}

fn vertices() -> Result<Vec<P>> {
    let v = OBJ
        .lines()
        .filter_map(|l| l.strip_prefix("v "))
        .map(|l| {
            let n: Vec<f32> = l
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<_, _>>()?;
            ensure!(n.len() == 3, "đỉnh hỏng: {l}");
            Ok([n[0], -n[1]]) // y hướng xuống như ảnh
        })
        .collect::<Result<Vec<P>>>()?;
    ensure!(v.len() == 468, "canonical model phải có 468 đỉnh");
    Ok(v)
}

fn edges(name: &str) -> Result<Vec<(u16, u16)>> {
    let start = CONNECTIONS
        .find(&format!("{name} = frozenset(["))
        .with_context(|| format!("thiếu {name}"))?;
    let body = &CONNECTIONS[start..];
    let body = &body[body.find('[').context("thiếu [")? + 1..body.find("])").context("thiếu ]")?];
    let n: Vec<u16> = body
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    ensure!(
        !n.is_empty() && n.len().is_multiple_of(2),
        "{name}: cạnh lẻ"
    );
    Ok(n.chunks(2).map(|c| (c[0], c[1])).collect())
}

/// Nối cạnh thành các đường: thành phần hở bắt đầu từ đầu mút, vòng kín từ chỉ số nhỏ nhất.
fn paths(edges: &[(u16, u16)]) -> Result<Vec<(Vec<u16>, bool)>> {
    let mut adj: BTreeMap<u16, BTreeSet<u16>> = BTreeMap::new();
    for &(a, b) in edges {
        adj.entry(a).or_default().insert(b);
        adj.entry(b).or_default().insert(a);
    }
    ensure!(adj.values().all(|n| n.len() <= 2), "đồ thị rẽ nhánh");
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let ends = adj.iter().filter(|(_, n)| n.len() == 1);
    for &start in ends.chain(adj.iter()).map(|(k, _)| k) {
        if seen.contains(&start) {
            continue;
        }
        let closed = adj[&start].len() == 2;
        let mut path = vec![start];
        seen.insert(start);
        while let Some(&next) = adj[path.last().context("rỗng")?]
            .iter()
            .find(|n| !seen.contains(n))
        {
            seen.insert(next);
            path.push(next);
        }
        out.push((path, closed));
    }
    Ok(out)
}

fn rings(name: &str, count: usize) -> Result<Vec<Vec<u16>>> {
    let p = paths(&edges(name)?)?;
    if p.len() != count || p.iter().any(|(_, closed)| !closed) {
        bail!("{name}: không tạo được {count} vòng kín");
    }
    Ok(p.into_iter().map(|(r, _)| r).collect())
}

fn mean_y(v: &[P], idx: &[u16]) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let n = idx.len() as f32;
    idx.iter().map(|&i| v[usize::from(i)][1]).sum::<f32>() / n
}

/// Đỉnh có khoá lớn nhất.
fn pick(idx: impl IntoIterator<Item = u16>, key: impl Fn(u16) -> f32) -> Result<u16> {
    idx.into_iter()
        .max_by(|&a, &b| key(a).total_cmp(&key(b)))
        .context("tập rỗng")
}

/// Tách vòng tại hai điểm ngoài cùng theo x → (cung trên, cung dưới), đều đi từ trái ảnh sang phải.
fn split_at_corners(v: &[P], ring: &[u16]) -> Result<(Vec<u16>, Vec<u16>)> {
    let x = |i: u16| v[usize::from(i)][0];
    let (lo, hi) = (
        pick(ring.iter().copied(), |i| -x(i))?,
        pick(ring.iter().copied(), x)?,
    );
    let mut r = ring.to_vec();
    let start = r.iter().position(|&i| i == lo).context("góc")?;
    r.rotate_left(start);
    let k = r.iter().position(|&i| i == hi).context("góc")?;
    let a = r[..=k].to_vec();
    let mut b = r[k..].to_vec();
    b.push(lo);
    b.reverse();
    Ok(if mean_y(v, &a) < mean_y(v, &b) {
        (a, b)
    } else {
        (b, a)
    })
}

/// Lông mày là 2 đường hở (cạnh trên, cạnh dưới) → (vòng kín, cạnh trên từ ngoài vào trong).
fn brow(v: &[P], name: &str) -> Result<(Vec<u16>, Vec<u16>)> {
    let mut p: Vec<Vec<u16>> = paths(&edges(name)?)?.into_iter().map(|(r, _)| r).collect();
    ensure!(p.len() == 2, "{name}: cần 2 đường");
    for r in &mut p {
        // ngoài (xa trục giữa) → trong
        if v[usize::from(r[0])][0].abs() < v[usize::from(r[r.len() - 1])][0].abs() {
            r.reverse();
        }
    }
    p.sort_by(|a, b| mean_y(v, a).total_cmp(&mean_y(v, b)));
    let mut ring = p[0].clone();
    ring.extend(p[1].iter().rev());
    Ok((ring, p.swap_remove(0)))
}

/// Bao lồi (monotone chain).
fn hull(v: &[P], mut idx: Vec<u16>) -> Vec<u16> {
    let at = |i: u16| v[usize::from(i)];
    idx.sort_by(|&a, &b| {
        at(a)[0]
            .total_cmp(&at(b)[0])
            .then(at(a)[1].total_cmp(&at(b)[1]))
    });
    let half = |it: &mut dyn Iterator<Item = u16>| {
        let mut h: Vec<u16> = Vec::new();
        for i in it {
            while h.len() >= 2 {
                let (o, a, b) = (at(h[h.len() - 2]), at(h[h.len() - 1]), at(i));
                if (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]) > 0.0 {
                    break;
                }
                h.pop();
            }
            h.push(i);
        }
        h.pop();
        h
    };
    let mut out = half(&mut idx.iter().copied());
    out.extend(half(&mut idx.iter().rev().copied()));
    out
}

#[allow(clippy::too_many_lines)] // một bảng khai báo tuần tự
fn build(v: &[P]) -> Result<Regions> {
    let x = |i: u16| v[usize::from(i)][0];
    let y = |i: u16| v[usize::from(i)][1];
    let oval = rings("FACEMESH_FACE_OVAL", 1)?.remove(0);
    // MediaPipe LEFT/RIGHT theo chủ thể; [0] = left, [1] = right trong mọi mảng cặp.
    let eye_l = rings("FACEMESH_LEFT_EYE", 1)?.remove(0);
    let eye_r = rings("FACEMESH_RIGHT_EYE", 1)?.remove(0);
    let (brow_l, brow_top_l) = brow(v, "FACEMESH_LEFT_EYEBROW")?;
    let (brow_r, brow_top_r) = brow(v, "FACEMESH_RIGHT_EYEBROW")?;

    let mut lips = rings("FACEMESH_LIPS", 2)?;
    let width = |r: &[u16]| {
        r.iter().map(|&i| x(i)).fold(f32::MIN, f32::max)
            - r.iter().map(|&i| x(i)).fold(f32::MAX, f32::min)
    };
    lips.sort_by(|a, b| width(b).total_cmp(&width(a)));
    let (outer_up, outer_low) = split_at_corners(v, &lips[0])?;
    let (inner_up, inner_low) = split_at_corners(v, &lips[1])?;
    let join = |a: &[u16], b: &[u16]| {
        a.iter()
            .chain(b.iter().rev())
            .copied()
            .collect::<Vec<u16>>()
    };

    let (up_l, low_l) = split_at_corners(v, &eye_l)?;
    let (up_r, low_r) = split_at_corners(v, &eye_r)?;
    // giữa mí = đỉnh gần trung điểm hai khóe nhất theo x
    let mid = |arc: &[u16]| {
        let m = f32::midpoint(x(arc[0]), x(arc[arc.len() - 1]));
        pick(arc.iter().copied(), |i| -(x(i) - m).abs())
    };

    let nose: Vec<u16> = edges("FACEMESH_NOSE")?
        .into_iter()
        .flat_map(|(a, b)| [a, b])
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let midline: Vec<u16> = nose
        .iter()
        .copied()
        .filter(|&i| x(i).abs() < 1e-3)
        .collect();
    let z: Vec<f32> = OBJ
        .lines()
        .filter_map(|l| l.strip_prefix("v "))
        .map(|l| {
            l.split_whitespace()
                .nth(2)
                .context("z")?
                .parse()
                .context("z")
        })
        .collect::<Result<_>>()?;
    let tip = pick(midline.iter().copied(), |i| z[usize::from(i)])?;
    let nasion = pick(midline.iter().copied(), |i| -y(i))?;
    let subnasale = pick(midline.iter().copied(), y)?;
    let ala_l = pick(nose.iter().copied(), x)?;
    let ala_r = pick(nose.iter().copied(), |i| -x(i))?;

    // cheek = đỉnh oval rộng nhất dưới mí dưới và trên chóp mũi (tầm gò má)
    let lid_y = low_l.iter().map(|&i| y(i)).fold(f32::MIN, f32::max);
    let band = || {
        oval.iter()
            .copied()
            .filter(|&i| y(i) > lid_y && y(i) < y(tip))
    };
    let cheek = [pick(band(), x)?, pick(band(), |i| -x(i))?];

    let mouth_mid = |arc: &[u16]| {
        arc.iter()
            .copied()
            .find(|&i| x(i).abs() < 1e-3)
            .context("giữa môi")
    };
    let side = |i: u16| pick(oval.iter().copied(), |j| -(x(i) - x(j)).hypot(y(i) - y(j)));
    // viền hàm: 2 điểm đối xứng mỗi bên ngoài gò má
    let (jaw_l, jaw_r) = (side(361)?, side(132)?);
    let (chin_l, chin_r) = (side(379)?, side(150)?);

    let iris = |name: &str| -> Result<(u16, Vec<u16>)> {
        let ring = rings(name, 1)?.remove(0);
        // tâm không có trong bảng cạnh: là chỉ số ngay trước 4 điểm biên
        let center = ring.iter().min().context("iris")? - 1;
        Ok((center, ring))
    };
    let iris = [iris("FACEMESH_LEFT_IRIS")?, iris("FACEMESH_RIGHT_IRIS")?];

    let nme34 = vec![
        ("eye_right_outer", up_r[0]),
        ("eye_right_inner", up_r[up_r.len() - 1]),
        ("eye_left_inner", up_l[0]),
        ("eye_left_outer", up_l[up_l.len() - 1]),
        ("lid_right_upper", mid(&up_r)?),
        ("lid_right_lower", mid(&low_r)?),
        ("lid_left_upper", mid(&up_l)?),
        ("lid_left_lower", mid(&low_l)?),
        ("iris_right", iris[1].0),
        ("iris_left", iris[0].0),
        ("brow_right_outer", brow_top_r[0]),
        ("brow_right_mid", brow_top_r[brow_top_r.len() / 2]),
        ("brow_right_inner", brow_top_r[brow_top_r.len() - 1]),
        ("brow_left_outer", brow_top_l[0]),
        ("brow_left_mid", brow_top_l[brow_top_l.len() / 2]),
        ("brow_left_inner", brow_top_l[brow_top_l.len() - 1]),
        ("mouth_corner_right", outer_up[0]),
        ("mouth_corner_left", outer_up[outer_up.len() - 1]),
        ("lip_upper_outer_mid", mouth_mid(&outer_up)?),
        ("lip_upper_inner_mid", mouth_mid(&inner_up)?),
        ("lip_lower_inner_mid", mouth_mid(&inner_low)?),
        ("lip_lower_outer_mid", mouth_mid(&outer_low)?),
        ("nose_tip", tip),
        ("nose_ala_right", ala_r),
        ("nose_ala_left", ala_l),
        ("nasion", nasion),
        ("subnasale", subnasale),
        ("chin", pick(oval.iter().copied(), y)?),
        ("cheek_right", cheek[1]),
        ("cheek_left", cheek[0]),
        ("jaw_right", jaw_r),
        ("jaw_left", jaw_l),
        ("jaw_low_right", chin_r),
        ("jaw_low_left", chin_l),
    ];

    Ok(Regions {
        outer_corner: [up_l[up_l.len() - 1], up_r[0]],
        polygons: vec![
            ("face_oval", oval),
            ("eye_left", eye_l),
            ("eye_right", eye_r),
            ("brow_left", brow_l),
            ("brow_right", brow_r),
            ("lips_outer", lips[0].clone()),
            ("lips_inner", lips[1].clone()),
            ("lip_upper", join(&outer_up, &inner_up)),
            ("lip_lower", join(&outer_low, &inner_low)),
            ("nose", hull(v, nose)),
            ("nostril_left", NOSTRIL_LEFT.to_vec()),
            ("nostril_right", NOSTRIL_RIGHT.to_vec()),
            ("skin_patch_left", PATCH_LEFT.to_vec()),
            ("skin_patch_right", PATCH_RIGHT.to_vec()),
            ("skin_patch_forehead", PATCH_FOREHEAD.to_vec()),
        ],
        lids: [low_l, low_r],
        iris,
        cheek,
        nme34,
    })
}

fn rust_source(r: &Regions) -> String {
    let mut s = format!(
        "// @generated bởi tools/gen-landmark-regions — không sửa tay.\n\
         // Nguồn: MediaPipe (Apache-2.0, Copyright The MediaPipe Authors), commit {COMMIT}.\n\
         //! Vùng landmark có tên trên 478 điểm Face Mesh; trái/phải theo chủ thể.\n"
    );
    let mut item = |name: &str, ty: &str, val: String| {
        let _ = write!(s, "\n#[rustfmt::skip]\npub const {name}: {ty} = {val};\n");
    };
    for (name, idx) in &r.polygons {
        item(&name.to_uppercase(), "&[u16]", format!("&{idx:?}"));
    }
    let names: Vec<String> = r
        .polygons
        .iter()
        .map(|(n, _)| format!("(\"{n}\", {})", n.to_uppercase()))
        .collect();
    item(
        "POLYGONS",
        "&[(&str, &[u16])]",
        format!("&[{}]", names.join(", ")),
    );
    for (k, side) in ["LEFT", "RIGHT"].iter().enumerate() {
        item(
            &format!("UNDER_EYE_LID_{side}"),
            "&[u16]",
            format!("&{:?}", r.lids[k]),
        );
        item(
            &format!("IRIS_{side}_CENTER"),
            "u16",
            r.iris[k].0.to_string(),
        );
        item(
            &format!("IRIS_{side}_RING"),
            "&[u16]",
            format!("&{:?}", r.iris[k].1),
        );
        item(&format!("CHEEK_{side}"), "u16", r.cheek[k].to_string());
        item(
            &format!("EYE_CORNER_OUTER_{side}"),
            "u16",
            r.outer_corner[k].to_string(),
        );
    }
    item(
        "NME34",
        "&[(&str, u16)]",
        format!("&{:?}", r.nme34).replace('\'', "\""),
    );
    let pick = |f: &dyn Fn(&str) -> bool| -> String {
        let v: Vec<u16> = r.nme34.iter().filter(|(n, _)| f(n)).map(|p| p.1).collect();
        format!("&{v:?}")
    };
    item(
        "NME_EYE",
        "&[u16]",
        pick(&|n| n.starts_with("eye_") || n.starts_with("lid_")),
    );
    item(
        "NME_LIPS",
        "&[u16]",
        pick(&|n| n.starts_with("mouth_") || n.starts_with("lip_")),
    );
    s.push_str(
        "
/// Dải dưới mắt (`under_eye_*`): mí dưới + chính nó dịch xuống 0,25·IOD theo trục \"xuống\" của mặt.
/// `points` là 478 landmark (pixel, y hướng xuống); `lid` là `UNDER_EYE_LID_*`.
#[must_use]
pub fn under_eye(points: &[[f32; 2]], lid: &[u16]) -> Vec<[f32; 2]> {
    let r = points[usize::from(IRIS_RIGHT_CENTER)];
    let l = points[usize::from(IRIS_LEFT_CENTER)];
    // vuông góc với đường hai mắt, độ dài = 0,25·IOD
    let down = [-(l[1] - r[1]) * 0.25, (l[0] - r[0]) * 0.25];
    let top = lid.iter().map(|&i| points[usize::from(i)]);
    let bottom = top.clone().rev().map(|p| [p[0] + down[0], p[1] + down[1]]);
    top.chain(bottom).collect()
}
",
    );
    s
}

/// 468 đỉnh canonical + 10 điểm mống mắt minh hoạ (canonical model không có iris).
fn with_iris(mut v: Vec<P>, r: &Regions) -> Vec<P> {
    v.resize(478, [0.0, 0.0]);
    for (k, eye) in [(0, "eye_left"), (1, "eye_right")] {
        let ring = &r
            .polygons
            .iter()
            .find(|p| p.0 == eye)
            .map_or(&[][..], |p| &p.1);
        #[allow(clippy::cast_precision_loss)]
        let n = ring.len() as f32;
        let c = ring.iter().fold([0.0, 0.0], |a: P, &i| {
            [
                a[0] + v[usize::from(i)][0] / n,
                a[1] + v[usize::from(i)][1] / n,
            ]
        });
        v[usize::from(r.iris[k].0)] = c;
        for (&i, d) in r.iris[k]
            .1
            .iter()
            .zip([[0.3, 0.0], [0.0, -0.3], [-0.3, 0.0], [0.0, 0.3]])
        {
            v[usize::from(i)] = [c[0] + d[0], c[1] + d[1]];
        }
    }
    v
}

fn json(v: &[P], r: &Regions) -> Result<String> {
    let polygons: serde_json::Map<String, serde_json::Value> = r
        .polygons
        .iter()
        .map(|(n, i)| ((*n).to_string(), serde_json::json!(i)))
        .collect();
    let used: BTreeMap<u16, P> = r
        .polygons
        .iter()
        .flat_map(|p| p.1.iter().copied())
        .chain(r.nme34.iter().map(|p| p.1))
        .map(|i| (i, v[usize::from(i)]))
        .collect();
    let doc = serde_json::json!({
        "source": { "repo": "google-ai-edge/mediapipe", "commit": COMMIT, "license": "Apache-2.0" },
        "polygons": polygons,
        "under_eye_lid": { "left": r.lids[0], "right": r.lids[1] },
        "iris": {
            "left": { "center": r.iris[0].0, "ring": r.iris[0].1 },
            "right": { "center": r.iris[1].0, "ring": r.iris[1].1 },
        },
        "cheek": { "left": r.cheek[0], "right": r.cheek[1] },
        "eye_corner_outer": { "left": r.outer_corner[0], "right": r.outer_corner[1] },
        "nme34": r.nme34,
        "points_xy": used,
    });
    Ok(serde_json::to_string_pretty(&doc)? + "\n")
}

const SIZE: usize = 1000;

fn line(img: &mut [u8], a: P, b: P, rgb: [u8; 3]) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil() as usize + 1;
    for s in 0..=steps {
        #[allow(clippy::cast_precision_loss)]
        let t = s as f32 / steps as f32;
        dot(
            img,
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t],
            0,
            rgb,
        );
    }
}

fn dot(img: &mut [u8], p: P, radius: usize, rgb: [u8; 3]) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (cx, cy) = (p[0].round() as usize, p[1].round() as usize);
    for y in cy.saturating_sub(radius)..=(cy + radius).min(SIZE - 1) {
        for x in cx.saturating_sub(radius)..=(cx + radius).min(SIZE - 1) {
            img[(y * SIZE + x) * 3..][..3].copy_from_slice(&rgb);
        }
    }
}

/// Đỉnh xám, mỗi vùng một màu (left ấm / right lạnh), `under_eye` cam, `nme34` chấm đen.
fn overlay(v: &[P], r: &Regions) -> Result<Vec<u8>> {
    let px = |p: P| [p[0] * 55.0 + 500.0, p[1] * 55.0 + 470.0];
    let mut img = vec![255u8; SIZE * SIZE * 3];
    for &p in &v[..468] {
        dot(&mut img, px(p), 1, [190, 190, 190]);
    }
    let draw = |img: &mut [u8], pts: &[P], rgb| {
        for i in 0..pts.len() {
            line(img, px(pts[i]), px(pts[(i + 1) % pts.len()]), rgb);
        }
    };
    for (name, idx) in &r.polygons {
        let rgb = match name {
            n if n.starts_with("lip_") => [200, 0, 160],
            n if n.ends_with("_left") => [210, 40, 40],
            n if n.ends_with("_right") => [30, 80, 210],
            _ => [20, 140, 60],
        };
        let pts: Vec<P> = idx.iter().map(|&i| v[usize::from(i)]).collect();
        draw(&mut img, &pts, rgb);
    }
    // under_eye dùng cùng công thức với regions.rs
    let (rc, lc) = (v[usize::from(r.iris[1].0)], v[usize::from(r.iris[0].0)]);
    let down = [-(lc[1] - rc[1]) * 0.25, (lc[0] - rc[0]) * 0.25];
    for lid in &r.lids {
        let mut band: Vec<P> = lid.iter().map(|&i| v[usize::from(i)]).collect();
        let bottom: Vec<P> = band
            .iter()
            .rev()
            .map(|p| [p[0] + down[0], p[1] + down[1]])
            .collect();
        band.extend(bottom);
        draw(&mut img, &band, [230, 140, 0]);
    }
    for (_, i) in &r.nme34 {
        dot(&mut img, px(v[usize::from(*i)]), 4, [0, 0, 0]);
    }
    let mut out = Vec::new();
    #[allow(clippy::cast_possible_truncation)]
    let mut enc = png::Encoder::new(&mut out, SIZE as u32, SIZE as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.write_header()?.write_image_data(&img)?;
    Ok(out)
}

/// (đường dẫn từ gốc repo, nội dung) của mọi tệp sinh ra.
fn outputs() -> Result<[(&'static str, Vec<u8>); 3]> {
    let v = vertices()?;
    let r = build(&v)?;
    let v = with_iris(v, &r);
    Ok([
        (
            "crates/literaw-ai/src/face/regions.rs",
            rust_source(&r).into_bytes(),
        ),
        ("testdata/face/regions.json", json(&v, &r)?.into_bytes()),
        ("testdata/face/regions_overlay.png", overlay(&v, &r)?),
    ])
}

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (path, bytes) in outputs()? {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().context("thư mục cha")?)?;
        std::fs::write(&path, bytes)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-FACE-006: snapshot — tệp đã commit đúng bằng đầu ra generator.
    #[test]
    fn committed_outputs_are_current() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for (path, bytes) in outputs()? {
            let on_disk = std::fs::read(root.join(path)).context(path)?;
            // Windows checkout có thể đổi LF → CRLF ở tệp văn bản.
            let same = if Path::new(path).extension().is_some_and(|e| e == "png") {
                on_disk == bytes
            } else {
                String::from_utf8(on_disk)?.replace("\r\n", "\n").as_bytes() == bytes
            };
            assert!(same, "{path} cũ: chạy `cargo run -p gen-landmark-regions`");
        }
        Ok(())
    }
}
