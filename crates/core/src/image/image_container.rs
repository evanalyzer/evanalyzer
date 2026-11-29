//! # image_container
//!
//! An image with where it lies in the source (`ManagedImage`: pixels plus
//! tile offset, plane and dimensionality) and which pixel type it has
//! (`ImageContainer`, with `ImageTypeMarker` to create and unwrap the
//! variants generically).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ImageDimensionality;
use crate::ImagePlane;
use crate::image::Point2d;
use evanalyzer_cfg::core_types::InternalErrors;
use kornia_image::Image;
use kornia_image::ImageSize;
use std::ops::Deref;
use std::ops::DerefMut;

pub struct F32Gray;
pub struct F32Rgb;

pub trait ImageTypeMarker: 'static {
    type ImageRef: 'static;

    // Allows us to create the image without knowing the concrete type inside the function
    fn create_image(
        size: kornia_image::ImageSize,
        tile_offset: Point2d,
        plane: ImagePlane,
    ) -> Result<Self::ImageRef, InternalErrors>;

    fn create_container(
        size: kornia_image::ImageSize,
        tile_offset: Point2d,
        plane: ImagePlane,
    ) -> Result<ImageContainer, InternalErrors>;

    // Helper to check if a container variant matches this marker
    fn matches_container(container: &ImageContainer) -> bool;

    // The "Magic" piece: converts the concrete image back into the Enum
    fn wrap(image: Self::ImageRef) -> ImageContainer;

    // Safe retrieval
    fn get_ref(container: &ImageContainer) -> Option<&Self::ImageRef>;

    // Safe retrieval
    fn get_ref_mut(container: &mut ImageContainer) -> Option<&mut Self::ImageRef>;
}

impl ImageTypeMarker for F32Gray {
    type ImageRef = ManagedImage<f32, 1>;

    fn create_image(
        size: kornia_image::ImageSize,
        tile_offset: Point2d,
        plane: ImagePlane,
    ) -> Result<Self::ImageRef, InternalErrors> {
        Ok(ManagedImage {
            data: Image::<f32, 1>::new(size, vec![0f32; size.width * size.height])
                .map_err(|e| InternalErrors::Generic(e.to_string()))?,
            tile_offset,
            plane: Some(plane),
            dimensionality: ImageDimensionality::Planar,
        })
    }

    fn create_container(
        size: kornia_image::ImageSize,
        tile_offset: Point2d,
        plane: ImagePlane,
    ) -> Result<ImageContainer, InternalErrors> {
        let img = Image::<f32, 1>::new(size, vec![0f32; size.width * size.height])
            .map_err(InternalErrors::from_kornia)?;
        Ok(ImageContainer::F32Gray(ManagedImage {
            data: img,
            tile_offset,
            plane: Some(plane),
            dimensionality: ImageDimensionality::Planar,
        }))
    }

    fn matches_container(container: &ImageContainer) -> bool {
        matches!(container, ImageContainer::F32Gray(_))
    }

    fn wrap(image: Self::ImageRef) -> ImageContainer {
        ImageContainer::F32Gray(image)
    }

    fn get_ref(container: &ImageContainer) -> Option<&Self::ImageRef> {
        if let ImageContainer::F32Gray(img) = container {
            Some(img)
        } else {
            None
        }
    }

    fn get_ref_mut(container: &mut ImageContainer) -> Option<&mut Self::ImageRef> {
        if let ImageContainer::F32Gray(img) = container {
            Some(img)
        } else {
            None
        }
    }
}

impl ImageTypeMarker for F32Rgb {
    type ImageRef = ManagedImage<f32, 3>;

    fn create_image(
        size: kornia_image::ImageSize,
        tile_offset: Point2d,
        plane: ImagePlane,
    ) -> Result<Self::ImageRef, InternalErrors> {
        Ok(ManagedImage {
            data: Image::<f32, 3>::new(size, vec![0f32; size.width * size.height * 3])
                .map_err(|e| InternalErrors::Generic(e.to_string()))?,
            tile_offset,
            plane: Some(plane),
            dimensionality: ImageDimensionality::Planar,
        })
    }

    fn create_container(
        size: kornia_image::ImageSize,
        tile_offset: Point2d,
        plane: ImagePlane,
    ) -> Result<ImageContainer, InternalErrors> {
        let img = Image::<f32, 3>::new(size, vec![0f32; size.width * size.height * 3])
            .map_err(InternalErrors::from_kornia)?;
        Ok(ImageContainer::F32Rgb(ManagedImage {
            data: img,
            tile_offset,
            plane: Some(plane),
            dimensionality: ImageDimensionality::Planar,
        }))
    }

    fn matches_container(container: &ImageContainer) -> bool {
        matches!(container, ImageContainer::F32Rgb(_))
    }

    fn wrap(image: Self::ImageRef) -> ImageContainer {
        ImageContainer::F32Rgb(image)
    }

    fn get_ref(container: &ImageContainer) -> Option<&Self::ImageRef> {
        if let ImageContainer::F32Rgb(img) = container {
            Some(img)
        } else {
            None
        }
    }

    fn get_ref_mut(container: &mut ImageContainer) -> Option<&mut Self::ImageRef> {
        if let ImageContainer::F32Rgb(img) = container {
            Some(img)
        } else {
            None
        }
    }
}

#[derive(Clone)]
pub struct ManagedImage<T, const C: usize> {
    pub data: Image<T, C>,
    /// The x/y offset from the top left of the tile which was loaded
    pub tile_offset: Point2d,
    /// Image plane info this image was extracted from - of a volume, its
    /// first plane.
    pub plane: Option<ImagePlane>,
    /// One plane or a volume. A volume's planes lie one below the other in
    /// `data` (z-major): `data` is `depth` planes high.
    pub dimensionality: ImageDimensionality,
    ///// The size of the original image (not the tile)
    //pub full_image_size: ImageSize,
    ///// Image bit depth: 8, 16, 32
    //pub nr_bits: u8,
    //// Sizes of the image pixels in nm
    //pub pixel_sizes: PixelSizes,
}

impl<T, const C: usize> Deref for ManagedImage<T, C> {
    type Target = Image<T, C>;

    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

impl<T, const C: usize> DerefMut for ManagedImage<T, C> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.data
    }
}

#[derive(Clone)]
pub enum ImageContainer {
    F32Gray(ManagedImage<f32, 1>),
    F32Rgb(ManagedImage<f32, 3>),
    U32(ManagedImage<u32, 1>),
}

impl std::fmt::Debug for ImageContainer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::F32Gray(img) => f
                .debug_struct("F32Gray")
                .field("width", &img.width())
                .field("height", &img.height())
                .field("channels", &1)
                .finish(),
            Self::F32Rgb(img) => f
                .debug_struct("F32Rgb")
                .field("width", &img.width())
                .field("height", &img.height())
                .field("channels", &3)
                .finish(),
            Self::U32(img) => f
                .debug_struct("U32")
                .field("width", &img.width())
                .field("height", &img.height())
                .field("channels", &1)
                .finish(),
        }
    }
}

impl ImageContainer {
    pub fn clone_empty(&self) -> Self {
        match self {
            ImageContainer::F32Gray(img) => {
                let new_img = kornia_image::Image::from_size_val(img.size(), 0.0)
                    .expect("Failed to allocate scratch buffer");
                ImageContainer::F32Gray(ManagedImage {
                    data: new_img,
                    tile_offset: img.tile_offset.clone(),
                    plane: img.plane.clone(),
                    dimensionality: img.dimensionality,
                })
            }
            ImageContainer::F32Rgb(img) => {
                let new_img = kornia_image::Image::from_size_val(img.size(), 0.0)
                    .expect("Failed to allocate scratch buffer");
                ImageContainer::F32Rgb(ManagedImage {
                    data: new_img,
                    tile_offset: img.tile_offset.clone(),
                    plane: img.plane.clone(),
                    dimensionality: img.dimensionality,
                })
            }
            ImageContainer::U32(img) => {
                let new_img = kornia_image::Image::from_size_val(img.size(), 0u32)
                    .expect("Failed to allocate scratch buffer");
                ImageContainer::U32(ManagedImage {
                    data: new_img,
                    tile_offset: img.tile_offset.clone(),
                    plane: img.plane.clone(),
                    dimensionality: img.dimensionality,
                })
            }
        }
    }

    /// Returns the dimensions of the underlying image.
    pub fn size(&self) -> ImageSize {
        match self {
            Self::F32Gray(img) => img.size(),
            Self::F32Rgb(img) => img.size(),
            Self::U32(img) => img.size(),
        }
    }

    pub fn nr_color_channels(&self) -> usize {
        match self {
            Self::F32Gray(_img) => 1,
            Self::F32Rgb(_img) => 3,
            Self::U32(_img) => 1,
        }
    }

    pub fn as_f32_slice(&self) -> Option<&[f32]> {
        match self {
            Self::F32Gray(img) => Some(img.as_slice()),
            Self::F32Rgb(img) => Some(img.as_slice()),
            Self::U32(_) => None,
        }
    }

    pub fn get_image_memory_usage(&self) -> usize {
        match self {
            Self::F32Gray(img) => img.size().height * img.size().width * 4,
            Self::F32Rgb(img) => img.size().height * img.size().width * 12,
            Self::U32(img) => img.size().height * img.size().width * 4,
        }
    }

    pub fn tile_offset(&self) -> Point2d {
        match self {
            Self::F32Gray(img) => img.tile_offset,
            Self::F32Rgb(img) => img.tile_offset,
            Self::U32(img) => img.tile_offset,
        }
    }

    pub fn plane(&self) -> Option<ImagePlane> {
        match self {
            Self::F32Gray(img) => img.plane,
            Self::F32Rgb(img) => img.plane,
            Self::U32(img) => img.plane,
        }
    }

    pub fn dimensionality(&self) -> ImageDimensionality {
        match self {
            Self::F32Gray(img) => img.dimensionality,
            Self::F32Rgb(img) => img.dimensionality,
            Self::U32(img) => img.dimensionality,
        }
    }
}

impl<T, const C: usize> ManagedImage<T, C> {
    /// The size of one plane - of a planar image its whole size.
    pub fn plane_size(&self) -> ImageSize {
        let size = self.data.size();
        ImageSize {
            width: size.width,
            height: size.height / self.dimensionality.depth() as usize,
        }
    }

    /// The samples of plane `z` (counted from the image's first plane).
    pub fn plane_slice(&self, z: usize) -> &[T] {
        let plane = self.plane_size();
        let len = plane.width * plane.height * C;
        &self.data.as_slice()[z * len..(z + 1) * len]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_size() -> kornia_image::ImageSize {
        kornia_image::ImageSize {
            width: 4,
            height: 3,
        }
    }

    fn test_plane() -> ImagePlane {
        ImagePlane { z: 1, c: 2, t: 3 }
    }

    fn u32_container(size: kornia_image::ImageSize) -> ImageContainer {
        ImageContainer::U32(ManagedImage {
            data: Image::<u32, 1>::new(size, vec![0u32; size.width * size.height]).unwrap(),
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        })
    }

    #[test]
    fn f32_gray_create_image_produces_zeroed_data_with_correct_size() {
        let size = test_size();
        let offset = Point2d { x: 7, y: 9 };
        let image = F32Gray::create_image(size, offset, test_plane()).unwrap();

        assert_eq!(image.data.size().width, size.width);
        assert_eq!(image.data.size().height, size.height);
        assert_eq!(image.tile_offset, offset);
        assert_eq!(image.plane, Some(test_plane()));
        assert!(image.data.as_slice().iter().all(|&v| v == 0.0));
    }

    #[test]
    fn f32_gray_create_container_wraps_in_f32_gray_variant() {
        let size = test_size();
        let container =
            F32Gray::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();

        assert!(matches!(container, ImageContainer::F32Gray(_)));
        assert_eq!(container.size().width, size.width);
        assert_eq!(container.size().height, size.height);
        assert_eq!(container.nr_color_channels(), 1);
    }

    #[test]
    fn f32_gray_matches_container_is_true_only_for_f32_gray_variant() {
        let size = test_size();
        let gray = F32Gray::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();
        let rgb = F32Rgb::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();
        let u32c = u32_container(size);

        assert!(F32Gray::matches_container(&gray));
        assert!(!F32Gray::matches_container(&rgb));
        assert!(!F32Gray::matches_container(&u32c));
    }

    #[test]
    fn f32_gray_wrap_produces_f32_gray_variant_preserving_data() {
        let size = test_size();
        let offset = Point2d { x: 2, y: 3 };
        let image = F32Gray::create_image(size, offset, test_plane()).unwrap();

        let wrapped = F32Gray::wrap(image);

        match wrapped {
            ImageContainer::F32Gray(img) => {
                assert_eq!(img.tile_offset, offset);
                assert_eq!(img.plane, Some(test_plane()));
            }
            other => panic!("expected F32Gray, got {other:?}"),
        }
    }

    #[test]
    fn f32_gray_get_ref_returns_some_for_matching_variant_and_none_otherwise() {
        let size = test_size();
        let gray = F32Gray::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();
        let rgb = F32Rgb::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();
        let u32c = u32_container(size);

        assert!(F32Gray::get_ref(&gray).is_some());
        assert!(F32Gray::get_ref(&rgb).is_none());
        assert!(F32Gray::get_ref(&u32c).is_none());
    }

    #[test]
    fn f32_gray_get_ref_mut_allows_mutation_of_matching_variant() {
        let size = test_size();
        let mut gray =
            F32Gray::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();

        {
            let img_mut = F32Gray::get_ref_mut(&mut gray).expect("should be F32Gray");
            img_mut.data.as_slice_mut()[0] = 42.0;
        }

        match &gray {
            ImageContainer::F32Gray(img) => assert_eq!(img.as_slice()[0], 42.0),
            other => panic!("expected F32Gray, got {other:?}"),
        }
    }

    #[test]
    fn f32_gray_get_ref_mut_returns_none_for_non_matching_variant() {
        let size = test_size();
        let mut rgb = F32Rgb::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();
        let mut u32c = u32_container(size);

        assert!(F32Gray::get_ref_mut(&mut rgb).is_none());
        assert!(F32Gray::get_ref_mut(&mut u32c).is_none());
    }

    #[test]
    fn f32_rgb_create_image_produces_zeroed_data_with_correct_size() {
        let size = test_size();
        let offset = Point2d { x: 5, y: 6 };
        let image = F32Rgb::create_image(size, offset, test_plane()).unwrap();

        assert_eq!(image.data.size().width, size.width);
        assert_eq!(image.data.size().height, size.height);
        assert_eq!(image.tile_offset, offset);
        assert_eq!(image.plane, Some(test_plane()));
        assert!(image.data.as_slice().iter().all(|&v| v == 0.0));
    }

    #[test]
    fn f32_rgb_create_container_wraps_in_f32_rgb_variant() {
        let size = test_size();
        let container =
            F32Rgb::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();

        assert!(matches!(container, ImageContainer::F32Rgb(_)));
        assert_eq!(container.size().width, size.width);
        assert_eq!(container.size().height, size.height);
        assert_eq!(container.nr_color_channels(), 3);
    }

    #[test]
    fn f32_rgb_matches_container_is_true_only_for_f32_rgb_variant() {
        let size = test_size();
        let gray = F32Gray::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();
        let rgb = F32Rgb::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();
        let u32c = u32_container(size);

        assert!(F32Rgb::matches_container(&rgb));
        assert!(!F32Rgb::matches_container(&gray));
        assert!(!F32Rgb::matches_container(&u32c));
    }

    #[test]
    fn f32_rgb_wrap_produces_f32_rgb_variant_preserving_data() {
        let size = test_size();
        let offset = Point2d { x: 8, y: 1 };
        let image = F32Rgb::create_image(size, offset, test_plane()).unwrap();

        let wrapped = F32Rgb::wrap(image);

        match wrapped {
            ImageContainer::F32Rgb(img) => {
                assert_eq!(img.tile_offset, offset);
                assert_eq!(img.plane, Some(test_plane()));
            }
            other => panic!("expected F32Rgb, got {other:?}"),
        }
    }

    #[test]
    fn f32_rgb_get_ref_returns_some_for_matching_variant_and_none_otherwise() {
        let size = test_size();
        let gray = F32Gray::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();
        let rgb = F32Rgb::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();
        let u32c = u32_container(size);

        assert!(F32Rgb::get_ref(&rgb).is_some());
        assert!(F32Rgb::get_ref(&gray).is_none());
        assert!(F32Rgb::get_ref(&u32c).is_none());
    }

    #[test]
    fn f32_rgb_get_ref_mut_allows_mutation_of_matching_variant() {
        let size = test_size();
        let mut rgb = F32Rgb::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();

        {
            let img_mut = F32Rgb::get_ref_mut(&mut rgb).expect("should be F32Rgb");
            img_mut.data.as_slice_mut()[0] = 99.0;
        }

        match &rgb {
            ImageContainer::F32Rgb(img) => assert_eq!(img.as_slice()[0], 99.0),
            other => panic!("expected F32Rgb, got {other:?}"),
        }
    }

    #[test]
    fn f32_rgb_get_ref_mut_returns_none_for_non_matching_variant() {
        let size = test_size();
        let mut gray =
            F32Gray::create_container(size, Point2d { x: 0, y: 0 }, test_plane()).unwrap();
        let mut u32c = u32_container(size);

        assert!(F32Rgb::get_ref_mut(&mut gray).is_none());
        assert!(F32Rgb::get_ref_mut(&mut u32c).is_none());
    }
}
