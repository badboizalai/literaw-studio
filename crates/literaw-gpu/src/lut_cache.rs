//! LUT của N13 trên GPU (SPEC-P08 plan §2.11): nạp nền, LRU [`LutLimits::GPU_CACHE_LUTS`].

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use literaw_color::lut::{CubeFile, LutLimits};
use wgpu::util::DeviceExt;

/// Một `CubeFile` đã nạp: texture 3D `rgba32float` và shaper 1D.
pub struct GpuLut {
    pub lut3d: wgpu::Texture,
    /// Miền min RGB, max RGB, rồi dữ liệu xen kẽ RGB.
    pub lut1d: wgpu::Buffer,
    pub(crate) domain: [[f32; 4]; 2],
    /// 0 = không có phần đó.
    pub(crate) size3d: u32,
    pub(crate) size1d: u32,
}

impl GpuLut {
    /// Chép LUT vào hàng đợi; lần `submit` kế tiếp dùng được ngay. Gọi được từ luồng bất kỳ.
    ///
    /// Yêu cầu dữ liệu đủ `size³` và `size3d ≤ 65` (parser và thư viện LUT bảo đảm).
    #[must_use]
    pub fn upload(device: &wgpu::Device, queue: &wgpu::Queue, cube: &CubeFile) -> Self {
        let vec4 = |[r, g, b]: [f32; 3]| [r, g, b, 0.0];
        // Binding vẫn phải có khi LUT thiếu phần 3D hoặc 1D.
        let texels = cube.lut3d.as_ref().map_or_else(
            || vec![[0.0; 4]],
            |l| l.data.iter().map(|&c| vec4(c)).collect(),
        );
        let shaper = cube.shaper.as_ref().map_or_else(
            || vec![[0.0; 3]],
            |l| [&[l.domain_min, l.domain_max], &l.data[..]].concat(),
        );
        let size3d = cube.lut3d.as_ref().map_or(0, |l| l.size);
        let side = size3d.max(1);
        Self {
            lut3d: device.create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("look lut3d"),
                    size: wgpu::Extent3d {
                        width: side,
                        height: side,
                        depth_or_array_layers: side,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D3,
                    format: wgpu::TextureFormat::Rgba32Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                bytemuck::cast_slice(&texels),
            ),
            lut1d: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("look lut1d"),
                contents: bytemuck::cast_slice(&shaper),
                usage: wgpu::BufferUsages::STORAGE,
            }),
            domain: cube
                .lut3d
                .as_ref()
                .map_or([[0.0; 4]; 2], |l| [vec4(l.domain_min), vec4(l.domain_max)]),
            size3d,
            size1d: cube.shaper.as_ref().map_or(0, |l| l.size),
        }
    }
}

/// LUT trên GPU và `LookParams.input_space` của nó (0 srgb, 1 `rec709_g24`, 2 log).
pub type SpacedLut = (Arc<GpuLut>, u32);

/// Chuỗi N13 đang hiển thị: LUT đầu và LUT thứ hai (nếu có).
pub type LutChain = (SpacedLut, Option<SpacedLut>);

/// LUT cần hiển thị; `id` là id nội dung trong thư viện (REQ-P08-13).
#[derive(Clone, Copy)]
pub struct LutRef<'a> {
    pub id: &'a str,
    pub cube: &'a Arc<CubeFile>,
    pub input_space: u32,
}

type Uploaded = (String, GpuLut);

pub struct LutCache {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// Cũ nhất trước.
    ready: Vec<(String, Arc<GpuLut>)>,
    pending: Vec<String>,
    tx: Sender<Uploaded>,
    /// `Mutex` chỉ để `LutCache` là `Sync`.
    rx: Mutex<Receiver<Uploaded>>,
    on_ready: Arc<dyn Fn() + Send + Sync>,
}

impl LutCache {
    /// `on_ready` chạy trên luồng nạp mỗi khi một LUT lên GPU xong: nơi gọi dựng lại khung.
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        on_ready: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (tx, rx) = channel();
        Self {
            device,
            queue,
            ready: Vec::new(),
            pending: Vec::new(),
            tx,
            rx: Mutex::new(rx),
            on_ready: Arc::new(on_ready),
        }
    }

    /// Số LUT đang giữ, ≤ [`LutLimits::GPU_CACHE_LUTS`].
    #[must_use]
    pub fn len(&self) -> usize {
        self.ready.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ready.is_empty()
    }

    /// Chuyển `shown` sang chuỗi `first` → `second` khi mọi LUT đã ở trên GPU (trả `true`).
    /// Chưa đủ thì nạp nền phần thiếu và giữ nguyên `shown`, để khung hình không chớp.
    pub fn update(
        &mut self,
        shown: &mut Option<LutChain>,
        first: LutRef<'_>,
        second: Option<LutRef<'_>>,
    ) -> bool {
        self.collect();
        // Hỏi cả hai trước khi xét kết quả để hai LUT nạp song song.
        let a = self.get(first);
        let b = second.map(|s| self.get(s));
        let (Some(a), Some(b)) = (a, b.map_or(Some(None), |b| b.map(Some))) else {
            return false;
        };
        *shown = Some((a, b));
        true
    }

    /// Nhận các LUT nạp xong, loại LUT lâu không dùng nhất.
    fn collect(&mut self) {
        let rx = self.rx.get_mut().unwrap_or_else(PoisonError::into_inner);
        for (id, lut) in rx.try_iter() {
            self.pending.retain(|p| *p != id);
            self.ready.push((id, Arc::new(lut)));
        }
        let excess = self.ready.len().saturating_sub(LutLimits::GPU_CACHE_LUTS);
        self.ready.drain(..excess);
    }

    fn get(&mut self, want: LutRef<'_>) -> Option<SpacedLut> {
        if let Some(i) = self.ready.iter().position(|(id, _)| id == want.id) {
            let entry = self.ready.remove(i);
            let lut = Arc::clone(&entry.1);
            self.ready.push(entry);
            return Some((lut, want.input_space));
        }
        if !self.pending.iter().any(|p| p == want.id) {
            self.pending.push(want.id.to_owned());
            let (device, queue) = (self.device.clone(), self.queue.clone());
            let (id, cube) = (want.id.to_owned(), Arc::clone(want.cube));
            let (tx, on_ready) = (self.tx.clone(), Arc::clone(&self.on_ready));
            std::thread::spawn(move || {
                // Lỗi gửi = cache đã bị hủy, không còn ai cần LUT.
                if tx
                    .send((id, GpuLut::upload(&device, &queue, &cube)))
                    .is_ok()
                {
                    on_ready();
                }
            });
        }
        None
    }
}
