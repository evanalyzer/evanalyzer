//! # desktop_gpu
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Linux laptops with two graphics cards: the window is drawn by the one the
//! monitors are connected to, and a sleeping NVIDIA card stays asleep.
//!
//! Creating a Vulkan instance loads every installed driver, and NVIDIA's
//! powers its card up for that: 2-3 s before the window appears, although
//! the other card could draw it (measured 2026-12-13: 2.2 s with, 0.05 s
//! without the NVIDIA driver). Choosing a card through wgpu comes too late,
//! so the Vulkan loader is told to leave that driver out
//! ([`skip_sleeping_nvidia`]) until the first frame ([`allow_all_drivers`]):
//! AI models find and use the card as before.
//!
//! If nothing but the CPU can draw without it, the app starts over with all
//! drivers ([`restart_with_all_drivers`]).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// The Vulkan loader's own variable: driver manifests to leave out, e.g.
/// `nvidia_icd.json`. Loaders older than 1.3.234 ignore it - then all
/// drivers are loaded, as without this module.
const DISABLE: &str = "VK_LOADER_DRIVERS_DISABLE";
const NVIDIA_DRIVER: &str = "*nvidia*";
const NVIDIA_VENDOR: &str = "0x10de";

/// Set by a user who picks the driver or card on their own (`prime-run` sets
/// `__NV_PRIME_RENDER_OFFLOAD`): nothing is changed then.
const CHOSEN_BY_USER: [&str; 8] = [
    DISABLE,
    "VK_LOADER_DRIVERS_SELECT",
    "VK_DRIVER_FILES",
    "VK_ICD_FILENAMES",
    "WGPU_ADAPTER_NAME",
    "WGPU_POWER_PREF",
    "__NV_PRIME_RENDER_OFFLOAD",
    "DRI_PRIME",
];

/// The NVIDIA driver is left out right now.
static SKIPPING: AtomicBool = AtomicBool::new(false);

/// Leaves the NVIDIA Vulkan driver out if another card has all the monitors.
/// Called before the window exists.
pub(super) fn skip_sleeping_nvidia() {
    if CHOSEN_BY_USER
        .iter()
        .any(|name| std::env::var_os(name).is_some())
        || !only_others_have_monitors(Path::new("/sys/class/drm"))
    {
        return;
    }
    log::debug!("No monitor on the NVIDIA card: drawing without its driver");
    // SAFETY: as for `SLINT_SCALE_FACTOR` - on the main thread before the
    // window, its drivers and their threads exist.
    unsafe { std::env::set_var(DISABLE, NVIDIA_DRIVER) };
    SKIPPING.store(true, Ordering::Relaxed);
}

/// The window has its graphics card: every driver may be loaded again.
pub(super) fn allow_all_drivers() {
    if SKIPPING.swap(false, Ordering::Relaxed) {
        // SAFETY: Rust's own environment access is locked, and removing a
        // variable only moves pointers within glibc's list: a driver thread
        // reading at the same moment sees old or new entries, never freed ones.
        unsafe { std::env::remove_var(DISABLE) };
    }
}

/// Starts the app over with every driver if the NVIDIA one was left out and
/// nothing else can draw (`why`): no Vulkan driver for the other card, or a
/// remote screen it can't show a window on. Slint can't change its renderer
/// any more at this point. Does nothing otherwise, and after the first frame.
pub(super) fn restart_with_all_drivers(why: &str) {
    if !SKIPPING.swap(false, Ordering::Relaxed) {
        return;
    }
    log::info!("Starting again with all graphics drivers: {why}");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let Ok(program) = std::env::current_exe() else {
            return;
        };
        // Set but empty: leaves nothing out, and counts as chosen, so the
        // new process doesn't end up here again.
        let error = std::process::Command::new(program)
            .args(std::env::args_os().skip(1))
            .env(DISABLE, "")
            .exec();
        log::warn!("Could not start again: {error}");
    }
}

/// Whether there is an NVIDIA card without a connected monitor next to
/// another card with one. `drm` is `/sys/class/drm`: the cards (`card0`) and
/// their connectors (`card0-DP-1`). Reading it wakes no card.
fn only_others_have_monitors(drm: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(drm) else {
        return false;
    };
    let read = |path: std::path::PathBuf| std::fs::read_to_string(path).unwrap_or_default();
    let is_nvidia = |card: &str| read(drm.join(card).join("device/vendor")).trim() == NVIDIA_VENDOR;
    let (mut idle_nvidia, mut other_monitor) = (false, false);
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| name.starts_with("card")) else {
            continue;
        };
        match name.split_once('-') {
            None => idle_nvidia |= is_nvidia(name),
            Some((card, _)) if read(entry.path().join("status")).trim() == "connected" => {
                if is_nvidia(card) {
                    return false;
                }
                other_monitor = true;
            }
            Some(_) => {}
        }
    }
    idle_nvidia && other_monitor
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTEL: &str = "0x8086";

    /// Cards with their vendor, connectors with their status.
    fn skips(cards: &[(&str, &str)], connectors: &[(&str, &str)]) -> bool {
        let drm = tempfile::tempdir().unwrap();
        for (card, vendor) in cards {
            let device = drm.path().join(card).join("device");
            std::fs::create_dir_all(&device).unwrap();
            std::fs::write(device.join("vendor"), format!("{vendor}\n")).unwrap();
        }
        for (connector, status) in connectors {
            let connector = drm.path().join(connector);
            std::fs::create_dir_all(&connector).unwrap();
            std::fs::write(connector.join("status"), format!("{status}\n")).unwrap();
        }
        only_others_have_monitors(drm.path())
    }

    #[test]
    fn an_nvidia_card_without_monitor_is_left_out() {
        let cards = [("card0", NVIDIA_VENDOR), ("card1", INTEL)];
        assert!(skips(&cards, &[("card1-eDP-1", "connected")]));
        assert!(skips(
            &cards,
            &[
                ("card0-HDMI-A-1", "disconnected"),
                ("card1-eDP-1", "connected")
            ]
        ));
    }

    #[test]
    fn an_nvidia_card_with_a_monitor_is_used() {
        let cards = [("card0", NVIDIA_VENDOR), ("card1", INTEL)];
        assert!(!skips(
            &cards,
            &[
                ("card0-HDMI-A-1", "connected"),
                ("card1-eDP-1", "connected")
            ]
        ));
    }

    #[test]
    fn nothing_changes_without_a_second_card_or_monitor() {
        let connected = [("card0-DP-1", "connected")];
        assert!(!skips(&[("card0", NVIDIA_VENDOR)], &connected));
        assert!(!skips(&[("card0", INTEL)], &connected));
        assert!(!skips(&[("card0", NVIDIA_VENDOR), ("card1", INTEL)], &[]));
        assert!(!only_others_have_monitors(Path::new("/does/not/exist")));
    }
}
