//! # script_images
//!
//! What the tile pass does between the commands a Script step recorded: the
//! images the script keeps are freed after their last use, and those it
//! shows go to the preview.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::{ExecutionScope, ImageAlgorithm};
use crate::pipeline::{
    pipeline_cache::{CacheAddress, GlobalPipelineCache},
    pipeline_context::{PipelineContext, ShownImage},
};
use evanalyzer_cfg::core_types::{CitationMetadata, InternalErrors, MemoryId};

/// Frees memory slot `slot` - added by the job generator after the last
/// command that reads an image a script keeps.
pub(crate) struct FreeImage {
    pub slot: MemoryId,
}

impl ImageAlgorithm for FreeImage {
    fn execute(
        &self,
        ctx: &mut PipelineContext,
        cache: &mut GlobalPipelineCache,
    ) -> Result<(), InternalErrors> {
        let address = CacheAddress::memory(self.slot, ctx.scope)?;
        cache.image_cache.retain(|key| *key != address);
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Free Image"
    }

    fn cite(&self) -> Vec<&'static CitationMetadata> {
        Vec::new()
    }

    fn execution_scope(&self) -> ExecutionScope {
        ExecutionScope::Tile
    }

    /// No image is made: nothing to prepare.
    fn scratch_is_workspace(&self) -> bool {
        false
    }
}

/// Hands an image to the preview (a script's `show`) - only added for a
/// preview whose Show breakpoint is at the script's step.
pub(crate) struct ShowImage {
    /// `None`: the pipeline's current image.
    pub slot: Option<MemoryId>,
    pub line: u32,
    pub label: String,
}

impl ImageAlgorithm for ShowImage {
    fn execute(
        &self,
        ctx: &mut PipelineContext,
        cache: &mut GlobalPipelineCache,
    ) -> Result<(), InternalErrors> {
        if ctx.shown.is_none() {
            return Ok(());
        }
        let image = match self.slot {
            None => ctx.image.clone(),
            Some(slot) => cache
                .image_cache
                .get(&CacheAddress::memory(slot, ctx.scope)?)
                .ok_or_else(|| InternalErrors::CacheMiss("show: the image is gone".into()))?,
        };
        if let Some(shown) = ctx.shown.as_mut() {
            ShownImage::record(shown, self.line, self.label.clone(), image);
        }
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Show Image"
    }

    fn cite(&self) -> Vec<&'static CitationMetadata> {
        Vec::new()
    }

    fn execution_scope(&self) -> ExecutionScope {
        ExecutionScope::Tile
    }

    fn scratch_is_workspace(&self) -> bool {
        false
    }
}
