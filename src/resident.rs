//! Preview-only path. GPU composition and presentation share GPUI's Vulkan queue.
//! Decoding, source effects and caption rasterization still run on the CPU.
use crate::compositor::{gpu::Graphics, Layer};
use anyhow::{bail, ensure, Result};
use ash::vk;
use gpui_renderer_wgpu::resident::{Context, Frame};
use std::sync::Arc;
use wgpu::{hal::api::Vulkan, Buffer, Texture};

pub(crate) fn current() -> Option<Context> {
    if std::env::var_os("VE_DISABLE_RESIDENT").is_some() {
        return None;
    }
    let context = Context::current()?;
    if context.adapter.backend != wgpu::Backend::Vulkan || context.errors.device_lost() {
        return None;
    }
    if context.adapter.device_type == wgpu::DeviceType::Cpu
        && std::env::var_os("VE_TEST_VULKAN").is_none()
    {
        return None;
    }
    Some(context)
}

pub(crate) struct Presenter {
    context: Context,
    graphics: Graphics,
    swizzle: wgpu::ComputePipeline,
}

impl Presenter {
    pub fn matches(&self, c: &Context) -> bool {
        Arc::ptr_eq(&self.context.device, &c.device)
    }
    pub fn new(context: Context) -> Result<Self> {
        let d = &context.device;
        ensure!(
            matches!(
                context.format,
                wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
            ),
            "Unexpected atlas format"
        );
        let graphics = Graphics::shared(&context)?;
        let errors = d.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Preview channel order"),
            source: wgpu::ShaderSource::Wgsl(include_str!("preview.wgsl").into()),
        });
        let swizzle = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Preview channel order"),
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        if let Some(err) = pollster::block_on(errors.pop()) {
            bail!("{err}")
        }
        Ok(Self {
            context,
            graphics,
            swizzle,
        })
    }
    fn render(&self, w: u32, h: u32, layers: &[Layer<'_>], transparent: bool) -> Result<Buffer> {
        crate::compositor::validate(w, h, layers)?;
        let d = &self.context.device;
        ensure!(!self.context.errors.device_lost(), "Device lost");
        ensure!(
            w.max(h) <= d.limits().max_texture_dimension_2d,
            "Atlas extent exceeded"
        );
        let size = u64::from(w) * u64::from(h) * 4;
        self.graphics.check_size(size)?;
        for l in layers {
            self.graphics.check_size(l.image.as_raw().len() as u64)?
        }
        let oom = d.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let errors = d.push_error_scope(wgpu::ErrorFilter::Validation);
        let (mut encoder, canvas) = self.graphics.record(w, h, layers, transparent);
        if self.context.format == wgpu::TextureFormat::Bgra8Unorm {
            let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.swizzle.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: canvas.as_entire_binding(),
                }],
            });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.swizzle);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(
                (w * h).div_ceil(256).min(16384),
                (w * h).div_ceil(256 * 16384),
                1,
            );
        }
        self.context.queue.submit(Some(encoder.finish()));
        let err = pollster::block_on(errors.pop());
        let mem = pollster::block_on(oom.pop());
        if let Some(e) = err.or(mem) {
            bail!("{e}")
        }
        Ok(canvas)
    }
    pub fn frame(
        &self,
        w: u32,
        h: u32,
        layers: &[Layer<'_>],
        transparent: bool,
    ) -> Result<Arc<Frame>> {
        let canvas = self.render(w, h, layers, transparent)?;
        let format = self.context.format;
        Ok(Frame::new(
            w,
            h,
            self.context.device.clone(),
            move |device, queue, target| {
                ensure!(
                    target.format() == format && target.width() == w && target.height() == h,
                    "Atlas target changed"
                );
                present(device, queue, &canvas, target)
            },
        ))
    }
}

// A dedicated atlas tile is initialized in full. Vulkan permits tightly packed
// odd-width RGBA rows. wgpu's portable buffer-to-texture copy requires 256-byte
// row alignment. Explicit transitions keep wgpu's resource tracking in sync.
fn present(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &Buffer,
    texture: &Texture,
) -> Result<()> {
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Vulkan preview blit"),
    });
    ensure!(
        buffer.size() >= u64::from(texture.width()) * u64::from(texture.height()) * 4,
        "Short preview buffer"
    );
    // Register initialization and retain the resources in wgpu's tracker.
    // The first scanline is tightly packed even on the portable path.
    encoder.copy_buffer_to_texture(
        wgpu::TexelCopyBufferInfo {
            buffer,
            layout: Default::default(),
        },
        texture.as_image_copy(),
        wgpu::Extent3d {
            width: texture.width(),
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    let prepare = encoder.finish();
    if texture.height() == 1 {
        queue.submit([prepare]);
        return Ok(());
    }
    // A raw encoder cannot also receive portable API commands in wgpu 31.
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Direct Vulkan atlas rows"),
    });
    // SAFETY: Context and tile device identity are checked by the atlas. The
    // encoder tracks both resources. Raw handles are borrowed only during
    // recording. No independent queue submission or ownership transfer occurs.
    unsafe {
        // Each as_hal guard takes the same non-recursive lock. Extract handles
        // separately. Both resources are private to this bridge and stay live
        // for the entire recording and submission, with no explicit destroy.
        let src = buffer
            .as_hal::<Vulkan>()
            .map(|b| b.raw_handle())
            .ok_or_else(|| anyhow::anyhow!("Missing Vulkan buffer"))?;
        let dst = texture
            .as_hal::<Vulkan>()
            .map(|t| t.raw_handle())
            .ok_or_else(|| anyhow::anyhow!("Missing Vulkan image"))?;
        let d = device
            .as_hal::<Vulkan>()
            .map(|d| d.raw_device().clone())
            .ok_or_else(|| anyhow::anyhow!("Missing Vulkan device"))?;
        let region = vk::BufferImageCopy::default()
            .buffer_offset(u64::from(texture.width()) * 4)
            .image_offset(vk::Offset3D { x: 0, y: 1, z: 0 })
            .image_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .layer_count(1),
            )
            .image_extent(vk::Extent3D {
                width: texture.width(),
                height: texture.height() - 1,
                depth: 1,
            });
        encoder.as_hal_mut::<Vulkan, _, _>(|cmd| -> Result<()> {
            let Some(cmd) = cmd else {
                bail!("No Vulkan encoder")
            };
            // A partial texture initialization can schedule a zero fill.
            // Complete all initialization writes before replacing the rows.
            d.cmd_pipeline_barrier(
                cmd.raw_handle(),
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)],
                &[],
                &[],
            );
            d.cmd_copy_buffer_to_image(
                cmd.raw_handle(),
                src,
                dst,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[region],
            );
            Ok(())
        })?;
    }
    queue.submit([prepare, encoder.finish()]);
    if std::env::var_os("VE_TRACE_PREVIEW").is_some() {
        eprintln!(
            "Vulkan atlas {}x{} device-local",
            texture.width(),
            texture.height()
        )
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compositor::{cpu_with_alpha, ROT_Q};
    use image::{Rgba, RgbaImage};

    // Read back only in this test, after the same direct Vulkan copy as the live monitor.
    #[test]
    fn vulkan_atlas_matches_cpu() -> Result<()> {
        if std::env::var_os("VE_TEST_VULKAN").is_none() {
            return Ok(());
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
        let (d, q) = pollster::block_on(adapter.request_device(&Default::default()))?;
        let d = Arc::new(d);
        let q = Arc::new(q);
        for format in [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Rgba8Unorm,
        ] {
            let presenter = Presenter::new(Context {
                device: d.clone(),
                queue: q.clone(),
                format,
                errors: Default::default(),
                adapter: adapter.get_info(),
            })?;
            for (width, height, alpha) in [
                (19, 11, true),
                (64, 33, false),
                (5, 1, true),
                (1, 19, false),
            ] {
                let img = RgbaImage::from_fn(width, height, |x, y| {
                    Rgba([(x * 3) as u8, (y * 6) as u8, 199, 147])
                });
                let layers = [Layer {
                    image: &img,
                    x: 0,
                    y: 0,
                    width,
                    height,
                    opacity: 235,
                    cos_q: ROT_Q,
                    sin_q: 0,
                    color: Default::default(),
                    blend: Default::default(),
                    raster: Default::default(),
                }];
                let expected = cpu_with_alpha(width, height, &layers, alpha)?;
                let buffer = presenter.render(width, height, &layers, alpha)?;
                let texture = d.create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::COPY_SRC
                        | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                });
                present(&d, &q, &buffer, &texture)?;
                let read = d.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size: 256 * u64::from(height),
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let mut encoder = d.create_command_encoder(&Default::default());
                encoder.copy_texture_to_buffer(
                    texture.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: &read,
                        layout: wgpu::TexelCopyBufferLayout {
                            bytes_per_row: Some(256),
                            ..Default::default()
                        },
                    },
                    texture.size(),
                );
                q.submit([encoder.finish()]);
                let (tx, rx) = std::sync::mpsc::channel();
                read.slice(..)
                    .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
                d.poll(wgpu::PollType::wait_indefinitely())?;
                rx.recv()??;
                let mapped = read.slice(..).get_mapped_range()?;
                for (x, y, p) in expected.enumerate_pixels() {
                    let mut pixel = p.0;
                    if format == wgpu::TextureFormat::Bgra8Unorm {
                        pixel.swap(0, 2)
                    }
                    let pos = (256 * y + x * 4) as usize;
                    assert_eq!(&mapped[pos..pos + 4], &pixel, "{format:?} at {x},{y}");
                }
            }
        }
        Ok(())
    }
}
