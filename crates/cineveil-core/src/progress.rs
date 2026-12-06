//! Playback resume position rules and strict bounded LRU progress tracker
//! (`PLAYBACK-RESUME-001`).

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::media::normalize_location;

/// Single persisted playback bookmark.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackProgressEntry {
    pub location: String,
    pub position_ms: i64,
}

/// Decision produced by evaluating a playback timestamp against Screenbox's verified thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressAction {
    /// Save or update bookmark at `position_ms`.
    Save(i64),
    /// Clear existing bookmark (restarted between 5s..30s or reached final 10s).
    Remove,
    /// Leave existing bookmark untouched (<=5s, short media <=60s, disabled, or throttled).
    Ignore,
}

/// Pure policy evaluating whether a position should be saved, removed, or ignored
/// (`SeekBarViewModel.UpdateProgress`).
#[derive(Debug, Clone, Copy)]
pub struct ProgressPolicy {
    pub persist_enabled: bool,
    pub min_duration_ms: i64,
    pub save_after_ms: i64,
    pub clear_after_ms: i64,
    pub end_margin_ms: i64,
    pub throttle_ms: u64,
}

impl Default for ProgressPolicy {
    fn default() -> Self {
        Self {
            persist_enabled: true,
            min_duration_ms: 60_000, // > 1 minute
            save_after_ms: 30_000,   // > 30 seconds
            clear_after_ms: 5_000,   // > 5 seconds
            end_margin_ms: 10_000,   // < duration - 10 seconds
            throttle_ms: 3_000,      // > 3 seconds between periodic writes
        }
    }
}

impl ProgressPolicy {
    #[must_use]
    pub fn evaluate(
        &self,
        position_ms: i64,
        natural_duration_ms: i64,
        elapsed_since_last_ms: u64,
        force_flush: bool,
    ) -> ProgressAction {
        if !self.persist_enabled || natural_duration_ms <= self.min_duration_ms {
            return ProgressAction::Ignore;
        }
        if !force_flush && elapsed_since_last_ms <= self.throttle_ms {
            return ProgressAction::Ignore;
        }
        if position_ms > self.save_after_ms
            && position_ms.saturating_add(self.end_margin_ms) < natural_duration_ms
        {
            ProgressAction::Save(position_ms)
        } else if position_ms > self.clear_after_ms {
            ProgressAction::Remove
        } else {
            ProgressAction::Ignore
        }
    }
}

/// Bounded deterministic LRU tracker (capacity = 64) for playback resume positions.
///
/// Intentional refinement over Screenbox `PlaybackProgressTracker.cs:62-75`:
/// every `update` promotes the entry to MRU front (index `0`) immediately rather than
/// waiting for a second consecutive update.
#[derive(Debug, Clone)]
pub struct ProgressTracker {
    capacity: usize,
    entries: VecDeque<PlaybackProgressEntry>,
    last_updated_ms: Option<u64>,
    dirty: bool,
}

impl Default for ProgressTracker {
    fn default() -> Self {
        Self::with_capacity(Self::DEFAULT_CAPACITY)
    }
}

impl ProgressTracker {
    pub const DEFAULT_CAPACITY: usize = 64;

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            capacity: cap,
            entries: VecDeque::with_capacity(cap + 1),
            last_updated_ms: None,
            dirty: false,
        }
    }

    pub fn load_snapshot(&mut self, mut snapshot: Vec<PlaybackProgressEntry>) {
        snapshot.truncate(self.capacity);
        self.entries = VecDeque::from(snapshot);
        self.dirty = false;
    }

    #[must_use]
    pub fn snapshot(&self) -> Vec<PlaybackProgressEntry> {
        self.entries.iter().cloned().collect()
    }

    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_clean(&mut self) {
        self.dirty = false;
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Look up saved resume position in milliseconds (0 if absent).
    #[must_use]
    pub fn get_position_ms(&self, location: &str) -> i64 {
        let key = normalize_location(location);
        self.entries
            .iter()
            .find(|e| normalize_location(&e.location) == key)
            .map_or(0, |e| e.position_ms)
    }

    /// Upsert and promote `location` to MRU front, evicting oldest entry past `capacity`.
    pub fn update(&mut self, location: &str, position_ms: i64, now_ms: u64) {
        let key = normalize_location(location);
        if let Some(idx) = self
            .entries
            .iter()
            .position(|e| normalize_location(&e.location) == key)
        {
            self.entries.remove(idx);
        }
        self.entries.push_front(PlaybackProgressEntry {
            location: location.to_owned(),
            position_ms: position_ms.max(0),
        });
        while self.entries.len() > self.capacity {
            self.entries.pop_back();
        }
        self.last_updated_ms = Some(now_ms);
        self.dirty = true;
    }

    /// Remove any saved position for `location`.
    pub fn remove(&mut self, location: &str, now_ms: u64) -> bool {
        let key = normalize_location(location);
        let before = self.entries.len();
        self.entries
            .retain(|e| normalize_location(&e.location) != key);
        self.last_updated_ms = Some(now_ms);
        if self.entries.len() != before {
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn clear_all(&mut self, now_ms: u64) {
        self.entries.clear();
        self.last_updated_ms = Some(now_ms);
        self.dirty = true;
    }

    /// Apply `ProgressPolicy` on a playback tick or flush event.
    pub fn record_sample(
        &mut self,
        policy: &ProgressPolicy,
        location: &str,
        position_ms: i64,
        natural_duration_ms: i64,
        now_ms: u64,
        force_flush: bool,
    ) -> ProgressAction {
        let elapsed = self
            .last_updated_ms
            .map_or(u64::MAX, |last| now_ms.saturating_sub(last));
        let action = policy.evaluate(position_ms, natural_duration_ms, elapsed, force_flush);
        match action {
            ProgressAction::Save(pos) => self.update(location, pos, now_ms),
            ProgressAction::Remove => {
                self.remove(location, now_ms);
            }
            ProgressAction::Ignore => {}
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn oracle_resume_threshold_boundaries() {
        let policy = ProgressPolicy::default();
        let mut tracker = ProgressTracker::default();

        // <=60s media never saves
        assert_eq!(
            tracker.record_sample(&policy, "short.mp4", 40_000, 60_000, 10_000, false),
            ProgressAction::Ignore
        );
        assert_eq!(tracker.get_position_ms("short.mp4"), 0);

        // 120s media at 45s saves
        assert_eq!(
            tracker.record_sample(&policy, r"C:\Vid\Film.mkv", 45_000, 120_000, 10_000, false),
            ProgressAction::Save(45_000)
        );
        // Case-insensitive lookup for local paths
        assert_eq!(tracker.get_position_ms(r"c:\vid\film.mkv"), 45_000);

        // Within 3s throttle -> ignored unless force_flush
        assert_eq!(
            tracker.record_sample(&policy, r"C:\Vid\Film.mkv", 50_000, 120_000, 12_000, false),
            ProgressAction::Ignore
        );
        assert_eq!(
            tracker.record_sample(&policy, r"C:\Vid\Film.mkv", 50_000, 120_000, 12_000, true),
            ProgressAction::Save(50_000)
        );

        // Position <= 5s leaves saved bookmark untouched (so initial open doesn't wipe resume)
        assert_eq!(
            tracker.record_sample(&policy, r"C:\Vid\Film.mkv", 3_000, 120_000, 20_000, false),
            ProgressAction::Ignore
        );
        assert_eq!(tracker.get_position_ms(r"C:\Vid\Film.mkv"), 50_000);

        // Position between 5s and 30s clears old bookmark
        assert_eq!(
            tracker.record_sample(&policy, r"C:\Vid\Film.mkv", 10_000, 120_000, 25_000, false),
            ProgressAction::Remove
        );
        assert_eq!(tracker.get_position_ms(r"C:\Vid\Film.mkv"), 0);

        // Save again, then reach last 10s -> clears bookmark
        tracker.record_sample(&policy, r"C:\Vid\Film.mkv", 80_000, 120_000, 30_000, false);
        assert_eq!(tracker.get_position_ms(r"C:\Vid\Film.mkv"), 80_000);
        assert_eq!(
            tracker.record_sample(&policy, r"C:\Vid\Film.mkv", 115_000, 120_000, 35_000, false),
            ProgressAction::Remove
        );
        assert_eq!(tracker.get_position_ms(r"C:\Vid\Film.mkv"), 0);
    }

    #[test]
    fn strict_lru_evicts_oldest_past_capacity_64() {
        let mut tracker = ProgressTracker::default();
        for i in 0..70 {
            tracker.update(&format!("C:\\m\\v{i}.mp4"), (i as i64 + 1) * 1000, i * 4000);
        }
        assert_eq!(tracker.len(), 64);
        assert_eq!(tracker.get_position_ms("C:\\m\\v0.mp4"), 0);
        assert_eq!(tracker.get_position_ms("C:\\m\\v5.mp4"), 0);
        assert_eq!(tracker.get_position_ms("C:\\m\\v6.mp4"), 7_000);
        assert_eq!(tracker.get_position_ms("C:\\m\\v69.mp4"), 70_000);

        // Updating v6 promotes it to MRU so adding v70 evicts v7 instead of v6!
        tracker.update("C:\\m\\v6.mp4", 99_000, 500_000);
        tracker.update("C:\\m\\v70.mp4", 71_000, 505_000);
        assert_eq!(tracker.get_position_ms("C:\\m\\v6.mp4"), 99_000);
        assert_eq!(tracker.get_position_ms("C:\\m\\v7.mp4"), 0);
    }

    proptest! {
        #[test]
        fn prop_tracker_never_exceeds_capacity(
            ops in prop::collection::vec((0_u8..120, 0_i64..10_000_000), 1..200)
        ) {
            let mut tracker = ProgressTracker::default();
            for (step, (id, pos)) in ops.into_iter().enumerate() {
                tracker.update(&format!("item_{id}.mkv"), pos, step as u64 * 1000);
                prop_assert!(tracker.len() <= ProgressTracker::DEFAULT_CAPACITY);
            }
        }
    }
}
