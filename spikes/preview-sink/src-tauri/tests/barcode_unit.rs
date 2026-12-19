#![allow(clippy::expect_used)]
//! Unit tests for SPEC-F02 barcode encoding/decoding, FrameHeader, and scenarios loader.
//!
//! Covers TC-UNIT-SPKPRV-002 (encode/decode barcode `gen` round-trip on CPU).

use spike_preview_sink::barcode::{
    BarcodeConfig, checksum_region_fnv1a, decode_barcode_bottom_rgba, decode_barcode_rgba,
    encode_barcode_rgba, render_reference_pattern_cpu,
};
use spike_preview_sink::scenarios::BenchScenarios;
use spike_preview_sink::sink::{FRAME_HEADER_MAGIC, FRAME_HEADER_SIZE, FrameHeader, PixelFormat};

// TC-UNIT-SPKPRV-002
#[test]
fn tc_unit_spkprv_002_barcode_roundtrip_tight_stride() {
    let cfg = BarcodeConfig::default();
    let width = 320_u32;
    let height = 32_u32;
    let stride = width * 4;
    let mut buf = vec![0_u8; (stride * height) as usize];

    let test_gens = [
        0_u32,
        1,
        2,
        42,
        255,
        256,
        0x5555_AAAA,
        0xAAAA_5555,
        0x00FF_00FF,
        0xFF00_FF00,
        0x8000_0001,
        u32::MAX,
    ];

    for frame_gen in test_gens {
        buf.fill(123);
        encode_barcode_rgba(&mut buf, width, height, stride, frame_gen, cfg)
            .expect("encode barcode should succeed");
        let decoded = decode_barcode_rgba(&buf, width, height, stride, cfg)
            .expect("decode barcode should succeed");
        assert_eq!(
            decoded, frame_gen,
            "round-trip failed for gen={frame_gen:#010x}"
        );
    }
}

// TC-UNIT-SPKPRV-002
#[test]
fn tc_unit_spkprv_002_barcode_roundtrip_padded_stride_and_tear_detection() {
    let cfg = BarcodeConfig::default();
    let width = 300_u32;
    let height = 64_u32;
    // Simulate 256-byte GPU readback row alignment: 300 * 4 = 1200 -> 1280.
    let stride = 1280_u32;

    let frame_a = render_reference_pattern_cpu(width, height, 10, cfg);
    let frame_b = render_reference_pattern_cpu(width, height, 11, cfg);

    // Pack frame_a into a padded-stride buffer and verify top & bottom barcodes both equal 10.
    let mut padded = vec![0xCD_u8; (stride * height) as usize];
    for y in 0..height {
        let src_start = (y * width * 4) as usize;
        let dst_start = (y * stride) as usize;
        padded[dst_start..dst_start + (width * 4) as usize]
            .copy_from_slice(&frame_a[src_start..src_start + (width * 4) as usize]);
    }

    let top = decode_barcode_rgba(&padded, width, height, stride, cfg).expect("top decode");
    let bottom =
        decode_barcode_bottom_rgba(&padded, width, height, stride, cfg).expect("bottom decode");
    assert_eq!(top, 10);
    assert_eq!(bottom, 10);

    // Simulate a torn frame: top half from gen=10, bottom half from gen=11.
    for y in (height / 2)..height {
        let src_start = (y * width * 4) as usize;
        let dst_start = (y * stride) as usize;
        padded[dst_start..dst_start + (width * 4) as usize]
            .copy_from_slice(&frame_b[src_start..src_start + (width * 4) as usize]);
    }

    let torn_top = decode_barcode_rgba(&padded, width, height, stride, cfg).expect("torn top");
    let torn_bottom =
        decode_barcode_bottom_rgba(&padded, width, height, stride, cfg).expect("torn bottom");
    assert_eq!(torn_top, 10);
    assert_eq!(torn_bottom, 11);
    assert_ne!(torn_top, torn_bottom, "torn frame must be detected");
}

// TC-UNIT-SPKPRV-002
#[test]
fn tc_unit_spkprv_002_barcode_rejects_out_of_bounds() {
    let cfg = BarcodeConfig::default(); // needs 256x8
    let mut small = vec![0_u8; (64 * 4 * 8) as usize];
    assert!(encode_barcode_rgba(&mut small, 64, 8, 64 * 4, 7, cfg).is_err());
    assert!(decode_barcode_rgba(&small, 64, 8, 64 * 4, cfg).is_err());
}

// TC-UNIT-SPKPRV-002
#[test]
fn tc_unit_spkprv_002_reference_pattern_checksum_changes_per_gen() {
    let cfg = BarcodeConfig::default();
    let f1 = render_reference_pattern_cpu(256, 256, 1, cfg);
    let f2 = render_reference_pattern_cpu(256, 256, 2, cfg);
    let c1 = checksum_region_fnv1a(&f1, 256 * 4, 256, 256);
    let c2 = checksum_region_fnv1a(&f2, 256 * 4, 256, 256);
    assert_ne!(c1, c2);
}

#[test]
fn frame_header_32_byte_roundtrip() {
    let header = FrameHeader {
        magic: FRAME_HEADER_MAGIC,
        width: 2560,
        height: 1440,
        stride: 10240,
        format: PixelFormat::Rgba8Srgb,
        is_final: true,
        has_dirty: false,
        frame_gen: 42,
        params_version: 987_654_321,
    };
    let bytes = header.encode();
    assert_eq!(bytes.len(), FRAME_HEADER_SIZE);
    assert_eq!(&bytes[0..4], &FRAME_HEADER_MAGIC.to_le_bytes());

    let decoded = FrameHeader::decode(&bytes).expect("header decode");
    assert_eq!(decoded, header);
}

#[test]
fn scenarios_json_loads_from_spike_dir() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../scenarios.json");
    let scenarios = BenchScenarios::from_file(&path).expect("load scenarios.json");
    assert_eq!(scenarios.version, 1);
    assert_eq!(scenarios.input_rate_hz, 60);
    let r2 = scenarios.resolutions.get("R2").expect("R2 present");
    assert_eq!((r2.w, r2.h), (2560, 1440));
    assert_eq!(scenarios.validation.barcode.cell_px, 8);
    assert_eq!(scenarios.validation.barcode.bits, 32);
}
