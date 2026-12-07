//! The floating fractional read head, unified for **live** (moving write cursor)
//! and **frozen** (parked cursor) playback via an AGE model (VS-INTERP,
//! VS-LOOP-WINDOW, VS-RATE).
//!
//! `age` = how many frames behind the live write cursor the read is. Each render
//! frame the write cursor moves forward by `dr` (1 while recording, 0 while frozen)
//! and the read moves forward by `rate`, so `age += dr - rate`, wrapped into the
//! loop window `[0, len)`. The Read observes `dr` as `record_index - prev`, so
//! **freeze is implicit** — it never needs to know the Write's Send. Two useful
//! cases fall out with no special-casing:
//!   - live, rate=1 ⇒ `dr - rate = 0` ⇒ age constant ⇒ a fixed-length delay.
//!   - frozen (dr=0), rate=r ⇒ age moves at `-r` ⇒ the captured loop plays at r
//!     (reverse if r<0, freeze-frame if r=0), wrapping every `len`.

/// Four ring layers to fetch + the blend weight, for a Catmull-Rom cubic across
/// the read position (VS-INTERP): `out = catmull(prev, layer0, layer1, next, frac)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub prev: u32,
    pub layer0: u32,
    pub layer1: u32,
    pub next: u32,
    pub frac: f32,
}

#[inline]
fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

/// Advance the read `age` by one render frame.
/// - `dr`   — how far the write cursor moved this frame (`record_index - prev`;
///   1 while recording, 0 while frozen).
/// - `rate` — playback speed: `>1` faster, `0<r<1` slower, `0` freeze-frame,
///   `<0` reverse.
///
/// `age` changes by `dr - rate`, wrapped into the loop window `[0, len)`.
/// Non-finite inputs reset cleanly to `0.0` rather than poisoning the accumulator.
pub fn advance_age(age: f64, dr: f64, rate: f64, len: u32) -> f64 {
    let len_f = len.max(1) as f64;
    let sum = finite_or(age, 0.0) + finite_or(dr, 0.0) - finite_or(rate, 0.0);
    finite_or(sum.rem_euclid(len_f), 0.0)
}

/// The `age` a Free-mode read parks at for an `len`-frame loop (VS-ANCHOR).
pub fn anchor_age(len: u32) -> f64 {
    (len.max(1) - 1) as f64
}

/// Resolve the read to four ring layers + cubic interpolation weight.
/// - `record_index` — the write cursor (`vc_record_index`).
/// - `age`   — frames behind the live cursor (already advanced; wrapped here too).
/// - `warp`  — Doppler offset in frames; positive = newer (less age).
/// - `len`   — loop window length; `depth` — ring depth.
pub fn sample_age(record_index: u64, age: f64, warp: f64, len: u32, depth: u32) -> Sample {
    let len = len.max(1);
    let depth = depth.max(1);
    let safe_age = finite_or(age, 0.0);
    let safe_warp = finite_or(warp, 0.0);
    let e = finite_or((safe_age - safe_warp).rem_euclid(len as f64), 0.0);
    let a0 = e.floor();
    let frac = ((e - a0) as f32).clamp(0.0, 1.0);
    let l = len as i128;
    let base = (a0 as i128).rem_euclid(l);
    let age_prev = (base - 1).rem_euclid(l);
    let age0 = base;
    let age1 = (base + 1).rem_euclid(l);
    let age_next = (base + 2).rem_euclid(l);
    let layer = |a: i128| ((record_index as i128 - a).rem_euclid(depth as i128)) as u32;
    Sample {
        prev: layer(age_prev),
        layer0: layer(age0),
        layer1: layer(age1),
        next: layer(age_next),
        frac,
    }
}

/// Advance the confined-loop play head by `rate` frames, wrapped into `[0, len)`.
pub fn advance_head(head: f64, rate: f64, len: u32) -> f64 {
    let len_f = len.max(1) as f64;
    let sum = finite_or(head, 0.0) + finite_or(rate, 0.0);
    finite_or(sum.rem_euclid(len_f), 0.0)
}

/// Confined-loop read (Confine mode): a FIXED window of `len` slots at ring layers
/// `[0, len)`, sampled at float position `pos` (wraps mod len) with cubic
/// (Catmull-Rom) interpolation, wrapping across the seam.
pub fn sample_confined(pos: f64, len: u32, depth: u32) -> Sample {
    let len = len.max(1);
    let depth = depth.max(1);
    let w = finite_or(finite_or(pos, 0.0).rem_euclid(len as f64), 0.0);
    let i0 = w.floor();
    let frac = ((w - i0) as f32).clamp(0.0, 1.0);
    let i = i0 as i64;
    let n = len as i64;
    let slot = |k: i64| ((i + k).rem_euclid(n) as u32) % depth;
    Sample {
        prev: slot(-1),
        layer0: slot(0),
        layer1: slot(1),
        next: slot(2),
        frac,
    }
}

/// The integer slot the confined play head sits on — the slot the Write records
/// back into (Confine mode).
pub fn confined_slot(head: f64, len: u32) -> u32 {
    let len = len.max(1);
    let wrapped = finite_or(finite_or(head, 0.0).rem_euclid(len as f64), 0.0);
    (wrapped.floor() as u32) % len
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_age_is_top_of_the_window() {
        assert_eq!(anchor_age(30), 29.0);
        assert_eq!(anchor_age(1), 0.0);
        assert_eq!(anchor_age(0), 0.0);
    }

    #[test]
    fn seeded_age_holds_at_rate_one() {
        for len in [1u32, 2, 7, 30, 60] {
            let a = anchor_age(len);
            assert!((advance_age(a, 1.0, 1.0, len) - a).abs() < 1e-9, "len {len}");
        }
    }

    #[test]
    fn seeded_age_reads_the_oldest_frame_in_the_window() {
        let s = sample_age(100, anchor_age(8), 0.0, 8, 61);
        assert_eq!(s.layer0, (100 - 7) % 61);
        assert_eq!(s.layer1, 100 % 61);
        assert_eq!(s.frac, 0.0);
    }

    #[test]
    fn round_trip_slot_never_aliases_the_write_at_max_len() {
        let (depth, len, r) = (61u32, 60u32, 1000u64);
        let read = sample_age(r, anchor_age(len), 0.0, len, depth).layer0;
        let write = ((r + 1) % depth as u64) as u32;
        assert_ne!(read, write);
    }

    #[test]
    fn cubic_taps_are_four_consecutive_ages() {
        let s = sample_age(100, 2.25, 0.0, 8, 240);
        assert_eq!(s.prev, 99);
        assert_eq!(s.layer0, 98);
        assert_eq!(s.layer1, 97);
        assert_eq!(s.next, 96);
        assert!((s.frac - 0.25).abs() < 1e-6);
    }

    #[test]
    fn cubic_outer_taps_wrap_at_the_seam() {
        let s = sample_age(100, 7.5, 0.0, 8, 240);
        assert_eq!(s.prev, 94);
        assert_eq!(s.layer0, 93);
        assert_eq!(s.layer1, 100);
        assert_eq!(s.next, 99);
    }

    #[test]
    fn confined_cubic_taps_wrap_within_window() {
        let s = sample_confined(7.5, 8, 240);
        assert_eq!(s.prev, 6);
        assert_eq!(s.layer0, 7);
        assert_eq!(s.layer1, 0);
        assert_eq!(s.next, 1);
        let s = sample_confined(0.5, 8, 240);
        assert_eq!(s.prev, 7);
        assert_eq!(s.layer0, 0);
        assert_eq!(s.layer1, 1);
        assert_eq!(s.next, 2);
    }

    #[test]
    fn degenerate_window_aliases_every_tap() {
        let s = sample_confined(0.0, 1, 240);
        assert_eq!((s.prev, s.layer0, s.layer1, s.next), (0, 0, 0, 0));
        assert!(s.frac.abs() < 1e-6);
    }

    #[test]
    fn confined_window_maps_to_low_layers() {
        let s = sample_confined(2.25, 8, 240);
        assert_eq!(s.layer0, 2);
        assert_eq!(s.layer1, 3);
        assert!((s.frac - 0.25).abs() < 1e-6);
    }

    #[test]
    fn confined_seam_wraps_within_window() {
        let s = sample_confined(7.5, 8, 240);
        assert_eq!(s.layer0, 7);
        assert_eq!(s.layer1, 0);
    }

    #[test]
    fn confined_head_advances_and_wraps() {
        let h = advance_head(7.5, 1.0, 8);
        assert!((h - 0.5).abs() < 1e-9);
        assert_eq!(confined_slot(7.5, 8), 7);
        assert_eq!(confined_slot(0.2, 8), 0);
    }

    #[test]
    fn confined_reverse_head_wraps() {
        let h = advance_head(0.5, -1.0, 8);
        assert!((h - 7.5).abs() < 1e-9);
    }

    #[test]
    fn newest_frame_at_age_zero() {
        let s = sample_age(100, 0.0, 0.0, 8, 240);
        assert_eq!(s.layer0, 100);
        assert_eq!(s.frac, 0.0);
    }

    #[test]
    fn fractional_age_blends_two_adjacent_frames() {
        let s = sample_age(100, 2.5, 0.0, 8, 240);
        assert_eq!(s.layer0, 98);
        assert_eq!(s.layer1, 97);
        assert!((s.frac - 0.5).abs() < 1e-6);
    }

    #[test]
    fn seam_blends_oldest_back_to_newest() {
        let s = sample_age(100, 7.5, 0.0, 8, 240);
        assert_eq!(s.layer0, 93);
        assert_eq!(s.layer1, 100);
        assert!((s.frac - 0.5).abs() < 1e-6);
    }

    #[test]
    fn ring_wraps_modulo_depth() {
        let s = sample_age(3, 5.0, 0.0, 8, 240);
        assert_eq!(s.layer0, (240 + 3 - 5) as u32);
    }

    #[test]
    fn warp_shifts_toward_newer() {
        let s = sample_age(100, 3.0, 1.0, 8, 240);
        assert_eq!(s.layer0, 98);
    }

    #[test]
    fn live_rate_one_holds_constant_age() {
        let a = advance_age(3.0, 1.0, 1.0, 8);
        assert!((a - 3.0).abs() < 1e-9);
    }

    #[test]
    fn frozen_forward_playback_decreases_age() {
        let a = advance_age(0.0, 0.0, 1.0, 8);
        assert!((a - 7.0).abs() < 1e-9);
    }

    #[test]
    fn frozen_reverse_increases_age() {
        let a = advance_age(6.0, 0.0, -1.0, 8);
        assert!((a - 7.0).abs() < 1e-9);
    }

    #[test]
    fn freeze_frame_holds_age_when_frozen() {
        assert!((advance_age(2.3, 0.0, 0.0, 8) - 2.3).abs() < 1e-9);
    }

    #[test]
    fn frozen_forward_completes_a_loop() {
        let mut age = 0.0;
        let seen: Vec<u32> = (0..4)
            .map(|_| {
                let l0 = sample_age(100, age, 0.0, 4, 240).layer0;
                age = advance_age(age, 0.0, 1.0, 4);
                l0
            })
            .collect();
        assert_eq!(seen, vec![100, 97, 98, 99]);
    }

    #[test]
    fn nan_and_inf_inputs_recover_to_finite_samples() {
        assert!(advance_age(f64::NAN, 1.0, 1.0, 8).is_finite());
        assert!(advance_age(2.0, f64::INFINITY, -1.0, 8).is_finite());
        assert!(advance_head(f64::NAN, 1.0, 8).is_finite());
        assert!(advance_head(1.0, f64::NEG_INFINITY, 8).is_finite());
        assert_eq!(confined_slot(f64::NAN, 8), 0);

        let sa = sample_age(100, f64::NAN, f64::INFINITY, 8, 61);
        assert!(sa.frac.is_finite());
        assert!(sa.layer0 < 61 && sa.layer1 < 61 && sa.prev < 61 && sa.next < 61);

        let sc = sample_confined(f64::NAN, 8, 61);
        assert!(sc.frac.is_finite());
        assert!(sc.layer0 < 61 && sc.layer1 < 61 && sc.prev < 61 && sc.next < 61);
    }
}
