//! # image_pixels
//!
//! The pixels of one image: `width × height` pixels of `C` channels in one
//! `Vec`, row by row, the channels of a pixel next to each other
//! (`R G B R G B …`) - sample `c` of pixel `(x, y)` at `(y · width + x) · C + c`.
//!
//! The only invariant is `data.len() == width · height · C`; the fields are
//! private so nothing can break it. Only [`Image::new`] can fail (on a
//! length that doesn't fit), everything else is infallible.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-29
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use evanalyzer_cfg::core_types::InternalErrors;
use rayon::prelude::*;

/// The size of an image in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ImageSize {
    pub width: usize,
    pub height: usize,
}

impl ImageSize {
    /// `width * height`.
    pub fn pixel_count(&self) -> usize {
        self.width * self.height
    }
}

/// `width × height` pixels of `C` channels, row-major, channels interleaved.
#[derive(Clone)]
pub struct Image<T, const C: usize> {
    size: ImageSize,
    data: Vec<T>,
}

impl<T, const C: usize> Image<T, C> {
    /// Wraps `data` (row-major, channels interleaved) without copying it.
    ///
    /// # Errors
    /// [`InternalErrors::ImageSize`] if `data` doesn't hold exactly
    /// `width · height · C` values.
    pub fn new(size: ImageSize, data: Vec<T>) -> Result<Self, InternalErrors> {
        let expected = size
            .width
            .checked_mul(size.height)
            .and_then(|n| n.checked_mul(C));
        if expected != Some(data.len()) {
            return Err(InternalErrors::ImageSize {
                width: size.width,
                height: size.height,
                channels: C,
                expected: expected.unwrap_or(usize::MAX),
                found: data.len(),
            });
        }
        Ok(Self { size, data })
    }

    /// An image of `size` with every sample `value`.
    pub fn filled(size: ImageSize, value: T) -> Self
    where
        T: Clone,
    {
        Self {
            size,
            data: vec![value; size.pixel_count() * C],
        }
    }

    /// An image of `size` with every sample `T::default()` (zero for the
    /// numbers) - for the number types memory the system hands out already
    /// zeroed, without writing it first.
    pub fn zeros(size: ImageSize) -> Self
    where
        T: Clone + Default,
    {
        Self::filled(size, T::default())
    }

    /// An image of `size` with each pixel computed by `f(x, y)`, row by row
    /// - one pass, no zeroed buffer first.
    pub fn from_fn(size: ImageSize, mut f: impl FnMut(usize, usize) -> [T; C]) -> Self {
        let mut data = Vec::with_capacity(size.pixel_count() * C);
        for y in 0..size.height {
            for x in 0..size.width {
                data.extend(f(x, y));
            }
        }
        Self { size, data }
    }

    /// The image with `f` applied to every sample (e.g. a type conversion),
    /// in one pass.
    pub fn map<U>(&self, f: impl FnMut(&T) -> U) -> Image<U, C> {
        Image {
            size: self.size,
            data: self.data.iter().map(f).collect(),
        }
    }

    pub fn size(&self) -> ImageSize {
        self.size
    }

    pub fn width(&self) -> usize {
        self.size.width
    }

    pub fn height(&self) -> usize {
        self.size.height
    }

    /// All samples, row-major, channels interleaved.
    pub fn as_slice(&self) -> &[T] {
        &self.data
    }

    /// All samples, row-major, channels interleaved.
    pub fn as_slice_mut(&mut self) -> &mut [T] {
        &mut self.data
    }

    /// The samples, without copying them.
    pub fn into_vec(self) -> Vec<T> {
        self.data
    }

    /// The pixels, each as its `C` channels - a view, no copy.
    pub fn pixels(&self) -> &[[T; C]] {
        self.data.as_chunks::<C>().0
    }

    /// The pixels, each as its `C` channels - a view, no copy.
    pub fn pixels_mut(&mut self) -> &mut [[T; C]] {
        self.data.as_chunks_mut::<C>().0
    }

    /// The channels of pixel `(x, y)`.
    ///
    /// # Panics
    /// If `(x, y)` lies outside the image.
    pub fn pixel(&self, x: usize, y: usize) -> &[T; C] {
        assert!(
            x < self.size.width && y < self.size.height,
            "pixel ({x}, {y}) outside the {}x{} image",
            self.size.width,
            self.size.height
        );
        &self.pixels()[y * self.size.width + x]
    }

    /// Channel `c` as a new one-channel image (copied).
    ///
    /// # Panics
    /// If `c >= C`.
    pub fn extract_channel(&self, c: usize) -> Image<T, 1>
    where
        T: Clone,
    {
        assert!(c < C, "channel {c} of a {C}-channel image");
        Image {
            size: self.size,
            data: self.pixels().iter().map(|p| p[c].clone()).collect(),
        }
    }

    /// The samples of one row (`width · C`).
    fn stride(&self) -> usize {
        self.size.width * C
    }

    /// The rows, top to bottom, each `width · C` samples. An image without
    /// samples has no rows.
    pub fn rows(&self) -> impl ExactSizeIterator<Item = &[T]> {
        self.data.chunks_exact(self.stride().max(1))
    }

    /// The rows, top to bottom, each `width · C` samples. An image without
    /// samples has no rows.
    pub fn rows_mut(&mut self) -> impl ExactSizeIterator<Item = &mut [T]> {
        let stride = self.stride().max(1);
        self.data.chunks_exact_mut(stride)
    }

    /// The rows for rayon, top to bottom (`.enumerate()` gives `y`). An
    /// image without samples has no rows.
    pub fn par_rows_mut(&mut self) -> impl IndexedParallelIterator<Item = &mut [T]>
    where
        T: Send,
    {
        let stride = self.stride().max(1);
        self.data.par_chunks_exact_mut(stride)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: usize, height: usize) -> ImageSize {
        ImageSize { width, height }
    }

    /// A 3×2 RGB image: pixel (x, y) is `[10y + x, 100 + 10y + x, 200 + 10y + x]`.
    fn rgb() -> Image<u32, 3> {
        Image::from_fn(size(3, 2), |x, y| {
            let v = (10 * y + x) as u32;
            [v, 100 + v, 200 + v]
        })
    }

    #[test]
    fn new_wraps_data_of_the_right_length() {
        let img = Image::<u8, 3>::new(size(2, 1), vec![1, 2, 3, 4, 5, 6]).unwrap();
        assert_eq!(img.size(), size(2, 1));
        assert_eq!(img.as_slice(), &[1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn new_rejects_a_wrong_length_with_the_numbers() {
        let err = Image::<f32, 3>::new(size(2, 2), vec![0.0; 11])
            .err()
            .unwrap();
        match err {
            InternalErrors::ImageSize {
                width,
                height,
                channels,
                expected,
                found,
            } => assert_eq!(
                (width, height, channels, expected, found),
                (2, 2, 3, 12, 11)
            ),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn new_rejects_a_size_whose_length_overflows() {
        let err = Image::<u8, 1>::new(size(usize::MAX, 2), Vec::new())
            .err()
            .unwrap();
        assert!(matches!(
            err,
            InternalErrors::ImageSize {
                expected: usize::MAX,
                ..
            }
        ));
    }

    #[test]
    fn new_accepts_an_empty_image() {
        let img = Image::<f32, 1>::new(size(0, 5), Vec::new()).unwrap();
        assert_eq!(img.size().pixel_count(), 0);
        assert_eq!(img.rows().len(), 0);
    }

    #[test]
    fn zeros_and_filled_hold_one_value_everywhere() {
        let z = Image::<f32, 3>::zeros(size(4, 3));
        assert_eq!(z.as_slice().len(), 36);
        assert!(z.as_slice().iter().all(|&v| v == 0.0));
        let f = Image::<u32, 1>::filled(size(2, 5), 7);
        assert_eq!(f.as_slice(), &[7; 10]);
    }

    #[test]
    fn from_fn_fills_row_by_row_with_interleaved_channels() {
        let img = rgb();
        assert_eq!(
            img.as_slice(),
            &[
                0, 100, 200, 1, 101, 201, 2, 102, 202, 10, 110, 210, 11, 111, 211, 12, 112, 212
            ]
        );
    }

    #[test]
    fn pixel_and_pixels_address_the_same_samples() {
        let img = rgb();
        assert_eq!(img.pixel(2, 1), &[12, 112, 212]);
        assert_eq!(img.pixels().len(), 6);
        assert_eq!(img.pixels()[4], [11, 111, 211]);
    }

    #[test]
    #[should_panic(expected = "outside")]
    fn pixel_outside_the_row_panics_instead_of_reading_the_next_row() {
        rgb().pixel(3, 0);
    }

    #[test]
    fn pixels_mut_writes_through() {
        let mut img = rgb();
        img.pixels_mut()[1] = [9, 9, 9];
        assert_eq!(img.pixel(1, 0), &[9, 9, 9]);
    }

    #[test]
    fn extract_channel_copies_one_channel() {
        let green = rgb().extract_channel(1);
        assert_eq!(green.size(), size(3, 2));
        assert_eq!(green.as_slice(), &[100, 101, 102, 110, 111, 112]);
    }

    #[test]
    #[should_panic(expected = "channel 3")]
    fn extract_channel_past_the_last_panics() {
        rgb().extract_channel(3);
    }

    #[test]
    fn map_converts_every_sample() {
        let img = rgb().map(|&v| v as f32 * 0.5);
        assert_eq!(img.size(), size(3, 2));
        assert_eq!(img.pixel(1, 1), &[5.5, 55.5, 105.5]);
    }

    #[test]
    fn rows_are_width_times_channels_long() {
        let mut img = rgb();
        let rows: Vec<&[u32]> = img.rows().collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1], &[10, 110, 210, 11, 111, 211, 12, 112, 212]);
        for (y, row) in img.rows_mut().enumerate() {
            row[0] = y as u32;
        }
        assert_eq!(img.pixel(0, 1), &[1, 110, 210]);
    }

    #[test]
    fn par_rows_mut_visits_every_row_once() {
        let mut img = Image::<u32, 1>::zeros(size(5, 64));
        img.par_rows_mut()
            .enumerate()
            .for_each(|(y, row)| row.fill(y as u32));
        for y in 0..64 {
            assert_eq!(img.pixel(4, y), &[y as u32]);
        }
    }

    #[test]
    fn into_vec_gives_the_buffer_back() {
        let data = vec![1.0f32, 2.0, 3.0, 4.0];
        let ptr = data.as_ptr();
        let back = Image::<f32, 2>::new(size(2, 1), data).unwrap().into_vec();
        assert_eq!(back.as_ptr(), ptr);
    }
}
