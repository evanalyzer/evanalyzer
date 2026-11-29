//! # libs
//!
//! Building blocks the commands share - geometry with no pipeline types of
//! its own (each command stays one module; these are what several use).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-24
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

/// How much blurrier one image of a scene is than another.
pub(crate) mod blur_matching;
/// A rectangle of a channel read from its tiles.
pub(crate) mod channel_window;
/// For every pixel the nearest marked pixel (SciPy's exact Euclidean
/// feature transform).
pub(crate) mod feature_transform;
pub(crate) mod linear_filters;
pub(crate) mod phase_correlation;
pub(crate) mod robust_stats;
pub(crate) mod row_runs;
pub(crate) mod scale_space;
/// A uniform grid over bounding boxes, to find the objects near one.
pub(crate) mod spatial_grid;
pub(crate) mod translate;
