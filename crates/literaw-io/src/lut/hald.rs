//! SPEC-P08: Hald CLUT import in encoded sRGB, with red varying fastest.

use std::io::Cursor;

use literaw_color::lut::{Lut3d, LutError, LutLimits, resample};
use tiff::decoder::{Decoder, DecodingResult};

/// Decode a PNG or TIFF Hald CLUT with unsigned 8- or 16-bit RGB samples.
///
/// # Errors
/// Returns a Hald error for invalid dimensions, sample layout or encoded data.
pub fn parse(bytes: &[u8]) -> Result<Lut3d, LutError> {
    match bytes.get(..4) {
        Some(b"\x89PNG") => parse_png(bytes),
        Some(b"II*\0" | b"MM\0*" | b"II+\0" | b"MM\0+") => parse_tiff(bytes),
        _ => Err(LutError::Hald("unsupported_format")),
    }
}

/// Convert normalized RGB pixels in image row order into an encoded sRGB LUT.
///
/// # Errors
/// Returns a Hald error for an invalid image width, sample count or RGB value.
pub fn from_image(image_width: u32, pixels: &[[f32; 3]]) -> Result<Lut3d, LutError> {
    let size = lut_size(image_width, image_width)?;
    if pixels.len() != (image_width as usize).pow(2) {
        return Err(LutError::Hald("pixel_count"));
    }
    if pixels
        .iter()
        .flatten()
        .any(|code| !(0.0..=1.0).contains(code))
    {
        return Err(LutError::Hald("rgb_range"));
    }
    Ok(build_lut(size, pixels.to_vec()))
}

fn lut_size(width: u32, height: u32) -> Result<u32, LutError> {
    if width != height {
        return Err(LutError::Hald("not_square"));
    }
    (LutLimits::HALD_MIN_LEVEL..=LutLimits::HALD_MAX_LEVEL)
        .find(|&level| level.pow(3) == width)
        .map(|level| level.pow(2))
        .ok_or(LutError::Hald("invalid_level"))
}

fn build_lut(size: u32, data: Vec<[f32; 3]>) -> Lut3d {
    let lut = Lut3d {
        size,
        domain_min: [0.0; 3],
        domain_max: [1.0; 3],
        data,
    };
    if size > LutLimits::MAX_3D_NATIVE {
        resample(&lut, LutLimits::MAX_3D_NATIVE)
    } else {
        lut
    }
}

fn parse_png(bytes: &[u8]) -> Result<Lut3d, LutError> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    // Hald uses the stored RGB codes as sRGB. Text and embedded profiles are irrelevant.
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let invalid_png = |_| LutError::Hald("invalid_png");
    let header = decoder.read_header_info().map_err(invalid_png)?;
    let size = lut_size(header.width, header.height)?;
    let image_width = header.width;
    if header.color_type != png::ColorType::Rgb
        || !matches!(
            header.bit_depth,
            png::BitDepth::Eight | png::BitDepth::Sixteen
        )
    {
        return Err(LutError::Hald("expected_rgb8_or_rgb16"));
    }
    let mut reader = decoder.read_info().map_err(invalid_png)?;
    let mut buffer = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or(LutError::Hald("invalid_png"))?
    ];
    let frame = reader.next_frame(&mut buffer).map_err(invalid_png)?;
    if frame.width != image_width || frame.height != image_width {
        return Err(LutError::Hald("pixel_count"));
    }
    reader.finish().map_err(invalid_png)?;

    let pixels = if frame.bit_depth == png::BitDepth::Eight {
        buffer
            .as_chunks::<3>()
            .0
            .iter()
            .map(|rgb| normalize(*rgb, 255.0))
            .collect()
    } else {
        // PNG stores 16-bit RGB samples most-significant byte first.
        buffer
            .as_chunks::<6>()
            .0
            .iter()
            .map(|&[r0, r1, g0, g1, b0, b1]| {
                normalize(
                    [
                        u16::from_be_bytes([r0, r1]),
                        u16::from_be_bytes([g0, g1]),
                        u16::from_be_bytes([b0, b1]),
                    ],
                    65535.0,
                )
            })
            .collect()
    };
    Ok(build_lut(size, pixels))
}

fn parse_tiff(bytes: &[u8]) -> Result<Lut3d, LutError> {
    let invalid_tiff = |_| LutError::Hald("invalid_tiff");
    let mut decoder = Decoder::new(Cursor::new(bytes)).map_err(invalid_tiff)?;
    let (width, height) = decoder.dimensions().map_err(invalid_tiff)?;
    let size = lut_size(width, height)?;
    let color = decoder.colortype().map_err(invalid_tiff)?;
    if !matches!(color, tiff::ColorType::RGB(8 | 16)) {
        return Err(LutError::Hald("expected_rgb8_or_rgb16"));
    }

    let mut samples = DecodingResult::U8(Vec::new());
    let layout = decoder
        .read_image_to_buffer(&mut samples)
        .map_err(invalid_tiff)?;
    let count = (width as usize).pow(2);
    let pixels = match samples {
        DecodingResult::U8(data) => tiff_pixels(&data, count, layout.planes, 255.0),
        DecodingResult::U16(data) => tiff_pixels(&data, count, layout.planes, 65535.0),
        _ => Err(LutError::Hald("expected_rgb8_or_rgb16")),
    }?;
    Ok(build_lut(size, pixels))
}

fn tiff_pixels<T: Copy + Into<f32>>(
    data: &[T],
    count: usize,
    planes: usize,
    max: f32,
) -> Result<Vec<[f32; 3]>, LutError> {
    if data.len() != count * 3 {
        return Err(LutError::Hald("pixel_count"));
    }
    match planes {
        1 => Ok(data
            .as_chunks::<3>()
            .0
            .iter()
            .map(|rgb| normalize(*rgb, max))
            .collect()),
        3 => {
            let (red, rest) = data.split_at(count);
            let (green, blue) = rest.split_at(count);
            Ok(red
                .iter()
                .zip(green)
                .zip(blue)
                .map(|((&r, &g), &b)| normalize([r, g, b], max))
                .collect())
        }
        _ => Err(LutError::Hald("expected_rgb8_or_rgb16")),
    }
}

fn normalize<T: Into<f32>>(rgb: [T; 3], max: f32) -> [f32; 3] {
    rgb.map(|code| code.into() / max)
}
