//! Offscreen render targets of one model window.
//!
//! Colour is drawn multisampled into an sRGB attachment and resolved into a
//! plain `Rgba8Unorm` texture through an sRGB *view* of it, so the texture
//! ends up holding gamma-encoded bytes — exactly what egui expects from a
//! registered native texture. Without view-format reinterpretation the
//! shaders encode gamma themselves and everything stays `Rgba8Unorm`.

use super::GfxCaps;
use eframe::egui;
use eframe::egui_wgpu::{self, wgpu};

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
    /// Plain `Rgba8Unorm` view registered with egui.
    sample_view: wgpu::TextureView,
    _resolve: wgpu::Texture,
    pub texture_id: egui::TextureId,
}

impl Targets {
    pub fn new(device: &wgpu::Device, renderer: &mut egui_wgpu::Renderer, caps: &GfxCaps, size: [u32; 2], reuse: Option<egui::TextureId>) -> Self {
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
        let texture_id = match reuse {
            Some(id) => {
                renderer.update_egui_texture_from_wgpu_texture(device, &sample_view, wgpu::FilterMode::Nearest, id);
                id
            }
            None => renderer.register_native_texture(device, &sample_view, wgpu::FilterMode::Nearest),
        };
        Self { size, msaa, depth, resolve_view, sample_view, _resolve: resolve, texture_id }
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

    #[allow(dead_code)]
    pub fn sample_view(&self) -> &wgpu::TextureView {
        &self.sample_view
    }
}

/// Pixel size of the offscreen texture for a window rectangle.
pub fn pixel_size(rect: egui::Rect, ppp: f32) -> [u32; 2] {
    let s = rect.size() * ppp;
    [s.x.round().max(1.0) as u32, s.y.round().max(1.0) as u32]
}

/// The largest rectangle inside `rect` whose corners sit on physical pixels.
pub fn pixel_aligned(rect: egui::Rect, ppp: f32) -> egui::Rect {
    // Snap with a small tolerance so float noise does not lose a whole pixel.
    let snap_up = |v: f32| (v * ppp - 1e-3).ceil() / ppp;
    let snap_down = |v: f32| (v * ppp + 1e-3).floor() / ppp;
    let min = egui::pos2(snap_up(rect.min.x), snap_up(rect.min.y));
    let max = egui::pos2(snap_down(rect.max.x), snap_down(rect.max.y));
    egui::Rect::from_min_max(min, max.max(min))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    #[test]
    fn aligned_rect_sits_on_pixels_inside_the_original() {
        for ppp in [1.0f32, 1.5, 2.0, 1.25] {
            let r = egui::Rect::from_min_size(pos2(240.3, 61.7), vec2(801.6, 590.2));
            let a = pixel_aligned(r, ppp);
            assert!(r.expand(1e-3).contains_rect(a), "{ppp}: {a:?} not inside {r:?}");
            for v in [a.min.x, a.min.y, a.max.x, a.max.y] {
                assert!(((v * ppp) - (v * ppp).round()).abs() < 1e-3, "{ppp}: {v} not on a pixel");
            }
            assert!(r.width() - a.width() < 2.0 / ppp + 1e-3);
            let px = pixel_size(a, ppp);
            assert!((px[0] as f32 - a.width() * ppp).abs() < 1e-3);
        }
        let exact = egui::Rect::from_min_size(pos2(240.0, 60.0), vec2(800.0, 600.0));
        assert_eq!(pixel_aligned(exact, 1.0), exact);
        assert_eq!(pixel_size(exact, 2.0), [1600, 1200]);
    }
}
