//! Milestone 10 — Sharp and quick (`04-ENGINE.md` lines 66-78):
//! - Text settles sharp: after 150 ms still, re-encode same frame 3× at 50 ms intervals, stopping on first new frame.
//! - Picture modes:
//!   * `PictureMode::Text` ("Sharp text"): lower fps down to 20, NEVER lower resolution, settles sharp = yes.
//!   * `PictureMode::Motion` ("Smooth motion"): lower resolution scale down to 60%, up to 60 fps, settles sharp = no.
//! - Battery saver: cap at 30 fps.
//! - End-to-end delay stage telemetry (`encode`, `send`, `decode`, `show`, median & p95).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::ipc::{LinkStages, PictureMode};

/// Controls "Text settles sharp" repeat encodes (`04-ENGINE.md` line 68).
#[derive(Debug, Clone)]
pub struct TextSettleController {
    enabled: bool,
    last_new_frame: Option<Instant>,
    last_repeat_at: Option<Instant>,
    repeats_sent: u8,
}

impl TextSettleController {
    pub const IDLE_THRESHOLD: Duration = Duration::from_millis(150);
    pub const REPEAT_INTERVAL: Duration = Duration::from_millis(50);
    pub const MAX_REPEATS: u8 = 3;

    pub fn new(mode: PictureMode) -> Self {
        Self {
            enabled: mode == PictureMode::Text,
            last_new_frame: None,
            last_repeat_at: None,
            repeats_sent: 0,
        }
    }

    pub fn set_mode(&mut self, mode: PictureMode) {
        self.enabled = mode == PictureMode::Text;
        if !self.enabled {
            self.repeats_sent = Self::MAX_REPEATS;
        }
    }

    /// Call whenever the desktop compositor delivers a new distinct frame.
    pub fn on_new_frame(&mut self, now: Instant) {
        self.last_new_frame = Some(now);
        self.last_repeat_at = None;
        self.repeats_sent = 0;
    }

    /// Returns `true` if the encoder should re-encode the last still picture right now.
    pub fn poll_repeat(&mut self, now: Instant) -> bool {
        if !self.enabled || self.repeats_sent >= Self::MAX_REPEATS {
            return false;
        }
        let Some(last_new) = self.last_new_frame else {
            return false;
        };
        if self.repeats_sent == 0 {
            if now.duration_since(last_new) >= Self::IDLE_THRESHOLD {
                self.repeats_sent = 1;
                self.last_repeat_at = Some(now);
                return true;
            }
            return false;
        }
        let Some(prev) = self.last_repeat_at else {
            return false;
        };
        if now.duration_since(prev) >= Self::REPEAT_INTERVAL {
            self.repeats_sent += 1;
            self.last_repeat_at = Some(now);
            return true;
        }
        false
    }
}

/// Target capture rate and resolution scale under link pressure (`04-ENGINE.md` lines 70-73).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StreamTarget {
    pub fps: u32,
    pub resolution_scale: f32,
    pub settles_sharp: bool,
}

/// Compute target `(fps, resolution_scale)` given picture mode, battery saver, and link pressure `0.0..=1.0`.
pub fn compute_stream_target(
    mode: PictureMode,
    battery_saver: bool,
    link_pressure: f32,
) -> StreamTarget {
    let p = link_pressure.clamp(0.0, 1.0);
    let max_fps = if battery_saver { 30 } else { 60 };
    match mode {
        PictureMode::Text => {
            // Sharp text: lower fps down to 20, NEVER lower resolution, settles sharp = yes
            let min_fps = 20u32;
            let fps = (max_fps as f32 - p * ((max_fps - min_fps) as f32))
                .round()
                .clamp(min_fps as f32, max_fps as f32) as u32;
            StreamTarget {
                fps,
                resolution_scale: 1.0,
                settles_sharp: true,
            }
        }
        PictureMode::Motion => {
            // Smooth motion: lower resolution scale down to 60%, keep fps up to cap, no settle repeats
            let scale = (1.0 - p * 0.40).clamp(0.60, 1.0);
            StreamTarget {
                fps: max_fps,
                resolution_scale: scale,
                settles_sharp: false,
            }
        }
    }
}

/// Rolling end-to-end capture-to-glass delay telemetry (`04-ENGINE.md` lines 75-78).
#[derive(Debug, Clone)]
pub struct DelaySample {
    pub encode_ms: u32,
    pub send_ms: u32,
    pub decode_ms: u32,
    pub show_ms: u32,
}

impl DelaySample {
    pub fn total_ms(&self) -> u32 {
        self.encode_ms
            .saturating_add(self.send_ms)
            .saturating_add(self.decode_ms)
            .saturating_add(self.show_ms)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DelaySummary {
    pub median_ms: u32,
    pub p95_ms: u32,
    pub stages: LinkStages,
}

#[derive(Debug, Default)]
pub struct DelayTelemetry {
    window: VecDeque<DelaySample>,
}

impl DelayTelemetry {
    const MAX_SAMPLES: usize = 120;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, sample: DelaySample) {
        self.window.push_back(sample);
        if self.window.len() > Self::MAX_SAMPLES {
            self.window.pop_front();
        }
    }

    pub fn summarize(&self) -> Option<DelaySummary> {
        if self.window.is_empty() {
            return None;
        }
        let mut totals: Vec<u32> = self.window.iter().map(DelaySample::total_ms).collect();
        let mut enc: Vec<u32> = self.window.iter().map(|s| s.encode_ms).collect();
        let mut snd: Vec<u32> = self.window.iter().map(|s| s.send_ms).collect();
        let mut dec: Vec<u32> = self.window.iter().map(|s| s.decode_ms).collect();
        let mut shw: Vec<u32> = self.window.iter().map(|s| s.show_ms).collect();
        Some(DelaySummary {
            median_ms: percentile(&mut totals, 50),
            p95_ms: percentile(&mut totals, 95),
            stages: LinkStages {
                encode: percentile(&mut enc, 50),
                send: percentile(&mut snd, 50),
                decode: percentile(&mut dec, 50),
                show: percentile(&mut shw, 50),
            },
        })
    }

    /// Reporting cadence (`04-ENGINE.md` line 77): 1 s while desk window is open, 5 s otherwise.
    pub fn report_interval(window_open: bool) -> Duration {
        if window_open {
            Duration::from_secs(1)
        } else {
            Duration::from_secs(5)
        }
    }
}

fn percentile(vals: &mut [u32], pct: usize) -> u32 {
    vals.sort_unstable();
    let idx = ((vals.len() - 1) * pct) / 100;
    vals[idx]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_settles_sharp_fires_3_times_after_150ms_and_stops_on_new_frame() {
        let mut ctrl = TextSettleController::new(PictureMode::Text);
        let t0 = Instant::now();
        ctrl.on_new_frame(t0);

        assert!(!ctrl.poll_repeat(t0 + Duration::from_millis(149)));
        assert!(ctrl.poll_repeat(t0 + Duration::from_millis(150))); // repeat #1
        assert!(!ctrl.poll_repeat(t0 + Duration::from_millis(199)));
        assert!(ctrl.poll_repeat(t0 + Duration::from_millis(200))); // repeat #2
        assert!(ctrl.poll_repeat(t0 + Duration::from_millis(250))); // repeat #3
        assert!(!ctrl.poll_repeat(t0 + Duration::from_millis(400))); // capped at 3

        // New frame resets and stops pending repeats until still again
        ctrl.on_new_frame(t0 + Duration::from_millis(410));
        assert!(!ctrl.poll_repeat(t0 + Duration::from_millis(500)));
        assert!(ctrl.poll_repeat(t0 + Duration::from_millis(560)));
    }

    #[test]
    fn smooth_motion_skips_text_settle_repeats() {
        let mut ctrl = TextSettleController::new(PictureMode::Motion);
        let t0 = Instant::now();
        ctrl.on_new_frame(t0);
        assert!(!ctrl.poll_repeat(t0 + Duration::from_millis(200)));
        assert!(!ctrl.poll_repeat(t0 + Duration::from_millis(500)));
    }

    #[test]
    fn picture_modes_and_battery_saver_policies() {
        // Sharp text under heavy pressure: drops fps to 20, NEVER lowers resolution
        let sharp = compute_stream_target(PictureMode::Text, false, 1.0);
        assert_eq!(sharp.fps, 20);
        assert_eq!(sharp.resolution_scale, 1.0);
        assert!(sharp.settles_sharp);

        // Smooth motion under heavy pressure: keeps 60 fps, lowers resolution scale to 60%
        let motion = compute_stream_target(PictureMode::Motion, false, 1.0);
        assert_eq!(motion.fps, 60);
        assert!((motion.resolution_scale - 0.60).abs() < 0.001);
        assert!(!motion.settles_sharp);

        // Battery saver caps both at 30 fps
        assert_eq!(compute_stream_target(PictureMode::Text, true, 0.0).fps, 30);
        assert_eq!(compute_stream_target(PictureMode::Motion, true, 0.0).fps, 30);
    }

    #[test]
    fn delay_telemetry_computes_median_p95_and_stage_medians() {
        let mut tel = DelayTelemetry::new();
        for i in 0..20u32 {
            tel.push(DelaySample {
                encode_ms: 5,
                send_ms: if i == 19 { 90 } else { 8 },
                decode_ms: 11,
                show_ms: 20,
            });
        }
        let s = tel.summarize().unwrap();
        assert_eq!(s.median_ms, 44);
        assert_eq!(s.stages.encode, 5);
        assert_eq!(s.stages.send, 8);
        assert_eq!(s.stages.decode, 11);
        assert_eq!(s.stages.show, 20);
        assert!(s.p95_ms >= 44);
        assert_eq!(DelayTelemetry::report_interval(true), Duration::from_secs(1));
        assert_eq!(DelayTelemetry::report_interval(false), Duration::from_secs(5));
    }
}
