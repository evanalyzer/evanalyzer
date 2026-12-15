//! # model
//!
//! The recorded figure: what a script asked for (artists with their data
//! and style, labels, limits, scales, legend), in the order it asked.
//! Nothing is laid out or drawn until `savefig`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::colors::Rgba;
use std::cell::RefCell;
use std::rc::Rc;

/// The `rcParams` the subset knows (matplotlib's defaults).
#[derive(Clone, Debug)]
pub(crate) struct RcParams {
    pub font_size: f64,
    pub figsize: (f64, f64),
    pub dpi: f64,
    /// `None`: the figure's dpi.
    pub savefig_dpi: Option<f64>,
    pub line_width: f64,
    pub marker_size: f64,
    pub axes_grid: bool,
    /// Relative to `font_size` (`Err`) or points (`Ok`).
    pub title_size: Size,
    pub label_size: Size,
    pub xtick_size: Size,
    pub ytick_size: Size,
    pub legend_size: Size,
    pub spine_top: bool,
    pub spine_right: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Size {
    Points(f64),
    Scale(f64),
}

impl Size {
    pub(crate) fn pt(self, font_size: f64) -> f64 {
        match self {
            Size::Points(p) => p,
            Size::Scale(s) => s * font_size,
        }
    }
}

/// `'small'`, `'large'`, ... as a factor of the font size.
pub(crate) fn size_name(name: &str) -> Option<f64> {
    Some(match name {
        "xx-small" => 0.579,
        "x-small" => 0.694,
        "small" => 0.833,
        "medium" => 1.0,
        "large" => 1.2,
        "x-large" => 1.44,
        "xx-large" => 1.728,
        "larger" => 1.2,
        "smaller" => 0.833,
        _ => return None,
    })
}

impl Default for RcParams {
    fn default() -> Self {
        RcParams {
            font_size: 10.0,
            figsize: (6.4, 4.8),
            dpi: 100.0,
            savefig_dpi: None,
            line_width: 1.5,
            marker_size: 6.0,
            axes_grid: false,
            title_size: Size::Scale(1.2),
            label_size: Size::Scale(1.0),
            xtick_size: Size::Scale(1.0),
            ytick_size: Size::Scale(1.0),
            legend_size: Size::Scale(1.0),
            spine_top: true,
            spine_right: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LineStyle {
    Solid,
    Dashed,
    DashDot,
    Dotted,
    None,
}

impl LineStyle {
    pub(crate) fn parse(s: &str) -> Option<LineStyle> {
        Some(match s {
            "-" | "solid" => LineStyle::Solid,
            "--" | "dashed" => LineStyle::Dashed,
            "-." | "dashdot" => LineStyle::DashDot,
            ":" | "dotted" => LineStyle::Dotted,
            "" | " " | "None" | "none" => LineStyle::None,
            _ => return None,
        })
    }

    /// matplotlib's `get_linestyle()` text.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn code(self) -> &'static str {
        match self {
            LineStyle::Solid => "-",
            LineStyle::Dashed => "--",
            LineStyle::DashDot => "-.",
            LineStyle::Dotted => ":",
            LineStyle::None => "None",
        }
    }

    /// The dash pattern in points (scaled by the line width).
    pub(crate) fn dashes(self, lw: f64) -> Option<Vec<f64>> {
        let p: &[f64] = match self {
            LineStyle::Dashed => &[3.7, 1.6],
            LineStyle::DashDot => &[6.4, 1.6, 1.0, 1.6],
            LineStyle::Dotted => &[1.0, 1.65],
            _ => return None,
        };
        Some(p.iter().map(|x| x * lw).collect())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Marker {
    Point,
    Pixel,
    Circle,
    TriangleDown,
    TriangleUp,
    TriangleLeft,
    TriangleRight,
    Square,
    Pentagon,
    Star,
    Hexagon,
    Plus,
    X,
    Diamond,
    ThinDiamond,
    VLine,
    HLine,
}

impl Marker {
    pub(crate) fn parse(c: &str) -> Option<Marker> {
        Some(match c {
            "." => Marker::Point,
            "," => Marker::Pixel,
            "o" => Marker::Circle,
            "v" => Marker::TriangleDown,
            "^" => Marker::TriangleUp,
            "<" => Marker::TriangleLeft,
            ">" => Marker::TriangleRight,
            "s" => Marker::Square,
            "p" => Marker::Pentagon,
            "*" => Marker::Star,
            "h" | "H" => Marker::Hexagon,
            "+" => Marker::Plus,
            "x" => Marker::X,
            "D" => Marker::Diamond,
            "d" => Marker::ThinDiamond,
            "|" => Marker::VLine,
            "_" => Marker::HLine,
            _ => return None,
        })
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn code(self) -> &'static str {
        match self {
            Marker::Point => ".",
            Marker::Pixel => ",",
            Marker::Circle => "o",
            Marker::TriangleDown => "v",
            Marker::TriangleUp => "^",
            Marker::TriangleLeft => "<",
            Marker::TriangleRight => ">",
            Marker::Square => "s",
            Marker::Pentagon => "p",
            Marker::Star => "*",
            Marker::Hexagon => "h",
            Marker::Plus => "+",
            Marker::X => "x",
            Marker::Diamond => "D",
            Marker::ThinDiamond => "d",
            Marker::VLine => "|",
            Marker::HLine => "_",
        }
    }

    /// Drawn as strokes only (no face).
    pub(crate) fn unfilled(self) -> bool {
        matches!(
            self,
            Marker::Plus | Marker::X | Marker::VLine | Marker::HLine
        )
    }
}

/// Where an artist's coordinates live.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Coords {
    Data,
    /// 0…1 across the axes box.
    Axes,
}

#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    /// `axhline`: x in axes coordinates; `axvline`: y.
    pub xcoords: Coords,
    pub ycoords: Coords,
    pub color: Rgba,
    pub lw: f64,
    pub ls: LineStyle,
    pub marker: Option<Marker>,
    pub ms: f64,
    pub mfc: Rgba,
    pub mec: Rgba,
    pub mew: f64,
    pub alpha: Option<f64>,
    pub label: Option<String>,
    pub zorder: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Scatter {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    /// Marker areas in points².
    pub sizes: Vec<f64>,
    pub colors: Vec<Rgba>,
    /// `None`: the face colour.
    pub edge: Option<Rgba>,
    pub lw: f64,
    pub marker: Marker,
    pub alpha: Option<f64>,
    pub label: Option<String>,
    pub zorder: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub face: Rgba,
    pub edge: Option<Rgba>,
    pub lw: f64,
    pub alpha: Option<f64>,
    pub zorder: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Poly {
    /// A patch (`hist(histtype="stepfilled")`) rather than a collection
    /// (`fill_between`).
    #[cfg_attr(not(test), allow(dead_code))]
    pub patch: bool,
    pub points: Vec<(f64, f64)>,
    /// `Rgba::NONE` for an outline only (`histtype="step"`).
    pub face: Rgba,
    /// Outline colour and width.
    pub edge: Option<(Rgba, f64)>,
    /// Drawn back to the first point (not for `histtype="step"`).
    pub closed: bool,
    pub alpha: Option<f64>,
    pub label: Option<String>,
    pub zorder: f64,
}

/// Straight segments (error bars).
#[derive(Clone, Debug)]
pub(crate) struct Segments {
    pub segs: Vec<[(f64, f64); 2]>,
    pub color: Rgba,
    pub lw: f64,
    pub alpha: Option<f64>,
    pub zorder: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum HAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum VAlign {
    Top,
    Center,
    Baseline,
    Bottom,
    CenterBaseline,
}

#[derive(Clone, Debug)]
pub(crate) struct Text {
    pub x: f64,
    pub y: f64,
    pub coords: Coords,
    pub text: String,
    pub size: f64,
    pub color: Rgba,
    pub ha: HAlign,
    pub va: VAlign,
    pub rotation: f64,
    pub zorder: f64,
}

#[derive(Clone, Debug)]
pub(crate) enum Artist {
    Line(Line),
    Scatter(Scatter),
    Rect(Rect),
    Poly(Poly),
    Segments(Segments),
    Text(Text),
}

impl Artist {
    pub(crate) fn zorder(&self) -> f64 {
        match self {
            Artist::Line(a) => a.zorder,
            Artist::Scatter(a) => a.zorder,
            Artist::Rect(a) => a.zorder,
            Artist::Poly(a) => a.zorder,
            Artist::Segments(a) => a.zorder,
            Artist::Text(a) => a.zorder,
        }
    }
}

/// What a legend entry shows beside its label.
#[derive(Clone, Debug)]
pub(crate) enum Handle {
    Line(Line),
    Scatter(Scatter),
    Patch(Rgba, Option<Rgba>, Option<f64>),
    ErrorBar(Line),
}

#[derive(Clone, Debug)]
pub(crate) struct LegendSpec {
    /// 0 = best, 1 = upper right, … 10 = center.
    pub loc: u8,
    pub title: Option<String>,
    pub size: Option<f64>,
    pub frame: bool,
    pub ncols: usize,
    /// Labels given to `legend([...])`: the artists' labels replaced.
    pub labels: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Scale {
    Linear,
    Log,
}

/// One axis' settings.
#[derive(Clone, Debug)]
pub(crate) struct AxisSpec {
    pub label: Option<(String, Option<f64>)>,
    pub lim: (Option<f64>, Option<f64>),
    pub scale: Scale,
    /// Fixed tick positions (`set_xticks`).
    pub ticks: Option<Vec<f64>>,
    /// Fixed tick labels (`set_xticks(..., labels)` / `set_xticklabels`).
    pub ticklabels: Option<Vec<String>>,
    pub label_rotation: f64,
    pub label_size: Option<f64>,
    /// A categorical axis: the categories in order of first use.
    pub categories: Vec<String>,
    pub grid: bool,
    pub inverted: bool,
    /// Limits margins may not cross (bars, histograms: 0).
    pub sticky: Vec<f64>,
    /// Extra data range (boxplot positions ± 0.5).
    pub extra: Option<(f64, f64)>,
    /// Axes with the same id share their limits (`sharex`).
    pub share: Option<usize>,
    /// Tick labels left out (inner axes of shared subplots).
    pub hide_labels: bool,
}

impl AxisSpec {
    fn new(grid: bool) -> Self {
        AxisSpec {
            label: None,
            lim: (None, None),
            scale: Scale::Linear,
            ticks: None,
            ticklabels: None,
            label_rotation: 0.0,
            label_size: None,
            categories: Vec::new(),
            grid,
            inverted: false,
            sticky: Vec::new(),
            extra: None,
            share: None,
            hide_labels: false,
        }
    }
}

/// Where the axes sit in its figure.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Place {
    /// Cell `index` (0-based, row-major) of an `nrows` × `ncols` grid;
    /// `span` cells wide/high are not modelled.
    Grid {
        nrows: usize,
        ncols: usize,
        index: usize,
    },
    /// `[left, bottom, width, height]` in figure fractions.
    Rect([f64; 4]),
}

#[derive(Clone, Debug)]
pub(crate) struct AxesData {
    pub place: Place,
    pub artists: Vec<Artist>,
    /// Labelled containers (bars, error bars): legend entries after the
    /// artists, like matplotlib's `ax.containers`.
    pub containers: Vec<(String, Handle)>,
    /// Legend entries of artists, in creation order (index into
    /// `artists` and the handle).
    pub entries: Vec<(usize, String, Handle)>,
    pub title: Option<(String, Option<f64>)>,
    pub x: AxisSpec,
    pub y: AxisSpec,
    pub legend: Option<LegendSpec>,
    pub line_cycle: usize,
    pub patch_cycle: usize,
    pub axis_off: bool,
}

impl AxesData {
    pub(crate) fn new(place: Place, rc: &RcParams) -> Self {
        AxesData {
            place,
            artists: Vec::new(),
            containers: Vec::new(),
            entries: Vec::new(),
            title: None,
            x: AxisSpec::new(rc.axes_grid),
            y: AxisSpec::new(rc.axes_grid),
            legend: None,
            line_cycle: 0,
            patch_cycle: 0,
            axis_off: false,
        }
    }

    pub(crate) fn next_line_color(&mut self) -> Rgba {
        let c = super::colors::cycle(self.line_cycle);
        self.line_cycle += 1;
        c
    }

    pub(crate) fn next_patch_color(&mut self) -> Rgba {
        let c = super::colors::cycle(self.patch_cycle);
        self.patch_cycle += 1;
        c
    }

    /// Adds an artist (with its legend entry when it has a label that
    /// does not start with `_`).
    pub(crate) fn add(&mut self, artist: Artist, entry: Option<(String, Handle)>) {
        if let Some((label, handle)) = entry
            && !label.starts_with('_')
        {
            self.entries.push((self.artists.len(), label, handle));
        }
        self.artists.push(artist);
    }
}

pub(crate) type AxesRef = Rc<RefCell<AxesData>>;

/// Subplot parameters (figure fractions).
#[derive(Clone, Copy, Debug)]
pub(crate) struct SubplotPars {
    pub left: f64,
    pub right: f64,
    pub bottom: f64,
    pub top: f64,
    pub wspace: f64,
    pub hspace: f64,
}

impl Default for SubplotPars {
    fn default() -> Self {
        SubplotPars {
            left: 0.125,
            right: 0.9,
            bottom: 0.11,
            top: 0.88,
            wspace: 0.2,
            hspace: 0.2,
        }
    }
}

#[derive(Debug)]
pub(crate) struct FigureData {
    pub num: i64,
    /// Inches.
    pub size: (f64, f64),
    pub dpi: f64,
    pub axes: Vec<AxesRef>,
    /// Index into `axes` of `gca()`.
    pub current: Option<usize>,
    pub suptitle: Option<(String, Option<f64>)>,
    pub tight: bool,
    pub pars: SubplotPars,
}

pub(crate) type FigureRef = Rc<RefCell<FigureData>>;

/// pyplot's state: the open figures and the current one.
#[derive(Debug, Default)]
pub(crate) struct State {
    pub figures: Vec<FigureRef>,
    pub current: Option<FigureRef>,
    pub rc: RcParams,
}

impl FigureData {
    /// The points drawn as a marker each.
    pub(crate) fn markers(&self) -> usize {
        let of = |artist: &Artist| match artist {
            Artist::Scatter(s) => s.x.len(),
            Artist::Line(l) if l.marker.is_some() => l.x.len(),
            _ => 0,
        };
        self.axes
            .iter()
            .map(|ax| ax.borrow().artists.iter().map(of).sum::<usize>())
            .sum()
    }
}

impl State {
    pub(crate) fn new_figure(
        &mut self,
        num: Option<i64>,
        size: Option<(f64, f64)>,
        dpi: Option<f64>,
    ) -> FigureRef {
        if let Some(n) = num
            && let Some(f) = self.figures.iter().find(|f| f.borrow().num == n)
        {
            let f = f.clone();
            self.current = Some(f.clone());
            return f;
        }
        let next = self
            .figures
            .iter()
            .map(|f| f.borrow().num)
            .max()
            .unwrap_or(0)
            + 1;
        let fig = Rc::new(RefCell::new(FigureData {
            num: num.unwrap_or(next),
            size: size.unwrap_or(self.rc.figsize),
            dpi: dpi.unwrap_or(self.rc.dpi),
            axes: Vec::new(),
            current: None,
            suptitle: None,
            tight: false,
            pars: SubplotPars::default(),
        }));
        self.figures.push(fig.clone());
        self.current = Some(fig.clone());
        fig
    }

    pub(crate) fn gcf(&mut self) -> FigureRef {
        match &self.current {
            Some(f) => f.clone(),
            None => self.new_figure(None, None, None),
        }
    }

    pub(crate) fn close(&mut self, fig: &FigureRef) {
        self.figures.retain(|f| !Rc::ptr_eq(f, fig));
        if self.current.as_ref().is_some_and(|c| Rc::ptr_eq(c, fig)) {
            self.current = self.figures.last().cloned();
        }
    }
}

/// The axes in `fig` at grid cell (`nrows`, `ncols`, `index`), made if
/// it is not there yet (`plt.subplot` reuses it).
pub(crate) fn subplot(
    fig: &FigureRef,
    rc: &RcParams,
    nrows: usize,
    ncols: usize,
    index: usize,
    reuse: bool,
) -> AxesRef {
    let mut f = fig.borrow_mut();
    if reuse
        && let Some(i) = f.axes.iter().position(|a| {
            matches!(a.borrow().place, Place::Grid { nrows: r, ncols: c, index: k } if r == nrows && c == ncols && k == index)
        })
    {
        f.current = Some(i);
        return f.axes[i].clone();
    }
    let ax = Rc::new(RefCell::new(AxesData::new(
        Place::Grid {
            nrows,
            ncols,
            index,
        },
        rc,
    )));
    f.axes.push(ax.clone());
    f.current = Some(f.axes.len() - 1);
    ax
}
