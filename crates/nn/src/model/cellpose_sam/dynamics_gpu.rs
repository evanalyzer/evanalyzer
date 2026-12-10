//! # dynamics_gpu
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-08
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Cellpose's interpolated dynamics on the model's device (a GPU): every
//! cell pixel follows the flows for `flow_iterations` Euler steps, the flows
//! sampled with `grid_sample` (bilinear, zeros outside, `align_corners =
//! false`) - Cellpose's own `dynamics.steps_interp`, which runs the same op
//! on its GPU. The CPU path is `post::follow_flows_interpolated`; both give
//! the same positions up to float rounding.
//!
//! Portions ported from Cellpose, Copyright © 2020 Howard Hughes Medical
//! Institute, BSD-3-Clause - see the third-party notices (About > Licenses).

use super::post::FLOW_SCALE;
use crate::errors::{NnError, read_f32};
use burn::tensor::ops::{GridSampleOptions, GridSamplePaddingMode, InterpolateMode};
use burn::tensor::{Device, Tensor, TensorData};

/// Each pixel's final `(y, x)` after following the flows on `device`,
/// truncated to whole pixels (non-cell pixels keep their own) - as
/// `post::follow_flows_interpolated` returns them. Needs `width` and
/// `height` of at least 2 (the normalization divides by `len - 1`).
pub(super) fn follow_flows_interpolated(
    device: &Device,
    flow_y: &[f32],
    flow_x: &[f32],
    is_cell: &[bool],
    width: usize,
    height: usize,
    flow_iterations: usize,
) -> Result<Vec<(usize, usize)>, NnError> {
    debug_assert!(width >= 2 && height >= 2);
    let mut ends: Vec<(usize, usize)> = (0..width * height)
        .map(|i| (i / width, i % width))
        .collect();
    // Positions normalized to [-1, 1] as `grid_sample` takes them, `(x, y)`.
    let (sx, sy) = (2.0 / (width - 1) as f32, 2.0 / (height - 1) as f32);
    let mut grid = Vec::new();
    for (i, _) in is_cell.iter().enumerate().filter(|(_, c)| **c) {
        grid.push((i % width) as f32 * sx - 1.0);
        grid.push((i / width) as f32 * sy - 1.0);
    }
    let n = grid.len() / 2;
    if n == 0 {
        return Ok(ends);
    }
    // The flows masked to the cells, divided by `FLOW_SCALE` and scaled to
    // the normalized units: channel 0 moves x, channel 1 moves y.
    let mut field = vec![0.0f32; 2 * width * height];
    let (fx_plane, fy_plane) = field.split_at_mut(width * height);
    for (i, &cell) in is_cell.iter().enumerate() {
        if cell {
            fx_plane[i] = flow_x[i] / FLOW_SCALE * sx;
            fy_plane[i] = flow_y[i] / FLOW_SCALE * sy;
        }
    }
    let field = Tensor::<4>::from_data(TensorData::new(field, [1, 2, height, width]), device);
    let mut points = Tensor::<4>::from_data(TensorData::new(grid, [1, 1, n, 2]), device);
    let options = GridSampleOptions {
        mode: InterpolateMode::Bilinear,
        padding_mode: GridSamplePaddingMode::Zeros,
        align_corners: false,
    };
    for _ in 0..flow_iterations.max(1) {
        // [1, 2, 1, n] → [1, 1, n, 2], the points' layout.
        let step = field
            .clone()
            .grid_sample_2d(points.clone(), options.clone())
            .permute([0, 2, 3, 1]);
        points = (points + step).clamp(-1.0, 1.0);
    }
    let points = read_f32(points)?;
    // Back to pixels (Cellpose: `(pt + 1) * 0.5 * (len - 1)`), truncated.
    let (max_x, max_y) = ((width - 1) as f32, (height - 1) as f32);
    let to_pixel = |v: f32, max: f32| ((v + 1.0) * 0.5 * max).clamp(0.0, max) as usize;
    let cells = is_cell.iter().enumerate().filter(|(_, c)| **c);
    for ((i, _), xy) in cells.zip(points.as_chunks::<2>().0) {
        ends[i] = (to_pixel(xy[1], max_y), to_pixel(xy[0], max_x));
    }
    Ok(ends)
}
