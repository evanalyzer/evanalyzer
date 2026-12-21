//! # objects
//!
//! The Python side of a plot: `Figure`, `Axes`, the array `subplots`
//! returns, `rcParams` and the artists drawing calls return (which the
//! subset does not edit afterwards).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::api::{self, Bound, P, signature};
use super::layout;
use super::model::{
    AxesData, AxesRef, FigureRef, Place, RcParams, Size, State, size_name, subplot,
};
use crate::host::{Args, CallCtx, NativeError, NativeObject, Signature};
use crate::stdlib::str_value;
use crate::value::{ExcKind, Value};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) type StateRef = Rc<RefCell<State>>;

fn refuse(what: &str) -> NativeError {
    NativeError::new(
        ExcKind::NotImplementedError,
        format!("{what} is not in the matplotlib subset of internal scripts"),
    )
}

fn no_attr(t: &str, name: &str) -> NativeError {
    NativeError::new(
        ExcKind::AttributeError,
        format!(
            "'{t}' object has no attribute '{name}' (not in the matplotlib subset of internal scripts)"
        ),
    )
}

/// What a drawing call returns.
pub(crate) struct ArtistObj(pub(crate) String);

impl NativeObject for ArtistObj {
    fn type_name(&self) -> &str {
        &self.0
    }

    fn repr(&self) -> String {
        format!("<matplotlib {} object>", self.0)
    }

    fn call_method(
        &self,
        _ctx: &mut CallCtx<'_>,
        name: &str,
        _args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some(Err(no_attr(&self.0, name)))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ax.transAxes`: coordinates 0…1 across the axes.
pub(crate) struct TransformObj;

impl NativeObject for TransformObj {
    fn type_name(&self) -> &str {
        "Transform"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ------------------------------------------------------------ Axes

pub(crate) struct AxesObj {
    pub state: StateRef,
    pub fig: FigureRef,
    pub ax: AxesRef,
}

pub(crate) fn axes_value(state: &StateRef, fig: &FigureRef, ax: &AxesRef) -> Value {
    Value::Object(Rc::new(AxesObj {
        state: state.clone(),
        fig: fig.clone(),
        ax: ax.clone(),
    }))
}

/// The signature of an axes call (`None`: not an axes call).
pub(crate) fn axes_signature(name: &str) -> Option<Signature> {
    Some(match name {
        "plot" => api::plot_sig(),
        "scatter" => api::scatter_sig(),
        "bar" => api::bar_sig(false),
        "barh" => api::bar_sig(true),
        "hist" => api::hist_sig(),
        "boxplot" => api::boxplot_sig(),
        "errorbar" => api::errorbar_sig(),
        "fill_between" => api::fill_between_sig(),
        "axhline" => api::axline_sig(false),
        "axvline" => api::axline_sig(true),
        "text" => api::text_sig(),
        "legend" => api::legend_sig(),
        "set_title" => signature(&[("label", P::Req)], &[&["fontsize"]]),
        "set_xlabel" => signature(&[("xlabel", P::Req)], &[&["fontsize"]]),
        "set_ylabel" => signature(&[("ylabel", P::Req)], &[&["fontsize"]]),
        "set_xlim" => api::lim_sig("left", "right"),
        "set_ylim" => api::lim_sig("bottom", "top"),
        "set_xscale" | "set_yscale" => api::scale_sig(),
        "set_xticks" | "set_yticks" => api::ticks_sig(),
        "set_xticklabels" | "set_yticklabels" => api::ticklabels_sig(),
        "grid" => api::grid_sig(),
        "tick_params" => api::tick_params_sig(),
        "set" => signature(
            &[],
            &[&[
                "title", "xlabel", "ylabel", "xlim", "ylim", "xscale", "yscale",
            ]],
        ),
        "axis" => signature(&[("arg", P::Opt)], &[]),
        "invert_xaxis" | "invert_yaxis" | "set_axis_off" | "set_axis_on" | "get_xlim"
        | "get_ylim" | "get_title" | "get_xlabel" | "get_ylabel" => signature(&[], &[]),
        _ => return None,
    })
}

fn label_of(
    b: &Bound,
    name: &str,
    rc: &RcParams,
) -> Result<Option<(String, Option<f64>)>, NativeError> {
    Ok(b.text(&[name])?
        .map(|t| (t, api::font_size(b.get("fontsize"), rc).ok().flatten())))
}

/// One axes call (shared by `ax.name(...)` and `plt.name(...)`).
pub(crate) fn axes_call(
    ctx: &mut CallCtx<'_>,
    state: &StateRef,
    fig: &FigureRef,
    ax: &AxesRef,
    name: &str,
    args: Args,
) -> Result<Value, NativeError> {
    let sig = axes_signature(name).ok_or_else(|| no_attr("Axes", name))?;
    let b = Bound::new(args, &sig, name)?;
    let rc = state.borrow().rc.clone();
    // Getters lay the figure out (the data may have changed).
    match name {
        "get_xlim" | "get_ylim" => {
            let f = fig.borrow();
            let a = ax.borrow();
            let l = layout::axes_layout(&a, &f, &f.pars, &rc);
            let lim = if name == "get_xlim" { l.x.lim } else { l.y.lim };
            return Ok(Value::tuple(vec![Value::Float(lim.0), Value::Float(lim.1)]));
        }
        "get_title" | "get_xlabel" | "get_ylabel" => {
            let a = ax.borrow();
            let t = match name {
                "get_title" => &a.title,
                "get_xlabel" => &a.x.label,
                _ => &a.y.label,
            };
            return Ok(str_value(t.as_ref().map_or("", |t| t.0.as_str())));
        }
        _ => {}
    }
    let mut a = ax.borrow_mut();
    let a = &mut *a;
    match name {
        "plot" => api::plot(ctx, a, &rc, &b),
        "scatter" => api::scatter(ctx, a, &rc, &b),
        "bar" => api::bar(ctx, a, &rc, &b, false),
        "barh" => api::bar(ctx, a, &rc, &b, true),
        "hist" => api::hist(ctx, a, &rc, &b),
        "boxplot" => api::boxplot(ctx, a, &rc, &b),
        "errorbar" => api::errorbar(ctx, a, &rc, &b),
        "fill_between" => api::fill_between(ctx, a, &rc, &b),
        "axhline" => api::axline(ctx, a, &rc, &b, false),
        "axvline" => api::axline(ctx, a, &rc, &b, true),
        "text" => api::text(ctx, a, &rc, &b),
        "legend" => api::legend(ctx, a, &rc, &b),
        "set_title" => {
            a.title = label_of(&b, "label", &rc)?;
            Ok(Value::None)
        }
        "set_xlabel" => {
            a.x.label = label_of(&b, "xlabel", &rc)?;
            Ok(Value::None)
        }
        "set_ylabel" => {
            a.y.label = label_of(&b, "ylabel", &rc)?;
            Ok(Value::None)
        }
        "set_xlim" => api::set_lim(ctx, &mut a.x, &b, "left", "right"),
        "set_ylim" => api::set_lim(ctx, &mut a.y, &b, "bottom", "top"),
        "set_xscale" => api::set_scale(&mut a.x, &b),
        "set_yscale" => api::set_scale(&mut a.y, &b),
        "set_xticks" => api::set_ticks(ctx, &mut a.x, &rc, &b),
        "set_yticks" => api::set_ticks(ctx, &mut a.y, &rc, &b),
        "set_xticklabels" | "set_yticklabels" => {
            let axis = if name == "set_xticklabels" {
                &mut a.x
            } else {
                &mut a.y
            };
            let labels: Vec<String> = api::values(ctx, b.get("labels").unwrap_or(&Value::None))?
                .iter()
                .map(crate::format::to_str)
                .collect();
            if axis.ticks.is_none() && axis.categories.is_empty() {
                return Err(refuse(
                    "set_xticklabels without set_xticks (labels on automatic ticks)",
                ));
            }
            axis.ticklabels = Some(labels);
            if let Some(r) = b.f64(&["rotation"])? {
                axis.label_rotation = r;
            }
            if let Some(s) = api::font_size(b.get("fontsize"), &rc)? {
                axis.label_size = Some(s);
            }
            Ok(Value::None)
        }
        "grid" => api::grid(a, &b),
        "tick_params" => api::tick_params(a, &rc, &b),
        "invert_xaxis" => {
            a.x.inverted = !a.x.inverted;
            Ok(Value::None)
        }
        "invert_yaxis" => {
            a.y.inverted = !a.y.inverted;
            Ok(Value::None)
        }
        "set_axis_off" => {
            a.axis_off = true;
            Ok(Value::None)
        }
        "set_axis_on" => {
            a.axis_off = false;
            Ok(Value::None)
        }
        "axis" => match b.text(&["arg"])?.as_deref() {
            Some("off") => {
                a.axis_off = true;
                Ok(Value::None)
            }
            Some("on") => {
                a.axis_off = false;
                Ok(Value::None)
            }
            Some(o) => Err(refuse(&format!("axis('{o}')"))),
            None => Err(refuse("axis() without an argument")),
        },
        "set" => {
            if let Some(t) = b.text(&["title"])? {
                a.title = Some((t, None));
            }
            if let Some(t) = b.text(&["xlabel"])? {
                a.x.label = Some((t, None));
            }
            if let Some(t) = b.text(&["ylabel"])? {
                a.y.label = Some((t, None));
            }
            for (key, x) in [("xlim", true), ("ylim", false)] {
                if let Some(v) = b.get(key) {
                    let lim_b =
                        Bound::new(Args::new(vec![v.clone()]), &api::lim_sig("a", "b"), key)?;
                    api::set_lim(ctx, if x { &mut a.x } else { &mut a.y }, &lim_b, "a", "b")?;
                }
            }
            for (key, x) in [("xscale", true), ("yscale", false)] {
                if let Some(v) = b.get(key) {
                    let sb = Bound::new(Args::new(vec![v.clone()]), &api::scale_sig(), key)?;
                    api::set_scale(if x { &mut a.x } else { &mut a.y }, &sb)?;
                }
            }
            Ok(Value::None)
        }
        _ => Err(no_attr("Axes", name)),
    }
}

impl NativeObject for AxesObj {
    fn type_name(&self) -> &str {
        "Axes"
    }

    fn repr(&self) -> String {
        "<Axes: >".into()
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        match name {
            "transAxes" => Some(Value::Object(Rc::new(TransformObj))),
            "figure" => Some(figure_value(&self.state, &self.fig)),
            _ => None,
        }
    }

    fn call_method(
        &self,
        ctx: &mut CallCtx<'_>,
        name: &str,
        args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some(axes_call(ctx, &self.state, &self.fig, &self.ax, name, args))
    }

    fn has_method(&self, name: &str) -> bool {
        crate::members::has_member(crate::ScriptType::Axes, name)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ------------------------------------------------------------ axes array

/// What `subplots(2, 2)` returns: indexed `[i]`, `[i, j]`, iterated,
/// `.flat` / `.flatten()` / `.ravel()`.
pub(crate) struct AxesArray {
    pub rows: usize,
    pub cols: usize,
    /// One dimension (a single row or column, squeezed).
    pub flat_shape: bool,
    pub items: Vec<Value>,
}

impl AxesArray {
    fn row(&self, i: usize) -> Value {
        Value::Object(Rc::new(AxesArray {
            rows: 1,
            cols: self.cols,
            flat_shape: true,
            items: self.items[i * self.cols..(i + 1) * self.cols].to_vec(),
        }))
    }

    fn index(&self, v: &Value, n: usize) -> Result<usize, NativeError> {
        let i = v
            .as_int()
            .ok_or_else(|| NativeError::type_error("only integers index the axes"))?;
        let k = if i < 0 { i + n as i64 } else { i };
        if !(0..n as i64).contains(&k) {
            return Err(NativeError::index_error(format!(
                "index {i} is out of bounds for axis 0 with size {n}"
            )));
        }
        Ok(k as usize)
    }

    fn flat(&self) -> Value {
        Value::Object(Rc::new(AxesArray {
            rows: 1,
            cols: self.items.len(),
            flat_shape: true,
            items: self.items.clone(),
        }))
    }
}

impl NativeObject for AxesArray {
    fn type_name(&self) -> &str {
        "ndarray"
    }

    fn repr(&self) -> String {
        if self.flat_shape {
            format!(
                "array([{}], dtype=object)",
                vec!["<Axes: >"; self.items.len()].join(", ")
            )
        } else {
            let rows: Vec<String> = (0..self.rows)
                .map(|_| format!("[{}]", vec!["<Axes: >"; self.cols].join(", ")))
                .collect();
            format!("array([{}], dtype=object)", rows.join(",\n       "))
        }
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        match name {
            "flat" => Some(self.flat()),
            "shape" => Some(if self.flat_shape {
                Value::tuple(vec![Value::Int(self.items.len() as i64)])
            } else {
                Value::tuple(vec![
                    Value::Int(self.rows as i64),
                    Value::Int(self.cols as i64),
                ])
            }),
            "size" => Some(Value::Int(self.items.len() as i64)),
            _ => None,
        }
    }

    fn get_item(&self, key: &Value) -> Option<Result<Value, NativeError>> {
        Some((|| {
            if self.flat_shape {
                return Ok(self.items[self.index(key, self.items.len())?].clone());
            }
            match key {
                Value::Tuple(t) if t.len() == 2 => {
                    let i = self.index(&t[0], self.rows)?;
                    let j = self.index(&t[1], self.cols)?;
                    Ok(self.items[i * self.cols + j].clone())
                }
                k => Ok(self.row(self.index(k, self.rows)?)),
            }
        })())
    }

    fn iter(&self) -> Option<Result<Vec<Value>, NativeError>> {
        Some(Ok(if self.flat_shape {
            self.items.clone()
        } else {
            (0..self.rows).map(|i| self.row(i)).collect()
        }))
    }

    fn len(&self) -> Option<usize> {
        Some(if self.flat_shape {
            self.items.len()
        } else {
            self.rows
        })
    }

    fn call_method(
        &self,
        _ctx: &mut CallCtx<'_>,
        name: &str,
        _args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some(match name {
            "flatten" | "ravel" => Ok(self.flat()),
            "tolist" => Ok(Value::list(if self.flat_shape {
                self.items.clone()
            } else {
                (0..self.rows)
                    .map(|i| Value::list(self.items[i * self.cols..(i + 1) * self.cols].to_vec()))
                    .collect()
            })),
            _ => Err(no_attr("ndarray", name)),
        })
    }

    fn has_method(&self, name: &str) -> bool {
        crate::members::has_member(crate::ScriptType::AxesArray, name)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ------------------------------------------------------------ Figure

pub(crate) struct FigureObj {
    pub state: StateRef,
    pub fig: FigureRef,
}

pub(crate) fn figure_value(state: &StateRef, fig: &FigureRef) -> Value {
    Value::Object(Rc::new(FigureObj {
        state: state.clone(),
        fig: fig.clone(),
    }))
}

/// `(nrows, ncols, index)` from `add_subplot(2, 2, 1)` / `add_subplot(221)`.
pub(crate) fn subplot_spec(args: &[Value]) -> Result<(usize, usize, usize), NativeError> {
    let ints: Vec<i64> = args
        .iter()
        .map(|v| {
            v.as_int()
                .ok_or_else(|| NativeError::type_error("subplot needs integers"))
        })
        .collect::<Result<_, _>>()?;
    let (r, c, i) = match ints.as_slice() {
        [] => (1, 1, 1),
        [n] if (111..=999).contains(n) => (n / 100, (n / 10) % 10, n % 10),
        [r, c, i] => (*r, *c, *i),
        _ => {
            return Err(NativeError::value_error(
                "subplot takes (nrows, ncols, index) or a three-digit number",
            ));
        }
    };
    if r < 1 || c < 1 || i < 1 || i > r * c {
        return Err(NativeError::value_error(format!(
            "num must be an integer with 1 <= num <= {}, not {i}",
            r * c
        )));
    }
    Ok((r as usize, c as usize, (i - 1) as usize))
}

pub(crate) fn figure_signature(name: &str) -> Option<Signature> {
    Some(match name {
        "add_subplot" => signature(&[("args", P::Var)], &[]),
        "add_axes" => signature(&[("rect", P::Req)], &[]),
        "savefig" => savefig_sig(),
        "suptitle" => signature(&[("t", P::Req)], &[&["fontsize"]]),
        "tight_layout" => signature(&[], &[]),
        "set_size_inches" => signature(&[("w", P::Req), ("h", P::Opt)], &[]),
        "gca" => signature(&[], &[]),
        "subplots_adjust" => adjust_sig(),
        _ => return None,
    })
}

pub(crate) fn savefig_sig() -> Signature {
    signature(
        &[("fname", P::Req)],
        &[&["dpi", "format", "bbox_inches", "pad_inches", "transparent"]],
    )
}

pub(crate) fn adjust_sig() -> Signature {
    signature(
        &[
            ("left", P::Opt),
            ("bottom", P::Opt),
            ("right", P::Opt),
            ("top", P::Opt),
            ("wspace", P::Opt),
            ("hspace", P::Opt),
        ],
        &[],
    )
}

pub(crate) fn figure_call(
    ctx: &mut CallCtx<'_>,
    state: &StateRef,
    fig: &FigureRef,
    name: &str,
    args: Args,
) -> Result<Value, NativeError> {
    let sig = figure_signature(name).ok_or_else(|| no_attr("Figure", name))?;
    let b = Bound::new(args, &sig, name)?;
    let rc = state.borrow().rc.clone();
    match name {
        "add_subplot" => {
            let (r, c, i) = subplot_spec(&b.rest("args"))?;
            let ax = subplot(fig, &rc, r, c, i, false);
            Ok(axes_value(state, fig, &ax))
        }
        "add_axes" => {
            let r = api::values(ctx, b.get("rect").unwrap_or(&Value::None))?;
            let r: Vec<f64> = r.iter().filter_map(Value::as_f64).collect();
            if r.len() != 4 {
                return Err(NativeError::value_error(
                    "add_axes needs [left, bottom, width, height]",
                ));
            }
            let ax = Rc::new(RefCell::new(AxesData::new(
                Place::Rect([r[0], r[1], r[2], r[3]]),
                &rc,
            )));
            let mut f = fig.borrow_mut();
            f.axes.push(ax.clone());
            f.current = Some(f.axes.len() - 1);
            drop(f);
            Ok(axes_value(state, fig, &ax))
        }
        "savefig" => super::savefig(ctx, &rc, fig, &b),
        "suptitle" => {
            fig.borrow_mut().suptitle = Some((
                b.text(&["t"])?.unwrap_or_default(),
                api::font_size(b.get("fontsize"), &rc)?,
            ));
            Ok(Value::None)
        }
        "tight_layout" => {
            fig.borrow_mut().tight = true;
            Ok(Value::None)
        }
        "set_size_inches" => {
            let (w, h) = match (b.get("w"), b.f64(&["h"])?) {
                (Some(v @ (Value::Tuple(_) | Value::List(_))), None) => {
                    let v: Vec<f64> = api::values(ctx, v)?
                        .iter()
                        .filter_map(Value::as_f64)
                        .collect();
                    (
                        v.first().copied().unwrap_or(6.4),
                        v.get(1).copied().unwrap_or(4.8),
                    )
                }
                (_, h) => (
                    b.f64(&["w"])?.unwrap_or(6.4),
                    h.unwrap_or(fig.borrow().size.1),
                ),
            };
            fig.borrow_mut().size = (w, h);
            Ok(Value::None)
        }
        "gca" => Ok(gca(state, fig)),
        "subplots_adjust" => {
            let mut f = fig.borrow_mut();
            for (k, slot) in [
                ("left", 0),
                ("bottom", 1),
                ("right", 2),
                ("top", 3),
                ("wspace", 4),
                ("hspace", 5),
            ] {
                if let Some(v) = b.f64(&[k])? {
                    let p = &mut f.pars;
                    *[
                        &mut p.left,
                        &mut p.bottom,
                        &mut p.right,
                        &mut p.top,
                        &mut p.wspace,
                        &mut p.hspace,
                    ][slot] = v;
                }
            }
            Ok(Value::None)
        }
        _ => Err(no_attr("Figure", name)),
    }
}

/// The current axes of `fig` (made when there is none).
pub(crate) fn gca(state: &StateRef, fig: &FigureRef) -> Value {
    let ax = current_axes(state, fig);
    axes_value(state, fig, &ax)
}

pub(crate) fn current_axes(state: &StateRef, fig: &FigureRef) -> AxesRef {
    let cur = {
        let f = fig.borrow();
        f.current.map(|i| f.axes[i].clone())
    };
    match cur {
        Some(a) => a,
        None => {
            let rc = state.borrow().rc.clone();
            subplot(fig, &rc, 1, 1, 0, true)
        }
    }
}

impl NativeObject for FigureObj {
    fn type_name(&self) -> &str {
        "Figure"
    }

    fn repr(&self) -> String {
        let f = self.fig.borrow();
        format!(
            "<Figure size {}x{} with {} Axes>",
            (f.size.0 * f.dpi) as i64,
            (f.size.1 * f.dpi) as i64,
            f.axes.len()
        )
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        let f = self.fig.borrow();
        match name {
            "axes" => Some(Value::list(
                f.axes
                    .iter()
                    .map(|a| axes_value(&self.state, &self.fig, a))
                    .collect(),
            )),
            "dpi" => Some(Value::Float(f.dpi)),
            "number" => Some(Value::Int(f.num)),
            _ => None,
        }
    }

    fn call_method(
        &self,
        ctx: &mut CallCtx<'_>,
        name: &str,
        args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some(figure_call(ctx, &self.state, &self.fig, name, args))
    }

    fn has_method(&self, name: &str) -> bool {
        crate::members::has_member(crate::ScriptType::Figure, name)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ------------------------------------------------------------ rcParams

pub(crate) struct RcObj(pub(crate) StateRef);

fn size_value(s: Size) -> Value {
    match s {
        Size::Points(p) => Value::Float(p),
        Size::Scale(f) => str_value(match f {
            1.2 => "large",
            0.833 => "small",
            1.44 => "x-large",
            _ => "medium",
        }),
    }
}

fn size_arg(v: &Value) -> Result<Size, NativeError> {
    match v {
        Value::Str(s) => size_name(s)
            .map(Size::Scale)
            .ok_or_else(|| NativeError::value_error(format!("'{s}' is not a valid font size"))),
        other => other
            .as_f64()
            .map(Size::Points)
            .ok_or_else(|| NativeError::type_error("a font size is a number or a size name")),
    }
}

const RC_KEYS: [&str; 16] = [
    "font.size",
    "font.family",
    "figure.figsize",
    "figure.dpi",
    "savefig.dpi",
    "lines.linewidth",
    "lines.markersize",
    "axes.grid",
    "axes.titlesize",
    "axes.labelsize",
    "xtick.labelsize",
    "ytick.labelsize",
    "legend.fontsize",
    "axes.spines.top",
    "axes.spines.right",
    "figure.autolayout",
];

fn unknown_key(key: &str) -> NativeError {
    NativeError::new(
        ExcKind::KeyError,
        format!(
            "'{key}' is not a matplotlib setting of internal scripts (known: {})",
            RC_KEYS.join(", ")
        ),
    )
}

impl RcObj {
    fn get(&self, key: &str) -> Result<Value, NativeError> {
        let st = self.0.borrow();
        let rc = &st.rc;
        Ok(match key {
            "font.size" => Value::Float(rc.font_size),
            "font.family" => Value::list(vec![str_value("sans-serif")]),
            "figure.figsize" => {
                Value::list(vec![Value::Float(rc.figsize.0), Value::Float(rc.figsize.1)])
            }
            "figure.dpi" => Value::Float(rc.dpi),
            "savefig.dpi" => rc
                .savefig_dpi
                .map_or_else(|| str_value("figure"), Value::Float),
            "lines.linewidth" => Value::Float(rc.line_width),
            "lines.markersize" => Value::Float(rc.marker_size),
            "axes.grid" => Value::Bool(rc.axes_grid),
            "axes.titlesize" => size_value(rc.title_size),
            "axes.labelsize" => size_value(rc.label_size),
            "xtick.labelsize" => size_value(rc.xtick_size),
            "ytick.labelsize" => size_value(rc.ytick_size),
            "legend.fontsize" => size_value(rc.legend_size),
            "axes.spines.top" => Value::Bool(rc.spine_top),
            "axes.spines.right" => Value::Bool(rc.spine_right),
            "figure.autolayout" => Value::Bool(false),
            _ => return Err(unknown_key(key)),
        })
    }

    fn set(&self, ctx: &mut CallCtx<'_>, key: &str, v: &Value) -> Result<(), NativeError> {
        let simple = match v {
            Value::List(_) | Value::Tuple(_) => Value::tuple(ctx.collect(v)?),
            other => other.clone(),
        };
        set_simple(self, key, &simple)
    }
}

impl NativeObject for RcObj {
    fn type_name(&self) -> &str {
        "RcParams"
    }

    fn get_item(&self, key: &Value) -> Option<Result<Value, NativeError>> {
        Some(self.get(&crate::format::to_str(key)))
    }

    fn set_item(&self, key: Value, value: Value) -> Option<Result<(), NativeError>> {
        // No context here: lists are read without callbacks.
        let key = crate::format::to_str(&key);
        let simple = match &value {
            Value::List(l) => Value::tuple(l.borrow().clone()),
            v => v.clone(),
        };
        Some(set_simple(self, &key, &simple))
    }

    fn call_method(
        &self,
        ctx: &mut CallCtx<'_>,
        name: &str,
        args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some((|| match name {
            "update" => {
                let b = Bound::new(args, &signature(&[("other", P::Req)], &[]), "update")?;
                let Some(Value::Dict(d)) = b.get("other") else {
                    return Err(NativeError::type_error("rcParams.update() takes a dict"));
                };
                let items: Vec<(Value, Value)> = d.borrow().map.values().cloned().collect();
                for (k, v) in items {
                    self.set(ctx, &crate::format::to_str(&k), &v)?;
                }
                Ok(Value::None)
            }
            "get" => {
                let b = Bound::new(
                    args,
                    &signature(&[("key", P::Req), ("default", P::Opt)], &[]),
                    "get",
                )?;
                let key = b.text(&["key"])?.unwrap_or_default();
                Ok(self
                    .get(&key)
                    .unwrap_or_else(|_| b.get("default").cloned().unwrap_or(Value::None)))
            }
            _ => Err(no_attr("RcParams", name)),
        })())
    }

    fn contains(&self, x: &Value) -> Option<Result<bool, NativeError>> {
        Some(Ok(RC_KEYS.contains(&crate::format::to_str(x).as_str())))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `rcParams[key] = value` without a call context (tuples for lists).
fn set_simple(rc: &RcObj, key: &str, v: &Value) -> Result<(), NativeError> {
    if key == "figure.figsize" || key == "font.family" {
        let items: Vec<Value> = match v {
            Value::Tuple(t) => t.to_vec(),
            other => vec![other.clone()],
        };
        let mut st = rc.0.borrow_mut();
        if key == "font.family" {
            let ok = items
                .iter()
                .any(|n| matches!(n.as_str(), Some("sans-serif" | "DejaVu Sans")));
            return if ok {
                Ok(())
            } else {
                Err(refuse("A font other than DejaVu Sans"))
            };
        }
        let f: Vec<f64> = items.iter().filter_map(Value::as_f64).collect();
        if f.len() != 2 {
            return Err(NativeError::value_error(
                "figure.figsize needs (width, height)",
            ));
        }
        st.rc.figsize = (f[0], f[1]);
        return Ok(());
    }
    let num = |v: &Value| {
        v.as_f64().ok_or_else(|| {
            NativeError::value_error(format!(
                "Key {key}: could not convert {} to float",
                crate::format::repr(v)
            ))
        })
    };
    let mut st = rc.0.borrow_mut();
    let r = &mut st.rc;
    match key {
        "font.size" => r.font_size = num(v)?,
        "figure.dpi" => r.dpi = num(v)?,
        "savefig.dpi" => {
            r.savefig_dpi = if v.as_str() == Some("figure") {
                None
            } else {
                Some(num(v)?)
            }
        }
        "lines.linewidth" => r.line_width = num(v)?,
        "lines.markersize" => r.marker_size = num(v)?,
        "axes.grid" => r.axes_grid = v.truthy(),
        "axes.titlesize" => r.title_size = size_arg(v)?,
        "axes.labelsize" => r.label_size = size_arg(v)?,
        "xtick.labelsize" => r.xtick_size = size_arg(v)?,
        "ytick.labelsize" => r.ytick_size = size_arg(v)?,
        "legend.fontsize" => r.legend_size = size_arg(v)?,
        "axes.spines.top" => r.spine_top = v.truthy(),
        "axes.spines.right" => r.spine_right = v.truthy(),
        "figure.autolayout" => {
            if v.truthy() {
                return Err(refuse("figure.autolayout (call tight_layout())"));
            }
        }
        _ => return Err(unknown_key(key)),
    }
    Ok(())
}
