//! # keep_image
//!
//! Keeps an image of the tile pass - the pipeline's image at a step, a
//! memory slot - for a whole-image command that reads it.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-16
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::{ExecutionScope, ImageAlgorithm};
use crate::pipeline::{
    pipeline_cache::{CacheAddress, GlobalPipelineCache, KeptImage, KeptSource},
    pipeline_context::PipelineContext,
};
use evanalyzer_cfg::core_types::{CitationMetadata, ImageTile, InternalErrors, MemoryId};

/// Keeps `source` of each tile under [`CacheAddress::Kept`] - added by the
/// job generator to the tile commands at the place of a whole-image command
/// that reads it (`ImageAlgorithm::kept_image`): whole-image commands run
/// after every tile command, when the pipeline's image and its memory slots
/// are gone. The command frees the kept tiles when it's done.
///
/// `pub(crate)` - internal: a fully `pub` command here would become a
/// pipeline command the user can add.
pub(crate) struct KeepImage {
    pub id: KeptImage,
    pub source: KeptSource,
    /// The whole-image command it keeps the image for (in errors).
    pub command: &'static str,
}

impl ImageAlgorithm for KeepImage {
    fn execute(
        &self,
        ctx: &mut PipelineContext,
        cache: &mut GlobalPipelineCache,
    ) -> Result<(), InternalErrors> {
        // No copy: shares the buffer (a later step changing the pipeline's
        // image copies it then).
        let image = match self.source {
            KeptSource::PipelineStep => ctx.image.clone(),
            KeptSource::Memory(id) => cache
                .image_cache
                .get(&CacheAddress::memory(id, ctx.scope)?)
                .ok_or_else(|| {
                    InternalErrors::CacheMiss(format!(
                        "{}: memory slot {} is empty at this step - store an image there \
                         (Image Cache) before it",
                        self.command,
                        slot_number(id)
                    ))
                })?,
        };
        let size = image.size();
        let tile = ImageTile {
            offset_x: ctx.image_meta.image_tile_info.offset_x,
            offset_y: ctx.image_meta.image_tile_info.offset_y,
            width: size.width,
            height: size.height,
        };
        cache
            .image_cache
            .insert(CacheAddress::Kept((self.id, tile)), image);
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Keep Image"
    }

    fn cite(&self) -> Vec<&'static CitationMetadata> {
        Vec::new()
    }

    fn execution_scope(&self) -> ExecutionScope {
        ExecutionScope::Tile
    }

    /// The kept image's own copy when a later step changes the pipeline's
    /// image (f32 gray).
    fn ram_per_tile_pixel(&self) -> f64 {
        match self.source {
            KeptSource::PipelineStep => 4.0,
            KeptSource::Memory(_) => 0.0,
        }
    }
}

fn slot_number(id: MemoryId) -> u32 {
    match id {
        MemoryId::PipelineContext(n) | MemoryId::ProjectCache(n) | MemoryId::ModuleContext(n) => n,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{Image, ImageSize};
    use crate::pipeline::scope::{Scope, ScopeId};
    use std::sync::Arc;

    fn ctx(width: usize, height: usize) -> PipelineContext {
        let values = (0..width * height).map(|i| i as f32).collect();
        let mut ctx = PipelineContext::new_from_image_test(
            Image::new(ImageSize { width, height }, values).unwrap(),
        )
        .unwrap();
        ctx.image_meta.image_tile_info.offset_x = 64;
        ctx.image_meta.image_tile_info.offset_y = 32;
        ctx
    }

    fn kept_tile(width: usize, height: usize) -> ImageTile {
        ImageTile {
            offset_x: 64,
            offset_y: 32,
            width,
            height,
        }
    }

    /// The pipeline's image is kept as it is (the same buffer, no copy),
    /// under the tile's offset and the image's size.
    #[test]
    fn the_pipeline_step_image_is_kept_without_a_copy() {
        let mut ctx = ctx(3, 2);
        let mut cache = GlobalPipelineCache::default();
        let keep = KeepImage {
            id: KeptImage(7),
            source: KeptSource::PipelineStep,
            command: "Measure Texture",
        };
        keep.execute(&mut ctx, &mut cache).unwrap();
        let kept = cache
            .image_cache
            .get(&CacheAddress::Kept((KeptImage(7), kept_tile(3, 2))))
            .expect("kept");
        assert!(Arc::ptr_eq(&kept, &ctx.image));
        assert_eq!(
            kept.as_f32_slice().unwrap(),
            &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0]
        );
    }

    /// A memory slot's image is kept with that image's own size (not the
    /// pipeline's image's).
    #[test]
    fn a_memory_slot_is_kept_with_its_own_size() {
        let mut ctx = ctx(3, 2);
        let mut cache = GlobalPipelineCache::default();
        let stored = Arc::new(crate::image::ImageContainer::F32Gray(
            crate::image::ManagedImage {
                data: Image::new(
                    ImageSize {
                        width: 2,
                        height: 2,
                    },
                    vec![9.0; 4],
                )
                .unwrap(),
                tile_offset: Default::default(),
                plane: None,
                dimensionality: Default::default(),
            },
        ));
        let slot = MemoryId::PipelineContext(2);
        cache.image_cache.insert(
            CacheAddress::memory(slot, Scope::Global).unwrap(),
            stored.clone(),
        );
        let keep = KeepImage {
            id: KeptImage(1),
            source: KeptSource::Memory(slot),
            command: "Measure Texture",
        };
        keep.execute(&mut ctx, &mut cache).unwrap();
        let kept = cache
            .image_cache
            .get(&CacheAddress::Kept((KeptImage(1), kept_tile(2, 2))))
            .expect("kept at the slot image's size");
        assert!(Arc::ptr_eq(&kept, &stored));
        assert!(
            cache
                .image_cache
                .get(&CacheAddress::Kept((KeptImage(1), kept_tile(3, 2))))
                .is_none()
        );
    }

    /// An empty slot is a cache miss naming the command and the slot.
    #[test]
    fn an_empty_memory_slot_is_a_cache_miss_naming_the_slot() {
        for slot in [MemoryId::PipelineContext(5), MemoryId::ProjectCache(5)] {
            let mut ctx = ctx(2, 2);
            let mut cache = GlobalPipelineCache::default();
            let keep = KeepImage {
                id: KeptImage(1),
                source: KeptSource::Memory(slot),
                command: "Measure Colocalization",
            };
            let err = keep.execute(&mut ctx, &mut cache).unwrap_err();
            match err {
                InternalErrors::CacheMiss(msg) => {
                    assert!(msg.starts_with("Measure Colocalization:"), "{msg}");
                    assert!(msg.contains("memory slot 5 is empty"), "{msg}");
                }
                other => panic!("expected a cache miss, got {other}"),
            }
        }
    }

    /// A module's slot outside a module is refused; inside one it reads the
    /// module instance's slot.
    #[test]
    fn a_module_slot_is_read_from_the_module_instance() {
        let slot = MemoryId::ModuleContext(3);
        let keep = KeepImage {
            id: KeptImage(2),
            source: KeptSource::Memory(slot),
            command: "Measure Texture",
        };
        let mut global = ctx(2, 2);
        let mut cache = GlobalPipelineCache::default();
        assert!(matches!(
            keep.execute(&mut global, &mut cache),
            Err(InternalErrors::InvalidArgument(_))
        ));

        let mut scoped = ctx(2, 2);
        scoped.scope = Scope::Scoped(ScopeId(4));
        let err = keep.execute(&mut scoped, &mut cache).unwrap_err();
        assert!(err.to_string().contains("memory slot 3"), "{err}");
        let image = scoped.image.clone();
        cache
            .image_cache
            .insert(CacheAddress::ModuleMemory(ScopeId(4), 3), image.clone());
        keep.execute(&mut scoped, &mut cache).unwrap();
        let kept = cache
            .image_cache
            .get(&CacheAddress::Kept((KeptImage(2), kept_tile(2, 2))))
            .unwrap();
        assert!(Arc::ptr_eq(&kept, &image));
    }

    #[test]
    fn it_is_a_tile_command_citing_nothing() {
        let step = KeepImage {
            id: KeptImage(0),
            source: KeptSource::PipelineStep,
            command: "x",
        };
        let memory = KeepImage {
            id: KeptImage(0),
            source: KeptSource::Memory(MemoryId::ProjectCache(1)),
            command: "x",
        };
        assert_eq!(step.name(), "Keep Image");
        assert!(step.cite().is_empty());
        assert!(matches!(step.execution_scope(), ExecutionScope::Tile));
        assert_eq!(step.ram_per_tile_pixel(), 4.0);
        assert_eq!(memory.ram_per_tile_pixel(), 0.0);
        assert_eq!(slot_number(MemoryId::ModuleContext(9)), 9);
        assert_eq!(slot_number(MemoryId::ProjectCache(8)), 8);
    }
}
