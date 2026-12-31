//! Hald CLUT fixtures are generated in memory from the SPEC-P08 pixel order.
#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]

use std::io::Cursor;

use literaw_color::lut::{CubeFile, LutError, LutLimits, tetra};
use literaw_io::lut::{cube, hald};
use tiff::encoder::{TiffEncoder, colortype};
use tiff::tags::Tag;

fn identity_codes(level: u32, max: u16) -> Vec<u16> {
    let size = level.pow(2);
    let denominator = size - 1;
    let mut codes = Vec::new();
    for index in 0..size.pow(3) {
        for coordinate in [index % size, index / size % size, index / size.pow(2)] {
            let rounded = (coordinate * u32::from(max) + denominator / 2) / denominator;
            codes.push(u16::try_from(rounded).unwrap());
        }
    }
    codes
}

fn png_bytes(
    width: u32,
    height: u32,
    color: png::ColorType,
    depth: png::BitDepth,
    samples: &[u8],
) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(color);
    encoder.set_depth(depth);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(samples)
        .unwrap();
    bytes
}

fn as_u8(codes: &[u16]) -> Vec<u8> {
    codes
        .iter()
        .map(|&code| u8::try_from(code).unwrap())
        .collect()
}

// TC-UNIT-PRF-002
#[test]
fn png_identity_and_cube_round_trip() {
    for (level, size) in [(4u32, 16), (8, 64), (12, 65)] {
        for (depth, max) in [(png::BitDepth::Eight, 255), (png::BitDepth::Sixteen, 65535)] {
            let codes = identity_codes(level, max);
            let samples = match depth {
                png::BitDepth::Eight => as_u8(&codes),
                _ => codes.iter().flat_map(|code| code.to_be_bytes()).collect(),
            };
            let width = level.pow(3);
            let bytes = png_bytes(width, width, png::ColorType::Rgb, depth, &samples);
            let lut = hald::parse(&bytes).unwrap();
            assert_eq!(lut.size, size);
            assert_eq!(lut.data.len(), (size as usize).pow(3));
            assert_eq!(lut.domain_min.map(f32::to_bits), [0.0f32.to_bits(); 3]);
            assert_eq!(lut.domain_max.map(f32::to_bits), [1.0f32.to_bits(); 3]);

            let text = cube::write(&CubeFile {
                title: None,
                shaper: None,
                lut3d: Some(lut.clone()),
            });
            let converted = cube::parse(text.as_bytes()).unwrap().lut3d.unwrap();
            for (actual, expected) in converted.data.iter().zip(&lut.data) {
                assert_eq!(actual.map(f32::to_bits), expected.map(f32::to_bits));
            }

            for rgb in [[0.0; 3], [1.0; 3], [0.13, 0.82, 0.35], [0.67, 0.28, 0.96]] {
                let direct = tetra(&lut, rgb);
                let exported = tetra(&converted, rgb);
                for channel in 0..3 {
                    assert!((direct[channel] - exported[channel]).abs() <= 1e-6);
                    // The integer identity fixture has at most half a code of quantization error.
                    assert!((direct[channel] - rgb[channel]).abs() <= 0.5 / f32::from(max) + 1e-6);
                }
            }
        }
    }
}

// TC-UNIT-PRF-002
#[test]
fn tiff_preserves_rgb_codes_and_pixel_order_at_both_depths() {
    let mut rgb8 = Cursor::new(Vec::new());
    let mut rgb16 = Cursor::new(Vec::new());
    let codes8 = identity_codes(2, 255);
    let mut codes16 = identity_codes(2, 65535);
    codes16[0] = 0x1234;
    TiffEncoder::new(&mut rgb8)
        .unwrap()
        .write_image::<colortype::RGB8>(8, 8, &as_u8(&codes8))
        .unwrap();
    TiffEncoder::new(&mut rgb16)
        .unwrap()
        .write_image::<colortype::RGB16>(8, 8, &codes16)
        .unwrap();

    for (bytes, codes, max) in [(rgb8, codes8, 255u16), (rgb16, codes16, 65535)] {
        let lut = hald::parse(&bytes.into_inner()).unwrap();
        assert_eq!(lut.size, 4);
        assert_eq!(lut.data.len(), 64);
        for (entry, pixel) in lut.data.iter().zip(codes.chunks_exact(3)) {
            assert_eq!(
                entry.map(f32::to_bits),
                [pixel[0], pixel[1], pixel[2]]
                    .map(|code| (f32::from(code) / f32::from(max)).to_bits())
            );
        }
    }
}

// TC-UNIT-PRF-002
#[test]
fn planar_tiff_is_reassembled_in_rgb_pixel_order() {
    let mut bytes = Cursor::new(Vec::new());
    let codes = identity_codes(2, 255);
    let mut encoder = TiffEncoder::new(&mut bytes).unwrap();
    let mut directory = encoder.image_directory().unwrap();
    let offsets = [0, 1, 2].map(|channel| {
        let plane = as_u8(
            &codes[channel..]
                .iter()
                .step_by(3)
                .copied()
                .collect::<Vec<_>>(),
        );
        u32::try_from(directory.write_data(plane.as_slice()).unwrap()).unwrap()
    });
    directory.write_tag(Tag::ImageWidth, 8u32).unwrap();
    directory.write_tag(Tag::ImageLength, 8u32).unwrap();
    directory
        .write_tag(Tag::BitsPerSample, &[8u16; 3][..])
        .unwrap();
    directory
        .write_tag(Tag::PhotometricInterpretation, 2u16)
        .unwrap();
    directory.write_tag(Tag::SamplesPerPixel, 3u16).unwrap();
    directory.write_tag(Tag::RowsPerStrip, 8u32).unwrap();
    directory
        .write_tag(Tag::StripOffsets, offsets.as_slice())
        .unwrap();
    directory
        .write_tag(Tag::StripByteCounts, &[64u32; 3][..])
        .unwrap();
    directory.write_tag(Tag::PlanarConfiguration, 2u16).unwrap();
    directory.finish().unwrap();

    let lut = hald::parse(&bytes.into_inner()).unwrap();
    assert_eq!(lut.data.len(), 64);
    for (actual, expected) in lut.data.iter().zip(codes.as_chunks::<3>().0) {
        assert_eq!(
            actual.map(f32::to_bits),
            expected.map(|code| (f32::from(code) / 255.0).to_bits())
        );
    }
}

// TC-UNIT-PRF-002
#[test]
fn malformed_or_unsupported_images_are_hald_errors() {
    let mut bad_tiff = Cursor::new(Vec::new());
    TiffEncoder::new(&mut bad_tiff)
        .unwrap()
        .write_image::<colortype::Gray8>(8, 8, &[0; 64])
        .unwrap();
    let mut wrong_shape_tiff = Cursor::new(Vec::new());
    TiffEncoder::new(&mut wrong_shape_tiff)
        .unwrap()
        .write_image::<colortype::RGB8>(8, 9, &[0; 8 * 9 * 3])
        .unwrap();

    let bytes = [
        png_bytes(
            8,
            9,
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            &[0; 8 * 9 * 3],
        ),
        png_bytes(
            9,
            9,
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            &[0; 9 * 9 * 3],
        ),
        png_bytes(1, 1, png::ColorType::Rgb, png::BitDepth::Eight, &[0; 3]),
        png_bytes(
            8,
            8,
            png::ColorType::Rgba,
            png::BitDepth::Eight,
            &[0; 8 * 8 * 4],
        ),
        bad_tiff.into_inner(),
        wrong_shape_tiff.into_inner(),
        b"\x89PNG\r\n\x1a\ninvalid".to_vec(),
        b"II*\0invalid".to_vec(),
        b"not an image".to_vec(),
    ];
    for input in bytes {
        assert!(matches!(hald::parse(&input), Err(LutError::Hald(_))));
    }
}

// TC-UNIT-PRF-002
#[test]
fn normalized_pixels_validate_shape_count_and_codes() {
    let pixels = [[0.2, 0.4, 0.6]; 64];
    assert_eq!(hald::from_image(8, &pixels).unwrap().data, pixels);
    let oversized = (LutLimits::HALD_MAX_LEVEL + 1).pow(3);
    for (side, invalid) in [
        (oversized, pixels.as_slice()),
        (8, &pixels[..63]),
        (8, &[[f32::NAN, 0.0, 0.0]; 64]),
        (8, &[[0.0, -0.01, 1.01]; 64]),
    ] {
        assert!(matches!(
            hald::from_image(side, invalid),
            Err(LutError::Hald(_))
        ));
    }
}
