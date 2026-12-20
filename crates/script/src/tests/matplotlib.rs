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

/// What a script (pyplot imported as `plt`) prints, then the error it ends
/// with (`ERR: ...`).
fn outcome(src: &str) -> String {
    let m = modules();
    let src = format!("import matplotlib.pyplot as plt\n{src}");
    let p = compile(&src, &m).unwrap_or_else(|d| panic!("{d:?}"));
    let mut h = PlotHost::default();
    let r = p.run(&mut h, &m, &RunOptions::default());
    let mut out = h.out;
    if let Err(e) = r {
        out.push_str(&format!("ERR: {e}\n"));
    }
    out
}

/// Refusals, argument checks and small answers of the pyplot subset.
const EDGE_CASES: &[(&str, &str)] = &[
    (
        "plt.plot([1, 2], lw='x')",
        "ERR: line 2: TypeError: linewidth must be a number, not str\n",
    ),
    (
        "import pandas as pd\nplt.plot(pd.DataFrame({'a': [1]}))",
        "ERR: line 3: TypeError: a DataFrame cannot be plotted directly - pass its columns (df[\"x\"])\n",
    ),
    (
        "plt.plot('abc')",
        "ERR: line 2: TypeError: plot() needs data: plot(y) or plot(x, y[, fmt])\n",
    ),
    (
        "plt.plot([1, 2], [None, True])\nprint(plt.gca().get_ylim())",
        "(0.945, 1.0550000000000002)\n",
    ),
    (
        "plt.plot([[1]])",
        "ERR: line 2: TypeError: cannot plot a value of type 'list'\n",
    ),
    (
        "plt.hist(['a', 'b'])",
        "ERR: line 2: TypeError: expected numbers, got texts\n",
    ),
    (
        "plt.scatter([1, 2], [1, 2], s=[1, 2, 3])",
        "ERR: line 2: ValueError: s has 3 values, but there are 2 data points\n",
    ),
    (
        "plt.plot([1, 2], 'rb')",
        "ERR: line 2: ValueError: 'rb' is not a valid format string\n",
    ),
    ("plt.plot()", ""),
    (
        "plt.scatter([1, 2], [1, 2], c=[1, 2])",
        "ERR: line 2: NotImplementedError: Coloured by value (c with numbers, a colormap) is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "plt.hist([[1, 2], [3]])",
        "ERR: line 2: NotImplementedError: Several datasets in one hist() call is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "plt.hist([1, 2], range=(1, 2, 3))",
        "ERR: line 2: ValueError: range must be (min, max)\n",
    ),
    (
        "plt.boxplot([1, 2], patch_artist=True)",
        "ERR: line 2: NotImplementedError: boxplot(patch_artist=True) is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "plt.text(0, 0, 'a', transform=5)",
        "ERR: line 2: NotImplementedError: This transform is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "plt.legend(['a'], ['b'])",
        "ERR: line 2: NotImplementedError: legend(handles, labels) is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "plt.legend(loc=(0.5, 0.5))",
        "ERR: line 2: NotImplementedError: A legend placed by coordinates is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "plt.legend(loc='middle')",
        "ERR: line 2: ValueError: 'middle' is not a valid value for loc; supported values are 'best', 'upper right', 'upper left', 'lower left', 'lower right', 'right', 'center left', 'center right', 'lower center', 'upper center', 'center'\n",
    ),
    (
        "plt.xscale('symlog')",
        "ERR: line 2: NotImplementedError: The 'symlog' scale is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "plt.xticks([1, 2], minor=True)",
        "ERR: line 2: NotImplementedError: Minor ticks is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "plt.grid(True, which='minor')",
        "ERR: line 2: NotImplementedError: A grid on minor ticks is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "plt.grid(True, axis='z')",
        "ERR: line 2: ValueError: axis must be 'x', 'y' or 'both', not 'z'\n",
    ),
    (
        "fig, ax = plt.subplots()\nax.nope()",
        "ERR: line 3: AttributeError: 'Axes' object has no attribute 'nope' (not in the matplotlib subset of internal scripts)\n",
    ),
    (
        "fig, ax = plt.subplots()\nax.set_xticklabels(['a'])",
        "ERR: line 3: NotImplementedError: set_xticklabels without set_xticks (labels on automatic ticks) is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "fig, ax = plt.subplots()\nax.axis('tight')",
        "ERR: line 3: NotImplementedError: axis('tight') is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "fig, ax = plt.subplots()\nax.set(xscale='log', yscale='linear', title='t')\nprint(ax.get_xscale() if False else 'ok')",
        "ok\n",
    ),
    (
        "fig, axs = plt.subplots(2, 2)\nprint(repr(axs))",
        "array([[<Axes: >, <Axes: >],\n       [<Axes: >, <Axes: >]], dtype=object)\n",
    ),
    (
        "fig = plt.figure()\nfig.add_subplot(1, 2)",
        "ERR: line 3: ValueError: subplot takes (nrows, ncols, index) or a three-digit number\n",
    ),
    (
        "fig = plt.figure()\nfig.add_axes([0, 0, 1])",
        "ERR: line 3: ValueError: add_axes needs [left, bottom, width, height]\n",
    ),
    (
        "fig = plt.figure()\nfig.nope()",
        "ERR: line 3: AttributeError: 'Figure' object has no attribute 'nope' (not in the matplotlib subset of internal scripts)\n",
    ),
    (
        "plt.rcParams.update(5)",
        "ERR: line 2: TypeError: rcParams.update() takes a dict\n",
    ),
    (
        "plt.rcParams.nope()",
        "ERR: line 2: AttributeError: 'RcParams' object has no attribute 'nope' (not in the matplotlib subset of internal scripts)\n",
    ),
    (
        "plt.rcParams['font.family'] = 'Arial'",
        "ERR: line 2: NotImplementedError: A font other than DejaVu Sans is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "plt.rcParams['figure.autolayout'] = True",
        "ERR: line 2: NotImplementedError: figure.autolayout (call tight_layout()) is not in the matplotlib subset of internal scripts\n",
    ),
    (
        "plt.rcParams['no.such.key'] = 1",
        "ERR: line 2: KeyError: \"'no.such.key' is not a matplotlib setting of internal scripts (known: font.size, font.family, figure.figsize, figure.dpi, savefig.dpi, lines.linewidth, lines.markersize, axes.grid, axes.titlesize, axes.labelsize, xtick.labelsize, ytick.labelsize, legend.fontsize, axes.spines.top, axes.spines.right, figure.autolayout)\"\n",
    ),
    (
        "print(type(plt.rcParams).__name__)\nplt.rcParams['figure.autolayout'] = False\nprint('ok')",
        "RcParams\nok\n",
    ),
    (
        "plt.plot([1, 2])\nprint(plt.xlim(), plt.ylim())",
        "(-0.05, 1.05) (0.95, 2.05)\n",
    ),
    (
        "plt.subplots(2, 2, sharex='maybe')",
        "ERR: line 2: ValueError: sharex/sharey must be True, False, 'all', 'none', 'row' or 'col', not 'maybe'\n",
    ),
    (
        "plt.subplots(2, 2, sharex=1.5)",
        "ERR: line 2: TypeError: sharex/sharey must be a bool or a text, not float\n",
    ),
    (
        "fig = plt.figure()\nplt.close(fig)\nplt.figure(3)\nplt.close(3)\nplt.close('all')\nprint('ok')",
        "ok\n",
    ),
    (
        "plt.close(1.5)",
        "ERR: line 2: TypeError: close() takes a figure, its number or 'all'\n",
    ),
    (
        "plt.figure(figsize=(1, 2, 3))",
        "ERR: line 2: ValueError: figsize must be (width, height) in inches\n",
    ),
    ("plt.plot([1])\nplt.savefig('a.SVG')\nprint('ok')", "ok\n"),
    (
        "plt.plot([1])\nplt.savefig('a.svg', bbox_inches='loose')",
        "ERR: line 3: ValueError: bbox_inches must be None or 'tight' in internal scripts, not 'loose'\n",
    ),
    (
        "plt.plot([1])\nplt.savefig('a.png', dpi='figure')\nprint('ok')",
        "ok\n",
    ),
    (
        "plt.figure(figsize=(1000, 1000))\nplt.plot([1])\nplt.savefig('a.png', dpi=1000)",
        "ERR: line 4: ValueError: 1000000 × 1000000 pixels is too large a picture: lower the dpi or the size\n",
    ),
    (
        "plt.plot([1])\nplt.savefig('a.svg')\nplt.savefig('b')\nprint('ok')",
        "ok\n",
    ),
    ("plt.bar(['a', 'b'], [1, 2], color=['red'])", ""),
];

#[test]
fn pyplot_edge_cases_and_refusals() {
    let bad: Vec<String> = EDGE_CASES
        .iter()
        .filter_map(|(src, want)| {
            let got = outcome(src);
            (got != *want).then(|| format!("{src}\n  want {want:?}\n  got  {got:?}"))
        })
        .collect();
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

/// Colours, log axes without positive data, single values, offsets,
/// reversed limits and legend labels as matplotlib lays them out.
const MODEL_CASES: &[(&str, &str)] = &[
    (
        "fig, ax = plt.subplots()\nax.plot([1, 2], color='#f00a', ls='-.')\nax.plot([1, 2], color='#00ff00')\nax.plot([1, 2], 'y')\nax.plot([1, 2], color=[0, 0.5, 0])\nax.set_title('T', fontsize=20)\nfigdump.dump(fig)",
        "figure 6.4x4.8 dpi=100 axes=1\naxes 0\n  pos 0.125 0.110 0.775 0.770\n  title 'T'\n  xlabel '' ylabel ''\n  xlim -0.05 1.05 linear\n  ylim 0.95 2.05 linear\n  xticks 0:'0.0' 0.2:'0.2' 0.4:'0.4' 0.6:'0.6' 0.8:'0.8' 1:'1.0'\n  yticks 1:'1.0' 1.2:'1.2' 1.4:'1.4' 1.6:'1.6' 1.8:'1.8' 2:'2.0'\n  line color=#ff0000 ls=-. marker=None lw=1.5 label=None x=[0, 1] y=[1, 2]\n  line color=#00ff00 ls=- marker=None lw=1.5 label=None x=[0, 1] y=[1, 2]\n  line color=#bfbf00 ls=- marker=None lw=1.5 label=None x=[0, 1] y=[1, 2]\n  line color=#008000 ls=- marker=None lw=1.5 label=None x=[0, 1] y=[1, 2]\n",
    ),
    (
        "plt.plot([1, 2], color=(1.5, 0, 0))",
        "ERR: line 3: ValueError: (1.5, 0, 0) is not a valid color value.\n",
    ),
    (
        "plt.plot([1, 2], color=5)",
        "ERR: line 3: ValueError: 5 is not a valid color value.\n",
    ),
    (
        "plt.plot([1, 2], color=['a', 1])",
        "ERR: line 3: ValueError: ['a', 1] is not a valid color value.\n",
    ),
    (
        "plt.plot([1, 2], color='#12345')",
        "ERR: line 3: ValueError: '#12345' is not a valid color value.\n",
    ),
    (
        "fig, ax = plt.subplots()\nax.set_yscale('log')\nax.plot([1, 2], [-1, 0])\nfigdump.dump(fig)",
        "figure 6.4x4.8 dpi=100 axes=1\naxes 0\n  pos 0.125 0.110 0.775 0.770\n  title ''\n  xlabel '' ylabel ''\n  xlim 0.95 2.05 linear\n  ylim 1 10 log\n  xticks 1:'1.0' 1.2:'1.2' 1.4:'1.4' 1.6:'1.6' 1.8:'1.8' 2:'2.0'\n  yticks 1:'$\\\\mathdefault{10^{0}}$' 10:'$\\\\mathdefault{10^{1}}$'\n  line color=#1f77b4 ls=- marker=None lw=1.5 label=None x=[1, 2] y=[-1, 0]\n",
    ),
    (
        "fig, ax = plt.subplots()\nax.set_xscale('log')\nax.plot([5, 5], [1, 2])\nfigdump.dump(fig)",
        "figure 6.4x4.8 dpi=100 axes=1\naxes 0\n  pos 0.125 0.110 0.775 0.770\n  title ''\n  xlabel '' ylabel ''\n  xlim 0.397164 62.9463 log\n  ylim 0.95 2.05 linear\n  xticks 1:'$\\\\mathdefault{10^{0}}$' 10:'$\\\\mathdefault{10^{1}}$'\n  yticks 1:'1.0' 1.2:'1.2' 1.4:'1.4' 1.6:'1.6' 1.8:'1.8' 2:'2.0'\n  line color=#1f77b4 ls=- marker=None lw=1.5 label=None x=[5, 5] y=[1, 2]\n",
    ),
    (
        "fig, ax = plt.subplots()\nax.plot([1, 2], [1e9 + 1, 1e9 + 2])\nfigdump.dump(fig)",
        "figure 6.4x4.8 dpi=100 axes=1\naxes 0\n  pos 0.125 0.110 0.775 0.770\n  title ''\n  xlabel '' ylabel ''\n  xlim 0.95 2.05 linear\n  ylim 1e+09 1e+09 linear\n  xticks 1:'1.0' 1.2:'1.2' 1.4:'1.4' 1.6:'1.6' 1.8:'1.8' 2:'2.0'\n  yticks 1e+09:'1.0' 1e+09:'1.2' 1e+09:'1.4' 1e+09:'1.6' 1e+09:'1.8' 1e+09:'2.0'\n  line color=#1f77b4 ls=- marker=None lw=1.5 label=None x=[1, 2] y=[1e+09, 1e+09]\n",
    ),
    (
        "fig, ax = plt.subplots()\nax.plot([1, 2], [3, 3])\nax.set_xlim(5, 1)\nfigdump.dump(fig)",
        "figure 6.4x4.8 dpi=100 axes=1\naxes 0\n  pos 0.125 0.110 0.775 0.770\n  title ''\n  xlabel '' ylabel ''\n  xlim 5 1 linear\n  ylim 2.835 3.165 linear\n  xticks 1:'1.0' 1.5:'1.5' 2:'2.0' 2.5:'2.5' 3:'3.0' 3.5:'3.5' 4:'4.0' 4.5:'4.5' 5:'5.0'\n  yticks 2.85:'2.85' 2.9:'2.90' 2.95:'2.95' 3:'3.00' 3.05:'3.05' 3.1:'3.10' 3.15:'3.15'\n  line color=#1f77b4 ls=- marker=None lw=1.5 label=None x=[1, 2] y=[3, 3]\n",
    ),
    (
        "fig, ax = plt.subplots()\nax.plot([0, 0], [0, 0])\nfigdump.dump(fig)",
        "figure 6.4x4.8 dpi=100 axes=1\naxes 0\n  pos 0.125 0.110 0.775 0.770\n  title ''\n  xlabel '' ylabel ''\n  xlim -0.055 0.055 linear\n  ylim -0.055 0.055 linear\n  xticks -0.04:'−0.04' -0.02:'−0.02' 0:'0.00' 0.02:'0.02' 0.04:'0.04'\n  yticks -0.04:'−0.04' -0.02:'−0.02' 0:'0.00' 0.02:'0.02' 0.04:'0.04'\n  line color=#1f77b4 ls=- marker=None lw=1.5 label=None x=[0, 0] y=[0, 0]\n",
    ),
    (
        "fig, ax = plt.subplots()\nax.plot([1, 2], [-1e-9, -2e-9])\nfigdump.dump(fig)",
        "figure 6.4x4.8 dpi=100 axes=1\naxes 0\n  pos 0.125 0.110 0.775 0.770\n  title ''\n  xlabel '' ylabel ''\n  xlim 0.95 2.05 linear\n  ylim -2.05e-09 -9.5e-10 linear\n  xticks 1:'1.0' 1.2:'1.2' 1.4:'1.4' 1.6:'1.6' 1.8:'1.8' 2:'2.0'\n  yticks -2e-09:'−2.0' -1.8e-09:'−1.8' -1.6e-09:'−1.6' -1.4e-09:'−1.4' -1.2e-09:'−1.2' -1e-09:'−1.0'\n  line color=#1f77b4 ls=- marker=None lw=1.5 label=None x=[1, 2] y=[-1e-09, -2e-09]\n",
    ),
    (
        "fig, ax = plt.subplots()\nax.fill_between([1, 2], [1, 2])\nax.bar([1], [2], edgecolor='k', linewidth=0)\nax.plot([1, 2], label='l')\nax.legend(['A', 'B', 'C'])\nfigdump.dump(fig)",
        "figure 6.4x4.8 dpi=100 axes=1\naxes 0\n  pos 0.125 0.110 0.775 0.770\n  title ''\n  xlabel '' ylabel ''\n  xlim -0.1 2.1 linear\n  ylim 0 2.1 linear\n  xticks 0:'0.00' 0.25:'0.25' 0.5:'0.50' 0.75:'0.75' 1:'1.00' 1.25:'1.25' 1.5:'1.50' 1.75:'1.75' 2:'2.00'\n  yticks 0:'0.00' 0.25:'0.25' 0.5:'0.50' 0.75:'0.75' 1:'1.00' 1.25:'1.25' 1.5:'1.50' 1.75:'1.75' 2:'2.00'\n  line color=#1f77b4 ls=- marker=None lw=1.5 label='l' x=[0, 1] y=[1, 2]\n  rect color=#ff7f0e x=0.6 y=0 w=0.8 h=2\n  fill color=#1f77b4 label=None n=7\n  legend 'A':patch 'B':patch 'C':line\n",
    ),
    (
        "fig, ax = plt.subplots()\nax.plot([1, 2])\nax.set_xticks([1, 2], ['a', 'b'])\nax.tick_params(labelsize=4)\nfigdump.dump(fig)",
        "figure 6.4x4.8 dpi=100 axes=1\naxes 0\n  pos 0.125 0.110 0.775 0.770\n  title ''\n  xlabel '' ylabel ''\n  xlim -0.05 1.05 linear\n  ylim 0.95 2.05 linear\n  xticks 1:'a'\n  yticks 1:'1.0' 1.2:'1.2' 1.4:'1.4' 1.6:'1.6' 1.8:'1.8' 2:'2.0'\n  line color=#1f77b4 ls=- marker=None lw=1.5 label=None x=[0, 1] y=[1, 2]\n",
    ),
];

#[test]
fn figure_models_of_edge_cases() {
    let bad: Vec<String> = MODEL_CASES
        .iter()
        .filter_map(|(src, want)| {
            let got = outcome(&format!("import figdump\n{src}"));
            (got != *want).then(|| format!("{src}\n  want {want:?}\n  got  {got:?}"))
        })
        .collect();
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn a_tight_bbox_crops_the_saved_figure() {
    let h = run_host(
        "fig, ax = plt.subplots()\nax.plot([1, 2])\nax.set_xticks([1, 2])\n\
         ax.set_xticklabels(['a', 'b'])\nfig.suptitle('S')\nax.set_xlabel('xl', fontsize=5)\n\
         fig.savefig('full.svg')\nfig.savefig('o.svg', bbox_inches='tight')\n",
    );
    let width = |name: &str| {
        let svg = String::from_utf8(h.files[name].clone()).unwrap();
        let w = svg.split("width=\"").nth(1).unwrap();
        w[..w.find("pt\"").unwrap()].parse::<f64>().unwrap()
    };
    // 6.4 inches at 72 points; cropped to the drawn parts and 0.1 inch.
    assert_eq!(width("full.svg"), 460.8);
    assert!(
        (width("o.svg") - 394.423).abs() < 1e-3,
        "{}",
        width("o.svg")
    );
}
