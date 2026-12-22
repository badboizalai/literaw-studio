//! Spike T-U02-01 (throwaway). Subcommands:
//!   gen <dir> <n_list> <n_jpeg>  create n_list tiny files + n_jpeg 2560px JPEGs (jpg_*.jpg)
//!   scan <dir>                   time read_dir + metadata on <dir>
//!   bench <dir> <procs> <count>  thumbnails/s via <procs> child decoder processes
//!   decoder                      child: framed stdin/stdout (u32 LE len + path -> 2x (u32 len + JPEG))
//! Prints JSON. Protocol is a temporary stand-in for ADR-014 (proposed).
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images::Image};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::Instant;
use turbojpeg::{Compressor, Decompressor, PixelFormat, Subsamp};

type R<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn encode(c: &mut Compressor, rgb: &[u8], w: usize, h: usize) -> R<Vec<u8>> {
    let img = turbojpeg::Image {
        pixels: rgb,
        width: w,
        pitch: w * 3,
        height: h,
        format: PixelFormat::RGB,
    };
    Ok(c.compress_to_vec(img)?)
}

fn resize(rs: &mut Resizer, src: &Image, w: u32, h: u32) -> R<Image<'static>> {
    let mut dst = Image::new(w, h, PixelType::U8x3);
    let opt = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    rs.resize(src, &mut dst, &opt)?;
    Ok(dst)
}

/// embedded JPEG bytes -> (256px jpeg, 1024px jpeg), long edge.
fn make_thumbs(
    bytes: &[u8],
    rs: &mut Resizer,
    d: &mut Decompressor,
    c: &mut Compressor,
) -> R<(Vec<u8>, Vec<u8>)> {
    let hd = d.read_header(bytes)?;
    let (w, h) = (hd.width, hd.height);
    let mut px = vec![0u8; w * h * 3];
    d.decompress(
        bytes,
        turbojpeg::Image {
            pixels: &mut px[..],
            width: w,
            pitch: w * 3,
            height: h,
            format: PixelFormat::RGB,
        },
    )?;
    let src = Image::from_vec_u8(w as u32, h as u32, px, PixelType::U8x3)?;
    let dims = |long: u32| {
        if w >= h {
            (long, (long as f64 * h as f64 / w as f64).round() as u32)
        } else {
            ((long as f64 * w as f64 / h as f64).round() as u32, long)
        }
    };
    let (w1, h1) = dims(1024);
    let big = resize(rs, &src, w1, h1)?;
    let t1024 = encode(c, big.buffer(), w1 as usize, h1 as usize)?;
    let (w2, h2) = dims(256);
    let small = resize(rs, &big, w2, h2)?; // 256 from the 1024 image: cheaper
    let t256 = encode(c, small.buffer(), w2 as usize, h2 as usize)?;
    Ok((t256, t1024))
}

fn rd_u32(r: &mut impl Read) -> std::io::Result<Option<u32>> {
    let mut b = [0u8; 4];
    match r.read_exact(&mut b) {
        Ok(()) => Ok(Some(u32::from_le_bytes(b))),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(None),
        Err(e) => Err(e),
    }
}

fn decoder() -> R<()> {
    let (mut rs, mut d, mut c) = (Resizer::new(), Decompressor::new()?, Compressor::new()?);
    c.set_quality(85)?;
    c.set_subsamp(Subsamp::Sub2x2)?;
    let (mut i, mut o) = (std::io::stdin().lock(), std::io::stdout().lock());
    while let Some(n) = rd_u32(&mut i)? {
        let mut p = vec![0u8; n as usize];
        i.read_exact(&mut p)?;
        let bytes = std::fs::read(String::from_utf8(p)?)?;
        let (a, b) = make_thumbs(&bytes, &mut rs, &mut d, &mut c)?;
        for t in [&a, &b] {
            o.write_all(&(t.len() as u32).to_le_bytes())?;
            o.write_all(t)?;
        }
        o.flush()?;
    }
    Ok(())
}

fn gen_files(dir: &str, n_list: usize, n_jpeg: usize) -> R<()> {
    std::fs::create_dir_all(dir)?;
    let (w, h) = (2560usize, 1706usize);
    let mut c = Compressor::new()?;
    c.set_quality(90)?;
    for k in 0..n_jpeg {
        // gradient + noise so the JPEG has a realistic size and differs per file
        let mut s = 0x9E37_79B9u32.wrapping_mul(k as u32 + 1);
        let mut px = vec![0u8; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                for ch in 0..3 {
                    s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    px[(y * w + x) * 3 + ch] =
                        ((x * (ch + 1) / 12 + y / 7 + k * 13) as u8).wrapping_add((s >> 28) as u8);
                }
            }
        }
        std::fs::write(format!("{dir}/jpg_{k:03}.jpg"), encode(&mut c, &px, w, h)?)?;
    }
    for k in 0..n_list {
        std::fs::write(format!("{dir}/IMG_{k:05}.CR3"), b"x")?;
    }
    Ok(())
}

fn scan(dir: &str) -> R<()> {
    let t = Instant::now();
    let (mut n, mut bytes) = (0usize, 0u64);
    for e in std::fs::read_dir(dir)? {
        bytes += e?.metadata()?.len();
        n += 1;
    }
    println!(
        "{{\"op\":\"scan\",\"files\":{n},\"bytes\":{bytes},\"ms\":{:.1}}}",
        t.elapsed().as_secs_f64() * 1e3
    );
    Ok(())
}

fn bench(dir: &str, procs: usize, count: usize) -> R<()> {
    let mut files: Vec<String> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path().to_string_lossy().into_owned())
        .filter(|p| p.ends_with(".jpg"))
        .collect();
    files.sort();
    let exe = std::env::current_exe()?;
    let t = Instant::now();
    let hs: Vec<_> = (0..procs)
        .map(|pi| {
            let mine: Vec<String> = (0..count)
                .filter(|k| k % procs == pi)
                .map(|k| files[k % files.len()].clone())
                .collect();
            let exe = exe.clone();
            std::thread::spawn(move || -> R<(usize, usize)> {
                let mut ch = Command::new(exe)
                    .arg("decoder")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()?;
                let (mut si, mut so) = (
                    ch.stdin.take().ok_or("stdin")?,
                    ch.stdout.take().ok_or("stdout")?,
                );
                let (mut b256, mut b1024) = (0, 0);
                for f in &mine {
                    si.write_all(&(f.len() as u32).to_le_bytes())?;
                    si.write_all(f.as_bytes())?;
                    si.flush()?;
                    for acc in [&mut b256, &mut b1024] {
                        let n = rd_u32(&mut so)?.ok_or("eof")? as usize;
                        let mut v = vec![0u8; n];
                        so.read_exact(&mut v)?;
                        *acc += n;
                    }
                }
                drop(si);
                ch.wait()?;
                Ok((b256, b1024))
            })
        })
        .collect();
    let (mut a, mut b) = (0, 0);
    for h in hs {
        let (x, y) = h.join().map_err(|_| "join")??;
        a += x;
        b += y;
    }
    let s = t.elapsed().as_secs_f64();
    println!(
        "{{\"op\":\"bench\",\"procs\":{procs},\"count\":{count},\"secs\":{s:.2},\"per_s\":{:.1},\"avg_256_b\":{},\"avg_1024_b\":{}}}",
        count as f64 / s,
        a / count,
        b / count
    );
    Ok(())
}

fn main() -> R<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("decoder") => decoder(),
        Some("gen") => gen_files(&a[1], a[2].parse()?, a[3].parse()?),
        Some("scan") => scan(&a[1]),
        Some("bench") => bench(&a[1], a[2].parse()?, a[3].parse()?),
        _ => Err("usage: gen|scan|bench|decoder".into()),
    }
}
