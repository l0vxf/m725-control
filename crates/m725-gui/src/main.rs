//! `m725-gui` — native configuration GUI for the Redragon M725-LIT (wired or
//! 2.4 GHz receiver).
//!
//! Real runs use [`HidSource`], which auto-selects the wired config collection
//! when present, otherwise the 2.4 GHz receiver config collection. Developer
//! runs can set `M725_GUI_DEMO=1` (in-memory baseline mouse, stale key-map
//! read-back) or `M725_GUI_DEMO=missing` (disconnected state). Never installs
//! anything or talks to firmware/bootloader commands.

// Release builds are a windowed application: no console window opens behind
// the GUI. Debug builds keep the console for development logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::sync::mpsc;

use m725_cli::Backup;
use m725_gui::app::App;
use m725_gui::backup_store::backups_dir;
use m725_gui::demo::DemoSource;
use m725_gui::icons;
use m725_gui::profile_store::profiles_dir;
use m725_gui::worker::{spawn_worker, HidSource, SessionSource};
use m725_protocol::{PollingRate, SettingsBlock};

fn main() -> eframe::Result {
    if env::var_os("M725_GUI_SEED_DEMO_BACKUPS").is_some() {
        seed_demo_backups();
    }

    match env::var("M725_GUI_DEMO").unwrap_or_default().as_str() {
        "missing" => run(DemoSource::missing()),
        "" | "0" => run(HidSource),
        _ => run(DemoSource::new()),
    }
}

fn run<S: SessionSource + Send + 'static>(source: S) -> eframe::Result {
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (evt_tx, evt_rx) = mpsc::channel();
    let worker = spawn_worker(source, cmd_rx, evt_tx);

    let mut size = env::var("M725_GUI_SIZE")
        .ok()
        .and_then(parse_size)
        .unwrap_or([1120.0, 780.0]);
    // Developer-only capture hook: emulate display scaling by growing the
    // physical window while App::new applies the matching egui zoom factor.
    // Unset (1.0) in normal runs.
    let capture_scale = env::var("M725_GUI_SCALE")
        .ok()
        .and_then(|v| parse_scale(&v))
        .unwrap_or(1.0);
    size[0] *= capture_scale;
    size[1] *= capture_scale;
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("M725 Control")
        .with_app_id("m725-control")
        .with_inner_size(size)
        .with_min_inner_size([960.0, 640.0]);
    if let Some(icon) = icons::mark_icon_data() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "M725 Control",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, cmd_tx, evt_rx, worker)))),
    )
}

/// `WIDTHxHEIGHT` for the developer window-size override.
fn parse_size(value: String) -> Option<[f32; 2]> {
    let (w, h) = value.split_once(['x', 'X'])?;
    let w: f32 = w.trim().parse().ok()?;
    let h: f32 = h.trim().parse().ok()?;
    if (640.0..=3840.0).contains(&w) && (480.0..=2160.0).contains(&h) {
        Some([w, h])
    } else {
        None
    }
}

/// `SCALE` for the developer display-scaling capture override.
fn parse_scale(value: &str) -> Option<f32> {
    let scale: f32 = value.trim().parse().ok()?;
    (0.5..=3.0).contains(&scale).then_some(scale)
}

/// Developer-only fixture for visual checks of the Backups page. Writes into
/// `backups_dir()`; pair it with `M725_GUI_DATA_DIR` so real backups are
/// never touched.
fn seed_demo_backups() {
    let dir = backups_dir();
    let _ = std::fs::create_dir_all(&dir);

    let baseline = Backup::from_text(include_str!(
        "../../../captures/live-backup-2026-12-25.txt"
    ))
    .expect("embedded baseline backup must parse");

    // An "older" snapshot that differs from the current mouse: 1,000 Hz,
    // Dpi1 at 800, and a custom teal LED on Dpi3.
    let mut older = baseline.clone();
    let mut settings: SettingsBlock = older.settings.clone();
    settings.set_polling(PollingRate::Hz1000);
    let _ = settings.set_preset_dpi(0, 800);
    let _ = settings.set_preset_rgb(2, [0, 140, 255]);
    older.settings = settings;

    let _ = std::fs::write(dir.join("backup-20261224-191500Z.txt"), older.to_text());
    let _ = std::fs::write(
        dir.join("pre-apply-20261225-093000Z.txt"),
        baseline.to_text(),
    );
    let _ = std::fs::write(dir.join("notes-not-a-backup.txt"), "not a backup\n");

    // Named local profiles at fixed timestamps: "Gaming" (newest, baseline)
    // and "Work" (older, the same alternative settings as the older backup).
    let pdir = profiles_dir();
    let _ = std::fs::create_dir_all(&pdir);
    let _ = std::fs::write(
        pdir.join("profile-20261224-190000Z.txt"),
        m725_gui::profile_store::profile_text(&older, "Work"),
    );
    let _ = std::fs::write(
        pdir.join("profile-20261225-091500Z.txt"),
        m725_gui::profile_store::profile_text(&baseline, "Gaming"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_override_parses_and_rejects_out_of_range() {
        assert_eq!(parse_size("960x640".into()), Some([960.0, 640.0]));
        assert_eq!(parse_size("1280X900".into()), Some([1280.0, 900.0]));
        assert_eq!(parse_size("100x100".into()), None);
        assert_eq!(parse_size("nope".into()), None);
    }

    #[test]
    fn capture_scale_parses_within_bounds() {
        assert_eq!(parse_scale("1.0"), Some(1.0));
        assert_eq!(parse_scale("1.5"), Some(1.5));
        assert_eq!(parse_scale("0.25"), None);
        assert_eq!(parse_scale("4"), None);
        assert_eq!(parse_scale("nope"), None);
    }
}
