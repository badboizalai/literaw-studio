//! 24 MP q92 4:4:4 encode with turbojpeg while LibRaw is linked into the same exe.
use std::fs;
use std::path::Path;
use std::time::Instant;

use turbojpeg::{Compressor, Image, PixelFormat, Subsamp};

const W: usize = 6000;
const H: usize = 4000;

pub fn bench(out: &Path) -> crate::Res<()> {
    // SAFETY: returns a pointer to a static NUL-terminated string.
    let libraw = unsafe { std::ffi::CStr::from_ptr(literaw_raw_sys::libraw_version()) };
    println!("libraw {}", libraw.to_string_lossy());

    // Gradient plus noise so the entropy coder does real work.
    let mut seed = 1u32;
    let pixels: Vec<u8> = (0..W * H * 3)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((i / 3 % W) * 224 / W) as u8 + (seed >> 27) as u8
        })
        .collect();
    let image = Image {
        pixels: pixels.as_slice(),
        width: W,
        pitch: W * 3,
        height: H,
        format: PixelFormat::RGB,
    };
    let mut compressor = Compressor::new()?;
    compressor.set_quality(92)?;
    compressor.set_subsamp(Subsamp::None)?;

    let mut ms = Vec::new();
    let mut jpeg = Vec::new();
    for _ in 0..5 {
        let start = Instant::now();
        jpeg = compressor.compress_to_vec(image)?;
        ms.push(start.elapsed().as_secs_f64() * 1e3);
    }
    let runs = format!("{ms:.1?}");
    ms.sort_by(f64::total_cmp);
    println!(
        "jpeg 24MP q92 444: median {:.1} ms, runs {runs}, {} B",
        ms[2],
        jpeg.len()
    );
    fs::write(out.join("24mp.jpg"), jpeg)?;
    Ok(())
}
