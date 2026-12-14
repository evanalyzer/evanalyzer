//! # matplotlib tests
//!
//! The matplotlib subset: the recorded figure model (limits, ticks and
//! labels where matplotlib puts them), the refusals, and that `savefig`
//! writes SVG itself and hands PNG to the host.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::host::{Doc, ModuleDef, ParamSpec, Signature};
use crate::{
    Host, Modules, NativeError, RunOptions, StdlibOptions, compile, register_matplotlib,
    register_pandas, register_stdlib,
};
use std::any::Any;
use std::collections::BTreeMap;

#[derive(Default)]
struct PlotHost {
    out: String,
    files: BTreeMap<String, Vec<u8>>,
    /// (width, height, dpi) of every PNG asked for.
    pngs: Vec<(u32, u32, f64)>,
    warnings: Vec<String>,
    /// What `plt.show()` showed; `None`: this host shows no figures.
    shown: Option<Vec<crate::Figure>>,
    /// Where files are read.
    dir: Option<std::path::PathBuf>,
}

impl Host for PlotHost {
    fn print(&mut self, text: &str, _line: u32) {
        self.out.push_str(text);
    }

    fn warn(&mut self, text: &str, _line: u32) {
        self.warnings.push(text.to_string());
    }

    fn shows_figures(&self) -> bool {
        self.shown.is_some()
    }

    fn show_figure(&mut self, figure: crate::Figure) {
        self.shown.get_or_insert_default().push(figure);
    }

    fn read_file(&mut self, path: &str) -> Result<Vec<u8>, NativeError> {
        let dir = self.dir.as_ref().ok_or_else(|| crate::no_files(path))?;
        std::fs::read(dir.join(path)).map_err(|e| NativeError::runtime_error(e.to_string()))
    }

    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), NativeError> {
        self.files.insert(path.to_string(), data.to_vec());
        Ok(())
    }

    fn render_png(
        &mut self,
        _svg: &str,
        width: u32,
        height: u32,
        dpi: f64,
    ) -> Result<Vec<u8>, NativeError> {
        self.pngs.push((width, height, dpi));
        Ok(b"PNG".to_vec())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The modules with `figdump.dump(fig)` (the figure model as text).
pub(super) fn modules() -> Modules {
    let mut m = Modules::new();
    register_stdlib(
        &mut m,
        &StdlibOptions {
            argv: vec!["t.py".into()],
        },
    );
    register_pandas(&mut m);
    register_matplotlib(&mut m);
    let mut d = ModuleDef::new("figdump");
    d.function(
        "dump",
        Signature::new(vec![ParamSpec::required("fig")]),
        Doc::default(),
        |ctx, args| {
            let text = crate::matplotlib::dump_value(&args.positional[0])
                .ok_or_else(|| NativeError::type_error("dump() needs a Figure"))?;
            let line = ctx.line();
            ctx.host_dyn().print(&text, line);
            Ok(crate::Value::None)
        },
    );
    m.register(d);
    m
}

fn run_host(src: &str) -> PlotHost {
    let m = modules();
    let src = format!("import matplotlib.pyplot as plt\nimport figdump\n{src}");
    let p = compile(&src, &m).unwrap_or_else(|d| panic!("{d:?}"));
    let mut h = PlotHost::default();
    if let Err(e) = p.run(&mut h, &m, &RunOptions::default()) {
        panic!("{e}\noutput so far:\n{}", h.out);
    }
    h
}

fn run(src: &str) -> String {
    run_host(src).out
}

fn run_err(src: &str) -> String {
    let m = modules();
    let src = format!("import matplotlib.pyplot as plt\n{src}");
    match compile(&src, &m) {
        Ok(p) => {
            let mut h = PlotHost::default();
            p.run(&mut h, &m, &RunOptions::default())
                .expect_err("the script fails")
                .to_string()
        }
        Err(d) => d
            .iter()
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
            .join("; "),
    }
}

fn has(out: &str, lines: &[&str]) {
    for l in lines {
        assert!(
            out.lines().any(|x| x.trim() == *l),
            "missing line {l:?} in\n{out}"
        );
    }
}

#[test]
fn a_line_and_bars_get_matplotlib_margins_ticks_and_legend() {
    let out = run(r#"
fig, ax = plt.subplots()
ax.plot([1, 2, 3, 4], [1, 4, 9, 16], "o-", label="squares")
ax.bar([1, 2, 3], [3, 5, 2], label="bars")
ax.set_title("A title")
ax.set_xlabel("x")
ax.legend()
figdump.dump(fig)
"#);
    has(
        &out,
        &[
            "figure 6.4x4.8 dpi=100 axes=1",
            "title 'A title'",
            "xlim 0.43 4.17 linear",
            // Bars stick to 0: no margin below.
            "ylim 0 16.8 linear",
            "xticks 0.5:'0.5' 1:'1.0' 1.5:'1.5' 2:'2.0' 2.5:'2.5' 3:'3.0' 3.5:'3.5' 4:'4.0'",
            "yticks 0:'0' 2:'2' 4:'4' 6:'6' 8:'8' 10:'10' 12:'12' 14:'14' 16:'16'",
            "line color=#1f77b4 ls=- marker=o lw=1.5 label='squares' x=[1, 2, 3, 4] y=[1, 4, 9, 16]",
            // Bars have their own colour cycle, so they start at C0 too.
            "rect color=#1f77b4 x=0.6 y=0 w=0.8 h=3",
            "legend 'squares':line 'bars':patch",
        ],
    );
}

#[test]
fn log_axes_offsets_histograms_and_boxes_are_laid_out_like_matplotlib() {
    let out = run(r#"
fig, axs = plt.subplots(2, 2)
axs[0, 1].scatter([0.001, 0.002], [100000, 2000000])
axs[1, 0].hist([1, 2, 2, 3, 3, 3, 4], bins=3)
axs[1, 1].boxplot([[1, 2, 3, 4, 10], [2, 3, 4]])
axs[0, 0].set_yscale("log")
axs[0, 0].plot([1, 10, 100, 1000])
figdump.dump(fig)
"#);
    has(
        &out,
        &[
            "figure 6.4x4.8 dpi=100 axes=4",
            "ylim 0.707946 1412.54 log",
            "yticks 1:'$\\\\mathdefault{10^{0}}$' 10:'$\\\\mathdefault{10^{1}}$' 100:'$\\\\mathdefault{10^{2}}$' 1000:'$\\\\mathdefault{10^{3}}$'",
            "xticks 0.001:'0.00100' 0.00125:'0.00125' 0.0015:'0.00150' 0.00175:'0.00175' 0.002:'0.00200'",
            // The 1e6 goes into the offset text, the labels keep one digit.
            "yticks 500000:'0.5' 1e+06:'1.0' 1.5e+06:'1.5' 2e+06:'2.0'",
            "rect color=#1f77b4 x=3 y=0 w=1 h=4",
            "xlim 0.5 2.5 linear",
            // Box 0.15 wide, caps half of that, the whisker ends at the last value within 1.5 IQR.
            "line color=#000000 ls=- marker=None lw=1 label=None x=[0.925, 1.075, 1.075, 0.925, 0.925] y=[2, 2, 4, 4, 2]",
            "line color=#000000 ls=- marker=None lw=1 label=None x=[0.9625, 1.0375] y=[4, 4]",
            "line color=#ff7f0e ls=- marker=None lw=1 label=None x=[0.925, 1.075] y=[3, 3]",
            "line color=#000000 ls=None marker=o lw=1 label=None x=[1] y=[10]",
        ],
    );
}

#[test]
fn savefig_writes_svg_itself_and_asks_the_host_for_png() {
    let h = run_host(
        r#"
plt.plot([1, 2, 3])
plt.title("t")
plt.savefig("a.svg")
plt.savefig("b.png")
plt.savefig("c.png", dpi=200)
fig = plt.figure(figsize=(3, 2))
fig.savefig("d.png", dpi=50)
"#,
    );
    let svg = String::from_utf8(h.files["a.svg"].clone()).unwrap();
    assert!(
        svg.contains("<svg") && svg.contains("viewBox=\"0 0 460.8 345.6\""),
        "{}",
        &svg[..svg.len().min(300)]
    );
    assert_eq!(
        h.pngs,
        vec![(640, 480, 100.0), (1280, 960, 200.0), (150, 100, 50.0)]
    );
    assert_eq!(h.files["b.png"], b"PNG");
    assert!(h.files.contains_key("d.png"));
}

#[test]
fn show_gives_the_open_figures_to_a_host_that_shows_them_and_closes_them() {
    let run = |src: &str, shown| {
        let src = format!("import matplotlib.pyplot as plt\n{src}");
        let mut h = PlotHost {
            shown,
            ..PlotHost::default()
        };
        let m = modules();
        let result = compile(&src, &m)
            .unwrap()
            .run(&mut h, &m, &RunOptions::default());
        (h, result)
    };
    let src = r#"
fig = plt.figure(2, figsize=(3, 2))
plt.title("second")
plt.figure(1)
plt.title("first")
plt.show()
plt.show()
plt.title("third")
plt.show()
fig.savefig("later.svg")
plt.title("never shown")
"#;
    let (h, result) = run(src, Some(Vec::new()));
    result.unwrap();
    let shown = h.shown.unwrap();
    assert_eq!(
        shown
            .iter()
            .map(|f| (f.width.round(), f.height.round(), f.dpi))
            .collect::<Vec<_>>(),
        [
            (461.0, 346.0, 100.0),
            (216.0, 144.0, 100.0),
            (461.0, 346.0, 100.0)
        ]
    );
    for (figure, title) in shown.iter().zip(["first", "second", "third"]) {
        assert!(figure.svg.contains(title), "{title}");
    }
    assert!(h.files.contains_key("later.svg"));

    // An export script: nothing happens, its figures stay open.
    let (h, result) = run("plt.title('kept')\nplt.show()\nplt.savefig('a.svg')", None);
    result.unwrap();
    assert!(String::from_utf8_lossy(&h.files["a.svg"]).contains("kept"));

    let many = "x = list(range(200001))\nplt.scatter(x, x)\nplt.show()";
    let (_, result) = run(many, Some(Vec::new()));
    let error = result.unwrap_err().to_string();
    assert!(error.contains("200001 points are too many"), "{error}");
}

#[test]
fn shared_axes_hide_inner_labels_and_rc_params_change_the_defaults() {
    let out = run(r#"
import matplotlib
matplotlib.rcParams["lines.linewidth"] = 3
fig, axs = plt.subplots(1, 2, sharey=True)
axs[0].plot([0, 1], [0, 1])
axs[1].plot([0, 1], [0, 5])
print(axs[0].get_ylim() == axs[1].get_ylim(), matplotlib.rcParams["lines.linewidth"])
figdump.dump(fig)
"#);
    has(
        &out,
        &[
            "True 3.0",
            "ylim -0.25 5.25 linear",
            "line color=#1f77b4 ls=- marker=None lw=3 label=None x=[0, 1] y=[0, 1]",
        ],
    );
}

#[test]
fn what_is_not_supported_is_refused_with_a_clear_error() {
    for (src, want) in [
        ("plt.plot([1], [2], bogus=1)", "bogus"),
        ("plt.scatter([1], [2], c=[0.5], cmap='viridis')", "cmap"),
        ("plt.plot([1])\nplt.savefig('a.pdf')", "pdf"),
        (
            "plt.plot([1])\nplt.savefig('a.png', bbox_inches='tight', pad_inches=0.5)",
            "pad_inches",
        ),
    ] {
        let e = run_err(src);
        assert!(e.contains(want), "{src}: {e}");
    }
}

#[test]
fn matplotlib_conformance_scripts_dump_what_matplotlib_draws() {
    let dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance_matplotlib");
    let mut scripts: Vec<_> = std::fs::read_dir(&dir)
        .expect("tests/conformance_matplotlib exists")
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.extension().is_some_and(|e| e == "py")
                && p.file_name().is_some_and(|n| n != "figdump.py")
        })
        .collect();
    scripts.sort();
    assert!(!scripts.is_empty());
    let mut failures = Vec::new();
    for script in scripts {
        let name = script.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&script).unwrap();
        let m = modules();
        let mut h = PlotHost {
            dir: Some(dir.clone()),
            ..PlotHost::default()
        };
        let result = match compile(&src, &m) {
            Ok(p) => p
                .run(&mut h, &m, &RunOptions::default())
                .map_err(|e| e.to_string()),
            Err(d) => Err(d
                .iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join("; ")),
        };
        if let Err(e) = result {
            failures.push(format!("{name}: {e}"));
            continue;
        }
        let Ok(expected) = std::fs::read_to_string(script.with_extension("out")) else {
            eprintln!(
                "{name}: no .out yet (needs CPython with matplotlib 3.10) - only run, not compared"
            );
            continue;
        };
        if !same_dump(&h.out, &expected) {
            failures.push(format!("{name}:\n{}", line_diff(&h.out, &expected)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every line that differs (by position), for the conformance runner.
fn line_diff(got: &str, want: &str) -> String {
    let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
    let mut out = format!("  {} lines, want {}\n", g.len(), w.len());
    for i in 0..g.len().max(w.len()) {
        let (a, b) = (
            g.get(i).copied().unwrap_or("<none>"),
            w.get(i).copied().unwrap_or("<none>"),
        );
        if a != b {
            out += &format!("  {:>4} got:  {a}\n       want: {b}\n", i + 1);
        }
    }
    out
}

/// Equal dumps; `pos` lines within 0.01 of the figure size, since
/// matplotlib measures text in hinted whole pixels (its heights jump by a
/// pixel between font sizes), the script crate in unhinted points.
fn same_dump(got: &str, want: &str) -> bool {
    let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
    g.len() == w.len()
        && g.iter().zip(&w).all(|(a, b)| {
            a == b
                || match (a.trim().strip_prefix("pos "), b.trim().strip_prefix("pos ")) {
                    (Some(x), Some(y)) => {
                        let n = |t: &str| {
                            t.split(' ')
                                .map(|v| v.parse::<f64>().unwrap_or(f64::NAN))
                                .collect::<Vec<_>>()
                        };
                        let (x, y) = (n(x), n(y));
                        x.len() == y.len() && x.iter().zip(&y).all(|(p, q)| (p - q).abs() <= 0.01)
                    }
                    _ => false,
                }
        })
}

/// The SVG `code` (which draws on `ax`) is saved as.
fn svg_of(code: &str) -> String {
    let h = run_host(&format!(
        "fig, ax = plt.subplots()\n{code}\nfig.savefig('o.svg')\n"
    ));
    String::from_utf8(h.files["o.svg"].clone()).unwrap()
}

/// The numbers of attribute `name` in the first tag of `svg` that has `mark`.
fn tag(svg: &str, mark: &str) -> String {
    svg.split('<')
        .find(|t| t.contains(mark))
        .unwrap_or_else(|| panic!("no tag with {mark} in {svg}"))
        .to_string()
}

fn number(tag: &str, name: &str) -> f64 {
    tag.split(&format!(" {name}=\""))
        .nth(1)
        .and_then(|r| r.split('"').next())
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no {name} in {tag}"))
}

/// The frames (x, y, width, height in points) are the ones matplotlib 3.10
/// gives for the same figures.
#[test]
fn a_legend_is_placed_and_sized_like_matplotlibs() {
    let up = "ax.plot([0, 1, 2], [0, 1, 2], label='up')\n";
    let two = "ax.plot([0, 1], [0, 1], label='first line')\nax.plot([0, 1], [1, 0], 'o', label='second')\nax.plot([0, 1], [1, 2], label='third')\n";
    let at = |loc: &str| format!("{up}ax.legend(loc='{loc}')");
    for (code, want) in [
        (at("upper right"), [361.03, 46.47, 48.69, 17.68]),
        (at("upper left"), [62.6, 46.47, 48.69, 17.68]),
        (at("lower left"), [62.6, 284.91, 48.69, 17.67]),
        (at("lower right"), [361.03, 284.91, 48.69, 17.67]),
        (at("right"), [361.03, 165.69, 48.69, 17.68]),
        (at("center left"), [62.6, 165.69, 48.69, 17.68]),
        (at("center right"), [361.03, 165.69, 48.69, 17.68]),
        (at("lower center"), [211.82, 284.91, 48.68, 17.67]),
        (at("upper center"), [211.82, 46.47, 48.68, 17.68]),
        (at("center"), [211.82, 165.69, 48.68, 17.68]),
        // Without `loc`: where it hides the least.
        (format!("{up}ax.legend()"), [62.6, 46.47, 48.69, 17.68]),
        (
            "ax.plot([0, 1, 2], [2, 1, 0], label='down')\nax.legend()".into(),
            [346.74, 46.47, 62.98, 17.68],
        ),
        (
            "ax.bar([0, 1, 2], [3, 2, 1], label='bars')\nax.legend()".into(),
            [351.92, 46.47, 57.8, 17.68],
        ),
        (
            "ax.scatter([0, 1, 2, 2], [3, 3, 3, 0], label='pts')\nax.legend()".into(),
            [62.6, 284.91, 51.48, 17.67],
        ),
        (
            "ax.fill_between([0, 1, 2], [3, 3, 0], label='area')\nax.legend()".into(),
            [351.42, 46.47, 58.3, 17.68],
        ),
        (
            format!("{two}ax.legend(ncol=2, title='Title', loc='upper left')"),
            [62.6, 46.47, 148.08, 47.04],
        ),
        (
            format!("{two}ax.legend(fontsize=8, loc='lower right')"),
            [349.31, 265.96, 61.41, 37.62],
        ),
    ] {
        let svg = svg_of(&code);
        let frame = tag(&svg, " rx=");
        let got = ["x", "y", "width", "height"].map(|n| number(&frame, n));
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1.0, "{code}: {got:?} instead of {want:?}");
        }
    }
}

#[test]
fn every_marker_has_its_own_shape_at_the_data_points() {
    let markers = [
        ".", ",", "o", "s", "^", "v", "<", ">", "D", "d", "p", "h", "*", "+", "x", "|", "_",
    ];
    let mut shapes = std::collections::BTreeSet::new();
    for m in markers {
        let svg = svg_of(&format!(
            "ax.plot([0, 1, float('nan')], [0, 1, 1], '{m}', markersize=10)\nax.scatter([0.5], [0.5], marker='{m}', s=100)"
        ));
        // The margins of 5 % put the points at 1/22 and 21/22 of the axes.
        let uses: Vec<(f64, f64)> = svg
            .split("<use ")
            .skip(1)
            .filter(|u| u.contains("href=\"#m"))
            .map(|u| (number(&format!(" {u}"), "x"), number(&format!(" {u}"), "y")))
            .collect();
        assert_eq!(uses.len(), 2, "{m}: a missing value has no marker");
        for ((x, y), (fx, fy)) in uses.iter().zip([(1.0, 21.0), (21.0, 1.0)]) {
            assert!((x - (57.6 + 357.12 * fx / 22.0)).abs() < 0.01, "{m} {x}");
            assert!((y - (41.472 + 266.112 * fy / 22.0)).abs() < 0.01, "{m} {y}");
        }
        let scatter = tag(&svg, "path transform=\"translate(236.16 174.528)");
        let shape = scatter.split(" d=\"").nth(1).unwrap().to_string();
        let shape = shape.split('"').next().unwrap().to_string();
        // Lines have no area to fill.
        assert_eq!(
            scatter.contains("fill=\"none\""),
            matches!(m, "+" | "x" | "|" | "_"),
            "{m}: {scatter}"
        );
        shapes.insert(shape);
    }
    assert_eq!(shapes.len(), markers.len(), "{shapes:?}");
}

#[test]
fn the_svg_holds_every_artist_with_its_colours() {
    let svg = svg_of(
        r#"
ax.plot([0, 1, 2], [0, 1, 2], "r--", label="a & <b>", linewidth=2)
ax.errorbar([0, 1], [1, 1], yerr=0.2, label="err", marker="x", capsize=3)
ax.scatter([0, 1], [2, 0.5], s=[16, 64], c=["g", "b"], edgecolors="k", label="dots")
ax.fill_between([0, 1, 2], [0, 0.5, 0], alpha=0.3, label="area")
ax.bar([0.5], [1], width=0.2, color="none", edgecolor="m", label="bar")
ax.axhline(1.5, color="c", linestyle=":")
ax.text(1, 1, "two\nlines", rotation=45, ha="center", color="orange")
ax.grid(True)
ax.set_title("A title")
ax.legend(title="All", loc="center right")
"#,
    );
    for part in [
        "stroke=\"#ff0000\"",
        "stroke-dasharray",
        "a &amp; &lt;b&gt;",
        "fill=\"#008000\"",
        "fill-opacity=\"0.3\"",
        "stroke=\"#bf00bf\"",
        "stroke=\"#00bfbf\"",
        "rotate(-45",
        ">two</tspan>",
        ">lines</tspan>",
        "fill=\"#ffa500\"",
        "stroke=\"#b0b0b0\"",
        ">A title<",
        ">All<",
        "<clipPath",
    ] {
        assert!(svg.contains(part), "no {part} in {svg}");
    }
    assert!(!svg.contains("NaN") && !svg.contains("inf"), "{svg}");
    // Every label of the legend once, in matplotlib's order.
    let order: Vec<usize> = ["a &amp; &lt;b&gt;", ">dots<", ">area<", ">err<", ">bar<"]
        .iter()
        .map(|l| {
            assert_eq!(svg.matches(l).count(), 1, "{l}");
            svg.find(l).unwrap()
        })
        .collect();
    assert!(order.is_sorted(), "{order:?}");
}

#[test]
fn log_labels_have_exponents_and_invisible_parts_are_not_drawn() {
    let svg = svg_of("ax.plot([1, 10, 1000], [1, 2, 3])\nax.set_xscale('log')");
    assert!(svg.contains(">10<"), "{svg}");
    assert!(svg.contains(">3</"), "{svg}");
    let frame = |s: &str| s.matches("<path").count() + s.matches("<line").count();
    let all = svg_of("ax.plot([0, 1], [0, 1])");
    let bare = svg_of("ax.plot([0, 1], [0, 1])\nax.axis('off')");
    assert!(frame(&bare) < frame(&all) && !bare.contains("<text"));
}

#[test]
fn a_scatter_point_without_a_value_is_not_drawn() {
    let svg = svg_of("ax.scatter([1, 2, 3], [1, float('nan'), 3])");
    assert!(!svg.contains("NaN"), "{svg}");
    let all = svg_of("ax.scatter([1, 2, 3], [1, 2, 3])");
    let points = |svg: &str| svg.matches("<path transform").count();
    assert_eq!(points(&svg) + 1, points(&all));
}
