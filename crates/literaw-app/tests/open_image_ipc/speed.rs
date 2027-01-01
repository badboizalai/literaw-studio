//! T-P12-15 (TC-PERF-EXP-001, -002, TC-PERF-PYR-001): times one real export or one real open on
//! the GPU of this machine, with a synthetic RAW. Run one mode per process, so the peak is its own:
//! `cargo test --release -p literaw-app --test open_image_ipc -- --ignored --exact --nocapture speed::report`
//!
//! - `LITERAW_SPEED`: `open`, `jpeg` (q90, 2048 px) or `tiff` (16-bit, full size)
//! - `LITERAW_SPEED_CFA`: `bayer` or `xtrans`; `LITERAW_EXPORT_TEST_SIZE`: for example `6000x4000`
//! - `LITERAW_SPEED_GPU`: `auto`, `warp` or `<vendor>:<device>:<n>`

use std::collections::BTreeMap;

use literaw_app::shell::app_memory::app_memory;
use literaw_core::settings::GpuBackend;
use literaw_gpu::adapters::list_adapters;
use literaw_gpu::selftest::{SelftestConfig, acquire_adapter};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;

use super::*;

const LONG: Duration = Duration::from_mins(30);
const XTRANS: [u8; 36] = [
    1, 1, 0, 1, 1, 2, 1, 1, 2, 1, 1, 0, 2, 0, 1, 0, 2, 1, 1, 1, 2, 1, 1, 0, 1, 1, 0, 1, 1, 2, 0, 2,
    1, 2, 0, 1,
];

/// Time inside each span, by name and `id` or `step`.
#[derive(Clone, Default)]
struct Busy(Arc<Mutex<BTreeMap<String, (Duration, u32)>>>);

struct Label(String);

impl Visit for Label {
    fn record_debug(&mut self, _: &Field, _: &dyn std::fmt::Debug) {}

    fn record_str(&mut self, field: &Field, value: &str) {
        if matches!(field.name(), "id" | "step") {
            self.0 = format!("{} {value}", self.0);
        }
    }
}

impl<S: tracing::Subscriber + for<'a> LookupSpan<'a>> Layer<S> for Busy {
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let mut label = Label(attrs.metadata().name().to_owned());
        attrs.record(&mut label);
        ctx.span(id).unwrap().extensions_mut().insert(label);
    }

    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        // A fallback to the CPU is only a warning.
        if *event.metadata().level() <= tracing::Level::WARN {
            let mut text = Text(event.metadata().target().to_owned());
            event.record(&mut text);
            println!("  ! {}", text.0);
        }
    }

    fn on_enter(&self, id: &Id, ctx: Context<'_, S>) {
        let span = ctx.span(id).unwrap();
        span.extensions_mut().replace(Instant::now());
    }

    fn on_exit(&self, id: &Id, ctx: Context<'_, S>) {
        let span = ctx.span(id).unwrap();
        let extensions = span.extensions();
        if let (Some(Label(label)), Some(entered)) =
            (extensions.get::<Label>(), extensions.get::<Instant>())
        {
            let mut busy = self.0.lock().unwrap();
            let (time, calls) = busy.entry(label.clone()).or_default();
            *time += entered.elapsed();
            *calls += 1;
        }
    }
}

struct Text(String);

impl Visit for Text {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0 = format!("{} {}={value:?}", self.0, field.name());
    }
}

impl Busy {
    fn take(&self) -> BTreeMap<String, (Duration, u32)> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }

    fn print(&self, title: &str) {
        println!("  [{title}]");
        for (label, (time, calls)) in self.take() {
            if time > Duration::from_millis(5) {
                println!("    {label:<24} {:>9.3} s  x{calls}", time.as_secs_f64());
            }
        }
    }
}

/// A noisy DNG of `w`×`h`, uncompressed: real cameras add their decompression to `decode`.
fn big_raw(xtrans: bool, (w, h): (u32, u32)) -> Vec<u8> {
    let mut tags = vec![color_matrix()];
    if xtrans {
        // They follow the 2×2 entries of the fixture, so LibRaw keeps these.
        tags.push((33421, 3, 2, vec![6, 0, 6, 0]));
        tags.push((33422, 1, 36, XTRANS.to_vec()));
    }
    let mut dng = fixture::dng_tagged(1, &[], tags);
    dng.truncate(dng.len() - 64 * 48 * 2);
    let count = usize::from(u16::from_le_bytes([dng[8], dng[9]]));
    for field in dng[10..].chunks_exact_mut(12).take(count) {
        let value = match u16::from_le_bytes([field[0], field[1]]) {
            256 => w,
            257 | 278 => h,
            279 => w * h * 2,
            _ => continue,
        };
        field[8..12].copy_from_slice(&value.to_le_bytes());
    }
    let mut rng = 123_u32;
    for y in 0..h {
        for x in 0..w {
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let level = 4000 + (x / 2 * 13 + y / 2 * 17) % 24_000 + (rng >> 20) % 700;
            dng.extend_from_slice(&u16::try_from(level).unwrap().to_le_bytes());
        }
    }
    dng
}

/// A usual edit: exposure, tone, presence, colour, and the default denoise and sharpening.
fn edits() -> Value {
    json!({"params": {
        "exposure": {"ev": 0.3},
        "tone": {"contrast": 15, "highlights": -30, "shadows": 25},
        "presence": {"clarity": 10},
        "vibrance": 15
    }})
}

#[test]
#[ignore = "measurement: run with --release on a machine with a GPU"]
fn report() {
    let var = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.into());
    let mode = var("LITERAW_SPEED", "jpeg");
    if mode == "adapters" {
        for a in list_adapters() {
            println!(
                "  {} | {} | tier={:?} | integrated={} | backends={:?} | blocked={:?}",
                a.id, a.name, a.tier, a.integrated, a.backends, a.blocked_reason
            );
        }
        return;
    }
    let cfa = var("LITERAW_SPEED_CFA", "bayer");
    let size = var("LITERAW_EXPORT_TEST_SIZE", "6000x4000");
    let adapter = var("LITERAW_SPEED_GPU", "auto");
    let backend_str = var("LITERAW_SPEED_BACKEND", "dx12");
    let (settings_backend, api) = match backend_str.as_str() {
        "vulkan" => (GpuBackend::Vulkan, Api::Vulkan),
        "warp" => (GpuBackend::Warp, Api::Warp),
        _ => (GpuBackend::Dx12, Api::Dx12),
    };
    let (w, h) = size.split_once('x').unwrap();
    let dims = (w.parse().unwrap(), h.parse().unwrap());

    let busy = Busy::default();
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(busy.clone()))
        .unwrap();
    let raw = big_raw(cfa == "xtrans", dims);
    let fx = Fixture::with_cache(DevelopHost::default(), false, &raw, 1 << 30);
    drop(raw);
    fx.app
        .state::<Arc<SettingsStore>>()
        .update_internal(|s| {
            s.gpu.adapter.clone_from(&adapter);
            s.gpu.backend = settings_backend;
        })
        .unwrap();
    let wanted = SelftestConfig {
        adapter,
        backend: api,
        ..SelftestConfig::default()
    };
    let (_, gpu) = acquire_adapter(&wanted).unwrap();
    println!(
        "== {mode} {cfa} {size} on {} ({:?})",
        gpu.adapter_name, gpu.backend
    );
    fx.write_sidecar(&edits());
    busy.take();

    let done = Arc::new(AtomicBool::new(false));
    let peak = std::thread::spawn({
        let done = Arc::clone(&done);
        move || {
            let mut peak = 0;
            while !done.load(Ordering::Relaxed) {
                peak = peak.max(app_memory().unwrap().working_set_mb);
                std::thread::sleep(Duration::from_millis(50));
            }
            peak
        }
    });
    if mode == "open" {
        open_and_drag(&fx, &busy, api);
    } else {
        // The first export also opens the GPU device; later images of a batch reuse it.
        for run in ["cold", "warm"] {
            export(&fx, &busy, &mode, run);
        }
    }
    done.store(true, Ordering::Relaxed);
    println!("  peak RAM {} MiB", peak.join().unwrap());
}

fn export(fx: &Fixture, busy: &Busy, mode: &str, run: &str) {
    let (format, resize) = if mode == "tiff" {
        (
            json!({"kind": "tiff", "bits": "16", "compression": "none"}),
            json!({"mode": {"kind": "none"}}),
        )
    } else {
        (
            json!({"kind": "jpeg", "quality": 90}),
            json!({"mode": {"kind": "longEdge", "px": 2048}}),
        )
    };
    let start = Instant::now();
    let started = fx
        .invoke(
            "exp_start",
            json!({
                "imageIds": [fx.raw_id],
                "settings": {
                    "format": format, "resize": resize, "colorSpace": "srgb",
                    "destination": {"kind": "folder", "path": fx.dir.path().join(run)}
                }
            }),
        )
        .unwrap();
    loop {
        match fx.exports.recv_timeout(LONG).unwrap() {
            JobEvent::Done(event) if event.job_id.0 == started["jobId"] => {
                assert_eq!(event.summary["ok"], 1, "{}", event.summary);
                break;
            }
            JobEvent::Failed(event) => panic!("{event:?}"),
            _ => {}
        }
    }
    println!(
        "  {run} exp_start -> done {:.2} s",
        start.elapsed().as_secs_f64()
    );
    busy.print(run);
}

fn open_and_drag(fx: &Fixture, busy: &Busy, api: Api) {
    let until_final = |session: &Value, start: Instant, version: &Value, name: &str| loop {
        let (frame, _) = fx.next_within(session, LONG);
        let ms = start.elapsed().as_millis();
        fx.ack(&frame);
        if &frame["version"] == version {
            println!(
                "  {name}: L{} final={} {ms} ms",
                frame["level"], frame["final"]
            );
            if frame["final"] == true {
                break;
            }
        }
    };
    let host = DevelopHost::default();
    let choice = GpuChoice {
        adapter: fx.app.state::<Arc<SettingsStore>>().get().gpu.adapter,
        backend: api,
    };
    let start = Instant::now();
    while host.get(&choice).is_none() && !host.is_off() {
        std::thread::sleep(Duration::from_millis(10));
    }
    println!(
        "  develop device: off={} after {} ms",
        host.is_off(),
        start.elapsed().as_millis()
    );
    drop(host);

    let start = Instant::now();
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    until_final(session, start, &opened["paramsVersion"], "open");
    busy.print("open");
    for (name, patch) in [
        ("exposure 1", json!({"exposure": {"ev": 0.5}})),
        ("exposure 2", json!({"exposure": {"ev": 0.6}})),
        ("exposure 3", json!({"exposure": {"ev": 0.7}})),
        ("denoise", json!({"denoise": {"chroma": 40}})),
    ] {
        let start = Instant::now();
        let args = json!({"sessionId": session, "patch": patch});
        let update = fx.invoke("dev_set_params", args).unwrap();
        until_final(session, start, &update["paramsVersion"], name);
        busy.print(name);
    }
    fx.close(session);
}
