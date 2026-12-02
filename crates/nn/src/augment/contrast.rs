//! # contrast
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-30
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Contrast per channel: every channel of a patch stretched or flattened
//! around its own mean by a random factor, so the network learns that a
//! spot stays a spot in a flatter or harsher image. The input only - the
//! answer stays the same.

use crate::train::SeededUniform;

/// One factor per channel; 1 = unchanged.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Contrast {
    factors: Vec<f32>,
}

impl Contrast {
    /// `channels` factors, each drawn on its own between `1 / (1 + strength)`
    /// and `1 + strength`, evenly on a log scale (flatter as likely as
    /// harsher); `strength` 0: none.
    pub(crate) fn random(channels: usize, strength: f32, random: &mut SeededUniform) -> Self {
        if strength <= 0.0 {
            return Self {
                factors: Vec::new(),
            };
        }
        let ln_high = (1.0 + strength).ln();
        let factors = (0..channels)
            .map(|_| ((random.unit() * 2.0 - 1.0) * ln_high).exp())
            .collect();
        Self { factors }
    }

    /// `data` (one plane of `plane_len` values per channel) changed in place:
    /// each value moved away from (or towards) its plane's mean.
    pub(crate) fn apply(&self, data: &mut [f32], plane_len: usize) {
        if self.factors.is_empty() || plane_len == 0 {
            return;
        }
        for (plane, &factor) in data.chunks_mut(plane_len).zip(&self.factors) {
            let mean = plane.iter().sum::<f32>() / plane.len() as f32;
            for value in plane {
                *value = mean + (*value - mean) * factor;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Contrast;
    use crate::train::SeededUniform;

    #[test]
    fn values_move_around_the_channel_mean() {
        let contrast = Contrast {
            factors: vec![2.0, 0.5],
        };
        // Two channels of 2 values: means 1.0 and 4.0.
        let mut data = vec![0.5, 1.5, 2.0, 6.0];
        contrast.apply(&mut data, 2);
        assert_eq!(data, vec![0.0, 2.0, 3.0, 5.0]);
    }

    #[test]
    fn the_factors_stay_within_the_strength_and_none_changes_nothing() {
        let mut random = SeededUniform::new(5);
        for _ in 0..200 {
            let c = Contrast::random(3, 0.25, &mut random);
            assert!(
                c.factors
                    .iter()
                    .all(|f| (1.0 / 1.25 - 1e-6..=1.25 + 1e-6).contains(f))
            );
        }
        let none = Contrast::random(3, 0.0, &mut random);
        let mut data = vec![1.0, 2.0, 3.0];
        none.apply(&mut data, 1);
        assert_eq!(data, vec![1.0, 2.0, 3.0]);
    }
}
