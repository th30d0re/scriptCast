//! Renders README screenshots from a real episode. Not part of the normal run:
//!
//!   SCRIPTCAST_README_EPISODE=/path/to/episode SCRIPTCAST_README_OUT=/tmp/out \
//!     cargo test --test readme_capture -- --ignored --nocapture
use std::ffi::OsString;
use std::path::PathBuf;

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use scriptcast_ui::Browser;

const SIZE: eframe::egui::Vec2 = eframe::egui::vec2(1728.0, 1080.0);

struct Slot {
    fonts: bool,
    app: Option<Browser>,
}

fn capture(name: &str, args: &[&str], settle_ms: u64) {
    let episode = std::env::var("SCRIPTCAST_README_EPISODE").expect("SCRIPTCAST_README_EPISODE");
    let out = PathBuf::from(std::env::var("SCRIPTCAST_README_OUT").expect("SCRIPTCAST_README_OUT"));
    std::fs::create_dir_all(&out).unwrap();
    let mut argv = vec![OsString::from(episode)];
    argv.extend(args.iter().map(OsString::from));
    let mut harness = Harness::builder()
        .with_size(SIZE)
        .with_pixels_per_point(1.0)
        .wgpu()
        .build_ui_state(
            move |ui, slot: &mut Slot| {
                if !slot.fonts {
                    scriptcast_ui::theme::apply(ui.ctx());
                    slot.fonts = true;
                    return;
                }
                if slot.app.is_none() {
                    slot.app = Some(Browser::for_harness(ui.ctx(), argv.clone()));
                }
                slot.app.as_mut().unwrap().harness_frame(ui);
            },
            Slot { fonts: false, app: None },
        );
    for _ in 0..6 {
        std::thread::sleep(std::time::Duration::from_millis(settle_ms));
        harness.run_steps(4);
    }
    // The script text comes from a CLI call on a worker.
    for _ in 0..120 {
        if harness.query_by_label_contains("Loading script").is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        harness.run_steps(2);
    }
    harness.run_steps(6);
    let image = harness.render().expect("render");
    image.save(out.join(format!("{name}.png"))).unwrap();
}

#[test]
#[ignore]
fn transcript() {
    capture("transcript", &["--select", "144"], 4000);
}

#[test]
#[ignore]
fn notes() {
    capture("notes", &["--select", "144", "--inspector", "notes"], 4000);
}

fn harness_for(args: &[&str]) -> Harness<'static, Slot> {
    let episode = std::env::var("SCRIPTCAST_README_EPISODE").expect("SCRIPTCAST_README_EPISODE");
    let mut argv = vec![OsString::from(episode)];
    argv.extend(args.iter().map(OsString::from));
    let mut harness = Harness::builder()
        .with_size(SIZE)
        .with_pixels_per_point(1.0)
        .wgpu()
        .build_ui_state(
            move |ui, slot: &mut Slot| {
                if !slot.fonts {
                    scriptcast_ui::theme::apply(ui.ctx());
                    slot.fonts = true;
                    return;
                }
                if slot.app.is_none() {
                    slot.app = Some(Browser::for_harness(ui.ctx(), argv.clone()));
                }
                slot.app.as_mut().unwrap().harness_frame(ui);
            },
            Slot { fonts: false, app: None },
        );
    for _ in 0..6 {
        std::thread::sleep(std::time::Duration::from_millis(4000));
        harness.run_steps(4);
    }
    for _ in 0..120 {
        if harness.query_by_label_contains("Loading script").is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        harness.run_steps(2);
    }
    harness.run_steps(6);
    harness
}

/// A frame sequence for the README tour video.
#[test]
#[ignore]
fn tour_frames() {
    let out = PathBuf::from(std::env::var("SCRIPTCAST_README_OUT").expect("SCRIPTCAST_README_OUT"))
        .join("tour");
    std::fs::create_dir_all(&out).unwrap();
    let mut harness = harness_for(&["--select", "240"]);
    let mut n = 0;
    let mut frame = |harness: &mut Harness<'static, Slot>, hold: usize| {
        harness.run_steps(6);
        let image = harness.render().expect("render");
        for _ in 0..hold {
            image.save(out.join(format!("{n:04}.png"))).unwrap();
            n += 1;
        }
    };
    frame(&mut harness, 3);
    for _ in 0..4 {
        harness.key_press(eframe::egui::Key::ArrowDown);
        frame(&mut harness, 2);
    }
    for tab in ["Notes", "Verify", "Jobs", "Transcript"] {
        let found: Vec<_> = harness.get_all_by_label_contains(tab).collect();
        eprintln!("tab {tab}: {} matches", found.len());
        harness.get_all_by_label_contains(tab).next().unwrap().click();
        frame(&mut harness, 4);
    }
}
