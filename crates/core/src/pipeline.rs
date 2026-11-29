//! # pipeline
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

pub mod image_cache;
pub mod object_cache;
// The `Pipeline` type, named like its parent folder.
#[allow(clippy::module_inception)]
pub mod pipeline;
pub mod pipeline_cache;
pub mod pipeline_context;
pub mod pipeline_measure;
pub mod scope;
pub mod step_roles;
