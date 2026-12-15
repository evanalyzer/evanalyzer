//! # errors
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The messages are shown to the user.

use thiserror::Error;

#[derive(Error, Debug)]
pub enum LlmError {
    /// The provider couldn't be reached or refused the request (network,
    /// key, quota, model not loaded, ...). Its text as the provider gave it.
    #[error("LLM backend error: {0}")]
    Backend(String),

    /// The answer hit the token limit before the project file was done.
    /// Raise the backend's `max_tokens`.
    #[error("the model's answer was cut off at its token limit")]
    Truncated,

    /// The provider's safety check declined the request.
    #[error("the model declined the request")]
    Refused,

    /// The task needs the current project, but the request has none.
    #[error("this task needs the current project")]
    MissingProject,

    /// The model's last answer still wasn't a valid project file after
    /// [`MAX_ATTEMPTS`](crate::MAX_ATTEMPTS) tries. The problems of that last answer.
    #[error("the model's answer is not a valid project file: {0}")]
    InvalidReply(String),
}
