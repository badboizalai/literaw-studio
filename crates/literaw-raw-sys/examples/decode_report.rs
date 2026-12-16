//! `decode_report` — SPEC-F01 spike example. Decodes RAW files with LibRaw (`open_buffer` + `unpack`) and emits
//! JSON conforming to `contracts/decode-report.schema.json`.
//!
//! ```text
//! decode_report --version
//! decode_report --manifest testdata/spike-f01/MANIFEST.json [--data DIR] [--out report.json] [--repeat N]
//! decode_report --files a.ARW b.RAF [--out report.json] [--repeat N]
//! ```
//! `--data` defaults to `$LITERAW_TESTDATA`. Output contains file names only, never full paths.

#![allow(
    clippy::many_single_char_names,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::useless_conversion,
    clippy::collapsible_if,
    clippy::semicolon_if_nothing_returned,
    clippy::too_many_lines
)]

use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use literaw_raw_sys as sys;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

const _: () = assert!(
    cfg!(target_endian = "little"),
    "mosaic hash assumes little-endian"
);

/// RAII wrapper: `libraw_init` ... `libraw_close`.
struct Handle(*mut sys::libraw_data_t);

impl Handle {
    fn new() -> Option<Self> {
        // SAFETY: `libraw_init(0)` has no preconditions; it returns null on allocation failure.
        let p = unsafe { sys::libraw_init(0) };
        if p.is_null() { None } else { Some(Self(p)) }
    }
    fn data(&self) -> &sys::libraw_data_t {
        // SAFETY: the pointer is non-null (checked in `new`) and valid until `drop`; we never hand out `&mut`.
        unsafe { &*self.0 }
    }
    fn open_buffer(&self, buf: &[u8]) -> c_int {
        // SAFETY: handle is valid; `buf` outlives every later use of this handle (caller keeps it alive until drop).
        unsafe { sys::libraw_open_buffer(self.0, buf.as_ptr().cast::<c_void>(), buf.len()) }
    }
    fn unpack(&self) -> c_int {
        // SAFETY: handle is valid and `open_buffer` succeeded.
        unsafe { sys::libraw_unpack(self.0) }
    }
    fn recycle(&self) {
        // SAFETY: handle is valid.
        unsafe { sys::libraw_recycle(self.0) };
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: pointer came from `libraw_init` and is closed exactly once here.
        unsafe { sys::libraw_close(self.0) };
    }
}

fn cstr(a: &[c_char]) -> String {
    let bytes: Vec<u8> = a
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c.cast_unsigned())
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn strerror(code: c_int) -> String {
    // SAFETY: `libraw_strerror` returns a static NUL-terminated string (or null).
    let p = unsafe { sys::libraw_strerror(code) };
    if p.is_null() {
        return String::new();
    }
    // SAFETY: non-null, NUL-terminated, static lifetime per LibRaw docs.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

fn fl(v: f32) -> Value {
    serde_json::Number::from_f64(f64::from(v)).map_or(Value::Null, Value::Number)
}

fn stats(v: &mut [f64]) -> Value {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        return json!({"n": 0});
    }
    let p95_idx = (((n as f64) * 0.95).ceil() as usize).clamp(1, n) - 1;
    json!({"n": n, "median": v[n / 2], "p95": v[p95_idx], "min": v[0]})
}

fn metadata(d: &sys::libraw_data_t) -> Value {
    let s = &d.sizes;
    let ip = &d.idata;
    let c = &d.color;
    let mut m = Map::new();
    m.insert("make".into(), json!(cstr(&ip.make)));
    m.insert("model".into(), json!(cstr(&ip.model)));
    m.insert("iso".into(), fl(d.other.iso_speed));
    m.insert("shutter".into(), fl(d.other.shutter));
    m.insert("aperture".into(), fl(d.other.aperture));
    m.insert("focal_len".into(), fl(d.other.focal_len));
    m.insert("timestamp".into(), json!(i64::from(d.other.timestamp)));
    m.insert("width".into(), json!(s.width));
    m.insert("height".into(), json!(s.height));
    m.insert("raw_width".into(), json!(s.raw_width));
    m.insert("raw_height".into(), json!(s.raw_height));
    m.insert("left_margin".into(), json!(s.left_margin));
    m.insert("top_margin".into(), json!(s.top_margin));
    m.insert("filters".into(), json!(ip.filters));
    if ip.filters == 9 {
        let rows: Vec<Vec<i32>> = ip
            .xtrans
            .iter()
            .map(|r| r.iter().map(|&x| i32::from(x)).collect())
            .collect();
        m.insert("xtrans".into(), json!(rows));
    }
    m.insert("black".into(), json!(c.black));
    // cblack[0..4] per-channel, [4],[5] pattern dims, then the pattern (bounded by array size).
    let pat = (c.cblack[4] as usize).saturating_mul(c.cblack[5] as usize);
    let n = (6 + pat).min(c.cblack.len());
    m.insert("cblack".into(), json!(&c.cblack[..n]));
    m.insert("maximum".into(), json!(c.maximum));
    m.insert(
        "cam_mul".into(),
        Value::Array(c.cam_mul.iter().map(|&x| fl(x)).collect()),
    );
    m.insert(
        "pre_mul".into(),
        Value::Array(c.pre_mul.iter().map(|&x| fl(x)).collect()),
    );
    m.insert(
        "rgb_cam".into(),
        Value::Array(
            c.rgb_cam
                .iter()
                .map(|r| Value::Array(r.iter().map(|&x| fl(x)).collect()))
                .collect(),
        ),
    );
    m.insert(
        "cam_xyz".into(),
        Value::Array(
            c.cam_xyz
                .iter()
                .map(|r| Value::Array(r.iter().map(|&x| fl(x)).collect()))
                .collect(),
        ),
    );
    m.insert("colors".into(), json!(ip.colors));
    m.insert("lens".into(), json!(cstr(&d.lens.Lens)));
    // Extras (not in the compared core list).
    m.insert(
        "megapixels".into(),
        json!((f64::from(s.raw_width) * f64::from(s.raw_height) / 1e6 * 100.0).round() / 100.0),
    );
    m.insert("cdesc".into(), json!(cstr(&ip.cdesc)));
    Value::Object(m)
}

/// Hash the unpacked mosaic. Returns `(kind, bytes, blake3_hex)`.
fn mosaic(h: &Handle) -> (&'static str, usize, String) {
    let d = h.data();
    let px = usize::from(d.sizes.raw_width) * usize::from(d.sizes.raw_height);
    let hash = |ptr: *const u8, len: usize| -> String {
        // SAFETY: caller passes a LibRaw-owned buffer of exactly `len` bytes that stays valid until recycle/close.
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
        blake3::hash(bytes).to_hex().to_string()
    };
    let r = &d.rawdata;
    if !r.raw_image.is_null() {
        let len = px * 2;
        ("raw_image_u16", len, hash(r.raw_image.cast::<u8>(), len))
    } else if !r.color4_image.is_null() {
        let len = px * 8;
        ("color4_image", len, hash(r.color4_image.cast::<u8>(), len))
    } else if !r.color3_image.is_null() {
        let len = px * 6;
        ("color3_image", len, hash(r.color3_image.cast::<u8>(), len))
    } else if !r.float_image.is_null() {
        let len = px * 4;
        ("float_image", len, hash(r.float_image.cast::<u8>(), len))
    } else if !r.float3_image.is_null() {
        let len = px * 12;
        ("other", len, hash(r.float3_image.cast::<u8>(), len))
    } else if !r.float4_image.is_null() {
        let len = px * 16;
        ("other", len, hash(r.float4_image.cast::<u8>(), len))
    } else {
        ("other", 0, String::new())
    }
}

#[cfg(target_os = "linux")]
fn reset_peak_rss() {
    // Writing "5" resets VmHWM (peak RSS) of this process (Linux >= 4.0). Best effort.
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}
#[cfg(not(target_os = "linux"))]
fn reset_peak_rss() {}

#[cfg(target_os = "linux")]
fn peak_rss_mb() -> Option<f64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let kb: f64 = s
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))?
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;
    Some((kb / 1024.0 * 10.0).round() / 10.0)
}
#[cfg(not(target_os = "linux"))]
fn peak_rss_mb() -> Option<f64> {
    None // Windows: PeakWorkingSetSize needs extra FFI; not implemented in the spike.
}

fn error_file(
    name: &str,
    sha: &str,
    license: Option<&str>,
    stage: &str,
    code: c_int,
    msg: &str,
) -> Value {
    let mut f = json!({
        "name": name, "sha256": sha, "status": "error",
        "error": {"stage": stage, "libraw_code": code, "libraw_strerror": msg}
    });
    if let Some(l) = license {
        f["license"] = json!(l);
    }
    f
}

fn decode_one(
    name: &str,
    path: &Path,
    expect_sha: Option<&str>,
    license: Option<&str>,
    repeat: usize,
) -> Value {
    let zero_sha = "0".repeat(64);
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) => return error_file(name, &zero_sha, license, "read", -1, &e.to_string()),
    };
    let sha = format!("{:x}", Sha256::digest(&data));
    if let Some(exp) = expect_sha {
        if exp != sha {
            return error_file(
                name,
                &sha,
                license,
                "read",
                -1,
                "sha256 differs from MANIFEST",
            );
        }
    }
    reset_peak_rss();
    let mut t_open = Vec::new();
    let mut t_unpack = Vec::new();
    let mut first: Option<(Value, (&'static str, usize, String), String)> = None;
    for i in 0..repeat.max(1) {
        let Some(h) = Handle::new() else {
            return error_file(
                name,
                &sha,
                license,
                "open_buffer",
                -1,
                "libraw_init returned null",
            );
        };
        let t0 = Instant::now();
        let rc = h.open_buffer(&data);
        t_open.push(t0.elapsed().as_secs_f64() * 1e3);
        if rc != 0 {
            return error_file(name, &sha, license, "open_buffer", rc, &strerror(rc));
        }
        let t1 = Instant::now();
        let rc = h.unpack();
        t_unpack.push(t1.elapsed().as_secs_f64() * 1e3);
        if rc != 0 {
            return error_file(name, &sha, license, "unpack", rc, &strerror(rc));
        }
        if i == 0 {
            // SAFETY: handle valid; returns a static string or null.
            let uf = unsafe { sys::libraw_unpack_function_name(h.0) };
            let uf = if uf.is_null() {
                String::new()
            } else {
                // SAFETY: non-null NUL-terminated static string.
                unsafe { CStr::from_ptr(uf) }.to_string_lossy().into_owned()
            };
            first = Some((metadata(h.data()), mosaic(&h), uf));
        }
        h.recycle();
    }
    let Some((mut meta, (kind, bytes, hash), uf)) = first else {
        return error_file(name, &sha, license, "read", -1, "no iteration ran");
    };
    meta["unpack_function"] = json!(uf);
    let mut f = json!({
        "name": name, "sha256": sha, "status": "ok", "meta": meta,
        "mosaic": {"kind": kind, "bytes": bytes, "blake3": hash},
        "timing_ms": {"open_buffer": stats(&mut t_open), "unpack": stats(&mut t_unpack)},
    });
    if let Some(r) = peak_rss_mb() {
        f["peak_rss_mb"] = json!(r);
    }
    if let Some(l) = license {
        f["license"] = json!(l);
    }
    f
}

fn cpu_name() -> Option<String> {
    let s = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    s.lines()
        .find(|l| l.starts_with("model name"))
        .and_then(|l| l.split(':').nth(1))
        .map(|v| v.trim().to_string())
}

fn header() -> Value {
    // SAFETY: both functions are pure and take no arguments.
    let (vs, vn, caps) = unsafe {
        (
            sys::libraw_version(),
            sys::libraw_versionNumber(),
            sys::libraw_capabilities(),
        )
    };
    let vs = if vs.is_null() {
        String::new()
    } else {
        // SAFETY: non-null NUL-terminated static string.
        unsafe { CStr::from_ptr(vs) }.to_string_lossy().into_owned()
    };
    let mut libraw = json!({
        "version_string": vs, "version_number": vn, "link": sys::build_info::LINK,
        "dll_name": sys::build_info::LINK_NAME, "capabilities": caps,
        "header_version": sys::build_info::HEADER_VERSION, "pinned_version": sys::build_info::PINNED_VERSION,
        "build_mode": sys::build_info::BUILD_MODE,
    });
    if !sys::build_info::SOURCE_SHA.is_empty() {
        libraw["source_sha"] = json!(sys::build_info::SOURCE_SHA);
    }
    if matches!(sys::build_info::BUILD_MODE, "cmake" | "cc") {
        // Our own build flags (tools/libraw-cmake): zlib + libjpeg on, JPEG2000 and OpenMP off.
        libraw["features"] = json!({"zlib": true, "jpeg": true, "jasper": false, "openmp": false});
    }
    let mut platform = json!({
        "os": if cfg!(windows) { "windows" } else { "linux" },
        "target": env!("LITERAW_TARGET"),
        "route": sys::build_info::ROUTE,
    });
    if let Ok(img) = std::env::var("ImageOS") {
        platform["runner_image"] = json!(format!(
            "{img} {}",
            std::env::var("ImageVersion").unwrap_or_default()
        ));
    }
    if let Some(c) = cpu_name() {
        platform["cpu"] = json!(c);
    }
    json!({"tool": {"name": "decode_report", "version": env!("CARGO_PKG_VERSION")}, "platform": platform, "libraw": libraw})
}

struct Args {
    manifest: Option<PathBuf>,
    data: Option<PathBuf>,
    out: Option<PathBuf>,
    files: Vec<PathBuf>,
    repeat: usize,
    version: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        manifest: None,
        data: None,
        out: None,
        files: vec![],
        repeat: 1,
        version: false,
    };
    let mut it = std::env::args().skip(1);
    let mut in_files = false;
    while let Some(arg) = it.next() {
        let mut val = |what: &str| it.next().ok_or_else(|| format!("{what} needs a value"));
        match arg.as_str() {
            "--version" => a.version = true,
            "--manifest" => a.manifest = Some(val("--manifest")?.into()),
            "--data" => a.data = Some(val("--data")?.into()),
            "--out" => a.out = Some(val("--out")?.into()),
            "--repeat" => {
                a.repeat = val("--repeat")?
                    .parse()
                    .map_err(|e| format!("--repeat: {e}"))?
            }
            "--files" => in_files = true,
            other if in_files && !other.starts_with("--") => a.files.push(other.into()),
            other => return Err(format!("unknown argument {other}")),
        }
        if arg != "--files" && !arg.starts_with("--") {
            continue;
        }
        if arg != "--files" {
            in_files = false;
        }
    }
    Ok(a)
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let mut report = header();
    if args.version {
        let l = &report["libraw"];
        println!(
            "LibRaw {} (number {}) link={} route={} build_mode={}",
            l["version_string"].as_str().unwrap_or(""),
            l["version_number"],
            l["link"].as_str().unwrap_or(""),
            report["platform"]["route"].as_str().unwrap_or(""),
            l["build_mode"].as_str().unwrap_or("")
        );
        println!(
            "pinned={} headers={}",
            sys::build_info::PINNED_VERSION,
            sys::build_info::HEADER_VERSION
        );
        if sys::build_info::HEADER_VERSION != sys::build_info::PINNED_VERSION {
            println!(
                "WARNING: LibRaw {} differs from the pinned {}",
                sys::build_info::HEADER_VERSION,
                sys::build_info::PINNED_VERSION
            );
        }
        return Ok(());
    }
    let mut files = Vec::new();
    if let Some(m) = &args.manifest {
        let data_dir: PathBuf = args
            .data
            .clone()
            .or_else(|| std::env::var_os("LITERAW_TESTDATA").map(PathBuf::from))
            .ok_or("set --data or LITERAW_TESTDATA")?;
        let text = std::fs::read_to_string(m).map_err(|e| format!("manifest: {e}"))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("manifest: {e}"))?;
        for e in v["files"].as_array().ok_or("manifest.files missing")? {
            let name = e["name"].as_str().ok_or("manifest name")?;
            let rel = e["path"].as_str().ok_or("manifest path")?;
            files.push(decode_one(
                name,
                &data_dir.join(rel),
                e["sha256"].as_str(),
                e["license"].as_str(),
                args.repeat,
            ));
        }
    }
    for p in &args.files {
        let name = p
            .file_name()
            .map_or_else(|| "?".into(), |n| n.to_string_lossy().into_owned());
        files.push(decode_one(&name, p, None, None, args.repeat));
    }
    if files.is_empty() {
        return Err("nothing to do: give --manifest or --files".into());
    }
    report["files"] = Value::Array(files);
    let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    match &args.out {
        Some(p) => std::fs::write(p, text).map_err(|e| format!("write report: {e}"))?,
        None => println!("{text}"),
    }
    Ok(())
}

fn main() -> ExitCode {
    // A panic must never cross FFI frames; catch and report as a usage failure.
    match std::panic::catch_unwind(run) {
        Ok(Ok(())) => ExitCode::SUCCESS,
        Ok(Err(e)) => {
            eprintln!("decode_report: {e}");
            ExitCode::from(2)
        }
        Err(_) => {
            eprintln!("decode_report: internal panic");
            ExitCode::from(101)
        }
    }
}
