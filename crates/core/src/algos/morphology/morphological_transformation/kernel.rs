//! # kernel
//!
//! The structuring elements of Morphological Transformation. Every shape
//! but a diagonal line is stored as a union of centred rectangles - the form
//! the line passes of [`fold`](super::fold) work on; a diagonal line is
//! folded pixel by pixel along it.
//!
//! The shapes are planar. A volume's shapes (ball, ellipsoid, cube, box,
//! octahedron) would add a half depth and fold the planes above and below
//! like the rows here - not built yet: the pipeline works on planes.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-29
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::KernelShapes;

/// A rectangle centred on the kernel's centre pixel: the pixels
/// `|dx| <= half_width`, `|dy| <= half_height`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rect {
    pub half_width: usize,
    pub half_height: usize,
}

/// A diagonal line through the kernel's centre pixel, one pixel per row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Diagonal {
    /// 45° from the horizontal, counter-clockwise: from the lower left to
    /// the upper right, the pixels `(t, -t)` (y grows downwards).
    Rising,
    /// 135°: from the upper left to the lower right, the pixels `(t, t)`.
    Falling,
}

impl Diagonal {
    /// The column offset of the line's pixel in the row `dy` from the centre.
    #[inline]
    pub fn dx(self, dy: isize) -> isize {
        match self {
            Self::Rising => -dy,
            Self::Falling => dy,
        }
    }
}

/// A structuring element, centred on its middle pixel, reaching
/// `half_width` pixels left and right and `half_height` up and down.
///
/// Every shape but a diagonal line is symmetric and gets narrower (never
/// wider) away from its centre row, so it is the union of a few centred
/// rectangles: a square or rectangle is one, a cross two (its row and its
/// column), a disk, ellipse, diamond, octagon or star one per distinct row
/// width. The minimum/maximum over a rectangle splits into a pass along the
/// columns and one along the rows, and the result over the kernel is the
/// minimum/maximum of the rectangles' results - no scan of the kernel's
/// pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kernel {
    half_width: usize,
    half_height: usize,
    /// Widest first: `half_width` strictly decreasing, `half_height`
    /// strictly increasing, the last one reaching `half_height`. Empty for
    /// a diagonal line.
    rects: Vec<Rect>,
    /// A diagonal line instead of rectangles (`half_width == half_height`).
    diagonal: Option<Diagonal>,
}

impl Kernel {
    /// The kernel of `shape` reaching `half_width` / `half_height` pixels
    /// from its centre.
    ///
    /// A shape that has a radius only (diamond, octagon, star, the lines)
    /// takes `half_width` as it: the command makes sure both are the same.
    /// A vertical line takes `half_height`.
    pub fn new(shape: KernelShapes, half_width: usize, half_height: usize) -> Self {
        let radius = half_width;
        let rect = |half_width, half_height| Rect {
            half_width,
            half_height,
        };
        let (half_width, half_height, rects, diagonal) = match shape {
            KernelShapes::LineHorizontal => (radius, 0, vec![rect(radius, 0)], None),
            KernelShapes::LineVertical => (0, half_height, vec![rect(0, half_height)], None),
            KernelShapes::LineDiagonal45 if radius > 0 => {
                (radius, radius, Vec::new(), Some(Diagonal::Rising))
            }
            KernelShapes::LineDiagonal135 if radius > 0 => {
                (radius, radius, Vec::new(), Some(Diagonal::Falling))
            }
            KernelShapes::LineDiagonal45 | KernelShapes::LineDiagonal135 => {
                (0, 0, vec![rect(0, 0)], None)
            }
            KernelShapes::Diamond | KernelShapes::Octagon | KernelShapes::Star => {
                let widths = row_widths(shape, radius);
                let reach = widths.len() - 1;
                (widths[0], reach, rows_to_rects(&widths), None)
            }
            // A line (or the single pixel) is the same for every other shape.
            _ if half_width == 0 || half_height == 0 => (
                half_width,
                half_height,
                vec![rect(half_width, half_height)],
                None,
            ),
            KernelShapes::Square | KernelShapes::Rectangle => (
                half_width,
                half_height,
                vec![rect(half_width, half_height)],
                None,
            ),
            KernelShapes::Cross => (
                half_width,
                half_height,
                vec![rect(half_width, 0), rect(0, half_height)],
                None,
            ),
            KernelShapes::Disk | KernelShapes::Ellipse => (
                half_width,
                half_height,
                rows_to_rects(&ellipse_row_widths(half_width, half_height)),
                None,
            ),
        };
        Self {
            half_width,
            half_height,
            rects,
            diagonal,
        }
    }

    /// How far the kernel reaches left and right of its centre pixel.
    pub fn half_width(&self) -> usize {
        self.half_width
    }

    /// How far the kernel reaches above and below its centre pixel.
    pub fn half_height(&self) -> usize {
        self.half_height
    }

    /// Whether the kernel is its centre pixel alone.
    pub fn is_single_pixel(&self) -> bool {
        self.half_width == 0 && self.half_height == 0
    }

    pub(super) fn rects(&self) -> &[Rect] {
        &self.rects
    }

    pub(super) fn diagonal(&self) -> Option<Diagonal> {
        self.diagonal
    }

    /// Whether the kernel holds the pixel `(dx, dy)` from its centre.
    #[cfg(test)]
    pub(super) fn contains(&self, dx: isize, dy: isize) -> bool {
        if let Some(diagonal) = self.diagonal {
            return dy.unsigned_abs() <= self.half_height && dx == diagonal.dx(dy);
        }
        self.rects
            .iter()
            .any(|r| dx.unsigned_abs() <= r.half_width && dy.unsigned_abs() <= r.half_height)
    }
}

/// `round(radius · √2)`: the reach of the diamond with the side length of
/// the square of `radius` (the square turned by 45°).
fn turned_reach(radius: usize) -> usize {
    (radius as f64 * std::f64::consts::SQRT_2).round() as usize
}

/// The half widths of the rows `dy = 0, 1, ...` of a diamond, octagon or
/// star of `radius`:
///
/// - diamond: `|dx| + |dy| <= radius`;
/// - octagon: the square of `radius` with its corners cut by the turned
///   square (the diamond of `round(radius · √2)`): the intersection of both;
/// - star: the union of the same square and turned square - eight points,
///   reaching `round(radius · √2)` up, down and to the sides.
fn row_widths(shape: KernelShapes, radius: usize) -> Vec<usize> {
    let turned = turned_reach(radius);
    match shape {
        KernelShapes::Diamond => (0..=radius).map(|dy| radius - dy).collect(),
        KernelShapes::Octagon => (0..=radius)
            .map(|dy| radius.min(turned.saturating_sub(dy)))
            .collect(),
        KernelShapes::Star => (0..=radius.max(turned))
            .map(|dy| {
                let square = if dy <= radius { radius } else { 0 };
                square.max(turned - dy)
            })
            .collect(),
        _ => unreachable!("only for the shapes with a radius alone"),
    }
}

/// The half widths of the rows `dy = 0..=ry` of the ellipse with the half
/// axes `rx`, `ry` (both > 0): every pixel `(dx / rx)² + (dy / ry)² <= 1` -
/// in whole numbers `dx² ry² + dy² rx² <= rx² ry²`. With `rx == ry == r`
/// that is the disk `dx² + dy² <= r²` (scikit-image's and CellProfiler's
/// disk).
fn ellipse_row_widths(rx: usize, ry: usize) -> Vec<usize> {
    let (rx2, ry2) = ((rx * rx) as u64, (ry * ry) as u64);
    let limit = rx2 * ry2;
    (0..=ry)
        .map(|dy| {
            let rest = limit - (dy * dy) as u64 * rx2;
            let mut dx = 0u64;
            while (dx + 1) * (dx + 1) * ry2 <= rest {
                dx += 1;
            }
            dx as usize
        })
        .collect()
}

/// The union of centred rectangles of a shape whose row `dy` (from the
/// centre, the same above and below) reaches `widths[dy]` pixels to each
/// side, `widths` never growing: rows of one width form a rectangle together
/// with all rows nearer to the centre. A row of width 0 still holds its
/// centre pixel.
fn rows_to_rects(widths: &[usize]) -> Vec<Rect> {
    let mut rects = Vec::new();
    let mut width = widths[0];
    for (dy, &next) in widths.iter().enumerate().skip(1) {
        debug_assert!(next <= width, "rows must not grow outwards");
        if next != width {
            rects.push(Rect {
                half_width: width,
                half_height: dy - 1,
            });
            width = next;
        }
    }
    rects.push(Rect {
        half_width: width,
        half_height: widths.len() - 1,
    });
    rects
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in super::super) const ALL_SHAPES: [KernelShapes; 12] = [
        KernelShapes::Disk,
        KernelShapes::Ellipse,
        KernelShapes::Square,
        KernelShapes::Rectangle,
        KernelShapes::Diamond,
        KernelShapes::Octagon,
        KernelShapes::Star,
        KernelShapes::Cross,
        KernelShapes::LineHorizontal,
        KernelShapes::LineVertical,
        KernelShapes::LineDiagonal45,
        KernelShapes::LineDiagonal135,
    ];

    fn rows(kernel: &Kernel) -> Vec<String> {
        let (rx, ry) = (kernel.half_width() as isize, kernel.half_height() as isize);
        (-ry..=ry)
            .map(|dy| {
                (-rx..=rx)
                    .map(|dx| if kernel.contains(dx, dy) { '#' } else { '.' })
                    .collect()
            })
            .collect()
    }

    fn radius(shape: KernelShapes, r: usize) -> Kernel {
        Kernel::new(shape, r, r)
    }

    #[test]
    fn every_shape_has_the_expected_pixels() {
        // The disk of the literature: radius 1 is a plus.
        assert_eq!(rows(&radius(KernelShapes::Disk, 1)), [".#.", "###", ".#."]);
        assert_eq!(
            rows(&radius(KernelShapes::Disk, 2)),
            ["..#..", ".###.", "#####", ".###.", "..#.."]
        );
        assert_eq!(
            rows(&radius(KernelShapes::Disk, 3)),
            [
                "...#...", ".#####.", ".#####.", "#######", ".#####.", ".#####.", "...#..."
            ]
        );
        assert_eq!(
            rows(&radius(KernelShapes::Square, 1)),
            ["###", "###", "###"]
        );
        assert_eq!(
            rows(&radius(KernelShapes::Diamond, 2)),
            ["..#..", ".###.", "#####", ".###.", "..#.."]
        );
        // Octagon 2: the square with corners cut by the diamond of 3.
        assert_eq!(
            rows(&radius(KernelShapes::Octagon, 2)),
            [".###.", "#####", "#####", "#####", ".###."]
        );
        // Star 2: the square of 2 and the diamond of 3 - points reach 3 up,
        // down and to the sides.
        assert_eq!(
            rows(&radius(KernelShapes::Star, 2)),
            [
                "...#...", ".#####.", ".#####.", "#######", ".#####.", ".#####.", "...#..."
            ]
        );
        assert_eq!(
            rows(&radius(KernelShapes::Cross, 2)),
            ["..#..", "..#..", "#####", "..#..", "..#.."]
        );
        assert_eq!(rows(&radius(KernelShapes::LineHorizontal, 2)), ["#####"]);
        assert_eq!(
            rows(&radius(KernelShapes::LineVertical, 1)),
            ["#", "#", "#"]
        );
        assert_eq!(
            rows(&radius(KernelShapes::LineDiagonal45, 2)),
            ["....#", "...#.", "..#..", ".#...", "#...."]
        );
        assert_eq!(
            rows(&radius(KernelShapes::LineDiagonal135, 2)),
            ["#....", ".#...", "..#..", "...#.", "....#"]
        );
    }

    #[test]
    fn width_and_height_are_independent_for_ellipse_rectangle_and_cross() {
        assert_eq!(
            rows(&Kernel::new(KernelShapes::Rectangle, 2, 1)),
            ["#####", "#####", "#####"]
        );
        assert_eq!(
            rows(&Kernel::new(KernelShapes::Cross, 2, 1)),
            ["..#..", "#####", "..#.."]
        );
        // The ellipse 7 x 3 (half axes 3 and 1).
        assert_eq!(
            rows(&Kernel::new(KernelShapes::Ellipse, 3, 1)),
            ["...#...", "#######", "...#..."]
        );
        // Disk and Ellipse, Square and Rectangle are the same kernels.
        for (a, b) in [
            (KernelShapes::Disk, KernelShapes::Ellipse),
            (KernelShapes::Square, KernelShapes::Rectangle),
        ] {
            for (hw, hh) in [(0, 0), (1, 1), (4, 2), (2, 7), (0, 5)] {
                assert_eq!(Kernel::new(a, hw, hh), Kernel::new(b, hw, hh));
            }
        }
        // A line is the same for these shapes.
        for shape in [
            KernelShapes::Disk,
            KernelShapes::Rectangle,
            KernelShapes::Cross,
        ] {
            assert_eq!(rows(&Kernel::new(shape, 0, 30)), vec!["#"; 61], "{shape:?}");
            assert_eq!(
                rows(&Kernel::new(shape, 30, 0)),
                ["#".repeat(61)],
                "{shape:?}"
            );
        }
    }

    #[test]
    fn a_radius_of_zero_is_the_centre_pixel_alone() {
        for shape in ALL_SHAPES {
            let kernel = radius(shape, 0);
            assert!(kernel.is_single_pixel(), "{shape:?}");
            assert_eq!(rows(&kernel), ["#"], "{shape:?}");
        }
    }

    #[test]
    fn every_kernel_is_symmetric_and_its_rectangles_narrow_outwards() {
        for shape in ALL_SHAPES {
            for hw in 0..=12 {
                for hh in 0..=12 {
                    let kernel = Kernel::new(shape, hw, hh);
                    let (rx, ry) = (kernel.half_width() as isize, kernel.half_height() as isize);
                    let case = format!("{shape:?} {hw}x{hh}");
                    assert!(kernel.contains(0, 0), "{case}");
                    for dy in -ry - 1..=ry + 1 {
                        for dx in -rx - 1..=rx + 1 {
                            let inside = kernel.contains(dx, dy);
                            assert_eq!(inside, kernel.contains(-dx, -dy), "{case}");
                            if kernel.diagonal().is_none() {
                                assert_eq!(inside, kernel.contains(-dx, dy), "{case}");
                                assert_eq!(inside, kernel.contains(dx, -dy), "{case}");
                            }
                            if dx.abs() > rx || dy.abs() > ry {
                                assert!(!inside, "{case} ({dx}, {dy})");
                            }
                        }
                    }
                    // The kernel reaches its extent.
                    assert!((-rx..=rx).any(|dx| kernel.contains(dx, ry)), "{case}");
                    assert!((-ry..=ry).any(|dy| kernel.contains(rx, dy)), "{case}");
                    let rects = kernel.rects();
                    if kernel.diagonal().is_none() {
                        assert_eq!(rects.last().unwrap().half_height, kernel.half_height());
                        assert_eq!(rects[0].half_width, kernel.half_width(), "{case}");
                    }
                    for pair in rects.windows(2) {
                        assert!(pair[0].half_width > pair[1].half_width, "{case}");
                        assert!(pair[0].half_height < pair[1].half_height, "{case}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_ellipse_is_every_pixel_inside_it() {
        for rx in 0..=20usize {
            for ry in 0..=20usize {
                let kernel = Kernel::new(KernelShapes::Ellipse, rx, ry);
                for dy in -(ry as isize)..=ry as isize {
                    for dx in -(rx as isize)..=rx as isize {
                        let inside = match (rx, ry) {
                            (0, _) => dx == 0,
                            (_, 0) => dy == 0,
                            _ => {
                                let (x, y) = (dx as f64 / rx as f64, dy as f64 / ry as f64);
                                x * x + y * y <= 1.0 + 1e-12
                            }
                        };
                        assert_eq!(kernel.contains(dx, dy), inside, "{rx}x{ry} ({dx}, {dy})");
                    }
                }
            }
        }
    }

    #[test]
    fn diamond_octagon_and_star_follow_their_definition() {
        for r in 0..=30usize {
            let turned = turned_reach(r) as isize;
            let diamond = radius(KernelShapes::Diamond, r);
            let octagon = radius(KernelShapes::Octagon, r);
            let star = radius(KernelShapes::Star, r);
            let r = r as isize;
            let reach = r.max(turned) + 1;
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let in_square = dx.abs() <= r && dy.abs() <= r;
                    let in_turned = dx.abs() + dy.abs() <= turned;
                    assert_eq!(
                        diamond.contains(dx, dy),
                        dx.abs() + dy.abs() <= r,
                        "diamond {r}"
                    );
                    assert_eq!(
                        octagon.contains(dx, dy),
                        in_square && in_turned,
                        "octagon {r}"
                    );
                    assert_eq!(star.contains(dx, dy), in_square || in_turned, "star {r}");
                }
            }
        }
    }
}
