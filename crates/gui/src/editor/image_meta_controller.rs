//! # image_meta_controller
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::UiState;
use crate::editor::viewport_controller::ViewportController;
use crate::helper::color_generators::color_from_rgb;
use crate::helper::size_formater::format_bits;
use crate::{
    AppWindow, ChannelInfo, ChannelState, ImageMetaData, IntensityProjection, SeriesInfo,
    WavelengthOption,
};
use evanalyzer_app::project::GlobalImageSettingsExt;
use evanalyzer_app::project::utils::wavelength_colors;
use evanalyzer_app::project::utils::{channel_display_name, wavelength_to_rgb_float};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_cfg::settings::images_settings::ZStackHandling;
use log::warn;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Emission wavelengths (nm) offered as colour tiles for a channel - spread
/// over the visible range the viewer can draw (see `wavelength_to_rgb_float`:
/// 420-700 nm, with exact pure blue/green/red at 450/532/635 nm).
/// The first, 0, is white (no wavelength - as a channel the file gives
/// none is shown).
const WAVELENGTH_OPTIONS: [f32; 12] = [
    0.0, 420.0, 450.0, 470.0, 490.0, 532.0, 550.0, 570.0, 580.0, 600.0, 620.0, 635.0,
];

pub struct ImageMetaController {
    pub(crate) ui: slint::Weak<AppWindow>,
    pub(crate) app_state: Arc<UiState>,
    pub(crate) viewport_controller: Arc<ViewportController>,
    /// The open dialog's format metadata (all of it; the search filters
    /// what's shown). Empty while the dialog is closed.
    format_meta: std::sync::Mutex<Vec<(String, String)>>,
}

impl ImageMetaController {
    pub fn new(
        ui: slint::Weak<AppWindow>,
        app_state: Arc<UiState>,
        viewport_controller: Arc<ViewportController>,
    ) -> Self {
        Self {
            ui,
            app_state,
            viewport_controller,
            format_meta: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Image info › Format metadata: reads the open image's own metadata
    /// (the shown series) in the background and shows it in the dialog.
    pub(crate) fn load_format_metadata(self: &Arc<Self>) {
        let (path, series) = {
            let project = self.app_state.get_project();
            (
                project.get_current_image_path_cloned(),
                project.get_selected_series_idx(),
            )
        };
        let ui_weak = self.ui.clone();
        let _ = crate::helper::ui_thread::invoke_from_event_loop({
            let ui_weak = ui_weak.clone();
            move || {
                if let Some(ui) = ui_weak.upgrade() {
                    let meta = ui.global::<ImageMetaData>();
                    meta.set_format_meta_loading(true);
                    meta.set_format_meta_error("".into());
                    meta.set_format_meta(Default::default());
                }
            }
        });
        let this = Arc::clone(self);
        std::thread::spawn(move || {
            let result = match path {
                Some(path) => this.app_state.read_format_metadata(&path, series),
                None => Err(InternalErrors::Io("No image is open".into())),
            };
            let (pairs, error) = match result {
                Ok(pairs) => (pairs, String::new()),
                Err(e) => (Vec::new(), e.to_string()),
            };
            *this.format_meta.lock().unwrap_or_else(|e| e.into_inner()) = pairs;
            let this2 = Arc::clone(&this);
            let _ = crate::helper::ui_thread::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    let meta = ui.global::<ImageMetaData>();
                    meta.set_format_meta_loading(false);
                    meta.set_format_meta_error(error.into());
                    let query = meta.get_format_meta_query().to_string();
                    this2.show_format_metadata(&ui, &query);
                }
            });
        });
    }

    /// The dialog's rows: the pairs whose key or value contains `query`
    /// (any case); all for an empty query.
    fn show_format_metadata(&self, ui: &AppWindow, query: &str) {
        let q = query.trim().to_lowercase();
        let rows: Vec<crate::MetaPair> = self
            .format_meta
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|(k, v)| {
                q.is_empty() || k.to_lowercase().contains(&q) || v.to_lowercase().contains(&q)
            })
            .map(|(k, v)| crate::MetaPair {
                key: k.clone().into(),
                value: v.clone().into(),
            })
            .collect();
        ui.global::<ImageMetaData>()
            .set_format_meta(std::rc::Rc::new(slint::VecModel::from(rows)).into());
    }

    /// Attach UI callbacks related to image operations.
    ///
    /// This method registers handlers on the global ImagesListState (currently the
    /// `on_image_filter_text_changed` callback) so that UI-driven image filter actions
    /// are propagated to the background manager and the UI is refreshed on the
    /// Slint event loop.
    ///
    /// Behavior:
    /// - Clones required handles (UI and application state) so the closures can be
    ///   stored and invoked later.
    /// - The registered callback captures a worker/project manager and a weak UI
    ///   handle. It schedules work on the Slint event loop using
    ///   `slint::invoke_from_event_loop`.
    /// - Inside the event loop it attempts to upgrade the weak UI handle; if the
    ///   UI still exists it calls `update_image_list_in_sync` on the manager to
    ///   update the image list to reflect the applied filter.
    ///
    /// Notes:
    /// - The function is non-blocking from the caller's perspective; updates are
    ///   dispatched to the event loop.
    /// - If the UI has been dropped the callback is a no-op (the weak upgrade
    ///   fails). Any errors from scheduling are ignored via `.ok()`.
    pub fn attach_callbacks(self: &Arc<Self>) {
        let ui_handle = self.ui.clone();
        if let Some(ui) = ui_handle.upgrade() {
            // Pixel sizes of image meta manually changed
            let manager = Arc::clone(self);
            ui.global::<ImageMetaData>().on_pixel_size_changed(
                move |pixel_size_x, pixel_size_y, pixel_size_z| {
                    manager.set_manual_pixel_sizes(pixel_size_x, pixel_size_y, pixel_size_z);
                },
            );

            // Reset manuel pixel size settings to image meta default
            let manager = Arc::clone(self);
            ui.global::<ImageMetaData>().on_reset_pixel_sizes(move || {
                manager.reset_manual_pixel_sizes();
            });

            // Image info › Format metadata: read on opening, filtered by
            // the search.
            let manager = Arc::clone(self);
            ui.global::<ImageMetaData>()
                .on_format_meta_requested(move || {
                    manager.load_format_metadata();
                });
            let manager = Arc::clone(self);
            let ui_weak = self.ui.clone();
            ui.global::<ImageMetaData>()
                .on_format_meta_query_changed(move |query| {
                    if let Some(ui) = ui_weak.upgrade() {
                        manager.show_format_metadata(&ui, &query);
                    }
                });

            // Channel colour chooser: the tiles, and setting/resetting a
            // channel's emission wavelength for the project.
            let options: Vec<WavelengthOption> = WAVELENGTH_OPTIONS
                .iter()
                .map(|&nm| WavelengthOption {
                    nm,
                    color: color_from_rgb(wavelength_to_rgb_float(nm)),
                })
                .collect();
            ui.global::<ImageMetaData>()
                .set_wavelength_options(ModelRc::new(VecModel::from(options)));

            let manager = Arc::clone(self);
            ui.global::<ImageMetaData>()
                .on_emission_wave_length_changed(move |channel_idx, nm| {
                    manager.set_channel_emission_wave_length(channel_idx, Some(nm));
                });

            let manager = Arc::clone(self);
            ui.global::<ImageMetaData>()
                .on_reset_emission_wave_length(move |channel_idx| {
                    manager.set_channel_emission_wave_length(channel_idx, None);
                });

            let manager = Arc::clone(self);
            ui.global::<ChannelState>()
                .on_grayscale_toggled(move |grayscale| manager.set_grayscale(grayscale));

            let manager = Arc::clone(self);
            ui.global::<ChannelState>()
                .on_rgb_linked_toggled(move |linked| manager.set_rgb_linked(linked));

            // Frame interval: set for the project, or back to the image's own.
            let manager = Arc::clone(self);
            ui.global::<ImageMetaData>()
                .on_frame_interval_changed(move |seconds| {
                    manager.set_frame_interval(Some(seconds));
                });
            let manager = Arc::clone(self);
            ui.global::<ImageMetaData>()
                .on_reset_frame_interval(move || manager.set_frame_interval(None));
        }
    }

    /// Sets (`Some`) or clears (`None`, back to the image's own value) the
    /// project's emission wavelength for one channel, then shows the new
    /// colour in the channel list and the viewer.
    pub(crate) fn set_channel_emission_wave_length(&self, channel_idx: i32, nm: Option<f32>) {
        {
            let mut project = self.app_state.get_project_write();
            match nm {
                Some(nm) => project
                    .images
                    .settings
                    .set_global_emission_wavel_length(channel_idx, nm),
                None => project
                    .images
                    .settings
                    .reset_global_emission_wavel_length(channel_idx),
            }
        }
        self.app_state.mark_dirty();
        if let Err(e) = self.sync_image_meta_to_slint() {
            warn!("Could not refresh the channel list: {e}");
        }
        self.viewport_controller.trigger_image_redraw();
    }

    /// Sets (`Some`) or clears (`None`, back to the image's own) the
    /// project's frame interval [s], then shows the result.
    pub(crate) fn set_frame_interval(&self, seconds: Option<f32>) {
        self.app_state
            .get_project_write()
            .set_frame_interval(seconds);
        self.app_state.mark_dirty();
        let (text, overridden) = self.frame_interval_to_show();
        let ui = self.ui.clone();
        let _ = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui.upgrade() else {
                return;
            };
            let meta = ui.global::<ImageMetaData>();
            meta.set_frame_interval_text(text.into());
            meta.set_frame_interval_overridden(overridden);
        });
    }

    /// The open image's frame interval as the panel shows it - see
    /// [`frame_interval_shown`].
    fn frame_interval_to_show(&self) -> (String, bool) {
        let (path, series, project_value) = {
            let project = self.app_state.get_project();
            (
                project.get_current_image_path_cloned(),
                project.get_selected_series_idx(),
                project.get_frame_interval(),
            )
        };
        let image_value = path
            .and_then(|path| self.app_state.get_image_meta(&path).ok())
            .and_then(|meta| meta.series.get(&series).and_then(|s| s.frame_interval));
        frame_interval_shown(project_value, image_value)
    }

    /// Links or unlinks a colour image's red, green and blue display ranges
    /// (linking gives all three the selected one's range - the handles stay
    /// where they are), then redraws.
    pub(crate) fn set_rgb_linked(&self, linked: bool) {
        self.app_state.get_project_write().set_rgb_linked(linked);
        self.app_state.mark_dirty();
        self.viewport_controller.trigger_image_redraw();
    }

    /// Switches grayscale mode (all channels white, one visible at a time),
    /// then shows the colours and visibilities that result.
    pub(crate) fn set_grayscale(&self, grayscale: bool) {
        self.app_state.get_project_write().set_grayscale(grayscale);
        self.app_state.mark_dirty();
        if let Err(e) = self.sync_image_meta_to_slint() {
            warn!("Could not refresh the channel list: {e}");
        }
        self.viewport_controller.trigger_image_redraw();
    }

    /// Synchronizes image metadata and channel settings from the Rust backend to the Slint UI.
    ///
    /// This method extracts image-specific data (such as dimensions, color space,
    /// and channel configurations) and updates the corresponding Slint globals.
    ///
    /// # Errors
    /// Returns a [`InternalErrors`] if the image metadata cannot be retrieved from
    /// the current project state or if the data format is incompatible.
    ///
    /// # Threading
    /// The extraction logic runs on the caller's thread, while the UI property
    /// updates are dispatched to the main event loop via `slint::invoke_from_event_loop`.
    /// The user setting "Color channels without a wavelength": the shown
    /// image's channels the file gives none get one for the project (see
    /// `ProjectWithRuntime::assign_missing_wavelengths`) - kept like a value the
    /// user set, so the project looks the same everywhere afterwards.
    pub(crate) fn assign_missing_wavelengths(&self) {
        if !self
            .viewport_controller
            .memory_settings()
            .color_channels_without_wavelength
        {
            return;
        }
        let (path, series) = {
            let project = self.app_state.get_project();
            (
                project.get_current_image_path_cloned(),
                project.get_selected_series_idx(),
            )
        };
        let Some(path) = path else {
            return;
        };
        let Ok(meta) = self.app_state.get_image_meta(&path) else {
            return;
        };
        let channels: Vec<(i32, f32)> = meta
            .series
            .get(&series)
            .map(|s| {
                s.channels
                    .iter()
                    .map(|(id, c)| (*id, c.emission_wave_length))
                    .collect()
            })
            .unwrap_or_default();
        // Not an undo step: it happens on opening, like the auto-scaling.
        let assigned = self
            .app_state
            .get_project_runtime_write()
            .assign_missing_wavelengths(&channels);
        if assigned {
            self.app_state.mark_dirty();
            self.viewport_controller.trigger_image_redraw();
        }
    }

    pub(crate) fn sync_image_meta_to_slint(&self) -> Result<(), InternalErrors> {
        crate::editor::image_review_controller::sync_current_review_to_slint(
            &self.ui,
            &self.app_state,
        );
        // --- Extract everything from project first, then drop the lock ---
        let (
            image_path,
            selected_series,
            selected_channel,
            channel_visibilities,
            z_proj,
            hz,
            pixel_sizes,
            grayscale,
        ) = {
            let project = self.app_state.get_project();
            let grayscale = project.images.settings.grayscale;

            let image_path = project.get_current_image_path_cloned();
            let selected_series = project.get_selected_series_idx();
            let selected_channel = project.get_selected_image_channel_idx();
            let channel_visibilities = project.get_image_channel_visibilities();

            let z_proj = project
                .get_z_stack()
                .map(|s| s.z_projection.clone())
                .unwrap_or(ZStackHandling::SingleStack);

            let hz = project
                .get_t_stack()
                .map(|s| s.playback_speed as i32)
                .unwrap_or(1);

            let pixel_sizes = project.get_pixel_sizes();

            (
                image_path,
                selected_series,
                selected_channel,
                channel_visibilities,
                z_proj,
                hz,
                pixel_sizes,
                grayscale,
            )
        }; // ← lock dropped here
        let rgb_linked = !self.app_state.get_project().images.settings.rgb_unlinked;

        let Some(path) = image_path else {
            // No image (e.g. another project): nothing of the last one.
            let ui_weak = self.ui.clone();
            crate::helper::ui_thread::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    let meta = ui.global::<ImageMetaData>();
                    meta.set_image_name("No image opened".into());
                    meta.set_dimensions_str("".into());
                    meta.set_size("".into());
                    meta.set_storage_size("".into());
                    meta.set_magnification("".into());
                    meta.set_pixel_type("".into());
                    meta.set_description("".into());
                    meta.set_acquired("".into());
                    meta.set_levels("".into());
                    meta.set_stage_position("".into());
                    meta.set_objective_model("".into());
                    meta.set_objective_magnification("".into());
                    meta.set_objective_na("".into());
                    meta.set_objective_immersion("".into());
                    meta.set_objective_correction("".into());
                    meta.set_objective_working_distance("".into());
                    meta.set_objective_refractive_index("".into());
                    meta.set_microscope_rows(Default::default());
                    meta.set_microscope_summary("".into());
                    meta.set_experiment_rows(Default::default());
                    meta.set_experiment_summary("".into());
                    meta.set_channel_acq(Default::default());
                    meta.set_nr_series(0);
                    meta.set_nr_c_stacks(0);
                    meta.set_nr_z_stacks(0);
                    meta.set_nr_t_stacks(0);
                    meta.set_series_list(slint::ModelRc::default());
                    ui.global::<ChannelState>()
                        .set_channels(slint::ModelRc::default());
                    ui.global::<crate::AiLearningState>()
                        .invoke_project_changed();
                }
            })
            .ok();
            return Ok(());
        };

        let image_meta = self.app_state.get_image_meta(&path)?;
        // The shown plane stays within this image's planes and frames.
        if let Some(series) = image_meta.series.get(&selected_series) {
            let mut project = self.app_state.get_project_write();
            project.set_current_image_planes(series.nr_z_stacks, series.nr_t_stacks);
            // Whether it's a colour image, for the checks before a run (an
            // analysis reads it as one channel) - projects from before the
            // flag get it here, once the image is opened.
            let rgb = series.resolutions.get(&0).is_some_and(|r| r.is_rgb);
            if let Some(settings) = project.get_selected_image_series_mut()
                && settings.rgb != rgb
            {
                settings.rgb = rgb;
            }
        }
        // Whether the project has chosen its series - else an image with
        // several asks once which (see `ImageMetaData.series-chosen`).
        let series_chosen = self
            .app_state
            .get_project()
            .images
            .settings
            .selected_series
            .is_some();
        let (frame_interval_text, frame_interval_overridden) = frame_interval_shown(
            self.app_state.get_project().get_frame_interval(),
            image_meta
                .series
                .get(&selected_series)
                .and_then(|s| s.frame_interval),
        );

        // Per channel: the project's emission wavelength (its own setting if
        // the user changed it, else the image's) and whether it was changed.
        let channel_wavelengths: BTreeMap<i32, (f32, bool)> = {
            let project = self.app_state.get_project();
            image_meta
                .series
                .get(&selected_series)
                .map(|series| {
                    series
                        .channels
                        .keys()
                        .map(|&idx| {
                            let overridden = project
                                .images
                                .settings
                                .channels
                                .get(&idx)
                                .is_some_and(|c| c.emission_wave_length.is_some());
                            (idx, (project.get_emission_wave_length(idx), overridden))
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let display_colors = {
            let channels: Vec<(i32, f32)> = image_meta
                .series
                .get(&selected_series)
                .map(|series| {
                    series
                        .channels
                        .iter()
                        .map(|(idx, channel)| {
                            let project_nm =
                                channel_wavelengths.get(idx).map_or(0.0, |(nm, _)| *nm);
                            let nm = if project_nm > 0.0 {
                                project_nm
                            } else {
                                channel.emission_wave_length
                            };
                            (*idx, nm)
                        })
                        .collect()
                })
                .unwrap_or_default();
            wavelength_colors(&channels)
        };
        let ui_weak = self.ui.clone();

        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                warn!("Cannot update image meta data - UI upgrade failed");
                return;
            };

            // --- Per-series info (idx + first-resolution dimensions), for
            // the series picker dropdown. Built with filter_map rather than
            // the previous early-`return`-on-missing-entry loop, which used
            // to abort this whole closure (silently skipping every UI update
            // below it, not just the series list) the moment one series
            // lacked a resolution-0 entry.
            let series_list: Vec<SeriesInfo> = image_meta
                .series
                .iter()
                .filter_map(|(&idx, series_info)| {
                    series_info
                        .resolutions
                        .get(&0)
                        .map(|pyramid_info| SeriesInfo {
                            idx,
                            width: pyramid_info.width as i32,
                            height: pyramid_info.height as i32,
                        })
                })
                .collect();

            // --- Selected series ---
            let Some(series_info) = image_meta.series.get(&selected_series) else {
                return;
            };
            let Some(pyramid_info) = series_info.resolutions.get(&0) else {
                return;
            };

            // --- Channels ---
            let ch_state = ui.global::<ChannelState>();
            let mut channel_copy: Vec<ChannelInfo> = ch_state.get_channels().iter().collect();

            // Resize to match actual channel count
            while channel_copy.len() < series_info.channels.len() {
                channel_copy.push(ChannelInfo {
                    name: "Channel".into(),
                    active: true,
                    idx: channel_copy.len() as i32,
                    color: slint::Color::from_rgb_u8(255, 0, 0),
                    emission_wave_length: 0.0,
                    wavelength_overridden: false,
                });
            }
            channel_copy.truncate(series_info.channels.len());

            let channels: Vec<ChannelInfo> = series_info
                .channels
                .iter()
                .filter_map(|(idx, channel)| {
                    let (project_nm, overridden) = channel_wavelengths
                        .get(idx)
                        .copied()
                        .unwrap_or((0.0, false));
                    // The project's value; the file's own as a last resort
                    // (e.g. a channel the project doesn't list yet).
                    let nm = if project_nm > 0.0 {
                        project_nm
                    } else {
                        channel.emission_wave_length
                    };
                    // Without a wavelength: a distinct default colour (white
                    // for everything in grayscale mode) - see
                    // `ProjectWithRuntime::get_channel_display_colors`.
                    let color = display_colors
                        .get(idx)
                        .copied()
                        .unwrap_or_else(|| wavelength_to_rgb_float(nm));
                    channel_copy.get(*idx as usize).map(|_| ChannelInfo {
                        name: channel_display_name(&channel.name, *idx).into(),
                        active: *channel_visibilities.get(idx).unwrap_or(&true),
                        idx: *idx,
                        color: color_from_rgb(color),
                        emission_wave_length: nm,
                        wavelength_overridden: overridden,
                    })
                })
                .collect();

            let is_rgb = pyramid_info.is_rgb
                && series_info.nr_c_stacks == 3
                && channels[0].name == "Red"
                && channels[1].name == "Green"
                && channels[2].name == "Blue";

            ch_state.set_active_count(channels.iter().filter(|c| c.active).count() as i32);
            ch_state.set_channels(std::rc::Rc::new(slint::VecModel::from(channels)).into());
            // An open AI training dialog gets the channels' intensity metrics.
            ui.global::<crate::AiLearningState>()
                .invoke_project_changed();
            ch_state.set_grayscale(grayscale);
            ch_state.set_rgb_linked(rgb_linked);

            // --- Image meta ---
            let image_meta_ui = ui.global::<ImageMetaData>();
            image_meta_ui.set_image_name(image_meta.name.clone().into());
            image_meta_ui.set_dimensions_str(
                format!(
                    "{}x{}x{}",
                    series_info.nr_c_stacks, series_info.nr_z_stacks, series_info.nr_t_stacks
                )
                .into(),
            );
            image_meta_ui.set_is_rgb(is_rgb);
            image_meta_ui.set_nr_c_stacks(series_info.nr_c_stacks);
            image_meta_ui.set_nr_t_stacks(series_info.nr_t_stacks);
            image_meta_ui.set_nr_z_stacks(series_info.nr_z_stacks);
            image_meta_ui.set_nr_series(image_meta.series.len() as i32);
            image_meta_ui.set_series_chosen(series_chosen);
            image_meta_ui
                .set_series_list(std::rc::Rc::new(slint::VecModel::from(series_list)).into());

            let bits = pyramid_info.width
                * pyramid_info.height
                * pyramid_info.nr_bits as u64
                * pyramid_info.color_channels as u64;

            image_meta_ui.set_storage_size(format_bits(bits).into());
            image_meta_ui
                .set_magnification(format!("x{}", image_meta.objective.magnification).into());
            image_meta_ui
                .set_size(format!("{}x{} px", pyramid_info.width, pyramid_info.height).into());
            image_meta_ui.set_pixel_type(
                pixel_type_text(pyramid_info.nr_bits, series_info.significant_bits).into(),
            );

            // --- Image info's other values (ready to show, "" = not in the file) ---
            image_meta_ui.set_description(series_info.description.trim().to_string().into());
            image_meta_ui.set_acquired(acquired_text(&series_info.acquisition_date).into());
            image_meta_ui.set_levels(levels_text(series_info).into());
            image_meta_ui.set_stage_position(stage_text(series_info.stage_position_nm).into());
            let objective = &image_meta.objective;
            image_meta_ui.set_objective_model(
                [objective.manufacturer.trim(), objective.model.trim()]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .into(),
            );
            image_meta_ui.set_objective_magnification(
                if objective.magnification > 0.0 {
                    format!("{}×", trim_number(objective.magnification as f64, 1))
                } else {
                    String::new()
                }
                .into(),
            );
            image_meta_ui.set_objective_na(
                if objective.numerical_aperture > 0.0 {
                    format!("{:.2}", objective.numerical_aperture)
                } else {
                    String::new()
                }
                .into(),
            );
            image_meta_ui.set_objective_immersion(objective.immersion.trim().to_string().into());
            image_meta_ui.set_objective_correction(objective.correction.trim().to_string().into());
            image_meta_ui.set_objective_working_distance(
                objective
                    .working_distance_nm
                    .map(length_text)
                    .unwrap_or_default()
                    .into(),
            );
            image_meta_ui.set_objective_refractive_index(
                objective
                    .refractive_index
                    .map(|n| trim_number(n as f64, 4))
                    .unwrap_or_default()
                    .into(),
            );
            let (rows, summary) = microscope_rows(series_info);
            image_meta_ui.set_microscope_rows(meta_pairs(rows));
            image_meta_ui.set_microscope_summary(summary.into());
            let (rows, summary) = experiment_rows(series_info);
            image_meta_ui.set_experiment_rows(meta_pairs(rows));
            image_meta_ui.set_experiment_summary(summary.into());
            let acq: Vec<crate::ChannelAcq> =
                series_info.channels.values().map(channel_acq).collect();
            image_meta_ui.set_channel_acq(std::rc::Rc::new(slint::VecModel::from(acq)).into());

            // --- Pixel size (an unknown z shown as 0, as the reader's) ---
            let pixel_size_z = pixel_sizes.z.unwrap_or(0.0);
            image_meta_ui.set_pixel_size_x(pixel_sizes.x);
            image_meta_ui.set_pixel_size_y(pixel_sizes.y);
            image_meta_ui.set_pixel_size_z(pixel_size_z);
            image_meta_ui.set_pixel_size_str(
                format!(
                    "{:.1}x{:.1}x{:.1} nm/px",
                    pixel_sizes.x, pixel_sizes.y, pixel_size_z
                )
                .into(),
            );

            // --- Frame interval ---
            image_meta_ui.set_frame_interval_text(frame_interval_text.into());
            image_meta_ui.set_frame_interval_overridden(frame_interval_overridden);

            // --- Playback + projection ---
            let state = ui.global::<ChannelState>();
            state.set_selected_series(selected_series);
            state.set_play_back_speed_hz(hz);
            state.set_selected_channel_index(selected_channel);
            state.set_intensity_projection(match z_proj {
                ZStackHandling::SingleStack => IntensityProjection::SingleStack,
                ZStackHandling::AllStacks => IntensityProjection::AllStacks,
                ZStackHandling::MaxIntensity => IntensityProjection::Max,
                ZStackHandling::MinIntensity => IntensityProjection::Min,
                ZStackHandling::AvgIntensity => IntensityProjection::Avg,
                ZStackHandling::SumIntensity => IntensityProjection::Sum,
                ZStackHandling::TakeTheMiddle => IntensityProjection::Middle,
                ZStackHandling::Volume3d => IntensityProjection::Volume,
            });
        }) {
            warn!("Failed to enqueue UI update: {:?}", e);
        }

        Ok(())
    }

    /// Manually updates the physical pixel dimensions (nm) for the current project.
    ///
    /// This method overrides any automatically detected metadata and establishes
    /// the new spatial calibration for the image pipeline. All future coordinate
    /// transforms, scale bar renderings, and volumetric calculations will
    /// reference these values.
    ///
    /// # Arguments
    /// * `px` - The physical width of a single pixel (X-axis).
    /// * `py` - The physical height of a single pixel (Y-axis).
    /// * `pz` - The physical depth/spacing between slices (Z-axis).
    ///
    /// # Errors
    /// Returns a [`InternalErrors`] if the provided values are non-positive (zero or negative)
    /// or if the project state is currently locked by another process.
    ///
    /// # Threading
    /// Updates are synchronous to the project state. It is the caller's responsibility
    /// to trigger a UI refresh (e.g., `sync_image_meta_to_slint` or `trigger_new_image_redraw`) after these
    /// values are successfully committed.
    pub(crate) fn set_manual_pixel_sizes(&self, px: f32, py: f32, pz: f32) {
        {
            let mut project = self.app_state.get_project_write();
            // 0 (or less): the z spacing is unknown.
            project.images.settings.set_global_pixel_size_settings(
                px,
                py,
                (pz > 0.0).then_some(pz),
            );
        }
        self.sync_pixel_size_settings_to_slint();
        self.viewport_controller.sync_scale_bar_to_slint();
        // The z spacing: the orthogonal and 3D views draw z by it.
        self.viewport_controller.pixel_sizes_changed();
    }

    /// Resets pixel dimensions to their original values as defined in the image metadata.
    ///
    /// This method clears any manual overrides established by `pixel_sizes_manually_changed`
    /// and attempts to re-read the native spatial calibration (e.g., from EXIF, TIFF tags,
    /// or proprietary microscope headers).
    ///
    /// # Errors
    /// Returns a [`InternalErrors`] if the original metadata is missing, corrupted,
    /// or if the current project state cannot be accessed.
    ///
    /// # Side Effects
    /// Successful execution will likely invalidate current measurements or scale bars
    /// in the UI, requiring a subsequent call to `sync_image_meta_to_slint`.
    pub(crate) fn reset_manual_pixel_sizes(&self) {
        {
            let mut project = self.app_state.get_project_write();
            project.images.settings.reset_global_pixel_size_settings();
        }
        self.sync_pixel_size_settings_to_slint();
        self.viewport_controller.sync_scale_bar_to_slint();
        // The z spacing: the orthogonal and 3D views draw z by it.
        self.viewport_controller.pixel_sizes_changed();
    }

    /// Synchronizes current pixel size settings from the shared state to the Slint UI properties.
    ///
    /// This resolves the priority (Global -> Local -> Default) and updates the UI
    /// via `slint::invoke_from_event_loop` to ensure thread safety.
    pub(crate) fn sync_pixel_size_settings_to_slint(&self) {
        let ui_weak = self.ui.clone();
        let project = self.app_state.get_project();
        let pixel_sizes = project.get_pixel_sizes();

        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui_ready) = ui_weak.upgrade() {
                // Pixel size (an unknown z shown as 0)
                let pixel_size_z = pixel_sizes.z.unwrap_or(0.0);
                let px_size = format!(
                    "{:.1}x{:.1}x{:1} nm/px",
                    pixel_sizes.x, pixel_sizes.y, pixel_size_z
                );
                let image_meta_ui = ui_ready.global::<ImageMetaData>();
                image_meta_ui.set_pixel_size_x(pixel_sizes.x);
                image_meta_ui.set_pixel_size_y(pixel_sizes.y);
                image_meta_ui.set_pixel_size_z(pixel_size_z);
                image_meta_ui.set_pixel_size_str(px_size.into());
            } else {
                warn!(
                    "Failed to upgrade UI handle in sync_pixel_size_settings_to_slint, cannot update pixel size settings in UI!"
                );
            }
        }) {
            warn!(
                "Failed to enqueue UI update for pixel size settings: {:?}",
                e
            );
        }
    }
}

/// A frame interval [s] as the image info panel shows it, like a channel's
/// colour: the project's (`project_value`, then "edited") if set, else the
/// image's own from its metadata, else nothing (an empty text). Unlike
/// `ProjectWithRuntime::get_effective_frame_interval`, no default is shown.
/// "16 bit", or "16 bit · 12 used" when the file uses fewer bits.
fn pixel_type_text(bits: u16, significant: Option<u8>) -> String {
    match significant {
        Some(used) if (used as u16) < bits && used > 0 => format!("{bits} bit · {used} used"),
        _ => format!("{bits} bit"),
    }
}

/// The acquisition date as "2022-12-15 14:32" (ISO 8601 cut to minutes).
fn acquired_text(iso: &str) -> String {
    let t = iso.trim().replacen('T', " ", 1);
    if t.len() > 16 && t.is_char_boundary(16) {
        t[..16].to_string()
    } else {
        t
    }
}

/// A pyramid's levels: "4 · 1, 2, 4, 8×"; one level: "".
fn levels_text(info: &evanalyzer_app::images::ImageInfo) -> String {
    if info.resolutions.len() < 2 {
        return String::new();
    }
    let base = info
        .resolutions
        .get(&0)
        .map(|r| r.width.max(1))
        .unwrap_or(1) as f64;
    let factors: Vec<String> = info
        .resolutions
        .values()
        .map(|r| trim_number(base / r.width.max(1) as f64, 1))
        .collect();
    format!("{} · {}×", info.resolutions.len(), factors.join(", "))
}

/// The stage position in µm (mm from 10 mm on): "x 110.90 · y 108.53 mm".
fn stage_text(pos: [Option<f64>; 3]) -> String {
    let known: Vec<(char, f64)> = ['x', 'y', 'z']
        .iter()
        .zip(pos)
        .filter_map(|(axis, v)| v.map(|v| (*axis, v)))
        .collect();
    if known.is_empty() {
        return String::new();
    }
    let in_mm = known.iter().any(|(_, v)| v.abs() >= 1e7);
    let (div, unit, digits) = if in_mm {
        (1e6, "mm", 2)
    } else {
        (1e3, "µm", 1)
    };
    let parts: Vec<String> = known
        .iter()
        .map(|(axis, v)| format!("{axis} {}", trim_number(v / div, digits)))
        .collect();
    format!("{} {unit}", parts.join(" · "))
}

/// One channel's acquisition values, ready to show ("" = not in the file).
fn channel_acq(c: &evanalyzer_app::images::FileChannel) -> crate::ChannelAcq {
    let exposure = c.exposure_s.map(|s| {
        if s < 1.0 {
            format!("{} ms", trim_number(s as f64 * 1000.0, 1))
        } else {
            format!("{} s", trim_number(s as f64, 2))
        }
    });
    let gain = match (c.detector_gain, c.detector_offset) {
        (Some(g), Some(o)) => format!(
            "{} · offset {}",
            trim_number(g as f64, 2),
            trim_number(o as f64, 1)
        ),
        (Some(g), None) => trim_number(g as f64, 2),
        (None, Some(o)) => format!("offset {}", trim_number(o as f64, 1)),
        (None, None) => String::new(),
    };
    crate::ChannelAcq {
        fluor: c.fluor.trim().to_string().into(),
        contrast: c.contrast_method.trim().to_string().into(),
        excitation: if c.excitation_wave_length > 0.0 {
            format!("{} nm", trim_number(c.excitation_wave_length as f64, 1))
        } else {
            String::new()
        }
        .into(),
        exposure: exposure.unwrap_or_default().into(),
        gain: gain.into(),
        binning: c
            .binning
            .map(|(x, y)| format!("{x} × {y}"))
            .unwrap_or_default()
            .into(),
        pinhole: c
            .pinhole_nm
            .map(|nm| format!("{} µm", trim_number(nm as f64 / 1000.0, 2)))
            .unwrap_or_default()
            .into(),
        zoom: c
            .zoom
            .map(|z| format!("{}×", trim_number(z as f64, 2)))
            .unwrap_or_default()
            .into(),
        detector: device_text(&c.detector).into(),
        light: light_text(&c.light_source).into(),
        excitation_filter: filters_text(&c.excitation_filters).into(),
        emission_filter: filters_text(&c.emission_filters).into(),
        dichroic: device_text(&c.dichroic).into(),
    }
}

/// The non-empty parts, joined with `sep`.
fn joined(parts: &[&str], sep: &str) -> String {
    parts
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(sep)
}

/// "Zeiss LSM 980 · Inverted"; "" when nothing is known.
fn device_text(d: &evanalyzer_app::images::DeviceInfo) -> String {
    let name = joined(&[&d.manufacturer, &d.model], " ");
    joined(&[&name, &d.kind], " · ")
}

/// "Laser (SolidState) · 488 nm · 30 mW · attenuation 80 %".
fn light_text(l: &evanalyzer_app::images::LightSourceInfo) -> String {
    let kind = match (l.device.kind.trim(), l.subtype.trim()) {
        ("", sub) => sub.to_string(),
        (kind, "") => kind.to_string(),
        (kind, sub) => format!("{kind} ({sub})"),
    };
    let name = joined(&[&l.device.manufacturer, &l.device.model], " ");
    let wavelength = l
        .wavelength_nm
        .map(|w| format!("{} nm", trim_number(w as f64, 1)))
        .unwrap_or_default();
    let power = l
        .power_mw
        .map(|p| format!("{} mW", trim_number(p as f64, 2)))
        .unwrap_or_default();
    let attenuation = l
        .attenuation
        .map(|a| format!("attenuation {} %", trim_number(a as f64 * 100.0, 1)))
        .unwrap_or_default();
    joined(&[&kind, &name, &wavelength, &power, &attenuation], " · ")
}

/// "BandPass 470–495 nm, LongPass 500 nm (90 %)" - each filter of the path.
fn filters_text(filters: &[evanalyzer_app::images::FilterInfo]) -> String {
    filters
        .iter()
        .map(|f| {
            let band = match (f.cut_in_nm, f.cut_out_nm) {
                (Some(a), Some(b)) => format!(
                    "{}–{} nm",
                    trim_number(a as f64, 1),
                    trim_number(b as f64, 1)
                ),
                (Some(a), None) | (None, Some(a)) => format!("{} nm", trim_number(a as f64, 1)),
                (None, None) => String::new(),
            };
            let name = joined(&[&f.kind, &f.manufacturer, &f.model], " ");
            let transmittance = f
                .transmittance
                .map(|t| format!("({} %)", trim_number(t as f64 * 100.0, 1)))
                .unwrap_or_default();
            joined(&[&name, &band, &transmittance], " ")
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// A length in nm as µm, or mm from 1 mm ("190 µm", "2.5 mm").
fn length_text(nm: f32) -> String {
    let um = nm as f64 / 1000.0;
    if um >= 1000.0 {
        format!("{} mm", trim_number(um / 1000.0, 2))
    } else {
        format!("{} µm", trim_number(um, 1))
    }
}

/// An accelerating voltage: "200 kV", "500 V".
fn voltage_text(v: f64) -> String {
    if v.abs() >= 1000.0 {
        format!("{} kV", trim_number(v / 1000.0, 2))
    } else {
        format!("{} V", trim_number(v, 1))
    }
}

/// A beam current in nA, as pA below 1 nA: "1.6 nA", "100 pA".
fn current_text(na: f64) -> String {
    if na.abs() >= 1.0 {
        format!("{} nA", trim_number(na, 2))
    } else {
        format!("{} pA", trim_number(na * 1000.0, 1))
    }
}

/// A defocus in nm, as µm from 1 µm: "-50 nm", "-1.2 µm".
fn defocus_text(nm: f64) -> String {
    if nm.abs() >= 1000.0 {
        format!("{} µm", trim_number(nm / 1000.0, 2))
    } else {
        format!("{} nm", trim_number(nm, 1))
    }
}

/// Image info › Microscope: the stand's rows, then the electron
/// microscope settings, and the folded summary.
fn microscope_rows(
    info: &evanalyzer_app::images::ImageInfo,
) -> (Vec<(&'static str, String)>, String) {
    let m = &info.microscope;
    let em = &info.electron_microscopy;
    let model = joined(&[&m.manufacturer, &m.model], " ");
    let voltage = em
        .accelerating_voltage_v
        .map(voltage_text)
        .unwrap_or_default();
    let mode = em.mode.trim().to_string();
    let num = |v: Option<f64>, digits: usize, unit: &str| {
        v.map(|v| format!("{}{unit}", trim_number(v, digits)))
            .unwrap_or_default()
    };
    let rows: Vec<(&'static str, String)> = [
        ("Model", model.clone()),
        ("Type", m.kind.trim().to_string()),
        ("Serial no.", m.serial_number.trim().to_string()),
        ("Mode", mode.clone()),
        ("Voltage", voltage.clone()),
        ("Magnification", num(em.magnification, 1, "×")),
        ("Camera length", num(em.camera_length_mm, 1, " mm")),
        (
            "Convergence",
            num(em.convergence_semi_angle_mrad, 2, " mrad"),
        ),
        (
            "Spot size",
            em.spot_size.map(|s| s.to_string()).unwrap_or_default(),
        ),
        (
            "Defocus",
            em.defocus_nm.map(defocus_text).unwrap_or_default(),
        ),
        ("Electrons/count", num(em.electrons_per_count, 3, "")),
        ("Working dist.", num(em.working_distance_mm, 2, " mm")),
        (
            "Probe current",
            em.probe_current_na.map(current_text).unwrap_or_default(),
        ),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .collect();
    let stand = if model.is_empty() {
        m.kind.trim().to_string()
    } else {
        model
    };
    (rows, joined(&[&stand, &mode, &voltage], " · "))
}

/// Image info › Experiment: project, dataset, who, and the conditions.
fn experiment_rows(
    info: &evanalyzer_app::images::ImageInfo,
) -> (Vec<(&'static str, String)>, String) {
    let x = &info.experimenter;
    let e = &info.environment;
    let percent = |f: Option<f32>| {
        f.map(|f| format!("{} %", trim_number(f as f64 * 100.0, 1)))
            .unwrap_or_default()
    };
    let temperature = e
        .temperature_c
        .map(|t| format!("{} °C", trim_number(t as f64, 1)))
        .unwrap_or_default();
    let rows: Vec<(&'static str, String)> = [
        ("Project", info.project.trim().to_string()),
        ("Dataset", info.dataset.trim().to_string()),
        ("Experimenter", joined(&[&x.first_name, &x.last_name], " ")),
        ("E-mail", x.email.trim().to_string()),
        ("Institution", x.institution.trim().to_string()),
        ("User name", x.user_name.trim().to_string()),
        ("Temperature", temperature.clone()),
        ("CO₂", percent(e.co2_fraction)),
        ("Humidity", percent(e.humidity_fraction)),
        (
            "Air pressure",
            e.air_pressure_mbar
                .map(|p| format!("{} mbar", trim_number(p as f64, 1)))
                .unwrap_or_default(),
        ),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .collect();
    let co2 = percent(e.co2_fraction);
    let conditions = joined(
        &[
            &temperature,
            &if co2.is_empty() {
                co2
            } else {
                format!("{co2} CO₂")
            },
        ],
        " · ",
    );
    let place = joined(&[&info.project, &info.dataset], " › ");
    let summary = if place.is_empty() { conditions } else { place };
    (rows, summary)
}

fn meta_pairs(rows: Vec<(&'static str, String)>) -> slint::ModelRc<crate::MetaPair> {
    let pairs: Vec<crate::MetaPair> = rows
        .into_iter()
        .map(|(key, value)| crate::MetaPair {
            key: key.into(),
            value: value.into(),
        })
        .collect();
    std::rc::Rc::new(slint::VecModel::from(pairs)).into()
}

/// A number with at most `digits` decimals and no trailing zeros ("0.8", "20").
fn trim_number(v: f64, digits: usize) -> String {
    let s = format!("{v:.digits$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

fn frame_interval_shown(project_value: Option<f32>, image_value: Option<f32>) -> (String, bool) {
    let valid = |v: Option<f32>| v.filter(|v| v.is_finite() && *v > 0.0);
    match (valid(project_value), valid(image_value)) {
        (Some(v), _) => (format_seconds(v), true),
        (None, Some(v)) => (format_seconds(v), false),
        (None, None) => (String::new(), false),
    }
}

/// `seconds` without needless digits: "2", "0.5", "1.25".
fn format_seconds(seconds: f32) -> String {
    let text = format!("{seconds:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::test_support::test_ui_state;
    use std::sync::Arc;

    // -- Instrument metadata as text (scopeio 0.0.0-alpha.7) --

    #[test]
    fn devices_light_sources_and_filters_read_as_one_line() {
        use evanalyzer_app::images::{DeviceInfo, FilterInfo, LightSourceInfo};
        let detector = DeviceInfo {
            model: "GaAsP".into(),
            kind: "PMT".into(),
            ..Default::default()
        };
        assert_eq!(device_text(&detector), "GaAsP · PMT");
        assert_eq!(device_text(&DeviceInfo::default()), "");

        let laser = LightSourceInfo {
            device: DeviceInfo {
                kind: "Laser".into(),
                ..Default::default()
            },
            subtype: "SolidState".into(),
            wavelength_nm: Some(488.0),
            power_mw: Some(30.0),
            attenuation: Some(0.8),
            ..Default::default()
        };
        assert_eq!(
            light_text(&laser),
            "Laser (SolidState) · 488 nm · 30 mW · attenuation 80 %"
        );

        let filters = [
            FilterInfo {
                kind: "BandPass".into(),
                cut_in_nm: Some(470.0),
                cut_out_nm: Some(495.0),
                ..Default::default()
            },
            FilterInfo {
                kind: "LongPass".into(),
                cut_in_nm: Some(500.0),
                transmittance: Some(0.9),
                ..Default::default()
            },
        ];
        assert_eq!(
            filters_text(&filters),
            "BandPass 470–495 nm, LongPass 500 nm (90 %)"
        );
        assert_eq!(length_text(190_000.0), "190 µm");
        assert_eq!(length_text(2_500_000.0), "2.5 mm");
    }

    #[test]
    fn microscope_and_experiment_rows_leave_out_what_the_file_lacks() {
        let mut info = evanalyzer_app::images::ImageInfo::default();
        assert!(microscope_rows(&info).0.is_empty());
        assert!(experiment_rows(&info).0.is_empty());

        info.microscope.manufacturer = "Zeiss".into();
        info.microscope.model = "LSM 980".into();
        info.environment.temperature_c = Some(37.0);
        info.environment.co2_fraction = Some(0.05);
        let (rows, summary) = microscope_rows(&info);
        assert_eq!(rows, vec![("Model", "Zeiss LSM 980".to_string())]);
        assert_eq!(summary, "Zeiss LSM 980");
        let (rows, summary) = experiment_rows(&info);
        assert_eq!(
            rows,
            vec![
                ("Temperature", "37 °C".to_string()),
                ("CO₂", "5 %".to_string())
            ]
        );
        assert_eq!(summary, "37 °C · 5 % CO₂");
        info.project = "Organoids".into();
        info.dataset = "Day 3".into();
        assert_eq!(experiment_rows(&info).1, "Organoids › Day 3");
    }

    #[test]
    fn electron_microscope_settings_join_the_microscope_rows() {
        let mut info = evanalyzer_app::images::ImageInfo::default();
        info.microscope.manufacturer = "JEOL".into();
        info.microscope.model = "ARM200F".into();
        let em = &mut info.electron_microscopy;
        em.mode = "STEM".into();
        em.accelerating_voltage_v = Some(200_000.0);
        em.magnification = Some(50_000.0);
        em.camera_length_mm = Some(80.0);
        em.convergence_semi_angle_mrad = Some(21.4);
        em.spot_size = Some(3);
        em.defocus_nm = Some(-1250.0);
        em.electrons_per_count = Some(0.25);
        em.working_distance_mm = Some(10.2);
        em.probe_current_na = Some(0.1);
        let (rows, summary) = microscope_rows(&info);
        let text = |v: &str| v.to_string();
        assert_eq!(
            rows,
            vec![
                ("Model", text("JEOL ARM200F")),
                ("Mode", text("STEM")),
                ("Voltage", text("200 kV")),
                ("Magnification", text("50000×")),
                ("Camera length", text("80 mm")),
                ("Convergence", text("21.4 mrad")),
                ("Spot size", text("3")),
                ("Defocus", text("-1.25 µm")),
                ("Electrons/count", text("0.25")),
                ("Working dist.", text("10.2 mm")),
                ("Probe current", text("100 pA")),
            ]
        );
        assert_eq!(summary, "JEOL ARM200F · STEM · 200 kV");

        // An SEM file with no stand: the part still shows.
        let mut info = evanalyzer_app::images::ImageInfo::default();
        info.electron_microscopy.mode = "SEM".into();
        info.electron_microscopy.accelerating_voltage_v = Some(500.0);
        info.electron_microscopy.probe_current_na = Some(1.6);
        let (rows, summary) = microscope_rows(&info);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2], ("Probe current", text("1.6 nA")));
        assert_eq!(summary, "SEM · 500 V");
    }

    fn make_controller() -> (Arc<UiState>, ImageMetaController) {
        let ui_state = test_ui_state();
        let viewport_controller = Arc::new(ViewportController::new(
            slint::Weak::default(),
            ui_state.clone(),
            Arc::new(crate::editor::viewport_cache::ViewportCache::new(
                ui_state.clone(),
            )),
        ));
        let controller = ImageMetaController::new(
            slint::Weak::default(),
            ui_state.clone(),
            viewport_controller,
        );
        (ui_state, controller)
    }

    #[test]
    fn the_frame_interval_is_set_for_the_project_and_reset_to_the_images() {
        let (ui_state, controller) = make_controller();

        controller.set_frame_interval(Some(12.5));
        assert_eq!(ui_state.get_project().get_frame_interval(), Some(12.5));
        assert!(ui_state.is_dirty());

        controller.set_frame_interval(None);
        assert_eq!(ui_state.get_project().get_frame_interval(), None);
    }

    #[test]
    fn editing_and_resetting_in_the_panel_reaches_the_project_and_the_panel() {
        let ui = crate::editor::test_support::test_ui_window();
        let ui_state = test_ui_state();
        let viewport_controller = Arc::new(ViewportController::new(
            ui.as_weak(),
            ui_state.clone(),
            Arc::new(crate::editor::viewport_cache::ViewportCache::new(
                ui_state.clone(),
            )),
        ));
        let controller = Arc::new(ImageMetaController::new(
            ui.as_weak(),
            ui_state.clone(),
            viewport_controller,
        ));
        controller.attach_callbacks();
        let meta = ui.global::<ImageMetaData>();

        meta.invoke_frame_interval_changed(30.0);
        crate::helper::ui_thread::drain_ui_queue();
        assert_eq!(ui_state.get_project().get_frame_interval(), Some(30.0));
        assert_eq!(meta.get_frame_interval_text(), "30");
        assert!(meta.get_frame_interval_overridden(), "shown as edited");

        // No image open: back to showing nothing.
        meta.invoke_reset_frame_interval();
        crate::helper::ui_thread::drain_ui_queue();
        assert_eq!(ui_state.get_project().get_frame_interval(), None);
        assert_eq!(meta.get_frame_interval_text(), "");
        assert!(!meta.get_frame_interval_overridden());
    }

    #[test]
    fn frame_intervals_are_shown_without_needless_digits() {
        assert_eq!(format_seconds(2.0), "2");
        assert_eq!(format_seconds(0.5), "0.5");
        assert_eq!(format_seconds(1.25), "1.25");
    }

    #[test]
    fn the_panel_shows_the_projects_frame_interval_else_the_images_else_nothing() {
        assert_eq!(
            frame_interval_shown(Some(2.0), Some(5.0)),
            ("2".into(), true)
        );
        assert_eq!(frame_interval_shown(None, Some(5.0)), ("5".into(), false));
        assert_eq!(frame_interval_shown(None, None), (String::new(), false));
        assert_eq!(
            frame_interval_shown(Some(0.0), None),
            (String::new(), false)
        );
    }

    #[test]
    fn set_manual_pixel_sizes_writes_the_global_pixel_size_override() {
        let (ui_state, controller) = make_controller();

        controller.set_manual_pixel_sizes(1.5, 2.5, 3.5);

        let project = ui_state.get_project();
        let sizes = project.get_pixel_sizes();
        assert_eq!(sizes.x, 1.5);
        assert_eq!(sizes.y, 2.5);
        assert_eq!(sizes.z, Some(3.5));
    }

    /// A new pixel size renders the orthogonal and 3D views again - they
    /// draw z by it - while they are on; off, nothing to render.
    #[test]
    fn a_new_pixel_size_renders_the_orthogonal_and_3d_views_again() {
        let (_ui_state, controller) = make_controller();
        let vc = &controller.viewport_controller;
        let pending = |slot: &crate::editor::viewport_controller::Tasks| {
            let taken = |c: &std::sync::Arc<
                crate::editor::viewport_controller::DrawingTaskContainer,
            >| { c.task_request.0.lock().unwrap().take().is_some() };
            (taken(&slot.ortho_task), taken(&slot.volume_task))
        };

        controller.set_manual_pixel_sizes(100.0, 100.0, 300.0);
        assert_eq!(pending(&vc.drawing_tasks), (false, false), "both off");

        vc.set_ortho(true);
        vc.set_volume_view(Some((Default::default(), false)));
        pending(&vc.drawing_tasks);
        controller.set_manual_pixel_sizes(100.0, 100.0, 500.0);
        assert_eq!(pending(&vc.drawing_tasks), (true, true), "both on");

        controller.reset_manual_pixel_sizes();
        assert_eq!(pending(&vc.drawing_tasks), (true, true), "reset, too");
    }

    #[test]
    fn reset_manual_pixel_sizes_clears_a_previously_set_override() {
        let (ui_state, controller) = make_controller();
        controller.set_manual_pixel_sizes(9.0, 9.0, 9.0);

        controller.reset_manual_pixel_sizes();

        // No image is loaded in this fixture project, so with the override
        // cleared `get_pixel_sizes` falls back to its hardcoded default.
        let project = ui_state.get_project();
        let sizes = project.get_pixel_sizes();
        assert_eq!(sizes.x, 1.0);
        assert_eq!(sizes.y, 1.0);
        assert_eq!(sizes.z, None);
    }

    // -- sync_image_meta_to_slint --------------------------------------------------

    #[test]
    fn sync_image_meta_to_slint_without_a_current_image_returns_ok() {
        let (_, controller) = make_controller();

        assert!(controller.sync_image_meta_to_slint().is_ok());
    }

    #[test]
    fn sync_image_meta_to_slint_with_a_missing_image_file_returns_an_error() {
        let ui_state = crate::editor::test_support::test_ui_state_with_project(
            crate::editor::test_support::project_with_one_image(),
        );
        let viewport_controller = Arc::new(ViewportController::new(
            slint::Weak::default(),
            ui_state.clone(),
            Arc::new(crate::editor::viewport_cache::ViewportCache::new(
                ui_state.clone(),
            )),
        ));
        let controller =
            ImageMetaController::new(slint::Weak::default(), ui_state, viewport_controller);

        // `project_with_one_image()`'s "img.tif" doesn't exist on disk -
        // `get_image_meta` must surface that as an `Err`, not panic.
        assert!(controller.sync_image_meta_to_slint().is_err());
    }

    // -- with a window (UI updates applied via the test UI queue) ------------

    use crate::editor::test_support::{
        project_with_fixture_image, test_ui_state_with_project, test_ui_window,
    };
    use crate::helper::ui_thread::drain_ui_queue;

    fn with_window(
        project: evanalyzer_app::project::ProjectWithRuntime,
    ) -> (AppWindow, Arc<UiState>, Arc<ImageMetaController>) {
        let ui = test_ui_window();
        let ui_state = test_ui_state_with_project(project);
        let viewport_controller = Arc::new(ViewportController::new(
            ui.as_weak(),
            ui_state.clone(),
            Arc::new(crate::editor::viewport_cache::ViewportCache::new(
                ui_state.clone(),
            )),
        ));
        let controller = Arc::new(ImageMetaController::new(
            ui.as_weak(),
            ui_state.clone(),
            viewport_controller,
        ));
        controller.attach_callbacks();
        (ui, ui_state, controller)
    }

    /// Whether the project has chosen its series - an image with several
    /// asks once while not.
    #[test]
    fn the_ui_knows_whether_the_series_was_chosen() {
        let (ui, ui_state, controller) = with_window(project_with_fixture_image());
        ui_state.get_project_write().images.settings.selected_series = None;
        controller.sync_image_meta_to_slint().unwrap();
        drain_ui_queue();
        assert!(!ui.global::<ImageMetaData>().get_series_chosen());

        ui_state.get_project_write().set_active_series(&0);
        controller.sync_image_meta_to_slint().unwrap();
        drain_ui_queue();
        assert!(ui.global::<ImageMetaData>().get_series_chosen());
    }

    #[test]
    fn sync_image_meta_shows_the_real_images_dimensions_and_channels() {
        let (ui, ui_state, controller) = with_window(project_with_fixture_image());
        let meta = ui_state
            .get_image_meta(&crate::editor::test_support::fixture_image_path())
            .unwrap();
        let series = meta.series.get(&0).unwrap();

        controller.sync_image_meta_to_slint().unwrap();
        drain_ui_queue();

        let meta_ui = ui.global::<ImageMetaData>();
        assert_eq!(meta_ui.get_image_name(), meta.name.as_str());
        assert_eq!(
            meta_ui.get_dimensions_str(),
            format!(
                "{}x{}x{}",
                series.nr_c_stacks, series.nr_z_stacks, series.nr_t_stacks
            )
            .as_str()
        );
        assert_eq!(meta_ui.get_nr_series(), meta.series.len() as i32);
        assert_eq!(meta_ui.get_series_list().row_count(), meta.series.len());
        assert!(meta_ui.get_size().ends_with(" px"));
        // "16 bit", or "16 bit · 12 used".
        assert!(meta_ui.get_pixel_type().contains(" bit"));
        // The fixture project overrides pixel sizes with 0.5 x 0.5 x 1.
        assert_eq!(meta_ui.get_pixel_size_x(), 0.5);
        assert_eq!(meta_ui.get_pixel_size_str(), "0.5x0.5x1.0 nm/px");

        let channels = ui.global::<ChannelState>().get_channels();
        assert_eq!(channels.row_count(), series.channels.len());
        // The fixture is a 3-channel fluorescence image, not RGB.
        assert_eq!(series.nr_c_stacks, 3);
        assert!(!meta_ui.get_is_rgb());
        assert_eq!(
            ui.global::<ChannelState>().get_intensity_projection(),
            IntensityProjection::SingleStack
        );
    }

    #[test]
    fn sync_image_meta_shows_every_z_projection_mode() {
        use evanalyzer_cfg::settings::images_settings::ZStackSettings;
        for (handling, shown) in [
            (ZStackHandling::AllStacks, IntensityProjection::AllStacks),
            (ZStackHandling::MaxIntensity, IntensityProjection::Max),
            (ZStackHandling::MinIntensity, IntensityProjection::Min),
            (ZStackHandling::AvgIntensity, IntensityProjection::Avg),
            (ZStackHandling::SumIntensity, IntensityProjection::Sum),
            (ZStackHandling::TakeTheMiddle, IntensityProjection::Middle),
        ] {
            let mut project = project_with_fixture_image();
            project.settings.images.settings.z_stack = Some(ZStackSettings {
                z_projection: handling,
                ..Default::default()
            });
            let (ui, _ui_state, controller) = with_window(project);
            controller.sync_image_meta_to_slint().unwrap();
            drain_ui_queue();
            assert_eq!(
                ui.global::<ChannelState>().get_intensity_projection(),
                shown
            );
        }
    }

    #[test]
    fn the_grayscale_switch_shows_one_white_channel_and_back_in_colour() {
        // The project knows the file's real channels, as after adding it.
        use evanalyzer_app::backend::Backend;
        let path = crate::editor::test_support::fixture_image_path();
        let meta = evanalyzer_app::backend::local::LocalBackend::default()
            .read_image_meta(&path)
            .unwrap();
        let mut project = evanalyzer_app::project::ProjectWithRuntime::default();
        project.images.root = Some(path.parent().unwrap().to_path_buf());
        project.add_image_to_list(
            std::path::Path::new(path.file_name().unwrap()),
            &path,
            &meta,
        );
        project.set_current_image_path(&path);
        let (ui, ui_state, controller) = with_window(project);
        controller.sync_image_meta_to_slint().unwrap();
        drain_ui_queue();
        let channels = || {
            let model = ui.global::<ChannelState>().get_channels();
            (0..model.row_count())
                .filter_map(|row| model.row_data(row))
                .collect::<Vec<_>>()
        };
        assert!(channels().len() > 1, "the fixture has several channels");
        let state = || ui.global::<ChannelState>();
        assert_eq!(
            state().get_active_count() as usize,
            channels().iter().filter(|c| c.active).count(),
            "the counter shows the visible channels"
        );
        let colors = || channels().iter().map(|c| c.color).collect::<Vec<_>>();
        let colored = colors();

        ui.global::<ChannelState>().invoke_grayscale_toggled(true);
        drain_ui_queue();
        assert!(ui.global::<ChannelState>().get_grayscale());
        // The switches keep their channel colours
        assert_eq!(colors(), colored);
        assert_eq!(channels().iter().filter(|c| c.active).count(), 1);
        assert_eq!(state().get_active_count(), 1);
        assert!(ui_state.get_project().images.settings.grayscale);
        assert!(ui_state.is_dirty());

        ui.global::<ChannelState>().invoke_grayscale_toggled(false);
        drain_ui_queue();
        assert!(!ui.global::<ChannelState>().get_grayscale());
        assert_eq!(colors(), colored, "colours again");
    }

    #[test]
    fn a_selected_series_the_image_lacks_shows_its_first_series() {
        let mut project = project_with_fixture_image();
        project.images.settings.selected_series = Some(99);
        let (ui, _ui_state, controller) = with_window(project);
        ui.global::<ImageMetaData>()
            .set_image_name("the last image".into());
        controller.sync_image_meta_to_slint().unwrap();
        drain_ui_queue();
        // This image, not the last one's info.
        assert_ne!(
            ui.global::<ImageMetaData>().get_image_name(),
            "the last image"
        );
        assert!(ui.global::<ChannelState>().get_channels().row_count() > 0);
    }

    /// A pixel size field shows the reset value also after the user typed
    /// into it.
    #[test]
    fn the_pixel_size_field_follows_a_reset_after_typing() {
        use i_slint_backend_testing::ElementHandle;
        let (ui, _ui_state, _controller) = with_window(project_with_fixture_image());
        ui.window().set_size(slint::LogicalSize::new(1500.0, 900.0));
        ui.global::<crate::LayoutState>()
            .set_mode(crate::WorkspaceMode::Images);
        // Image info starts folded to its head.
        ui.global::<crate::LayoutState>()
            .set_image_info_folded(false);
        let meta_ui = ui.global::<ImageMetaData>();
        let field = || {
            ElementHandle::find_by_accessible_label(&ui, "Pixel size X in nm")
                .next()
                .expect("the pixel size field")
        };
        // `changed` handlers run between frames - as after each step here.
        let frame = slint::platform::update_timers_and_animations;
        frame();
        // Calibration starts folded: open it.
        ElementHandle::find_by_accessible_label(&ui, "Calibration")
            .next()
            .expect("the Calibration part")
            .invoke_accessible_default_action();
        frame();
        field().set_accessible_value("7");
        assert_eq!(field().accessible_value().unwrap(), "7");
        meta_ui.invoke_pixel_size_changed(7.0, 3.0, 4.0);
        drain_ui_queue();
        frame();
        meta_ui.invoke_reset_pixel_sizes();
        drain_ui_queue();
        frame();

        // The image's own size (0.5), not what was typed.
        assert_eq!(meta_ui.get_pixel_size_x(), 0.5);
        assert_eq!(field().accessible_value().unwrap(), "0.5");
    }

    #[test]
    fn pixel_size_callbacks_override_and_reset_the_shown_sizes() {
        let (ui, ui_state, _controller) = with_window(project_with_fixture_image());
        let meta_ui = ui.global::<ImageMetaData>();

        meta_ui.invoke_pixel_size_changed(2.0, 3.0, 4.0);
        drain_ui_queue();
        assert_eq!(meta_ui.get_pixel_size_x(), 2.0);
        assert_eq!(meta_ui.get_pixel_size_z(), 4.0);
        assert_eq!(meta_ui.get_pixel_size_str(), "2.0x3.0x4 nm/px");
        assert_eq!(ui_state.get_project().get_pixel_sizes().y, 3.0);

        meta_ui.invoke_reset_pixel_sizes();
        drain_ui_queue();
        // Back to the image's own series settings (0.5 x 0.5 x 1).
        assert_eq!(meta_ui.get_pixel_size_x(), 0.5);
        assert_eq!(ui_state.get_project().get_pixel_sizes().x, 0.5);
    }

    // -- channel colour chooser ------------------------------------------------

    #[test]
    fn the_chooser_offers_one_coloured_tile_per_wavelength() {
        let (ui, _ui_state, _controller) = with_window(project_with_fixture_image());
        let options = ui.global::<ImageMetaData>().get_wavelength_options();
        assert_eq!(options.row_count(), WAVELENGTH_OPTIONS.len());
        let green = options.iter().find(|o| o.nm == 532.0).unwrap();
        assert_eq!(green.color, slint::Color::from_rgb_u8(0, 255, 0));
    }

    fn channel_row(ui: &AppWindow, idx: i32) -> ChannelInfo {
        ui.global::<ChannelState>()
            .get_channels()
            .iter()
            .find(|c| c.idx == idx)
            .unwrap()
    }

    #[test]
    fn choosing_a_channel_wavelength_overrides_it_and_reset_restores_it() {
        let project = crate::editor::test_support::project_with_image_file(
            crate::editor::test_support::grayscale_image_path(),
        );
        let (ui, ui_state, controller) = with_window(project);
        controller.sync_image_meta_to_slint().unwrap();
        drain_ui_queue();
        // The project's own value for channel 0 (from the image entry).
        let row = channel_row(&ui, 0);
        assert_eq!(row.emission_wave_length, 488.0);
        assert!(!row.wavelength_overridden);

        ui.global::<ImageMetaData>()
            .invoke_emission_wave_length_changed(0, 532.0);
        drain_ui_queue();
        let row = channel_row(&ui, 0);
        assert_eq!(row.emission_wave_length, 532.0);
        assert!(row.wavelength_overridden);
        assert_eq!(row.color, slint::Color::from_rgb_u8(0, 255, 0));
        assert_eq!(ui_state.get_project().get_emission_wave_length(0), 532.0);
        assert!(ui_state.is_dirty(), "saved with the project");

        ui.global::<ImageMetaData>()
            .invoke_reset_emission_wave_length(0);
        drain_ui_queue();
        let row = channel_row(&ui, 0);
        assert_eq!(row.emission_wave_length, 488.0);
        assert!(!row.wavelength_overridden);
    }

    /// Waits for the background read of the format metadata to finish (its
    /// result goes to the controller; the shown rows are its UI update).
    fn wait_for_format_meta(controller: &ImageMetaController) -> Vec<(String, String)> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            let pairs = controller.format_meta.lock().unwrap().clone();
            if !pairs.is_empty() || std::time::Instant::now() > deadline {
                return pairs;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn the_format_metadata_is_read_in_the_background_and_filtered_by_the_search() {
        let (ui, _ui_state, controller) = with_window(project_with_fixture_image());
        let meta = ui.global::<ImageMetaData>();
        meta.set_format_meta_error("old".into());
        meta.invoke_format_meta_requested();
        drain_ui_queue();
        // Loading: the last error and rows are gone.
        assert!(meta.get_format_meta_loading());
        assert_eq!(meta.get_format_meta_error(), "");

        let pairs = wait_for_format_meta(&controller);
        assert!(!pairs.is_empty(), "the OME-TIFF has format metadata");

        // An empty search shows every pair.
        meta.invoke_format_meta_query_changed("".into());
        assert_eq!(meta.get_format_meta().row_count(), pairs.len());
        let first = meta.get_format_meta().row_data(0).unwrap();
        assert_eq!(
            (first.key.as_str(), first.value.as_str()),
            (pairs[0].0.as_str(), pairs[0].1.as_str())
        );

        // The search matches keys and values, case ignored.
        let key = pairs[0].0.to_uppercase();
        meta.invoke_format_meta_query_changed(format!("  {key} ").into());
        let shown = meta.get_format_meta();
        assert!(shown.row_count() >= 1);
        let wanted = pairs[0].0.to_lowercase();
        for row in shown.iter() {
            assert!(
                row.key.to_lowercase().contains(&wanted)
                    || row.value.to_lowercase().contains(&wanted),
                "{} = {}",
                row.key,
                row.value
            );
        }
        meta.invoke_format_meta_query_changed("no such key or value 🙃".into());
        assert_eq!(meta.get_format_meta().row_count(), 0);
    }

    #[test]
    fn without_an_open_image_the_format_metadata_is_empty() {
        let (ui, _ui_state, controller) = with_window(Default::default());
        let meta = ui.global::<ImageMetaData>();
        meta.invoke_format_meta_requested();
        drain_ui_queue();
        assert!(meta.get_format_meta_loading());
        // The read fails at once: nothing kept.
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(controller.format_meta.lock().unwrap().is_empty());
        meta.invoke_format_meta_query_changed("".into());
        assert_eq!(meta.get_format_meta().row_count(), 0);
    }

    #[test]
    fn linking_the_rgb_ranges_is_kept_for_the_project() {
        let (ui, ui_state, _controller) = with_window(project_with_fixture_image());
        ui.global::<ChannelState>().invoke_rgb_linked_toggled(false);
        assert!(ui_state.get_project().images.settings.rgb_unlinked);
        assert!(ui_state.is_dirty());
        ui.global::<ChannelState>().invoke_rgb_linked_toggled(true);
        assert!(!ui_state.get_project().images.settings.rgb_unlinked);
    }

    #[test]
    fn channels_without_a_wavelength_get_one_only_when_the_setting_is_on() {
        let path = crate::editor::test_support::fixture_image_path();
        let (_ui, ui_state, controller) = with_window(project_with_fixture_image());
        let meta = ui_state.get_image_meta(&path).unwrap();
        let file_nm: Vec<(i32, f32)> = meta.series[&0]
            .channels
            .iter()
            .map(|(id, c)| (*id, c.emission_wave_length))
            .collect();
        // Every channel as if the file gave it no wavelength and the
        // project chose none.
        ui_state
            .get_project_write()
            .images
            .settings
            .channels
            .clear();
        let before = ui_state.get_project().images.settings.channels.clone();

        // Off (the default): nothing changes.
        assert!(
            !controller
                .viewport_controller
                .memory_settings()
                .color_channels_without_wavelength
        );
        controller.assign_missing_wavelengths();
        assert_eq!(
            format!("{:?}", ui_state.get_project().images.settings.channels),
            format!("{before:?}")
        );

        let mut settings = controller.viewport_controller.memory_settings();
        settings.color_channels_without_wavelength = true;
        controller.viewport_controller.set_memory_settings(settings);
        controller.assign_missing_wavelengths();
        let project = ui_state.get_project();
        for (id, nm) in &file_nm {
            let chosen = project
                .images
                .settings
                .channels
                .get(id)
                .and_then(|c| c.emission_wave_length);
            if *nm <= 1.0 && file_nm.len() > 1 {
                assert!(chosen.is_some_and(|c| c > 1.0), "channel {id}: {chosen:?}");
            } else {
                assert!(chosen.is_none(), "channel {id} has its own: {chosen:?}");
            }
        }
    }

    #[test]
    fn missing_wavelengths_are_not_assigned_without_an_open_image() {
        let (_ui, ui_state, controller) = with_window(Default::default());
        let mut settings = controller.viewport_controller.memory_settings();
        settings.color_channels_without_wavelength = true;
        controller.viewport_controller.set_memory_settings(settings);
        controller.assign_missing_wavelengths();
        assert!(!ui_state.is_dirty());
        // An image that can't be read: nothing either.
        let (_ui, ui_state, controller) =
            with_window(crate::editor::test_support::project_with_one_image());
        let mut settings = controller.viewport_controller.memory_settings();
        settings.color_channels_without_wavelength = true;
        controller.viewport_controller.set_memory_settings(settings);
        controller.assign_missing_wavelengths();
        assert!(!ui_state.is_dirty());
    }

    #[test]
    fn file_values_read_as_short_texts() {
        assert_eq!(pixel_type_text(16, None), "16 bit");
        assert_eq!(pixel_type_text(16, Some(12)), "16 bit · 12 used");
        assert_eq!(pixel_type_text(16, Some(16)), "16 bit");
        assert_eq!(pixel_type_text(16, Some(0)), "16 bit");

        assert_eq!(
            acquired_text(" 2022-12-15T14:32:07.123Z "),
            "2022-12-15 14:32"
        );
        assert_eq!(acquired_text("2022-12-15"), "2022-12-15");

        assert_eq!(stage_text([None, None, None]), "");
        assert_eq!(
            stage_text([Some(1500.0), None, Some(-300.0)]),
            "x 1.5 · z -0.3 µm"
        );
        assert_eq!(
            stage_text([Some(110_900_000.0), Some(108_530_000.0), None]),
            "x 110.9 · y 108.53 mm"
        );
        assert_eq!(trim_number(2.0, 2), "2");
        assert_eq!(trim_number(0.80, 2), "0.8");
        assert_eq!(trim_number(20.0, 0), "20");
        assert_eq!(format_seconds(1.25), "1.25");
    }

    #[test]
    fn a_pyramids_levels_read_as_their_count_and_factors() {
        use evanalyzer_app::images::{ImageInfo, PyramidInfo};
        let level = |width| PyramidInfo {
            width,
            ..Default::default()
        };
        let mut info = ImageInfo::default();
        info.resolutions.insert(0, level(4096));
        assert_eq!(levels_text(&info), "");
        info.resolutions.insert(1, level(2048));
        info.resolutions.insert(2, level(1024));
        info.resolutions.insert(3, level(512));
        assert_eq!(levels_text(&info), "4 · 1, 2, 4, 8×");
    }

    #[test]
    fn a_channels_acquisition_values_are_shown_with_units() {
        use evanalyzer_app::images::{DeviceInfo, FileChannel};
        let mut c = FileChannel {
            fluor: " DAPI ".into(),
            contrast_method: "Fluorescence".into(),
            excitation_wave_length: 405.0,
            exposure_s: Some(0.25),
            detector_gain: Some(1.5),
            detector_offset: Some(10.0),
            binning: Some((2, 2)),
            pinhole_nm: Some(52_500.0),
            zoom: Some(1.5),
            detector: DeviceInfo {
                model: "Orca".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let acq = channel_acq(&c);
        assert_eq!(acq.fluor, "DAPI");
        assert_eq!(acq.contrast, "Fluorescence");
        assert_eq!(acq.excitation, "405 nm");
        assert_eq!(acq.exposure, "250 ms");
        assert_eq!(acq.gain, "1.5 · offset 10");
        assert_eq!(acq.binning, "2 × 2");
        assert_eq!(acq.pinhole, "52.5 µm");
        assert_eq!(acq.zoom, "1.5×");
        assert_eq!(acq.detector, "Orca");

        c.exposure_s = Some(2.5);
        c.detector_offset = None;
        c.excitation_wave_length = 0.0;
        let acq = channel_acq(&c);
        assert_eq!((acq.exposure.as_str(), acq.gain.as_str()), ("2.5 s", "1.5"));
        assert_eq!(acq.excitation, "");
        c.detector_gain = None;
        c.detector_offset = Some(3.0);
        assert_eq!(channel_acq(&c).gain, "offset 3");
        let none = channel_acq(&FileChannel::default());
        assert!(none.gain.is_empty() && none.exposure.is_empty() && none.binning.is_empty());
    }
}
