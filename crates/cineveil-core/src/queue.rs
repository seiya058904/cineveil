//! Slot-identity play queue, per-item container origins, repeat/navigation rules,
//! reversible seeded Fisher-Yates shuffle with live mutation backup, and prefetch windowing.
//!
//! Covers contracts `QUEUE-NAV-001`, `QUEUE-SHUFFLE-001`, and `QUEUE-ORIGIN-001`.

use std::sync::atomic::{AtomicU64, Ordering};

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};

use crate::media::{MediaKind, display_title_from_location, normalize_location};

static NEXT_SLOT_ID: AtomicU64 = AtomicU64::new(1);

/// Unique per-slot identity allowing duplicate media paths in the same queue or playlist
/// without colliding playback state or shuffle backup tracking (`ADR-0004`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct QueueSlotId(pub u64);

impl QueueSlotId {
    #[must_use]
    pub fn next() -> Self {
        Self(NEXT_SLOT_ID.fetch_add(1, Ordering::Relaxed))
    }
}

/// Recent history item kind matching Screenbox `RecentItemKind` integer discriminants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
#[serde(rename_all = "snake_case")]
pub enum RecentKind {
    SingleMedia = 0,
    MediaCollection = 1,
    Playlist = 2,
    Album = 3,
    Artist = 4,
}

impl RecentKind {
    #[must_use]
    pub const fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::MediaCollection,
            2 => Self::Playlist,
            3 => Self::Album,
            4 => Self::Artist,
            _ => Self::SingleMedia,
        }
    }
}

/// Container origin metadata attached per queue slot (`QueueOrigin.cs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueOrigin {
    pub kind: RecentKind,
    pub source_id: String,
    pub title: String,
    pub subtitle: Option<String>,
}

impl QueueOrigin {
    #[must_use]
    pub fn single_media(location: &str, title: &str, subtitle: Option<String>) -> Self {
        Self {
            kind: RecentKind::SingleMedia,
            source_id: location.to_owned(),
            title: title.to_owned(),
            subtitle,
        }
    }

    #[must_use]
    pub fn media_collection(title: &str, source_path: Option<&str>) -> Self {
        Self {
            kind: RecentKind::MediaCollection,
            source_id: source_path.unwrap_or_default().to_owned(),
            title: title.to_owned(),
            subtitle: None,
        }
    }

    #[must_use]
    pub fn playlist(playlist_id: &str, display_name: &str) -> Self {
        Self {
            kind: RecentKind::Playlist,
            source_id: playlist_id.to_owned(),
            title: display_name.to_owned(),
            subtitle: None,
        }
    }

    /// True when each played track should be recorded individually as `SingleMedia`.
    #[must_use]
    pub fn track_items_individually(&self) -> bool {
        self.kind == RecentKind::SingleMedia
            || (self.kind == RecentKind::MediaCollection && self.source_id.is_empty())
    }

    /// Deterministic deduplication key `"{kind_int}|{normalize_location(source_or_title)}"`.
    #[must_use]
    pub fn entry_id(&self) -> String {
        let key = if !self.source_id.is_empty() {
            &self.source_id
        } else {
            &self.title
        };
        Self::entry_id_for(self.kind, key)
    }

    #[must_use]
    pub fn entry_id_for(kind: RecentKind, source_or_title: &str) -> String {
        format!("{}|{}", kind as i32, normalize_location(source_or_title))
    }

    #[must_use]
    pub fn matches(&self, kind: RecentKind, source_id: &str) -> bool {
        self.kind == kind
            && !self.track_items_individually()
            && normalize_location(&self.source_id) == normalize_location(source_id)
    }
}

/// Canonical media descriptor carried inside a queue slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaItem {
    pub location: String,
    pub title: String,
    pub media_kind: MediaKind,
    pub duration_ms: Option<i64>,
    pub subtitle_caption: Option<String>,
}

impl MediaItem {
    #[must_use]
    pub fn from_location(location: impl Into<String>, media_kind: MediaKind) -> Self {
        let location = location.into();
        let title = display_title_from_location(&location);
        Self {
            location,
            title,
            media_kind,
            duration_ms: None,
            subtitle_caption: None,
        }
    }
}

/// Queue slot wrapping a `MediaItem` with unique slot identity and optional container origin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueItem {
    pub slot_id: QueueSlotId,
    pub media: MediaItem,
    pub origin: Option<QueueOrigin>,
}

impl QueueItem {
    #[must_use]
    pub fn new(media: MediaItem, origin: Option<QueueOrigin>) -> Self {
        let container_origin = origin.filter(|o| !o.track_items_individually());
        Self {
            slot_id: QueueSlotId::next(),
            media,
            origin: container_origin,
        }
    }
}

/// Repeat policy matching Screenbox `MediaPlaybackAutoRepeatMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatMode {
    #[default]
    None,
    Track,
    List,
}

impl RepeatMode {
    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::None => Self::List,
            Self::List => Self::Track,
            Self::Track => Self::None,
        }
    }
}

/// Navigation action returned by `previous` or `handle_media_ended`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationAction {
    /// Switch to the item at `index` in the current queue.
    SelectIndex(usize),
    /// Restart the currently playing item from `0ms` (e.g. >5s Previous or Track repeat).
    RestartCurrent,
    /// Delegate to neighboring folder discovery for single-item queue.
    LoadNeighborNext,
    LoadNeighborPrevious,
    /// End of queue reached with `RepeatMode::None`.
    Stop,
}

/// Reversible backup preserved while shuffle mode is active (`ShuffleBackup.cs`).
#[derive(Debug, Clone)]
struct ShuffleBackup {
    original_items: Vec<QueueItem>,
    removals: Vec<QueueSlotId>,
}

/// Stateful, pure-Rust play queue implementing `QUEUE-NAV-001`, `QUEUE-SHUFFLE-001`,
/// and `QUEUE-ORIGIN-001`.
#[derive(Debug, Clone, Default)]
pub struct PlayQueue {
    items: Vec<QueueItem>,
    current_index: Option<usize>,
    shuffle_mode: bool,
    repeat_mode: RepeatMode,
    shuffle_backup: Option<ShuffleBackup>,
    has_neighboring_files: bool,
}

impl PlayQueue {
    pub const PREVIOUS_RESTART_THRESHOLD_MS: i64 = 5_000;

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn items(&self) -> &[QueueItem] {
        &self.items
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    #[must_use]
    pub fn current_index(&self) -> Option<usize> {
        self.current_index
    }

    #[must_use]
    pub fn current_item(&self) -> Option<&QueueItem> {
        self.current_index.and_then(|idx| self.items.get(idx))
    }

    #[must_use]
    pub fn shuffle_mode(&self) -> bool {
        self.shuffle_mode
    }

    #[must_use]
    pub fn can_restore_from_shuffle(&self) -> bool {
        self.shuffle_backup.is_some()
    }

    #[must_use]
    pub fn repeat_mode(&self) -> RepeatMode {
        self.repeat_mode
    }

    pub fn set_repeat_mode(&mut self, mode: RepeatMode) {
        self.repeat_mode = mode;
    }

    pub fn set_has_neighboring_files(&mut self, available: bool) {
        self.has_neighboring_files = available;
    }

    /// Replace the queue with a new set of items and focus `start_index`.
    pub fn replace_all(
        &mut self,
        media_items: Vec<MediaItem>,
        start_index: Option<usize>,
        origin: Option<QueueOrigin>,
    ) {
        self.items = media_items
            .into_iter()
            .map(|m| QueueItem::new(m, origin.clone()))
            .collect();
        self.current_index = start_index.filter(|&idx| idx < self.items.len());
        self.shuffle_mode = false;
        self.shuffle_backup = None;
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.current_index = None;
        self.shuffle_mode = false;
        self.shuffle_backup = None;
        self.has_neighboring_files = false;
    }

    /// Select an explicit slot index if in bounds.
    pub fn select_index(&mut self, index: usize) -> Option<&QueueItem> {
        if index < self.items.len() {
            self.current_index = Some(index);
            self.items.get(index)
        } else {
            None
        }
    }

    /// Append items to the queue. Adding brand-new items while shuffled clears the shuffle backup
    /// (matching Screenbox `QueueService.ApplyShuffleAdd`).
    pub fn enqueue(&mut self, media_items: Vec<MediaItem>, origin: Option<QueueOrigin>) {
        if media_items.is_empty() {
            return;
        }
        let new_slots: Vec<QueueItem> = media_items
            .into_iter()
            .map(|m| QueueItem::new(m, origin.clone()))
            .collect();
        if self.shuffle_mode
            && let Some(backup) = &mut self.shuffle_backup
        {
            for slot in &new_slots {
                if let Some(pos) = backup.removals.iter().position(|id| *id == slot.slot_id) {
                    backup.removals.remove(pos);
                } else {
                    self.shuffle_backup = None;
                    break;
                }
            }
        }
        self.items.extend(new_slots);
    }

    /// Insert a single item immediately after the currently playing item (Play Next).
    pub fn insert_next(&mut self, media: MediaItem, origin: Option<QueueOrigin>) -> usize {
        let insert_at = self
            .current_index
            .map_or(0, |i| (i + 1).min(self.items.len()));
        let slot = QueueItem::new(media, origin);
        if self.shuffle_mode {
            self.shuffle_backup = None;
        }
        self.items.insert(insert_at, slot);
        insert_at
    }

    /// Remove a slot by `QueueSlotId`, maintaining valid `current_index` and recording the removal
    /// in `ShuffleBackup` if shuffled (`QueueService.UpdateShuffleBackup`).
    pub fn remove_slot(&mut self, slot_id: QueueSlotId) -> Option<QueueItem> {
        let idx = self.items.iter().position(|item| item.slot_id == slot_id)?;
        let removed = self.items.remove(idx);

        if self.items.len() <= 1 {
            self.shuffle_backup = None;
        } else if self.shuffle_mode
            && let Some(backup) = &mut self.shuffle_backup
        {
            backup.removals.push(slot_id);
        }

        if let Some(cur) = self.current_index {
            if idx == cur {
                if self.items.is_empty() {
                    self.current_index = None;
                } else if cur >= self.items.len() {
                    self.current_index = Some(self.items.len() - 1);
                }
            } else if idx < cur {
                self.current_index = Some(cur - 1);
            }
        }
        Some(removed)
    }

    /// Replace an existing slot while keeping `ShuffleBackup` synchronized.
    pub fn replace_slot(&mut self, old_slot_id: QueueSlotId, replacement: QueueItem) -> bool {
        let Some(idx) = self
            .items
            .iter()
            .position(|item| item.slot_id == old_slot_id)
        else {
            return false;
        };
        if self.shuffle_mode
            && let Some(backup) = &mut self.shuffle_backup
            && let Some(b_idx) = backup
                .original_items
                .iter()
                .position(|item| item.slot_id == old_slot_id)
        {
            backup.original_items[b_idx] = replacement.clone();
        }
        self.items[idx] = replacement;
        true
    }

    /// Move an item from `from_index` to `to_index` (drag-and-drop reorder in UI).
    pub fn move_item(&mut self, from_index: usize, to_index: usize) -> bool {
        if from_index >= self.items.len() || to_index >= self.items.len() || from_index == to_index
        {
            return false;
        }
        let current_slot = self.current_item().map(|i| i.slot_id);
        let item = self.items.remove(from_index);
        self.items.insert(to_index, item);
        if let Some(cur_id) = current_slot {
            self.current_index = self.items.iter().position(|i| i.slot_id == cur_id);
        }
        true
    }

    /// Exact Screenbox `PlaybackControlService.CanNext` contract (`QUEUE-NAV-001`).
    #[must_use]
    pub fn can_next(&self) -> bool {
        let Some(cur) = self.current_index else {
            return false;
        };
        if self.items.is_empty() {
            return false;
        }
        if self.repeat_mode == RepeatMode::List {
            return true;
        }
        if self.items.len() == 1 && self.has_neighboring_files {
            return true;
        }
        cur + 1 < self.items.len()
    }

    /// Exact Screenbox `PlaybackControlService.CanPrevious` contract (`QUEUE-NAV-001`).
    #[must_use]
    pub fn can_previous(&self) -> bool {
        !self.items.is_empty() && self.current_index.is_some()
    }

    /// Compute and apply the next track transition (`QUEUE-NAV-001`).
    pub fn step_next(&mut self) -> NavigationAction {
        let Some(cur) = self.current_index else {
            return NavigationAction::Stop;
        };
        if self.items.is_empty() {
            return NavigationAction::Stop;
        }
        if self.items.len() == 1
            && self.has_neighboring_files
            && self.repeat_mode != RepeatMode::List
        {
            return NavigationAction::LoadNeighborNext;
        }
        if cur + 1 < self.items.len() {
            self.current_index = Some(cur + 1);
            return NavigationAction::SelectIndex(cur + 1);
        }
        if self.repeat_mode == RepeatMode::List {
            self.current_index = Some(0);
            return NavigationAction::SelectIndex(0);
        }
        NavigationAction::Stop
    }

    /// Compute and apply the previous track transition including the 5-second restart rule
    /// (`PlayQueueCoordinator.PreviousAsync` + `PlaybackControlService.GetPrevious`).
    pub fn previous(&mut self, is_playing: bool, position_ms: i64) -> NavigationAction {
        let Some(cur) = self.current_index else {
            return NavigationAction::Stop;
        };
        if self.items.is_empty() {
            return NavigationAction::Stop;
        }
        if is_playing && position_ms > Self::PREVIOUS_RESTART_THRESHOLD_MS {
            return NavigationAction::RestartCurrent;
        }
        if self.items.len() == 1
            && self.has_neighboring_files
            && self.repeat_mode != RepeatMode::List
        {
            return NavigationAction::LoadNeighborPrevious;
        }
        if cur >= 1 {
            self.current_index = Some(cur - 1);
            return NavigationAction::SelectIndex(cur - 1);
        }
        if self.repeat_mode == RepeatMode::List {
            let last = self.items.len() - 1;
            self.current_index = Some(last);
            return NavigationAction::SelectIndex(last);
        }
        NavigationAction::RestartCurrent
    }

    /// Handle natural EOF (`PlaybackControlService.HandleMediaEnded`).
    pub fn handle_media_ended(&mut self) -> NavigationAction {
        let Some(cur) = self.current_index else {
            return NavigationAction::Stop;
        };
        if self.items.is_empty() {
            return NavigationAction::Stop;
        }
        match self.repeat_mode {
            RepeatMode::Track => NavigationAction::RestartCurrent,
            RepeatMode::List if cur + 1 >= self.items.len() => {
                self.current_index = Some(0);
                NavigationAction::SelectIndex(0)
            }
            RepeatMode::List | RepeatMode::None => {
                if self.items.len() > 1 && cur + 1 < self.items.len() {
                    self.current_index = Some(cur + 1);
                    NavigationAction::SelectIndex(cur + 1)
                } else {
                    NavigationAction::Stop
                }
            }
        }
    }

    /// Enable shuffle with OS entropy (`QUEUE-SHUFFLE-001`).
    pub fn enable_shuffle(&mut self, preserve_current: bool) {
        let seed: u64 = rand::random();
        self.enable_shuffle_with_seed(seed, preserve_current);
    }

    /// Deterministic seeded Fisher-Yates shuffle preserving the active item at index `0`
    /// when `preserve_current` is true and a current item is active (`QueueService.Shuffle`).
    pub fn enable_shuffle_with_seed(&mut self, seed: u64, preserve_current: bool) {
        if self.shuffle_mode {
            return;
        }
        let backup = ShuffleBackup {
            original_items: self.items.clone(),
            removals: Vec::new(),
        };
        let mut rng = StdRng::seed_from_u64(seed);

        if preserve_current
            && let Some(cur) = self.current_index
            && cur < self.items.len()
        {
            let active = self.items.remove(cur);
            fisher_yates(&mut self.items, &mut rng);
            self.items.insert(0, active);
            self.current_index = Some(0);
        } else {
            let current_slot = self.current_item().map(|i| i.slot_id);
            fisher_yates(&mut self.items, &mut rng);
            if let Some(slot_id) = current_slot {
                self.current_index = self.items.iter().position(|i| i.slot_id == slot_id);
            }
        }

        self.shuffle_mode = true;
        self.shuffle_backup = Some(backup);
    }

    /// Restore pre-shuffle order minus any items removed while shuffled (`QueueService.RestoreFromShuffle`).
    pub fn disable_shuffle(&mut self) {
        if !self.shuffle_mode {
            return;
        }
        let current_slot = self.current_item().map(|i| i.slot_id);
        if let Some(backup) = self.shuffle_backup.take() {
            let restored: Vec<QueueItem> = backup
                .original_items
                .into_iter()
                .filter(|item| !backup.removals.contains(&item.slot_id))
                .collect();
            self.items = restored;
            self.current_index =
                current_slot.and_then(|id| self.items.iter().position(|item| item.slot_id == id));
        }
        self.shuffle_mode = false;
    }

    /// Sliding prefetch window matching `QueueService.GetMediaBufferIndices` (default `window_size = 5`).
    #[must_use]
    pub fn buffer_indices(&self, window_size: usize) -> Vec<usize> {
        let Some(cur) = self.current_index else {
            return Vec::new();
        };
        let count = self.items.len();
        if count == 0 || cur >= count {
            return Vec::new();
        }

        let start = cur.saturating_sub(2);
        let end = (cur + 2).min(count - 1);
        let mut indices: Vec<usize> = (start..=end).collect();

        if self.repeat_mode == RepeatMode::List && indices.len() < window_size {
            if start == 0 && end < count - 1 {
                indices.push(count - 1);
            }
            if start > 0 && end == count - 1 {
                indices.insert(0, 0);
            }
        }
        indices
    }
}

fn fisher_yates<T>(slice: &mut [T], rng: &mut StdRng) {
    let mut n = slice.len();
    while n > 1 {
        n -= 1;
        let k = rng.random_range(0..=n);
        slice.swap(k, n);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use proptest::prelude::*;

    use super::*;

    fn media(name: &str) -> MediaItem {
        MediaItem::from_location(format!("https://example.com/{name}.mp4"), MediaKind::Video)
    }

    #[test]
    fn oracle_can_next_and_can_previous_contracts() {
        let mut q = PlayQueue::new();
        assert!(!q.can_next());
        assert!(!q.can_previous());
        q.set_repeat_mode(RepeatMode::List);
        assert!(!q.can_next());
        q.set_has_neighboring_files(true);
        assert!(!q.can_next());

        // Single item without current index
        q.set_repeat_mode(RepeatMode::None);
        q.replace_all(vec![media("song1")], None, None);
        q.set_has_neighboring_files(true);
        assert!(!q.can_next());
        assert!(!q.can_previous());

        // Single item with current index 0
        q.select_index(0);
        q.set_has_neighboring_files(false);
        assert!(!q.can_next());
        assert!(q.can_previous());
        q.set_repeat_mode(RepeatMode::List);
        assert!(q.can_next());
        q.set_repeat_mode(RepeatMode::None);
        q.set_has_neighboring_files(true);
        assert!(q.can_next());

        // Multi-item at end ignores neighboring query
        q.replace_all(vec![media("song1"), media("song2")], Some(0), None);
        assert!(q.can_next());
        q.select_index(1);
        q.set_has_neighboring_files(true);
        assert!(!q.can_next());
        q.set_repeat_mode(RepeatMode::List);
        assert!(q.can_next());
    }

    #[test]
    fn oracle_previous_five_second_restart_and_repeat_wrap() {
        let mut q = PlayQueue::new();
        q.replace_all(vec![media("a"), media("b")], Some(1), None);
        // Playing past 5s restarts current item instead of stepping back
        assert_eq!(q.previous(true, 6_500), NavigationAction::RestartCurrent);
        assert_eq!(q.current_index(), Some(1));
        // At 4s or paused, steps back to index 0
        assert_eq!(q.previous(true, 4_000), NavigationAction::SelectIndex(0));
        assert_eq!(q.current_index(), Some(0));
        // At index 0 with RepeatMode::None restarts current
        assert_eq!(q.previous(false, 0), NavigationAction::RestartCurrent);
        // At index 0 with RepeatMode::List wraps to last item
        q.set_repeat_mode(RepeatMode::List);
        assert_eq!(q.previous(false, 0), NavigationAction::SelectIndex(1));
    }

    #[test]
    fn oracle_shuffle_restore_remove_replace_and_add() {
        let mut q = PlayQueue::new();
        q.replace_all(
            vec![media("s1"), media("s2"), media("s3"), media("s4")],
            Some(2),
            None,
        );
        let original_ids: Vec<QueueSlotId> = q.items().iter().map(|i| i.slot_id).collect();
        let active_id = original_ids[2];

        q.enable_shuffle_with_seed(42, true);
        assert!(q.shuffle_mode());
        assert!(q.can_restore_from_shuffle());
        assert_eq!(q.current_index(), Some(0));
        assert_eq!(q.items()[0].slot_id, active_id);

        // Remove s2 while shuffled
        let removed_id = original_ids[1];
        assert!(q.remove_slot(removed_id).is_some());

        // Replace s4 while shuffled
        let replaced_old = original_ids[3];
        let replacement = QueueItem::new(media("s4_replaced"), None);
        let replacement_id = replacement.slot_id;
        assert!(q.replace_slot(replaced_old, replacement));

        // Restore from shuffle
        q.disable_shuffle();
        assert!(!q.shuffle_mode());
        let restored_ids: Vec<QueueSlotId> = q.items().iter().map(|i| i.slot_id).collect();
        assert_eq!(
            restored_ids,
            vec![original_ids[0], original_ids[2], replacement_id]
        );
        assert_eq!(q.current_item().map(|i| i.slot_id), Some(active_id));

        // Enqueueing a brand-new item during shuffle clears shuffle backup
        q.enable_shuffle_with_seed(7, true);
        assert!(q.can_restore_from_shuffle());
        q.enqueue(vec![media("brand_new")], None);
        assert!(!q.can_restore_from_shuffle());
    }

    #[test]
    fn oracle_buffer_indices_and_origin_dedup() {
        let mut q = PlayQueue::new();
        q.replace_all(
            (0..10).map(|i| media(&format!("m{i}"))).collect(),
            Some(3),
            None,
        );
        assert_eq!(q.buffer_indices(5), vec![1, 2, 3, 4, 5]);

        q.select_index(0);
        q.set_repeat_mode(RepeatMode::List);
        assert_eq!(q.buffer_indices(5), vec![0, 1, 2, 9]);

        let folder = QueueOrigin::media_collection("Movies", Some(r"D:\Videos\Cinema"));
        assert!(!folder.track_items_individually());
        assert!(folder.matches(RecentKind::MediaCollection, r"d:\videos\cinema"));
        assert_eq!(folder.entry_id(), r"1|d:\videos\cinema");

        let single = QueueOrigin::single_media("https://Host.io/Watch?v=XyZ", "Stream", None);
        assert!(single.track_items_individually());
        assert_eq!(single.entry_id(), "0|https://Host.io/Watch?v=XyZ");
    }

    proptest! {
        #[test]
        fn prop_seeded_shuffle_is_exact_bijection_and_deterministic(
            count in 1_usize..40,
            seed in any::<u64>(),
            cur in 0_usize..40
        ) {
            let cur_idx = cur % count;
            let items: Vec<MediaItem> = (0..count).map(|i| media(&format!("t{i}"))).collect();

            let mut q1 = PlayQueue::new();
            q1.replace_all(items.clone(), Some(cur_idx), None);
            let before: HashSet<QueueSlotId> = q1.items().iter().map(|i| i.slot_id).collect();
            let active = q1.items()[cur_idx].slot_id;
            let orig_order: Vec<QueueSlotId> = q1.items().iter().map(|i| i.slot_id).collect();

            q1.enable_shuffle_with_seed(seed, true);
            let after: HashSet<QueueSlotId> = q1.items().iter().map(|i| i.slot_id).collect();
            prop_assert_eq!(before, after);
            prop_assert_eq!(q1.items()[0].slot_id, active);
            prop_assert_eq!(q1.current_index(), Some(0));

            q1.disable_shuffle();
            let restored: Vec<QueueSlotId> = q1.items().iter().map(|i| i.slot_id).collect();
            prop_assert_eq!(restored, orig_order);
            prop_assert_eq!(q1.current_index(), Some(cur_idx));
        }
    }
}
