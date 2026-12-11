//! # Image maths
//!
//! `+ - * /` and comparisons on a script's images, pixel by pixel, with
//! another image of the same size and kind or with a number:
//!
//! ```python
//! diff = eva.channel(1) - eva.channel(0) * 0.5
//! mask = diff > 10          # 1 where true, 0 elsewhere
//! ```
//!
//! Grey and colour images (a colour image: every colour value), not label
//! images. The result is a new image of the left operand's kind; a
//! comparison gives 1.0 or 0.0 per value.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::image::{Image, ImageContainer, ManagedImage};

/// The other operand of an image operation.
#[derive(Clone, Copy)]
pub(crate) enum Operand<'a> {
    Image(&'a ImageContainer),
    Number(f32),
}

/// `image op other` per value with `f(left, right)` (`other op image` when
/// `reflected`).
///
/// # Errors
/// A label image, or images of different sizes or kinds.
pub(crate) fn combine(
    image: &ImageContainer,
    other: Operand<'_>,
    reflected: bool,
    f: impl Fn(f32, f32) -> f32,
) -> Result<ImageContainer, String> {
    let apply = |a: f32, b: f32| if reflected { f(b, a) } else { f(a, b) };
    match (image, other) {
        (ImageContainer::F32Gray(a), Operand::Number(n)) => {
            Ok(ImageContainer::F32Gray(map(a, |v| apply(v, n))?))
        }
        (ImageContainer::F32Rgb(a), Operand::Number(n)) => {
            Ok(ImageContainer::F32Rgb(map(a, |v| apply(v, n))?))
        }
        (ImageContainer::F32Gray(a), Operand::Image(ImageContainer::F32Gray(b))) => {
            Ok(ImageContainer::F32Gray(zip(a, b, apply)?))
        }
        (ImageContainer::F32Rgb(a), Operand::Image(ImageContainer::F32Rgb(b))) => {
            Ok(ImageContainer::F32Rgb(zip(a, b, apply)?))
        }
        (ImageContainer::U32(_), _) | (_, Operand::Image(ImageContainer::U32(_))) => {
            Err("label images can't be used in arithmetic - use a grey or colour image".into())
        }
        _ => Err("one image is grey, the other a colour image".into()),
    }
}

fn map<const C: usize>(
    a: &ManagedImage<f32, C>,
    f: impl Fn(f32) -> f32,
) -> Result<ManagedImage<f32, C>, String> {
    let data: Vec<f32> = a.data.as_slice().iter().map(|&v| f(v)).collect();
    like(a, data)
}

fn zip<const C: usize>(
    a: &ManagedImage<f32, C>,
    b: &ManagedImage<f32, C>,
    f: impl Fn(f32, f32) -> f32,
) -> Result<ManagedImage<f32, C>, String> {
    let (sa, sb) = (a.data.size(), b.data.size());
    if (sa.width, sa.height) != (sb.width, sb.height) {
        return Err(format!(
            "the images differ in size: {}x{} and {}x{}",
            sa.width, sa.height, sb.width, sb.height
        ));
    }
    let data: Vec<f32> = a
        .data
        .as_slice()
        .iter()
        .zip(b.data.as_slice())
        .map(|(&x, &y)| f(x, y))
        .collect();
    like(a, data)
}

/// `data` as an image like `a` (size, offset, plane).
fn like<const C: usize>(
    a: &ManagedImage<f32, C>,
    data: Vec<f32>,
) -> Result<ManagedImage<f32, C>, String> {
    Ok(ManagedImage {
        data: Image::new(a.data.size(), data).map_err(|e| e.to_string())?,
        tile_offset: a.tile_offset,
        plane: a.plane,
        dimensionality: a.dimensionality,
    })
}
