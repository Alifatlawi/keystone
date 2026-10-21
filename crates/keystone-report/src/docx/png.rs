//! PNG files for the Word output: an RGB picture as PNG, and a drawing
//! rasterised (anti-aliased lines, filled polygons) for Word, which takes
//! no vector drawings from this writer.

use crate::doc::{Figure, Image};

/// An RGB picture as a PNG file.
pub(crate) fn encode(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width as usize * 3 + 1) * height as usize);
    for row in rgb.chunks(width as usize * 3).take(height as usize) {
        raw.push(0); // no filter
        raw.extend_from_slice(row);
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut h = crc32fast::Hasher::new();
    h.update(kind);
    h.update(data);
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    out.extend_from_slice(&h.finalize().to_be_bytes());
}

/// A drawing as a picture `width` pixels wide (white background).
pub(crate) fn rasterise(fig: &Figure, width: u32) -> Option<Image> {
    let (lo, hi) = fig.bounds()?;
    let (dx, dy) = ((hi[0] - lo[0]).max(1e-9), (hi[1] - lo[1]).max(1e-9));
    let margin = 12.0;
    let scale = (width as f64 - 2.0 * margin) / dx;
    let scale = scale.min(1400.0 / dy);
    let w = (dx * scale + 2.0 * margin).ceil() as u32;
    let h = (dy * scale + 2.0 * margin).ceil() as u32;
    let mut px = vec![255u8; (w * h * 3) as usize];
    let map = |p: [f64; 2]| [margin + (p[0] - lo[0]) * scale, margin + (hi[1] - p[1]) * scale];
    // Points drawn per pixel: line widths given in points at about 4 pixels per point.
    let px_per_pt = 2.5;
    for l in &fig.lines {
        line(&mut px, w, h, map(l.a), map(l.b), (l.width * px_per_pt).max(1.0), l.color);
    }
    for (poly, c) in &fig.polygons {
        let pts: Vec<[f64; 2]> = poly.iter().map(|&p| map(p)).collect();
        polygon(&mut px, w, h, &pts, *c);
    }
    Some(Image { caption: fig.caption.clone(), width_px: w, height_px: h, rgb: px, width_share: 1.0 })
}

fn blend(px: &mut [u8], w: u32, h: u32, x: i64, y: i64, c: [u8; 3], a: f64) {
    if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 || a <= 0.0 {
        return;
    }
    let i = ((y as u32 * w + x as u32) * 3) as usize;
    for k in 0..3 {
        px[i + k] = (px[i + k] as f64 * (1.0 - a.min(1.0)) + c[k] as f64 * a.min(1.0)).round() as u8;
    }
}

/// A line of `width` pixels with soft edges (coverage by distance).
fn line(px: &mut [u8], w: u32, h: u32, a: [f64; 2], b: [f64; 2], width: f64, c: [u8; 3]) {
    let r = width / 2.0;
    let (x0, x1) = ((a[0].min(b[0]) - r - 1.0).floor() as i64, (a[0].max(b[0]) + r + 1.0).ceil() as i64);
    let (y0, y1) = ((a[1].min(b[1]) - r - 1.0).floor() as i64, (a[1].max(b[1]) + r + 1.0).ceil() as i64);
    let d = [b[0] - a[0], b[1] - a[1]];
    let len2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
    for y in y0.max(0)..=y1.min(h as i64 - 1) {
        for x in x0.max(0)..=x1.min(w as i64 - 1) {
            let p = [x as f64 + 0.5, y as f64 + 0.5];
            let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0);
            let q = [a[0] + t * d[0], a[1] + t * d[1]];
            let dist = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
            blend(px, w, h, x, y, c, (r + 0.5 - dist).clamp(0.0, 1.0));
        }
    }
}

/// A filled polygon (even-odd rule, pixel centres).
fn polygon(px: &mut [u8], w: u32, h: u32, pts: &[[f64; 2]], c: [u8; 3]) {
    if pts.len() < 3 {
        return;
    }
    let (ymin, ymax) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p[1]), b.max(p[1])));
    for y in (ymin.floor() as i64).max(0)..=(ymax.ceil() as i64).min(h as i64 - 1) {
        let yc = y as f64 + 0.5;
        let mut xs: Vec<f64> = Vec::new();
        for k in 0..pts.len() {
            let (p, q) = (pts[k], pts[(k + 1) % pts.len()]);
            if (p[1] <= yc) != (q[1] <= yc) {
                xs.push(p[0] + (yc - p[1]) / (q[1] - p[1]) * (q[0] - p[0]));
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        for pair in xs.chunks(2) {
            if let [x0, x1] = pair {
                for x in (x0.round() as i64).max(0)..(x1.round() as i64).min(w as i64) {
                    blend(px, w, h, x, y, c, 1.0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FigureLine;

    #[test]
    fn png_has_signature_and_chunks() {
        let png = encode(2, 1, &[255, 0, 0, 0, 0, 255]);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert!(png.ends_with(&[0xAE, 0x42, 0x60, 0x82]), "IEND CRC");
    }

    #[test]
    fn drawings_rasterise_with_ink_on_the_lines() {
        let fig = Figure {
            caption: "x".into(),
            lines: vec![FigureLine { a: [0.0, 0.0], b: [10.0, 0.0], width: 1.0, color: [0, 0, 0] }, FigureLine { a: [0.0, 0.0], b: [0.0, 5.0], width: 1.0, color: [0, 0, 0] }],
            polygons: vec![(vec![[5.0, 2.0], [6.0, 2.0], [5.5, 3.0]], [255, 0, 0])],
            labels: vec![],
            max_height: 0.4,
        };
        let img = rasterise(&fig, 400).unwrap();
        assert_eq!(img.rgb.len() as u32, img.width_px * img.height_px * 3);
        let dark = img.rgb.chunks(3).filter(|p| p[0] < 100 && p[1] < 100).count();
        let red = img.rgb.chunks(3).filter(|p| p[0] > 200 && p[1] < 60).count();
        assert!(dark > 300 && red > 50, "{dark} {red}");
    }
}
