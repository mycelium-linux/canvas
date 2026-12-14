//! Source-first lifecycle for a live media stream.
//!
//! Canvas sees a source (an atomically replaced frame file) and not the
//! producer's process table. A missing/old frame therefore means "the source
//! has stopped speaking", never "the game exited". The lifecycle keeps that
//! distinction typed and fences an old generation from reviving a newer one.

/// What Canvas can honestly say about a source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamPhase {
    /// A frame arrived within the freshness window.
    Live,
    /// Frames stopped, but the source is still inside the reconnect window.
    Reconnecting,
    /// No frame for longer than the reconnect window. The source is gone or
    /// wedged; this is not evidence that the application itself exited.
    Ended,
}

/// Per-source generation and phase. `stamp` is the producer's file
/// `(modified, len)` pair; a new stamp advances the generation so a delayed
/// frame from a previous session can never be applied over the current one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamLifecycle {
    pub source_id: String,
    pub generation: u64,
    pub phase: StreamPhase,
    pub stamp: Option<(u64, u64)>,
    pub last_frame_at_ms: Option<u64>,
}

impl StreamLifecycle {
    pub fn new(source_id: impl Into<String>) -> Self {
        Self {
            source_id: source_id.into(),
            generation: 0,
            phase: StreamPhase::Reconnecting,
            stamp: None,
            last_frame_at_ms: None,
        }
    }

    /// Observe one source sample. Returns true when the phase changed, so the
    /// caller can repaint only on a real transition and treats repeated ticks
    /// idempotently.
    pub fn observe(
        &mut self,
        now_ms: u64,
        stamp: Option<(u64, u64)>,
        fresh_within_ms: u64,
        end_after_ms: u64,
    ) -> bool {
        let previous_phase = self.phase;
        let previous_stamp = self.stamp;
        if let Some(stamp) = stamp {
            if previous_stamp != Some(stamp) {
                self.generation = self.generation.saturating_add(1);
                self.stamp = Some(stamp);
                self.last_frame_at_ms = Some(now_ms);
            }
        }
        let age = self
            .last_frame_at_ms
            .map(|last| now_ms.saturating_sub(last))
            .unwrap_or(u64::MAX);
        self.phase = if age <= fresh_within_ms {
            StreamPhase::Live
        } else if age <= end_after_ms {
            StreamPhase::Reconnecting
        } else {
            StreamPhase::Ended
        };
        self.phase != previous_phase || self.stamp != previous_stamp
    }

    /// Whether a frame belonging to `generation` may still be applied. This is
    /// the session fence used by asynchronous frame work.
    pub fn accepts(&self, generation: u64) -> bool {
        generation == self.generation && self.phase != StreamPhase::Ended
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRESH: u64 = 3_000;
    const END: u64 = 30_000;

    #[test]
    fn source_first_lifecycle_is_idempotent_and_fenced() {
        let mut stream = StreamLifecycle::new("agora-stellaris");
        assert_eq!(stream.phase, StreamPhase::Reconnecting);

        assert!(stream.observe(1_000, Some((1, 10)), FRESH, END));
        assert_eq!(stream.phase, StreamPhase::Live);
        assert_eq!(stream.generation, 1);
        assert!(stream.accepts(1));
        assert!(!stream.accepts(0));

        // Repeating the same observation is not a new generation.
        assert!(!stream.observe(1_500, Some((1, 10)), FRESH, END));

        // Frames stop: reconnecting, then ended. No game-exit claim exists in
        // this type; it only names the source.
        assert!(stream.observe(5_000, Some((1, 10)), FRESH, END));
        assert_eq!(stream.phase, StreamPhase::Reconnecting);
        assert!(stream.observe(40_000, Some((1, 10)), FRESH, END));
        assert_eq!(stream.phase, StreamPhase::Ended);
        assert!(!stream.accepts(1));

        // A new session frame revives the source with a new generation. A
        // delayed frame from the old generation remains rejected.
        assert!(stream.observe(41_000, Some((2, 10)), FRESH, END));
        assert_eq!(stream.phase, StreamPhase::Live);
        assert_eq!(stream.generation, 2);
        assert!(stream.accepts(2));
        assert!(!stream.accepts(1));
    }

    #[test]
    fn missing_source_becomes_reconnecting_then_ended() {
        let mut stream = StreamLifecycle::new("missing");
        assert!(stream.observe(1_000, None, FRESH, END));
        assert_eq!(stream.phase, StreamPhase::Ended);
        assert_eq!(stream.generation, 0);
    }
}
