//! # Script functions
//!
//! What a script does with images besides running pipeline commands (those
//! are functions of their own, see `script_bridge`): one file each.
//!
//! - [`image_stats`]: `mean()`, `min()`, `max()` of an image
//! - [`dot`]: `dot(a, b, margin=0, mask=None)`, the mean of the pixel-wise
//!   product of two images
//! - [`image_math`]: `+ - * /` and comparisons of images and numbers
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-17
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

pub(crate) mod dot;
pub(crate) mod image_math;
pub(crate) mod image_stats;
