//! Offscreen render targets of one model window.
//!
//! Colour is drawn multisampled into an sRGB attachment and resolved into a
//! plain `Rgba8Unorm` texture through an sRGB *view* of it, so the texture
//! ends up holding gamma-encoded bytes — exactly what a UI toolkit expects
//! from a native texture (egui, Core Animation). Without view-format reinterpretation the
//! shaders encode gamma themselves and everything stays `Rgba8Unorm`.

use crate::GfxCaps;

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const RESOLVE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Format the pipelines render to.
pub fn color_format(caps: &GfxCaps) -> wgpu::TextureFormat {
    if caps.srgb_view { wgpu::TextureFormat::Rgba8UnormSrgb } else { RESOLVE_FORMAT }
}

pub struct Targets {
    pub size: [u32; 2],
    /// Multisampled colour attachment (absent when MSAA is 1).
    msaa: Option<wgpu::TextureView>,
    pub depth: wgpu::TextureView,
    /// Single-sample view rendered or resolved into.
    pub resolve_view: wgpu::TextureView,
    /// Plain `Rgba8Unorm` view the front end samples (e.g. registered with egui).
    sample_view: wgpu::TextureView,
    _resolve: wgpu::Texture,
}

impl Targets {
    pub fn new(device: &wgpu::Device, caps: &GfxCaps, size: [u32; 2]) -> Self {
        let size = [size[0].clamp(1, 8192), size[1].clamp(1, 8192)];
        let extent = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
        let format = color_format(caps);
        let view_formats: &[wgpu::TextureFormat] = if caps.srgb_view { &[wgpu::TextureFormat::Rgba8UnormSrgb] } else { &[] };
        let resolve = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("keystone view colour"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: RESOLVE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats,
        });
        let resolve_view = resolve.create_view(&wgpu::TextureViewDescriptor { format: Some(format), ..Default::default() });
        let sample_view = resolve.create_view(&wgpu::TextureViewDescriptor { format: Some(RESOLVE_FORMAT), ..Default::default() });
        let msaa = (caps.msaa > 1).then(|| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("keystone view msaa"),
                    size: extent,
                    mip_level_count: 1,
                    sample_count: caps.msaa,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        });
        let depth = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("keystone view depth"),
                size: extent,
                mip_level_count: 1,
                sample_count: caps.msaa,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        Self { size, msaa, depth, resolve_view, sample_view, _resolve: resolve }
    }

    /// Colour attachment: the MSAA texture resolving into the output, or the output itself.
    pub fn color_attachment(&self, clear: wgpu::Color) -> wgpu::RenderPassColorAttachment<'_> {
        let (view, resolve_target) = match &self.msaa {
            Some(m) => (m, Some(&self.resolve_view)),
            None => (&self.resolve_view, None),
        };
        wgpu::RenderPassColorAttachment {
            view,
            resolve_target,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
            depth_slice: None,
        }
    }

    pub fn depth_attachment(&self) -> wgpu::RenderPassDepthStencilAttachment<'_> {
        wgpu::RenderPassDepthStencilAttachment {
            view: &self.depth,
            // Reverse Z: far is 0.
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }),
            stencil_ops: None,
        }
    }

    pub fn sample_view(&self) -> &wgpu::TextureView {
        &self.sample_view
    }
}

/// Pixel size of the offscreen texture for a view of `size` logical pixels.
pub fn pixel_size(size: [f32; 2], ppp: f32) -> [u32; 2] {
    let s = [size[0] * ppp, size[1] * ppp];
    [s[0].round().max(1.0) as u32, s[1].round().max(1.0) as u32]
}
