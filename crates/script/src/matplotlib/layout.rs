//! # layout
//!
//! A recorded figure laid out in points (y up, origin bottom left) the
//! way matplotlib does it: axes boxes from the subplot parameters, view
//! limits from the data (5 % margins that never cross a sticky edge such
//! as a bar's base), ticks and their labels, where axis labels and titles
//! go, and `tight_layout` / `bbox_inches="tight"` from those extents.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::model::Artist;
use super::model::{
    AxesData, AxisSpec, Coords, FigureData, HAlign, Place, RcParams, Scale, SubplotPars, VAlign,
};
use super::text::{Extent, block, extent};
use super::ticks;

pub(crate) const TICK_LEN: f64 = 3.5;
pub(crate) const TICK_PAD: f64 = 3.5;
pub(crate) const LABEL_PAD: f64 = 4.0;
pub(crate) const TITLE_PAD: f64 = 6.0;
const MARGIN: f64 = 0.05;

/// A box in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bbox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Bbox {
    pub(crate) fn union(self, o: Bbox) -> Bbox {
        Bbox {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    pub(crate) fn w(self) -> f64 {
        self.x1 - self.x0
    }

    pub(crate) fn h(self) -> f64 {
        self.y1 - self.y0
    }

    pub(crate) fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
}

/// A tick label: text and, for `10^n`, the superscript.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TickLabel {
    pub text: String,
    pub sup: Option<String>,
}

impl TickLabel {
    pub(crate) fn plain(text: String) -> Self {
        TickLabel { text, sup: None }
    }

    /// The label as matplotlib's `get_text()` gives it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn as_text(&self) -> String {
        match &self.sup {
            Some(s) => format!(
                "$\\mathdefault{{{}^{{{}}}}}$",
                self.text,
                s.replace('\u{2212}', "-")
            ),
            None => self.text.clone(),
        }
    }

    pub(crate) fn extent(&self, size: f64) -> Extent {
        let base = extent(&self.text, size);
        match &self.sup {
            None => base,
            Some(s) => {
                let sup = extent(s, size * 0.7);
                Extent {
                    w: base.w + sup.w,
                    h: base.h + 0.35 * size,
                    d: base.d,
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct AxisLayout {
    /// View limits in the order shown (left→right, bottom→top).
    pub lim: (f64, f64),
    pub scale: Scale,
    pub major: Vec<(f64, TickLabel)>,
    /// The labels keep their text but are not drawn (inner axes of shared ones).
    pub labels_hidden: bool,
    pub minor: Vec<f64>,
    /// Offset / power of ten at the axis end.
    pub end_text: String,
    pub label_size: f64,
    pub rotation: f64,
}

impl AxisLayout {
    fn t(&self, v: f64) -> f64 {
        match self.scale {
            Scale::Linear => v,
            Scale::Log => v.log10(),
        }
    }

    /// The fraction 0…1 of `v` along the axis.
    pub(crate) fn frac(&self, v: f64) -> f64 {
        let (a, b) = (self.t(self.lim.0), self.t(self.lim.1));
        (self.t(v) - a) / (b - a)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct AxesLayout {
    pub rect: Bbox,
    pub x: AxisLayout,
    pub y: AxisLayout,
}

impl AxesLayout {
    /// A data (or axes-fraction) point in figure points.
    pub(crate) fn point(&self, x: f64, y: f64, xc: Coords, yc: Coords) -> (f64, f64) {
        let fx = if xc == Coords::Axes {
            x
        } else {
            self.x.frac(x)
        };
        let fy = if yc == Coords::Axes {
            y
        } else {
            self.y.frac(y)
        };
        (
            self.rect.x0 + fx * self.rect.w(),
            self.rect.y0 + fy * self.rect.h(),
        )
    }
}

// ------------------------------------------------------------ axes boxes

/// The box of `place` (figure fractions).
pub(crate) fn place_rect(place: &Place, pars: &SubplotPars) -> [f64; 4] {
    match *place {
        Place::Rect(r) => r,
        Place::Grid {
            nrows,
            ncols,
            index,
        } => {
            let (r, c) = (index / ncols, index % ncols);
            let tot_w = pars.right - pars.left;
            let tot_h = pars.top - pars.bottom;
            let cell_h = tot_h / (nrows as f64 + pars.hspace * (nrows as f64 - 1.0));
            let sep_h = pars.hspace * cell_h;
            let cell_w = tot_w / (ncols as f64 + pars.wspace * (ncols as f64 - 1.0));
            let sep_w = pars.wspace * cell_w;
            let top = pars.top - r as f64 * (cell_h + sep_h);
            let left = pars.left + c as f64 * (cell_w + sep_w);
            [left, top - cell_h, cell_w, cell_h]
        }
    }
}

// ------------------------------------------------------------ limits

/// The data range of every artist on one axis (`None`: no data); log
/// axes count only positive values.
fn data_range(ax: &AxesData, x_axis: bool, log: bool) -> Option<(f64, f64)> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut add = |v: f64| {
        if v.is_finite() && (!log || v > 0.0) {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    };
    for a in &ax.artists {
        match a {
            Artist::Line(l) => {
                let (vals, coords) = if x_axis {
                    (&l.x, l.xcoords)
                } else {
                    (&l.y, l.ycoords)
                };
                if coords == Coords::Data {
                    vals.iter().for_each(|v| add(*v));
                }
            }
            Artist::Scatter(s) => (if x_axis { &s.x } else { &s.y })
                .iter()
                .for_each(|v| add(*v)),
            Artist::Rect(r) => {
                if x_axis {
                    add(r.x);
                    add(r.x + r.w);
                } else {
                    add(r.y);
                    add(r.y + r.h);
                }
            }
            Artist::Poly(p) => p
                .points
                .iter()
                .for_each(|(x, y)| add(if x_axis { *x } else { *y })),
            Artist::Segments(s) => s
                .segs
                .iter()
                .flatten()
                .for_each(|(x, y)| add(if x_axis { *x } else { *y })),
            Artist::Text(_) => {}
        }
    }
    let spec = if x_axis { &ax.x } else { &ax.y };
    if let Some((a, b)) = spec.extra {
        add(a);
        add(b);
    }
    (lo <= hi).then_some((lo, hi))
}

/// The view limits of one axis (`autoscale_view`); `range`: the data
/// range (of all axes sharing the axis).
fn view_limits(spec: &AxisSpec, range: Option<(f64, f64)>) -> (f64, f64) {
    let log = spec.scale == Scale::Log;
    let (mut x0, mut x1) = match (spec.lim, range) {
        ((Some(a), Some(b)), _) => return if spec.inverted { (b, a) } else { (a, b) },
        (_, None) => {
            if log {
                (1.0, 10.0)
            } else {
                (0.0, 1.0)
            }
        }
        (_, Some((lo, hi))) => {
            let (lo, hi) = if log {
                if lo == hi {
                    (lo / 10.0, hi * 10.0)
                } else {
                    (lo, hi)
                }
            } else {
                ticks::nonsingular(lo, hi, 0.05, 1e-15)
            };
            let tol = 1e-5 * lo.abs().max(hi.abs()).max((hi - lo).abs());
            let below = spec
                .sticky
                .iter()
                .copied()
                .filter(|s| *s <= lo + tol)
                .fold(f64::NEG_INFINITY, f64::max);
            let above = spec
                .sticky
                .iter()
                .copied()
                .filter(|s| *s >= hi - tol)
                .fold(f64::INFINITY, f64::min);
            let (t0, t1) = if log {
                (lo.log10(), hi.log10())
            } else {
                (lo, hi)
            };
            let delta = (t1 - t0) * MARGIN;
            let (mut a, mut b) = (t0 - delta, t1 + delta);
            if log {
                a = 10f64.powf(a);
                b = 10f64.powf(b);
            }
            (a.max(below), b.min(above))
        }
    };
    if let Some(a) = spec.lim.0 {
        x0 = a;
    }
    if let Some(b) = spec.lim.1 {
        x1 = b;
    }
    if spec.inverted { (x1, x0) } else { (x0, x1) }
}

/// How many intervals fit on an axis `length_pt` long
/// (`Axis.get_tick_space`).
fn tick_space(length_pt: f64, label_size: f64, x_axis: bool) -> usize {
    let size = label_size * if x_axis { 3.0 } else { 2.0 };
    (length_pt / size).floor().max(0.0) as usize
}

fn axis_layout(
    ax: &AxesData,
    fig: &FigureData,
    x_axis: bool,
    length_pt: f64,
    rc: &RcParams,
) -> AxisLayout {
    let spec = if x_axis { &ax.x } else { &ax.y };
    let label_size = spec
        .label_size
        .unwrap_or_else(|| (if x_axis { rc.xtick_size } else { rc.ytick_size }).pt(rc.font_size));
    let log = spec.scale == Scale::Log;
    let range = match spec.share {
        None => data_range(ax, x_axis, log),
        Some(id) => {
            let mut r: Option<(f64, f64)> = None;
            for other in &fig.axes {
                let o = other.borrow();
                if (if x_axis { o.x.share } else { o.y.share }) != Some(id) {
                    continue;
                }
                if let Some((a, b)) = data_range(&o, x_axis, log) {
                    r = Some(r.map_or((a, b), |(p, q)| (p.min(a), q.max(b))));
                }
            }
            r
        }
    };
    let lim = view_limits(spec, range);
    let mut minor = Vec::new();
    let mut end_text = String::new();
    let major: Vec<(f64, TickLabel)> = if !spec.categories.is_empty() && spec.ticks.is_none() {
        let locs: Vec<f64> = (0..spec.categories.len()).map(|i| i as f64).collect();
        ticks::visible(&locs, lim.0, lim.1)
            .into_iter()
            .map(|l| (l, TickLabel::plain(spec.categories[l as usize].clone())))
            .collect()
    } else if let Some(fixed) = &spec.ticks {
        let labels: Vec<TickLabel> = match &spec.ticklabels {
            Some(l) => l.iter().map(|t| TickLabel::plain(t.clone())).collect(),
            None if spec.scale == Scale::Log => fixed.iter().map(|v| log_label(*v)).collect(),
            None => {
                let (l, e) = ticks::scalar_labels(fixed, lim.0, lim.1);
                end_text = e;
                l.into_iter().map(TickLabel::plain).collect()
            }
        };
        let vis = ticks::visible(fixed, lim.0, lim.1);
        fixed
            .iter()
            .zip(labels)
            .filter(|(v, _)| vis.contains(v))
            .map(|(v, l)| (*v, l))
            .collect()
    } else if spec.scale == Scale::Log {
        let n = tick_space(length_pt, label_size, x_axis);
        let (maj, min) = ticks::log_ticks(lim.0.min(lim.1), lim.0.max(lim.1), n);
        minor = ticks::visible(&min, lim.0, lim.1);
        ticks::visible(&maj, lim.0, lim.1)
            .into_iter()
            .map(|v| (v, log_label(v)))
            .collect()
    } else {
        let n = tick_space(length_pt, label_size, x_axis);
        // The formatter sees every tick the locator gives, also those
        // just outside the view.
        let all = ticks::auto_ticks(lim.0.min(lim.1), lim.0.max(lim.1), n.max(1));
        let vis = ticks::visible(&all, lim.0, lim.1);
        let (labels, e) = ticks::scalar_labels(&all, lim.0, lim.1);
        end_text = e;
        all.into_iter()
            .zip(labels)
            .filter(|(v, _)| vis.contains(v))
            .map(|(v, l)| (v, TickLabel::plain(l)))
            .collect()
    };
    let major = if let (Some(l), true) = (&spec.ticklabels, spec.ticks.is_none()) {
        major
            .into_iter()
            .zip(l)
            .map(|((v, _), t)| (v, TickLabel::plain(t.clone())))
            .collect()
    } else {
        major
    };
    let end_text = if spec.hide_labels {
        String::new()
    } else {
        end_text
    };
    AxisLayout {
        lim,
        scale: spec.scale,
        major,
        labels_hidden: spec.hide_labels,
        minor,
        end_text,
        label_size,
        rotation: spec.label_rotation,
    }
}

fn log_label(v: f64) -> TickLabel {
    match ticks::decade(v) {
        Some(e) => TickLabel {
            text: "10".into(),
            sup: Some(ticks::minus(&e.to_string())),
        },
        None => TickLabel::plain(String::new()),
    }
}

pub(crate) fn axes_layout(
    ax: &AxesData,
    fig: &FigureData,
    pars: &SubplotPars,
    rc: &RcParams,
) -> AxesLayout {
    let (w, h) = (fig.size.0 * 72.0, fig.size.1 * 72.0);
    let r = place_rect(&ax.place, pars);
    let rect = Bbox {
        x0: r[0] * w,
        y0: r[1] * h,
        x1: (r[0] + r[2]) * w,
        y1: (r[1] + r[3]) * h,
    };
    AxesLayout {
        x: axis_layout(ax, fig, true, rect.w(), rc),
        y: axis_layout(ax, fig, false, rect.h(), rc),
        rect,
    }
}

// ------------------------------------------------------------ text boxes

/// Where a text goes: the box it covers and the baseline origin to draw
/// it at (rotation about that origin, degrees counter-clockwise).
#[derive(Clone, Debug)]
pub(crate) struct Placed {
    pub bbox: Bbox,
    pub origin: (f64, f64),
}

/// `text` of extent `e` aligned at (`x`, `y`) like matplotlib's default
/// rotation mode: the rotated box is aligned.
pub(crate) fn place(e: &Extent, x: f64, y: f64, ha: HAlign, va: VAlign, rotation: f64) -> Placed {
    let a = rotation.to_radians();
    let (s, c) = a.sin_cos();
    // Corners of the unrotated box relative to the baseline origin.
    let corners = [(0.0, -e.d), (e.w, -e.d), (e.w, e.h - e.d), (0.0, e.h - e.d)];
    let rot: Vec<(f64, f64)> = corners
        .iter()
        .map(|(px, py)| (px * c - py * s, px * s + py * c))
        .collect();
    let minx = rot.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let maxx = rot.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let miny = rot.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let maxy = rot.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let ox = match ha {
        HAlign::Left => x - minx,
        HAlign::Center => x - (minx + maxx) / 2.0,
        HAlign::Right => x - maxx,
    };
    let oy = match va {
        VAlign::Top => y - maxy,
        VAlign::Bottom => y - miny,
        VAlign::Center => y - (miny + maxy) / 2.0,
        VAlign::Baseline if rotation == 0.0 => y,
        VAlign::Baseline => y - miny,
        VAlign::CenterBaseline if rotation == 0.0 => y - (e.h - 2.0 * e.d) / 2.0,
        VAlign::CenterBaseline => y - (miny + maxy) / 2.0,
    };
    Placed {
        bbox: Bbox {
            x0: ox + minx,
            y0: oy + miny,
            x1: ox + maxx,
            y1: oy + maxy,
        },
        origin: (ox, oy),
    }
}

/// The texts around one axes: tick labels, offset texts, axis labels,
/// title.
#[derive(Clone, Debug, Default)]
pub(crate) struct Decorations {
    pub xticks: Vec<(Placed, TickLabel)>,
    pub yticks: Vec<(Placed, TickLabel)>,
    pub xend: Option<(Placed, String)>,
    pub yend: Option<(Placed, String)>,
    pub xlabel: Option<(Placed, String, f64)>,
    pub ylabel: Option<(Placed, String, f64)>,
    pub title: Option<(Placed, String, f64)>,
}

pub(crate) fn decorations(ax: &AxesData, l: &AxesLayout, rc: &RcParams) -> Decorations {
    let mut d = Decorations::default();
    if ax.axis_off {
        if let Some((t, size)) = &ax.title {
            let size = size.unwrap_or_else(|| rc.title_size.pt(rc.font_size));
            let e = block(t, size);
            let p = place(
                &e,
                (l.rect.x0 + l.rect.x1) / 2.0,
                l.rect.y1 + TITLE_PAD,
                HAlign::Center,
                VAlign::Baseline,
                0.0,
            );
            d.title = Some((p, t.clone(), size));
        }
        return d;
    }
    let r = l.rect;
    // x tick labels, top at the tick ends minus the pad.
    let xs = l.x.label_size;
    let ytop = r.y0 - TICK_LEN - TICK_PAD;
    let (ha, rot) = (
        if l.x.rotation == 0.0 {
            HAlign::Center
        } else {
            rotated_ha(l.x.rotation)
        },
        l.x.rotation,
    );
    for (v, lab) in &l.x.major {
        if lab.text.is_empty() || l.x.labels_hidden {
            continue;
        }
        let x = r.x0 + l.x.frac(*v) * r.w();
        let p = place(&lab.extent(xs), x, ytop, ha, VAlign::Top, rot);
        d.xticks.push((p, lab.clone()));
    }
    let ys = l.y.label_size;
    let xright = r.x0 - TICK_LEN - TICK_PAD;
    for (v, lab) in &l.y.major {
        if lab.text.is_empty() || l.y.labels_hidden {
            continue;
        }
        let y = r.y0 + l.y.frac(*v) * r.h();
        let p = place(
            &lab.extent(ys),
            xright,
            y,
            HAlign::Right,
            VAlign::CenterBaseline,
            l.y.rotation,
        );
        d.yticks.push((p, lab.clone()));
    }
    let xtick_bottom = d
        .xticks
        .iter()
        .map(|(p, _)| p.bbox.y0)
        .fold(r.y0 - TICK_LEN, f64::min);
    let ytick_left = d
        .yticks
        .iter()
        .map(|(p, _)| p.bbox.x0)
        .fold(r.x0 - TICK_LEN, f64::min);
    if !l.x.end_text.is_empty() {
        let e = extent(&l.x.end_text, xs);
        let p = place(
            &e,
            r.x1,
            xtick_bottom - 3.0,
            HAlign::Right,
            VAlign::Top,
            0.0,
        );
        d.xend = Some((p, l.x.end_text.clone()));
    }
    if !l.y.end_text.is_empty() {
        let e = extent(&l.y.end_text, ys);
        let p = place(&e, r.x0, r.y1 + 3.0, HAlign::Left, VAlign::Baseline, 0.0);
        d.yend = Some((p, l.y.end_text.clone()));
    }
    let xend_bottom = d
        .xend
        .as_ref()
        .map_or(xtick_bottom, |(p, _)| p.bbox.y0.min(xtick_bottom));
    if let Some((t, size)) = &ax.x.label {
        let size = size.unwrap_or_else(|| rc.label_size.pt(rc.font_size));
        let e = block(t, size);
        let p = place(
            &e,
            (r.x0 + r.x1) / 2.0,
            xend_bottom - LABEL_PAD,
            HAlign::Center,
            VAlign::Top,
            0.0,
        );
        d.xlabel = Some((p, t.clone(), size));
    }
    if let Some((t, size)) = &ax.y.label {
        let size = size.unwrap_or_else(|| rc.label_size.pt(rc.font_size));
        let e = block(t, size);
        // Turned 90°: the text's bottom faces right, at the label pad.
        let p = place(
            &e,
            ytick_left - LABEL_PAD,
            (r.y0 + r.y1) / 2.0,
            HAlign::Right,
            VAlign::Center,
            90.0,
        );
        d.ylabel = Some((p, t.clone(), size));
    }
    if let Some((t, size)) = &ax.title {
        let size = size.unwrap_or_else(|| rc.title_size.pt(rc.font_size));
        let e = block(t, size);
        let top = d.yend.as_ref().map_or(r.y1, |(p, _)| p.bbox.y1.max(r.y1));
        let p = place(
            &e,
            (r.x0 + r.x1) / 2.0,
            top + TITLE_PAD,
            HAlign::Center,
            VAlign::Baseline,
            0.0,
        );
        d.title = Some((p, t.clone(), size));
    }
    d
}

/// matplotlib's tick labels turned by `rotation` keep `ha="center"`; we
/// follow it.
fn rotated_ha(_rotation: f64) -> HAlign {
    HAlign::Center
}

/// Everything one axes covers (`get_tightbbox`).
pub(crate) fn tight_bbox(l: &AxesLayout, d: &Decorations) -> Bbox {
    let mut b = l.rect;
    let all = d
        .xticks
        .iter()
        .map(|(p, _)| p)
        .chain(d.yticks.iter().map(|(p, _)| p))
        .chain(d.xend.iter().map(|(p, _)| p))
        .chain(d.yend.iter().map(|(p, _)| p))
        .chain(d.xlabel.iter().map(|(p, _, _)| p))
        .chain(d.ylabel.iter().map(|(p, _, _)| p))
        .chain(d.title.iter().map(|(p, _, _)| p));
    for p in all {
        b = b.union(p.bbox);
    }
    b
}

/// The suptitle: top at 0.98 of the figure height.
pub(crate) fn suptitle_place(fig: &FigureData, rc: &RcParams) -> Option<(Placed, String, f64)> {
    let (t, size) = fig.suptitle.as_ref()?;
    let size = size.unwrap_or(1.2 * rc.font_size);
    let e = block(t, size);
    let (w, h) = (fig.size.0 * 72.0, fig.size.1 * 72.0);
    Some((
        place(&e, w / 2.0, 0.98 * h, HAlign::Center, VAlign::Top, 0.0),
        t.clone(),
        size,
    ))
}

/// The laid-out figure.
pub(crate) struct FigureLayout {
    pub axes: Vec<(AxesLayout, Decorations)>,
}

pub(crate) fn layout(fig: &FigureData, rc: &RcParams) -> FigureLayout {
    let mut pars = fig.pars;
    let mut axes = lay_all(fig, &pars, rc);
    if fig.tight {
        pars = tight_pars(fig, &pars, &axes, rc);
        axes = lay_all(fig, &pars, rc);
    }
    FigureLayout { axes }
}

fn lay_all(fig: &FigureData, pars: &SubplotPars, rc: &RcParams) -> Vec<(AxesLayout, Decorations)> {
    fig.axes
        .iter()
        .map(|a| {
            let a = a.borrow();
            let l = axes_layout(&a, fig, pars, rc);
            let d = decorations(&a, &l, rc);
            (l, d)
        })
        .collect()
}

/// `tight_layout(pad=1.08)`: subplot parameters so every axes' labels fit
/// inside the figure and do not overlap their neighbours.
fn tight_pars(
    fig: &FigureData,
    pars: &SubplotPars,
    axes: &[(AxesLayout, Decorations)],
    rc: &RcParams,
) -> SubplotPars {
    let (fw, fh) = (fig.size.0 * 72.0, fig.size.1 * 72.0);
    let pad = 1.08 * rc.font_size;
    let (rows, cols) = fig
        .axes
        .iter()
        .find_map(|a| match a.borrow().place {
            Place::Grid { nrows, ncols, .. } => Some((nrows, ncols)),
            Place::Rect(_) => None,
        })
        .unwrap_or((1, 1));
    // Overhangs (figure fractions) at each column boundary and row boundary.
    let mut hspaces = vec![vec![0.0f64; cols + 1]; rows];
    let mut vspaces = vec![vec![0.0f64; cols]; rows + 1];
    for (a, (l, d)) in fig.axes.iter().zip(axes) {
        let Place::Grid { index, .. } = a.borrow().place else {
            continue;
        };
        let (r, c) = (index / cols, index % cols);
        if r >= rows {
            continue;
        }
        let t = tight_bbox(l, d);
        // Summed like matplotlib: at an inner boundary the overhangs of both neighbours add up.
        hspaces[r][c] += (l.rect.x0 - t.x0) / fw;
        hspaces[r][c + 1] += (t.x1 - l.rect.x1) / fw;
        vspaces[r][c] += (t.y1 - l.rect.y1) / fh;
        vspaces[r + 1][c] += (l.rect.y0 - t.y0) / fh;
    }
    let margin_left = hspaces.iter().map(|r| r[0]).fold(0.0, f64::max) + pad / fw;
    let margin_right = hspaces.iter().map(|r| r[cols]).fold(0.0, f64::max) + pad / fw;
    let mut margin_top = vspaces[0].iter().copied().fold(0.0, f64::max) + pad / fh;
    let margin_bottom = vspaces[rows].iter().copied().fold(0.0, f64::max) + pad / fh;
    // matplotlib: the suptitle's height plus another pad.
    if let Some((p, _, _)) = suptitle_place(fig, rc) {
        margin_top += p.bbox.h() / fh + pad / fh;
    }
    let mut out = SubplotPars {
        left: margin_left,
        right: 1.0 - margin_right,
        bottom: margin_bottom,
        top: 1.0 - margin_top,
        ..*pars
    };
    if cols > 1 {
        let inner = (0..rows)
            .flat_map(|r| hspaces[r][1..cols].to_vec())
            .fold(0.0, f64::max);
        let hspace = inner + pad / fw;
        let h_axes =
            (1.0 - margin_right - margin_left - hspace * (cols as f64 - 1.0)) / cols as f64;
        out.wspace = hspace / h_axes;
    }
    if rows > 1 {
        let inner = (1..rows)
            .flat_map(|r| vspaces[r].clone())
            .fold(0.0, f64::max);
        let vspace = inner + pad / fh;
        let v_axes =
            (1.0 - margin_top - margin_bottom - vspace * (rows as f64 - 1.0)) / rows as f64;
        out.hspace = vspace / v_axes;
    }
    out
}

/// The box `bbox_inches="tight"` crops to: everything drawn, plus the pad.
pub(crate) fn tight_figure_bbox(
    fig: &FigureData,
    fl: &FigureLayout,
    legends: &[Bbox],
    rc: &RcParams,
) -> Bbox {
    let mut b: Option<Bbox> = None;
    for (l, d) in &fl.axes {
        let t = tight_bbox(l, d);
        b = Some(b.map_or(t, |x| x.union(t)));
    }
    for l in legends {
        b = Some(b.map_or(*l, |x| x.union(*l)));
    }
    if let Some((p, _, _)) = suptitle_place(fig, rc) {
        b = Some(b.map_or(p.bbox, |x| x.union(p.bbox)));
    }
    let pad = 0.1 * 72.0;
    let b = b.unwrap_or(Bbox {
        x0: 0.0,
        y0: 0.0,
        x1: fig.size.0 * 72.0,
        y1: fig.size.1 * 72.0,
    });
    Bbox {
        x0: b.x0 - pad,
        y0: b.y0 - pad,
        x1: b.x1 + pad,
        y1: b.y1 + pad,
    }
}
