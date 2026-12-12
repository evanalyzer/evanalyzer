//! # preview
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::spawn_job;
use crate::jobs::{PreviewRequest, RunningJob, StartPreviewError};
use evanalyzer_core::PreviewTileSettings;
use log::{debug, error};

/// Starts a preview run restricted to the tiles visible in `viewport` (or
/// of the whole image, see [`PreviewRequest::whole_image`]). The
/// final merged objects are returned by [`RunningJob::wait`] in
/// [`JobOutput::preview_objects`](super::JobOutput::preview_objects).
pub(crate) fn start_preview(request: PreviewRequest) -> Result<RunningJob, StartPreviewError> {
    let breakpoints = request.breakpoints_to_run();
    // The debugger only where breakpoints act (not for the whole image).
    let debugger = request.script_debugger.filter(|_| !breakpoints.is_empty());
    let (mut job, output) = evanalyzer_core::generate_preview_job_with_breakpoints(
        request.settings,
        request.project_path,
        &breakpoints,
    )?;

    let vp = request.viewport;
    job.preview_tile_settings = Some(PreviewTileSettings {
        offset_x: vp.offset_x,
        offset_y: vp.offset_y,
        viewport_width: vp.viewport_width,
        viewport_height: vp.viewport_height,
        zoom: vp.zoom,
        process_all_tiles: request.whole_image,
    });

    // The viewport: as asked, else what this computer can take. The whole
    // image: no limit - all of it, as asked for.
    if !request.whole_image {
        let max = request
            .max_visible_tiles
            .unwrap_or_else(|| {
                crate::memory::viewer::preview_tiles(
                    crate::backend::local::system::cpu_ram_diagnostics().1,
                )
            })
            .max(1) as usize;
        match job.count_preview_visible_tiles() {
            Ok(tiles) if tiles > max => {
                debug!("Preview rejected: viewport covers {tiles} tiles (max {max})");
                return Err(StartPreviewError::TooManyTiles { tiles, max });
            }
            // Not being able to count is no reason to block the preview - the
            // job itself reports a real read error if there is one.
            Err(e) => error!("Failed to count visible preview tiles: {e:?}"),
            Ok(_) => {}
        }
    }

    job.breakpoint_tiles = request.breakpoint_tiles.max(1) as usize;
    job.script_debugger = debugger;

    let parallelism = job.recommended_parallelism();
    Ok(spawn_job(job, parallelism, Some(output)))
}
