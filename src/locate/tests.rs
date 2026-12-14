//! The tests for the locator's rules.

use super::*;
use proptest::prelude::*;

const MEDIUM: Params = Params { window_ms: 600, turns: 4, step_px: 40, path_px: 800 };

/// Feed a run of points, `gap` ms apart from `from`, and say whether any completed a shake.
fn shaken(shake: &mut Shake, params: Params, points: &[(i32, i32)], from: u32, gap: u32) -> bool {
    points.iter().enumerate().any(|(i, p)| shake.feed(params, *p, from.wrapping_add(i as u32 * gap), false, false))
}

/// A zigzag along x: `count` points, alternating 0 and `reach`.
fn zigzag(count: usize, reach: i32) -> Vec<(i32, i32)> {
    (0..count).map(|i| (if i % 2 == 0 { 0 } else { reach }, 300)).collect()
}

#[test]
fn a_quick_shake_is_found_at_every_sensitivity() {
    for s in [Sensitivity::Low, Sensitivity::Medium, Sensitivity::High] {
        assert!(shaken(&mut Shake::new(), s.params(), &zigzag(16, 120), 1000, 30), "{s:?}");
    }
}

#[test]
fn a_shake_up_and_down_is_found_too() {
    let up_down: Vec<(i32, i32)> = (0..16).map(|i| (500, if i % 2 == 0 { 0 } else { 120 })).collect();
    assert!(shaken(&mut Shake::new(), MEDIUM, &up_down, 0, 30));
}

#[test]
fn a_slow_drag_or_a_straight_sweep_is_not_a_shake() {
    let drag: Vec<(i32, i32)> = (0..200).map(|i| (i * 3, 100)).collect();
    assert!(!shaken(&mut Shake::new(), MEDIUM, &drag, 0, 16));
    let sweep: Vec<(i32, i32)> = (0..30).map(|i| (i * 100, i * 40)).collect();
    assert!(!shaken(&mut Shake::new(), MEDIUM, &sweep, 0, 16));
}

#[test]
fn a_slow_wiggle_is_not_a_shake() {
    // The turns are there, but spread over seconds, so no window holds enough of them.
    assert!(!shaken(&mut Shake::new(), MEDIUM, &zigzag(16, 120), 0, 400));
}

#[test]
fn a_small_tremble_is_not_a_shake() {
    assert!(!shaken(&mut Shake::new(), MEDIUM, &zigzag(40, 10), 0, 15));
}

#[test]
fn a_higher_sensitivity_takes_less() {
    let gentle = zigzag(10, 50);
    assert!(!shaken(&mut Shake::new(), Sensitivity::Low.params(), &gentle, 0, 30));
    assert!(shaken(&mut Shake::new(), Sensitivity::High.params(), &gentle, 0, 30));
}

#[test]
fn moves_of_seams_own_and_moves_with_a_button_down_are_left_out() {
    for (own, dragging) in [(true, false), (false, true)] {
        let mut shake = Shake::new();
        let any = zigzag(30, 120).iter().enumerate().any(|(i, p)| shake.feed(MEDIUM, *p, i as u32 * 20, own, dragging));
        assert!(!any, "own {own}, dragging {dragging}");
    }
}

#[test]
fn an_own_move_in_the_middle_starts_the_look_over() {
    let mut shake = Shake::new();
    let points = zigzag(8, 120);
    assert!(!shaken(&mut shake, MEDIUM, &points[..6], 0, 30));
    assert!(!shake.feed(MEDIUM, (0, 0), 200, true, false));
    // Too few moves left to be a shake.
    assert!(!shaken(&mut shake, MEDIUM, &points[..3], 230, 30));
}

#[test]
fn one_shake_is_one_cue_until_the_cooldown_has_passed() {
    let mut shake = Shake::new();
    assert!(shaken(&mut shake, MEDIUM, &zigzag(16, 120), 0, 30));
    // Still shaking, right after.
    assert!(!shaken(&mut shake, MEDIUM, &zigzag(16, 120), 500, 30));
    assert!(shaken(&mut shake, MEDIUM, &zigzag(16, 120), 500 + COOLDOWN_MS, 30));
}

#[test]
fn the_hooks_clock_wrapping_round_does_not_break_it() {
    let from = u32::MAX - 200;
    assert!(shaken(&mut Shake::new(), MEDIUM, &zigzag(16, 120), from, 30));
}

#[test]
fn the_ring_never_grows_past_its_size() {
    let mut shake = Shake::new();
    for i in 0..10_000u32 {
        // Slow enough that nothing is old, and never far enough to turn.
        shake.feed(MEDIUM, (i as i32 % 3, 0), i / 100, false, false);
        assert!(shake.len <= SAMPLES);
    }
}

proptest! {
    #[test]
    fn any_stream_is_taken_without_a_panic(moves in prop::collection::vec((-5000i32..5000, -5000i32..5000, 0u32..100), 0..300)) {
        let mut shake = Shake::new();
        let mut time = u32::MAX - 1000;
        for (x, y, gap) in moves {
            time = time.wrapping_add(gap);
            shake.feed(MEDIUM, (x, y), time, false, false);
            prop_assert!(shake.len <= SAMPLES);
        }
    }

    #[test]
    fn a_straight_line_is_never_a_shake(step in 1i32..200, gap in 1u32..50) {
        let line: Vec<(i32, i32)> = (0..100).map(|i| (i * step, 0)).collect();
        prop_assert!(!shaken(&mut Shake::new(), Sensitivity::High.params(), &line, 0, gap));
    }
}

#[test]
fn the_locator_closes_in_stays_and_fades_out() {
    let start = locator_frame(0, 1500, true).unwrap();
    assert_eq!((start.scale, start.alpha), (1.5, 0.0));
    let held = locator_frame(700, 1500, true).unwrap();
    assert_eq!((held.scale, held.alpha), (1.0, 1.0));
    let leaving = locator_frame(1500 - 150, 1500, true).unwrap();
    assert!(leaving.alpha > 0.0 && leaving.alpha < 1.0);
    assert_eq!(locator_frame(1500, 1500, true), None);
}

#[test]
fn the_locator_with_no_animation_is_whole_until_it_is_gone() {
    for at in [0, 1, 700, 1499] {
        assert_eq!(locator_frame(at, 1500, false), Some(Frame { scale: 1.0, alpha: 1.0 }));
    }
    assert_eq!(locator_frame(1500, 1500, false), None);
}

#[test]
fn a_short_stay_still_leaves_time_to_come_in_and_go() {
    for at in 0..300 {
        let frame = locator_frame(at, 300, true).unwrap();
        assert!((0.0..=1.0).contains(&frame.alpha), "{at}: {frame:?}");
    }
}

#[test]
fn a_ripple_spreads_and_fades_and_ends() {
    let first = ripple_frame(0, true).unwrap();
    let late = ripple_frame(RIPPLE_MS - 1, true).unwrap();
    assert!(first.scale < late.scale && first.alpha > late.alpha);
    assert!(late.scale <= 1.0);
    assert_eq!(ripple_frame(RIPPLE_MS, true), None);
}

#[test]
fn a_ripple_with_no_animation_is_one_still_ring_for_a_moment() {
    let still = ripple_frame(0, false);
    assert_eq!(still, ripple_frame(STATIC_RIPPLE_MS - 1, false));
    assert!(still.is_some());
    assert_eq!(ripple_frame(STATIC_RIPPLE_MS, false), None);
}

#[test]
fn a_ring_covers_its_band_and_a_disc_its_inside() {
    assert_eq!(ring_coverage(50.0, 50.0, 4.0), 1.0);
    assert_eq!(ring_coverage(0.0, 50.0, 4.0), 0.0);
    assert_eq!(ring_coverage(80.0, 50.0, 4.0), 0.0);
    let edge = ring_coverage(52.0, 50.0, 4.0);
    assert!(edge > 0.0 && edge < 1.0);
    assert_eq!(disc_coverage(0.0, 50.0), 1.0);
    assert_eq!(disc_coverage(60.0, 50.0), 0.0);
}

#[test]
fn settings_read_names_and_fall_back_to_the_middle_one() {
    let odd = LocateSettings {
        sensitivity: "x".into(),
        look: "x".into(),
        size: "x".into(),
        time: "x".into(),
        ..Default::default()
    };
    assert_eq!(odd.sensitivity_kind(), Sensitivity::Medium);
    assert_eq!(odd.look_kind(), Look::Ring);
    assert_eq!((odd.diameter_px(), odd.show_ms()), (160, 1500));
    let big = LocateSettings { size: "large".into(), time: "long".into(), look: "dim".into(), ..Default::default() };
    assert_eq!((big.diameter_px(), big.show_ms(), big.look_kind()), (256, 3000, Look::Dim));
}

#[test]
fn nothing_is_on_until_it_is_turned_on() {
    let settings = LocateSettings::default();
    assert!(!settings.shake && !settings.after_jump && !settings.ripple);
    assert_eq!(settings.watching_shake(), None);
    assert_eq!(LocateSettings { shake: true, ..Default::default() }.watching_shake(), Some(Sensitivity::Medium));
}

#[test]
fn a_sensitivity_survives_the_trip_through_its_code() {
    for s in [Sensitivity::Low, Sensitivity::Medium, Sensitivity::High] {
        assert_eq!(Sensitivity::from_code(s.code()), Some(s));
    }
    assert_eq!(Sensitivity::from_code(0), None);
}

/// A hard shake sampled at `hz`: strokes of 150 px at 2.5 px/ms, back and forth, `strokes` of them.
fn shake_at(hz: u32, strokes: u32) -> Vec<((i32, i32), u32)> {
    let gap = 1000 / hz;
    let stroke_ms = 60;
    (0..strokes * stroke_ms / gap)
        .map(|i| {
            let t = i * gap;
            let (n, into) = (t / stroke_ms, t % stroke_ms);
            let along = (into as f32 * 2.5) as i32;
            ((if n % 2 == 0 { along } else { 150 - along }, 300), t)
        })
        .collect()
}

fn found(params: Params, moves: &[((i32, i32), u32)], from: u32) -> bool {
    let mut shake = Shake::new();
    moves.iter().any(|(p, t)| shake.feed(params, *p, from.wrapping_add(*t), false, false))
}

#[test]
fn a_hard_shake_is_found_at_every_polling_rate_and_sensitivity() {
    for hz in [125, 250, 500, 1000] {
        for s in [Sensitivity::Low, Sensitivity::Medium, Sensitivity::High] {
            assert!(found(s.params(), &shake_at(hz, 10), 5000), "{hz} Hz, {s:?}");
        }
    }
}

#[test]
fn a_slow_wiggle_and_a_sweep_are_not_found_at_a_high_polling_rate() {
    for hz in [125, 1000] {
        let gap = 1000 / hz;
        // Turns every 400 ms: too slow for any window.
        let wiggle: Vec<_> =
            (0..4000 / gap).map(|i| (((if (i * gap / 400) % 2 == 0 { 0 } else { 150 }), 300), i * gap)).collect();
        assert!(!found(Sensitivity::High.params(), &wiggle, 0), "{hz} Hz wiggle");
        let sweep: Vec<_> = (0..3000 / gap).map(|i| ((i as i32 * gap as i32 * 3, 0), i * gap)).collect();
        assert!(!found(Sensitivity::High.params(), &sweep, 0), "{hz} Hz sweep");
    }
}

#[test]
fn the_window_is_the_clock_not_a_count_of_moves() {
    // 1000 Hz for a second: far more moves than the ring holds, and it still never overruns.
    let mut shake = Shake::new();
    for t in 0..1000u32 {
        shake.feed(MEDIUM, (t as i32 % 7, 0), t, false, false);
        assert!(shake.len <= SAMPLES);
    }
}
