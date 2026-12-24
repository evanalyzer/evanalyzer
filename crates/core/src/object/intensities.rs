//! # intensities
//!
//! An object's intensities: per channel, sum / min / max / mean and how the
//! values spread (std, median, quartiles, MAD) over the pixels of its mask
//! that loaded image regions cover - one implementation for pipeline
//! objects ([`Object::measure_intensities`], on the pipeline's cached
//! tiles) and stored annotations ([`ObjectMetricSettings`], measured by the
//! app on regions it reads from their image).
//!
//! Each mask pixel is taken from the first region of a channel that covers
//! it; RGB counts as luminance ([`sample_channel_pixel`]). The mean is over
//! the covered pixels - a part of the mask no region covers is missing
//! data, not dark.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-19
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{Intensity, Object};
use crate::ImageContainer;
use crate::pipeline::pipeline_cache::{channel_pixel_slice, sample_channel_pixel};
use bitvec::field::BitField;
use bitvec::prelude::{BitVec, Lsb0};
use evanalyzer_cfg::core_types::ImageTile;
use evanalyzer_cfg::settings::object_settings::{IntensitySettings, ObjectMetricSettings};
use indexmap::IndexMap;

/// A loaded region of one channel: where it lies in the full image, its
/// samples (row-major, 3 per pixel for RGB).
#[derive(Debug, Clone, Copy)]
pub struct ChannelTile<'a> {
    pub channel: i32,
    pub tile: ImageTile,
    pub is_rgb: bool,
    pub samples: &'a [f32],
}

impl<'a> ChannelTile<'a> {
    /// Channel `channel`'s region `tile` with the samples of `image`; RGB
    /// as the image data is (as the pipeline decides it). `None` for a
    /// label image.
    pub fn from_container(
        channel: i32,
        tile: ImageTile,
        image: &'a ImageContainer,
    ) -> Option<Self> {
        let is_rgb = match image {
            ImageContainer::F32Gray(_) => false,
            ImageContainer::F32Rgb(_) => true,
            ImageContainer::U32(_) => return None,
        };
        Some(Self {
            channel,
            tile,
            is_rgb,
            samples: channel_pixel_slice(image)?,
        })
    }

    fn covers(&self, x: usize, y: usize) -> bool {
        x >= self.tile.offset_x
            && y >= self.tile.offset_y
            && x < self.tile.offset_x + self.tile.width
            && y < self.tile.offset_y + self.tile.height
    }
}

impl Intensity {
    /// Sets how `values` - the object's pixel values in this channel (put in
    /// order here) - spread, from its `avg_intensity`; NaN without values.
    pub fn set_spread(&mut self, values: &mut [f32]) {
        self.set_spread_to(Spread::of(values, self.avg_intensity));
    }

    /// [`Self::set_spread`] with the values' smallest and largest (as
    /// `f32::min`/`f32::max` over them give) already known.
    fn set_spread_in_range(&mut self, values: &mut [f32], min: f32, max: f32) {
        self.set_spread_to(Spread::of_in_range(values, self.avg_intensity, min, max));
    }

    fn set_spread_to(&mut self, spread: Option<Spread>) {
        let [std, median, lower, upper, mad] = spread.map_or([f64::NAN; 5], |s| {
            [s.std, s.median, s.lower_quartile, s.upper_quartile, s.mad]
        });
        self.std_intensity = std;
        self.median_intensity = median;
        self.lower_quartile_intensity = lower;
        self.upper_quartile_intensity = upper;
        self.mad_intensity = mad;
    }

    /// Whether the spread was measured (not a stored annotation's).
    pub fn has_spread(&self) -> bool {
        !self.median_intensity.is_nan()
    }

    /// As stored with an annotation (the spread none where NaN).
    pub fn to_settings(&self) -> IntensitySettings {
        let stored = |v: f64| v.is_finite().then_some(v);
        IntensitySettings {
            sum_intensity: self.sum_intensity,
            min_intensity: self.min_intensity,
            max_intensity: self.max_intensity,
            avg_intensity: self.avg_intensity,
            std_intensity: stored(self.std_intensity),
            median_intensity: stored(self.median_intensity),
            lower_quartile_intensity: stored(self.lower_quartile_intensity),
            upper_quartile_intensity: stored(self.upper_quartile_intensity),
            mad_intensity: stored(self.mad_intensity),
        }
    }

    /// From an annotation's stored intensities (the spread NaN where none).
    pub fn from_settings(s: &IntensitySettings) -> Self {
        let read = |v: Option<f64>| v.unwrap_or(f64::NAN);
        Self {
            sum_intensity: s.sum_intensity,
            min_intensity: s.min_intensity,
            max_intensity: s.max_intensity,
            avg_intensity: s.avg_intensity,
            std_intensity: read(s.std_intensity),
            median_intensity: read(s.median_intensity),
            lower_quartile_intensity: read(s.lower_quartile_intensity),
            upper_quartile_intensity: read(s.upper_quartile_intensity),
            mad_intensity: read(s.mad_intensity),
        }
    }
}

/// How pixel values spread - computed by [`Spread::of`], kept in
/// [`Intensity`]'s fields.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Spread {
    pub std: f64,
    pub median: f64,
    pub lower_quartile: f64,
    pub upper_quartile: f64,
    pub mad: f64,
}

impl Spread {
    /// The spread of `values` (put in order here), whose mean is `mean` -
    /// `None` without values. Uses the conventions of the established
    /// object-intensity statistics, so results stay comparable to them:
    /// the population standard deviation; quartiles and median at position
    /// n·f of the sorted values, between the two values around it (the
    /// value there alone at the top end - not numpy's (n-1)·f); the MAD the
    /// same way at n/2 of the distances from the median.
    pub fn of(values: &mut [f32], mean: f64) -> Option<Self> {
        let (min, max) = range(values);
        Self::of_in_range(values, mean, min, max)
    }

    /// [`Self::of`] with `min` and `max` of `values` known ([`range`]'s:
    /// NaN skipped; which zero of ±0 doesn't matter, only compared).
    pub(crate) fn of_in_range(values: &mut [f32], mean: f64, min: f32, max: f32) -> Option<Self> {
        if values.is_empty() {
            return None;
        }
        let n = values.len() as f64;
        let variance = |values: &[f32]| {
            values
                .iter()
                .map(|v| (*v as f64 - mean).powi(2))
                .sum::<f64>()
                / n
        };
        if values.len() > SORT_UP_TO
            && let Some(spread) = Self::from_histogram(values, mean, min, max)
        {
            return Some(spread);
        }
        // Sorted (in place), then read: a comparison sort for few values, a
        // radix sort for more (half the time of selecting the four values
        // each, the same numbers). The variance over the values as they
        // came (the level sort adds it up while it reads them).
        let variance = if values.len() <= COMPARISON_SORT_UP_TO {
            let variance = variance(values);
            values.sort_unstable_by(f32::total_cmp);
            variance
        } else {
            match level_sort(values, min, max, mean) {
                LevelSort::Sorted(squares) => squares / n,
                LevelSort::Unsorted(squares) => {
                    radix_sort(values);
                    squares / n
                }
                LevelSort::NotLevels => {
                    let variance = variance(values);
                    radix_sort(values);
                    variance
                }
            }
        };
        let sorted = &*values;
        let n = sorted.len();
        let median = quantile(n, 0.5, |i| sorted[i] as f64);
        // NaN and infinities sort to the ends: with them the distances are
        // put in order as `total_cmp` orders them (as before, not walked).
        let finite = sorted[0].is_finite() && sorted[n - 1].is_finite();
        let mad = if finite {
            median_distance_searched(sorted, median)
        } else if values.len() > SORT_UP_TO {
            let mut distances: Vec<f64> =
                sorted.iter().map(|v| (*v as f64 - median).abs()).collect();
            selected_quantile(&mut distances, 0.5, f64::total_cmp, |v| *v)
        } else {
            median_distance(sorted, median)
        };
        Some(Self {
            std: variance.sqrt(),
            median,
            lower_quartile: quantile(n, 0.25, |i| sorted[i] as f64),
            upper_quartile: quantile(n, 0.75, |i| sorted[i] as f64),
            mad,
        })
    }
}

/// Up to this many values a comparison sort is faster than [`radix_sort`].
const COMPARISON_SORT_UP_TO: usize = 256;

/// The smallest and largest of `values` (NaN skipped; `f32::MAX`,
/// `f32::MIN` without others).
fn range(values: &[f32]) -> (f32, f32) {
    values
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)))
}

/// What [`level_sort`] did - with the sum of the squared distances from
/// the mean, in the values' order as they came, when it read them all.
#[derive(Debug, Clone, Copy, PartialEq)]
enum LevelSort {
    Sorted(f64),
    /// Reordered, not sorted.
    Unsorted(f64),
    /// Not gray levels: `values` untouched.
    NotLevels,
}

/// Sorts `values` in [`f32::total_cmp`] order if they are gray levels -
/// 0..=65535, or 8/16-bit values scaled to 0..1 (65535 = 255 · 257) - by
/// their 16-bit level: two radix passes instead of [`radix_sort`]'s four.
/// Not sorted when they aren't: a value outside the levels (`min`, `max`:
/// [`range`]'s), or two values of one level (a float image, -0.0 and 0.0,
/// NaN) - checked on the result, which is then in order exactly when it is
/// the sorted one. Adds up the squared distances from `mean` on the way.
fn level_sort(values: &mut [f32], min: f32, max: f32, mean: f64) -> LevelSort {
    if !(min >= 0.0 && max <= 65535.0) {
        return LevelSort::NotLevels;
    }
    let levels: f32 = if max <= 1.0 { 65535.0 } else { 1.0 };
    let n = values.len();
    // Each value's level above its bits: the level computed once, the
    // passes move both.
    let mut packed: Vec<u64> = Vec::with_capacity(n);
    let mut counts = [[0u32; 256]; 2];
    // As `Iterator::sum` adds (from -0.0, in order).
    let mut squares = -0.0f64;
    for v in values.iter() {
        let x = *v * levels;
        // Rounded (no negative values here, NaN gives 0: the check finds it).
        let k = (x + 0.5) as u32 & 0xffff;
        // Far from a level: a float image - given up at once, not after
        // sorting (the check at the end decides, this only saves time).
        if (x - k as f32).abs() > 0.01 {
            return LevelSort::NotLevels;
        }
        squares += (*v as f64 - mean).powi(2);
        counts[0][(k & 0xff) as usize] += 1;
        counts[1][(k >> 8) as usize] += 1;
        packed.push(u64::from(k) << 32 | u64::from(v.to_bits()));
    }
    let mut scratch = vec![0u64; n];
    let (mut from, mut to) = (&mut packed[..], &mut scratch[..]);
    for (byte, count) in counts.iter().enumerate() {
        if count.iter().any(|c| *c as usize == n) {
            continue;
        }
        let mut next = [0u32; 256];
        let mut start = 0;
        for (next, c) in next.iter_mut().zip(count) {
            *next = start;
            start += c;
        }
        let shift = 32 + 8 * byte;
        for p in from.iter() {
            let bin = (*p >> shift & 0xff) as usize;
            to[next[bin] as usize] = *p;
            next[bin] += 1;
        }
        std::mem::swap(&mut from, &mut to);
    }
    // Back, checked on the way.
    let mut sorted = true;
    let Some(first) = from.first() else {
        return LevelSort::Sorted(squares);
    };
    let mut previous = f32::from_bits(*first as u32);
    for (v, p) in values.iter_mut().zip(from.iter()) {
        let value = f32::from_bits(*p as u32);
        sorted &= previous.total_cmp(&value) != std::cmp::Ordering::Greater;
        previous = value;
        *v = value;
    }
    if sorted {
        LevelSort::Sorted(squares)
    } else {
        LevelSort::Unsorted(squares)
    }
}

/// Sorts `values` in [`f32::total_cmp`] order: least significant byte first,
/// on keys that order as unsigned integers the way `total_cmp` orders the
/// floats (sign flipped, negatives' bits inverted) - linear time, 4 bytes
/// per value of scratch. The keys live in `values` itself (as bits) while
/// it sorts; a byte all keys share is skipped.
fn radix_sort(values: &mut [f32]) {
    let key = |v: f32| {
        let bits = v.to_bits();
        if bits >> 31 == 1 {
            !bits
        } else {
            bits | 1 << 31
        }
    };
    let n = values.len();
    let mut counts = [[0u32; 256]; 4];
    for v in values.iter_mut() {
        let k = key(*v);
        for (byte, count) in counts.iter_mut().enumerate() {
            count[(k >> (8 * byte) & 0xff) as usize] += 1;
        }
        *v = f32::from_bits(k);
    }
    let mut scratch = vec![0f32; n];
    let (mut from, mut to) = (&mut *values, &mut scratch[..]);
    let mut in_scratch = false;
    for (byte, count) in counts.iter().enumerate() {
        if count.iter().any(|c| *c as usize == n) {
            continue;
        }
        let mut next = [0u32; 256];
        let mut start = 0;
        for (next, c) in next.iter_mut().zip(count) {
            *next = start;
            start += c;
        }
        for v in from.iter() {
            let bin = (v.to_bits() >> (8 * byte) & 0xff) as usize;
            to[next[bin] as usize] = *v;
            next[bin] += 1;
        }
        std::mem::swap(&mut from, &mut to);
        in_scratch = !in_scratch;
    }
    // Back from the keys - into `values`, wherever the last pass left them
    // (copies keep a float's bits, NaN-looking keys included).
    let unkey = |k: u32| f32::from_bits(if k >> 31 == 1 { k & !(1 << 31) } else { !k });
    if in_scratch {
        for (v, k) in values.iter_mut().zip(&scratch) {
            *v = unkey(k.to_bits());
        }
    } else {
        for v in values.iter_mut() {
            *v = unkey(v.to_bits());
        }
    }
}

impl Spread {
    /// The order statistics from a histogram of `values` - one level per
    /// gray value (raw 8/16-bit values), or 65535 levels over 0..1 (exact
    /// for 8- and 16-bit images scaled to 0..1: 65535 = 255 · 257) - one pass
    /// over the pixels instead of several, for big objects. `None` (the
    /// caller selects instead) when the values span more levels than pays
    /// off, or two different values fall into one level (a float image):
    /// each level keeps the exact value it holds, so the numbers are the
    /// same as by sorting.
    /// `min`, `max`: [`range`]'s of `values`.
    fn from_histogram(values: &[f32], mean: f64, min: f32, max: f32) -> Option<Self> {
        if !(min.is_finite() && max.is_finite()) || min < 0.0 {
            return None;
        }
        let levels: f32 = if max <= 1.0 { 65535.0 } else { 1.0 };
        // Rounded (values aren't negative here); `round` is a slow call.
        let level = |v: f32| (v * levels + 0.5) as usize;
        let first = level(min);
        let bins = level(max) - first + 1;
        // Zeroing and scanning the bins must cost less than selecting.
        if bins > values.len() * 4 {
            return None;
        }
        let mut count = vec![0u32; bins];
        let mut value = vec![0f32; bins];
        for v in values {
            // `min`/`max` skip NaN, its level would lie before the first:
            // NaN isn't a gray value (the caller sorts).
            if v.is_nan() {
                return None;
            }
            let b = level(*v) - first;
            if count[b] == 0 {
                value[b] = *v;
            } else if value[b] != *v {
                return None;
            }
            count[b] += 1;
        }
        Some(Self::from_counts(
            &count,
            |b| value[b] as f64,
            values.len(),
            mean,
        ))
    }

    /// The spread of `n` values given as how many fall on each level
    /// (`count`, in order) and the value of each level (`value`).
    fn from_counts(count: &[u32], value: impl Fn(usize) -> f64, n: usize, mean: f64) -> Self {
        let bins = count.len();
        // Over the levels (the same sum as over the pixels, in another order).
        let variance = count
            .iter()
            .enumerate()
            .map(|(b, c)| *c as f64 * (value(b) - mean).powi(2))
            .sum::<f64>()
            / n as f64;
        // The values in order (0-based) the quartiles and the median read
        // (see `quantile`), found in one walk over the levels.
        let mut wanted: Vec<usize> = [0.25, 0.5, 0.75]
            .iter()
            .flat_map(|f| {
                let i = (n as f64 * f).floor() as usize;
                [i.min(n - 1), (i + 1).min(n - 1)]
            })
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        let mut found = vec![value(bins - 1); wanted.len()];
        let (mut seen, mut w) = (0usize, 0usize);
        for (b, c) in count.iter().enumerate() {
            seen += *c as usize;
            while w < wanted.len() && seen > wanted[w] {
                found[w] = value(b);
                w += 1;
            }
            if w == wanted.len() {
                break;
            }
        }
        // The i-th value in order: one of the wanted ones.
        let nth = |i: usize| -> f64 {
            wanted
                .iter()
                .position(|&k| k == i)
                .map_or(value(bins - 1), |k| found[k])
        };
        let median = quantile(n, 0.5, nth);
        let lower_quartile = quantile(n, 0.25, nth);
        let upper_quartile = quantile(n, 0.75, nth);
        // The distances from the median in order: walking out from it over
        // the levels, like `median_distance` over sorted values.
        let split = (0..bins)
            .find(|&b| count[b] > 0 && value(b) >= median)
            .unwrap_or(bins);
        let mad = quantile(n, 0.5, |k| {
            // Whole levels at a time: all of a level's values are equally far.
            let (mut left, mut right, mut seen) = (split, split, 0usize);
            loop {
                while left > 0 && count[left - 1] == 0 {
                    left -= 1;
                }
                while right < bins && count[right] == 0 {
                    right += 1;
                }
                let from_left = (left > 0).then(|| median - value(left - 1));
                let from_right = (right < bins).then(|| value(right) - median);
                let (distance, taken) = match (from_left, from_right) {
                    (Some(l), Some(r)) if l <= r => {
                        left -= 1;
                        (l, count[left])
                    }
                    (_, Some(r)) => {
                        right += 1;
                        (r, count[right - 1])
                    }
                    (Some(l), None) => {
                        left -= 1;
                        (l, count[left])
                    }
                    (None, None) => unreachable!("walked past every value"),
                };
                seen += taken as usize;
                if seen > k {
                    return distance;
                }
            }
        });
        Self {
            std: variance.sqrt(),
            median,
            lower_quartile,
            upper_quartile,
            mad,
        }
    }
}

/// Up to this many values are sorted straight away; more are first counted
/// in a histogram ([`Spread::from_histogram`]).
const SORT_UP_TO: usize = 32;

/// [`quantile`] of `values` (not sorted, more than one; reordered), the
/// value(s) it needs selected in linear time.
fn selected_quantile<T>(
    values: &mut [T],
    fraction: f64,
    cmp: fn(&T, &T) -> std::cmp::Ordering,
    as_f64: fn(&T) -> f64,
) -> f64 {
    let n = values.len();
    let i = (n as f64 * fraction).floor() as usize;
    let i = i.min(n - 1);
    let (_, at_i, after) = values.select_nth_unstable_by(i, cmp);
    let at_i = as_f64(at_i);
    // The next value in order: the smallest of those after it.
    let at_next = after.iter().min_by(|a, b| cmp(a, b)).map(as_f64);
    quantile(n, fraction, |k| {
        if k == i {
            at_i
        } else {
            at_next.unwrap_or(at_i)
        }
    })
}

/// The quantile of `n` (> 0) sorted values (`at(i)`: the i-th):
/// at q = n·`fraction` between the values at ⌊q⌋ and ⌊q⌋ + 1, the value at
/// ⌊q⌋ alone when no value follows it.
fn quantile(n: usize, fraction: f64, mut at: impl FnMut(usize) -> f64) -> f64 {
    let q = n as f64 * fraction;
    let i = q.floor() as usize;
    let f = q - q.floor();
    if i + 1 < n {
        at(i) * (1.0 - f) + at(i + 1) * f
    } else {
        at(i.min(n - 1))
    }
}

/// [`quantile`] 0.5 of the distances of `sorted` from `median`, in f64 (so
/// ties and rounding are stable) - in order without sorting them: walking out
/// from the median, the distances on both sides grow, so merging the two
/// sides gives them smallest first.
fn median_distance(sorted: &[f32], median: f64) -> f64 {
    let split = sorted.partition_point(|v| (*v as f64) < median);
    let (mut left, mut right) = (split, split);
    // The distances up to the one at index `upto`, the last kept.
    let mut nth = |upto: usize| -> (f64, f64) {
        let (mut previous, mut current) = (f64::NAN, f64::NAN);
        for _ in 0..=upto {
            let from_left = (left > 0).then(|| median - sorted[left - 1] as f64);
            let from_right = (right < sorted.len()).then(|| sorted[right] as f64 - median);
            let next = match (from_left, from_right) {
                (Some(l), Some(r)) if l <= r => {
                    left -= 1;
                    l
                }
                (_, Some(r)) => {
                    right += 1;
                    r
                }
                (Some(l), None) => {
                    left -= 1;
                    l
                }
                (None, None) => unreachable!("walked past every value"),
            };
            previous = current;
            current = next;
        }
        (previous, current)
    };
    let n = sorted.len();
    let i = (n as f64 * 0.5).floor() as usize;
    let (at_i, at_next) = if i + 1 < n {
        nth(i + 1)
    } else {
        let (_, at_i) = nth(i.min(n - 1));
        (at_i, f64::NAN)
    };
    quantile(n, 0.5, |k| if k == i { at_i } else { at_next })
}

/// [`median_distance`] of finite `sorted` values, the distances it needs
/// found by binary search: the distances on each side of the median grow
/// away from it, so the k-th smallest of both sides together is where k + 1
/// taken from the two sides first fit - O(log n), not a walk over half the
/// values. The same numbers (the distances are computed the same way).
fn median_distance_searched(sorted: &[f32], median: f64) -> f64 {
    let split = sorted.partition_point(|v| (*v as f64) < median);
    let (on_left, on_right) = (split, sorted.len() - split);
    // The j-th nearest on each side (0-based).
    let left = |j: usize| median - sorted[split - 1 - j] as f64;
    let right = |j: usize| sorted[split + j] as f64 - median;
    // The k-th smallest distance (0-based): `a` of the k + 1 smallest are
    // on the left - the most for which the left's a-th isn't farther than
    // the right's last one taken.
    let kth = |k: usize| -> f64 {
        let (mut lo, mut hi) = ((k + 1).saturating_sub(on_right), (k + 1).min(on_left));
        while lo < hi {
            let a = (lo + hi) / 2;
            let b = k + 1 - a;
            if b > 0 && left(a) <= right(b - 1) {
                lo = a + 1;
            } else {
                hi = a;
            }
        }
        let b = k + 1 - lo;
        match (lo > 0, b > 0) {
            (true, true) => left(lo - 1).max(right(b - 1)),
            (true, false) => left(lo - 1),
            (false, _) => right(b - 1),
        }
    };
    quantile(sorted.len(), 0.5, kth)
}

/// One channel's sum, min, max and covered pixels' values.
#[derive(Debug, Clone)]
struct ChannelSums {
    sum: f64,
    min: f32,
    max: f32,
    values: Vec<f32>,
    /// From [`LIST_UP_TO`] values on, whole gray values 0..=65535 (8/16-bit
    /// images) are counted per value here instead of listed (256 KB however
    /// big the object); `values` then holds none.
    counts: Option<Box<[u32]>>,
    /// The list reached the accumulator's cap ([`CAPPED_LIST`]): no values
    /// kept from then on, only how many there are - the spread is worked
    /// out from the pixels read again ([`IntensityAccumulator::finish_with`]).
    capped: Option<usize>,
    /// Some value of the list isn't a whole gray value (then it never
    /// becomes counts) - kept as values come, not checked over the whole
    /// list on every value past [`LIST_UP_TO`] (quadratic when the list
    /// started with whole values).
    not_all_whole: bool,
}

/// Values a capped accumulator ([`IntensityAccumulator::capped`]) lists per
/// channel at most (16 MB): a tissue-sized object's fractional values (a
/// blurred or background-subtracted channel) were 4 bytes per pixel per
/// channel - 24 GB for 6 channels of a 1-gigapixel slide. (Tests: the
/// least, [`LIST_UP_TO`], so they take this way too.)
#[cfg(not(test))]
pub const CAPPED_LIST: usize = 1 << 22;
#[cfg(test)]
pub const CAPPED_LIST: usize = LIST_UP_TO;

/// Values listed per channel before whole gray values are counted instead.
const LIST_UP_TO: usize = 1 << 16;

/// Counts per gray value: 0..=65535.
const GRAY_LEVELS: usize = 1 << 16;

impl ChannelSums {
    fn new() -> Self {
        Self {
            sum: 0.0,
            min: f32::MAX,
            max: f32::MIN,
            values: Vec::new(),
            counts: None,
            capped: None,
            not_all_whole: false,
        }
    }

    /// Adds `value`; `cap`: list at most this many values (see `capped`).
    fn push(&mut self, value: f32, cap: Option<usize>) {
        self.sum += value as f64;
        self.min = self.min.min(value);
        self.max = self.max.max(value);
        if let Some(n) = &mut self.capped {
            *n += 1;
            return;
        }
        let level = value as usize;
        let whole = level as f32 == value && level < GRAY_LEVELS;
        match &mut self.counts {
            Some(counts) if whole => counts[level] += 1,
            Some(_) => {
                // Not a gray value after all: back to the list (exact - each
                // count stands for its level's value).
                self.values = self.listed();
                self.counts = None;
                self.values.push(value);
                self.not_all_whole = true;
            }
            None => {
                self.values.push(value);
                self.not_all_whole |= !whole;
                if self.values.len() >= LIST_UP_TO && !self.not_all_whole {
                    let mut counts = vec![0u32; GRAY_LEVELS].into_boxed_slice();
                    for v in self.values.drain(..) {
                        counts[v as usize] += 1;
                    }
                    self.values = Vec::new();
                    self.counts = Some(counts);
                } else if cap.is_some_and(|cap| self.values.len() >= cap) {
                    // A list past `LIST_UP_TO` holds a value that isn't a
                    // whole gray value: it stays a list to the end.
                    self.capped = Some(self.values.len());
                    self.values = Vec::new();
                }
            }
        }
    }

    /// Every value as a list (the counted ones expanded).
    fn listed(&self) -> Vec<f32> {
        match &self.counts {
            Some(counts) => counts
                .iter()
                .enumerate()
                .flat_map(|(level, c)| std::iter::repeat_n(level as f32, *c as usize))
                .collect(),
            None => self.values.clone(),
        }
    }

    fn len(&self) -> usize {
        if let Some(n) = self.capped {
            return n;
        }
        match &self.counts {
            Some(counts) => counts.iter().map(|c| *c as usize).sum(),
            None => self.values.len(),
        }
    }
}

/// Sum, min, max and the covered pixels' values per channel, added up over
/// one or more [`IntensityAccumulator::add`] calls (e.g. region by region).
#[derive(Debug, Default, Clone)]
pub struct IntensityAccumulator {
    /// In the order channels were first seen.
    channels: IndexMap<i32, ChannelSums>,
    /// Values listed per channel at most (`None`: all).
    cap: Option<usize>,
}

impl IntensityAccumulator {
    /// Lists at most [`CAPPED_LIST`] values per channel - for callers that
    /// can read the pixels again ([`Self::finish_with`]).
    pub fn capped() -> Self {
        Self::capped_at(CAPPED_LIST)
    }

    /// [`Self::capped`] at `cap` values (at least [`LIST_UP_TO`]).
    fn capped_at(cap: usize) -> Self {
        Self {
            channels: IndexMap::new(),
            cap: Some(cap.max(LIST_UP_TO)),
        }
    }

    /// Adds the set pixels of `mask` (relative to `bbox` = `[x1, y1, x2, y2]`,
    /// inclusive) that `tiles` cover. A channel of `tiles` that covers none
    /// of them still appears in the result (empty).
    pub fn add(&mut self, mask: &BitVec<u64, Lsb0>, bbox: [u32; 4], tiles: &[ChannelTile<'_>]) {
        for (k, tile) in tiles.iter().enumerate() {
            let earlier = tiles[..k]
                .iter()
                .filter(|e| e.channel == tile.channel)
                .map(|e| e.tile);
            self.add_tile(mask, bbox, tile, earlier);
        }
    }

    /// [`Self::add`] for one tile of `tiles` at a time: `tile`, with the
    /// regions of its channel added before it (`earlier`: a pixel one of
    /// them covers was taken from it). The same sums as [`Self::add`] when
    /// called for each tile in order - with only one tile's pixels loaded.
    pub fn add_tile(
        &mut self,
        mask: &BitVec<u64, Lsb0>,
        bbox: [u32; 4],
        tile: &ChannelTile<'_>,
        earlier: impl Iterator<Item = ImageTile>,
    ) {
        // At most this many values per channel: room for them at once, not
        // grown step by step (one allocation instead of ~log2(n)).
        let ones = mask.count_ones();
        let pixels = ones.min(LIST_UP_TO);
        let cap = self.cap;
        let entry = self
            .channels
            .entry(tile.channel)
            .or_insert_with(ChannelSums::new);
        if entry.counts.is_none() && entry.capped.is_none() {
            entry
                .values
                .reserve(pixels.saturating_sub(entry.values.len()));
            // The usual case: all the mask's values stay listed (no counts,
            // no cap reached), so each only lists and adds up - what `push`
            // does then, without its other cases.
            let limit = cap.map_or(LIST_UP_TO, |cap| cap.min(LIST_UP_TO));
            if entry.values.len() + ones < limit {
                let ChannelSums {
                    sum,
                    min,
                    max,
                    values,
                    not_all_whole,
                    ..
                } = entry;
                tile_values(mask, bbox, tile, earlier, |value| {
                    *sum += value as f64;
                    *min = min.min(value);
                    *max = max.max(value);
                    values.push(value);
                    let level = value as usize;
                    *not_all_whole |= !(level as f32 == value && level < GRAY_LEVELS);
                });
                return;
            }
        }
        tile_values(mask, bbox, tile, earlier, |value| entry.push(value, cap));
    }

    /// The intensities per channel; a channel without covered pixels is 0
    /// (and no spread). A capped channel ([`Self::capped`]) gets no spread
    /// here - see [`Self::finish_with`].
    pub fn finish(self) -> IndexMap<i32, Intensity> {
        self.finish_with(|_, _| {})
    }

    /// [`Self::finish`], the spread of a capped channel worked out from its
    /// values read again: `read(channel, f)` gives `f` the channel's pixel
    /// values in the order they were added (as [`Self::add_tile`] did) -
    /// several times, the same numbers as from the list.
    pub fn finish_with(
        self,
        mut read: impl FnMut(i32, &mut dyn FnMut(f32)),
    ) -> IndexMap<i32, Intensity> {
        self.channels
            .into_iter()
            .map(|(channel, mut c)| {
                let n = c.len();
                let has_data = n > 0;
                let avg = c.sum / n.max(1) as f64;
                let mut intensity = Intensity {
                    sum_intensity: c.sum,
                    min_intensity: if has_data { c.min as f64 } else { 0.0 },
                    max_intensity: if has_data { c.max as f64 } else { 0.0 },
                    avg_intensity: avg,
                    ..Default::default()
                };
                match (&c.counts, c.capped) {
                    (Some(counts), _) => intensity.set_spread_to(Some(Spread::from_counts(
                        counts,
                        |level| level as f64,
                        n,
                        avg,
                    ))),
                    (None, Some(_)) => {
                        // The list in its order: the pixels as added, through
                        // what the list did with them (see `ListOrder`).
                        let mut values = |emit: &mut dyn FnMut(f32)| {
                            let mut order = ListOrder::new(emit);
                            read(channel, &mut |value| order.push(value));
                            order.finish();
                        };
                        intensity.set_spread_to(spread_of_stream(n, avg, c.min, c.max, &mut values))
                    }
                    (None, None) => intensity.set_spread_in_range(&mut c.values, c.min, c.max),
                }
                (channel, intensity)
            })
            .collect()
    }

    /// [`Self::finish`] as stored intensities (an annotation's).
    pub fn finish_settings(self) -> IndexMap<i32, IntensitySettings> {
        self.finish()
            .into_iter()
            .map(|(channel, i)| (channel, i.to_settings()))
            .collect()
    }
}

/// The values of `mask` (relative to `bbox`, inclusive) that `tile` covers,
/// to `f`, row by row - but those an `earlier` region of the channel covers
/// (taken from that one).
pub fn tile_values(
    mask: &BitVec<u64, Lsb0>,
    bbox: [u32; 4],
    tile: &ChannelTile<'_>,
    earlier: impl Iterator<Item = ImageTile>,
    f: impl FnMut(f32),
) {
    let [x_min, y_min, x_max, y_max] = bbox.map(|v| v as usize);
    let width = x_max - x_min + 1;
    // The part of the mask's box this region covers.
    let t = tile.tile;
    let (x0, x1) = (x_min.max(t.offset_x), (x_max + 1).min(t.offset_x + t.width));
    let (y0, y1) = (
        y_min.max(t.offset_y),
        (y_max + 1).min(t.offset_y + t.height),
    );
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let earlier: Vec<ImageTile> = earlier.collect();
    let rows = MaskRows {
        mask,
        width,
        x_min,
        y_min,
        x: x0..x1,
        y: y0..y1,
        tile: t,
        earlier: &earlier,
    };
    // RGB or not decided once (the same values as `sample_channel_pixel`).
    let samples = tile.samples;
    if tile.is_rgb {
        rows.each(|i| sample_channel_pixel(true, samples, i), f);
    } else {
        rows.each(|i| samples[i], f);
    }
}

/// The part of a mask one region covers (see [`tile_values`]).
struct MaskRows<'a> {
    mask: &'a BitVec<u64, Lsb0>,
    /// The mask's row length and where it starts.
    width: usize,
    x_min: usize,
    y_min: usize,
    /// The covered part, in image coordinates.
    x: std::ops::Range<usize>,
    y: std::ops::Range<usize>,
    tile: ImageTile,
    earlier: &'a [ImageTile],
}

impl MaskRows<'_> {
    /// `f` of `sample(i)` (`i`: the pixel's index in the region) of each
    /// set pixel, row by row in order along the row - the mask read 64 bits
    /// at a time.
    fn each(&self, sample: impl Fn(usize) -> f32, mut f: impl FnMut(f32)) {
        let covered = |x: usize, y: usize| {
            self.earlier.iter().any(|e| {
                x >= e.offset_x
                    && y >= e.offset_y
                    && x < e.offset_x + e.width
                    && y < e.offset_y + e.height
            })
        };
        let t = self.tile;
        let (x0, x1) = (self.x.start, self.x.end);
        for y in self.y.clone() {
            let mask_row = (y - self.y_min) * self.width;
            let tile_row = (y - t.offset_y) * t.width;
            let bits = &self.mask[mask_row + x0 - self.x_min..mask_row + x1 - self.x_min];
            for (k, chunk) in bits.chunks(64).enumerate() {
                let mut word: u64 = chunk.load_le();
                while word != 0 {
                    let x = x0 + k * 64 + word.trailing_zeros() as usize;
                    word &= word - 1;
                    if !self.earlier.is_empty() && covered(x, y) {
                        continue;
                    }
                    f(sample(tile_row + x - t.offset_x));
                }
            }
        }
    }
}

/// Puts pixel values, as added, into the order [`ChannelSums`]' list holds
/// them in the end, passing them on to `out`: the first [`LIST_UP_TO`] whole
/// gray values are counted, and a later other value lists the counted ones
/// by level before it - the same order as the list, so the same sums. Holds
/// at most `LIST_UP_TO` values or the counts.
struct ListOrder<'a> {
    out: &'a mut dyn FnMut(f32),
    buffer: Vec<f32>,
    counts: Option<Box<[u32]>>,
    /// The order is settled: values are passed on as they come.
    passing: bool,
}

impl<'a> ListOrder<'a> {
    fn new(out: &'a mut dyn FnMut(f32)) -> Self {
        Self {
            out,
            buffer: Vec::new(),
            counts: None,
            passing: false,
        }
    }

    fn push(&mut self, value: f32) {
        if self.passing {
            (self.out)(value);
            return;
        }
        let whole = |v: f32| {
            let level = v as usize;
            level as f32 == v && level < GRAY_LEVELS
        };
        match &mut self.counts {
            Some(counts) if whole(value) => counts[value as usize] += 1,
            Some(_) => {
                self.flush_counts();
                (self.out)(value);
                self.passing = true;
            }
            None => {
                self.buffer.push(value);
                if self.buffer.len() >= LIST_UP_TO {
                    if self.buffer.iter().all(|v| whole(*v)) {
                        let mut counts = vec![0u32; GRAY_LEVELS].into_boxed_slice();
                        for v in self.buffer.drain(..) {
                            counts[v as usize] += 1;
                        }
                        self.buffer = Vec::new();
                        self.counts = Some(counts);
                    } else {
                        for v in std::mem::take(&mut self.buffer) {
                            (self.out)(v);
                        }
                        self.passing = true;
                    }
                }
            }
        }
    }

    fn flush_counts(&mut self) {
        if let Some(counts) = self.counts.take() {
            for (level, c) in counts.iter().enumerate() {
                for _ in 0..*c {
                    (self.out)(level as f32);
                }
            }
        }
    }

    fn finish(mut self) {
        self.flush_counts();
        for v in std::mem::take(&mut self.buffer) {
            (self.out)(v);
        }
    }
}

/// Keys of `f32` in [`f32::total_cmp`]'s order.
fn f32_key(v: f32) -> u64 {
    let bits = v.to_bits();
    (if bits >> 31 == 1 {
        !bits
    } else {
        bits | 1 << 31
    }) as u64
}

fn f32_of_key(key: u64) -> f64 {
    let key = key as u32;
    f32::from_bits(if key >> 31 == 1 {
        key & !(1 << 31)
    } else {
        !key
    }) as f64
}

/// Keys of `f64` in [`f64::total_cmp`]'s order.
fn f64_key(v: f64) -> u64 {
    let bits = v.to_bits();
    if bits >> 63 == 1 {
        !bits
    } else {
        bits | 1 << 63
    }
}

fn f64_of_key(key: u64) -> f64 {
    f64::from_bits(if key >> 63 == 1 {
        key & !(1 << 63)
    } else {
        !key
    })
}

/// Keys collected at most at once to pick from (8 MB; tests: a few, to
/// take several steps).
#[cfg(not(test))]
const COLLECT_UP_TO: usize = 1 << 20;
#[cfg(test)]
const COLLECT_UP_TO: usize = 700;

/// The keys at `ranks` (0-based, in order of the keys) among the `n` keys
/// of `bits` (32 or 64) bits `stream` gives - by their leading 16 bits, then
/// the next among those with the same leading ones, until few enough are
/// left to collect: a pass over `stream` per step, RAM bounded.
fn keys_at(
    ranks: &[usize],
    n: usize,
    bits: u32,
    stream: &mut dyn FnMut(&mut dyn FnMut(u64)),
) -> Vec<u64> {
    // Per rank: the leading bits known (`prefix` of `known` bits), the rank
    // among the keys with them, how many keys have them.
    struct Wanted {
        prefix: u64,
        known: u32,
        rank: usize,
        count: usize,
        key: Option<u64>,
    }
    let mut wanted: Vec<Wanted> = ranks
        .iter()
        .map(|&rank| Wanted {
            prefix: 0,
            known: 0,
            rank,
            count: n,
            key: None,
        })
        .collect();
    loop {
        for w in wanted
            .iter_mut()
            .filter(|w| w.key.is_none() && w.known == bits)
        {
            w.key = Some(w.prefix);
        }
        // The groups (same leading bits) still open, and whether to collect
        // their keys or count their next 16 bits.
        let mut groups: Vec<(u64, u32, bool)> = Vec::new();
        for w in wanted.iter().filter(|w| w.key.is_none()) {
            let group = (w.prefix, w.known, w.count <= COLLECT_UP_TO);
            if !groups.contains(&group) {
                groups.push(group);
            }
        }
        if groups.is_empty() {
            break;
        }
        let mut histograms: Vec<Vec<u64>> = groups
            .iter()
            .map(|g| if g.2 { Vec::new() } else { vec![0u64; 1 << 16] })
            .collect();
        let mut collected: Vec<Vec<u64>> = vec![Vec::new(); groups.len()];
        stream(&mut |key| {
            for (g, &(prefix, known, collect)) in groups.iter().enumerate() {
                if known > 0 && key >> (bits - known) != prefix {
                    continue;
                }
                if collect {
                    collected[g].push(key);
                } else {
                    histograms[g][((key >> (bits - known - 16)) & 0xffff) as usize] += 1;
                }
            }
        });
        for w in wanted.iter_mut().filter(|w| w.key.is_none()) {
            let g = groups
                .iter()
                .position(|&(p, k, _)| p == w.prefix && k == w.known)
                .expect("its group");
            if groups[g].2 {
                let keys = &mut collected[g];
                keys.sort_unstable();
                w.key = Some(keys[w.rank]);
            } else {
                let mut before = 0usize;
                for (bucket, &c) in histograms[g].iter().enumerate() {
                    if before + c as usize > w.rank {
                        w.prefix = w.prefix << 16 | bucket as u64;
                        w.known += 16;
                        w.rank -= before;
                        w.count = c as usize;
                        break;
                    }
                    before += c as usize;
                }
            }
        }
    }
    wanted.iter().map(|w| w.key.expect("found")).collect()
}

/// [`Spread::of`] of the `n` values `values` gives (in the list's order,
/// as often as asked) without holding them: the same numbers - the
/// histogram when [`Spread::of`] would take it, else the variance in their
/// order and the order statistics picked by [`keys_at`]. `min` / `max`: as
/// [`ChannelSums`] keeps them.
fn spread_of_stream(
    n: usize,
    mean: f64,
    min: f32,
    max: f32,
    values: &mut dyn FnMut(&mut dyn FnMut(f32)),
) -> Option<Spread> {
    if n == 0 {
        return None;
    }
    // The histogram, where `Spread::from_histogram` would take it.
    if n > SORT_UP_TO && min.is_finite() && max.is_finite() && min >= 0.0 {
        let levels: f32 = if max <= 1.0 { 65535.0 } else { 1.0 };
        let level = |v: f32| (v * levels + 0.5) as usize;
        let first = level(min);
        let bins = level(max) - first + 1;
        if bins <= n * 4 {
            let mut count = vec![0u32; bins];
            let mut value = vec![0f32; bins];
            let mut fits = true;
            values(&mut |v| {
                if !fits {
                    return;
                }
                let Some(b) = level(v).checked_sub(first).filter(|b| *b < bins) else {
                    fits = false;
                    return;
                };
                if count[b] == 0 {
                    value[b] = v;
                } else if value[b] != v {
                    fits = false;
                    return;
                }
                count[b] += 1;
            });
            if fits {
                return Some(Spread::from_counts(&count, |b| value[b] as f64, n, mean));
            }
        }
    }
    let mut squares = -0.0f64;
    values(&mut |v| squares += (v as f64 - mean).powi(2));
    let variance = squares / n as f64;
    // The ranks `quantile` reads: ⌊n·f⌋ and the one after.
    let ranks_of = |fraction: f64| {
        let i = ((n as f64 * fraction).floor() as usize).min(n - 1);
        [i, (i + 1).min(n - 1)]
    };
    let ranks: Vec<usize> = [0.5, 0.25, 0.75]
        .iter()
        .flat_map(|f| ranks_of(*f))
        .collect();
    let keys = keys_at(&ranks, n, 32, &mut |f| values(&mut |v| f(f32_key(v))));
    let value_at = |fraction: f64| {
        let [i, _] = ranks_of(fraction);
        let at = |rank: usize| f32_of_key(keys[ranks.iter().position(|r| *r == rank).unwrap()]);
        quantile(n, fraction, |k| if k == i { at(i) } else { at(i + 1) })
    };
    let median = value_at(0.5);
    let distance_ranks = ranks_of(0.5).to_vec();
    let distance_keys = keys_at(&distance_ranks, n, 64, &mut |f| {
        values(&mut |v| f(f64_key((v as f64 - median).abs())))
    });
    let [i, _] = ranks_of(0.5);
    let mad = quantile(n, 0.5, |k| {
        f64_of_key(distance_keys[if k == i { 0 } else { 1 }])
    });
    Some(Spread {
        std: variance.sqrt(),
        median,
        lower_quartile: value_at(0.25),
        upper_quartile: value_at(0.75),
        mad,
    })
}

/// Something with a mask whose pixels can be measured: pipeline objects
/// and stored annotations alike.
pub trait MaskIntensities {
    /// Adds this mask's pixels that `tiles` cover to `acc`.
    fn add_intensities(&self, tiles: &[ChannelTile<'_>], acc: &mut IntensityAccumulator);
}

impl MaskIntensities for Object {
    /// An object without a mask adds nothing (not even its channels).
    fn add_intensities(&self, tiles: &[ChannelTile<'_>], acc: &mut IntensityAccumulator) {
        if self.mask_data.is_empty() {
            return;
        }
        acc.add(&self.mask_data, self.bbox, tiles);
    }
}

impl MaskIntensities for ObjectMetricSettings {
    fn add_intensities(&self, tiles: &[ChannelTile<'_>], acc: &mut IntensityAccumulator) {
        acc.add(&self.mask_data, self.bbox, tiles);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bitvec::bitvec;

    fn tile(
        channel: i32,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        samples: &[f32],
    ) -> ChannelTile<'_> {
        ChannelTile {
            channel,
            tile: ImageTile {
                offset_x: x,
                offset_y: y,
                width: w,
                height: h,
            },
            is_rgb: false,
            samples,
        }
    }

    #[test]
    fn only_the_masks_pixels_count_each_at_its_place() {
        // A plus in a 3x3 box at (10, 10); one region holding it, values 1..9.
        let mask = bitvec![u64, Lsb0; 0, 1, 0, 1, 1, 1, 0, 1, 0];
        let values: Vec<f32> = (1..=9).map(|v| v as f32).collect();
        let annotation = ObjectMetricSettings {
            bbox: [10, 10, 12, 12],
            mask_data: mask,
            ..Default::default()
        };
        let mut acc = IntensityAccumulator::default();
        annotation.add_intensities(&[tile(0, 10, 10, 3, 3, &values)], &mut acc);
        let i = &acc.finish()[&0];
        // 2 + 4 + 5 + 6 + 8.
        assert_eq!(i.sum_intensity, 25.0);
        assert_eq!((i.min_intensity, i.max_intensity), (2.0, 8.0));
        assert_eq!(i.avg_intensity, 5.0);
    }

    #[test]
    fn regions_added_one_by_one_give_the_same_as_at_once() {
        // A 4x1 strip over two regions of 2 px each.
        let annotation = ObjectMetricSettings {
            bbox: [0, 0, 3, 0],
            mask_data: bitvec![u64, Lsb0; 1, 1, 1, 1],
            ..Default::default()
        };
        let (left, right) = ([1.0, 2.0], [3.0, 4.0]);
        let tiles = [tile(0, 0, 0, 2, 1, &left), tile(0, 2, 0, 2, 1, &right)];

        let mut at_once = IntensityAccumulator::default();
        annotation.add_intensities(&tiles, &mut at_once);
        let mut one_by_one = IntensityAccumulator::default();
        for t in &tiles {
            annotation.add_intensities(std::slice::from_ref(t), &mut one_by_one);
        }
        let (a, b) = (&at_once.finish()[&0], &one_by_one.finish()[&0]);
        assert_eq!(
            (a.sum_intensity, a.min_intensity, a.max_intensity),
            (10.0, 1.0, 4.0)
        );
        assert_eq!(
            (b.sum_intensity, b.min_intensity, b.max_intensity),
            (10.0, 1.0, 4.0)
        );
    }

    #[test]
    fn uncovered_pixels_are_missing_not_dark() {
        // 4 px, the region covers 2 of them (values 6, 8): mean 7, not 3.5.
        let annotation = ObjectMetricSettings {
            bbox: [0, 0, 3, 0],
            mask_data: bitvec![u64, Lsb0; 1, 1, 1, 1],
            ..Default::default()
        };
        let mut acc = IntensityAccumulator::default();
        annotation.add_intensities(&[tile(0, 0, 0, 2, 1, &[6.0, 8.0])], &mut acc);
        // A second channel whose region misses the mask entirely.
        annotation.add_intensities(&[tile(1, 50, 50, 2, 1, &[1.0, 1.0])], &mut acc);
        let result = acc.finish_settings();
        assert_eq!(result[&0].avg_intensity, 7.0);
        assert_eq!(result[&1].sum_intensity, 0.0);
        assert_eq!(
            result.keys().copied().collect::<Vec<_>>(),
            vec![0, 1],
            "channel order kept"
        );
    }

    /// One case of `tests/object_intensity.json`: a label
    /// image, its pixel values, and the reference statistics per label.
    #[derive(serde::Deserialize)]
    pub(crate) struct ReferenceCase {
        pub name: String,
        pub width: usize,
        pub height: usize,
        pub labels: Vec<u32>,
        pub image: Vec<f32>,
        pub integrated: Vec<f64>,
        pub mean: Vec<f64>,
        pub std: Vec<f64>,
        pub min: Vec<f64>,
        pub max: Vec<f64>,
        pub lower_quartile: Vec<f64>,
        pub median: Vec<f64>,
        pub upper_quartile: Vec<f64>,
        pub mad: Vec<f64>,
    }

    pub(crate) fn reference_cases() -> Vec<ReferenceCase> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/object_intensity.json");
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// Asserts `got` has the reference statistics of label `label` (1-based)
    /// of `case`: sums to rounding, the order statistics exactly.
    pub(crate) fn assert_matches_reference(got: &Intensity, case: &ReferenceCase, label: usize) {
        let i = label - 1;
        let what = format!("{} label {label}", case.name);
        let close = |a: f64, b: f64, name: &str| {
            assert!(
                (a - b).abs() <= 1e-9 * b.abs().max(1.0),
                "{what} {name}: {a} vs {b}"
            )
        };
        close(got.sum_intensity, case.integrated[i], "integrated");
        close(got.avg_intensity, case.mean[i], "mean");
        assert_eq!(got.min_intensity, case.min[i], "{what} min");
        assert_eq!(got.max_intensity, case.max[i], "{what} max");
        assert!(got.has_spread(), "{what}: measured from pixels");
        close(got.std_intensity, case.std[i], "std");
        assert_eq!(
            got.lower_quartile_intensity, case.lower_quartile[i],
            "{what} lower quartile"
        );
        assert_eq!(got.median_intensity, case.median[i], "{what} median");
        assert_eq!(
            got.upper_quartile_intensity, case.upper_quartile[i],
            "{what} upper quartile"
        );
        assert_eq!(got.mad_intensity, case.mad[i], "{what} MAD");
    }

    /// Std, quartiles, median and MAD of each label match the
    /// reference values (fixture from
    /// `tests/object_intensity.json`).
    #[test]
    fn spread_matches_reference() {
        let mut compared = 0;
        for case in reference_cases() {
            let labels = case.labels.iter().copied().max().unwrap_or(0) as usize;
            for label in 1..=labels {
                // The label's box and its mask in it.
                let pixels: Vec<(usize, usize)> = (0..case.width * case.height)
                    .filter(|&p| case.labels[p] == label as u32)
                    .map(|p| (p % case.width, p / case.width))
                    .collect();
                let x0 = pixels.iter().map(|p| p.0).min().unwrap();
                let y0 = pixels.iter().map(|p| p.1).min().unwrap();
                let x1 = pixels.iter().map(|p| p.0).max().unwrap();
                let y1 = pixels.iter().map(|p| p.1).max().unwrap();
                let w = x1 - x0 + 1;
                let mut mask = BitVec::<u64, Lsb0>::repeat(false, w * (y1 - y0 + 1));
                for (x, y) in &pixels {
                    mask.set((y - y0) * w + (x - x0), true);
                }
                let mut acc = IntensityAccumulator::default();
                acc.add(
                    &mask,
                    [x0, y0, x1, y1].map(|v| v as u32),
                    &[tile(0, 0, 0, case.width, case.height, &case.image)],
                );
                assert_matches_reference(&acc.finish()[&0], &case, label);
                compared += 1;
            }
        }
        assert_eq!(compared, 57);
    }

    #[test]
    fn quantiles_take_the_value_at_n_times_the_fraction() {
        let mut values = [4.0f32, 1.0, 3.0, 2.0];
        let d = Spread::of(&mut values, 2.5).unwrap();
        // n = 4: median at 2 (the third value), quartiles at 1 and 3.
        assert_eq!(
            (d.lower_quartile, d.median, d.upper_quartile),
            (2.0, 3.0, 4.0)
        );
        // Distances from 3: 2, 1, 0, 1 -> sorted 0, 1, 1, 2 -> at 2: 1.
        assert_eq!(d.mad, 1.0);
        assert!((d.std - 1.25f64.sqrt()).abs() < 1e-12);
        // n = 5, at 1.25 between the 2nd and 3rd value.
        let mut values = [1.0f32, 2.0, 3.0, 4.0, 5.0];
        let d = Spread::of(&mut values, 3.0).unwrap();
        assert_eq!(d.lower_quartile, 2.0 * 0.75 + 3.0 * 0.25);
        assert_eq!(Spread::of(&mut [], 0.0), None);
    }

    /// Sorting few values and the ways for more (histogram, radix sort)
    /// give the same.
    #[test]
    fn more_values_give_the_same_as_sorting() {
        let mut seed = 7u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            seed >> 33
        };
        // Few distinct values (ties, as in 8-bit images) and fractional ones
        // of a float image (past the histogram: radix sorted).
        let mut cases: Vec<Vec<f32>> = Vec::new();
        for n in [33usize, 34, 35, 36, 50, 101, 256, 257, 1000, 5000] {
            cases.push((0..n).map(|_| (next() % 40) as f32 / 255.0).collect());
            cases.push(
                (0..n)
                    .map(|_| (next() % 100_000) as f32 / 7919.0 - 3.0)
                    .collect(),
            );
        }
        for values in cases {
            let n = values.len();
            let mean = values.iter().map(|v| *v as f64).sum::<f64>() / n as f64;
            let selected = Spread::of(&mut values.clone(), mean).unwrap();
            let mut sorted = values.clone();
            sorted.sort_unstable_by(f32::total_cmp);
            let median = quantile(n, 0.5, |i| sorted[i] as f64);
            assert_eq!(selected.median, median, "n {n}");
            assert_eq!(
                selected.lower_quartile,
                quantile(n, 0.25, |i| sorted[i] as f64),
                "n {n}"
            );
            assert_eq!(
                selected.upper_quartile,
                quantile(n, 0.75, |i| sorted[i] as f64),
                "n {n}"
            );
            assert_eq!(selected.mad, median_distance(&sorted, median), "n {n}");
        }
    }

    /// With NaN or infinite values the spread is the one selecting gave
    /// (the distances in `total_cmp` order).
    #[test]
    fn nan_and_infinite_values_spread_as_before() {
        for special in [f32::NAN, -f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for n in [40usize, 300] {
                let mut values: Vec<f32> = (0..n).map(|i| (i % 13) as f32 * 0.5).collect();
                values[3] = special;
                values[n - 2] = special;
                let mean = values.iter().map(|v| *v as f64).sum::<f64>() / n as f64;
                let spread = Spread::of(&mut values.clone(), mean).unwrap();
                // The old way: every value selected.
                let mut v = values.clone();
                let median = selected_quantile(&mut v, 0.5, f32::total_cmp, |v| *v as f64);
                let lower = selected_quantile(&mut v, 0.25, f32::total_cmp, |v| *v as f64);
                let upper = selected_quantile(&mut v, 0.75, f32::total_cmp, |v| *v as f64);
                let mut d: Vec<f64> = v.iter().map(|v| (*v as f64 - median).abs()).collect();
                let mad = selected_quantile(&mut d, 0.5, f64::total_cmp, |v| *v);
                let same =
                    |a: f64, b: f64| a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan());
                assert!(same(spread.median, median), "{special} {n}");
                assert!(same(spread.lower_quartile, lower), "{special} {n}");
                assert!(same(spread.upper_quartile, upper), "{special} {n}");
                assert!(same(spread.mad, mad), "{special} {n}: {} {mad}", spread.mad);
            }
        }
    }

    /// A NaN pixel among values above 0 (the histogram's first level past
    /// NaN's) panicked: such values are sorted, NaN last.
    #[test]
    fn a_nan_pixel_among_positive_values_is_sorted() {
        let mut values: Vec<f32> = (0..40).map(|i| 0.25 + (i % 7) as f32 / 255.0).collect();
        values[5] = f32::NAN;
        let spread = Spread::of(&mut values, f64::NAN).unwrap();
        assert!(spread.median.is_finite());
        let mut values: Vec<f32> = (0..40).map(|i| 10.0 + (i % 7) as f32).collect();
        values[5] = f32::NAN;
        assert!(
            Spread::of(&mut values, f64::NAN)
                .unwrap()
                .median
                .is_finite()
        );
    }

    /// The radix sort orders as `total_cmp`: negatives, both zeros,
    /// infinities, NaN, ties, and bytes every key shares.
    #[test]
    fn the_radix_sort_orders_as_total_cmp() {
        let special = [
            f32::NAN,
            -f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            0.0,
            -0.0,
            f32::MIN_POSITIVE,
            -f32::MIN_POSITIVE,
            f32::MAX,
            f32::MIN,
            1.0,
            -1.0,
            0.5,
        ];
        let mut values: Vec<f32> = (0..600).map(|i| special[i * 7 % special.len()]).collect();
        values.extend((0..600).map(|i| (i % 97) as f32 * 0.25 - 12.0));
        let mut expected = values.clone();
        expected.sort_by(f32::total_cmp);
        radix_sort(&mut values);
        let bits = |v: &[f32]| v.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&values), bits(&expected));
        // All the same but the lowest byte (three of four passes skipped).
        let mut values: Vec<f32> = (0..300u32)
            .rev()
            .map(|i| f32::from_bits(0x3f80_0000 | (i % 256)))
            .collect();
        let mut expected = values.clone();
        expected.sort_by(f32::total_cmp);
        radix_sort(&mut values);
        assert_eq!(bits(&values), bits(&expected));
    }

    /// The MAD found by binary search is the walk's, bit for bit: few and
    /// many values, ties, all equal, the median on a value or between two.
    #[test]
    fn the_searched_mad_is_the_walked_one() {
        let mut seed = 9u64;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let mut cases: Vec<Vec<f32>> =
            vec![vec![3.0], vec![1.0, 1.0], vec![5.0; 7], vec![0.0, 1.0]];
        for n in (1..=40).chain([255, 256, 1000, 4001]) {
            for spread in [2u32, 10, 1000] {
                cases.push((0..n).map(|_| (next() % spread) as f32 / 7.0).collect());
            }
        }
        for mut sorted in cases {
            sorted.sort_by(f32::total_cmp);
            let n = sorted.len();
            let median = quantile(n, 0.5, |i| sorted[i] as f64);
            assert_eq!(
                median_distance_searched(&sorted, median).to_bits(),
                median_distance(&sorted, median).to_bits(),
                "{sorted:?}"
            );
        }
    }

    /// The sort by gray level gives exactly `total_cmp`'s order when it
    /// says it sorted, and says so for 8/16-bit values (raw or scaled to
    /// 0..1, with ties); other values (a float image, -0.0 beside 0.0, NaN,
    /// a value next to a level) it leaves to the radix sort.
    #[test]
    fn the_level_sort_orders_as_total_cmp() {
        let mut seed = 5u64;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let bits = |v: &[f32]| v.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        let sorts = |values: &[f32]| {
            let mut sorted = values.to_vec();
            let (min, max) = range(values);
            let mean = 0.37;
            let result = level_sort(&mut sorted, min, max, mean);
            let mut expected = values.to_vec();
            expected.sort_by(f32::total_cmp);
            // The squares added up as the variance pass over the values did.
            let squares = values
                .iter()
                .map(|v| (*v as f64 - mean).powi(2))
                .sum::<f64>();
            match result {
                LevelSort::Sorted(got) => {
                    assert_eq!(bits(&sorted), bits(&expected));
                    assert_eq!(got.to_bits(), squares.to_bits());
                }
                LevelSort::Unsorted(got) => assert_eq!(got.to_bits(), squares.to_bits()),
                LevelSort::NotLevels => assert_eq!(bits(&sorted), bits(values)),
            }
            matches!(result, LevelSort::Sorted(_))
        };
        for n in [2usize, 257, 1000, 5000] {
            let gray16: Vec<f32> = (0..n).map(|_| (next() % 65536) as f32 / 65535.0).collect();
            let narrow: Vec<f32> = (0..n)
                .map(|_| (next() % 300 + 1000) as f32 / 65535.0)
                .collect();
            let gray8: Vec<f32> = (0..n).map(|_| (next() % 256) as f32 / 255.0).collect();
            let raw: Vec<f32> = (0..n).map(|_| (next() % 65536) as f32).collect();
            let low_byte: Vec<f32> = (0..n).map(|_| (next() % 200) as f32).collect();
            for values in [gray16, narrow, gray8, raw, low_byte] {
                assert!(sorts(&values), "n {n}");
            }
            let float: Vec<f32> = (0..n).map(|_| (next() % 100_000) as f32 / 7919.0).collect();
            assert!(!sorts(&float), "n {n}");
        }
        // One level, two values: never put in an order of their own.
        let level = 1234.0f32 / 65535.0;
        let mut beside: Vec<f32> = (0..600u32).map(|i| (i % 50) as f32 / 65535.0).collect();
        beside.extend([level, f32::from_bits(level.to_bits() + 1), level]);
        assert!(!sorts(&beside));
        let mut zeros: Vec<f32> = (0..600u32).map(|i| (i % 7) as f32).collect();
        zeros.extend([0.0, -0.0, 0.0, -0.0]);
        sorts(&zeros);
        let mut nan: Vec<f32> = (0..600u32).map(|i| (i % 7) as f32).collect();
        nan.push(f32::NAN);
        assert!(!sorts(&nan));
        assert!(!sorts(&[-1.0, 2.0, 3.0]));
        assert!(!sorts(&[70_000.0, 2.0, 3.0]));
    }

    /// The histogram (big objects of 8- or 16-bit images) gives the same as
    /// sorting; float values fall back to selecting, with the same result.
    #[test]
    fn the_histogram_gives_the_same_as_sorting() {
        let mut seed = 11u64;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            seed >> 33
        };
        let cases: Vec<Vec<f32>> = vec![
            (0..5000).map(|_| (next() % 60) as f32 / 255.0).collect(),
            (0..100_000)
                .map(|_| (next() % 3000 + 1000) as f32 / 65535.0)
                .collect(),
            (0..200_000)
                .map(|_| (next() % 256) as f32 / 255.0)
                .collect(),
            (0..4000)
                .map(|_| (next() % 1_000_000) as f32 / 1_000_000.0)
                .collect(),
        ];
        for values in cases {
            let n = values.len();
            let mean = values.iter().map(|v| *v as f64).sum::<f64>() / n as f64;
            let got = Spread::of(&mut values.clone(), mean).unwrap();
            let mut sorted = values.clone();
            sorted.sort_unstable_by(f32::total_cmp);
            let median = quantile(n, 0.5, |i| sorted[i] as f64);
            assert_eq!(got.median, median, "n {n}");
            assert_eq!(
                got.lower_quartile,
                quantile(n, 0.25, |i| sorted[i] as f64),
                "n {n}"
            );
            assert_eq!(
                got.upper_quartile,
                quantile(n, 0.75, |i| sorted[i] as f64),
                "n {n}"
            );
            assert_eq!(got.mad, median_distance(&sorted, median), "n {n}");
        }
    }

    /// Time per pixel of the spread of a big object (release, ignored):
    /// `cargo test --release -p evanalyzer_core --lib bench_spread -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_spread() {
        let mut seed = 3u64;
        let n = 2_000_000;
        let values: Vec<f32> = (0..n)
            .map(|_| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((seed >> 33) % 20000 + 5000) as f32 / 65535.0
            })
            .collect();
        for _ in 0..3 {
            let mut v = values.clone();
            let t = std::time::Instant::now();
            let mean = v.iter().map(|x| *x as f64).sum::<f64>() / n as f64;
            std::hint::black_box(Spread::of(&mut v, mean));
            let e = t.elapsed();
            eprintln!(
                "BENCH spread of {n} values: {e:?} ({:.2} ns/value)",
                e.as_nanos() as f64 / n as f64
            );
        }
    }

    /// A strip of `values` (one row) measured through the accumulator.
    fn strip_intensity(values: &[f32]) -> Intensity {
        let n = values.len();
        let mut acc = IntensityAccumulator::default();
        acc.add(
            &BitVec::<u64, Lsb0>::repeat(true, n),
            [0, 0, n as u32 - 1, 0],
            &[tile(0, 0, 0, n, 1, values)],
        );
        acc.finish().shift_remove(&0).unwrap()
    }

    /// Past `LIST_UP_TO` gray values are counted, not listed - the same
    /// spread as from the list (the std up to the order of the sum).
    #[test]
    fn counted_gray_values_give_the_same_spread_as_listed_ones() {
        let mut seed = 7u64;
        let values: Vec<f32> = (0..LIST_UP_TO * 3 + 17)
            .map(|_| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((seed >> 33) % 5000 + 300) as f32
            })
            .collect();
        let counted = strip_intensity(&values);
        let mean = values.iter().map(|v| *v as f64).sum::<f64>() / values.len() as f64;
        let listed = Spread::of(&mut values.clone(), mean).unwrap();
        assert_eq!(counted.median_intensity, listed.median);
        assert_eq!(counted.lower_quartile_intensity, listed.lower_quartile);
        assert_eq!(counted.upper_quartile_intensity, listed.upper_quartile);
        assert_eq!(counted.mad_intensity, listed.mad);
        assert!((counted.std_intensity - listed.std).abs() <= 1e-12 * listed.std);
        assert_eq!(counted.avg_intensity, mean);
    }

    /// A value that isn't a gray value after counting began: back to the
    /// list, nothing lost.
    #[test]
    fn a_fraction_after_counting_began_goes_back_to_the_list() {
        let mut values: Vec<f32> = (0..LIST_UP_TO + 10).map(|i| (i % 300) as f32).collect();
        values.push(12.5);
        values.extend((0..100).map(|i| i as f32));
        let got = strip_intensity(&values);
        let mean = values.iter().map(|v| *v as f64).sum::<f64>() / values.len() as f64;
        let listed = Spread::of(&mut values.clone(), mean).unwrap();
        assert_eq!(got.median_intensity, listed.median);
        assert_eq!(got.lower_quartile_intensity, listed.lower_quartile);
        assert_eq!(got.mad_intensity, listed.mad);
    }

    /// Raw 16-bit gray values (not scaled to 0..1) take the histogram path
    /// too - and give the numbers sorting gives.
    #[test]
    fn the_histogram_works_on_raw_gray_values() {
        let mut values: Vec<f32> = (0..20_000)
            .map(|i| (1000 + (i * 7919) % 3000) as f32)
            .collect();
        let mean = values.iter().map(|v| *v as f64).sum::<f64>() / values.len() as f64;
        let histogram = {
            let (min, max) = range(&values);
            Spread::from_histogram(&values, mean, min, max)
        }
        .expect("raw gray values: histogram");
        values.sort_unstable_by(f32::total_cmp);
        let n = values.len();
        let median = quantile(n, 0.5, |i| values[i] as f64);
        assert_eq!(histogram.median, median);
        assert_eq!(
            histogram.lower_quartile,
            quantile(n, 0.25, |i| values[i] as f64)
        );
        assert_eq!(histogram.mad, median_distance(&values, median));
    }

    /// Capped and read again: the same intensities, bit for bit, as from
    /// the whole list - fractional values, gray values turning fractional
    /// late (the list's order changes), 16-bit levels (the histogram), whole
    /// values above 1, negative ones, many equal ones.
    #[test]
    fn capped_values_read_again_give_the_same_intensities() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let n = LIST_UP_TO * 3 + 123;
        let cases: Vec<(&str, Vec<f32>)> = vec![
            (
                "fractional",
                (0..n).map(|_| (next() % 100_000) as f32 / 7919.0).collect(),
            ),
            (
                "gray then fractional",
                (0..n)
                    .map(|i| match i < LIST_UP_TO + 500 {
                        true => (next() % 4096) as f32,
                        false => (next() % 4096) as f32 + 0.25,
                    })
                    .collect(),
            ),
            (
                "16-bit levels",
                (0..n).map(|_| (next() % 65536) as f32 / 65535.0).collect(),
            ),
            (
                "whole above 1",
                (0..n).map(|_| (next() % 9000) as f32 * 3.5 + 0.5).collect(),
            ),
            (
                "negative",
                (0..n)
                    .map(|_| (next() % 2001) as f32 / 10.0 - 100.0)
                    .collect(),
            ),
            (
                "few values",
                (0..n)
                    .map(|_| [0.3f32, 0.7, 0.5][(next() % 3) as usize])
                    .collect(),
            ),
            ("one value", vec![0.42; n]),
        ];
        for (name, values) in cases {
            let tile = ChannelTile {
                channel: 2,
                tile: ImageTile {
                    offset_x: 0,
                    offset_y: 0,
                    width: values.len(),
                    height: 1,
                },
                is_rgb: false,
                samples: &values,
            };
            let mask = BitVec::<u64, Lsb0>::repeat(true, values.len());
            let bbox = [0, 0, values.len() as u32 - 1, 0];
            let mut whole = IntensityAccumulator::default();
            whole.add(&mask, bbox, &[tile]);
            let mut capped = IntensityAccumulator::capped_at(LIST_UP_TO);
            capped.add(&mask, bbox, &[tile]);
            let mut reads = 0;
            let got = capped.finish_with(|channel, f| {
                assert_eq!(channel, 2);
                reads += 1;
                tile_values(&mask, bbox, &tile, std::iter::empty(), &mut *f);
            });
            let expected = whole.finish();
            let bits = |i: &Intensity| {
                [
                    i.sum_intensity,
                    i.min_intensity,
                    i.max_intensity,
                    i.avg_intensity,
                    i.std_intensity,
                    i.median_intensity,
                    i.lower_quartile_intensity,
                    i.upper_quartile_intensity,
                    i.mad_intensity,
                ]
                .map(f64::to_bits)
            };
            assert_eq!(
                bits(&got[&2]),
                bits(&expected[&2]),
                "{name}: {:?} vs {:?}",
                got[&2],
                expected[&2]
            );
            assert!(reads > 0, "{name}: read again");
        }
    }

    /// A gray image is not RGB, an RGB one is (its samples 3 per pixel),
    /// and a label image gives no channel region.
    #[test]
    fn regions_from_containers_tell_rgb_and_refuse_label_images() {
        use crate::image::{Image, ImageSize};
        use crate::image::{ManagedImage, Point2d};
        use crate::{ImageDimensionality, ImageTile};
        let size = ImageSize {
            width: 2,
            height: 1,
        };
        let at = ImageTile {
            offset_x: 4,
            offset_y: 5,
            width: 2,
            height: 1,
        };
        let managed = |data| ManagedImage {
            data,
            tile_offset: Point2d { x: 4, y: 5 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        };
        let gray = ImageContainer::F32Gray(managed(
            Image::<f32, 1>::new(size, vec![0.25, 0.5]).unwrap(),
        ));
        let rgb = ImageContainer::F32Rgb(ManagedImage {
            data: Image::<f32, 3>::new(size, vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6]).unwrap(),
            tile_offset: Point2d { x: 4, y: 5 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        });
        let labels = ImageContainer::U32(ManagedImage {
            data: Image::<u32, 1>::new(size, vec![1, 2]).unwrap(),
            tile_offset: Point2d { x: 4, y: 5 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        });

        let g = ChannelTile::from_container(3, at, &gray).unwrap();
        assert_eq!((g.channel, g.tile, g.is_rgb), (3, at, false));
        assert_eq!(g.samples, &[0.25, 0.5]);
        let c = ChannelTile::from_container(1, at, &rgb).unwrap();
        assert!(c.is_rgb);
        assert_eq!(c.samples.len(), 6, "3 samples per pixel");
        assert!(ChannelTile::from_container(0, at, &labels).is_none());
    }

    /// A region covers the pixels inside it only: from its offset up to
    /// (not including) offset + size.
    #[test]
    fn a_region_covers_only_its_own_pixels() {
        let samples = [0.0; 6];
        let t = tile(0, 10, 20, 3, 2, &samples);
        assert!(t.covers(10, 20));
        assert!(t.covers(12, 21));
        assert!(!t.covers(13, 20), "right of it");
        assert!(!t.covers(12, 22), "below it");
        assert!(!t.covers(9, 20), "left of it");
        assert!(!t.covers(10, 19), "above it");
    }

    /// Where two regions of a channel overlap, the pixel is taken from the
    /// first one only - counted once, its value from that region.
    #[test]
    fn a_pixel_two_regions_cover_is_taken_from_the_first() {
        // A 3 × 1 strip; the first region holds x 0..=1 (1, 2), the second
        // x 1..=2 (100 at x 1 - ignored - and 3).
        let annotation = ObjectMetricSettings {
            bbox: [0, 0, 2, 0],
            mask_data: bitvec![u64, Lsb0; 1, 1, 1],
            ..Default::default()
        };
        let (first, second) = ([1.0, 2.0], [100.0, 3.0]);
        let mut acc = IntensityAccumulator::default();
        annotation.add_intensities(
            &[tile(0, 0, 0, 2, 1, &first), tile(0, 1, 0, 2, 1, &second)],
            &mut acc,
        );
        let i = &acc.finish()[&0];
        // 1 + 2 + 3 over 3 pixels.
        assert_eq!(i.sum_intensity, 6.0);
        assert_eq!((i.min_intensity, i.max_intensity), (1.0, 3.0));
        assert_eq!(i.avg_intensity, 2.0);
        // Sorted 1, 2, 3: the median at n/2 = 1.5 → 2 · 0.5 + 3 · 0.5.
        assert_eq!(i.median_intensity, 2.5);
    }

    /// The MAD from the histogram when the median is the highest value:
    /// walking out from it, the higher side runs out first and the
    /// distances continue on the lower side only.
    #[test]
    fn the_histogram_mad_continues_below_when_nothing_is_above() {
        // 20 × 0 and 21 × 10 (n = 41 > SORT_UP_TO, raw gray values: the
        // histogram).
        let mut values: Vec<f32> = [0.0; 20].into_iter().chain([10.0; 21]).collect();
        let n = values.len() as f64;
        let mean = 210.0 / n;
        let (min, max) = range(&values);
        assert!(Spread::from_histogram(&values, mean, min, max).is_some());
        let d = Spread::of(&mut values, mean).unwrap();
        // Median at n/2 = 20.5: between the values at 20 and 21, both 10.
        assert_eq!(d.median, 10.0);
        // Quartiles at 10.25 (0 and 0) and 30.75 (10 and 10).
        assert_eq!((d.lower_quartile, d.upper_quartile), (0.0, 10.0));
        // Distances from 10: 21 × 0, 20 × 10; at 20.5: 0 · 0.5 + 10 · 0.5.
        assert_eq!(d.mad, 5.0);
        // Population std: sqrt((20 · mean² + 21 · (10 - mean)²) / 41).
        let std = ((20.0 * mean * mean + 21.0 * (10.0 - mean).powi(2)) / n).sqrt();
        assert!((d.std - std).abs() < 1e-12, "{} vs {std}", d.std);
    }

    /// Fewer values than [`LIST_UP_TO`] are held, then passed on in the
    /// order they came when the order is finished.
    #[test]
    fn a_short_list_order_passes_its_values_on_as_they_came() {
        let mut out = Vec::new();
        let mut emit = |v: f32| out.push(v);
        let mut order = ListOrder::new(&mut emit);
        for v in [3.0, 1.5, 2.0] {
            order.push(v);
        }
        order.finish();
        assert_eq!(out, vec![3.0, 1.5, 2.0]);
    }

    /// The f64 keys sort as [`f64::total_cmp`] does - negative values,
    /// -0 before 0, infinities - and give the value back bit for bit.
    #[test]
    fn f64_keys_sort_like_total_cmp_and_round_trip() {
        let values = [
            3.25,
            -0.0,
            f64::NEG_INFINITY,
            1.0,
            -2.5,
            0.0,
            f64::INFINITY,
            -1e-300,
        ];
        for v in values {
            assert_eq!(f64_of_key(f64_key(v)).to_bits(), v.to_bits(), "{v}");
        }
        let mut by_key = values.to_vec();
        by_key.sort_by_key(|v| f64_key(*v));
        let mut by_cmp = values.to_vec();
        by_cmp.sort_by(f64::total_cmp);
        assert_eq!(
            by_key.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            by_cmp.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
    }

    /// Streamed values: none give no spread.
    #[test]
    fn no_streamed_values_give_no_spread() {
        let mut values = |_: &mut dyn FnMut(f32)| panic!("nothing to read");
        assert_eq!(spread_of_stream(0, 0.0, 0.0, 0.0, &mut values), None);
    }

    /// Streamed values spanning far more levels than there are values
    /// (no histogram): the order statistics picked from the stream.
    #[test]
    fn streamed_values_over_a_wide_range_are_picked_not_counted() {
        // 20 × 0 and 20 × 1000: 1001 levels > 4 · 40 values.
        let list: Vec<f32> = [0.0; 20].into_iter().chain([1000.0; 20]).collect();
        let mut values = |f: &mut dyn FnMut(f32)| list.iter().for_each(|v| f(*v));
        let d = spread_of_stream(40, 500.0, 0.0, 1000.0, &mut values).unwrap();
        // Every value 500 from the mean.
        assert_eq!(d.std, 500.0);
        // At n/2 = 20 (exact): the 21st value in order, 1000.
        assert_eq!(d.median, 1000.0);
        // At 10 and 30.
        assert_eq!((d.lower_quartile, d.upper_quartile), (0.0, 1000.0));
        // Distances from 1000: 20 × 0, 20 × 1000 - the one at 20: 1000.
        assert_eq!(d.mad, 1000.0);
    }

    /// A streamed value outside the range given for the histogram doesn't
    /// fit it: the spread is picked from the values instead - the numbers
    /// of all the values, the outlier included.
    #[test]
    fn a_streamed_value_outside_the_range_falls_back_to_picking() {
        // 20 × 0, 19 × 10, 1 × 1000 - but the range given is 0..=10.
        let list: Vec<f32> = [0.0; 20]
            .into_iter()
            .chain([10.0; 19])
            .chain([1000.0])
            .collect();
        let mean = (190.0 + 1000.0) / 40.0;
        let mut values = |f: &mut dyn FnMut(f32)| list.iter().for_each(|v| f(*v));
        let d = spread_of_stream(40, mean, 0.0, 10.0, &mut values).unwrap();
        // In order: 0 at 0..=19, 10 at 20..=38, 1000 at 39.
        assert_eq!(d.median, 10.0);
        assert_eq!((d.lower_quartile, d.upper_quartile), (0.0, 10.0));
        // Distances from 10: 19 × 0, 20 × 10, 990 - the one at 20: 10.
        assert_eq!(d.mad, 10.0);
        let std = ((20.0 * mean * mean + 19.0 * (10.0 - mean).powi(2) + (1000.0 - mean).powi(2))
            / 40.0f64)
            .sqrt();
        assert!((d.std - std).abs() < 1e-9 * std, "{} vs {std}", d.std);
    }

    /// An object without a mask adds nothing - not even its channels.
    #[test]
    fn an_object_without_a_mask_adds_nothing() {
        let object = Object::new(crate::object::ObjectInit {
            bbox: [0, 0, 1, 0],
            ..Default::default()
        });
        assert!(object.mask_data.is_empty());
        let mut acc = IntensityAccumulator::default();
        object.add_intensities(&[tile(0, 0, 0, 2, 1, &[1.0, 2.0])], &mut acc);
        assert!(acc.finish().is_empty());
    }
}
