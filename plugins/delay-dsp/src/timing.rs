//! Delay-time conversion: the Write's Time controls -> a delay in frames.
//!
//! Mirrors `delay-write::DelayWrite::compute_delay_frames` (requirements
//! `WRITE-PARAM-TIME`). Pure arithmetic given the resolved inputs (BPM, the
//! estimated FPS, and the raw control values), so every branch — including the
//! `BPM <= 0` fallback, non-finite inputs, rounding, and `max_frames == 0` clamp
//! — is unit-testable.

/// How the tape length is specified. Mirrors `delay-write::params::SyncMode`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SyncMode {
    Subdivision,
    Ms,
    Frames,
}

fn round_and_clamp_frames(raw_frames: f32, max_frames: u32) -> u32 {
    if !raw_frames.is_finite() || raw_frames <= 1.0 {
        1
    } else if raw_frames >= max_frames as f32 {
        max_frames
    } else {
        (raw_frames.round() as u32).clamp(1, max_frames)
    }
}

/// Convert the Time controls to a delay in frames, clamped to `1..=max_frames.max(1)`.
/// `max_frames` is `dc_buffer_depth()` (120) in the Write; delay-core then clamps
/// the effective loop length to `1..=119` (requirements `WRITE-PARAM-TIME`,
/// `CORE-DEPTH`).
///
/// - `Subdivision`: `round(subdivision_beats * (60 / bpm) * fps)`. If `bpm <= 0`
///   or non-finite, the result is `min(30, max_frames)` (the subdivision is ignored).
/// - `Ms`: `round((delay_ms / 1000) * fps)`.
/// - `Frames`: `frames_raw`, used directly.
pub fn delay_frames(
    mode: SyncMode,
    subdivision_beats: f32,
    delay_ms: f32,
    frames_raw: u32,
    bpm: f32,
    fps: f32,
    max_frames: u32,
) -> u32 {
    let max_frames = max_frames.max(1);
    let safe_fps = if fps.is_finite() && fps > 0.0 {
        fps
    } else {
        60.0
    };

    match mode {
        SyncMode::Subdivision => {
            if !bpm.is_finite()
                || bpm <= 0.0
                || !subdivision_beats.is_finite()
                || subdivision_beats <= 0.0
            {
                return 30u32.min(max_frames);
            }
            let beat_duration = 60.0 / bpm;
            let delay_secs = subdivision_beats * beat_duration;
            round_and_clamp_frames(delay_secs * safe_fps, max_frames)
        }
        SyncMode::Ms => {
            if !delay_ms.is_finite() || delay_ms <= 0.0 {
                return 1;
            }
            let delay_secs = delay_ms / 1000.0;
            round_and_clamp_frames(delay_secs * safe_fps, max_frames)
        }
        SyncMode::Frames => frames_raw.clamp(1, max_frames),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX: u32 = 120; // dc_buffer_depth()

    #[test]
    fn frames_mode_is_passthrough_clamped() {
        assert_eq!(delay_frames(SyncMode::Frames, 0.0, 0.0, 30, 120.0, 60.0, MAX), 30);
        assert_eq!(delay_frames(SyncMode::Frames, 0.0, 0.0, 0, 120.0, 60.0, MAX), 1);
        assert_eq!(delay_frames(SyncMode::Frames, 0.0, 0.0, 999, 120.0, 60.0, MAX), MAX);
    }

    #[test]
    fn ms_mode_rounds_to_frames() {
        assert_eq!(delay_frames(SyncMode::Ms, 0.0, 500.0, 0, 120.0, 60.0, MAX), 30);
        assert_eq!(delay_frames(SyncMode::Ms, 0.0, 2000.0, 0, 120.0, 60.0, MAX), 120);
        assert_eq!(delay_frames(SyncMode::Ms, 0.0, 16.0, 0, 120.0, 60.0, MAX), 1);
    }

    #[test]
    fn subdivision_mode_uses_bpm_and_fps() {
        assert_eq!(delay_frames(SyncMode::Subdivision, 1.0, 0.0, 0, 120.0, 60.0, MAX), 30);
        assert_eq!(delay_frames(SyncMode::Subdivision, 4.0, 0.0, 0, 120.0, 60.0, MAX), 120);
        assert_eq!(delay_frames(SyncMode::Subdivision, 1.0, 0.0, 0, 120.0, 30.0, MAX), 15);
    }

    #[test]
    fn subdivision_bpm_zero_falls_back_to_30() {
        assert_eq!(delay_frames(SyncMode::Subdivision, 16.0, 0.0, 0, 0.0, 60.0, MAX), 30);
        assert_eq!(delay_frames(SyncMode::Subdivision, 0.25, 0.0, 0, -5.0, 60.0, MAX), 30);
        assert_eq!(delay_frames(SyncMode::Subdivision, 1.0, 0.0, 0, 0.0, 60.0, 10), 10);
    }

    #[test]
    fn result_is_clamped_into_range() {
        assert_eq!(delay_frames(SyncMode::Subdivision, 16.0, 0.0, 0, 60.0, 60.0, MAX), MAX);
        assert!(delay_frames(SyncMode::Ms, 0.0, 1.0, 0, 120.0, 60.0, MAX) >= 1);
    }

    #[test]
    fn zero_max_frames_and_non_finite_inputs_never_panic() {
        assert_eq!(delay_frames(SyncMode::Frames, 0.0, 0.0, 10, 120.0, 60.0, 0), 1);
        assert_eq!(delay_frames(SyncMode::Subdivision, 1.0, 0.0, 0, f32::NAN, 60.0, MAX), 30);
        assert_eq!(delay_frames(SyncMode::Subdivision, f32::NAN, 0.0, 0, 120.0, 60.0, MAX), 30);
        assert_eq!(delay_frames(SyncMode::Subdivision, 1.0, 0.0, 0, 120.0, f32::NAN, MAX), 30);
        assert_eq!(delay_frames(SyncMode::Ms, 0.0, f32::NAN, 0, 120.0, 60.0, MAX), 1);
        assert_eq!(delay_frames(SyncMode::Ms, 0.0, f32::INFINITY, 0, 120.0, 60.0, MAX), 1);
    }
}
