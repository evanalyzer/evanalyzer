//! # type tests
//!
//! Suggestions, signatures and help for the methods of tables and plots:
//! from the types the script's text gives, nothing where it is unclear.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::*;

const HEAD: &str = "import pandas as pd\nimport matplotlib.pyplot as plt\n\
    df = pd.read_csv(\"chart.csv\")\n";

fn functions() -> Vec<ScriptFunctionDoc> {
    let mut all = evanalyzer_app::exports::internal_script::functions();
    all.extend(evanalyzer_app::modules::script_type_members());
    all
}

fn sources() -> ValueSources {
    ValueSources {
        table: Some(TableColumns {
            file: "chart.csv".into(),
            columns: ["image", "class", "area_px", "circularity"]
                .map(String::from)
                .to_vec(),
        }),
        ..ValueSources::default()
    }
}

/// The text after [`HEAD`] with `|` marking the cursor, and the cursor.
fn at(text: &str) -> (String, usize) {
    let text = format!("{HEAD}{text}");
    let cursor = text.find('|').unwrap();
    (text.replacen('|', "", 1), cursor)
}

fn items(text: &str) -> Vec<Item> {
    let (src, cursor) = at(text);
    complete(&src, cursor, false, &functions(), &sources())
}

fn labels(text: &str) -> Vec<String> {
    items(text).into_iter().map(|i| i.label).collect()
}

/// The type whose members are suggested at the cursor.
fn type_at(text: &str) -> Option<ScriptType> {
    let (src, cursor) = at(text);
    let functions = functions();
    let scope = Scope::new(&src, &functions);
    let dot = scope.code.tokens.iter().position(|t| t.end == cursor)?;
    assert!(scope.code.is(dot, "."), "{text}");
    types::Reader::new(&scope.code, &scope.imports, &functions, None)?
        .before_dot(dot)?
        .members()
}

use evanalyzer_app::modules::ScriptType;

#[track_caller]
fn check(cases: &[(&str, Option<ScriptType>)]) {
    for (text, expected) in cases {
        assert_eq!(type_at(text), *expected, "{text}");
    }
}

const FRAME: Option<ScriptType> = Some(ScriptType::DataFrame);
const SERIES: Option<ScriptType> = Some(ScriptType::Series);
const AXES: Option<ScriptType> = Some(ScriptType::Axes);
const FIGURE: Option<ScriptType> = Some(ScriptType::Figure);
const ARRAY: Option<ScriptType> = Some(ScriptType::AxesArray);
const GROUPS: Option<ScriptType> = Some(ScriptType::DataFrameGroupBy);
const GROUP: Option<ScriptType> = Some(ScriptType::SeriesGroupBy);

#[test]
fn a_plots_members_are_suggested() {
    let found = labels("fig, ax = plt.subplots()\nax.|");
    for name in ["plot", "scatter", "set_title", "transAxes"] {
        assert!(found.contains(&name.to_string()), "{name}: {found:?}");
    }
    assert!(!found.contains(&"savefig".to_string()));
    // A method with its brackets, an attribute without.
    let one = items("fig, ax = plt.subplots()\nax.set_ti|");
    assert_eq!(one[0].insert, "set_title()");
    assert_eq!(one[0].cursor, "set_title(".len());
    assert!(!one[0].detail.is_empty());
    let one = items("fig, ax = plt.subplots()\nax.transA|");
    assert_eq!(one[0].insert, "transAxes");
    assert!(labels("fig, ax = plt.subplots()\nfig.|").contains(&"suptitle".to_string()));
}

#[test]
fn plots_have_their_types() {
    check(&[
        ("fig, ax = plt.subplots()\nfig.|", FIGURE),
        ("fig, ax = plt.subplots(figsize=(6, 4))\nax.|", AXES),
        ("(fig, ax) = plt.subplots(1, 1)\nax.|", AXES),
        ("fig, (a, b) = plt.subplots(1, 2)\nb.|", AXES),
        ("fig, ((a, b), (c, d)) = plt.subplots(2, 2)\nd.|", AXES),
        ("fig, axs = plt.subplots(1, 2)\naxs.|", ARRAY),
        ("fig, axs = plt.subplots(1, 2)\naxs[0].|", AXES),
        ("fig, axs = plt.subplots(1, len(names))\naxs[i].|", AXES),
        (
            "fig, axs = plt.subplots(ncols=3)\nfor ax in axs:\n    ax.|",
            AXES,
        ),
        ("fig, axs = plt.subplots(2, 2)\naxs[0].|", ARRAY),
        ("fig, axs = plt.subplots(2, 2)\naxs[0, 1].|", AXES),
        ("fig, axs = plt.subplots(2, 2)\naxs[0][1].|", AXES),
        (
            "fig, axs = plt.subplots(2, 2)\nfor ax in axs.flat:\n    ax.|",
            AXES,
        ),
        (
            "fig, axs = plt.subplots(2, 2)\naxs = axs.flatten()\naxs[3].|",
            AXES,
        ),
        (
            "fig, axs = plt.subplots(2, 2)\n\
             for ax, (name, rows) in zip(axs.flat, df.groupby(\"class\")):\n    ax.|",
            AXES,
        ),
        (
            "fig, axs = plt.subplots(2, 2)\n\
             for i, (ax, (name, rows)) in enumerate(zip(axs.flat, df.groupby(\"class\"))):\n    rows.|",
            FRAME,
        ),
        // The grid's shape is not in the text.
        ("fig, axs = plt.subplots(n, m)\naxs[0].|", None),
        ("fig, axs = plt.subplots(n, m)\naxs[0, 0].|", AXES),
        ("fig, axs = plt.subplots(n, m)\naxs.ravel()[0].|", AXES),
        ("fig = plt.figure()\nax = fig.add_subplot(111)\nax.|", AXES),
        ("ax = plt.gca()\nax.figure.|", FIGURE),
        ("for ax in plt.gcf().axes:\n    ax.|", AXES),
        (
            "fig, ax = plt.subplots()\nlines = ax.plot([1])\nlines.|",
            None,
        ),
    ]);
}

#[test]
fn tables_have_their_types() {
    check(&[
        ("df.|", FRAME),
        ("df[\"area_px\"].|", SERIES),
        ("df.area_px.|", SERIES),
        ("value = \"area_px\"\ndf[value].|", SERIES),
        ("value = \"area_px\"\ndf[value].dropna().|", SERIES),
        ("df[[\"class\", \"area_px\"]].|", FRAME),
        ("df[df[\"area_px\"] > 3].|", FRAME),
        ("df[(df[\"area_px\"] > 3) & ~(df.image == \"a\")].|", FRAME),
        ("big = df[\"area_px\"] > 3\ndf[big].|", FRAME),
        ("df[df[\"class\"].isin([\"a\"])].|", FRAME),
        ("df[2:5].|", FRAME),
        ("(df[\"area_px\"] / df[\"circularity\"]).|", SERIES),
        ("df.columns.|", Some(ScriptType::Index)),
        ("for c in df.columns:\n    df[c].|", SERIES),
        (
            "for c in [\"area_px\", \"circularity\"]:\n    df[c].|",
            SERIES,
        ),
        ("for c, s in df.items():\n    s.|", SERIES),
        ("for i, row in df.iterrows():\n    row.|", SERIES),
        ("df.loc[df[\"area_px\"] > 3].|", FRAME),
        ("df.loc[df[\"area_px\"] > 3, \"area_px\"].|", SERIES),
        ("df.loc[:, [\"area_px\"]].|", FRAME),
        ("df.iloc[0].|", SERIES),
        ("df.iloc[-1].|", SERIES),
        ("df.iloc[:5].|", FRAME),
        ("df.iloc[0, 1].|", None),
        ("df[\"class\"].str.|", Some(ScriptType::StringMethods)),
        ("df[\"class\"].str.split(\"_\").str[0].|", SERIES),
        ("df[\"area_px\"].values.|", Some(ScriptType::Array)),
        ("df[\"area_px\"].mean().|", None),
        ("df.mean(numeric_only=True).|", SERIES),
        ("df[\"area_px\"].reset_index().|", FRAME),
        ("df[\"area_px\"].reset_index(drop=True).|", SERIES),
        ("df[\"area_px\"].agg([\"mean\", \"std\"]).|", SERIES),
        ("df[\"area_px\"].agg(\"mean\").|", None),
        (
            "df.merge(pd.read_csv(\"layout.csv\"), on=\"image\").|",
            FRAME,
        ),
        ("print(df.head().|)", FRAME),
        ("plt.plot(df[\"area_px\"].|)", SERIES),
        ("df.rolling(3).|", None),
        ("df.head.|", None),
    ]);
}

#[test]
fn groups_have_their_types() {
    check(&[
        ("df.groupby(\"class\").|", GROUPS),
        ("df.groupby(\"class\")[\"area_px\"].|", GROUP),
        ("df.groupby(\"class\").area_px.|", GROUP),
        ("df.groupby(\"class\")[[\"area_px\"]].|", GROUPS),
        ("df.groupby(\"class\")[\"area_px\"].mean().|", SERIES),
        ("df.groupby(\"class\").mean().|", FRAME),
        ("df.groupby(\"class\").size().|", SERIES),
        (
            "df.groupby(\"class\", as_index=False)[\"area_px\"].mean().|",
            FRAME,
        ),
        (
            "df.groupby(\"class\")[\"area_px\"].agg([\"mean\"]).|",
            FRAME,
        ),
        ("df.groupby(\"class\")[\"area_px\"].agg(\"mean\").|", SERIES),
        (
            "df.groupby(\"class\").agg(m=(\"area_px\", \"mean\")).reset_index().|",
            FRAME,
        ),
        (
            "for name, rows in df.groupby(\"class\"):\n    rows.|",
            FRAME,
        ),
        ("for name, rows in df.groupby(\"class\"):\n    name.|", None),
        (
            "for name, v in df.groupby(\"class\")[\"area_px\"]:\n    v.|",
            SERIES,
        ),
        (
            "g = {}\nx = [v.| for _, v in df.groupby(\"class\")[\"area_px\"]]",
            SERIES,
        ),
        (
            "x = [v for _, v in df.groupby(\"class\")[\"area_px\"]]\nx[0].|",
            SERIES,
        ),
        (
            "parts = []\nparts.append(df.head())\npd.concat(parts).|",
            FRAME,
        ),
        ("pd.concat(parts).|", None),
    ]);
}

#[test]
fn the_last_assignment_before_the_cursor_counts() {
    check(&[
        ("x = df\nx = x[\"area_px\"]\nx.|\nx = 3\n", SERIES),
        ("x = df\nx = 3\nx.|", None),
        ("x = y = df\ny.|", FRAME),
        ("x: pd.DataFrame = df\nx.|", FRAME),
        ("if a:\n    x = df\nelse: x = df.head()\nx.|", FRAME),
        ("with open(p) as df:\n    df.|", None),
        ("import os; x = df; x.|", FRAME),
        // A function's parameters are anything; outside, the names are back.
        ("def f(df, n=3):\n    df.|", None),
        ("def f(df):\n    x = df.head()\n    return x\ndf.|", FRAME),
        ("def f(n=df):\n    df.|", FRAME),
        ("def f():\n    y = df\nx = 1\ny.|", None),
        ("df[\"area_px\"].apply(lambda df: df.|)", None),
        // An open bracket above does not take the rest with it.
        ("x = (1\ndf.|", FRAME),
        ("unknown.|", None),
        ("unknown(df).|", None),
        ("\"text\".|", None),
        ("x = df if a else 3\nx.|", None),
    ]);
}

#[test]
fn a_script_without_the_import_suggests_nothing() {
    let functions = functions();
    for src in ["df = pd.read_csv(\"a\")\ndf.", "df.", "."] {
        let found = complete(src, src.len(), true, &functions, &sources());
        assert!(found.is_empty(), "{src}: {found:?}");
    }
    // A pipeline's script has no pandas.
    let (src, cursor) = at("df.|");
    let pipeline = evanalyzer_app::modules::script_functions();
    assert!(complete(&src, cursor, false, &pipeline, &sources()).is_empty());
}

#[test]
fn columns_are_suggested_where_a_table_is_asked_for_one() {
    let all = ["image", "class", "area_px", "circularity"];
    for text in [
        "df[\"|\"]",
        "df['|']",
        "df[\"|",
        "df[[\"class\", \"|\"]]",
        "df.loc[df[\"area_px\"] > 1, \"|\"]",
        "df.groupby(\"|\")",
        "df.groupby([\"class\", \"|\"])",
        "df.groupby(by=\"|\")",
        "df.groupby(\"class\")[\"|\"]",
        "df.groupby(\"class\").agg(m=(\"|\", \"mean\"))",
        "df.groupby(\"class\").agg({\"|\": \"mean\"})",
        "df.sort_values(\"|\")",
        "df.dropna(subset=[\"|\"])",
        "df.rename(columns={\"|\": \"x\"})",
        "df.pivot_table(values=\"area_px\", index=\"|\")",
        "df.merge(df, on=\"|\")",
        "for name, rows in df.groupby(\"class\"):\n    rows[\"|\"]",
        "x = df[df[\"area_px\"] > 1].dropna().head(3)\nx[\"|\"]",
        "ax = plt.gca()\nax.hist(df[\"|\"])",
    ] {
        assert_eq!(labels(text), all, "{text}");
    }
    for text in [
        "df[\"class\"] == \"|\"",
        "df[df[\"class\"] == \"|\"]",
        "df[\"class\"].isin([\"|\"])",
        "df.loc[\"|\"]",
        "df.head(\"|\")",
        "df.rename(columns={\"class\": \"|\"})",
        "df.rename(index={\"|\": 1})",
        "df.groupby(\"class\")[\"area_px\"].agg(\"|\")",
        "df.merge(df, how=\"|\")",
        "x = [\"|\"]",
        "print(\"|\")",
        "other = pd.read_csv(\"layout.csv\")\nother[\"|\"]",
        "df.describe()[\"|\"]",
        "df[\"area_px\"|]",
    ] {
        assert_eq!(labels(text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_column_replaces_the_whole_string() {
    let (src, _) = at("df[\"ar|\"].mean()");
    let item = &items("df[\"ar|\"].mean()")[0];
    let out = format!("{}{}{}", &src[..item.start], item.insert, &src[item.end..]);
    assert_eq!(out, format!("{HEAD}df[\"area_px\"].mean()"));
    // Names that start with what is typed first, then those with it inside.
    assert_eq!(labels("df[\"c|\"]"), ["class", "circularity"]);
    assert_eq!(labels("df[\"px|\"]"), ["area_px"]);
    assert_eq!(items("df['ar|']")[0].insert, "'area_px'");
    // Not closed yet: only up to the cursor.
    let (src, cursor) = at("df[\"ar|] + 1");
    let item = &items("df[\"ar|] + 1")[0];
    assert_eq!((item.end, &src[item.end..]), (cursor, "] + 1"));
    // Already written.
    assert!(labels("df[\"area_px|\"]").is_empty());
}

#[test]
fn columns_follow_the_changes_of_the_code() {
    let cases: [(&str, &[&str]); 9] = [
        (
            "df[\"ratio\"] = df[\"area_px\"] / 2\ndf[\"|\"]",
            &["image", "class", "area_px", "circularity", "ratio"],
        ),
        (
            "x = df.assign(r=1)\nx[\"|\"]",
            &["image", "class", "area_px", "circularity", "r"],
        ),
        (
            "x = df[[\"class\", \"area_px\"]]\nx[\"|\"]",
            &["class", "area_px"],
        ),
        (
            "x = df.drop(columns=[\"image\", \"class\"])\nx[\"|\"]",
            &["area_px", "circularity"],
        ),
        (
            "x = df.rename(columns={\"area_px\": \"area\"})\nx[\"|\"]",
            &["image", "class", "area", "circularity"],
        ),
        ("x = df.rename(columns=names)\nx[\"|\"]", &[]),
        (
            "x = pd.DataFrame({\"a\": [1], \"b\": [2]})\nx[\"|\"]",
            &["a", "b"],
        ),
        (
            "x = df[[\"class\", \"area_px\"]].merge(pd.DataFrame({\"class\": [1], \"t\": [2]}), on=\"class\")\nx[\"|\"]",
            &["class", "area_px", "t"],
        ),
        (
            "x = df.set_index(\"image\")\nx[\"|\"]",
            &["class", "area_px", "circularity"],
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(labels(text), expected, "{text}");
    }
}

#[test]
fn a_methods_call_shows_its_signature_and_offers_its_arguments() {
    let functions = functions();
    let help = |text: &str| {
        let (src, cursor) = at(text);
        signature(&src, cursor, &functions)
    };
    let s = help("fig, ax = plt.subplots()\nax.set_title(|)").unwrap();
    assert_eq!(
        (s.head.as_str(), s.current.as_str()),
        ("ax.set_title(", "label")
    );
    let s = help("df[\"area_px\"].dropna().head(|)").unwrap();
    assert_eq!(
        (s.head.as_str(), s.current.as_str()),
        ("Series.head(", "n=5")
    );
    let s = help("df.sort_values(\"class\", ascending=|)").unwrap();
    assert_eq!(s.current, "ascending=True");
    assert!(help("unknown().len(|)").is_none());
    assert!(help("df.rolling(|)").is_none());
    let found = labels("df.sort_values(\"class\", asc|)");
    assert_eq!(found[0], "ascending=");
}

#[test]
fn hover_and_f1_know_methods_and_attributes() {
    let functions = functions();
    let entries = super::super::commands::entries(&functions);
    for (text, head, key) in [
        (
            "df.groupby(\"class\").si|ze()",
            "DataFrameGroupBy.size()",
            "fn:DataFrameGroupBy.size",
        ),
        ("df.he|ad(3)", "df.head(n=5)", "fn:DataFrame.head"),
        ("df.sha|pe", "df.shape", "fn:DataFrame.shape"),
        (
            "df[\"class\"].str.up|per()",
            "Series.str.upper()",
            "fn:Series.str.upper",
        ),
    ] {
        let (src, cursor) = at(text);
        let h = hover(&src, cursor, 1000, &functions).expect(text);
        assert_eq!(h.head, head);
        assert!(!h.doc.is_empty(), "{text}");
        let found = doc_at(&src, cursor, &functions);
        assert_eq!(found.as_deref(), Some(key));
        assert!(entries.iter().any(|e| e.id == key), "{key}");
    }
    let entry = entries
        .iter()
        .find(|e| e.id == "fn:DataFrame.head")
        .unwrap();
    assert!(
        entry.doc.starts_with("DataFrame.head(n=5)\n\n"),
        "{}",
        entry.doc
    );
    let (src, cursor) = at("unknown().le|n()");
    assert!(hover(&src, cursor, 1000, &functions).is_none());
}

/// Every place of real scripts, also half typed ones: no panic, and the
/// examples' own methods are known.
#[test]
fn every_cursor_place_of_the_examples_is_safe() {
    use evanalyzer_app::charts::script::Example;
    let functions = functions();
    for example in Example::ALL {
        let code = example.code(&["area_px", "circularity"]).unwrap();
        for (cursor, _) in code.char_indices() {
            complete(&code, cursor, true, &functions, &sources());
            let cut = &code[..cursor];
            complete(cut, cursor, false, &functions, &sources());
            signature(cut, cursor, &functions);
        }
        let scope = Scope::new(&code, &functions);
        for i in 0..scope.code.tokens.len() {
            let method = i > 0 && scope.code.is(i - 1, ".") && scope.code.is(i + 1, "(");
            let of_module = i > 1 && scope.imports.has_alias(scope.code.text(i - 2));
            // A list's methods are not known.
            if method && !of_module && !scope.code.is(i, "append") {
                assert!(
                    scope.member(i).is_some(),
                    "{example:?}: {}",
                    scope.code.text(i)
                );
            }
        }
    }
}
