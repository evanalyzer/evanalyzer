//! # noise
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-30
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Noise: Gaussian noise added to every pixel of a patch, so the network
//! learns that a grainier image (another camera, a shorter exposure) has
//! the same spots. The input only. Its strength is a standard deviation on
//! the normalised image (where background is about 0 and a bright spot
//! about 1); each patch draws its own between 0 and the strength.

use crate::train::SeededUniform;

/// The noise of one patch: its standard deviation and the seed its values
/// come from (the same seed, the same noise).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Noise {
    sigma: f32,
    seed: u64,
}

impl Noise {
    /// A standard deviation between 0 and `strength` (0: none).
    pub(crate) fn random(strength: f32, random: &mut SeededUniform) -> Self {
        if strength <= 0.0 {
            return Self {
                sigma: 0.0,
                seed: 0,
            };
        }
        let sigma = random.unit() * strength;
        let seed = (random.unit() as f64 * u32::MAX as f64) as u64;
        Self { sigma, seed }
    }

    /// `data` changed in place: each value plus a Gaussian draw.
    pub(crate) fn apply(&self, data: &mut [f32]) {
        if self.sigma <= 0.0 {
            return;
        }
        // SplitMix64, then Box-Muller: two Gaussian values per two uniforms.
        let mut state = self.seed ^ 0x9E37_79B9_7F4A_7C15;
        let mut uniform = move || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            // In (0, 1]: the log below never sees 0.
            ((z >> 11) as f64 + 1.0) / (1u64 << 53) as f64
        };
        let mut pairs = data.chunks_mut(2);
        for pair in &mut pairs {
            let (u1, u2) = (uniform(), uniform());
            let r = (-2.0 * u1.ln()).sqrt();
            let angle = std::f64::consts::TAU * u2;
            pair[0] += self.sigma * (r * angle.cos()) as f32;
            if let Some(second) = pair.get_mut(1) {
                *second += self.sigma * (r * angle.sin()) as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Noise;

    #[test]
    fn the_noise_has_its_standard_deviation_and_no_offset() {
        let noise = Noise {
            sigma: 0.1,
            seed: 42,
        };
        let mut data = vec![0.5f32; 20_000];
        noise.apply(&mut data);
        let mean = data.iter().sum::<f32>() / data.len() as f32;
        let var = data.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / data.len() as f32;
        assert!((mean - 0.5).abs() < 0.005, "{mean}");
        assert!((var.sqrt() - 0.1).abs() < 0.005, "{}", var.sqrt());
        // The same seed, the same noise.
        let mut again = vec![0.5f32; 20_000];
        noise.apply(&mut again);
        assert_eq!(data, again);
    }

    #[test]
    fn no_strength_no_noise() {
        let mut random = crate::train::SeededUniform::new(1);
        let mut data = vec![0.5f32; 10];
        Noise::random(0.0, &mut random).apply(&mut data);
        assert_eq!(data, vec![0.5f32; 10]);
    }
}
