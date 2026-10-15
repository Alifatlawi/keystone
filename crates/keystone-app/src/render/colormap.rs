//! Colour ramp shared by painter contours, the legend and the GPU ramp texture.

const STOPS: [[f32; 3]; 5] = [[40.0, 70.0, 220.0], [0.0, 190.0, 225.0], [50.0, 190.0, 70.0], [240.0, 215.0, 40.0], [220.0, 45.0, 35.0]];

/// sRGB colour at `t ∈ [0, 1]` (blue → cyan → green → yellow → red).
pub fn ramp_rgb(t: f64) -> [u8; 3] {
    let x = (t.clamp(0.0, 1.0) * 4.0) as f32;
    let k = (x.floor() as usize).min(3);
    let f = x - k as f32;
    std::array::from_fn(|i| (STOPS[k][i] + (STOPS[k + 1][i] - STOPS[k][i]) * f) as u8)
}

/// Texels of a `width × 1` RGBA8 ramp texture, texel centres at `(i + ½) / width`.
pub fn ramp_texels(width: usize) -> Vec<u8> {
    (0..width)
        .flat_map(|i| {
            let [r, g, b] = ramp_rgb((i as f64 + 0.5) / width as f64);
            [r, g, b, 255]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_ends_and_texture() {
        assert_eq!(ramp_rgb(0.0), [40, 70, 220]);
        assert_eq!(ramp_rgb(1.0), [220, 45, 35]);
        assert_eq!(ramp_rgb(-3.0), ramp_rgb(0.0));
        let t = ramp_texels(256);
        assert_eq!(t.len(), 1024);
        assert_eq!(&t[..3], &ramp_rgb(0.5 / 256.0));
        assert!(t.chunks(4).all(|p| p[3] == 255));
    }
}
