use std::sync::{Mutex, OnceLock};

use iced::wgpu;

use crate::core::palette::{Palette, palette_rgba16};

/// Number of intervals in the GPU palette lookup table (`PALETTE_LUT_LEN` entries = `STEPS + 1`).
pub const PALETTE_LUT_STEPS: usize = 1024;
pub const PALETTE_LUT_LEN: usize = PALETTE_LUT_STEPS + 1;

const EXPORT_COMPUTE_WGSL: &str = r#"
struct ExportParams {
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    lrange: f32,
    urange: f32,
    _pad0: u32,
    _pad1: u32,
};

@group(0) @binding(0) var<uniform> params: ExportParams;
@group(0) @binding(1) var<storage, read> db_values: array<f32>;
@group(0) @binding(2) var<storage, read> palette_lut: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> out_pixels: array<u32>;

const PALETTE_STEPS: f32 = 1024.0;

fn sample_palette_color(val: f32) -> vec3<f32> {
    let bits = bitcast<u32>(val);
    // Treat -inf, +inf, NaN, and sentinel values as unpopulated black.
    if ((bits & 0x7f800000u) == 0x7f800000u || val < -1e20) {
        return vec3<f32>(0.0, 0.0, 0.0);
    }
    let span = max(params.urange - params.lrange, 1.0);
    let level = clamp((val - params.lrange) / span, 0.0, 1.0);
    let scaled = level * PALETTE_STEPS;
    let idx0 = u32(floor(scaled));
    let idx1 = min(idx0 + 1u, 1024u);
    let frac = scaled - f32(idx0);
    let c0 = palette_lut[idx0].rgb;
    let c1 = palette_lut[idx1].rgb;
    return mix(c0, c1, frac);
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dst_x = gid.x;
    let dst_y = gid.y;
    if (dst_x >= params.dst_w || dst_y >= params.dst_h) {
        return;
    }

    let src_wf = f32(params.src_w);
    let src_hf = f32(params.src_h);
    let ratio_x = src_wf / f32(params.dst_w);
    let ratio_y = src_hf / f32(params.dst_h);
    let scale_x = max(ratio_x, 1.0);
    let scale_y = max(ratio_y, 1.0);

    let cx = (f32(dst_x) + 0.5) * ratio_x - 0.5;
    let cy = (f32(dst_y) + 0.5) * ratio_y - 0.5;

    let x_left = u32(max(floor(cx - scale_x), 0.0));
    let x_right = u32(min(ceil(cx + scale_x), src_wf - 1.0));
    let y_left = u32(max(floor(cy - scale_y), 0.0));
    let y_right = u32(min(ceil(cy + scale_y), src_hf - 1.0));

    var acc = vec3<f32>(0.0, 0.0, 0.0);
    var w_sum = 0.0;

    for (var sy: u32 = y_left; sy <= y_right; sy = sy + 1u) {
        let wy = max(1.0 - abs(f32(sy) - cy) / scale_y, 0.0);
        if (wy <= 0.0) {
            continue;
        }
        // Column-major layout: band 0 (DC) at bottom, band (src_h - 1) (Nyquist) at top.
        let band = params.src_h - 1u - sy;
        for (var sx: u32 = x_left; sx <= x_right; sx = sx + 1u) {
            let wx = max(1.0 - abs(f32(sx) - cx) / scale_x, 0.0);
            let w = wx * wy;
            if (w <= 0.0) {
                continue;
            }
            let val = db_values[sx * params.src_h + band];
            acc = acc + sample_palette_color(val) * w;
            w_sum = w_sum + w;
        }
    }

    var rgb = vec3<f32>(0.0, 0.0, 0.0);
    if (w_sum > 0.0) {
        rgb = acc / w_sum;
    }

    let r = u32(round(clamp(rgb.r, 0.0, 1.0) * 65535.0));
    let g = u32(round(clamp(rgb.g, 0.0, 1.0) * 65535.0));
    let b = u32(round(clamp(rgb.b, 0.0, 1.0) * 65535.0));

    let out_idx = (dst_y * params.dst_w + dst_x) * 2u;
    out_pixels[out_idx] = (r & 0xffffu) | ((g & 0xffffu) << 16u);
    out_pixels[out_idx + 1u] = (b & 0xffffu) | (0xffffu << 16u);
}
"#;

/// Cached hardware GPU adapter info probed at most once per process.
#[derive(Debug, Clone)]
pub struct GpuAdapterSummary {
    pub name: String,
    pub backend: String,
}

struct GpuExportContext {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    max_storage_binding: u64,
    max_workgroups_per_dim: u32,
}

static GPU_PROBE: OnceLock<Option<GpuAdapterSummary>> = OnceLock::new();
static GPU_EXPORT_CTX: OnceLock<Option<Mutex<GpuExportContext>>> = OnceLock::new();

/// Returns `true` when `device_type` represents a real hardware/virtualized GPU
/// rather than a CPU software rasterizer (e.g. llvmpipe / SwiftShader).
pub fn is_hardware_device_type(device_type: wgpu::DeviceType) -> bool {
    matches!(
        device_type,
        wgpu::DeviceType::DiscreteGpu
            | wgpu::DeviceType::IntegratedGpu
            | wgpu::DeviceType::VirtualGpu
    )
}

fn gpu_disabled_by_env() -> bool {
    if let Ok(val) = std::env::var("SPEKTHERUM_DISABLE_GPU") {
        let v = val.trim().to_ascii_lowercase();
        if matches!(v.as_str(), "1" | "true" | "yes" | "on") {
            return true;
        }
    }
    if let Ok(backend) = std::env::var("ICED_BACKEND")
        && backend.trim().eq_ignore_ascii_case("tiny-skia")
    {
        return true;
    }
    false
}

fn request_hardware_adapter() -> Option<wgpu::Adapter> {
    if gpu_disabled_by_env() {
        return None;
    }
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter =
        futures::executor::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
        }))
        .ok()?;
    let info = adapter.get_info();
    if !is_hardware_device_type(info.device_type) {
        return None;
    }
    Some(adapter)
}

/// Probe whether a hardware GPU adapter is available on this machine (cached once per process).
pub fn hardware_gpu_summary() -> Option<&'static GpuAdapterSummary> {
    if gpu_disabled_by_env() {
        return None;
    }
    GPU_PROBE
        .get_or_init(|| {
            let adapter = request_hardware_adapter()?;
            let info = adapter.get_info();
            Some(GpuAdapterSummary {
                name: info.name,
                backend: format!("{:?}", info.backend),
            })
        })
        .as_ref()
}

/// Returns `true` if a hardware GPU is detected and GPU acceleration is enabled.
pub fn is_hardware_gpu_available() -> bool {
    hardware_gpu_summary().is_some()
}

/// Human-readable renderer description for diagnostics and the About dialog.
pub fn renderer_description() -> String {
    match hardware_gpu_summary() {
        Some(info) => format!("GPU ({}, {})", info.name, info.backend),
        None => "CPU (Multi-core)".to_string(),
    }
}

/// Build a 1025-entry normalized `[r, g, b, 1.0]` RGBA32F palette LUT matching `palette_rgba16`.
pub fn build_palette_lut_bytes(palette: Palette) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(PALETTE_LUT_LEN * 16);
    let denom = PALETTE_LUT_STEPS as f64;
    for i in 0..PALETTE_LUT_LEN {
        let level = i as f64 / denom;
        let rgba16 = palette_rgba16(palette, level);
        let r = (f32::from(rgba16[0]) / 65_535.0).to_le_bytes();
        let g = (f32::from(rgba16[1]) / 65_535.0).to_le_bytes();
        let b = (f32::from(rgba16[2]) / 65_535.0).to_le_bytes();
        let a = 1.0f32.to_le_bytes();
        bytes.extend_from_slice(&r);
        bytes.extend_from_slice(&g);
        bytes.extend_from_slice(&b);
        bytes.extend_from_slice(&a);
    }
    bytes
}

fn export_context() -> Option<&'static Mutex<GpuExportContext>> {
    if gpu_disabled_by_env() {
        return None;
    }
    GPU_EXPORT_CTX
        .get_or_init(|| {
            let adapter = request_hardware_adapter()?;
            let limits = adapter.limits();
            let desc = wgpu::DeviceDescriptor {
                label: Some("spektherum-gpu-export-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults().using_resolution(limits),
                ..Default::default()
            };
            let (device, queue) =
                futures::executor::block_on(adapter.request_device(&desc)).ok()?;
            let dev_limits = device.limits();

            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("spektherum-export-compute-shader"),
                source: wgpu::ShaderSource::Wgsl(EXPORT_COMPUTE_WGSL.into()),
            });

            let bind_group_layout =
                device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("spektherum-export-bgl"),
                    entries: &[
                        wgpu::BindGroupLayoutEntry {
                            binding: 0,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 1,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Storage { read_only: true },
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 2,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Storage { read_only: true },
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 3,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Storage { read_only: false },
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                    ],
                });

            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("spektherum-export-pipeline-layout"),
                bind_group_layouts: &[&bind_group_layout],
                push_constant_ranges: &[],
            });

            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("spektherum-export-compute-pipeline"),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });

            Some(Mutex::new(GpuExportContext {
                device,
                queue,
                pipeline,
                bind_group_layout,
                max_storage_binding: u64::from(dev_limits.max_storage_buffer_binding_size),
                max_workgroups_per_dim: dev_limits.max_compute_workgroups_per_dimension,
            }))
        })
        .as_ref()
}

fn encode_f32_slice_le(values: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(values.len() * 4);
    for &v in values {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes
}

/// Render and triangle-filter-resize a raw column-major dB spectrogram buffer into a
/// 16-bit-per-channel RGBA image (`dst_w * dst_h * 4` `u16`s) using a GPU compute shader.
///
/// Returns `None` if no hardware GPU is available, GPU acceleration is disabled, or the
/// requested dimensions/downscale ratio should be handled by the CPU fallback.
#[allow(clippy::too_many_arguments)]
pub fn render_spectrogram_rgba16_gpu(
    values: &[f32],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    palette: Palette,
    lrange: i32,
    urange: i32,
) -> Option<Vec<u16>> {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return None;
    }
    let expected_len = (src_w as usize).checked_mul(src_h as usize)?;
    if values.len() != expected_len {
        return None;
    }
    // Keep 2D tent filter tap counts bounded; extreme downscales (tiny thumbnails)
    // run faster via CPU separable resize.
    if src_w > dst_w.saturating_mul(4) || src_h > dst_h.saturating_mul(4) {
        return None;
    }

    let ctx_mutex = export_context()?;
    let ctx = ctx_mutex.lock().ok()?;

    let db_bytes_len = (expected_len as u64).checked_mul(4)?;
    let out_bytes_len = (dst_w as u64).checked_mul(dst_h as u64)?.checked_mul(8)?;
    if db_bytes_len > ctx.max_storage_binding || out_bytes_len > ctx.max_storage_binding {
        return None;
    }

    let wg_x = dst_w.div_ceil(16);
    let wg_y = dst_h.div_ceil(16);
    if wg_x > ctx.max_workgroups_per_dim || wg_y > ctx.max_workgroups_per_dim {
        return None;
    }

    // 32-byte uniform struct matching ExportParams in WGSL.
    let mut uniform_bytes = Vec::with_capacity(32);
    uniform_bytes.extend_from_slice(&src_w.to_le_bytes());
    uniform_bytes.extend_from_slice(&src_h.to_le_bytes());
    uniform_bytes.extend_from_slice(&dst_w.to_le_bytes());
    uniform_bytes.extend_from_slice(&dst_h.to_le_bytes());
    uniform_bytes.extend_from_slice(&(lrange as f32).to_le_bytes());
    uniform_bytes.extend_from_slice(&(urange as f32).to_le_bytes());
    uniform_bytes.extend_from_slice(&0u32.to_le_bytes());
    uniform_bytes.extend_from_slice(&0u32.to_le_bytes());

    let db_bytes = encode_f32_slice_le(values);
    let lut_bytes = build_palette_lut_bytes(palette);

    let uniform_buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("spektherum-export-uniforms"),
        size: uniform_bytes.len() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let db_buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("spektherum-export-db"),
        size: db_bytes_len,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let lut_buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("spektherum-export-lut"),
        size: lut_bytes.len() as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let out_buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("spektherum-export-out"),
        size: out_bytes_len,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let staging_buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("spektherum-export-staging"),
        size: out_bytes_len,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    ctx.queue.write_buffer(&uniform_buf, 0, &uniform_bytes);
    ctx.queue.write_buffer(&db_buf, 0, &db_bytes);
    ctx.queue.write_buffer(&lut_buf, 0, &lut_bytes);

    let bind_group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("spektherum-export-bg"),
        layout: &ctx.bind_group_layout,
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
            wgpu::BindGroupEntry {
                binding: 3,
                resource: out_buf.as_entire_binding(),
            },
        ],
    });

    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("spektherum-export-encoder"),
        });
    {
        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("spektherum-export-cpass"),
            timestamp_writes: None,
        });
        cpass.set_pipeline(&ctx.pipeline);
        cpass.set_bind_group(0, &bind_group, &[]);
        cpass.dispatch_workgroups(wg_x, wg_y, 1);
    }
    encoder.copy_buffer_to_buffer(&out_buf, 0, &staging_buf, 0, out_bytes_len);
    ctx.queue.submit(Some(encoder.finish()));

    let (tx, rx) = std::sync::mpsc::channel();
    let slice = staging_buf.slice(..);
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    ctx.device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .ok()?;
    rx.recv().ok()?.ok()?;

    let mapped = slice.get_mapped_range();
    let mut out_u16 = Vec::with_capacity((dst_w as usize) * (dst_h as usize) * 4);
    for &pair in mapped.as_chunks::<2>().0 {
        out_u16.push(u16::from_le_bytes(pair));
    }
    drop(mapped);
    staging_buf.unmap();

    Some(out_u16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::buffer::SpectrogramBuffer;

    #[test]
    fn hardware_device_type_filters_out_cpu_rasterizers() {
        assert!(is_hardware_device_type(wgpu::DeviceType::DiscreteGpu));
        assert!(is_hardware_device_type(wgpu::DeviceType::IntegratedGpu));
        assert!(is_hardware_device_type(wgpu::DeviceType::VirtualGpu));
        assert!(!is_hardware_device_type(wgpu::DeviceType::Cpu));
        assert!(!is_hardware_device_type(wgpu::DeviceType::Other));
    }

    #[test]
    fn palette_lut_bytes_matches_palette_rgba16_endpoints_and_midpoint() {
        for palette in [
            Palette::Spektherum,
            Palette::Spectrum,
            Palette::Sox,
            Palette::Mono,
        ] {
            let bytes = build_palette_lut_bytes(palette);
            assert_eq!(bytes.len(), PALETTE_LUT_LEN * 16);

            for idx in [0usize, PALETTE_LUT_STEPS / 2, PALETTE_LUT_STEPS] {
                let off = idx * 16;
                let r = f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
                let g = f32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap());
                let b = f32::from_le_bytes(bytes[off + 8..off + 12].try_into().unwrap());
                let a = f32::from_le_bytes(bytes[off + 12..off + 16].try_into().unwrap());
                let expected = palette_rgba16(palette, idx as f64 / PALETTE_LUT_STEPS as f64);

                assert_eq!((r * 65_535.0).round() as u16, expected[0]);
                assert_eq!((g * 65_535.0).round() as u16, expected[1]);
                assert_eq!((b * 65_535.0).round() as u16, expected[2]);
                assert_eq!(a, 1.0);
            }
        }
    }

    #[test]
    fn gpu_export_matches_cpu_16bit_when_hardware_gpu_present() {
        if !is_hardware_gpu_available() {
            // Gracefully skip GPU execution check on headless/CPU-only CI runners.
            assert!(
                render_spectrogram_rgba16_gpu(&[0.0], 1, 1, 1, 1, Palette::Mono, -120, 0).is_none()
            );
            return;
        }

        let (w, h) = (32usize, 24usize);
        let mut buf = SpectrogramBuffer::new(w, h);
        for col in 0..(w - 2) {
            let bands: Vec<f32> = (0..h)
                .map(|y| -120.0 + (y as f32 / (h - 1) as f32) * 120.0)
                .collect();
            buf.set_column(col, &bands, Palette::Spektherum, -120, 0);
        }
        // Columns (w - 2)..w remain unpopulated (-inf).

        let cpu = buf.to_rgba16(Palette::Spektherum, -120, 0);
        let gpu = render_spectrogram_rgba16_gpu(
            &buf.values,
            w as u32,
            h as u32,
            w as u32,
            h as u32,
            Palette::Spektherum,
            -120,
            0,
        )
        .expect("GPU export should succeed when hardware GPU is detected");

        assert_eq!(gpu.len(), cpu.len());
        let max_diff = cpu
            .iter()
            .zip(gpu.iter())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(
            max_diff <= 16,
            "GPU 16-bit output drifted from CPU reference by {max_diff} LSBs"
        );

        // Verify unpopulated (-inf) rightmost columns stay opaque black on GPU too.
        for row in 0..h {
            let idx = (row * w + (w - 1)) * 4;
            assert_eq!(&gpu[idx..idx + 4], &[0, 0, 0, u16::MAX]);
        }

        // Also verify GPU upscaling produces valid dimensions and opaque alpha.
        let upscaled = render_spectrogram_rgba16_gpu(
            &buf.values,
            w as u32,
            h as u32,
            96,
            72,
            Palette::Spektherum,
            -120,
            0,
        )
        .expect("GPU upscaled export should succeed");
        assert_eq!(upscaled.len(), 96 * 72 * 4);
        assert!(
            upscaled
                .as_chunks::<4>()
                .0
                .iter()
                .all(|px| px[3] == u16::MAX)
        );
    }
}
