//! Blit L0 tiles over a temporary L1 preview in one GPU render pass.

use literaw_gpu::nodes::demosaic::wgpu::{self, util::DeviceExt};

use super::{Viewport, ViewportError, ViewportRenderer};
use crate::graph::Roi;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

const BLIT: &str = r"
struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@group(0) @binding(0) var pixels: texture_2d<f32>;
@group(0) @binding(1) var sampling: sampler;

@vertex fn vertex(@location(0) position: vec2f, @location(1) uv: vec2f) -> Vertex {
    return Vertex(vec4f(position, 0.0, 1.0), uv);
}

@fragment fn fragment(input: Vertex) -> @location(0) vec4f {
    return textureSampleLevel(pixels, sampling, input.uv, 0.0);
}
";

pub struct ViewportFrame {
    /// Linear RGBA16F, ready for output colour conversion and the preview sink.
    pub texture: wgpu::Texture,
    pub params_version: u32,
    pub is_final: bool,
}

/// Device-local blit pipeline. Reuse it across frames.
pub struct ViewportComposer {
    pipeline: wgpu::RenderPipeline,
    nearest: wgpu::Sampler,
    linear: wgpu::Sampler,
}

impl ViewportComposer {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("viewport blit"),
            source: wgpu::ShaderSource::Wgsl(BLIT.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("viewport blit"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..wgpu::PrimitiveState::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = |filter| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: filter,
                min_filter: filter,
                ..wgpu::SamplerDescriptor::default()
            })
        };
        Self {
            pipeline,
            nearest: sampler(wgpu::FilterMode::Nearest),
            linear: sampler(wgpu::FilterMode::Linear),
        }
    }

    /// Encode a single device-pixel frame. The linear L1 source covers the same post-crop
    /// image as the L0 tiles. Textures and encoder belong to the composer's device.
    ///
    /// # Errors
    /// Invalid viewport, canvas exceeding the device limit, or incompatible L1 texture.
    pub fn encode(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        renderer: &mut ViewportRenderer,
        vp: Viewport,
        l1: &wgpu::Texture,
    ) -> Result<ViewportFrame, ViewportError> {
        if !vp.valid()
            || vp.canvas_px_w.max(vp.canvas_px_h) > device.limits().max_texture_dimension_2d
        {
            return Err(ViewportError::Extent);
        }
        if !sampleable(l1) {
            return Err(ViewportError::LevelOneTexture);
        }
        let mut missing = false;
        let mut is_final = true;
        let mut draws = Vec::new();
        for pos in renderer.visible(vp) {
            let roi = renderer.roi(pos);
            if let Some(tile) = renderer.cache.touch(pos) {
                draws.push((roi, tile.texture.clone(), &self.nearest));
                is_final &= tile.version == renderer.version;
            } else {
                missing = true;
                is_final = false;
            }
        }
        if missing {
            let [w, h] = renderer.image;
            draws.insert(0, (Roi { x: 0, y: 0, w, h }, l1.clone(), &self.linear));
        }

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("viewport frame"),
            size: wgpu::Extent3d {
                width: vp.canvas_px_w,
                height: vp.canvas_px_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let output = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("compose viewport"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &output,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..wgpu::RenderPassDescriptor::default()
        });
        if !draws.is_empty() {
            let vertices = draws
                .iter()
                .flat_map(|(roi, _, _)| quad(vp, *roi))
                .collect::<Vec<_>>();
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("viewport quads"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_vertex_buffer(0, buffer.slice(..));
            let layout = self.pipeline.get_bind_group_layout(0);
            for ((_, source, sampler), start) in draws.iter().zip((0..).step_by(4)) {
                let view = source.create_view(&wgpu::TextureViewDescriptor::default());
                let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        },
                    ],
                });
                pass.set_bind_group(0, &bind, &[]);
                pass.draw(start..start + 4, 0..1);
            }
        }
        drop(pass);
        Ok(ViewportFrame {
            texture,
            params_version: renderer.version,
            is_final,
        })
    }
}

pub(super) fn sampleable(texture: &wgpu::Texture) -> bool {
    texture.format() == FORMAT
        && texture.dimension() == wgpu::TextureDimension::D2
        && texture.depth_or_array_layers() == 1
        && texture.sample_count() == 1
        && texture
            .usage()
            .contains(wgpu::TextureUsages::TEXTURE_BINDING)
}

#[allow(clippy::cast_possible_truncation)]
fn quad(vp: Viewport, Roi { x, y, w, h }: Roi) -> [[f32; 4]; 4] {
    let x_at = |x| ((f64::from(x) - f64::from(vp.x)) / f64::from(vp.w) * 2.0 - 1.0) as f32;
    let y_at = |y| (1.0 - (f64::from(y) - f64::from(vp.y)) / f64::from(vp.h) * 2.0) as f32;
    let (left, top, right, bottom) = (x_at(x), y_at(y), x_at(x + w), y_at(y + h));
    [
        [left, top, 0.0, 0.0],
        [left, bottom, 0.0, 1.0],
        [right, top, 1.0, 0.0],
        [right, bottom, 1.0, 1.0],
    ]
}
