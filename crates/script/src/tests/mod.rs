//! # Tests of the script crate
//!
//! The lexer, parser and format tests, and the whole pipeline (source to
//! output) with the conformance suite against CPython (`run`).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

mod builtin_docs;
mod format;
mod host;
mod lexer;
mod matplotlib;
mod members;
mod pandas;
mod parser;
mod run;
mod scipy;
mod stdlib;
mod table;
