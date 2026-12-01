//! # zoom
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-30
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Zoom: a patch magnified or shrunk about its centre, so the network
//! learns spots a little larger or smaller than the annotated ones. A
//! geometry change - the image (bilinear), its labels (nearest) and its
//! points move together. Zoomed out, what lies beyond the patch is the
//! edge's value in the image and the label default (0: no area, no object)
//! in the labels - a training area mask then leaves it out of the loss.

use crate::train::SeededUniform;

/// The magnification of one patch: 1 = unchanged, 2 = twice as large.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Zoom {
    factor: f32,
}

impl Default for Zoom {
    fn default() -> Self {
        Self { factor: 1.0 }
    }
}

impl Zoom {
    /// A factor between `1 / (1 + strength)` and `1 + strength`, evenly on a
    /// log scale; `strength` 0: none.
    pub(crate) fn random(strength: f32, random: &mut SeededUniform) -> Self {
        if strength <= 0.0 {
            return Self::default();
        }
        let ln_high = (1.0 + strength).ln();
        Self {
            factor: ((random.unit() * 2.0 - 1.0) * ln_high).exp(),
        }
    }

    fn is_none(&self) -> bool {
        (self.factor - 1.0).abs() < 1e-6
    }

    /// Where the output point (`x`, `y`) (px, a pixel's centre at +0.5)
    /// comes from in the patch of `width x height`.
    fn source(&self, x: f32, y: f32, width: usize, height: usize) -> (f32, f32) {
        let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
        (cx + (x - cx) / self.factor, cy + (y - cy) / self.factor)
    }

    /// A point after the zoom.
    pub(crate) fn point(&self, x: f32, y: f32, width: usize, height: usize) -> (f32, f32) {
        let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
        (cx + (x - cx) * self.factor, cy + (y - cy) * self.factor)
    }

    /// The image planes (`channels` of `width x height`) zoomed: bilinear,
    /// the edge's value beyond the patch.
    pub(crate) fn planes(
        &self,
        data: &[f32],
        width: usize,
        height: usize,
        channels: usize,
    ) -> Vec<f32> {
        if self.is_none() || width == 0 || height == 0 {
            return data.to_vec();
        }
        let plane_len = width * height;
        let mut out = Vec::with_capacity(data.len());
        // The source of every output pixel is the same in every channel.
        let taps: Vec<(usize, usize, usize, usize, f32, f32)> = (0..plane_len)
            .map(|i| {
                let (sx, sy) = self.source(
                    (i % width) as f32 + 0.5,
                    (i / width) as f32 + 0.5,
                    width,
                    height,
                );
                let fx = (sx - 0.5).clamp(0.0, (width - 1) as f32);
                let fy = (sy - 0.5).clamp(0.0, (height - 1) as f32);
                let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
                let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
                (
                    y0 * width + x0,
                    y0 * width + x1,
                    y1 * width + x0,
                    y1 * width + x1,
                    fx - x0 as f32,
                    fy - y0 as f32,
                )
            })
            .collect();
        for plane in data.chunks(plane_len).take(channels) {
            out.extend(taps.iter().map(|&(a, b, c, d, tx, ty)| {
                let top = plane[a] + (plane[b] - plane[a]) * tx;
                let bottom = plane[c] + (plane[d] - plane[c]) * tx;
                top + (bottom - top) * ty
            }));
        }
        out
    }

    /// A label plane zoomed: nearest, `T::default()` beyond the patch.
    pub(crate) fn plane<T: Copy + Default>(
        &self,
        data: &[T],
        width: usize,
        height: usize,
    ) -> Vec<T> {
        if self.is_none() {
            return data.to_vec();
        }
        (0..width * height)
            .map(|i| {
                let (sx, sy) = self.source(
                    (i % width) as f32 + 0.5,
                    (i / width) as f32 + 0.5,
                    width,
                    height,
                );
                if sx < 0.0 || sy < 0.0 || sx >= width as f32 || sy >= height as f32 {
                    T::default()
                } else {
                    data[sy as usize * width + sx as usize]
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Zoom;

    #[test]
    fn a_point_lands_where_its_label_pixel_goes() {
        let zoom = Zoom { factor: 2.0 };
        let (w, h) = (8, 8);
        // One labelled pixel next to the centre.
        let mut label = vec![0u8; w * h];
        label[3 * w + 4] = 7;
        let zoomed = zoom.plane(&label, w, h);
        let (px, py) = zoom.point(4.5, 3.5, w, h);
        assert_eq!(
            zoomed[py.floor() as usize * w + px.floor() as usize],
            7,
            "{px}, {py}"
        );
    }

    #[test]
    fn zoomed_out_the_outside_is_the_label_default() {
        let zoom = Zoom { factor: 0.5 };
        let label = vec![1u8; 16];
        let zoomed = zoom.plane(&label, 4, 4);
        assert_eq!(zoomed[0], 0, "a corner shows what lies beyond the patch");
        assert_eq!(zoomed[1 * 4 + 1], 1, "the middle stays inside");
    }

    #[test]
    fn a_flat_image_stays_flat_and_no_zoom_changes_nothing() {
        let image = vec![0.25f32; 2 * 16];
        assert_eq!(Zoom { factor: 1.7 }.planes(&image, 4, 4, 2), image);
        let ramp: Vec<f32> = (0..16).map(|v| v as f32).collect();
        assert_eq!(Zoom::default().planes(&ramp, 4, 4, 1), ramp);
    }
}
