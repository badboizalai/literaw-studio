//! T-P11-01 spike. `spike-p11-open <out.json> <raw files...>`; env `P11_RUNS` (default 20).
use std::ffi::{CStr, c_void};
use std::time::Instant;

use literaw_raw_sys as raw;
use serde_json::{Value, json};

struct Mosaic {
    w: u32,
    h: u32,
    pitch: u32,
    xtrans: bool,
    camera: String,
    data: Vec<u8>,
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

fn stat(mut v: Vec<f64>) -> Value {
    v.sort_by(f64::total_cmp);
    let p95 = v[(v.len() * 95).div_ceil(100) - 1];
    json!({"median": v[v.len() / 2], "p95": p95, "n": v.len()})
}

fn unpack(file: &[u8]) -> (f64, Mosaic) {
    // SAFETY: the handle is checked non-null, `file` outlives it, `raw_image` holds
    // `raw_height * raw_pitch` bytes and is copied out before `libraw_close`.
    unsafe {
        let h = raw::libraw_init(0);
        assert!(!h.is_null());
        let t = Instant::now();
        assert_eq!(
            raw::libraw_open_buffer(h, file.as_ptr().cast::<c_void>(), file.len()),
            0
        );
        assert_eq!(raw::libraw_unpack(h), 0);
        let took = ms(t);
        let d = &*h;
        assert!(!d.rawdata.raw_image.is_null(), "not a mosaic RAW");
        let (ht, pitch) = (u32::from(d.sizes.raw_height), d.sizes.raw_pitch);
        let data =
            std::slice::from_raw_parts(d.rawdata.raw_image.cast::<u8>(), (ht * pitch) as usize)
                .to_vec();
        let m = Mosaic {
            w: u32::from(d.sizes.raw_width),
            h: ht,
            pitch,
            xtrans: d.idata.filters == 9,
            camera: CStr::from_ptr(d.idata.model.as_ptr())
                .to_string_lossy()
                .into_owned(),
            data,
        };
        raw::libraw_close(h);
        (took, m)
    }
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    module: wgpu::ShaderModule,
}

impl Gpu {
    fn tex(&self, (w, h): (u32, u32), format: wgpu::TextureFormat) -> wgpu::Texture {
        use wgpu::TextureUsages as U;
        let extra = if format == wgpu::TextureFormat::R16Uint {
            U::COPY_DST
        } else {
            U::STORAGE_BINDING
        };
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: U::TEXTURE_BINDING | extra,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    fn pipeline(&self, entry: &str) -> wgpu::ComputePipeline {
        self.device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &self.module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
    }

    /// Records one compute pass; `binds` are the (binding, resource) pairs the entry point uses.
    fn pass(
        &self,
        enc: &mut wgpu::CommandEncoder,
        p: &wgpu::ComputePipeline,
        binds: &[(u32, wgpu::BindingResource)],
        size: (u32, u32),
    ) {
        let entries: Vec<_> = binds
            .iter()
            .map(|(b, r)| wgpu::BindGroupEntry {
                binding: *b,
                resource: r.clone(),
            })
            .collect();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &p.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut c = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        c.set_pipeline(p);
        c.set_bind_group(0, &group, &[]);
        c.dispatch_workgroups(size.0.div_ceil(8), size.1.div_ceil(8), 1);
    }

    /// Submits and blocks until the GPU is idle.
    fn run(&self, f: impl FnOnce(&mut wgpu::CommandEncoder)) -> f64 {
        let t = Instant::now();
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        f(&mut enc);
        self.queue.submit([enc.finish()]);
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        ms(t)
    }
}

fn view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor::default())
}

fn bench_gpu(g: &Gpu, m: &Mosaic, runs: usize) -> Value {
    use wgpu::BindingResource::TextureView as Tv;
    use wgpu::TextureFormat::{R16Uint, Rgba16Float};
    let factor = if m.xtrans { 3 } else { 2 };
    let l1 = (m.w / factor, m.h / factor);
    // Index 0..4 = L1..L4.
    let sizes: Vec<_> = (0..4)
        .map(|k| (l1.0.div_ceil(1 << k), l1.1.div_ceil(1 << k)))
        .collect();
    let bin = g.pipeline(if m.xtrans { "bin_xtrans" } else { "bin_bayer" });
    let down = g.pipeline("down");
    let kernels = ["k_exposure", "k_tone", "k_blur", "k_sat", "k_blur"].map(|e| g.pipeline(e));
    let pack = g.pipeline("pack");

    let mosaic = g.tex((m.w, m.h), R16Uint);
    let mv = view(&mosaic);
    let levels: Vec<_> = sizes
        .iter()
        .map(|&s| view(&g.tex(s, Rgba16Float)))
        .collect();
    // Ping-pong pair per graph level.
    let work = |s| [view(&g.tex(s, Rgba16Float)), view(&g.tex(s, Rgba16Float))];
    let (w2, w3) = (work(sizes[1]), work(sizes[2]));
    let bytes = u64::from(sizes[1].0 * sizes[1].1) * 4;
    let buf = |usage| {
        g.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes,
            usage,
            mapped_at_creation: false,
        })
    };
    let packed = buf(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let map = buf(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);

    let graph = |src: &wgpu::TextureView, w: &[wgpu::TextureView; 2], size| {
        g.run(|e| {
            let mut input = src;
            for (i, k) in kernels.iter().enumerate() {
                g.pass(e, k, &[(1, Tv(input)), (2, Tv(&w[i % 2]))], size);
                input = &w[i % 2];
            }
        })
    };

    let mut t: [Vec<f64>; 6] = Default::default();
    for i in 0..=runs {
        let start = Instant::now();
        g.queue.write_texture(
            mosaic.as_image_copy(),
            &m.data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(m.pitch),
                rows_per_image: None,
            },
            mosaic.size(),
        );
        g.queue.submit([]);
        g.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let upload = ms(start);
        let pyramid = g.run(|e| {
            g.pass(e, &bin, &[(0, Tv(&mv)), (2, Tv(&levels[0]))], sizes[0]);
            for k in 1..4 {
                g.pass(
                    e,
                    &down,
                    &[(1, Tv(&levels[k - 1])), (2, Tv(&levels[k]))],
                    sizes[k],
                );
            }
        });
        let l3 = graph(&levels[2], &w3, sizes[2]);
        let l2 = graph(&levels[1], &w2, sizes[1]);
        // Readback of the final L2 frame as RGBA8 (the F02 sink input).
        let start = Instant::now();
        g.run(|e| {
            // Kernel 5 (index 4) wrote w2[0].
            g.pass(
                e,
                &pack,
                &[(1, Tv(&w2[0])), (3, packed.as_entire_binding())],
                sizes[1],
            );
            e.copy_buffer_to_buffer(&packed, 0, &map, 0, bytes);
        });
        map.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        g.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let frame = map.slice(..).get_mapped_range().expect("mapped").to_vec();
        map.unmap();
        let readback = ms(start);
        // Self-check: the whole chain really ran.
        assert!(
            frame.iter().step_by(4).any(|&b| b != 0),
            "GPU chain produced a black frame"
        );
        if i > 0 {
            // Run 0 is warm-up.
            let total = upload + pyramid + l3 + l2 + readback;
            for (v, x) in t.iter_mut().zip([upload, pyramid, l3, l2, readback, total]) {
                v.push(x);
            }
        }
    }
    let [upload, pyramid, l3, l2, readback, total] = t.map(stat);
    json!({"upload": upload, "bin_pyramid": pyramid, "graph_l3": l3, "graph_l2": l2,
           "readback_l2": readback, "gpu_total": total, "l2_size": [sizes[1].0, sizes[1].1]})
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args
        .next()
        .expect("usage: spike-p11-open <out.json> <raw files...>");
    let runs: usize = std::env::var("P11_RUNS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);

    let instance = wgpu::Instance::default();
    let backends = if cfg!(windows) {
        wgpu::Backends::DX12
    } else {
        wgpu::Backends::all()
    };
    let gpus: Vec<_> = futures_executor::block_on(instance.enumerate_adapters(backends))
        .into_iter()
        .filter(|a| a.get_info().device_type != wgpu::DeviceType::Cpu)
        .map(|a| {
            let desc = wgpu::DeviceDescriptor {
                required_limits: a.limits(),
                ..Default::default()
            };
            let (device, queue) =
                futures_executor::block_on(a.request_device(&desc)).expect("device");
            let module = device.create_shader_module(wgpu::include_wgsl!("shaders.wgsl"));
            (
                a.get_info(),
                Gpu {
                    device,
                    queue,
                    module,
                },
            )
        })
        .collect();
    assert!(!gpus.is_empty(), "no GPU adapter");

    let mut files = Vec::new();
    for path in args {
        let bytes = std::fs::read(&path).expect("read RAW");
        let mut times = Vec::new();
        let (_, mut m) = unpack(&bytes); // warm-up
        for _ in 0..runs.min(10) {
            let (t, next) = unpack(&bytes);
            times.push(t);
            m = next;
        }
        let unpack = stat(times);
        eprintln!("{} {}x{} unpack {}", m.camera, m.w, m.h, unpack["median"]);
        let per_gpu: Vec<_> = gpus
            .iter()
            .map(|(info, g)| {
                let r = bench_gpu(g, &m, runs);
                eprintln!("  {}: gpu_total {}", info.name, r["gpu_total"]["median"]);
                json!({"adapter": info.name, "type": format!("{:?}", info.device_type),
                       "driver": info.driver_info, "ms": r})
            })
            .collect();
        let name = std::path::Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        files.push(
            json!({"file": name, "camera": m.camera, "raw_size": [m.w, m.h],
            "xtrans": m.xtrans, "unpack_ms": unpack, "gpus": per_gpu}),
        );
    }
    std::fs::write(&out, serde_json::to_string_pretty(&files).expect("json")).expect("write");
}
