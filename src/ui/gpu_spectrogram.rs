use std::sync::Arc;

use iced::Rectangle;
use iced::mouse;
use iced::wgpu;
use iced::widget::shader;

use crate::core::palette::Palette;
use crate::render::gpu::{PALETTE_LUT_LEN, build_palette_lut_bytes};
use crate::render::ruler::{BPAD, LPAD, RPAD, TPAD};

const REALTIME_WGSL: &str = r#"
struct RealtimeParams {
    bounds_w: f32,
    bounds_h: f32,
    lpad: f32,
    tpad: f32,
    spec_w: f32,
    spec_h: f32,
    lrange: f32,
    urange: f32,
    src_w: u32,
    src_h: u32,
    is_srgb_target: u32,
    has_data: u32,
};

@group(0) @binding(0) var<uniform> params: RealtimeParams;
@group(0) @binding(1) var<storage, read> db_values: array<f32>;
@group(0) @binding(2) var<storage, read> palette_lut: array<vec4<f32>>;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VertexOut {
    var pos = vec2<f32>(-1.0, -1.0);
    var uv = vec2<f32>(0.0, 1.0);
    if (vid == 1u) {
        pos = vec2<f32>(3.0, -1.0);
        uv = vec2<f32>(2.0, 1.0);
    } else if (vid == 2u) {
        pos = vec2<f32>(-1.0, 3.0);
        uv = vec2<f32>(0.0, -1.0);
    }
    var out: VertexOut;
    out.position = vec4<f32>(pos, 0.0, 1.0);
    out.uv = uv;
    return out;
}

const PALETTE_STEPS: f32 = 1024.0;

fn sample_palette_color(val: f32) -> vec3<f32> {
    let bits = bitcast<u32>(val);
    if ((bits & 0x7f800000u) == 0x7f800000u || val < -1e20) {
        return vec3<f32>(0.0, 0.0, 0.0);
    }
    let span = max(params.urange - params.lrange, 1.0);
    let level = clamp((val - params.lrange) / span, 0.0, 1.0);
    let scaled = level * PALETTE_STEPS;
    let idx0 = u32(floor(scaled));
    let idx1 = min(idx0 + 1u, 1024u);
    let frac = scaled - f32(idx0);
    return mix(palette_lut[idx0].rgb, palette_lut[idx1].rgb, frac);
}

fn sample_db_color(x: u32, y: u32) -> vec3<f32> {
    let band = params.src_h - 1u - y;
    let val = db_values[x * params.src_h + band];
    return sample_palette_color(val);
}

fn bayer4x4(x: u32, y: u32) -> f32 {
    let idx = ((y & 3u) << 2u) | (x & 3u);
    switch idx {
        case 0u: { return 0.0; }
        case 1u: { return 8.0; }
        case 2u: { return 2.0; }
        case 3u: { return 10.0; }
        case 4u: { return 12.0; }
        case 5u: { return 4.0; }
        case 6u: { return 14.0; }
        case 7u: { return 6.0; }
        case 8u: { return 3.0; }
        case 9u: { return 11.0; }
        case 10u: { return 1.0; }
        case 11u: { return 9.0; }
        case 12u: { return 15.0; }
        case 13u: { return 7.0; }
        case 14u: { return 13.0; }
        default: { return 5.0; }
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let lx = in.uv.x * params.bounds_w;
    let ly = in.uv.y * params.bounds_h;

    if (params.has_data == 0u || params.src_w == 0u || params.src_h == 0u
        || params.spec_w <= 1.0 || params.spec_h <= 1.0
        || lx < params.lpad || lx >= params.lpad + params.spec_w
        || ly < params.tpad || ly >= params.tpad + params.spec_h) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let u = clamp((lx - params.lpad) / params.spec_w, 0.0, 1.0);
    let v = clamp((ly - params.tpad) / params.spec_h, 0.0, 1.0);

    let sx = clamp(u * f32(params.src_w) - 0.5, 0.0, max(f32(params.src_w) - 1.0, 0.0));
    let sy = clamp(v * f32(params.src_h) - 0.5, 0.0, max(f32(params.src_h) - 1.0, 0.0));

    let x0 = u32(floor(sx));
    let y0 = u32(floor(sy));
    let x1 = min(x0 + 1u, params.src_w - 1u);
    let y1 = min(y0 + 1u, params.src_h - 1u);
    let fx = sx - f32(x0);
    let fy = sy - f32(y0);

    let top = mix(sample_db_color(x0, y0), sample_db_color(x1, y0), fx);
    let bot = mix(sample_db_color(x0, y1), sample_db_color(x1, y1), fx);
    var rgb = mix(top, bot, fy);

    // 4x4 Bayer ordered dithering to eliminate 8-bit banding on smooth dark gradients.
    let bx = u32(floor(in.position.x)) & 3u;
    let by = u32(floor(in.position.y)) & 3u;
    let dither = (bayer4x4(bx, by) / 16.0 - 0.5) / 255.0;
    rgb = clamp(rgb + vec3<f32>(dither), vec3<f32>(0.0), vec3<f32>(1.0));

    if (params.is_srgb_target == 1u) {
        rgb = vec3<f32>(
            srgb_to_linear(rgb.r),
            srgb_to_linear(rgb.g),
            srgb_to_linear(rgb.b),
        );
    }

    return vec4<f32>(rgb, 1.0);
}
"#;

/// Iced `Shader` program rendering the spectrogram plot directly on the GPU from raw dB floats.
pub struct GpuSpectrogram {
    pub values: Arc<Vec<f32>>,
    pub values_rev: u64,
    pub src_w: u32,
    pub src_h: u32,
    pub has_data: bool,
    pub palette: Palette,
    pub lrange: i32,
    pub urange: i32,
}

#[derive(Debug)]
pub struct GpuSpectrogramPrimitive {
    values: Arc<Vec<f32>>,
    values_rev: u64,
    src_w: u32,
    src_h: u32,
    has_data: bool,
    palette: Palette,
    lrange: i32,
    urange: i32,
}

impl<Message> shader::Program<Message> for GpuSpectrogram {
    type State = ();
    type Primitive = GpuSpectrogramPrimitive;

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: mouse::Cursor,
        _bounds: Rectangle,
    ) -> Self::Primitive {
        GpuSpectrogramPrimitive {
            values: Arc::clone(&self.values),
            values_rev: self.values_rev,
            src_w: self.src_w,
            src_h: self.src_h,
            has_data: self.has_data,
            palette: self.palette,
            lrange: self.lrange,
            urange: self.urange,
        }
    }
}

pub struct GpuSpectrogramPipeline {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    uniform_buf: wgpu::Buffer,
    lut_buf: wgpu::Buffer,
    db_buf: wgpu::Buffer,
    db_buf_capacity: u64,
    bind_group: wgpu::BindGroup,
    uploaded_rev: u64,
    uploaded_palette: Option<Palette>,
    is_srgb_target: bool,
    max_storage_binding: u64,
}

const UNIFORM_SIZE_BYTES: u64 = 48;

fn create_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    db_buf: &wgpu::Buffer,
    lut_buf: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("spektherum-rt-bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: db_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: lut_buf.as_entire_binding(),
            },
        ],
    })
}

impl shader::Pipeline for GpuSpectrogramPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("spektherum-rt-shader"),
            source: wgpu::ShaderSource::Wgsl(REALTIME_WGSL.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("spektherum-rt-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("spektherum-rt-pipeline-layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("spektherum-rt-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("spektherum-rt-uniforms"),
            size: UNIFORM_SIZE_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lut_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("spektherum-rt-lut"),
            size: (PALETTE_LUT_LEN * 16) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let initial_db_capacity = 64u64;
        let db_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("spektherum-rt-db"),
            size: initial_db_capacity,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group =
            create_bind_group(device, &bind_group_layout, &uniform_buf, &db_buf, &lut_buf);

        Self {
            pipeline,
            bind_group_layout,
            uniform_buf,
            lut_buf,
            db_buf,
            db_buf_capacity: initial_db_capacity,
            bind_group,
            uploaded_rev: 0,
            uploaded_palette: None,
            is_srgb_target: format.is_srgb(),
            max_storage_binding: u64::from(device.limits().max_storage_buffer_binding_size),
        }
    }
}

impl shader::Primitive for GpuSpectrogramPrimitive {
    type Pipeline = GpuSpectrogramPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        _viewport: &shader::Viewport,
    ) {
        if pipeline.uploaded_palette != Some(self.palette) {
            let lut_bytes = build_palette_lut_bytes(self.palette);
            queue.write_buffer(&pipeline.lut_buf, 0, &lut_bytes);
            pipeline.uploaded_palette = Some(self.palette);
        }

        let expected_len = (self.src_w as usize).saturating_mul(self.src_h as usize);
        let valid_data = self.has_data
            && expected_len > 0
            && self.values.len() == expected_len
            && (expected_len as u64).saturating_mul(4) <= pipeline.max_storage_binding;

        if valid_data && pipeline.uploaded_rev != self.values_rev {
            let needed_bytes = (expected_len as u64) * 4;
            if needed_bytes > pipeline.db_buf_capacity {
                let new_capacity = needed_bytes
                    .next_power_of_two()
                    .min(pipeline.max_storage_binding)
                    .max(needed_bytes);
                pipeline.db_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("spektherum-rt-db"),
                    size: new_capacity,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                pipeline.db_buf_capacity = new_capacity;
                pipeline.bind_group = create_bind_group(
                    device,
                    &pipeline.bind_group_layout,
                    &pipeline.uniform_buf,
                    &pipeline.db_buf,
                    &pipeline.lut_buf,
                );
            }

            let mut db_bytes = Vec::with_capacity(needed_bytes as usize);
            for &v in self.values.iter() {
                db_bytes.extend_from_slice(&v.to_le_bytes());
            }
            queue.write_buffer(&pipeline.db_buf, 0, &db_bytes);
            pipeline.uploaded_rev = self.values_rev;
        }

        let spec_w = (bounds.width - LPAD - RPAD).max(0.0);
        let spec_h = (bounds.height - TPAD - BPAD).max(0.0);

        let mut uniforms = Vec::with_capacity(UNIFORM_SIZE_BYTES as usize);
        uniforms.extend_from_slice(&bounds.width.to_le_bytes());
        uniforms.extend_from_slice(&bounds.height.to_le_bytes());
        uniforms.extend_from_slice(&LPAD.to_le_bytes());
        uniforms.extend_from_slice(&TPAD.to_le_bytes());
        uniforms.extend_from_slice(&spec_w.to_le_bytes());
        uniforms.extend_from_slice(&spec_h.to_le_bytes());
        uniforms.extend_from_slice(&(self.lrange as f32).to_le_bytes());
        uniforms.extend_from_slice(&(self.urange as f32).to_le_bytes());
        uniforms.extend_from_slice(&self.src_w.to_le_bytes());
        uniforms.extend_from_slice(&self.src_h.to_le_bytes());
        uniforms.extend_from_slice(&(u32::from(pipeline.is_srgb_target)).to_le_bytes());
        uniforms.extend_from_slice(&(u32::from(valid_data)).to_le_bytes());
        queue.write_buffer(&pipeline.uniform_buf, 0, &uniforms);
    }

    fn draw(&self, pipeline: &Self::Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        render_pass.set_pipeline(&pipeline.pipeline);
        render_pass.set_bind_group(0, &pipeline.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
        true
    }
}
