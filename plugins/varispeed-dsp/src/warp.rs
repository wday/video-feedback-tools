//! Bar-phase-locked Doppler warp (VS-DOPPLER, requirements §7).
//!
//! A sinusoidal offset added to the read position. Driven by Resolume's
//! `host_beat.barPhase` (0..1 per bar), so the wobble is rhythmic, repeatable, and
//! re-syncs each bar.

use std::f32::consts::TAU;

/// Doppler offset in frames. Non-finite inputs return `0.0`.
pub fn warp_offset(
    bar_phase: f32,
    warp_rate_beats: f32,
    beats_per_bar: f32,
    depth_frames: f32,
) -> f32 {
    if !bar_phase.is_finite()
        || !warp_rate_beats.is_finite()
        || !beats_per_bar.is_finite()
        || !depth_frames.is_finite()
        || warp_rate_beats <= 0.0
        || depth_frames == 0.0
        || beats_per_bar <= 0.0
    {
        return 0.0;
    }
    let cycles_per_bar = beats_per_bar / warp_rate_beats;
    if !cycles_per_bar.is_finite() {
        return 0.0;
    }
    let phase = (bar_phase * cycles_per_bar).fract();
    let out = depth_frames * (TAU * phase).sin();
    if out.is_finite() {
        out
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-4;

    #[test]
    fn zero_at_bar_start() {
        assert!(warp_offset(0.0, 0.5, 4.0, 10.0).abs() < EPS);
    }

    #[test]
    fn peak_at_quarter_cycle() {
        let v = warp_offset(1.0 / 32.0, 0.5, 4.0, 10.0);
        assert!((v - 10.0).abs() < EPS, "got {v}");
    }

    #[test]
    fn trough_at_three_quarter_cycle() {
        let v = warp_offset(3.0 / 32.0, 0.5, 4.0, 10.0);
        assert!((v + 10.0).abs() < EPS, "got {v}");
    }

    #[test]
    fn one_full_cycle_per_eighth_returns_to_zero() {
        assert!(warp_offset(1.0 / 8.0, 0.5, 4.0, 10.0).abs() < EPS);
    }

    #[test]
    fn disabled_when_rate_or_depth_zero_or_non_finite() {
        assert_eq!(warp_offset(0.3, 0.0, 4.0, 10.0), 0.0);
        assert_eq!(warp_offset(0.3, 0.5, 4.0, 0.0), 0.0);
        assert_eq!(warp_offset(0.3, 0.5, 0.0, 10.0), 0.0);
        assert_eq!(warp_offset(f32::NAN, 0.5, 4.0, 10.0), 0.0);
        assert_eq!(warp_offset(0.3, f32::NAN, 4.0, 10.0), 0.0);
        assert_eq!(warp_offset(0.3, 0.5, 4.0, f32::INFINITY), 0.0);
    }

    #[test]
    fn amplitude_bounded_by_depth() {
        for i in 0..64 {
            let ph = i as f32 / 64.0;
            let v = warp_offset(ph, 0.5, 4.0, 7.0);
            assert!(v.abs() <= 7.0 + EPS);
        }
    }
}
