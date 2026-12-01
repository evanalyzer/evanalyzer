//! # training
//!
//! Training a pixel or object classifier ([`TrainingRequest`]) or a
//! deep-learning network ([`NetworkTrainingRequest`]), a training running
//! ([`RunningTraining`]), and training in this process ([`local`],
//! [`network`]).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-22
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

pub(crate) mod local;
mod models;
pub(crate) mod network;
mod scores;
mod summary;
mod types;

pub use models::*;
/// The numbers of a training's check (share right, F1) - for front ends.
pub use scores::{ClassCheckExt, ClassifierCheckExt, HeldBackCountExt};
pub use summary::describe_training_stats;
pub use types::*;
