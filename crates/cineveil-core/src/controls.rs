//! Pure UI interaction & auto-hide state machine (`CONTROLS-INTERACTION-001`).
//!
//! Inherits Screenbox's ergonomics:
//! - 3s default hide delay while playing, blocked when paused/scrubbing/popup/panel/audio-only
//! - 400ms synthetic pointer-move guard after cursor hide
//! - Press-and-hold Space (`>=500ms`) temporary 2.0x (or 4.0x) playback boost with clean restore
//! - Relative seek anchor (resets on direction flip or 1s idle)
//! - Playback speed clamping `[0.25x, 4.0x]` in `0.25x` steps and volume clamping `[0, max_volume]`

use serde::{Deserialize, Serialize};

/// Pure state machine governing cinema controls visibility, cursor auto-hide,
/// hold-for-2x speed, and cumulative relative seek OSD anchoring.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlsState {
    pub controls_hidden: bool,
    pub hide_delay_ms: u64,
    pub show_controls_when_paused: bool,
    pub is_playing: bool,
    pub is_audio_only: bool,
    pub is_scrubbing: bool,
    pub is_panel_or_popup_open: bool,
    pub is_slider_focused: bool,
    pub is_pointer_over_controls: bool,
    last_activity_ms: u64,
    pointer_override_until_ms: u64,
    // Press-and-hold 2x state
    hold_started_ms: Option<u64>,
    hold_boost_active: bool,
    rate_before_hold: f64,
    // Relative seek OSD anchor
    seek_anchor_ms: i64,
    seek_anchor_expires_ms: u64,
    seek_direction_forward: Option<bool>,
}

impl Default for ControlsState {
    fn default() -> Self {
        Self {
            controls_hidden: false,
            hide_delay_ms: 3_000,
            show_controls_when_paused: true,
            is_playing: false,
            is_audio_only: false,
            is_scrubbing: false,
            is_panel_or_popup_open: false,
            is_slider_focused: false,
            is_pointer_over_controls: false,
            last_activity_ms: 0,
            pointer_override_until_ms: 0,
            hold_started_ms: None,
            hold_boost_active: false,
            rate_before_hold: 1.0,
            seek_anchor_ms: 0,
            seek_anchor_expires_ms: 0,
            seek_direction_forward: None,
        }
    }
}

/// Action returned by press-and-hold Play/Pause key handling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HoldKeyOutcome {
    None,
    TogglePlayPause,
    ApplyTemporarySpeed(f64),
    RestoreSpeed(f64),
}

impl ControlsState {
    pub const POINTER_OVERRIDE_GUARD_MS: u64 = 400;
    pub const HOLD_SPEED_DELAY_MS: u64 = 500;
    pub const HOLD_BASE_SPEED: f64 = 2.0;
    pub const SEEK_ANCHOR_TIMEOUT_MS: u64 = 1_000;

    #[must_use]
    pub fn with_hide_delay_ms(hide_delay_ms: u64) -> Self {
        Self {
            hide_delay_ms,
            ..Self::default()
        }
    }

    /// Returns `true` if controls are currently eligible to auto-hide.
    #[must_use]
    pub fn can_auto_hide(&self) -> bool {
        if self.is_audio_only
            || self.is_scrubbing
            || self.is_panel_or_popup_open
            || self.is_slider_focused
            || self.is_pointer_over_controls
        {
            return false;
        }
        if !self.is_playing && self.show_controls_when_paused {
            return false;
        }
        true
    }

    /// Return the absolute monotonic timestamp (ms) when controls should next auto-hide,
    /// or `None` if auto-hide is currently blocked or controls are already hidden.
    #[must_use]
    pub fn next_auto_hide_deadline_ms(&self) -> Option<u64> {
        if self.controls_hidden || !self.can_auto_hide() {
            return None;
        }
        Some(self.last_activity_ms.saturating_add(self.hide_delay_ms))
    }

    /// Wake controls on pointer motion unless inside the 400ms synthetic-move guard window.
    pub fn on_pointer_moved(&mut self, now_ms: u64) -> bool {
        if now_ms < self.pointer_override_until_ms {
            return false;
        }
        let changed = self.controls_hidden;
        self.controls_hidden = false;
        self.last_activity_ms = now_ms;
        changed
    }

    /// Wake controls on explicit keyboard/UI focus interaction.
    pub fn on_user_interaction(&mut self, now_ms: u64) -> bool {
        let changed = self.controls_hidden;
        self.controls_hidden = false;
        self.last_activity_ms = now_ms;
        changed
    }

    pub fn set_playing(&mut self, playing: bool, now_ms: u64) {
        self.is_playing = playing;
        if !playing && self.show_controls_when_paused {
            self.controls_hidden = false;
        }
        self.last_activity_ms = now_ms;
    }

    /// Periodic tick: hides controls once `hide_delay_ms` elapses with no blockers.
    /// Returns `true` if `controls_hidden` transitioned from `false` -> `true`.
    pub fn tick(&mut self, now_ms: u64) -> bool {
        if self.controls_hidden || !self.can_auto_hide() {
            return false;
        }
        if now_ms.saturating_sub(self.last_activity_ms) >= self.hide_delay_ms {
            self.controls_hidden = true;
            self.pointer_override_until_ms = now_ms.saturating_add(Self::POINTER_OVERRIDE_GUARD_MS);
            return true;
        }
        false
    }

    /// Immediately hide controls when eligible (e.g., Escape key in windowed playback).
    pub fn force_hide(&mut self, now_ms: u64) -> bool {
        if self.controls_hidden || !self.can_auto_hide() {
            return false;
        }
        self.controls_hidden = true;
        self.pointer_override_until_ms = now_ms.saturating_add(Self::POINTER_OVERRIDE_GUARD_MS);
        true
    }

    /// Begin press-and-hold gesture on Space while playing.
    pub fn on_play_pause_key_down(&mut self, now_ms: u64, current_rate: f64) {
        if !self.is_playing || self.hold_started_ms.is_some() {
            return;
        }
        self.hold_started_ms = Some(now_ms);
        self.rate_before_hold = current_rate;
    }

    /// Poll whether a held Space key has crossed the 500ms threshold to activate temporary 2x/4x speed.
    pub fn poll_hold_boost(&mut self, now_ms: u64, current_rate: f64) -> HoldKeyOutcome {
        if self.hold_boost_active {
            return HoldKeyOutcome::None;
        }
        let Some(started) = self.hold_started_ms else {
            return HoldKeyOutcome::None;
        };
        if !self.is_playing {
            self.hold_started_ms = None;
            return HoldKeyOutcome::None;
        }
        if now_ms.saturating_sub(started) >= Self::HOLD_SPEED_DELAY_MS {
            self.hold_boost_active = true;
            let boost = if current_rate >= Self::HOLD_BASE_SPEED {
                Self::HOLD_BASE_SPEED * 2.0
            } else {
                Self::HOLD_BASE_SPEED
            };
            return HoldKeyOutcome::ApplyTemporarySpeed(boost);
        }
        HoldKeyOutcome::None
    }

    /// Return the monotonic deadline (ms) when a currently held Space press crosses
    /// the 500ms boost threshold, so an event loop can wake exactly on time.
    #[must_use]
    pub fn hold_boost_deadline_ms(&self) -> Option<u64> {
        if self.hold_boost_active {
            return None;
        }
        self.hold_started_ms
            .map(|started| started.saturating_add(Self::HOLD_SPEED_DELAY_MS))
    }

    /// Complete Space key gesture: short press toggles play/pause; held press restores speed.
    pub fn on_play_pause_key_up(&mut self) -> HoldKeyOutcome {
        self.hold_started_ms = None;
        if self.hold_boost_active {
            self.hold_boost_active = false;
            HoldKeyOutcome::RestoreSpeed(self.rate_before_hold)
        } else {
            HoldKeyOutcome::TogglePlayPause
        }
    }

    /// Cancel an in-progress Space hold (e.g., window lost focus) without toggling play/pause;
    /// restores original speed if boost was already active.
    pub fn cancel_hold_space(&mut self) -> HoldKeyOutcome {
        self.hold_started_ms = None;
        if self.hold_boost_active {
            self.hold_boost_active = false;
            HoldKeyOutcome::RestoreSpeed(self.rate_before_hold)
        } else {
            HoldKeyOutcome::None
        }
    }

    /// Compute clamped target seek position & cumulative OSD offset for relative seek gestures.
    pub fn compute_relative_seek(
        &mut self,
        current_pos_ms: i64,
        natural_duration_ms: i64,
        delta_ms: i64,
        now_ms: u64,
    ) -> (i64, i64) {
        let forward = delta_ms >= 0;
        let expired = now_ms >= self.seek_anchor_expires_ms;
        if expired || self.seek_direction_forward != Some(forward) {
            self.seek_anchor_ms = current_pos_ms;
            self.seek_direction_forward = Some(forward);
        }
        self.seek_anchor_expires_ms = now_ms.saturating_add(Self::SEEK_ANCHOR_TIMEOUT_MS);

        let raw_target = current_pos_ms.saturating_add(delta_ms);
        let clamped = if natural_duration_ms > 0 {
            raw_target.clamp(0, natural_duration_ms)
        } else {
            raw_target.max(0)
        };
        let cumulative_offset = clamped - self.seek_anchor_ms;
        (clamped, cumulative_offset)
    }

    /// Step playback rate by `delta` (`±0.25x`), clamped to `[0.25, 4.0]`.
    #[must_use]
    pub fn step_playback_rate(current_rate: f64, delta: f64) -> f64 {
        let stepped = ((current_rate + delta) * 100.0).round() / 100.0;
        stepped.clamp(0.25, 4.0)
    }

    /// Step volume by `delta` (`±5`), clamped to `[0, max_volume]`.
    #[must_use]
    pub fn step_volume(current_volume: i32, delta: i32, max_volume: i32) -> i32 {
        let cap = max_volume.clamp(100, 200);
        (current_volume + delta).clamp(0, cap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_hide_respects_all_blockers_and_400ms_guard() {
        let mut st = ControlsState::default();
        st.set_playing(true, 1_000);
        // Not yet elapsed 3000ms
        assert!(!st.tick(3_500));
        assert!(!st.controls_hidden);

        // Panel open blocks auto-hide
        st.is_panel_or_popup_open = true;
        assert!(!st.tick(5_000));
        st.is_panel_or_popup_open = false;

        // Scrubbing blocks auto-hide
        st.is_scrubbing = true;
        assert!(!st.tick(5_000));
        st.is_scrubbing = false;

        // Hovering over toolbar/controls blocks auto-hide
        st.is_pointer_over_controls = true;
        assert!(!st.tick(5_000));
        st.is_pointer_over_controls = false;

        // Now auto-hides cleanly
        assert!(st.tick(5_000));
        assert!(st.controls_hidden);

        // Synthetic pointer move inside 400ms guard is suppressed
        assert!(!st.on_pointer_moved(5_200));
        assert!(st.controls_hidden);

        // Genuine pointer move after 400ms wakes controls
        assert!(st.on_pointer_moved(5_450));
        assert!(!st.controls_hidden);

        // Pausing forces controls visible
        assert!(st.tick(9_000));
        assert!(st.controls_hidden);
        st.set_playing(false, 9_100);
        assert!(!st.controls_hidden);
        assert!(!st.tick(20_000));
    }

    #[test]
    fn press_and_hold_space_boosts_to_2x_or_4x_and_restores() {
        let mut st = ControlsState::default();
        st.set_playing(true, 0);

        // Quick tap -> toggle play/pause
        st.on_play_pause_key_down(100, 1.0);
        assert_eq!(st.poll_hold_boost(300, 1.0), HoldKeyOutcome::None);
        assert_eq!(st.on_play_pause_key_up(), HoldKeyOutcome::TogglePlayPause);

        // Hold >= 500ms at 1.0x -> 2.0x -> restore 1.0x
        st.on_play_pause_key_down(1_000, 1.0);
        assert_eq!(
            st.poll_hold_boost(1_550, 1.0),
            HoldKeyOutcome::ApplyTemporarySpeed(2.0)
        );
        assert_eq!(st.on_play_pause_key_up(), HoldKeyOutcome::RestoreSpeed(1.0));

        // Hold >= 500ms when already at 2.0x -> 4.0x -> restore 2.0x
        st.on_play_pause_key_down(2_000, 2.0);
        assert_eq!(
            st.poll_hold_boost(2_600, 2.0),
            HoldKeyOutcome::ApplyTemporarySpeed(4.0)
        );
        assert_eq!(st.on_play_pause_key_up(), HoldKeyOutcome::RestoreSpeed(2.0));

        // Focus loss mid-hold (before 500ms) cancels without toggling play/pause
        st.on_play_pause_key_down(3_000, 1.0);
        assert_eq!(st.hold_boost_deadline_ms(), Some(3_500));
        assert_eq!(st.cancel_hold_space(), HoldKeyOutcome::None);
        assert_eq!(st.hold_boost_deadline_ms(), None);

        // Focus loss during active 2x boost restores pre-boost speed cleanly
        st.on_play_pause_key_down(4_000, 1.25);
        assert_eq!(
            st.poll_hold_boost(4_500, 1.25),
            HoldKeyOutcome::ApplyTemporarySpeed(2.0)
        );
        assert_eq!(st.hold_boost_deadline_ms(), None);
        assert_eq!(st.cancel_hold_space(), HoldKeyOutcome::RestoreSpeed(1.25));
    }

    #[test]
    fn relative_seek_accumulates_and_resets_on_flip_or_timeout() {
        let mut st = ControlsState::default();
        let (p1, off1) = st.compute_relative_seek(30_000, 120_000, 10_000, 1_000);
        assert_eq!((p1, off1), (40_000, 10_000));

        let (p2, off2) = st.compute_relative_seek(40_000, 120_000, 10_000, 1_400);
        assert_eq!((p2, off2), (50_000, 20_000));

        // Direction flip resets anchor
        let (p3, off3) = st.compute_relative_seek(50_000, 120_000, -10_000, 1_600);
        assert_eq!((p3, off3), (40_000, -10_000));

        // Clamping at boundaries
        let (p4, _) = st.compute_relative_seek(115_000, 120_000, 20_000, 5_000);
        assert_eq!(p4, 120_000);
    }
}
