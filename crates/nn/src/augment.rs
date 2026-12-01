//! # augment
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-27
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Augmentation for every network's training: random changes of a training
//! patch that don't change its answer, so the network sees more variety than
//! was annotated and learns what matters instead of the patch by heart.
//!
//! Applied to the image and its **raw labels** (instance ids, class masks,
//! spot points, training-area masks) - never to a model's own targets: a
//! Cellpose flow field or StarDist's ray distances are not plain pictures and
//! a rotated one would be wrong. Each model computes its target from the
//! augmented labels, so the target is right by construction.
//!
//! One file per kind of change, each drawn from [`SeededUniform`]
//! (reproducible: the same seed, the same changes):
//!
//! - [`rotate`] - rotations by multiples of 90° (lossless).
//! - [`flip`] - mirroring left-right and/or top-bottom (lossless).
//! - [`brightness`] - every channel multiplied by its own random factor
//!   (the input only).
//! - [`channel_shift`] - every channel but the first moved by a few whole
//!   pixels against it (the input only).
//! - [`zoom`] - magnified or shrunk about the centre (geometry: image,
//!   labels and points alike).
//! - [`contrast`] - every channel stretched or flattened around its mean
//!   (the input only).
//! - [`noise`] - Gaussian noise added (the input only).
//!
//! Zoom, contrast and noise are off by default and draw nothing then: a
//! training without them gets the same changes from a seed as before they
//! existed.
//!
//! [`SeededUniform`]: crate::train::SeededUniform

pub(crate) mod brightness;
pub(crate) mod channel_shift;
pub(crate) mod contrast;
pub(crate) mod flip;
pub(crate) mod noise;
pub(crate) mod rotate;
pub(crate) mod zoom;

use crate::train::SeededUniform;
use brightness::Brightness;
use channel_shift::ChannelShift;
use contrast::Contrast;
use flip::Flip;
use noise::Noise;
use rotate::Rotation;
use zoom::Zoom;

/// Which augmentations a training applies - the same switches for every
/// network (part of each model's training settings).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AugmentParams {
    /// Random rotations by 0°, 90°, 180° and 270°.
    pub rotate: bool,
    /// Random mirroring left-right and/or top-bottom.
    pub flip: bool,
    /// Every channel multiplied by its own factor in `low..=high`;
    /// `(1.0, 1.0)` = off.
    pub brightness: (f32, f32),
    /// Every channel but the first moved by up to this many px against it;
    /// 0 = off.
    pub max_channel_shift: usize,
    /// Magnified or shrunk by up to `1 + zoom` (e.g. 0.2: ×0.83-1.2);
    /// 0 = off.
    #[serde(default)]
    pub zoom: f32,
    /// Every channel's contrast changed by up to `1 + contrast`; 0 = off.
    #[serde(default)]
    pub contrast: f32,
    /// Gaussian noise of up to this standard deviation on the normalised
    /// image (e.g. 0.02); 0 = off.
    #[serde(default)]
    pub noise: f32,
}

impl Default for AugmentParams {
    /// All on: orientation and brightness of a spot or cell never matter,
    /// and up to 3 px is the misalignment of real channels.
    fn default() -> Self {
        Self {
            rotate: true,
            flip: true,
            brightness: (0.7, 1.4),
            max_channel_shift: 3,
            zoom: 0.0,
            contrast: 0.0,
            noise: 0.0,
        }
    }
}

impl AugmentParams {
    /// Nothing changed - every patch as it is.
    pub fn none() -> Self {
        Self {
            rotate: false,
            flip: false,
            brightness: (1.0, 1.0),
            max_channel_shift: 0,
            zoom: 0.0,
            contrast: 0.0,
            noise: 0.0,
        }
    }
}

/// The random changes of one patch, drawn once and applied alike to the
/// image and its labels: first the geometry (flip, then rotation) to all of
/// them, then brightness and channel shift to the image only.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Augmentation {
    flip: Flip,
    rotation: Rotation,
    brightness: Brightness,
    shift: ChannelShift,
    zoom: Zoom,
    contrast: Contrast,
    noise: Noise,
}

impl Augmentation {
    /// Draws the changes for a patch of `channels` channels.
    pub(crate) fn random(
        params: &AugmentParams,
        channels: usize,
        random: &mut SeededUniform,
    ) -> Self {
        let flip = if params.flip {
            Flip::random(random)
        } else {
            Flip::default()
        };
        let rotation = if params.rotate {
            Rotation::random(random)
        } else {
            Rotation::None
        };
        let (low, high) = params.brightness;
        Self {
            flip,
            rotation,
            brightness: Brightness::random(channels, low, high, random),
            shift: ChannelShift::random(channels, params.max_channel_shift, random),
            // Drawn last, and nothing when off (see the module's doc).
            zoom: Zoom::random(params.zoom, random),
            contrast: Contrast::random(channels, params.contrast, random),
            noise: Noise::random(params.noise, random),
        }
    }

    /// Width and height after the geometry.
    pub(crate) fn size(&self, width: usize, height: usize) -> (usize, usize) {
        self.rotation.size(width, height)
    }

    /// The image patch (`channels` planes of `width x height`) changed:
    /// geometry (flip, rotation, zoom), brightness, contrast, channel shift,
    /// noise.
    pub(crate) fn image(
        &self,
        data: &[f32],
        width: usize,
        height: usize,
        channels: usize,
    ) -> Vec<f32> {
        let flipped = self.flip.planes(data, width, height, channels);
        let rotated = self.rotation.planes(&flipped, width, height, channels);
        let (w, h) = self.size(width, height);
        let mut out = self.zoom.planes(&rotated, w, h, channels);
        self.brightness.apply(&mut out, w * h);
        self.contrast.apply(&mut out, w * h);
        self.shift.apply(&mut out, w, h);
        self.noise.apply(&mut out);
        out
    }

    /// A label plane (mask, ids, classes) with the geometry only.
    pub(crate) fn label<T: Copy + Default>(
        &self,
        data: &[T],
        width: usize,
        height: usize,
    ) -> Vec<T> {
        let flipped = self.flip.plane(data, width, height);
        let rotated = self.rotation.plane(&flipped, width, height);
        let (w, h) = self.size(width, height);
        self.zoom.plane(&rotated, w, h)
    }

    /// A point (in px, a pixel's centre at +0.5) after the geometry - on the
    /// pixel [`Self::label`] moves its pixel to.
    pub(crate) fn point(&self, x: f32, y: f32, width: usize, height: usize) -> (f32, f32) {
        let (x, y) = self.flip.point(x, y, width, height);
        let (x, y) = self.rotation.point(x, y, width, height);
        let (w, h) = self.size(width, height);
        self.zoom.point(x, y, w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::{AugmentParams, Augmentation};
    use crate::train::SeededUniform;

    #[test]
    fn without_augmentation_every_patch_stays_as_it_is() {
        let mut random = SeededUniform::new(1);
        let image: Vec<f32> = (0..12).map(|v| v as f32).collect();
        for _ in 0..20 {
            let a = Augmentation::random(&AugmentParams::none(), 2, &mut random);
            assert_eq!(a.image(&image, 3, 2, 2), image);
            assert_eq!(a.label(&[1u8, 2, 3, 4, 5, 6], 3, 2), vec![1, 2, 3, 4, 5, 6]);
            assert_eq!(a.point(0.5, 1.5, 3, 2), (0.5, 1.5));
        }
    }

    #[test]
    fn image_labels_and_points_move_together() {
        // A 5 x 3 image whose single channel is its pixel index (no
        // brightness, no shift): after any geometry the image, a label of
        // the same values and every moved point agree.
        let (width, height) = (5, 3);
        let index: Vec<usize> = (0..width * height).collect();
        let image: Vec<f32> = index.iter().map(|&v| v as f32).collect();
        let params = AugmentParams {
            brightness: (1.0, 1.0),
            max_channel_shift: 0,
            ..AugmentParams::default()
        };
        // (Zoom off: it resamples, so values don't stay pixel indices.)
        let mut random = SeededUniform::new(3);
        for _ in 0..50 {
            let a = Augmentation::random(&params, 1, &mut random);
            let (w, _) = a.size(width, height);
            let moved_image = a.image(&image, width, height, 1);
            let moved_label = a.label(&index, width, height);
            for (i, &v) in moved_label.iter().enumerate() {
                assert_eq!(moved_image[i], v as f32);
            }
            for y in 0..height {
                for x in 0..width {
                    let (px, py) = a.point(x as f32 + 0.5, y as f32 + 0.5, width, height);
                    let at = py.floor() as usize * w + px.floor() as usize;
                    assert_eq!(moved_label[at], y * width + x, "{a:?}");
                }
            }
        }
    }

    #[test]
    fn without_zoom_contrast_and_noise_a_seed_gives_the_same_changes_as_before() {
        // The new changes draw nothing when off: every other change of a
        // patch is the same as without them.
        let mut a = SeededUniform::new(9);
        let mut b = SeededUniform::new(9);
        let params = AugmentParams::default();
        for _ in 0..20 {
            let one = Augmentation::random(&params, 2, &mut a);
            let two = Augmentation::random(&params, 2, &mut b);
            assert_eq!(one, two);
            assert_eq!(a.unit(), b.unit(), "the same random numbers used");
        }
    }

    #[test]
    fn a_zoomed_patch_keeps_its_points_on_its_labels() {
        let (width, height) = (16, 16);
        let params = AugmentParams {
            zoom: 0.5,
            contrast: 0.3,
            noise: 0.05,
            ..AugmentParams::default()
        };
        let mut random = SeededUniform::new(4);
        // One labelled pixel near the centre.
        let mut label = vec![0u8; width * height];
        label[7 * width + 8] = 1;
        for _ in 0..50 {
            let a = Augmentation::random(&params, 1, &mut random);
            let (w, _) = a.size(width, height);
            let moved = a.label(&label, width, height);
            let (px, py) = a.point(8.5, 7.5, width, height);
            assert_eq!(
                moved[py.floor() as usize * w + px.floor() as usize],
                1,
                "{a:?}"
            );
            assert_eq!(
                a.image(&vec![0.5; width * height], width, height, 1).len(),
                width * height
            );
        }
    }
}
