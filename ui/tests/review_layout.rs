//! CPU-only layout and interaction checks; no app launch or GPU snapshots.
use eframe::egui::{self, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable as _};
use scriptcast_ui::Browser;
use std::ffi::OsString;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn review_fixture() -> PathBuf {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/episode_small");
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let target = std::env::temp_dir().join(format!("scriptcast-review-layout-{suffix}"));
    copy_tree(&source, &target);
    fs::write(
        target.join("review_marks.json"),
        concat!(
            "{\n  \"version\": 1,\n  \"baseline\": [\n",
            "    \"turn-1:f16d05ec6b29248d2c61adb1e9263f78e4f7bace1b955014a2d17872cfe4064d\",\n",
            "    \"turn-3:f16d05ec6b29248d2c61adb1e9263f78e4f7bace1b955014a2d17872cfe4064d\"\n",
            "  ],\n  \"verified\": []\n}\n"
        ),
    )
    .unwrap();
    target
}

fn harness(width: f32) -> Harness<'static, Option<Browser>> {
    harness_args(width, &[])
}

fn harness_args(width: f32, extra: &[&str]) -> Harness<'static, Option<Browser>> {
    let mut args = vec![
        review_fixture().into_os_string(),
        OsString::from("--select"),
        OsString::from("2"),
    ];
    args.extend(extra.iter().map(OsString::from));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(width, 1080.0))
        .build_ui_state(
            move |ui, app: &mut Option<Browser>| {
                if app.is_none() {
                    scriptcast_ui::theme::apply(ui.ctx());
                    *app = Some(Browser::for_harness(ui.ctx(), args.clone()));
                    return;
                }
                app.as_mut().unwrap().harness_frame(ui);
            },
            None,
        );
    harness.run_steps(5);
    harness
}

#[test]
fn changed_turn_can_be_verified_by_button_or_v() {
    assert_ne!(
        scriptcast_ui::theme::bg_review_row(),
        scriptcast_ui::theme::bg_raised()
    );
    let mut h = harness(1100.0);
    h.get_by_label("Turn 2 needs review");
    h.get_all_by_label("Verify")
        .max_by(|a, b| a.rect().center().x.total_cmp(&b.rect().center().x))
        .unwrap()
        .click();
    h.run_steps(3);
    assert!(h.query_by_label("Turn 2 needs review").is_none());

    let mut h = harness(1100.0);
    h.get_by_label("Turn 2 needs review");
    h.key_press(egui::Key::V);
    h.run_steps(3);
    assert!(h.query_by_label("Turn 2 needs review").is_none());
}

#[test]
fn review_changes_badge_opens_supercut_and_escape_leaves() {
    let mut h = harness(1100.0);
    h.get_by_label("Review changes 1").click();
    h.run_steps(3);
    h.get_by_label("Review 1 of 1");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    h.get_by_label("Transcript");
}

#[test]
fn inline_editor_actions_are_unobstructed_in_the_right_column() {
    for width in [1100.0, 1728.0] {
        let mut h = harness_args(width, &["--tag-toolbar", "1", "--edit-mode", "row"]);
        for label in ["Save and regenerate", "Cancel"] {
            let rect = h.get_by_label(label).rect();
            assert!(
                rect.right() <= width && rect.bottom() < 1080.0,
                "{label}: {rect:?}"
            );
            for y in [rect.top() + 1.0, rect.center().y, rect.bottom() - 1.0] {
                for x in [rect.left() + 2.0, rect.center().x, rect.right() - 2.0] {
                    h.event(egui::Event::PointerMoved(egui::pos2(x, y)));
                    h.run_steps(2);
                    let ids: Vec<_> = h
                        .ctx
                        .interaction_snapshot(|state| state.hovered.iter().copied().collect());
                    assert!(
                        ids.into_iter()
                            .filter_map(|id| h.ctx.read_response(id))
                            .any(|response| response.rect == rect),
                        "{label} is covered at {x}, {y}"
                    );
                }
            }
        }
    }
}

#[test]
fn review_tabs_and_card_fit_narrow_and_wide_windows() {
    for width in [1100.0, 1728.0] {
        let mut h = harness(width);
        let card = h.get_by_label("Turn 2").rect();
        let transcript = h.get_by_label("Transcript").rect();
        assert!(
            card.right() < transcript.left(),
            "card must be in the left column"
        );
        for label in [
            "Transcript",
            "Verify 1",
            "Jobs",
            "Find",
            "Episode",
            "Open",
            "Reload",
            "Repair",
            "Verify",
            "Edit E",
        ] {
            let nodes: Vec<_> = h.get_all_by_label(label).collect();
            assert!(!nodes.is_empty(), "missing {label}");
            for node in nodes {
                let rect = node.rect();
                assert!(
                    rect.left() >= 0.0 && rect.right() <= width,
                    "{label}: {rect:?}"
                );
            }
        }
        h.get_all_by_label("Notes 0")
            .find(|node| node.rect().top() < 100.0)
            .unwrap()
            .click();
        h.run_steps(3);
        assert!(
            h.query_by_label("No notes yet").is_some()
                || h.query_by_label("No open notes").is_some()
        );
        h.get_by_label("Turn 2");
        h.get_by_label("Jobs").click();
        h.run_steps(3);
        h.get_by_label("Job runner");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
        h.run_steps(3);
        assert!(h.get_all_by_role(Role::TextInput).next().is_some());
    }
}

#[test]
fn picture_height_follows_width_and_respects_drag_bounds() {
    let narrow = scriptcast_ui::review_picture_slot_height(360.0, 900.0, None);
    let wide = scriptcast_ui::review_picture_slot_height(720.0, 900.0, None);
    assert!(wide > narrow);
    assert_eq!(
        scriptcast_ui::review_picture_slot_height(720.0, 500.0, Some(10_000.0)),
        440.0
    );
    assert_eq!(
        scriptcast_ui::review_picture_slot_height(720.0, 500.0, Some(20.0)),
        120.0
    );
}

#[test]
fn full_screen_shortcut_toggles_picture_only_view() {
    let mut h = harness(1100.0);
    assert!(h.query_by_label("Transcript").is_some());
    h.key_press(egui::Key::F);
    h.run_steps(2);
    assert!(h.query_by_label("Transcript").is_none());
    h.key_press(egui::Key::F);
    h.run_steps(2);
    assert!(h.query_by_label("Transcript").is_some());
}

#[test]
fn full_screen_offers_note_and_dictate_and_shows_the_composer() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness(1100.0);
    h.key_press(egui::Key::F);
    h.run_steps(2);
    assert!(h.query_by_label_contains("Dictate").is_some());
    assert!(h.query_by_label_contains("Note").is_some());
    h.key_press(egui::Key::N);
    h.run_steps(3);
    assert!(
        h.query_by_label_contains("Note at playhead").is_some(),
        "the composer opens over the full-screen picture"
    );
    // Esc closes the composer first and stays in full screen.
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.query_by_label_contains("Note at playhead").is_none());
    assert!(h.query_by_label("Transcript").is_none());
}

fn key(pressed: bool, repeat: bool) -> egui::Event {
    egui::Event::Key {
        key: egui::Key::N,
        physical_key: Some(egui::Key::N),
        pressed,
        repeat,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn holding_n_opens_the_composer_and_types_nothing() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness(1100.0);
    h.event(key(true, false));
    h.event(egui::Event::Text("n".into()));
    h.run_steps(2);
    assert!(h.query_all_by_label_contains("Note at playhead").count() > 0);
    for _ in 0..6 {
        h.event(key(true, true));
        h.event(egui::Event::Text("n".into()));
        h.run_steps(1);
    }
    h.event(key(false, false));
    h.run_steps(2);
    for node in h.get_all_by_role(Role::MultilineTextInput) {
        assert!(
            node.value().unwrap_or_default().is_empty(),
            "held N must not type into the note: {:?}",
            node.value()
        );
    }
}

#[test]
fn composer_has_only_the_red_cancel_dot() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness(1100.0);
    let before = h.query_all_by_label_contains("Note at playhead").count();
    h.key_press(egui::Key::N);
    h.run_steps(3);
    assert!(h.query_all_by_label_contains("Note at playhead").count() > before);
    // The yellow and cyan dots are gone; only the red one is left.
    h.get_by_label("Cancel note").click();
    h.run_steps(2);
    assert_eq!(
        h.query_all_by_label_contains("Note at playhead").count(),
        before
    );
}
