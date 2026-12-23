//! Bounded CPU event-loop measurements. These do not measure GPU presentation.
use std::{collections::VecDeque, time::Duration};

#[derive(Debug, Default)]
pub struct UpdateTimings {
    samples: VecDeque<u64>,
    total: u64,
}

impl UpdateTimings {
    pub fn record(&mut self, elapsed: Duration) {
        if self.samples.len() == 512 {
            self.samples.pop_front();
        }
        self.samples
            .push_back(elapsed.as_micros().min(u64::MAX as u128) as u64);
        self.total = self.total.saturating_add(1);
    }

    pub fn snapshot(&self) -> serde_json::Value {
        let mut samples: Vec<_> = self.samples.iter().copied().collect();
        samples.sort_unstable();
        let percentile = |percent: usize| {
            (!samples.is_empty()).then(|| samples[(samples.len() - 1) * percent / 100])
        };
        serde_json::json!({
            "measurement": "cpu_update_duration",
            "unit": "microseconds",
            "total_updates": self.total,
            "window_samples": samples.len(),
            "p50": percentile(50),
            "p95": percentile(95),
            "p99": percentile(99),
            "max": samples.last(),
            "gpu_present_latency": null,
            "input_to_present_latency": null
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retains_only_recent_samples_and_reports_empty_as_unknown() {
        let mut timings = UpdateTimings::default();
        assert!(timings.snapshot()["p50"].is_null());
        timings.record(Duration::from_secs(10));
        for _ in 0..512 {
            timings.record(Duration::from_micros(3));
        }
        let snapshot = timings.snapshot();
        assert_eq!(snapshot["window_samples"], 512);
        assert_eq!(snapshot["total_updates"], 513);
        assert_eq!(snapshot["max"], 3);
    }

    #[test]
    fn frame_timings_report_fps_and_over_budget_frames() {
        let mut frames = FrameTimings::default();
        assert!(frames.snapshot()["fps_p50"].is_null());
        for _ in 0..59 {
            frames.record(Duration::from_micros(16_667));
        }
        frames.record(Duration::from_millis(50));
        let snapshot = frames.snapshot();
        assert_eq!(snapshot["total_frames"], 60);
        assert_eq!(snapshot["frames_over_25ms"], 1);
        assert_eq!(snapshot["fps_p50"], 60.0);
        assert_eq!(snapshot["max"], 50_000);
        assert!(snapshot["gpu_present_latency"].is_null());
    }
}

/// Tick intervals observed while a presentation transition is in flight.
///
/// This is the number behind "does it feel like a game": a 280 ms transition
/// sampled every 16 ms reads as fluid, the same transition sampled every
/// 50 ms (a low background-shader frame cap leaking into transient motion)
/// reads as a slideshow. It measures the event-loop tick cadence that drives
/// redraws, not GPU presentation, and says so in the snapshot.
#[derive(Debug, Default)]
pub struct FrameTimings {
    samples: VecDeque<u64>,
    total: u64,
    over_budget: u64,
}

/// One 60 Hz frame plus scheduling slack. Intervals beyond this dropped at
/// least one display frame during a transition.
pub const FRAME_BUDGET: Duration = Duration::from_millis(25);

impl FrameTimings {
    pub fn record(&mut self, interval: Duration) {
        if self.samples.len() == 512 {
            self.samples.pop_front();
        }
        self.samples
            .push_back(interval.as_micros().min(u64::MAX as u128) as u64);
        self.total = self.total.saturating_add(1);
        if interval > FRAME_BUDGET {
            self.over_budget = self.over_budget.saturating_add(1);
        }
    }

    pub fn snapshot(&self) -> serde_json::Value {
        let mut samples: Vec<_> = self.samples.iter().copied().collect();
        samples.sort_unstable();
        let percentile = |percent: usize| {
            (!samples.is_empty()).then(|| samples[(samples.len() - 1) * percent / 100])
        };
        let fps = |micros: Option<u64>| {
            micros
                .filter(|value| *value > 0)
                .map(|value| (1_000_000.0 / value as f64 * 10.0).round() / 10.0)
        };
        serde_json::json!({
            "measurement": "tick_interval_during_transition",
            "unit": "microseconds",
            "total_frames": self.total,
            "window_samples": samples.len(),
            "p50": percentile(50),
            "p95": percentile(95),
            "p99": percentile(99),
            "max": samples.last(),
            "fps_p50": fps(percentile(50)),
            "fps_p95_frame": fps(percentile(95)),
            "frames_over_25ms": self.over_budget,
            "gpu_present_latency": null,
        })
    }
}

/// Named phase samples for a bounded operation such as a project switch.
///
/// The point is to separate the part a person waits on from the part that
/// merely looks expensive. A switch that spends 180 ms in a synchronous store
/// write and 4 ms re-decoding is not a renderer problem, and a single total
/// cannot tell those apart.
#[derive(Debug, Default)]
pub struct PhaseTimings {
    phases: std::collections::BTreeMap<&'static str, VecDeque<u64>>,
}

impl PhaseTimings {
    pub fn record(&mut self, phase: &'static str, elapsed: Duration) {
        let samples = self.phases.entry(phase).or_default();
        if samples.len() == 512 {
            samples.pop_front();
        }
        samples.push_back(elapsed.as_micros().min(u64::MAX as u128) as u64);
    }

    pub fn snapshot(&self) -> serde_json::Value {
        let mut out = serde_json::Map::new();
        for (phase, samples) in &self.phases {
            let mut sorted = samples.iter().copied().collect::<Vec<_>>();
            sorted.sort_unstable();
            let p = |percent: usize| {
                (!sorted.is_empty()).then(|| sorted[(sorted.len() - 1) * percent / 100])
            };
            out.insert(
                (*phase).into(),
                serde_json::json!({
                    "unit": "microseconds",
                    "samples": sorted.len(),
                    "p50": p(50),
                    "p95": p(95),
                    "p99": p(99),
                    "max": sorted.last(),
                }),
            );
        }
        serde_json::Value::Object(out)
    }
}
