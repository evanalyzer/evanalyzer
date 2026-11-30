//! # viewport_image_controller
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::UiState;
use crate::editor::histogram_controller::HistogramController;
use crate::editor::image_meta_controller::ImageMetaController;
use crate::editor::viewport_cache::{ViewportCache, effective_cache_mb, this_computer_ram_bytes};
use crate::editor::viewport_controller::ViewportController;
use crate::{
    AppWindow, ChannelInfo, ChannelState, DialogType, GlobalAppState, ImageMetaData,
    ImagePixelInfo, IntensityProjection, LayoutState, PixelExtra, PixelValue, ViewportMemoryState,
    ViewportState as ViewportSlintState, WarningState,
};
use evanalyzer_app::project::GlobalImageSettingsExt;
use evanalyzer_app::user::{PerformanceSettings, ViewportMemorySettings};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_cfg::settings::images_settings::{
    TStackHandling, TStackSettings, ZStackHandling, ZStackSettings,
};
use log::warn;
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub(crate) struct ViewportImageController {
    pub(crate) ui: slint::Weak<AppWindow>,
    pub(crate) app_state: Arc<UiState>,
    pub(crate) playback_timer: Timer,
    pub(crate) redraw_debounce_timer: Timer,
    /// Trailing timer for the pixel-info HUD throttle (see
    /// `sync_pixel_info_throttled`) - separate from `redraw_debounce_timer`
    /// so the two don't cancel each other.
    pub(crate) pixel_info_throttle_timer: Timer,
    pub(crate) last_pixel_info_sync: Mutex<Instant>,
    /// The pointer was over the image at the last pixel-info update - so
    /// leaving it dims the values once, not on every move off the image.
    pub(crate) pointer_on_image: AtomicBool,
    pub(crate) viewport_controller: Arc<ViewportController>,
    pub(crate) viewport_cache: Arc<ViewportCache>,
    pub(crate) histogram_controller: Arc<HistogramController>,
    pub(crate) image_meta_controller: Arc<ImageMetaController>,
}

impl ViewportImageController {
    pub fn new(
        ui: slint::Weak<AppWindow>,
        app_state: Arc<UiState>,
        viewport_controller: Arc<ViewportController>,
        viewport_cache: Arc<ViewportCache>,
        histogram_controller: Arc<HistogramController>,
        image_meta_controller: Arc<ImageMetaController>,
    ) -> Self {
        Self {
            ui,
            app_state,
            playback_timer: Timer::default(),
            redraw_debounce_timer: Timer::default(),
            pixel_info_throttle_timer: Timer::default(),
            last_pixel_info_sync: Mutex::new(Instant::now()),
            pointer_on_image: AtomicBool::new(false),
            viewport_controller,
            viewport_cache,
            histogram_controller,
            image_meta_controller,
        }
    }

    /// See `ViewportState.max_layer_extent` - i16 range in physical
    /// pixels, with room for a display scale factor of 2.
    const SOFTWARE_RENDERER_MAX_LAYER_EXTENT: f32 = 16000.0;

    /// Shows `settings` in the settings dialog's Viewport section.
    fn show_memory_settings(&self, settings: &ViewportMemorySettings) {
        if let Some(ui) = self.ui.upgrade() {
            let state = ui.global::<ViewportMemoryState>();
            state.set_tile_history_enabled(settings.tile_history_enabled);
            state.set_tile_history_budget_mb(settings.tile_history_budget_mb as i32);
            state.set_object_overlay_margin_px(settings.object_overlay_margin_px as i32);
            // With automatic sizing the sizes in effect are shown (and kept as
            // the starting point if it's switched off).
            let (tile_mb, overview_mb) = effective_cache_mb(settings);
            let (auto_tile, auto_overview) =
                ViewportMemorySettings::auto_cache_mb(this_computer_ram_bytes());
            state.set_cache_sizes_auto(settings.cache_sizes_auto);
            state.set_auto_cache_note(
                format!(
                    "{:.0} GB RAM: {auto_tile} MB tiles, {auto_overview} MB overviews",
                    this_computer_ram_bytes() as f64 / (1024.0 * 1024.0 * 1024.0)
                )
                .into(),
            );
            state.set_tile_cache_mb(tile_mb as i32);
            state.set_overview_cache_mb(overview_mb as i32);
            state.set_free_caches_on_analysis(settings.free_caches_on_analysis);
            state.set_objects_as_table(settings.objects_as_table);
            state.set_reduce_motion(settings.reduce_motion);
            // Automatic: the numbers it gives here shown (and kept as the
            // starting point if switched off).
            let ram = this_computer_ram_bytes();
            let auto_preview = ViewportMemorySettings::auto_preview_tiles(ram);
            let auto_breakpoint = ViewportMemorySettings::auto_breakpoint_tiles(ram);
            let gb = ram as f64 / (1024.0 * 1024.0 * 1024.0);
            state
                .set_auto_preview_tiles_note(format!("{gb:.0} GB RAM here: {auto_preview}").into());
            state.set_auto_breakpoint_tiles_note(
                format!("{gb:.0} GB RAM: {auto_breakpoint}").into(),
            );
            state.set_preview_tiles_auto(settings.preview_tiles_auto);
            state.set_preview_tiles(if settings.preview_tiles_auto {
                auto_preview
            } else {
                settings.preview_tiles
            } as i32);
            state.set_breakpoint_tiles_auto(settings.breakpoint_tiles_auto);
            state.set_software_renderer(settings.software_renderer);
            state.set_breakpoint_tiles(settings.effective_breakpoint_tiles(ram) as i32);
            let cores = evanalyzer_app::backend::local::cpu_ram_diagnostics().0;
            state.set_auto_undo_history_note(
                format!(
                    "{gb:.0} GB RAM, {cores} cores: {} MB",
                    settings.auto_undo_history_mb(ram, cores)
                )
                .into(),
            );
            state.set_undo_history_auto(settings.undo_history_auto);
            state.set_undo_history_mb(settings.effective_undo_history_mb(ram, cores) as i32);
            state.set_auto_scale_new_images(settings.auto_scale_new_images);
            state.set_color_channels_without_wavelength(settings.color_channels_without_wavelength);
        }
    }

    /// Shows `performance` (how much of this computer EVAnalyzer may use)
    /// in the settings dialog; with Auto the numbers in effect now.
    fn show_performance_settings(&self, performance: &PerformanceSettings) {
        if let Some(ui) = self.ui.upgrade() {
            let state = ui.global::<ViewportMemoryState>();
            let (cores, ram) = evanalyzer_app::backend::local::cpu_ram_diagnostics();
            let ram_mb = (ram / (1024 * 1024)) as u32;
            state.set_resources_note(
                format!(
                    "now: {cores} cores, {:.0} GB",
                    ram as f64 / (1024.0 * 1024.0 * 1024.0)
                )
                .into(),
            );
            state.set_max_threads_auto(performance.max_threads.is_none());
            state.set_max_threads(performance.max_threads.unwrap_or(cores as u32) as i32);
            state.set_max_ram_auto(performance.max_ram_mb.is_none());
            state.set_max_ram_mb(performance.max_ram_mb.unwrap_or(ram_mb) as i32);
        }
    }

    /// Takes over the performance settings the dialog shows now - saved if
    /// they changed (in effect from the next start).
    fn apply_performance_settings_from_ui(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<ViewportMemoryState>();
        let performance = PerformanceSettings {
            max_threads: (!state.get_max_threads_auto())
                .then(|| state.get_max_threads().max(1) as u32),
            max_ram_mb: (!state.get_max_ram_auto()).then(|| state.get_max_ram_mb().max(1) as u32),
        };
        if performance != self.app_state.performance_settings() {
            self.app_state.save_performance_settings(performance);
        }
    }

    /// Takes over what the settings dialog's Viewport section shows now -
    /// only what changed, so an Apply of other settings costs nothing here.
    fn apply_memory_settings_from_ui(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<ViewportMemoryState>();
        let before = self.viewport_controller.memory_settings();
        let settings = ViewportMemorySettings {
            tile_history_enabled: state.get_tile_history_enabled(),
            tile_history_budget_mb: state.get_tile_history_budget_mb().max(0) as u32,
            object_overlay_margin_px: state.get_object_overlay_margin_px().max(0) as u32,
            tile_cache_mb: (state.get_tile_cache_mb().max(0) as u32)
                .max(ViewportMemorySettings::MIN_CACHE_MB),
            overview_cache_mb: (state.get_overview_cache_mb().max(0) as u32)
                .max(ViewportMemorySettings::MIN_CACHE_MB),
            free_caches_on_analysis: state.get_free_caches_on_analysis(),
            objects_as_table: state.get_objects_as_table(),
            reduce_motion: state.get_reduce_motion(),
            preview_tiles_auto: state.get_preview_tiles_auto(),
            // Automatic: the number shown is what auto gives - the own one
            // stays (it's the field's starting point when switched off).
            preview_tiles: if state.get_preview_tiles_auto() {
                before.preview_tiles
            } else {
                state.get_preview_tiles().max(1) as u32
            },
            breakpoint_tiles_auto: state.get_breakpoint_tiles_auto(),
            software_renderer: state.get_software_renderer(),
            breakpoint_tiles: if state.get_breakpoint_tiles_auto() {
                before.breakpoint_tiles
            } else {
                state.get_breakpoint_tiles().max(1) as u32
            },
            auto_scale_new_images: state.get_auto_scale_new_images(),
            color_channels_without_wavelength: state.get_color_channels_without_wavelength(),
            cache_sizes_auto: state.get_cache_sizes_auto(),
            undo_history_auto: state.get_undo_history_auto(),
            undo_history_mb: if state.get_undo_history_auto() {
                before.undo_history_mb
            } else {
                state.get_undo_history_mb().max(1) as u32
            },
        };
        if settings.objects_as_table != before.objects_as_table {
            ui.global::<LayoutState>()
                .set_objects_as_table(settings.objects_as_table);
        }
        if settings != before {
            self.apply_memory_settings(settings);
        }
    }

    /// Applies `settings` to the viewport and saves them on this computer.
    fn apply_memory_settings(&self, settings: ViewportMemorySettings) {
        self.app_state.set_undo_budget(&settings);
        self.viewport_controller
            .set_memory_settings(settings.clone());
        self.app_state.save_viewport_memory_settings(settings);
    }

    pub fn attach_callbacks(self: &Rc<Self>) {
        let ui_handle = self.ui.clone();
        if let Some(ui) = ui_handle.upgrade() {
            // The software renderer stores scene coordinates as
            // i16 - layers scaled past that mid-gesture are hidden instead
            // of drawn misplaced (see `ViewportState.max_layer_extent`).
            if crate::renderer::is_software() {
                ui.global::<ViewportSlintState>()
                    .set_max_layer_extent(Self::SOFTWARE_RENDERER_MAX_LAYER_EXTENT);
            }

            // Viewport memory settings (Viewport section of the settings
            // dialog): shown when it opens, taken over on Apply.
            let settings = self.viewport_controller.memory_settings();
            self.show_memory_settings(&settings);
            self.show_performance_settings(&self.app_state.performance_settings());
            // The objects' view to start with.
            ui.global::<LayoutState>()
                .set_objects_as_table(settings.objects_as_table);
            let manager = self.clone();
            ui.global::<ViewportMemoryState>().on_load(move || {
                manager.show_memory_settings(&manager.viewport_controller.memory_settings());
                manager.show_performance_settings(&manager.app_state.performance_settings());
            });
            let manager = self.clone();
            ui.global::<ViewportMemoryState>().on_apply(move || {
                manager.apply_memory_settings_from_ui();
                manager.apply_performance_settings_from_ui();
            });
            let manager = self.clone();
            ui.global::<ViewportMemoryState>()
                .on_reset_to_defaults(move || {
                    manager.show_memory_settings(&ViewportMemorySettings::default());
                    manager.show_performance_settings(&PerformanceSettings::default());
                });

            // Viewport size changed
            let manager = self.clone();
            ui.global::<ViewportSlintState>()
                .on_report_viewport_size(move |width, height| {
                    manager
                        .update_viewport_size_in_viewport_state(width, height)
                        .ok();
                });

            // Viewport moved (panned)
            let manager = self.clone();
            ui.global::<ViewportSlintState>().on_report_viewport_moved(
                move |offset_x, offset_y| {
                    manager
                        .update_viewport_position_in_viewport_state(offset_x, offset_y)
                        .ok();
                },
            );

            // Viewport zoomed (panned)
            let manager = self.clone();
            ui.global::<ViewportSlintState>().on_report_viewport_zoomed(
                move |zoom, offset_x, offset_y| {
                    manager
                        .update_viewport_zoom_in_viewport_state(zoom, offset_x, offset_y)
                        .ok();
                },
            );

            // The 3D view on/off, turned or zoomed
            let manager = Rc::clone(self);
            ui.global::<ViewportSlintState>().on_volume_view_changed(
                move |on, yaw, pitch, zoom, turning| {
                    let camera = crate::editor::viewport_volume::Camera { yaw, pitch, zoom };
                    manager
                        .viewport_controller
                        .set_volume_view(on.then_some((camera, turning)));
                },
            );

            // The orthogonal views on/off, their crosshair moved
            let manager = Rc::clone(self);
            ui.global::<ViewportSlintState>()
                .on_ortho_changed(move |on| manager.viewport_controller.set_ortho(on));
            let manager = Rc::clone(self);
            ui.global::<ViewportSlintState>()
                .on_ortho_cross_moved(move |x, y| {
                    manager.viewport_controller.set_ortho_cross(x, y)
                });

            // Viewport mouse moved
            let manager = Rc::clone(self);
            ui.global::<ViewportSlintState>()
                .on_report_mouse_moved(move |x, y| {
                    manager.update_mouse_position_in_viewport_state(x, y);
                    manager.sync_pixel_info_throttled();
                });

            // Channel options changed
            let manager = Rc::clone(self);
            ui.global::<ChannelState>().on_channel_state_changed(
                move |channels_model,
                      _series,
                      z_stack,
                      t_stack,
                      projection,
                      _selected_channel_idx,
                      playback_speed| {
                    manager.update_channel_options_in_project(
                        channels_model.iter().collect(),
                        z_stack,
                        t_stack,
                        projection,
                        playback_speed as f32,
                    );
                },
            );

            // Active series changed
            let manager = Rc::clone(self);
            ui.global::<ChannelState>()
                .on_active_series_changed(move |active_series| {
                    manager.update_active_series_in_project(&active_series);
                    // E.g. the auto preview, for the new series.
                    manager.app_state.image_opened();
                });

            // Active channel changed
            let manager = Rc::clone(self);
            ui.global::<ChannelState>()
                .on_active_channel_changed(move |active_channel| {
                    manager.update_active_channel_in_project(&active_channel);
                });

            // The channel keys: 0…9, [ ]
            let ui_weak = ui.as_weak();
            ui.global::<ChannelState>().on_show_channel(move |idx| {
                if let Some(ui) = ui_weak.upgrade() {
                    show_channel_key(&ui, idx);
                }
            });
            let ui_weak = ui.as_weak();
            ui.global::<ChannelState>().on_step_channel(move |step| {
                if let Some(ui) = ui_weak.upgrade() {
                    step_channel(&ui, step);
                }
            });

            // Play button toggeled
            let manager = Rc::clone(self);
            ui.global::<ChannelState>()
                .on_toggle_play(move |_play_active| {
                    manager.handle_play_button_toggled();
                });
        }
    }

    /// Updates the internal viewport dimensions and transformation parameters.
    ///
    /// This method refreshes the stored state of the viewing area, typically called
    /// when the window is resized or when the layout changes. It ensures that
    /// subsequent coordinate calculations for panning and zooming remain accurate
    /// relative to the new container size.
    ///
    /// ### Arguments
    /// * `width` - The new width of the viewport container in logical pixels.
    /// * `height` - The new height of the viewport container in logical pixels.
    /// * `zoom` - The current magnification level to be preserved or updated.
    /// * `offset_x` - The current horizontal translation to be preserved or updated.
    /// * `offset_y` - The current vertical translation to be preserved or updated.
    ///
    /// ### Returns
    /// * `Ok(())` if the viewport state was successfully updated.
    /// * `Err(InternalErrors)` if the state lock is poisoned or internal bounds are invalid.
    pub fn update_viewport_size_in_viewport_state(
        self: &Rc<Self>,
        width: f32,
        height: f32,
    ) -> Result<(), InternalErrors> {
        let was_zero_sized = {
            let state = self
                .viewport_controller
                .viewport_state
                .read()
                .expect("Failed to acquire read lock on viewport state");
            state.viewport_width <= 0.0 || state.viewport_height <= 0.0
        };

        {
            let mut state = self
                .viewport_controller
                .viewport_state
                .write()
                .expect("Failed to acquire write lock on viewport state");
            state.viewport_width = width;
            state.viewport_height = height;
        }

        // If the viewport just became valid and an image is already waiting to be
        // displayed, re-fire a full fit-to-screen redraw (the initial one was
        // skipped because the viewport dimensions were 0 at that point).
        let image_pending = was_zero_sized
            && width > 0.0
            && height > 0.0
            && self
                .app_state
                .get_project()
                .tmp_settings
                .current_image
                .is_some();

        if image_pending {
            self.viewport_controller.trigger_new_image_redraw();
            return Ok(());
        }

        self.on_viewport_transform_changed();

        Ok(())
    }

    /// Delay after the last pan/zoom/resize event before the sharp tile and
    /// the objects are re-rendered for the new view. Until then the viewport
    /// moves the textures already on screen (see `viewport.slint`).
    const VIEWPORT_REDRAW_DEBOUNCE: Duration = Duration::from_millis(150);

    /// Common follow-up of a pan, zoom or resize: the layers already follow
    /// the new transform in Slint, so only the navigator is updated now and
    /// the re-render waits until the gesture settles.
    fn on_viewport_transform_changed(self: &Rc<Self>) {
        self.viewport_controller
            .sync_navigator_from_viewport_state();

        self.redraw_debounce_timer.stop(); // Cancel any existing pending re-render
        let self_in = self.clone();
        self.redraw_debounce_timer.start(
            TimerMode::SingleShot,
            Self::VIEWPORT_REDRAW_DEBOUNCE,
            move || {
                self_in.viewport_controller.trigger_viewport_redraw();
            },
        );
    }

    pub fn update_viewport_zoom_in_viewport_state(
        self: &Rc<Self>,
        zoom: f32,
        offset_x: f32,
        offset_y: f32,
    ) -> Result<(), InternalErrors> {
        {
            let mut state = self
                .viewport_controller
                .viewport_state
                .write()
                .expect("Failed to acquire write lock on viewport state");
            state.zoom = zoom;
            state.offset_x = offset_x;
            state.offset_y = offset_y;
        }
        self.viewport_controller.sync_scale_bar_to_slint();
        self.on_viewport_transform_changed();

        Ok(())
    }

    pub fn update_viewport_position_in_viewport_state(
        self: &Rc<Self>,
        offset_x: f32,
        offset_y: f32,
    ) -> Result<(), InternalErrors> {
        {
            let mut state = self
                .viewport_controller
                .viewport_state
                .write()
                .expect("Failed to acquire write lock on viewport state");
            state.offset_x = offset_x;
            state.offset_y = offset_y;
        }
        self.on_viewport_transform_changed();

        Ok(())
    }

    /// Updates the cached mouse cursor coordinates within the internal viewport state.
    ///
    /// This method records the current mouse position relative to the UI container,
    /// allowing other pipeline processes to access the latest cursor location for
    /// coordinate transformations, hover effects, or region-of-interest calculations.
    ///
    /// ### Arguments
    /// * `x` - The horizontal position of the mouse relative to the viewport origin.
    /// * `y` - The vertical position of the mouse relative to the viewport origin.
    pub fn update_mouse_position_in_viewport_state(&self, x: f32, y: f32) {
        let mut state = self
            .viewport_controller
            .viewport_state
            .write()
            .expect("Failed to acquire write lock on viewport state");
        state.mouse_pos_x = x;
        state.mouse_pos_y = y;
    }

    /// Rate limit for `sync_actual_mouse_position_information_to_slint`: ~30
    /// updates/sec is imperceptibly different from unthrottled for a pixel
    /// value readout, but caps the per-move cost (project/viewport-state
    /// locks, a `format!()` per visible channel, and an
    /// `invoke_from_event_loop` dispatch) that raw mouse-move events would
    /// otherwise trigger at the input device's full poll rate (commonly
    /// 125-1000 Hz).
    const PIXEL_INFO_THROTTLE: Duration = Duration::from_millis(33);

    /// Throttled entry point for the mouse-move pixel-info HUD. Runs
    /// immediately if nothing has run in the last [`Self::PIXEL_INFO_THROTTLE`]
    /// (so the first move after the cursor was still feels instant), otherwise
    /// coalesces further moves into a single trailing update once the window
    /// elapses - so a fast drag doesn't leave a stale readout once it stops.
    pub fn sync_pixel_info_throttled(self: &Rc<Self>) {
        let now = Instant::now();
        let should_run_now = {
            let mut last = self.last_pixel_info_sync.lock().expect("Poisoned");
            if now.duration_since(*last) >= Self::PIXEL_INFO_THROTTLE {
                *last = now;
                true
            } else {
                false
            }
        };

        if should_run_now {
            self.pixel_info_throttle_timer.stop();
            self.sync_actual_mouse_position_information_to_slint();
        } else {
            let self_in = self.clone();
            self.pixel_info_throttle_timer.stop();
            self.pixel_info_throttle_timer.start(
                TimerMode::SingleShot,
                Self::PIXEL_INFO_THROTTLE,
                move || {
                    *self_in.last_pixel_info_sync.lock().expect("Poisoned") = Instant::now();
                    self_in.sync_actual_mouse_position_information_to_slint();
                },
            );
        }
    }

    /// What lies under the pointer, for the bar at the bottom of the image
    /// (`ImagePixelInfo`): the position in µm, each channel's value in the
    /// file's range (R, G and B for a colour image) in the colour it is
    /// drawn in, the breakpoint image's value while comparing and the
    /// prediction where the overlay shows values.
    ///
    /// Off the image nothing is read: the last values stay (dimmed - the
    /// pointer left the image).
    pub fn sync_actual_mouse_position_information_to_slint(&self) {
        let project = self.app_state.get_project();
        let pixel_sizes = project.get_pixel_sizes();

        let viewport_state = self
            .viewport_controller
            .viewport_state
            .read()
            .expect("Failed to acquire read lock on viewport state");

        let data_tmp = self
            .viewport_cache
            .active_high_res_data
            .read()
            .expect("Failed to acquire read lock on active high-res data");

        let Some((image_data, ctx)) = &*data_tmp else {
            // No active high-res data available, skip updating pixel info
            return;
        };

        // Calculate pixel coordinates locally (Fast Math)
        let local_x =
            (viewport_state.mouse_pos_x - ctx.draw_x) / (ctx.zoomed_w / ctx.image_w as f32);
        let local_y =
            (viewport_state.mouse_pos_y - ctx.draw_y) / (ctx.zoomed_h / ctx.image_h as f32);

        let on_image = local_x >= 0.0
            && local_x < ctx.image_w as f32
            && local_y >= 0.0
            && local_y < ctx.image_h as f32;
        if !on_image {
            if self.pointer_on_image.swap(false, Ordering::Relaxed) {
                let ui_weak = self.ui.clone();
                crate::helper::ui_thread::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_weak.upgrade() {
                        ui.global::<ImagePixelInfo>().set_over_image(false);
                    }
                })
                .ok();
            }
            return;
        }
        self.pointer_on_image.store(true, Ordering::Relaxed);

        let idx = (local_y as usize * ctx.image_w) + local_x as usize;
        let bits = ctx.bit_depth;
        let value_text = |normalized: f32| -> SharedString {
            slint::format!(
                "{:.0}",
                crate::editor::view_channel::raw_value(normalized, bits)
            )
        };

        let mut values = Vec::with_capacity(image_data.len());
        for channel in image_data.iter() {
            if channel.is_rgb {
                if let Some(rgb) = channel.rgb_at(idx) {
                    for (name, value, color) in [
                        ("Red", rgb[0], [0.86, 0.15, 0.15]),
                        ("Green", rgb[1], [0.09, 0.64, 0.29]),
                        ("Blue", rgb[2], [0.16, 0.42, 0.87]),
                    ] {
                        values.push(PixelValue {
                            name: name.into(),
                            text: value_text(value),
                            color: crate::helper::color_generators::color_from_rgb(color),
                        });
                    }
                }
            } else if let Some(raw_val) = channel.value_at(idx) {
                // An image without channel names: the names the channels
                // panel shows ("Channel 0").
                let name = evanalyzer_app::project::utils::channel_display_name(
                    &channel.name,
                    channel.c_stack,
                );
                values.push(PixelValue {
                    name: name.into(),
                    text: value_text(raw_val),
                    color: crate::helper::color_generators::color_from_rgb(channel.color),
                });
            }
        }

        let mut extras = Vec::new();
        // Comparing: the breakpoint image's value at the same pixel too.
        if self.viewport_controller.comparing() && viewport_state.zoom > 0.0 {
            let x = (viewport_state.mouse_pos_x - viewport_state.offset_x) / viewport_state.zoom;
            let y = (viewport_state.mouse_pos_y - viewport_state.offset_y) / viewport_state.zoom;
            if let Some(value) = self.viewport_controller.breakpoint_value_at(x, y) {
                extras.push(PixelExtra {
                    label: "Breakpoint".into(),
                    text: slint::format!("{value}"),
                });
            }
        }

        // The prediction overlay: the class predicted here, how probable.
        let prediction = self.viewport_controller.prediction.settings();
        if prediction.on && prediction.show_values && viewport_state.zoom > 0.0 {
            let x = (viewport_state.mouse_pos_x - viewport_state.offset_x) / viewport_state.zoom;
            let y = (viewport_state.mouse_pos_y - viewport_state.offset_y) / viewport_state.zoom;
            let value = self
                .viewport_controller
                .prediction
                .value_at(x, y)
                .or_else(|| {
                    let objects = self.viewport_controller.prediction.has_objects();
                    objects
                        .then(|| object_prediction_at(&project, &self.viewport_controller, x, y))
                        .flatten()
                });
            if let Some((class, percent)) = value {
                extras.push(PixelExtra {
                    label: "Prediction".into(),
                    text: slint::format!("{class} {percent} %"),
                });
            }
        }

        // The pixel sizes are in nm.
        let (um_x, um_y) = (pixel_sizes.x / 1000.0, pixel_sizes.y / 1000.0);
        let position = slint::format!("{:.2}, {:.2} µm", local_x * um_x, local_y * um_y);
        // As wide as the position can get on this image: its cell keeps that
        // width.
        let position_chars = position_chars(ctx.image_w as f32 * um_x, ctx.image_h as f32 * um_y);
        let digits = value_digits(bits);

        let ui_weak = self.ui.clone();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let info = ui.global::<ImagePixelInfo>();
                if let Some(model) = replace_rows(info.get_values(), values) {
                    info.set_values(model);
                }
                if let Some(model) = replace_rows(info.get_extras(), extras) {
                    info.set_extras(model);
                }
                info.set_position(position);
                info.set_position_chars(position_chars);
                info.set_digits(digits);
                info.set_over_image(true);
            }
        })
        .ok();
    }

    /// Updates the image channel configurations and multi-dimensional playback settings within the project.
    ///
    /// This method modifies how the project interprets and displays image data across
    /// different dimensions (Z-stack and Time), handles intensity projections, and
    /// manages visual channel properties.
    ///
    /// ### Arguments
    /// * `channels` - A list of `ChannelInfo` objects defining the visibility, color, and mapping for each image channel.
    /// * `z_stack` - The index of the currently active focal plane in a 3D image stack.
    /// * `t_stack` - The index of the currently active time frame in a temporal sequence.
    /// * `projection` - The strategy used to flatten multi-layer data (e.g., Maximum Intensity Projection, Average, or None).
    /// * `playback_speed` - The rate at which the time series (T-stack) is played back in the UI.
    ///
    /// ### Returns
    /// * `Ok(())` if the project settings were successfully updated and propagated.
    /// * `Err(InternalErrors)` if the provided indices are out of range or the project state is immutable.
    pub fn update_channel_options_in_project(
        &self,
        channels: Vec<ChannelInfo>,
        z_stack: i32,
        t_stack: i32,
        projection: IntensityProjection,
        playback_speed: f32,
    ) {
        let mut project = self.app_state.get_project_write();
        let mut channel_visibility: BTreeMap<i32, bool> = BTreeMap::new();

        for ch in &channels {
            channel_visibility.insert(ch.idx, ch.active);
        }

        let (z_range, z_projection) = match projection {
            IntensityProjection::SingleStack => {
                (Some(z_stack..=z_stack), ZStackHandling::SingleStack)
            }
            IntensityProjection::AllStacks => (Some(z_stack..=z_stack), ZStackHandling::AllStacks),
            IntensityProjection::Max => (None, ZStackHandling::MaxIntensity),
            IntensityProjection::Min => (None, ZStackHandling::MinIntensity),
            IntensityProjection::Avg => (None, ZStackHandling::AvgIntensity),
            IntensityProjection::Sum => (None, ZStackHandling::SumIntensity),
            IntensityProjection::Middle => (None, ZStackHandling::TakeTheMiddle),
            // The analysis takes every plane; the viewer shows this one.
            IntensityProjection::Volume => (Some(z_stack..=z_stack), ZStackHandling::Volume3d),
        };

        let plane_before = project.get_shown_plane();
        let analyzed_before = analyzed_plane(&project);

        // Between planes (2D) and volumes (3D) the size settings change
        // meaning (an area, a volume): the ones set need a look.
        let was_volume = project
            .get_z_stack()
            .is_some_and(|z| z.z_projection == ZStackHandling::Volume3d);
        if was_volume != (z_projection == ZStackHandling::Volume3d) {
            let sizes = evanalyzer_app::modules::size_settings_set(&project.settings);
            if !sizes.is_empty() {
                self.show_size_settings_warning(z_projection == ZStackHandling::Volume3d, sizes);
            }
        }

        // Store the new settings to the project - in grayscale mode with
        // one visible channel at most; the list then shows that, too.
        let allowed = project.with_one_visible_channel(&channel_visibility);
        self.show_channel_visibilities(allowed.clone(), allowed != channel_visibility);

        project.set_global_preferences(&allowed);

        project.images.settings.set_global_z_stack(&ZStackSettings {
            z_projection,
            z_range,
        });

        // Frame navigation must not touch the project's frame interval.
        let frame_interval = project
            .images
            .settings
            .t_stack
            .as_ref()
            .and_then(|t| t.frame_interval);
        project.images.settings.set_global_t_stack(&TStackSettings {
            playback_speed,
            t_stack,
            stack_handling: TStackHandling::AllStacks,
            frame_interval,
        });
        // Another plane or frame shows other objects.
        let redraw_objects = project.get_shown_plane() != plane_before
            && (!project.get_objects().unwrap_or(&[]).is_empty()
                || !project.get_preview_objects().is_empty());
        let analyzed_changed = analyzed_plane(&project) != analyzed_before;
        drop(project);

        self.viewport_controller
            .trigger_redraw_low_res_and_high_res();
        if redraw_objects {
            self.viewport_controller.trigger_image_redraw_objects();
        }
        // E.g. the results' split view: its objects of this plane. A
        // projection (Max, …) shows no one slice: its hidden Z slider says
        // nothing.
        let z = matches!(
            projection,
            IntensityProjection::SingleStack
                | IntensityProjection::AllStacks
                | IntensityProjection::Volume
        )
        .then(|| z_stack.max(0) as u32);
        self.app_state.plane_changed(z, t_stack.max(0) as u32);
        // E.g. the auto preview, of this plane - while the frames play
        // not of each one: of the one shown once they stop (see
        // `handle_play_button_toggled`).
        if analyzed_changed && !self.is_playing() {
            self.app_state.analyzed_plane_changed();
        }
    }

    fn is_playing(&self) -> bool {
        self.ui
            .upgrade()
            .is_some_and(|ui| ui.global::<ChannelState>().get_is_play_active())
    }

    /// The warning after switching the z-stacks between planes and volumes
    /// (`to_volumes`): `sizes` are the size settings set ("Pipeline ›
    /// Command: Setting"), made for the other one.
    fn show_size_settings_warning(&self, to_volumes: bool, sizes: Vec<String>) {
        let (now, before) = match to_volumes {
            true => ("volumes (px³ / nm³)", "areas"),
            false => ("areas (px² / nm²)", "volumes"),
        };
        let message = format!(
            "The z-stacks are now analyzed as {}. These size settings are {now} now - \
             set as {before}, they probably need new values:\n\n{}",
            if to_volumes {
                "volumes (3D)"
            } else {
                "planes (2D)"
            },
            sizes.join("\n")
        );
        let ui = self.ui.clone();
        let _ = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui.upgrade() {
                let warning = ui.global::<WarningState>();
                warning.set_info(false);
                warning.set_title("Check the size settings".into());
                warning.set_message(message.into());
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::Warning);
            }
        });
    }

    /// Shows how many channels are visible - and with `update_rows` which,
    /// when grayscale mode changed the user's choice.
    fn show_channel_visibilities(&self, visibilities: BTreeMap<i32, bool>, update_rows: bool) {
        let ui = self.ui.clone();
        crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui.upgrade() else {
                return;
            };
            let visible = visibilities.values().filter(|visible| **visible).count();
            ui.global::<ChannelState>().set_active_count(visible as i32);

            if !update_rows {
                return;
            }

            let channels = ui.global::<ChannelState>().get_channels().clone();

            for row in 0..channels.row_count() {
                if let Some(mut channel) = channels.row_data(row)
                    && let Some(visible) = visibilities.get(&channel.idx)
                {
                    channel.active = *visible;
                    channels.set_row_data(row, channel);
                }
            }
            ui.global::<ChannelState>()
                .set_channels(std::rc::Rc::new(channels).into());
        })
        .ok();
    }

    /// Updates the currently selected image channel in the project and triggers a UI histogram refresh.
    ///
    /// This method sets the global channel focus within the project state and dispatches a
    /// background task to synchronize the histogram sliders for both high-resolution
    /// and low-resolution pipelines.
    ///
    /// ### Arguments
    /// * `selected_channel` - A reference to the integer index of the channel to be set as active.
    ///
    /// ### Side Effects
    /// * Updates the project's global state via `set_global_selected_channel`.
    /// * Dispatches a `DrawingTask` with the `UpdateHistoSliders` job to the worker threads
    ///   using `TaskDispatch::Both`.
    pub fn update_active_channel_in_project(&self, selected_channel: &i32) {
        {
            let mut project = self.app_state.get_project_write();
            project
                .images
                .settings
                .set_global_selected_channel(selected_channel);
        } // write lock dropped before sync_histogram_settings_to_slint acquires read lock
        self.histogram_controller.sync_histogram_settings_to_slint();
        self.viewport_controller
            .trigger_redraw_low_res_and_high_res();
    }

    /// Sets a new active image series in the project and initializes the rendering pipeline for the new data.
    ///
    /// This method updates the project's current series index and dispatches a comprehensive
    /// background task to reset the viewport, recalculate histograms, and automatically
    /// adjust display settings to fit the new series to the screen.
    ///
    /// ### Arguments
    /// * `selected_series` - A reference to the index of the series to be activated.
    ///
    /// ### Side Effects
    /// * **State Update:** Updates the project's active series via `set_active_series`.
    /// * **Viewport Reset:** Flags the task as `is_new_series` and `fit_to_screen`, forcing
    ///   the UI to re-center and scale the image.
    /// * **Auto-Adjustment:** Sets `auto_adjust_if_not_set` to true, which typically triggers
    ///   automatic contrast or leveling if no previous settings exist.
    /// * **Task Dispatch:** Sends a `DrawingTask` containing both `UpdateImageViewport`
    ///   and `UpdateHistoSliders` jobs to all worker threads.
    pub fn update_active_series_in_project(&self, selected_series: &i32) {
        {
            let mut project = self.app_state.get_project_write();
            project.set_active_series(selected_series);
        } // write lock dropped before sync_image_meta_to_slint acquires read lock
        if self
            .image_meta_controller
            .sync_image_meta_to_slint()
            .is_err()
        {
            warn!("Failed to sync image metadata to Slint after series change");
        }
        self.viewport_controller.trigger_new_series_redraw();
    }

    /// Starts or stops timer-driven T-stack playback based on the Slint side's
    /// `is_play_active` state, which is already flipped by the time this runs.
    ///
    /// This must be the *only* place `on_toggle_play` is ever registered
    /// (see `attach_callbacks`) - it used to re-register a fresh
    /// `on_toggle_play` handler on every call instead of just running this
    /// logic directly, which replaced the handler installed by
    /// `attach_callbacks` before it had done anything, so the very first
    /// Play click of every session was silently swallowed and only took
    /// effect on the second click.
    pub fn handle_play_button_toggled(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade() else {
            warn!("UI not available for play button toggle");
            return;
        };
        let state = ui.global::<ChannelState>();
        let is_playing = state.get_is_play_active();

        // Always stop the old timer first to clear previous intervals
        self.playback_timer.stop();
        if !is_playing {
            // The frame it stopped at, e.g. for the auto preview.
            self.app_state.analyzed_plane_changed();
        }

        if is_playing {
            let inner_handle = self.ui.clone();

            // Get speed from UI (e.g., 20.0)
            let hz = state.get_play_back_speed_hz() as f32;
            let millis = if hz > 0.0 {
                (1000.0 / hz) as u64
            } else {
                1000 // Default to 1Hz if something is wrong
            };

            self.playback_timer.start(
                TimerMode::Repeated,
                std::time::Duration::from_millis(millis),
                move || {
                    if let Some(ui_tick) = inner_handle.upgrade() {
                        let viewport = ui_tick.global::<ViewportSlintState>();
                        viewport.get_high_res_ready();
                        let state = ui_tick.global::<ChannelState>();
                        let meta = ui_tick.global::<ImageMetaData>();

                        let current = state.get_selected_t_stack();
                        let total = meta.get_nr_t_stacks();

                        if total > 0 {
                            state.set_selected_t_stack((current + 1) % total);
                            state.invoke_trigger_channel_state_changed();
                        }
                    }
                },
            );
        }
    }
}

/// What an analysis of the image shown takes of its planes: the z-handling,
/// the slice for one slice only (the others read every slice or project
/// them) and the frame.
fn analyzed_plane(
    project: &evanalyzer_app::project::ProjectWithRuntime,
) -> (
    Option<ZStackHandling>,
    Option<std::ops::RangeInclusive<i32>>,
    i32,
) {
    let z = project.get_z_stack();
    let handling = z.map(|z| z.z_projection.clone());
    let range = z
        .filter(|z| z.z_projection == ZStackHandling::SingleStack)
        .and_then(|z| z.z_range.clone());
    let t = project.get_t_stack().map_or(0, |t| t.t_stack);
    (handling, range, t)
}

/// A digit key: only the channel with number `idx` (as the Image panel shows
/// it) visible and selected - or, when it already is the only one, every
/// channel again. Nothing for a number the image doesn't have.
fn show_channel_key(ui: &AppWindow, idx: i32) {
    let channels = ui.global::<ChannelState>().get_channels();
    let Some(row) = channels.iter().position(|channel| channel.idx == idx) else {
        return;
    };
    let alone = channels
        .iter()
        .enumerate()
        .all(|(r, channel)| channel.active == (r == row));
    show_channels(ui, if alone { None } else { Some(row) });
}

/// [ ]: only the channel `step` rows from the selected one (wrapping
/// around) visible and selected.
fn step_channel(ui: &AppWindow, step: i32) {
    let state = ui.global::<ChannelState>();
    let count = state.get_channels().row_count() as i32;
    if count > 0 {
        let next = (state.get_selected_channel_index() + step).rem_euclid(count);
        show_channels(ui, Some(next as usize));
    }
}

/// Only the channel in Image panel row `row` visible and selected, or
/// (`None`) every channel visible - through the same callbacks as the
/// clicks in that panel. Nothing for a colour image (red, green and blue
/// aren't channels to switch) or every channel in grayscale mode (one at a
/// time there).
fn show_channels(ui: &AppWindow, row: Option<usize>) {
    let state = ui.global::<ChannelState>();
    let channels = state.get_channels();
    let rows = channels.row_count();
    let past_the_list = row.is_some_and(|row| row >= rows);
    let all_in_grayscale = row.is_none() && state.get_grayscale();
    if rows == 0 || past_the_list || all_in_grayscale || ui.global::<ImageMetaData>().get_is_rgb() {
        return;
    }
    let mut changed = false;
    for r in 0..channels.row_count() {
        if let Some(mut channel) = channels.row_data(r) {
            let on = row.is_none_or(|row| row == r);
            if channel.active != on {
                channel.active = on;
                channels.set_row_data(r, channel);
                changed = true;
            }
        }
    }
    if let Some(row) = row.map(|row| row as i32)
        && state.get_selected_channel_index() != row
    {
        state.set_selected_channel_index(row);
        state.invoke_trigger_active_channel_selection_changed();
    }
    if changed {
        state.invoke_trigger_channel_state_changed();
    }
}

/// The object classifier's prediction for the object under image point
/// `(x, y)` - the one drawn on top, picked as a click picks it.
fn object_prediction_at(
    project: &evanalyzer_app::project::ProjectWithRuntime,
    viewport: &ViewportController,
    x: f32,
    y: f32,
) -> Option<(String, u8)> {
    use crate::editor::object_render::{ZOrder, pick};
    use evanalyzer_app::project::ObjectExt;
    if x < 0.0 || y < 0.0 {
        return None;
    }
    let (x, y) = (x as u32, y as u32);
    let shown = project.get_shown_plane();
    let hide_unclassified = project.hide_unclassified_objects();
    let z = ZOrder::new(project);
    let objects: Vec<_> = project
        .get_preview_objects()
        .iter()
        .filter(|o| {
            crate::editor::viewport_controller::is_object_drawn(
                project,
                hide_unclassified,
                &o.object_class,
            )
        })
        .collect();
    let i = pick(objects.iter().map(|o| {
        (
            z.key(&o.object_class, false),
            o.is_part_of_on_plane(x, y, shown),
        )
    }))?;
    viewport.prediction.object_value(&objects[i].id)
}

/// `rows` into `model` in place when it has as many rows (no new model
/// while the pointer moves over the same image); otherwise the new model.
fn replace_rows<T: Clone + 'static>(model: ModelRc<T>, rows: Vec<T>) -> Option<ModelRc<T>> {
    if model.row_count() == rows.len() {
        for (i, row) in rows.into_iter().enumerate() {
            model.set_row_data(i, row);
        }
        None
    } else {
        Some(ModelRc::new(VecModel::from(rows)))
    }
}

/// The characters of the longest position on an image `width_um` ×
/// `height_um` µm ("1234.56, 789.01 µm").
fn position_chars(width_um: f32, height_um: f32) -> i32 {
    let digits = |v: f32| (v.abs().max(1.0).log10().floor() as i32) + 1;
    // Each: its digits, ".", two decimals; ", " between, " µm" after.
    digits(width_um) + 3 + 2 + digits(height_um) + 3 + 3
}

/// The digits a value of a `bits`-deep image can have (255: 3, 65535: 5) -
/// at most 7, for images of floats.
fn value_digits(bits: u16) -> i32 {
    let max = evanalyzer_cfg::core_types::max_gray_value(bits).unwrap_or(1.0);
    ((max.max(1.0).log10().floor() as i32) + 1).min(7)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::test_support::{project_with_one_image, test_ui_state_with_project};
    use crate::editor::viewport_cache::ViewportCache;
    use evanalyzer_app::project::ImageListExt;
    use evanalyzer_cfg::core_types::ImageDimensionality;

    fn make_controller() -> (Arc<UiState>, Rc<ViewportImageController>) {
        let ui_state = test_ui_state_with_project(project_with_one_image());
        let viewport_cache = Arc::new(ViewportCache::new(ui_state.clone()));
        let viewport_controller = Arc::new(ViewportController::new(
            slint::Weak::default(),
            ui_state.clone(),
            viewport_cache.clone(),
        ));
        let histogram_controller = Arc::new(HistogramController::new(
            slint::Weak::default(),
            ui_state.clone(),
            viewport_controller.clone(),
        ));
        let image_meta_controller = Arc::new(ImageMetaController::new(
            slint::Weak::default(),
            ui_state.clone(),
            viewport_controller.clone(),
        ));
        let controller = Rc::new(ViewportImageController::new(
            slint::Weak::default(),
            ui_state.clone(),
            viewport_controller,
            viewport_cache,
            histogram_controller,
            image_meta_controller,
        ));
        (ui_state, controller)
    }

    // -- update_viewport_size_in_viewport_state ----------------------------------

    #[test]
    fn update_viewport_size_stores_the_given_dimensions() {
        let (_, controller) = make_controller();

        controller
            .update_viewport_size_in_viewport_state(800.0, 600.0)
            .unwrap();

        let state = controller
            .viewport_controller
            .viewport_state
            .read()
            .unwrap();
        assert_eq!(state.viewport_width, 800.0);
        assert_eq!(state.viewport_height, 600.0);
    }

    // -- update_viewport_zoom_in_viewport_state ----------------------------------

    #[test]
    fn update_viewport_zoom_stores_zoom_and_offset() {
        let (_, controller) = make_controller();

        controller
            .update_viewport_zoom_in_viewport_state(2.5, 10.0, -5.0)
            .unwrap();

        let state = controller
            .viewport_controller
            .viewport_state
            .read()
            .unwrap();
        assert_eq!(state.zoom, 2.5);
        assert_eq!(state.offset_x, 10.0);
        assert_eq!(state.offset_y, -5.0);
    }

    // -- update_viewport_position_in_viewport_state ------------------------------

    #[test]
    fn update_viewport_position_stores_the_offset_and_leaves_zoom_untouched() {
        let (_, controller) = make_controller();
        controller
            .update_viewport_zoom_in_viewport_state(3.0, 0.0, 0.0)
            .unwrap();

        controller
            .update_viewport_position_in_viewport_state(42.0, -7.0)
            .unwrap();

        let state = controller
            .viewport_controller
            .viewport_state
            .read()
            .unwrap();
        assert_eq!(state.offset_x, 42.0);
        assert_eq!(state.offset_y, -7.0);
        assert_eq!(state.zoom, 3.0, "position update must not touch zoom");
    }

    // -- update_mouse_position_in_viewport_state ---------------------------------

    #[test]
    fn update_mouse_position_stores_the_given_coordinates() {
        let (_, controller) = make_controller();

        controller.update_mouse_position_in_viewport_state(123.0, 456.0);

        let state = controller
            .viewport_controller
            .viewport_state
            .read()
            .unwrap();
        assert_eq!(state.mouse_pos_x, 123.0);
        assert_eq!(state.mouse_pos_y, 456.0);
    }

    // -- update_channel_options_in_project ----------------------------------------

    fn channel(idx: i32, active: bool) -> ChannelInfo {
        ChannelInfo {
            name: "ch".into(),
            active,
            idx,
            color: slint::Color::from_rgb_u8(0, 0, 0),
            emission_wave_length: 0.0,
            wavelength_overridden: false,
        }
    }

    #[test]
    fn in_grayscale_switching_a_channel_on_hides_the_other() {
        let (ui_state, controller) = make_controller();
        controller.update_channel_options_in_project(
            vec![channel(0, true), channel(1, false)],
            0,
            0,
            IntensityProjection::SingleStack,
            1.0,
        );
        ui_state.get_project_write().set_grayscale(true);

        controller.update_channel_options_in_project(
            vec![channel(0, true), channel(1, true)],
            0,
            0,
            IntensityProjection::SingleStack,
            1.0,
        );

        let visibilities = ui_state.get_project().get_image_channel_visibilities();
        assert_eq!(visibilities.get(&0), Some(&false));
        assert_eq!(
            visibilities.get(&1),
            Some(&true),
            "the one just switched on"
        );
    }

    #[test]
    fn update_channel_options_stores_channel_visibility() {
        let (ui_state, controller) = make_controller();

        controller.update_channel_options_in_project(
            vec![channel(0, true), channel(1, false)],
            0,
            0,
            IntensityProjection::SingleStack,
            1.0,
        );

        let project = ui_state.get_project();
        let visibilities = project.get_image_channel_visibilities();
        assert_eq!(visibilities.get(&0), Some(&true));
        assert_eq!(visibilities.get(&1), Some(&false));
    }

    #[test]
    fn update_channel_options_maps_every_projection_kind_to_its_z_stack_handling() {
        let cases = [
            (
                IntensityProjection::SingleStack,
                ZStackHandling::SingleStack,
                true,
            ),
            (
                IntensityProjection::AllStacks,
                ZStackHandling::AllStacks,
                true,
            ),
            (
                IntensityProjection::Max,
                ZStackHandling::MaxIntensity,
                false,
            ),
            (
                IntensityProjection::Min,
                ZStackHandling::MinIntensity,
                false,
            ),
            (
                IntensityProjection::Avg,
                ZStackHandling::AvgIntensity,
                false,
            ),
            (
                IntensityProjection::Sum,
                ZStackHandling::SumIntensity,
                false,
            ),
            (
                IntensityProjection::Middle,
                ZStackHandling::TakeTheMiddle,
                false,
            ),
            // The analysis takes every plane; the range is the slice shown.
            (IntensityProjection::Volume, ZStackHandling::Volume3d, true),
        ];

        for (projection, expected_handling, expects_range) in cases {
            let (ui_state, controller) = make_controller();
            let told = Arc::new(Mutex::new(None));
            let listener = told.clone();
            ui_state.on_plane_changed(move |z, t| *listener.lock().unwrap() = Some((z, t)));

            controller.update_channel_options_in_project(vec![], 3, 0, projection, 1.0);

            let project = ui_state.get_project();
            let z = project.get_z_stack().expect("z-stack settings must be set");
            assert_eq!(z.z_projection, expected_handling);
            if expects_range {
                assert_eq!(z.z_range, Some(3..=3));
            } else {
                assert_eq!(z.z_range, None);
            }
            // E.g. the results' split view follows the one plane shown.
            let shown = expects_range.then_some(3);
            assert_eq!(
                *told.lock().unwrap(),
                Some((shown, 0)),
                "{expected_handling:?}"
            );
        }
    }

    #[test]
    fn update_channel_options_stores_playback_speed_and_t_stack() {
        let (ui_state, controller) = make_controller();
        ui_state.get_project_write().set_frame_interval(Some(30.0));

        controller.update_channel_options_in_project(
            vec![],
            0,
            7,
            IntensityProjection::SingleStack,
            2.5,
        );

        let project = ui_state.get_project();
        let t = project.get_t_stack().expect("t-stack settings must be set");
        assert_eq!(t.t_stack, 7);
        assert_eq!(t.playback_speed, 2.5);
        assert_eq!(t.frame_interval, Some(30.0), "frame navigation keeps it");
    }

    // -- update_active_channel_in_project ------------------------------------------

    #[test]
    fn update_active_channel_stores_the_selected_channel_index() {
        let (ui_state, controller) = make_controller();

        controller.update_active_channel_in_project(&1);

        let project = ui_state.get_project();
        assert_eq!(project.get_selected_image_channel_idx(), 1);
    }

    // -- update_active_series_in_project --------------------------------------------

    #[test]
    fn update_active_series_selects_the_series_for_every_image() {
        use evanalyzer_app::project::ImageEntryExt;
        let (ui_state, controller) = make_controller();

        controller.update_active_series_in_project(&2);

        let project = ui_state.get_project();
        assert_eq!(project.images.settings.selected_series, Some(2));
        // An image with that series shows it, one without its first.
        for entry in project.images.list.values() {
            let expected = if entry.series.is_empty() || entry.series.contains_key(&2) {
                2
            } else {
                *entry.series.keys().next().unwrap()
            };
            assert_eq!(entry.active_series(&project.images.settings), expected);
        }
    }

    // -- sync_pixel_info_throttled / sync_actual_mouse_position_information_to_slint

    #[test]
    fn sync_actual_mouse_position_information_to_slint_without_cached_high_res_data_is_a_no_op() {
        let (_, controller) = make_controller();
        // `viewport_cache.active_high_res_data` is `None` in a fresh cache -
        // must return early rather than panic.
        controller.sync_actual_mouse_position_information_to_slint();
    }

    #[test]
    fn sync_pixel_info_throttled_does_not_panic_on_first_or_repeated_calls() {
        let (_, controller) = make_controller();
        controller.sync_pixel_info_throttled();
        controller.sync_pixel_info_throttled();
    }

    // -- attach_callbacks (live AppWindow) --------------------------------------

    use crate::editor::test_support::test_ui_window;

    fn make_controller_with_ui(
        ui: slint::Weak<AppWindow>,
    ) -> (Arc<UiState>, Rc<ViewportImageController>) {
        let ui_state = test_ui_state_with_project(project_with_one_image());
        let viewport_controller = Arc::new(ViewportController::new(
            ui.clone(),
            ui_state.clone(),
            Arc::new(crate::editor::viewport_cache::ViewportCache::new(
                ui_state.clone(),
            )),
        ));
        let viewport_cache = Arc::new(ViewportCache::new(ui_state.clone()));
        let histogram_controller = Arc::new(HistogramController::new(
            ui.clone(),
            ui_state.clone(),
            viewport_controller.clone(),
        ));
        let image_meta_controller = Arc::new(ImageMetaController::new(
            ui.clone(),
            ui_state.clone(),
            viewport_controller.clone(),
        ));
        let controller = Rc::new(ViewportImageController::new(
            ui,
            ui_state.clone(),
            viewport_controller,
            viewport_cache,
            histogram_controller,
            image_meta_controller,
        ));
        (ui_state, controller)
    }

    #[test]
    fn attach_callbacks_first_play_toggle_starts_the_timer_immediately() {
        // Regression test: `handle_play_button_toggled` used to re-register a
        // fresh `on_toggle_play` handler on every call instead of running its
        // playback logic directly - which replaced the handler
        // `attach_callbacks` had just installed before it ever started a
        // timer, so the *first* Play click of every session silently did
        // nothing (it took a second click to actually start playback).
        let ui = test_ui_window();
        let (_ui_state, controller) = make_controller_with_ui(ui.as_weak());
        controller.attach_callbacks();

        let channel_state = ui.global::<ChannelState>();
        ui.global::<ImageMetaData>().set_nr_t_stacks(5);
        // Mirrors image_control_panel.slint: the property is flipped before
        // the callback fires.
        channel_state.set_is_play_active(true);
        channel_state.invoke_toggle_play(true);

        assert!(
            controller.playback_timer.running(),
            "the first Play toggle must start the timer immediately"
        );
    }

    #[test]
    fn attach_callbacks_toggling_play_off_stops_the_timer() {
        let ui = test_ui_window();
        let (_ui_state, controller) = make_controller_with_ui(ui.as_weak());
        controller.attach_callbacks();

        let channel_state = ui.global::<ChannelState>();
        ui.global::<ImageMetaData>().set_nr_t_stacks(5);
        channel_state.set_is_play_active(true);
        channel_state.invoke_toggle_play(true);
        assert!(controller.playback_timer.running());

        channel_state.set_is_play_active(false);
        channel_state.invoke_toggle_play(false);
        assert!(
            !controller.playback_timer.running(),
            "toggling play off must stop the timer"
        );
    }

    // -- callbacks, timers and the pixel-info HUD (live AppWindow) ---------------

    use crate::editor::view_channel::ViewChannel;
    use crate::editor::viewport_cache::ReadContext;
    use crate::helper::ui_thread::drain_ui_queue;
    use evanalyzer_app::images::{ImageChannel, ImageContainer, ManagedImage, Point2d};

    fn advance(ms: u64) {
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(ms));
    }

    /// Whether a drawing task waits in `container`'s slot - and takes it.
    fn take_task(container: &crate::editor::viewport_controller::DrawingTaskContainer) -> bool {
        container.task_request.0.lock().unwrap().take().is_some()
    }

    fn take_high_res_task(controller: &ViewportImageController) -> bool {
        take_task(&controller.viewport_controller.drawing_tasks.high_res_task)
    }

    fn take_low_res_task(controller: &ViewportImageController) -> bool {
        take_task(&controller.viewport_controller.drawing_tasks.low_res_task)
    }

    fn attached() -> (AppWindow, Arc<UiState>, Rc<ViewportImageController>) {
        let ui = test_ui_window();
        let (ui_state, controller) = make_controller_with_ui(ui.as_weak());
        controller.attach_callbacks();
        (ui, ui_state, controller)
    }

    #[test]
    fn the_memory_settings_in_effect_are_shown_when_the_settings_dialog_opens() {
        let (ui, _, controller) = attached();
        let state = ui.global::<ViewportMemoryState>();
        state.set_tile_history_budget_mb(-1);
        state.set_auto_cache_note("".into());

        state.invoke_load();

        let settings = controller.viewport_controller.memory_settings();
        assert_eq!(
            state.get_tile_history_budget_mb(),
            settings.tile_history_budget_mb as i32
        );
        assert_eq!(
            state.get_tile_history_enabled(),
            settings.tile_history_enabled
        );
        let (tile_mb, overview_mb) = effective_cache_mb(&settings);
        assert_eq!(state.get_tile_cache_mb(), tile_mb as i32);
        assert_eq!(state.get_overview_cache_mb(), overview_mb as i32);
        assert!(state.get_auto_cache_note().contains("GB RAM"));
    }

    #[test]
    fn applying_the_settings_dialog_stores_and_saves_the_new_memory_settings() {
        let (ui, ui_state, controller) = attached();
        let state = ui.global::<ViewportMemoryState>();
        state.set_tile_history_enabled(true);
        state.set_tile_history_budget_mb(77);
        state.set_object_overlay_margin_px(-5);
        state.set_cache_sizes_auto(false);
        state.set_tile_cache_mb(0);
        state.set_overview_cache_mb(300);
        state.set_free_caches_on_analysis(false);
        state.set_objects_as_table(true);
        state.set_reduce_motion(true);
        state.set_preview_tiles_auto(false);
        state.set_preview_tiles(100);
        state.set_breakpoint_tiles_auto(false);
        state.set_breakpoint_tiles(2);
        state.set_software_renderer(true);
        state.set_auto_scale_new_images(false);
        state.set_color_channels_without_wavelength(true);
        state.set_undo_history_auto(false);
        state.set_undo_history_mb(96);

        state.invoke_apply();
        drain_ui_queue();

        let expected = ViewportMemorySettings {
            tile_history_enabled: true,
            tile_history_budget_mb: 77,
            object_overlay_margin_px: 0,
            cache_sizes_auto: false,
            tile_cache_mb: ViewportMemorySettings::MIN_CACHE_MB,
            overview_cache_mb: 300.max(ViewportMemorySettings::MIN_CACHE_MB),
            free_caches_on_analysis: false,
            objects_as_table: true,
            auto_scale_new_images: false,
            color_channels_without_wavelength: true,
            reduce_motion: true,
            preview_tiles_auto: false,
            preview_tiles: 100,
            breakpoint_tiles_auto: false,
            breakpoint_tiles: 2,
            software_renderer: true,
            undo_history_auto: false,
            undo_history_mb: 96,
        };
        assert_eq!(controller.viewport_controller.memory_settings(), expected);
        assert_eq!(
            ui_state.viewport_memory_settings(),
            expected,
            "saved on this computer"
        );
    }

    /// Most cores / most RAM: Auto shows the numbers in effect, a number
    /// set is saved on this computer, Defaults goes back to Auto.
    #[test]
    fn the_performance_limits_are_saved_from_the_settings_dialog() {
        let (ui, ui_state, _) = attached();
        let state = ui.global::<ViewportMemoryState>();
        state.invoke_load();
        assert!(state.get_max_threads_auto() && state.get_max_ram_auto());
        assert!(state.get_max_threads() >= 1 && state.get_max_ram_mb() >= 1);
        assert!(state.get_resources_note().contains("cores"));

        state.set_max_threads_auto(false);
        state.set_max_threads(3);
        state.set_max_ram_auto(false);
        state.set_max_ram_mb(6144);
        state.invoke_apply();
        drain_ui_queue();
        assert_eq!(
            ui_state.performance_settings(),
            PerformanceSettings {
                max_threads: Some(3),
                max_ram_mb: Some(6144),
            }
        );

        state.invoke_load();
        assert!(!state.get_max_threads_auto());
        assert_eq!((state.get_max_threads(), state.get_max_ram_mb()), (3, 6144));

        state.invoke_reset_to_defaults();
        state.invoke_apply();
        drain_ui_queue();
        assert_eq!(
            ui_state.performance_settings(),
            PerformanceSettings::default()
        );
    }

    #[test]
    fn applying_an_unchanged_settings_dialog_saves_nothing() {
        let (ui, ui_state, _) = attached();
        let before = ui_state.viewport_memory_settings();
        let mut saved = before.clone();
        saved.tile_history_budget_mb += 1;
        // Saved behind the controller's back: an Apply without changes in
        // the dialog must not write the controller's settings over it.
        ui_state.save_viewport_memory_settings(saved.clone());

        ui.global::<ViewportMemoryState>().invoke_apply();

        assert_eq!(ui_state.viewport_memory_settings(), saved);
    }

    #[test]
    fn resetting_the_settings_dialog_shows_the_defaults_without_applying_them() {
        let (ui, _, controller) = attached();
        let state = ui.global::<ViewportMemoryState>();
        state.set_tile_history_budget_mb(12345);
        let before = controller.viewport_controller.memory_settings();

        state.invoke_reset_to_defaults();

        assert_eq!(
            state.get_tile_history_budget_mb(),
            ViewportMemorySettings::default().tile_history_budget_mb as i32
        );
        assert_eq!(controller.viewport_controller.memory_settings(), before);
    }

    #[test]
    fn viewport_size_pan_and_zoom_reports_reach_the_viewport_state() {
        let (ui, _, controller) = attached();
        let view = ui.global::<ViewportSlintState>();

        view.invoke_report_viewport_size(640.0, 480.0);
        view.invoke_report_viewport_zoomed(2.0, 5.0, 6.0);
        view.invoke_report_viewport_moved(-3.0, 4.0);
        view.invoke_report_mouse_moved(11.0, 12.0);

        let vp = controller
            .viewport_controller
            .viewport_state
            .read()
            .unwrap();
        assert_eq!((vp.viewport_width, vp.viewport_height), (640.0, 480.0));
        assert_eq!(vp.zoom, 2.0);
        assert_eq!((vp.offset_x, vp.offset_y), (-3.0, 4.0));
        assert_eq!((vp.mouse_pos_x, vp.mouse_pos_y), (11.0, 12.0));
    }

    /// The Z bar keeps its buttons with the orthogonal views on (it once
    /// moved into the image's narrower area and cut them off - the views
    /// couldn't be switched off again): both toggles inside the bar.
    #[test]
    fn the_z_bar_keeps_its_buttons_with_the_orthogonal_views_on() {
        use crate::ImageMetaData;
        use i_slint_backend_testing::ElementHandle;

        let (ui, _, _controller) = attached();
        ui.window().set_size(slint::LogicalSize::new(1500.0, 900.0));
        let meta = ui.global::<ImageMetaData>();
        meta.set_image_name("stack.tif".into());
        meta.set_nr_z_stacks(57);
        // A wide scale bar takes the room the side panels take in the app:
        // in the image's area the bar was then too narrow for its buttons.
        ui.global::<ViewportSlintState>().set_scale_bar_width(600.0);
        ui.global::<ViewportSlintState>().set_ortho(true);

        let bar = ElementHandle::find_by_accessible_label(
            &ui,
            "Objects, Z, T and the values under the pointer",
        )
        .next()
        .expect("the Z bar");
        let (bar_at, bar_size) = (bar.absolute_position(), bar.size());
        for label in ["Orthogonal views", "3D view"] {
            let button = ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .unwrap_or_else(|| panic!("{label}: cut off"));
            let (at, size) = (button.absolute_position(), button.size());
            assert!(
                at.x >= bar_at.x && at.x + size.width <= bar_at.x + bar_size.width,
                "{label} at {at:?} {size:?} outside the bar {bar_at:?} {bar_size:?}"
            );
        }
    }

    /// The bar at the bottom of the image with an image of `z` planes and
    /// `channels` values under the pointer, the window `width` wide.
    fn image_bar(z: i32, channels: usize, width: f32) -> (AppWindow, Rc<ViewportImageController>) {
        use crate::ImageMetaData;
        let (ui, _, controller) = attached();
        let meta = ui.global::<ImageMetaData>();
        meta.set_image_name("stack.tif".into());
        meta.set_nr_z_stacks(z);
        // The new image clears what was under the pointer on the last one.
        advance(20);
        let info = ui.global::<ImagePixelInfo>();
        let values: Vec<PixelValue> = ["DAPI", "FITC", "Cy3", "Cy5", "Cy7"]
            .iter()
            .take(channels)
            .map(|name| PixelValue {
                name: (*name).into(),
                text: "1234".into(),
                color: slint::Color::from_rgb_u8(0, 0, 255),
            })
            .collect();
        info.set_values(ModelRc::new(VecModel::from(values)));
        info.set_position("123.45, 67.89 µm".into());
        info.set_over_image(true);
        ui.window().set_size(slint::LogicalSize::new(width, 720.0));
        advance(20);
        (ui, controller)
    }

    /// Where the element `label` is shown (hidden ones aren't found), if
    /// all of it inside the bar at the bottom of the image.
    fn in_image_bar(ui: &AppWindow, label: &str) -> Option<(f32, f32)> {
        use i_slint_backend_testing::ElementHandle;
        let bar = ElementHandle::find_by_accessible_label(
            ui,
            "Objects, Z, T and the values under the pointer",
        )
        .next()
        .expect("the bar");
        let (bar_at, bar_size) = (bar.absolute_position(), bar.size());
        ElementHandle::find_by_accessible_label(ui, label)
            .map(|e| (e.absolute_position().x, e.size().width))
            .find(|(x, w)| *x >= bar_at.x && x + w <= bar_at.x + bar_size.width)
    }

    /// Wide enough: the objects' part, Z, the position and the values side
    /// by side - no switch.
    #[test]
    fn a_wide_bar_shows_the_controls_and_the_values() {
        let (ui, _c) = image_bar(57, 2, 1800.0);
        for label in [
            "Hide the objects",
            "Objects' opacity",
            "Previous slice",
            "Next slice",
        ] {
            assert!(in_image_bar(&ui, label).is_some(), "{label}");
        }
        assert!(in_image_bar(&ui, "Position 123.45, 67.89 µm").is_some());
        assert!(
            in_image_bar(&ui, "DAPI 1234").is_some() && in_image_bar(&ui, "FITC 1234").is_some()
        );
        assert!(
            in_image_bar(&ui, "Show the values under the pointer").is_none(),
            "no switch"
        );
    }

    /// Clicks the element `label` with the pointer (a real click).
    fn click(ui: &AppWindow, label: &str) {
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(ui, label)
            .next()
            .unwrap_or_else(|| panic!("{label}"))
            .mock_single_click(slint::platform::PointerEventButton::Left);
        advance(20);
    }

    /// At the reference size (1280 wide) a Z-stack with five channels
    /// doesn't fit both: with the values open Z shrinks to its chip; a click
    /// on it (or on the values' ‹) folds the values to their dots and gives
    /// Z its controls back; the dots open them again. The objects' part and
    /// the fold button always stay, the fold button last.
    #[test]
    fn a_narrow_bar_shrinks_z_to_a_chip_while_the_values_are_open() {
        let (ui, _c) = image_bar(57, 5, 1280.0);
        let always = ["Hide the objects", "Objects' opacity", "Fold the bar"];
        let dots = "Show the values under the pointer";
        let z_chip = "Show the Z / T controls";

        for label in always.iter().chain(&["DAPI 1234", "Cy7 1234", z_chip]) {
            assert!(in_image_bar(&ui, label).is_some(), "open: {label}");
        }
        assert!(
            in_image_bar(&ui, "Previous slice").is_none(),
            "open: no Z controls"
        );
        let (fold_x, _) = in_image_bar(&ui, "Fold the bar").unwrap();
        let (value_x, _) = in_image_bar(&ui, "Cy7 1234").unwrap();
        assert!(fold_x > value_x, "the fold button last");

        click(&ui, z_chip);
        assert!(
            ui.global::<crate::LayoutState>()
                .get_stack_bar_values_folded(),
            "kept"
        );
        for label in
            always
                .iter()
                .chain(&["Previous slice", "Next slice", "Orthogonal views", dots])
        {
            assert!(in_image_bar(&ui, label).is_some(), "folded: {label}");
        }
        assert!(
            in_image_bar(&ui, "DAPI 1234").is_none(),
            "folded: no values"
        );

        click(&ui, dots);
        assert!(in_image_bar(&ui, "DAPI 1234").is_some() && in_image_bar(&ui, z_chip).is_some());
        // A click on a value folds them here too.
        click(&ui, "DAPI 1234");
        assert!(in_image_bar(&ui, dots).is_some() && in_image_bar(&ui, "Previous slice").is_some());
    }

    /// Wide enough for everything, a click on the values still folds them to
    /// their dots (the Z controls stay); the dots open them again - in the
    /// bar and in the pill.
    #[test]
    fn a_click_on_the_values_folds_them_to_their_dots_in_the_bar_and_the_pill() {
        let dots = "Show the values under the pointer";
        let (ui, _c) = image_bar(57, 3, 1800.0);
        click(&ui, "FITC 1234");
        assert!(
            ui.global::<crate::LayoutState>()
                .get_stack_bar_values_folded()
        );
        assert!(in_image_bar(&ui, "DAPI 1234").is_none());
        assert!(in_image_bar(&ui, dots).is_some());
        assert!(in_image_bar(&ui, "Previous slice").is_some(), "Z stays");

        click(&ui, "Fold the bar");
        assert!(in_image_bar(&ui, "Unfold the bar").is_some());
        assert!(in_image_bar(&ui, "DAPI 1234").is_none(), "pill: no values");
        click(&ui, dots);
        assert!(
            in_image_bar(&ui, "DAPI 1234").is_some(),
            "pill: the values again"
        );
        click(&ui, "DAPI 1234");
        assert!(in_image_bar(&ui, dots).is_some(), "pill: folded again");
    }

    /// A short value's dot sits right before it, not after the value
    /// before: each value's room is in front of its dot.
    #[test]
    fn a_short_value_keeps_its_dot_next_to_it() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, _c) = image_bar(1, 2, 1800.0);
        let info = ui.global::<ImagePixelInfo>();
        info.set_digits(5);
        info.get_values().set_row_data(
            0,
            PixelValue {
                name: "DAPI".into(),
                text: "38".into(),
                color: slint::Color::from_rgb_u8(0, 0, 255),
            },
        );
        advance(20);
        let value = ElementHandle::find_by_accessible_label(&ui, "DAPI 38")
            .next()
            .unwrap();
        let (x, w) = (value.absolute_position().x, value.size().width);
        // The dot: the 7 px rectangle inside the value.
        let dot_x = value
            .query_descendants()
            .find_all()
            .into_iter()
            .filter(|e| e.size().width == 7.0 && e.size().height == 7.0)
            .map(|e| e.absolute_position().x)
            .next()
            .expect("the dot");
        // "38" takes 2 of the 5 digits' room: the dot is right before them,
        // with the room of the 3 missing digits in front of it (it was at
        // the start, the gap after the value).
        assert!(dot_x >= x + 20.0, "dot at {dot_x} in {x}..{}", x + w);
        assert!(
            dot_x + 7.0 + 3.0 + 2.0 * 8.0 >= x + w,
            "right before the value"
        );
    }

    /// The scale bar sits on the image bar's line while there is room, and
    /// moves up above it where the image bar needs the line.
    #[test]
    fn the_scale_bar_moves_up_where_the_image_bar_needs_its_room() {
        use i_slint_backend_testing::ElementHandle;
        let scale_y = |ui: &AppWindow| {
            ElementHandle::find_by_accessible_label(ui, "Scale bar 20 µm")
                .next()
                .expect("the scale bar")
                .absolute_position()
                .y
        };
        let bar_y = |ui: &AppWindow| {
            ElementHandle::find_by_accessible_label(
                ui,
                "Objects, Z, T and the values under the pointer",
            )
            .next()
            .unwrap()
            .absolute_position()
            .y
        };
        for (width, channels, up) in [(1800.0, 1, false), (1280.0, 5, true)] {
            let (ui, _c) = image_bar(57, channels, width);
            let view = ui.global::<ViewportSlintState>();
            view.set_scale_bar_width(100.0);
            view.set_scale_bar_text("20 µm".into());
            advance(20);
            assert_eq!(
                scale_y(&ui) + 34.0 <= bar_y(&ui),
                up,
                "{width} px: above the bar {up}"
            );
        }
    }

    /// A 2D image has no Z / T controls: nothing to switch, the values show.
    #[test]
    fn a_2d_image_shows_its_values_without_a_switch() {
        let (ui, _c) = image_bar(1, 5, 1280.0);
        assert!(
            in_image_bar(&ui, "DAPI 1234").is_some() && in_image_bar(&ui, "Cy7 1234").is_some()
        );
        assert!(in_image_bar(&ui, "Show the values under the pointer").is_none());
    }

    /// The status (drawing, zoom, where the work runs) sits together at the
    /// right edge of the status bar - not spread over its width.
    #[test]
    fn the_status_items_sit_together_at_the_right_edge() {
        use crate::{LayoutState, StartState, WorkspaceMode};
        use i_slint_backend_testing::ElementHandle;

        let (ui, _, _controller) = attached();
        ui.window().set_size(slint::LogicalSize::new(1400.0, 900.0));
        ui.global::<StartState>().set_active(false);
        ui.global::<LayoutState>().set_mode(WorkspaceMode::Images);
        // The pointer was over the image: the panel hints are gone.
        ui.global::<ImagePixelInfo>()
            .set_position("1.00, 2.00 µm".into());
        let zoom = ui.global::<ViewportSlintState>().get_zoom_factor();
        let zoom_label = format!("Zoom {}%", (zoom * 100.0).round());
        let item = |label: &str| {
            let e = ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .unwrap_or_else(|| panic!("{label}"));
            (e.absolute_position().x, e.size().width)
        };
        let (zoom_x, zoom_w) = item(&zoom_label);
        let (ready_x, ready_w) = item("Ready");
        assert!(zoom_x > 1000.0, "zoom at the right, at {zoom_x}");
        assert!(
            zoom_x - (ready_x + ready_w) < 20.0,
            "Ready next to the zoom"
        );
        assert!(zoom_x + zoom_w > 1150.0, "near the edge");
    }

    /// A click in the navigator moves the view there - centered on the
    /// clicked point, reported like a pan on the image.
    #[test]
    fn a_click_in_the_navigator_centers_the_view_on_that_point() {
        use i_slint_backend_testing::ElementHandle;
        use slint::LogicalPosition;
        use slint::platform::{PointerEventButton, WindowEvent};

        let (ui, _, controller) = attached();
        ui.window().set_size(slint::LogicalSize::new(1500.0, 900.0));
        let view = ui.global::<ViewportSlintState>();
        // A quarter of the image's width and height in view, at its top left.
        view.set_nav_x(0.0);
        view.set_nav_y(0.0);
        view.set_nav_width(0.25);
        view.set_nav_height(0.25);

        let nav = ElementHandle::find_by_accessible_label(&ui, "Navigator")
            .next()
            .expect("shown while zoomed in");
        let (top, size) = (nav.absolute_position(), nav.size());
        // Its middle: the middle of the image.
        let at = LogicalPosition::new(top.x + size.width / 2.0, top.y + size.height / 2.0);
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position: at,
            button: PointerEventButton::Left,
        });
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position: at,
            button: PointerEventButton::Left,
        });

        // The image is 4 viewports wide; its middle in the middle of the view:
        // shifted left by 1.5 viewports.
        let vp = controller
            .viewport_controller
            .viewport_state
            .read()
            .unwrap();
        let (w, h) = (vp.viewport_width, vp.viewport_height);
        assert!(w > 0.0 && h > 0.0, "{w} x {h}");
        assert!(
            (vp.offset_x + 1.5 * w).abs() < 2.0,
            "{} for a {w} wide view",
            vp.offset_x
        );
        assert!(
            (vp.offset_y + 1.5 * h).abs() < 2.0,
            "{} for a {h} high view",
            vp.offset_y
        );
    }

    /// Dialogs don't block the image: with one open, the image pans - also
    /// a second time, after the first pan gave the keyboard back to the
    /// window (the dialogs' layer once took that press to get focus).
    #[test]
    fn the_image_pans_while_a_dialog_is_open() {
        use crate::{DialogType, GlobalAppState};
        use slint::LogicalPosition;
        use slint::platform::{PointerEventButton, WindowEvent};

        let (ui, _, _controller) = attached();
        ui.window().set_size(slint::LogicalSize::new(1500.0, 900.0));
        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::ProjectSettings);
        let view = ui.global::<ViewportSlintState>();
        let drag = |from: f32, to: f32| {
            let window = ui.window();
            window.dispatch_event(WindowEvent::PointerPressed {
                position: LogicalPosition::new(from, 450.0),
                button: PointerEventButton::Left,
            });
            window.dispatch_event(WindowEvent::PointerMoved {
                position: LogicalPosition::new(to, 450.0),
            });
            window.dispatch_event(WindowEvent::PointerReleased {
                position: LogicalPosition::new(to, 450.0),
                button: PointerEventButton::Left,
            });
        };

        let start = view.get_offset_x();
        drag(600.0, 650.0);
        assert_eq!(view.get_offset_x() - start, 50.0);
        drag(650.0, 700.0);
        assert_eq!(view.get_offset_x() - start, 100.0);
    }

    /// The ruler: a drag draws a line in image pixels (Shift: straight),
    /// told Rust for its length; the next drag starts a new one; another
    /// tool ends it.
    #[test]
    fn a_ruler_drag_draws_a_line_in_image_pixels() {
        use crate::{ToolState, ViewportObjectState};
        use slint::LogicalPosition;
        use slint::platform::{Key, PointerEventButton, WindowEvent};

        let (ui, _, _controller) = attached();
        ui.window().set_size(slint::LogicalSize::new(1500.0, 900.0));
        let view = ui.global::<ViewportSlintState>();
        view.set_zoom_factor(2.0);
        let state = ui.global::<ViewportObjectState>();
        let told = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = told.clone();
        state.on_ruler_changed(move |x0, y0, x1, y1| sink.borrow_mut().push((x0, y0, x1, y1)));
        state.set_act_tool_state(ToolState::Ruler);
        slint::platform::update_timers_and_animations();

        let drag = |from: (f32, f32), to: (f32, f32)| {
            let window = ui.window();
            window.dispatch_event(WindowEvent::PointerPressed {
                position: LogicalPosition::new(from.0, from.1),
                button: PointerEventButton::Left,
            });
            window.dispatch_event(WindowEvent::PointerMoved {
                position: LogicalPosition::new(to.0, to.1),
            });
            window.dispatch_event(WindowEvent::PointerReleased {
                position: LogicalPosition::new(to.0, to.1),
                button: PointerEventButton::Left,
            });
        };
        let line = || {
            (
                state.get_ruler_x1() - state.get_ruler_x0(),
                state.get_ruler_y1() - state.get_ruler_y0(),
            )
        };

        // 100 x 60 screen pixels at zoom 2: 50 x 30 image pixels.
        drag((600.0, 400.0), (700.0, 460.0));
        assert!(state.get_ruler_shown());
        assert_eq!(line(), (50.0, 30.0));
        let (x0, y0, x1, y1) = *told.borrow().last().expect("told Rust");
        assert_eq!((x1 - x0, y1 - y0), (50.0, 30.0));
        assert!(!state.get_is_drawing(), "done on release");

        // Shift held: straight - across, the longer way here.
        ui.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Shift.into(),
        });
        drag((600.0, 400.0), (700.0, 420.0));
        assert_eq!(line(), (50.0, 0.0));
        drag((600.0, 400.0), (620.0, 500.0));
        assert_eq!(line(), (0.0, 50.0), "and down");
        ui.window().dispatch_event(WindowEvent::KeyReleased {
            text: Key::Shift.into(),
        });

        state.set_act_tool_state(ToolState::Move);
        slint::platform::update_timers_and_animations();
        assert!(!state.get_ruler_shown(), "another tool ends it");
    }

    #[test]
    fn the_navigator_is_hidden_while_the_whole_image_is_in_view() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, _, _controller) = attached();
        let view = ui.global::<ViewportSlintState>();
        let shown = || {
            ElementHandle::find_by_accessible_label(&ui, "Navigator")
                .next()
                .is_some()
        };

        // No image yet.
        assert!(!shown());
        view.set_nav_width(1.0);
        view.set_nav_height(1.0);
        assert!(!shown());
        view.set_nav_width(0.5);
        assert!(shown());
    }

    #[test]
    fn the_first_valid_viewport_size_redraws_a_waiting_image_fitted_to_it() {
        let (_, controller) = make_controller();

        controller
            .update_viewport_size_in_viewport_state(400.0, 300.0)
            .unwrap();

        let task = controller
            .viewport_controller
            .drawing_tasks
            .high_res_task
            .task_request
            .0
            .lock()
            .unwrap()
            .take()
            .expect("a redraw of the waiting image");
        assert!(task.fit_to_screen && task.is_new_image);
    }

    #[test]
    fn a_resize_redraws_the_sharp_view_only_once_the_gesture_settled() {
        crate::editor::test_support::ensure_slint_test_platform();
        let (_, controller) = make_controller();
        controller
            .update_viewport_size_in_viewport_state(400.0, 300.0)
            .unwrap();
        take_high_res_task(&controller);

        controller
            .update_viewport_size_in_viewport_state(500.0, 300.0)
            .unwrap();
        controller
            .update_viewport_size_in_viewport_state(600.0, 300.0)
            .unwrap();
        assert!(!take_high_res_task(&controller), "debounced");

        advance(200);
        assert!(take_high_res_task(&controller));
        assert!(!controller.redraw_debounce_timer.running());
    }

    /// The overview covers the whole image with every renderer: a gesture
    /// never re-renders it (with the software renderer that once cost +3 s
    /// CPU per pan/zoom gesture - a full repaint per throttled frame).
    #[test]
    fn a_gesture_never_re_renders_the_overview() {
        crate::editor::test_support::ensure_slint_test_platform();
        let (_, controller) = make_controller();
        controller
            .update_viewport_size_in_viewport_state(400.0, 300.0)
            .unwrap();
        take_low_res_task(&controller);

        for width in [500.0, 600.0] {
            controller
                .update_viewport_size_in_viewport_state(width, 300.0)
                .unwrap();
        }
        advance(200);
        assert!(take_high_res_task(&controller));
        assert!(!take_low_res_task(&controller));
    }

    #[test]
    fn channel_state_callbacks_update_the_project() {
        let (ui, ui_state, _) = attached();
        let state = ui.global::<ChannelState>();

        state.invoke_channel_state_changed(
            std::rc::Rc::new(slint::VecModel::from(vec![
                channel(0, false),
                channel(1, true),
            ]))
            .into(),
            0,
            2,
            4,
            IntensityProjection::Max,
            0,
            3,
        );
        state.invoke_active_channel_changed(1);
        drain_ui_queue();

        let project = ui_state.get_project();
        let visibilities = project.get_image_channel_visibilities();
        assert_eq!(visibilities.get(&0), Some(&false));
        assert_eq!(visibilities.get(&1), Some(&true));
        assert_eq!(
            project.get_z_stack().unwrap().z_projection,
            ZStackHandling::MaxIntensity
        );
        let t = project.get_t_stack().unwrap();
        assert_eq!((t.t_stack, t.playback_speed), (4, 3.0));
        assert_eq!(project.get_selected_image_channel_idx(), 1);
        assert_eq!(state.get_active_count(), 1);
        drop(project);

        state.invoke_active_series_changed(1);
        drain_ui_queue();
        assert_eq!(
            ui_state.get_project().images.settings.selected_series,
            Some(1)
        );
    }

    /// An attached controller whose Image panel lists channels 0, 1, 2 -
    /// visible as `active` says.
    fn with_three_channels(active: [bool; 3]) -> (AppWindow, Arc<UiState>) {
        let (ui, ui_state, controller) = attached();
        let rows: Vec<ChannelInfo> = (0..3).map(|i| channel(i, active[i as usize])).collect();
        controller.update_channel_options_in_project(
            rows.clone(),
            0,
            0,
            IntensityProjection::SingleStack,
            1.0,
        );
        ui.global::<ChannelState>()
            .set_channels(Rc::new(VecModel::from(rows)).into());
        drain_ui_queue();
        (ui, ui_state)
    }

    fn shown_rows(ui: &AppWindow) -> Vec<bool> {
        ui.global::<ChannelState>()
            .get_channels()
            .iter()
            .map(|c| c.active)
            .collect()
    }

    #[test]
    fn a_channel_key_shows_only_that_channel_and_selects_it() {
        let (ui, ui_state) = with_three_channels([true, true, true]);

        ui.global::<ChannelState>().invoke_show_channel(1);
        drain_ui_queue();

        assert_eq!(shown_rows(&ui), vec![false, true, false]);
        assert_eq!(ui.global::<ChannelState>().get_selected_channel_index(), 1);
        let project = ui_state.get_project();
        let visibilities = project.get_image_channel_visibilities();
        // The test image has channels 0 and 1.
        assert_eq!(
            (visibilities.get(&0), visibilities.get(&1)),
            (Some(&false), Some(&true))
        );
        assert_eq!(project.get_selected_image_channel_idx(), 1);
    }

    #[test]
    fn the_same_channel_key_again_shows_every_channel() {
        let (ui, ui_state) = with_three_channels([true, false, true]);
        let state = ui.global::<ChannelState>();

        state.invoke_show_channel(2);
        state.invoke_show_channel(2);
        drain_ui_queue();

        assert_eq!(shown_rows(&ui), vec![true, true, true]);
        assert!(
            ui_state
                .get_project()
                .get_image_channel_visibilities()
                .values()
                .all(|visible| *visible)
        );
    }

    #[test]
    fn a_channel_key_matches_the_channel_number_not_the_row() {
        let (ui, _, _controller) = attached();
        // Rows of channels 3 and 5 (e.g. a project naming only those).
        ui.global::<ChannelState>()
            .set_channels(Rc::new(VecModel::from(vec![channel(3, true), channel(5, true)])).into());

        ui.global::<ChannelState>().invoke_show_channel(5);
        assert_eq!(shown_rows(&ui), vec![false, true]);

        ui.global::<ChannelState>().invoke_show_channel(1);
        assert_eq!(shown_rows(&ui), vec![false, true], "no channel 1: nothing");
    }

    #[test]
    fn the_bracket_keys_step_through_the_channels_and_wrap_around() {
        let (ui, _) = with_three_channels([true, true, true]);
        let state = ui.global::<ChannelState>();
        state.set_selected_channel_index(0);

        state.invoke_step_channel(-1);
        assert_eq!(shown_rows(&ui), vec![false, false, true]);
        assert_eq!(state.get_selected_channel_index(), 2);

        state.invoke_step_channel(1);
        assert_eq!(shown_rows(&ui), vec![true, false, false]);
        assert_eq!(state.get_selected_channel_index(), 0);
    }

    #[test]
    fn in_grayscale_the_same_channel_key_again_keeps_the_one_channel() {
        let (ui, _) = with_three_channels([true, false, false]);
        let state = ui.global::<ChannelState>();
        state.set_grayscale(true);

        state.invoke_show_channel(1);
        assert_eq!(shown_rows(&ui), vec![false, true, false]);
        state.invoke_show_channel(1);
        assert_eq!(shown_rows(&ui), vec![false, true, false]);
    }

    #[test]
    fn the_digit_and_bracket_keys_reach_the_channels_and_alt_digits_dont() {
        use slint::platform::{Key, WindowEvent};
        let (ui, _) = with_three_channels([true, true, true]);
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Images);
        let press = |text: slint::SharedString| {
            ui.window()
                .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            ui.window()
                .dispatch_event(WindowEvent::KeyReleased { text });
        };

        press("2".into());
        assert_eq!(shown_rows(&ui), vec![false, false, true]);
        press("[".into());
        assert_eq!(shown_rows(&ui), vec![false, true, false]);

        // Alt+0: the image's marker, not channel 0.
        ui.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Alt.into(),
        });
        press("0".into());
        ui.window().dispatch_event(WindowEvent::KeyReleased {
            text: Key::Alt.into(),
        });
        assert_eq!(shown_rows(&ui), vec![false, true, false]);
    }

    #[test]
    fn a_colour_image_ignores_the_channel_keys() {
        let (ui, _) = with_three_channels([true, true, true]);
        ui.global::<ImageMetaData>().set_is_rgb(true);
        let state = ui.global::<ChannelState>();

        state.invoke_show_channel(1);
        state.invoke_step_channel(1);

        assert_eq!(shown_rows(&ui), vec![true, true, true]);
    }

    #[test]
    fn in_grayscale_the_channel_list_shows_the_one_channel_left_visible() {
        let (ui, ui_state, controller) = attached();
        let state = ui.global::<ChannelState>();
        state.set_channels(
            std::rc::Rc::new(slint::VecModel::from(vec![
                channel(0, true),
                channel(1, false),
            ]))
            .into(),
        );
        controller.update_channel_options_in_project(
            vec![channel(0, true), channel(1, false)],
            0,
            0,
            IntensityProjection::SingleStack,
            1.0,
        );
        ui_state.get_project_write().set_grayscale(true);

        controller.update_channel_options_in_project(
            vec![channel(0, true), channel(1, true)],
            0,
            0,
            IntensityProjection::SingleStack,
            1.0,
        );
        drain_ui_queue();

        let rows: Vec<(i32, bool)> = state
            .get_channels()
            .iter()
            .map(|c| (c.idx, c.active))
            .collect();
        assert_eq!(rows, vec![(0, false), (1, true)]);
        assert_eq!(state.get_active_count(), 1);
    }

    /// An active high-res frame: one 4x4 channel of `value`, drawn 2x
    /// magnified at (10, 20).
    fn seed_high_res_frame(controller: &ViewportImageController, value: f32) {
        let image = evanalyzer_app::images::Image::<f32, 1>::new(
            evanalyzer_app::images::ImageSize {
                width: 4,
                height: 4,
            },
            vec![value; 16],
        )
        .unwrap();
        let channel = ImageChannel {
            image: Arc::new(ImageContainer::F32Gray(ManagedImage {
                data: image,
                tile_offset: Point2d { x: 0, y: 0 },
                plane: None,
                dimensionality: ImageDimensionality::Planar,
            })),
            color: [1.0, 1.0, 1.0],
            is_visible: true,
            c_stack: 0,
            name: "DAPI".into(),
            is_rgb: false,
        };
        *controller
            .viewport_cache
            .active_high_res_data
            .write()
            .unwrap() = Some((
            Arc::new(vec![ViewChannel::wrap(&channel)]),
            ReadContext {
                draw_x: 10.0,
                draw_y: 20.0,
                zoomed_w: 8.0,
                zoomed_h: 8.0,
                image_w: 4,
                image_h: 4,
                bit_depth: 8,
                ..Default::default()
            },
        ));
    }

    /// The values under the pointer as "name: value | …", the position.
    fn pixel_info(ui: &AppWindow) -> (String, String) {
        let info = ui.global::<ImagePixelInfo>();
        let values: Vec<String> = info
            .get_values()
            .iter()
            .map(|v| format!("{}: {}", v.name, v.text))
            .collect();
        (values.join(" | "), info.get_position().to_string())
    }

    #[test]
    fn the_pixel_info_shows_the_values_and_position_under_the_cursor() {
        let (ui, ui_state, controller) = attached();
        seed_high_res_frame(&controller, 0.5);
        // Screen (15, 23) is image pixel (2.5, 1.5).
        controller.update_mouse_position_in_viewport_state(15.0, 23.0);

        controller.sync_actual_mouse_position_information_to_slint();
        drain_ui_queue();

        let sizes = ui_state.get_project().get_pixel_sizes();
        let (value, pos) = pixel_info(&ui);
        assert_eq!(value, "DAPI: 128");
        assert_eq!(
            pos,
            format!(
                "{:.2}, {:.2} µm",
                2.5 * sizes.x / 1000.0,
                1.5 * sizes.y / 1000.0
            )
        );
        let info = ui.global::<ImagePixelInfo>();
        assert!(info.get_over_image());
        assert_eq!(info.get_digits(), 3, "8 bit: up to 255");
        let dot = info.get_values().row_data(0).unwrap().color;
        assert_eq!(
            dot,
            slint::Color::from_rgb_u8(255, 255, 255),
            "drawn in white"
        );
    }

    #[test]
    fn the_pixel_info_keeps_its_last_value_dimmed_while_the_cursor_is_off_the_image() {
        let (ui, _, controller) = attached();
        seed_high_res_frame(&controller, 0.5);
        controller.update_mouse_position_in_viewport_state(15.0, 23.0);
        controller.sync_actual_mouse_position_information_to_slint();
        drain_ui_queue();
        seed_high_res_frame(&controller, 0.25);

        for (x, y) in [(5.0, 23.0), (15.0, 10.0), (18.0, 23.0), (15.0, 28.0)] {
            controller.update_mouse_position_in_viewport_state(x, y);
            controller.sync_actual_mouse_position_information_to_slint();
        }
        drain_ui_queue();

        assert_eq!(pixel_info(&ui).0, "DAPI: 128", "the last value");
        assert!(!ui.global::<ImagePixelInfo>().get_over_image(), "dimmed");
    }

    #[test]
    fn a_colour_image_shows_red_green_and_blue() {
        let (ui, _, controller) = attached();
        let image = evanalyzer_app::images::Image::<f32, 3>::new(
            evanalyzer_app::images::ImageSize {
                width: 4,
                height: 4,
            },
            [0.2, 0.4, 0.6].repeat(16),
        )
        .unwrap();
        let channel = ImageChannel {
            image: Arc::new(ImageContainer::F32Rgb(ManagedImage {
                data: image,
                tile_offset: Point2d { x: 0, y: 0 },
                plane: None,
                dimensionality: ImageDimensionality::Planar,
            })),
            color: [1.0, 1.0, 1.0],
            is_visible: true,
            c_stack: 0,
            name: "RGB".into(),
            is_rgb: true,
        };
        *controller
            .viewport_cache
            .active_high_res_data
            .write()
            .unwrap() = Some((
            Arc::new(vec![ViewChannel::wrap(&channel)]),
            ReadContext {
                draw_x: 10.0,
                draw_y: 20.0,
                zoomed_w: 8.0,
                zoomed_h: 8.0,
                image_w: 4,
                image_h: 4,
                bit_depth: 8,
                ..Default::default()
            },
        ));
        controller.update_mouse_position_in_viewport_state(15.0, 23.0);
        controller.sync_actual_mouse_position_information_to_slint();
        drain_ui_queue();

        assert_eq!(pixel_info(&ui).0, "Red: 51 | Green: 102 | Blue: 153");
    }

    #[test]
    fn readout_cells_are_as_wide_as_the_longest_value() {
        assert_eq!(value_digits(8), 3);
        assert_eq!(value_digits(12), 4);
        assert_eq!(value_digits(16), 5);
        assert!(value_digits(32) <= 7);
        // "1234.56, 789.01 µm"
        assert_eq!(
            position_chars(1234.0, 789.0),
            "1234.56, 789.01 µm".chars().count() as i32
        );
        assert_eq!(
            position_chars(0.5, 0.5),
            "0.50, 0.50 µm".chars().count() as i32
        );
    }

    #[test]
    fn mouse_moves_update_the_pixel_info_at_once_then_throttled() {
        let (ui, _, controller) = attached();
        seed_high_res_frame(&controller, 0.5);
        *controller.last_pixel_info_sync.lock().unwrap() = Instant::now() - Duration::from_secs(1);

        ui.global::<ViewportSlintState>()
            .invoke_report_mouse_moved(11.0, 21.0);
        drain_ui_queue();
        assert_eq!(pixel_info(&ui).0, "DAPI: 128", "at once");

        // The image changes; further moves within the throttle window wait
        // (the window held open however slowly this test runs).
        *controller.last_pixel_info_sync.lock().unwrap() =
            Instant::now() + Duration::from_secs(3600);
        seed_high_res_frame(&controller, 0.25);
        ui.global::<ViewportSlintState>()
            .invoke_report_mouse_moved(12.0, 22.0);
        drain_ui_queue();
        assert_eq!(pixel_info(&ui).0, "DAPI: 128", "throttled");
        assert!(controller.pixel_info_throttle_timer.running());

        advance(40);
        drain_ui_queue();
        assert_eq!(pixel_info(&ui).0, "DAPI: 64", "the trailing update");
    }

    /// Not a check: what one update of the values under the pointer costs
    /// (read, formatted, shown) on a 1024² frame with three 16-bit channels.
    /// `cargo test --target x86_64-unknown-linux-gnu --release -p evanalyzer_gui
    /// --lib bench_pixel_info -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_pixel_info() {
        let (_ui, _, controller) = attached();
        let side = 1024usize;
        let channels: Vec<ViewChannel> = ["DAPI", "GFP", "Cy5"]
            .iter()
            .enumerate()
            .map(|(c, name)| {
                let values: Vec<f32> = (0..side * side)
                    .map(|i| ((i * (c + 7)) % 65536) as f32 / 65535.0)
                    .collect();
                let image = evanalyzer_app::images::Image::<f32, 1>::new(
                    evanalyzer_app::images::ImageSize {
                        width: side,
                        height: side,
                    },
                    values,
                )
                .unwrap();
                let channel = ImageChannel {
                    image: Arc::new(ImageContainer::F32Gray(ManagedImage {
                        data: image,
                        tile_offset: Point2d { x: 0, y: 0 },
                        plane: None,
                        dimensionality: ImageDimensionality::Planar,
                    })),
                    color: [1.0, 1.0, 1.0],
                    is_visible: true,
                    c_stack: c as i32,
                    name: (*name).into(),
                    is_rgb: false,
                };
                ViewChannel::from_image_channel(&channel, 16)
            })
            .collect();
        *controller
            .viewport_cache
            .active_high_res_data
            .write()
            .unwrap() = Some((
            Arc::new(channels),
            ReadContext {
                zoomed_w: side as f32,
                zoomed_h: side as f32,
                image_w: side,
                image_h: side,
                bit_depth: 16,
                ..Default::default()
            },
        ));
        let n = 20_000;
        let start = Instant::now();
        for i in 0..n {
            let x = (i * 37 % side) as f32 + 0.5;
            let y = (i * 91 % side) as f32 + 0.5;
            controller.update_mouse_position_in_viewport_state(x, y);
            controller.sync_actual_mouse_position_information_to_slint();
            drain_ui_queue();
        }
        let elapsed = start.elapsed();
        println!(
            "pixel info: {n} updates in {elapsed:?} = {:.2} µs each",
            elapsed.as_secs_f64() * 1e6 / n as f64
        );
    }

    #[test]
    fn playback_steps_through_the_frames_and_wraps_around() {
        let (ui, _, _controller) = attached();
        let state = ui.global::<ChannelState>();
        ui.global::<ImageMetaData>().set_nr_t_stacks(3);
        state.set_play_back_speed_hz(10);
        state.set_selected_t_stack(1);
        state.set_is_play_active(true);
        state.invoke_toggle_play(true);

        advance(100);
        assert_eq!(state.get_selected_t_stack(), 2);
        advance(100);
        assert_eq!(state.get_selected_t_stack(), 0, "wraps around");
    }

    /// How often the analyzed plane is told changed - from now on.
    fn count_analyzed_plane_changes(ui_state: &UiState) -> Arc<Mutex<u32>> {
        let count = Arc::new(Mutex::new(0));
        let counter = count.clone();
        ui_state.on_analyzed_plane_changed(move || *counter.lock().unwrap() += 1);
        count
    }

    /// The auto preview's cue: another frame, z-slice or z-projection - not
    /// a channel shown or hidden, not a slice no analysis reads alone.
    #[test]
    fn another_analyzed_plane_is_told_only_when_the_analysis_changes() {
        let (ui_state, controller) = make_controller();
        let update = |z, t, projection| {
            controller.update_channel_options_in_project(vec![], z, t, projection, 1.0)
        };
        update(0, 0, IntensityProjection::SingleStack);
        let told = count_analyzed_plane_changes(&ui_state);
        let told = || *told.lock().unwrap();

        update(0, 0, IntensityProjection::SingleStack);
        assert_eq!(told(), 0, "the same plane (e.g. a channel hidden)");
        update(0, 1, IntensityProjection::SingleStack);
        assert_eq!(told(), 1, "another frame");
        update(2, 1, IntensityProjection::SingleStack);
        assert_eq!(told(), 2, "another slice");
        update(2, 1, IntensityProjection::Max);
        assert_eq!(told(), 3, "a projection");
        update(4, 1, IntensityProjection::Max);
        assert_eq!(told(), 3, "a projection reads every slice");
        update(4, 1, IntensityProjection::Avg);
        assert_eq!(told(), 4, "another projection");
        update(4, 1, IntensityProjection::Volume);
        update(1, 1, IntensityProjection::Volume);
        assert_eq!(told(), 5, "a volume reads every slice");
    }

    /// Playing frames: no preview of each, one of the frame it stops at.
    #[test]
    fn while_playing_the_analyzed_plane_is_told_once_stopped() {
        let (ui, ui_state, _controller) = attached();
        let state = ui.global::<ChannelState>();
        ui.global::<ImageMetaData>().set_nr_t_stacks(3);
        state.set_play_back_speed_hz(10);
        let told = count_analyzed_plane_changes(&ui_state);
        state.set_is_play_active(true);
        state.invoke_toggle_play(true);

        advance(100);
        advance(100);
        assert_eq!(state.get_selected_t_stack(), 2);
        assert_eq!(*told.lock().unwrap(), 0, "not while playing");

        state.set_is_play_active(false);
        state.invoke_toggle_play(false);
        assert_eq!(*told.lock().unwrap(), 1, "the frame it stopped at");
    }

    #[test]
    fn playback_without_frames_stays_put() {
        let (ui, _, controller) = attached();
        let state = ui.global::<ChannelState>();
        ui.global::<ImageMetaData>().set_nr_t_stacks(0);
        // A speed of zero falls back to one frame per second.
        state.set_play_back_speed_hz(0);
        state.set_is_play_active(true);
        state.invoke_toggle_play(true);
        assert_eq!(
            controller.playback_timer.interval(),
            Duration::from_millis(1000)
        );

        advance(1100);
        assert_eq!(state.get_selected_t_stack(), 0);
    }

    #[test]
    fn toggling_play_without_a_window_does_nothing() {
        let (_, controller) = make_controller();
        controller.handle_play_button_toggled();
        assert!(!controller.playback_timer.running());
    }
}
