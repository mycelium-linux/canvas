//! NV12 -> wgpu presentation for the DockCanvas tile overlay (U59a).
//!
//! Shader/pipeline reused from canvas-moonlight/src/present.rs
//! (DecodedFrameSink, proven headless Dec 26: real Freedoom frame,
//! 58.6 fps upload+render+readback on llvmpipe): NV12 planes upload
//! as R8 (Y) + Rg8 (interleaved UV) textures, BT.709 limited-range
//! conversion in the fragment shader, fullscreen triangle.
//!
//! Two targets share the pipeline:
//!   - surface: CAMetalLayer-backed wgpu surface in the overlay
//!     NSView (overlay.rs, macOS) — the live composite path. Frames
//!     arrive as IOSurface ids; overlay locks the surface and hands
//!     plane pointers/strides here for upload, then present().
//!   - offscreen: render + readback (headless proof / host capture,
//!     no SSH screencapture). Used by `present-proof` mode in main.
//!
//! Drop-oldest lives in tile::TileHub's frame slot; this sink only
//! ever uploads the newest frame the overlay drains.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    Nv12,
    Bgra,
}

pub struct Plane<'a> {
    pub data: &'a [u8],
    pub stride: usize,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct PresentStats {
    pub presented: u64,
    pub last_frame_number: i64,
    pub last_host_latency_ms: f64,
}

/// BT.709 limited NV12 shader, verbatim from canvas-moonlight
/// present.rs (Sunshine default colorspace).
pub const SHADER: &str = r#"
@group(0) @binding(0) var y_tex: texture_2d<f32>;
@group(0) @binding(1) var uv_tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    var p = array<vec2<f32>, 3>(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    var o: VsOut;
    o.pos = vec4(p[i], 0.0, 1.0);
    o.uv = p[i] * vec2(0.5, -0.5) + vec2(0.5, 0.5);
    return o;
}
@fragment fn fs(in: VsOut) -> @location(0) vec4<f32> {
    // BT.709 limited range NV12 -> RGB (Sunshine default colorspace).
    let y = textureSample(y_tex, samp, in.uv).r;
    let uv = textureSample(uv_tex, samp, in.uv).rg;
    let yy = (y - 16.0 / 255.0) * (255.0 / 219.0);
    let u = (uv.x - 128.0 / 255.0) * (255.0 / 224.0);
    let v = (uv.y - 128.0 / 255.0) * (255.0 / 224.0);
    let r = yy + 1.5748 * v;
    let g = yy - 0.1873 * u - 0.4681 * v;
    let b = yy + 1.8556 * u;
    return vec4(clamp(vec3(r, g, b), vec3(0.0), vec3(1.0)), 1.0);
}
"#;

pub struct Nv12Sink {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    /// Frame (source) size the plane textures are allocated for.
    width: u32,
    height: u32,
    y_tex: Option<wgpu::Texture>,
    uv_tex: Option<wgpu::Texture>,
    bind_group: Option<wgpu::BindGroup>,
    pub stats: PresentStats,
    /// Frames presented in the last second (stats corner mark).
    fps_window: std::collections::VecDeque<std::time::Instant>,
}

fn make_pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("nv12"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("nv12-pipeline"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

impl Nv12Sink {
    fn from_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        target_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let pipeline = make_pipeline(&device, target_format);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mut sink = Self {
            device,
            queue,
            pipeline,
            sampler,
            width: width.max(2),
            height: height.max(2),
            y_tex: None,
            uv_tex: None,
            bind_group: None,
            stats: PresentStats::default(),
            fps_window: std::collections::VecDeque::new(),
        };
        sink.alloc_planes();
        sink
    }

    /// Offscreen sink (headless proof / readback capture).
    pub fn new_offscreen(
        width: u32,
        height: u32,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(
            &wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
            },
        ))
        .map_err(|e| format!("no wgpu adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("dockcanvas-tile-present"),
                ..Default::default()
            },
        ))?;
        Ok(Self::from_device(
            device,
            queue,
            wgpu::TextureFormat::Rgba8Unorm,
            width,
            height,
        ))
    }

    /// Surface sink: device chosen compatible with the overlay's
    /// CAMetalLayer surface. Caller owns/configures the surface and
    /// passes its format; reconfiguring on resize is caller's job,
    /// plane realloc on frame-size change is handled in upload().
    pub fn new_for_surface(
        instance: &wgpu::Instance,
        surface: &wgpu::Surface<'_>,
        format: wgpu::TextureFormat,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let adapter = pollster::block_on(instance.request_adapter(
            &wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(surface),
                force_fallback_adapter: false,
            },
        ))
        .map_err(|e| format!("no wgpu adapter for tile surface: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("dockcanvas-tile-present"),
                ..Default::default()
            },
        ))?;
        Ok(Self::from_device(device, queue, format, 1920, 1080))
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    fn alloc_planes(&mut self) {
        let mk = |w: u32, h: u32, fmt: wgpu::TextureFormat, label: &str| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w.max(1),
                    height: h.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: fmt,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let y = mk(self.width, self.height, wgpu::TextureFormat::R8Unorm, "y-plane");
        let uv = mk(
            self.width / 2,
            self.height / 2,
            wgpu::TextureFormat::Rg8Unorm,
            "uv-plane",
        );
        let layout = self.pipeline.get_bind_group_layout(0);
        self.bind_group = Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("nv12-bind"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &y.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &uv.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        }));
        self.y_tex = Some(y);
        self.uv_tex = Some(uv);
    }

    fn upload_plane(&self, tex: &wgpu::Texture, plane: &Plane<'_>, w: u32, h: u32, bpp: u32) {
        let packed = (w * bpp) as usize;
        let need = plane.stride * (h as usize - 1) + packed;
        if plane.data.len() < need {
            return; // truncated plane: keep last good frame, no panic
        }
        if plane.stride == packed {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &plane.data[..packed * h as usize],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * bpp),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        } else {
            let mut buf = Vec::with_capacity(packed * h as usize);
            for row in 0..h as usize {
                buf.extend_from_slice(&plane.data[row * plane.stride..row * plane.stride + packed]);
            }
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &buf,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * bpp),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Upload one NV12 frame's planes (stride-aware). Reallocates
    /// plane textures when the frame size changes.
    pub fn upload(
        &mut self,
        number: i64,
        host_latency_ms: f64,
        width: u32,
        height: u32,
        planes: &[Plane<'_>; 2],
    ) {
        if width != self.width || height != self.height {
            self.width = width.max(2);
            self.height = height.max(2);
            self.alloc_planes();
        }
        if let (Some(y), Some(uv)) = (&self.y_tex, &self.uv_tex) {
            self.upload_plane(y, &planes[0], self.width, self.height, 1);
            self.upload_plane(uv, &planes[1], self.width / 2, self.height / 2, 2);
        }
        self.stats.presented += 1;
        self.stats.last_frame_number = number;
        self.stats.last_host_latency_ms = host_latency_ms;
        let now = std::time::Instant::now();
        self.fps_window.push_back(now);
        while self
            .fps_window
            .front()
            .map(|t| now.duration_since(*t).as_secs_f64() > 1.0)
            .unwrap_or(false)
        {
            self.fps_window.pop_front();
        }
    }

    pub fn fps(&self) -> f64 {
        self.fps_window.len() as f64
    }

    /// Draw the current planes into a target view (surface frame or
    /// offscreen texture), clearing to black first — letterbox and
    /// error states are black, never white.
    pub fn draw_to(&self, view: &wgpu::TextureView) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("nv12-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            if let Some(bg) = &self.bind_group {
                pass.set_bind_group(0, bg, &[]);
            }
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
    }

    /// Clear-only draw (honest error/stale state: dark, no fake frame).
    pub fn draw_black(&self, view: &wgpu::TextureView) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tile-black"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        }
        self.queue.submit([enc.finish()]);
    }

    /// Render current planes offscreen and read back RGBA.
    /// DockCanvas's own capture path (proof + tile snapshot).
    pub fn render_readback(&mut self) -> Vec<u8> {
        render_readback_with(&self.device, &self.queue, self.width, self.height, |view| {
            self.draw_to(view)
        })
    }
}

/// RGB -> NV12 (BT.709 limited) for the headless proof, from
/// canvas-moonlight present.rs.
pub fn rgb_to_nv12(rgb: &[u8], w: u32, h: u32) -> (Vec<u8>, Vec<u8>) {
    let mut y_plane = vec![0u8; (w * h) as usize];
    let mut uv_plane = vec![0u8; (w * h / 2) as usize];
    for j in 0..h as usize {
        for i in 0..w as usize {
            let p = (j * w as usize + i) * 3;
            let (r, g, b) = (rgb[p] as f32, rgb[p + 1] as f32, rgb[p + 2] as f32);
            let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            y_plane[j * w as usize + i] = (16.0 + y * 219.0 / 255.0).clamp(0.0, 255.0) as u8;
            if i % 2 == 0 && j % 2 == 0 {
                let u = (b - y) / 1.8556;
                let v = (r - y) / 1.5748;
                let idx = (j / 2) * w as usize + i;
                uv_plane[idx] = (128.0 + u * 224.0 / 255.0).clamp(0.0, 255.0) as u8;
                uv_plane[idx + 1] = (128.0 + v * 224.0 / 255.0).clamp(0.0, 255.0) as u8;
            }
        }
    }
    (y_plane, uv_plane)
}

/// Headless proof without an image crate: synthetic NV12 gradient +
/// cyan corner mark pattern -> sink -> readback, asserting the
/// BT.709 conversion lands near the source colors and black stays
/// black. Returns (rgba, w, h, presented, elapsed_secs).
pub fn present_proof_synthetic(
    w: u32,
    h: u32,
    frames: u32,
) -> Result<(Vec<u8>, u64, f64), Box<dyn std::error::Error + Send + Sync>> {
    // Source RGB: dark gradient + cyan block bottom-right (stats mark
    // position) + white-ish block top-left for range check.
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    for j in 0..h as usize {
        for i in 0..w as usize {
            let p = (j * w as usize + i) * 3;
            rgb[p] = (i * 64 / w as usize) as u8;
            rgb[p + 1] = (j * 64 / h as usize) as u8;
            rgb[p + 2] = 32;
            if i > (w as usize * 3 / 4) && j > (h as usize * 7 / 8) {
                rgb[p] = 0x22;
                rgb[p + 1] = 0xD3;
                rgb[p + 2] = 0xEE; // cyan token #22d3ee
            }
            if i < 64 && j < 64 {
                rgb[p] = 235;
                rgb[p + 1] = 235;
                rgb[p + 2] = 235;
            }
        }
    }
    let (y, uv) = rgb_to_nv12(&rgb, w, h);
    let mut sink = Nv12Sink::new_offscreen(w, h)?;
    let t0 = std::time::Instant::now();
    for n in 0..frames {
        sink.upload(
            n as i64,
            8.1,
            w,
            h,
            &[
                Plane { data: &y, stride: w as usize },
                Plane { data: &uv, stride: w as usize },
            ],
        );
        let _ = sink.render_readback();
    }
    let elapsed = t0.elapsed().as_secs_f64();
    let rgba = sink.render_readback();
    // Checks: cyan block center is cyan-ish, top-left near-white,
    // mid-frame dark (never a white flash frame).
    let px = |x: usize, yy: usize| {
        let p = (yy * w as usize + x) * 4;
        (rgba[p], rgba[p + 1], rgba[p + 2])
    };
    let cyan = px(w as usize * 7 / 8, h as usize * 15 / 16);
    assert!(cyan.1 > 150 && cyan.2 > 180 && cyan.0 < 90, "cyan block {cyan:?}");
    let white = px(32, 32);
    assert!(white.0 > 200 && white.1 > 200, "range block {white:?}");
    let mid = px(w as usize / 2, h as usize / 2);
    assert!(mid.0 < 80 && mid.1 < 80, "dark mid {mid:?}");
    Ok((rgba, sink.stats.presented, elapsed))
}

// ---- BGRA sink (Soil tile frames) ----
//
// A Soil Spore presents RGBA frames; the soil tile presenter writes
// them into a single-plane BGRA IOSurface (the macOS-native order)
// and hands the id to this host. The sink uploads that plane as a
// Bgra8Unorm texture — wgpu/Metal sample it back in RGBA order in
// the shader, so no channel swap is done (or wanted) here. Same
// fullscreen-triangle shape as the NV12 sink, same black letterbox.

pub const BGRA_SHADER: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    var p = array<vec2<f32>, 3>(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    var o: VsOut;
    o.pos = vec4(p[i], 0.0, 1.0);
    o.uv = p[i] * vec2(0.5, -0.5) + vec2(0.5, 0.5);
    return o;
}
@fragment fn fs(in: VsOut) -> @location(0) vec4<f32> {
    // Bgra8Unorm texture: sampled components are already r,g,b,a.
    return vec4(textureSample(tex, samp, in.uv).rgb, 1.0);
}
"#;

pub struct BgraSink {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    width: u32,
    height: u32,
    tex: Option<wgpu::Texture>,
    bind_group: Option<wgpu::BindGroup>,
    pub stats: PresentStats,
    fps_window: std::collections::VecDeque<std::time::Instant>,
}

impl BgraSink {
    /// Sink on an existing device/queue (the overlay shares the
    /// NV12 sink's device so both draw to the same surface).
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        target_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bgra"),
            source: wgpu::ShaderSource::Wgsl(BGRA_SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bgra-pipeline"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mut sink = Self {
            device,
            queue,
            pipeline,
            sampler,
            width: width.max(1),
            height: height.max(1),
            tex: None,
            bind_group: None,
            stats: PresentStats::default(),
            fps_window: std::collections::VecDeque::new(),
        };
        sink.alloc();
        sink
    }

    /// Offscreen sink (headless BGRA proof / readback capture).
    pub fn new_offscreen(
        width: u32,
        height: u32,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(
            &wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
            },
        ))
        .map_err(|e| format!("no wgpu adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("dockcanvas-tile-bgra"),
                ..Default::default()
            },
        ))?;
        Ok(Self::new(
            device,
            queue,
            wgpu::TextureFormat::Rgba8Unorm,
            width,
            height,
        ))
    }

    fn alloc(&mut self) {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bgra-plane"),
            size: wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let layout = self.pipeline.get_bind_group_layout(0);
        self.bind_group = Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bgra-bind"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &tex.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        }));
        self.tex = Some(tex);
    }

    /// Upload one BGRA frame (stride-aware; IOSurface rows are
    /// padded). Reallocates on frame-size change. A truncated plane
    /// keeps the last good frame, never panics.
    pub fn upload(
        &mut self,
        number: i64,
        host_latency_ms: f64,
        width: u32,
        height: u32,
        plane: &Plane<'_>,
    ) {
        if width != self.width || height != self.height {
            self.width = width.max(1);
            self.height = height.max(1);
            self.alloc();
        }
        let packed = (self.width * 4) as usize;
        let need = plane.stride * (self.height as usize - 1) + packed;
        if plane.data.len() >= need && plane.stride >= packed {
            if let Some(tex) = &self.tex {
                // write_texture accepts a padded bytes_per_row, so a
                // strided IOSurface plane uploads without a repack.
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &plane.data[..need],
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(plane.stride as u32),
                        rows_per_image: Some(self.height),
                    },
                    wgpu::Extent3d {
                        width: self.width,
                        height: self.height,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        self.stats.presented += 1;
        self.stats.last_frame_number = number;
        self.stats.last_host_latency_ms = host_latency_ms;
        let now = std::time::Instant::now();
        self.fps_window.push_back(now);
        while self
            .fps_window
            .front()
            .map(|t| now.duration_since(*t).as_secs_f64() > 1.0)
            .unwrap_or(false)
        {
            self.fps_window.pop_front();
        }
    }

    pub fn fps(&self) -> f64 {
        self.fps_window.len() as f64
    }

    pub fn draw_to(&self, view: &wgpu::TextureView) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bgra-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            if let Some(bg) = &self.bind_group {
                pass.set_bind_group(0, bg, &[]);
            }
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
    }

    /// Render current frame offscreen and read back RGBA.
    pub fn render_readback(&mut self) -> Vec<u8> {
        render_readback_with(&self.device, &self.queue, self.width, self.height, |view| {
            self.draw_to(view)
        })
    }
}

/// Shared offscreen render+readback (NV12 and BGRA sinks).
fn render_readback_with(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    w: u32,
    h: u32,
    draw: impl FnOnce(&wgpu::TextureView),
) -> Vec<u8> {
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("tile-target"),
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
    });
    let view = target.create_view(&Default::default());
    draw(&view);
    let bytes_per_row = (w * 4 + 255) & !255;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (bytes_per_row * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([enc.finish()]);
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    rx.recv().expect("map channel").expect("map readback");
    let data = slice.get_mapped_range();
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h as usize {
        out.extend_from_slice(
            &data[row * bytes_per_row as usize..row * bytes_per_row as usize + (w * 4) as usize],
        );
    }
    drop(data);
    staging.unmap();
    out
}

/// Headless BGRA proof: synthetic portrait frame (dark gradient +
/// cyan block + white block, rows padded like an IOSurface) ->
/// BgraSink -> readback, asserting channel order (cyan stays cyan,
/// red/blue are not swapped) and stride handling. Returns
/// (rgba, presented, elapsed_secs).
pub fn present_proof_bgra(
    w: u32,
    h: u32,
    frames: u32,
) -> Result<(Vec<u8>, u64, f64), Box<dyn std::error::Error + Send + Sync>> {
    let stride = (w as usize * 4 + 63) & !63; // IOSurface-style padding
    let mut bgra = vec![0xEEu8; stride * h as usize]; // pad bytes poisoned
    for j in 0..h as usize {
        for i in 0..w as usize {
            let (mut r, mut g, mut b) = ((i * 64 / w as usize) as u8, (j * 64 / h as usize) as u8, 32u8);
            if i > (w as usize * 3 / 4) && j > (h as usize * 7 / 8) {
                (r, g, b) = (0x22, 0xD3, 0xEE); // cyan token #22d3ee
            }
            if i < 64 && j < 64 {
                (r, g, b) = (235, 235, 235);
            }
            if i < 64 && j >= h as usize - 64 {
                (r, g, b) = (255, 0, 0); // pure red: swap detector
            }
            let p = j * stride + i * 4;
            bgra[p] = b;
            bgra[p + 1] = g;
            bgra[p + 2] = r;
            bgra[p + 3] = 255;
        }
    }
    let mut sink = BgraSink::new_offscreen(w, h)?;
    let t0 = std::time::Instant::now();
    for n in 0..frames {
        sink.upload(n as i64, 0.0, w, h, &Plane { data: &bgra, stride });
        let _ = sink.render_readback();
    }
    let elapsed = t0.elapsed().as_secs_f64();
    let rgba = sink.render_readback();
    let px = |x: usize, yy: usize| {
        let p = (yy * w as usize + x) * 4;
        (rgba[p], rgba[p + 1], rgba[p + 2])
    };
    let cyan = px(w as usize * 7 / 8, h as usize * 15 / 16);
    assert!(cyan.1 > 150 && cyan.2 > 180 && cyan.0 < 90, "cyan block {cyan:?}");
    let white = px(32, 32);
    assert!(white.0 > 200 && white.1 > 200, "range block {white:?}");
    let red = px(32, h as usize - 32);
    assert!(red.0 > 200 && red.2 < 60, "red not swapped {red:?}");
    let mid = px(w as usize / 2, h as usize / 2);
    assert!(mid.0 < 80 && mid.1 < 80, "dark mid {mid:?}");
    // Right edge: poisoned stride padding must not bleed in.
    let edge = px(w as usize - 1, h as usize / 2);
    assert!(edge.0 < 120, "stride padding leaked {edge:?}");
    Ok((rgba, sink.stats.presented, elapsed))
}
