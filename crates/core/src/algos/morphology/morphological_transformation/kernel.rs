//! # kernel
//!
//! The structuring elements (box, cross, ellipse) of Morphological
//! Transformation, each stored as a union of centred rectangles - the form
//! the line passes of [`fold`](super::fold) work on.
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

/// A structuring element of an odd size, centred on its middle pixel.
///
/// Every shape here is symmetric and gets narrower (never wider) away from
/// its centre row, so it is the union of a few centred rectangles: a box is
/// one, a cross two (its row and its column), a disk one per distinct chord
/// length. The minimum/maximum over a rectangle splits into a pass along the
/// columns and one along the rows, and the result over the kernel is the
/// minimum/maximum of the rectangles' results - no scan of the kernel's
/// pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kernel {
    radius: usize,
    /// Widest first: `half_width` strictly decreasing, `half_height`
    /// strictly increasing, the last one reaching `radius` in height.
    rects: Vec<Rect>,
}

impl Kernel {
    /// The kernel of `shape` with the diameter `size` (odd; the command
    /// rejects even sizes - an even one is treated as `size - 1` here).
    pub fn new(shape: KernelShapes, size: usize) -> Self {
        let radius = size.saturating_sub(1) / 2;
        let rects = match shape {
            _ if radius == 0 => vec![Rect {
                half_width: 0,
                half_height: 0,
            }],
            KernelShapes::Box => vec![Rect {
                half_width: radius,
                half_height: radius,
            }],
            KernelShapes::Cross => vec![
                Rect {
                    half_width: radius,
                    half_height: 0,
                },
                Rect {
                    half_width: 0,
                    half_height: radius,
                },
            ],
            KernelShapes::Ellipse => disk_rects(radius),
        };
        Self { radius, rects }
    }

    /// How far the kernel reaches from its centre pixel (`size / 2`).
    pub fn radius(&self) -> usize {
        self.radius
    }

    pub(super) fn rects(&self) -> &[Rect] {
        &self.rects
    }

    /// Whether the kernel holds the pixel `(dx, dy)` from its centre.
    #[cfg(test)]
    pub(super) fn contains(&self, dx: isize, dy: isize) -> bool {
        self.rects
            .iter()
            .any(|r| dx.unsigned_abs() <= r.half_width && dy.unsigned_abs() <= r.half_height)
    }
}

/// The disk of the diameter `2 * radius + 1`: every pixel whose centre is at
/// most half the diameter from the kernel's centre pixel,
/// `dx² + dy² <= (size / 2)²` - in whole numbers `4 (dx² + dy²) <= size²`.
///
/// Row `dy` is the chord `|dx| <= chord(dy)`; rows of one chord length form
/// a rectangle together with all rows nearer to the centre (their chords are
/// at least as long).
fn disk_rects(radius: usize) -> Vec<Rect> {
    let size = 2 * radius + 1;
    let chord = |dy: usize| {
        let mut dx = 0;
        while 4 * ((dx + 1) * (dx + 1) + dy * dy) <= size * size {
            dx += 1;
        }
        dx
    };
    let mut rects = Vec::new();
    let mut half_width = chord(0);
    for dy in 1..=radius {
        let next = chord(dy);
        if next != half_width {
            rects.push(Rect {
                half_width,
                half_height: dy - 1,
            });
            half_width = next;
        }
    }
    rects.push(Rect {
        half_width,
        half_height: radius,
    });
    rects
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(kernel: &Kernel) -> Vec<String> {
        let r = kernel.radius() as isize;
        (-r..=r)
            .map(|dy| {
                (-r..=r)
                    .map(|dx| if kernel.contains(dx, dy) { '#' } else { '.' })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn box_cross_and_disk_have_the_expected_pixels() {
        assert_eq!(
            rows(&Kernel::new(KernelShapes::Box, 3)),
            ["###", "###", "###"]
        );
        assert_eq!(
            rows(&Kernel::new(KernelShapes::Cross, 5)),
            ["..#..", "..#..", "#####", "..#..", "..#.."]
        );
        // Size 3: the corners are 1.41 px from the centre, within 1.5.
        assert_eq!(
            rows(&Kernel::new(KernelShapes::Ellipse, 3)),
            ["###", "###", "###"]
        );
        assert_eq!(
            rows(&Kernel::new(KernelShapes::Ellipse, 5)),
            [".###.", "#####", "#####", "#####", ".###."]
        );
        assert_eq!(
            rows(&Kernel::new(KernelShapes::Ellipse, 7)),
            [
                "..###..", ".#####.", "#######", "#######", "#######", ".#####.", "..###.."
            ]
        );
    }

    #[test]
    fn a_size_of_one_is_the_centre_pixel_alone() {
        for shape in [
            KernelShapes::Box,
            KernelShapes::Cross,
            KernelShapes::Ellipse,
        ] {
            let kernel = Kernel::new(shape, 1);
            assert_eq!(kernel.radius(), 0);
            assert_eq!(rows(&kernel), ["#"]);
        }
    }

    #[test]
    fn every_kernel_is_symmetric_reaches_its_radius_and_narrows_outwards() {
        for shape in [
            KernelShapes::Box,
            KernelShapes::Cross,
            KernelShapes::Ellipse,
        ] {
            for size in (1..=101).step_by(2) {
                let kernel = Kernel::new(shape, size);
                let r = (size / 2) as isize;
                assert_eq!(kernel.radius(), size / 2);
                for dy in -r..=r {
                    for dx in -r..=r {
                        let inside = kernel.contains(dx, dy);
                        assert_eq!(inside, kernel.contains(-dx, dy), "{shape:?} {size}");
                        assert_eq!(inside, kernel.contains(dx, -dy), "{shape:?} {size}");
                        assert_eq!(inside, kernel.contains(dy, dx), "{shape:?} {size}");
                    }
                }
                assert!(kernel.contains(r, 0) && kernel.contains(0, r));
                assert!(!kernel.contains(r + 1, 0) && !kernel.contains(0, r + 1));
                // What the line passes rely on.
                let rects = kernel.rects();
                assert_eq!(rects.last().unwrap().half_height, size / 2);
                for pair in rects.windows(2) {
                    assert!(pair[0].half_width > pair[1].half_width, "{shape:?} {size}");
                    assert!(
                        pair[0].half_height < pair[1].half_height,
                        "{shape:?} {size}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_disk_is_every_pixel_within_half_the_diameter() {
        for size in (1..=101).step_by(2) {
            let kernel = Kernel::new(KernelShapes::Ellipse, size);
            let r = (size / 2) as isize;
            let limit = (size as f64 / 2.0).powi(2);
            for dy in -r..=r {
                for dx in -r..=r {
                    assert_eq!(
                        kernel.contains(dx, dy),
                        (dx * dx + dy * dy) as f64 <= limit,
                        "size {size} at ({dx}, {dy})"
                    );
                }
            }
        }
    }
}
