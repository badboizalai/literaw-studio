//! SPEC-P12 T-P12-01 spike. `cargo run --release [--features jpeg] -- <out-dir>`.
#[cfg(feature = "jpeg")]
mod jpeg;

use std::borrow::Cow;
use std::error::Error;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use little_exif::exif_tag::ExifTag;
use little_exif::metadata::Metadata;
use little_exif::rational::uR64;
use ravif::{Encoder, Img, RGB8};

type Res<T> = Result<T, Box<dyn Error>>;

const W: u32 = 320;
const H: u32 = 200;
/// Stand-in ICC payload: only byte-for-byte survival is checked.
const ICC: &[u8] = &[0x5A; 600];
const ICC_TAG: tiff::tags::Tag = tiff::tags::Tag::Unknown(34675);

fn main() -> Res<()> {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: p12-encoders <out-dir>")?,
    );
    fs::create_dir_all(&out)?;
    avif(&out)?;
    let pixels: Vec<u16> = (0..W * H * 3).map(|i| (i % 65_521) as u16).collect();
    for name in ["exif.tif", "exif.png"] {
        let path = out.join(name);
        match exif_roundtrip(&path, &pixels) {
            Ok(report) => println!("{name}: {report}"),
            Err(e) => println!("{name}: FAIL {e}"),
        }
    }
    #[cfg(feature = "jpeg")]
    jpeg::bench(&out)?;
    Ok(())
}

/// `colr` boxes found in an AVIF file.
fn colr(file: &[u8]) -> Vec<String> {
    file.windows(4)
        .enumerate()
        .filter(|(_, w)| *w == b"colr")
        .map(|(i, _)| {
            let kind = String::from_utf8_lossy(&file[i + 4..i + 8]).into_owned();
            if kind == "nclx" {
                let be = |o: usize| u16::from_be_bytes([file[i + o], file[i + o + 1]]);
                format!(
                    "nclx primaries={} transfer={} matrix={}",
                    be(8),
                    be(10),
                    be(12)
                )
            } else {
                kind
            }
        })
        .collect()
}

fn avif(out: &Path) -> Res<()> {
    let rgb: Vec<RGB8> = (0..W * H)
        .map(|i| RGB8::new((i % 256) as u8, 128, 64))
        .collect();
    for (depth, name) in [(ravif::BitDepth::Eight, "8"), (ravif::BitDepth::Ten, "10")] {
        let file = Encoder::new()
            .with_quality(80.0)
            .with_speed(6)
            .with_bit_depth(depth)
            .encode_rgb(Img::new(rgb.as_slice(), W as usize, H as usize))?
            .avif_file;
        println!("avif{name}: {} B, colr = {:?}", file.len(), colr(&file));
        fs::write(out.join(format!("srgb{name}.avif")), &file)?;
    }
    Ok(())
}

fn write_image(path: &Path, pixels: &[u16]) -> Res<()> {
    if path.extension().is_some_and(|e| e == "tif") {
        let mut enc = tiff::encoder::TiffEncoder::new(File::create(path)?)?;
        let mut image = enc.new_image::<tiff::encoder::colortype::RGB16>(W, H)?;
        image.encoder().write_tag(ICC_TAG, ICC)?;
        image.write_data(pixels)?;
    } else {
        let mut info = png::Info::with_size(W, H);
        info.color_type = png::ColorType::Rgb;
        info.bit_depth = png::BitDepth::Sixteen;
        info.icc_profile = Some(Cow::Borrowed(ICC));
        let bytes: Vec<u8> = pixels.iter().flat_map(|v| v.to_be_bytes()).collect();
        png::Encoder::with_info(File::create(path)?, info)?
            .write_header()?
            .write_image_data(&bytes)?;
    }
    Ok(())
}

/// Returns (pixels unchanged, ICC unchanged).
fn check_image(path: &Path, pixels: &[u16]) -> Res<(bool, bool)> {
    let file = BufReader::new(File::open(path)?);
    if path.extension().is_some_and(|e| e == "tif") {
        let mut dec = tiff::decoder::Decoder::new(file)?;
        let same =
            matches!(dec.read_image()?, tiff::decoder::DecodingResult::U16(v) if v == pixels);
        let icc = dec.get_tag_u8_vec(ICC_TAG).is_ok_and(|v| v == ICC);
        Ok((same, icc))
    } else {
        let mut reader = png::Decoder::new(file).read_info()?;
        let icc = reader.info().icc_profile.as_deref() == Some(ICC);
        let mut buf = vec![0; reader.output_buffer_size().ok_or("png too large")?];
        reader.next_frame(&mut buf)?;
        let want: Vec<u8> = pixels.iter().flat_map(|v| v.to_be_bytes()).collect();
        Ok((buf == want, icc))
    }
}

fn exif_roundtrip(path: &Path, pixels: &[u16]) -> Res<String> {
    write_image(path, pixels)?;
    let r = |n, d| uR64 {
        nominator: n,
        denominator: d,
    };
    // Start from the file's own IFD: a fresh TIFF `Metadata` lacks ImageWidth and friends.
    let mut meta = Metadata::new_from_path(path).unwrap_or_else(|_| Metadata::new());
    meta.set_tag(ExifTag::Copyright("spike".into()));
    meta.set_tag(ExifTag::DateTimeOriginal("2026:12:19 10:00:00".into()));
    meta.set_tag(ExifTag::ExposureTime(vec![r(1, 250)]));
    meta.set_tag(ExifTag::GPSLatitudeRef("N".into()));
    meta.set_tag(ExifTag::GPSLatitude(vec![r(10, 1), r(46, 1), r(0, 1)]));
    meta.write_to_file(path)?;

    let parsed = exif::Reader::new().read_from_container(&mut BufReader::new(File::open(path)?))?;
    let wanted = [
        exif::Tag::Copyright,
        exif::Tag::DateTimeOriginal,
        exif::Tag::ExposureTime,
        exif::Tag::GPSLatitudeRef,
        exif::Tag::GPSLatitude,
    ];
    let found: Vec<String> = parsed
        .fields()
        .filter(|f| wanted.contains(&f.tag))
        .map(|f| f.tag.to_string())
        .collect();
    let (same_pixels, same_icc) = check_image(path, pixels)?;
    Ok(format!(
        "kamadak-exif reads {}/5 tags {found:?}, pixels_ok={same_pixels}, icc_ok={same_icc}",
        found.len()
    ))
}
