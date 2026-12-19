extern crate self as scriptcast_ui;

pub mod agent_send;
pub mod ai_sidebar;
pub mod audio;
pub mod checkpoint;
pub mod cli;
pub mod clip_transcripts;
pub mod daw;
pub mod detached;
pub mod discrepancy;
pub mod episode;
pub mod episode_lock;
pub mod find;
pub mod human_verdicts;
pub mod live_refresh;
pub mod mix;
pub mod new_episode;
pub mod not_heard;
pub mod pair;
pub mod phase_m;
pub mod pipeline;
pub mod progress;
pub mod retime;
pub mod review;
pub mod review_marks;
pub mod router_client;
pub mod runner;
pub mod script;
pub mod stage_view;
pub mod stress_ensemble;
pub mod structure;
pub mod tags;
pub mod theme;
pub mod waveform;
pub mod word_timings;

pub mod project;

include!("app_main.rs");

/// CPU-only geometry hook used by review-layout regression tests.
pub fn review_picture_slot_height(width: f32, body_height: f32, custom: Option<f32>) -> f32 {
    inspector::picture_slot_height(width, body_height, custom)
}
