//! # commands
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-26
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

pub mod analyze;
pub(crate) mod common;
pub mod export;
pub mod exports;
pub mod jobs;
pub mod llm;
pub mod project;
pub mod script;
#[cfg(test)]
pub(crate) mod test_support;
pub mod train;
pub mod trust;
pub mod view;
