//! T-M01-02 — TC-UNIT-MASK-012: codec nét `lrs1` + raster `zst1`.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::unwrap_used
)]

use literaw_core::mask::stroke_codec::*;
use proptest::prelude::*;

const L0: (f32, f32) = (6000.0, 4000.0);

fn qp(x: u16, y: u16, p: u8) -> QPoint {
    QPoint { x, y, p }
}

const VECTOR: &str = "lrs1:AQMAgACA_0AA5kIazA";

// TC-UNIT-MASK-012: test vector cố định (ví dụ §4 của contract, 3 điểm có pressure).
#[test]
fn fixed_vector() {
    let pts = [
        qp(32768, 32768, 255),
        qp(32800, 32768, 230),
        qp(32833, 32781, 204),
    ];
    let s = encode_quantized(&pts, true).unwrap();
    assert_eq!(s, VECTOR);
    let d = decode(&s).unwrap();
    assert!(d.has_pressure);
    assert_eq!(d.points, pts);
    let f = [
        StrokePoint {
            u: [0.5, 0.5],
            pressure: 1.0,
        },
        StrokePoint {
            u: [0.5005, 0.5],
            pressure: 0.9,
        },
        StrokePoint {
            u: [0.501, 0.5002],
            pressure: 0.8,
        },
    ];
    assert_eq!(encode(&f, true, L0).unwrap(), VECTOR);
}

// TC-UNIT-MASK-012: không có pressure ⇒ không có byte p, pressure = 1.
#[test]
fn no_pressure() {
    let pts = [qp(0, 65535, 255), qp(10, 65525, 255)];
    let s = encode_quantized(&pts, false).unwrap();
    let d = decode(&s).unwrap();
    assert!(!d.has_pressure);
    assert_eq!(d.points, pts);
}

// TC-UNIT-MASK-012: RDP 0,25 px — đường thẳng gộp còn 2 điểm, góc nhọn được giữ.
#[test]
fn rdp_behaviour() {
    let line: Vec<StrokePoint> = (0..100)
        .map(|i| StrokePoint {
            u: [i as f32 / 1000.0, 0.5],
            pressure: 1.0,
        })
        .collect();
    let d = decode(&encode(&line, false, L0).unwrap()).unwrap();
    assert_eq!(d.points.len(), 2);
    let corner = [
        StrokePoint {
            u: [0.1, 0.1],
            pressure: 1.0,
        },
        StrokePoint {
            u: [0.2, 0.1],
            pressure: 1.0,
        },
        StrokePoint {
            u: [0.2, 0.2],
            pressure: 1.0,
        },
    ];
    assert_eq!(
        decode(&encode(&corner, false, L0).unwrap())
            .unwrap()
            .points
            .len(),
        3
    );
    // Δpressure > 8/255 giữ điểm thẳng hàng
    let mut pr = line[..3].to_vec();
    pr[1].pressure = 0.5;
    assert_eq!(
        decode(&encode(&pr, true, L0).unwrap())
            .unwrap()
            .points
            .len(),
        3
    );
}

// TC-UNIT-MASK-012: 200×150 điểm ≤ 100 KiB.
#[test]
fn payload_budget() {
    let mut pts = Vec::new();
    for i in 0..150u32 {
        for j in 0..200u32 {
            let t = (i * 200 + j) as f32;
            pts.push(StrokePoint {
                u: [
                    0.5 + 0.4 * (t * 0.013).sin(),
                    0.5 + 0.4 * (t * 0.0071).cos(),
                ],
                pressure: 0.5 + 0.5 * (t * 0.05).sin(),
            });
        }
    }
    // 30 000 điểm vượt n ≤ 4096 → chia thành các nét; tổng ≤ 100 KiB.
    let total: usize = pts
        .chunks(4096)
        .map(|c| encode(c, true, L0).unwrap().len())
        .sum();
    assert!(total <= 100 * 1024, "{total}");
}

fn lrs1(bytes: &[u8]) -> String {
    format!("lrs1:{}", b64url_encode(bytes))
}

// TC-UNIT-MASK-012: đầu vào hỏng → lỗi, không panic.
#[test]
fn malformed_inputs() {
    for bad in [
        "",
        "lrs1:",
        "lrs2:AQ",
        "AQ",
        "lrs1:!!!!",
        "lrs1:AQ=",
        "lrs1:AA",
    ] {
        assert!(decode(bad).is_err(), "{bad}");
    }
    assert!(decode(&lrs1(&[2, 1, 0, 0, 0, 0])).is_err(), "bit dự trữ");
    assert!(decode(&lrs1(&[0, 0])).is_err(), "n = 0");
    assert!(decode(&lrs1(&[0, 1, 0, 0, 0, 0, 9])).is_err(), "thừa byte");
    assert!(decode(&lrs1(&[0, 1, 0, 0, 0])).is_err(), "thiếu byte");
    assert!(
        decode(&lrs1(&[0, 2, 0xFF, 0xFF, 0, 0, 2, 0])).is_err(),
        "tràn u16 (dx=+1)"
    );
    assert!(
        decode(&lrs1(&[0, 2, 0, 0, 0, 0, 1, 0])).is_err(),
        "âm (dx=-1)"
    );
    // n = 4097
    let mut b = vec![0u8, 0x81, 0x20, 0, 0, 0, 0];
    b.extend(std::iter::repeat_n(0u8, 2 * 4096));
    assert!(decode(&lrs1(&b)).is_err(), "n = 4097");
    // varint không ngắn nhất (0x80 0x00) bị từ chối → bảo toàn byte-identical
    assert!(decode(&lrs1(&[0, 2, 0, 0, 0, 0, 0x80, 0x00, 0])).is_err());
    // bit đệm base64 khác 0 → không phải dạng chuẩn tắc
    assert!(b64url_decode("AA").is_ok());
    assert!(b64url_decode("AB").is_err());
    assert!(b64url_decode("A").is_err());
    assert!(matches!(
        encode(&[], false, L0),
        Err(StrokeCodecError::PointCount(0))
    ));
}

// TC-UNIT-MASK-012: raster zst1.
#[test]
fn raster_roundtrip_and_limits() {
    let data: Vec<u8> = (0..64 * 32).map(|i| ((i / 64) * 3) as u8).collect();
    let r = encode_raster(64, 32, &data).unwrap();
    assert!(r.starts_with("zst1:"));
    assert_eq!(decode_raster(64, 32, &r).unwrap(), data);
    assert!(decode_raster(64, 31, &r).is_err());
    assert!(decode_raster(63, 32, &r).is_err());
    assert!(encode_raster(2049, 1, &[0; 2049]).is_err());
    assert!(encode_raster(0, 1, &[]).is_err());
    assert!(encode_raster(4, 4, &[0; 15]).is_err());
    assert!(decode_raster(4, 4, "zst1:AAAA").is_err());
    assert!(decode_raster(4, 4, "xyz:AAAA").is_err());
    // bom nén: 2048×2048 toàn 0 nén > 1:1000 → từ chối khi giải
    let s = encode_raster(2048, 2048, &vec![0u8; 2048 * 2048]).unwrap();
    assert!(decode_raster(2048, 2048, &s).is_err());
}

proptest! {
    // TC-UNIT-MASK-012: decode(encode(q)) = q; encode(decode(s)) = s.
    #[test]
    fn roundtrip(
        pts in proptest::collection::vec((any::<u16>(), any::<u16>(), any::<u8>()), 1..300),
        pressure in any::<bool>(),
    ) {
        let q: Vec<QPoint> = pts.iter().map(|&(x, y, p)| qp(x, y, if pressure { p } else { 255 })).collect();
        let s = encode_quantized(&q, pressure).unwrap();
        let d = decode(&s).unwrap();
        prop_assert_eq!(&d.points, &q);
        prop_assert_eq!(encode_quantized(&d.points, d.has_pressure).unwrap(), s);
    }

    // TC-UNIT-MASK-012: sai số lượng tử ≤ 1/65535.
    #[test]
    fn quantisation_error(u in 0.0f32..=1.0) {
        let s = encode(&[StrokePoint { u: [u, u], pressure: 1.0 }], false, L0).unwrap();
        let d = decode(&s).unwrap();
        prop_assert!((f32::from(d.points[0].x) / 65535.0 - u).abs() <= 1.0 / 65535.0);
    }

    #[test]
    fn random_garbage_never_panics(s in "\\PC{0,64}") {
        let _ = decode(&s);
        let _ = decode(&format!("lrs1:{s}"));
    }

    #[test]
    fn random_bytes_canonical_or_error(b in proptest::collection::vec(any::<u8>(), 0..64)) {
        let s = lrs1(&b);
        if let Ok(d) = decode(&s) {
            prop_assert_eq!(encode_quantized(&d.points, d.has_pressure).unwrap(), s);
        }
    }
}
