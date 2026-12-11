//! # Script step: image maths: tests
//!
//! Tests of image maths.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ImageDimensionality;
use crate::algos::script::functions::image_math::*;
use crate::image::ImageSize;
use crate::image::{Image, ImageContainer, ManagedImage};

fn gray(values: Vec<f32>) -> ImageContainer {
    ImageContainer::F32Gray(ManagedImage {
        data: Image::new(
            ImageSize {
                width: values.len(),
                height: 1,
            },
            values,
        )
        .unwrap(),
        tile_offset: Default::default(),
        plane: None,
        dimensionality: ImageDimensionality::Planar,
    })
}

fn values(image: &ImageContainer) -> Vec<f32> {
    match image {
        ImageContainer::F32Gray(i) => i.data.as_slice().to_vec(),
        ImageContainer::F32Rgb(i) => i.data.as_slice().to_vec(),
        ImageContainer::U32(_) => unreachable!(),
    }
}

#[test]
fn numbers_and_images_combine_value_by_value() {
    let a = gray(vec![1.0, 2.0, 3.0]);
    let b = gray(vec![10.0, 20.0, 30.0]);
    let sub = |x: f32, y: f32| x - y;
    assert_eq!(
        values(&combine(&a, Operand::Number(1.0), false, sub).unwrap()),
        [0.0, 1.0, 2.0]
    );
    // 1 - a
    assert_eq!(
        values(&combine(&a, Operand::Number(1.0), true, sub).unwrap()),
        [0.0, -1.0, -2.0]
    );
    assert_eq!(
        values(&combine(&b, Operand::Image(&a), false, sub).unwrap()),
        [9.0, 18.0, 27.0]
    );
    let gt = |x: f32, y: f32| f32::from(u8::from(x > y));
    assert_eq!(
        values(&combine(&a, Operand::Number(1.5), false, gt).unwrap()),
        [0.0, 1.0, 1.0]
    );
}

#[test]
fn what_doesnt_fit_is_refused() {
    let add = |x: f32, y: f32| x + y;
    let err = combine(
        &gray(vec![1.0]),
        Operand::Image(&gray(vec![1.0, 2.0])),
        false,
        add,
    )
    .unwrap_err();
    assert!(err.contains("differ in size"), "{err}");
    let labels = ImageContainer::U32(ManagedImage {
        data: Image::new(
            ImageSize {
                width: 1,
                height: 1,
            },
            vec![1],
        )
        .unwrap(),
        tile_offset: Default::default(),
        plane: None,
        dimensionality: ImageDimensionality::Planar,
    });
    let err = combine(&labels, Operand::Number(1.0), false, add).unwrap_err();
    assert!(err.contains("label images"), "{err}");
}
