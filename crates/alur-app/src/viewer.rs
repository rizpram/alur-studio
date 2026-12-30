//! Native program viewer: frames go from the media engine straight into a
//! wgpu surface owned by the window, under a transparent webview. Pixels
//! never cross into JavaScript; the UI only reports where the viewer panel
//! is and which frame it wants.
//!
//! Layering follows wry's `wgpu` example: the window surface is drawn first,
//! the webview is a transparent child on top, and the viewer panel in the
//! page is left transparent so the surface shows through.

use anyhow::{anyhow, Context, Result};
use std::borrow::Cow;

const SHADER: &str = r#"
struct Out { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    // triangle strip covering the viewport
    let x = f32(i & 1u);
    let y = f32((i >> 1u) & 1u);
    var o: Out;
    o.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    o.uv = vec2<f32>(x, y);
    return o;
}
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
@fragment
fn fs(i: Out) -> @location(0) vec4<f32> {
    return textureSample(tex, smp, i.uv);
}
"#;

/// Window background, matches `--gap` in CSS (seen wherever the page is
/// transparent outside the viewer panel).
const BG: wgpu::Color = wgpu::Color {
    r: 0x14 as f64 / 255.0,
    g: 0x15 as f64 / 255.0,
    b: 0x1b as f64 / 255.0,
    a: 1.0,
};
/// Viewer panel surround around the letterboxed picture; matches `.screen`.
const PANEL_RGBA: [u8; 4] = [0x0c, 0x0d, 0x11, 0xff];

struct FrameTex {
    tex: wgpu::Texture,
    bind: wgpu::BindGroup,
    w: u32,
    h: u32,
}

pub struct NativeViewer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipe_surface: wgpu::RenderPipeline,
    pipe_rgba: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    sampler_linear: wgpu::Sampler,
    sampler_nearest: wgpu::Sampler,
    frame: Option<FrameTex>,
    panel_bind: wgpu::BindGroup,
    /// viewer panel in physical pixels: x, y, w, h
    rect: [u32; 4],
    pub adapter: String,
    pub backend: String,
    pub surface_format: String,
    pub present_mode: String,
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("viewer"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs"),
            targets: &[Some(format.into())],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

impl NativeViewer {
    pub fn new(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self> {
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(target).context("create_surface")?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .context("no GPU adapter for this window")?;
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("alur-viewer"),
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .context("request_device")?;

        let caps = surface.get_capabilities(&adapter);
        // A non-sRGB surface with an Rgba8Unorm source passes the decoded
        // bytes through unchanged, so what is shown equals what was decoded.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.has_srgb_suffix())
            .or(caps.formats.first().copied())
            .ok_or(anyhow!("surface reports no formats"))?;
        let alpha = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes[0]
        };
        let mut config = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .ok_or(anyhow!("surface not supported by adapter"))?;
        config.format = format;
        config.alpha_mode = alpha;
        // Fifo (vsync) by default; ALUR_PRESENT_MODE lets the self-test
        // compare on machines where vsync behaves oddly (headless runners)
        config.present_mode = match std::env::var("ALUR_PRESENT_MODE").as_deref() {
            Ok("immediate") => wgpu::PresentMode::AutoNoVsync,
            Ok("mailbox") if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) => {
                wgpu::PresentMode::Mailbox
            }
            _ => wgpu::PresentMode::Fifo,
        };
        config.desired_maximum_frame_latency = 2;
        surface.configure(&device, &config);
        let present_mode = format!("{:?}", config.present_mode);

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("viewer"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SHADER)),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("viewer"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("viewer"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipe_surface = pipeline(&device, &layout, &module, format);
        let pipe_rgba = pipeline(&device, &layout, &module, wgpu::TextureFormat::Rgba8Unorm);
        let sampler_linear = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let sampler_nearest = device.create_sampler(&wgpu::SamplerDescriptor::default());
        let panel_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("panel"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &panel_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &PANEL_RGBA,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let panel_view = panel_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let panel_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("panel"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&panel_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler_nearest),
                },
            ],
        });
        Ok(NativeViewer {
            panel_bind,
            surface,
            device,
            queue,
            config,
            pipe_surface,
            pipe_rgba,
            bgl,
            sampler_linear,
            sampler_nearest,
            frame: None,
            rect: [0, 0, 0, 0],
            adapter: format!("{} ({:?})", info.name, info.device_type),
            backend: format!("{:?}", info.backend),
            surface_format: format!("{format:?}"),
            present_mode,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || (width == self.config.width && height == self.config.height)
        {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    pub fn set_rect(&mut self, rect: [u32; 4]) {
        self.rect = rect;
    }

    pub fn rect(&self) -> [u32; 4] {
        self.rect
    }

    pub fn surface_size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    fn bind(&self, tex: &wgpu::Texture, nearest: bool) -> wgpu::BindGroup {
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("viewer"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(if nearest {
                        &self.sampler_nearest
                    } else {
                        &self.sampler_linear
                    }),
                },
            ],
        })
    }

    /// Upload a tightly packed RGBA frame.
    pub fn upload(&mut self, rgba: &[u8], w: u32, h: u32) {
        if self
            .frame
            .as_ref()
            .map(|f| f.w != w || f.h != h)
            .unwrap_or(true)
        {
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("frame"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let bind = self.bind(&tex, false);
            self.frame = Some(FrameTex { tex, bind, w, h });
        }
        let f = self.frame.as_ref().unwrap();
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &f.tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Viewer panel clamped to the surface.
    fn panel_rect(&self) -> Option<[u32; 4]> {
        let [x, y, w, h] = self.rect;
        let (sw, sh) = (self.config.width, self.config.height);
        let (x, y) = (x.min(sw), y.min(sh));
        let (w, h) = (w.min(sw - x), h.min(sh - y));
        (w > 0 && h > 0).then_some([x, y, w, h])
    }

    /// Letterboxed picture rectangle inside the viewer panel.
    fn picture_rect(&self) -> Option<[f32; 4]> {
        let f = self.frame.as_ref()?;
        let [x, y, w, h] = self.panel_rect()?;
        let scale = (w as f32 / f.w as f32).min(h as f32 / f.h as f32);
        let (pw, ph) = ((f.w as f32 * scale).floor(), (f.h as f32 * scale).floor());
        Some([
            x as f32 + ((w as f32 - pw) / 2.0).floor(),
            y as f32 + ((h as f32 - ph) / 2.0).floor(),
            pw,
            ph,
        ])
    }

    /// Draw the current frame into the window surface and present it.
    pub fn present(&mut self) -> Result<()> {
        let st = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return Err(anyhow!("surface outdated; reconfigured"));
            }
            other => return Err(anyhow!("surface not ready: {other:?}")),
        };
        let view = st
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("viewer"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("viewer"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(BG),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipe_surface);
            if let Some([x, y, w, h]) = self.panel_rect() {
                pass.set_bind_group(0, &self.panel_bind, &[]);
                pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
                pass.draw(0..4, 0..1);
            }
            if let (Some(r), Some(f)) = (self.picture_rect(), self.frame.as_ref()) {
                pass.set_bind_group(0, &f.bind, &[]);
                pass.set_viewport(r[0], r[1], r[2], r[3], 0.0, 1.0);
                pass.draw(0..4, 0..1);
            }
        }
        self.queue.submit(Some(enc.finish()));
        self.queue.present(st);
        Ok(())
    }

    /// Render the current frame through the same shader into an offscreen
    /// texture at source size and read it back (RGBA, tightly packed).
    /// Used by the self-test to prove the GPU path does not alter pixels.
    pub fn readback(&self) -> Result<(Vec<u8>, u32, u32)> {
        let f = self.frame.as_ref().ok_or(anyhow!("no frame uploaded"))?;
        let (w, h) = (f.w, f.h);
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("readback"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = self.bind(&f.tex, true);
        let row = (w * 4).div_ceil(256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("readback"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("readback"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipe_rgba);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..4, 0..1);
        }
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| anyhow!("poll: {e:?}"))?;
        rx.recv()?.map_err(|e| anyhow!("map: {e:?}"))?;
        let data = buf
            .slice(..)
            .get_mapped_range()
            .map_err(|e| anyhow!("mapped range: {e:?}"))?;
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            out.extend_from_slice(&data[y * row as usize..y * row as usize + (w * 4) as usize]);
        }
        drop(data);
        buf.unmap();
        Ok((out, w, h))
    }
}
