//! The tests for Jump's rules.

use super::*;
use proptest::prelude::*;

fn screen(number: u32, rect: Rect) -> Screen {
    Screen { number, id: format!("M/{number}"), name: format!("Screen {number}"), rect, primary: false, mm: None }
}

/// Main 2560x1440 at the origin, a 1080x1920 portrait screen to its left and above.
fn desk() -> Vec<Screen> {
    vec![
        screen(1, Rect::new(-1080, -240, 1080, 1920)),
        Screen { primary: true, ..screen(2, Rect::new(0, 0, 2560, 1440)) },
    ]
}

fn rects_of(screens: &[Screen]) -> Vec<Rect> {
    screens.iter().map(|s| s.rect).collect()
}

fn clip(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    Rect { left, top, right, bottom }
}

/// Windows' own reading of a virtual-desk position, as `virtual_desk_norm` assumes it.
fn from_norm(n: i32, origin: i32, size: i32) -> i32 {
    origin + (i64::from(n) * i64::from(size) / 65536) as i32
}

#[test]
fn mirrored_screens_keep_the_first() {
    let r = Rect::new(0, 0, 1920, 1080);
    let kept = dedupe(vec![screen(1, r), screen(2, Rect::new(1920, 0, 1920, 1080)), screen(3, r)]);
    assert_eq!(kept.iter().map(|s| s.number).collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn far_apart_screens_come_within_a_tenth_of_the_widest() {
    // A virtual display set 20000 px off to the right and below.
    let rects = [Rect::new(0, 0, 2560, 1440), Rect::new(2560, 0, 1920, 1080), Rect::new(24000, 9000, 1920, 1080)];
    let s = squeeze(&rects);
    // Screens that touch keep touching, and every size stays.
    assert_eq!(s[0], rects[0]);
    assert_eq!(s[1], rects[1]);
    assert_eq!(s[2], Rect::new(2560 + 1920 + 256, 1440 + 256, 1920, 1080));
}

#[test]
fn screens_stacked_far_apart_come_together_downwards() {
    let rects = [Rect::new(0, 0, 1920, 1080), Rect::new(0, 1080, 1920, 1080), Rect::new(0, 9000, 1920, 1080)];
    let s = squeeze(&rects);
    assert_eq!(&s[..2], &rects[..2]);
    assert_eq!(s[2], Rect::new(0, 2160 + 192, 1920, 1080));
}

#[test]
fn a_screen_far_above_and_left_comes_within_the_gap_on_both_axes() {
    let rects = [Rect::new(0, 0, 2560, 1440), Rect::new(-30_000, -20_000, 1920, 1080)];
    let s = squeeze(&rects);
    assert_eq!(s[1], rects[1]);
    assert_eq!((s[0].width(), s[0].height()), (2560, 1440));
    assert_eq!(s[0].left - s[1].right, 256);
    assert_eq!(s[0].top - s[1].bottom, 256);
}

#[test]
fn a_gap_on_one_axis_leaves_the_other_alone() {
    // Apart across, overlapping down: only the run across shrinks.
    let rects = [Rect::new(0, 0, 1920, 1080), Rect::new(10_000, 200, 1920, 1080)];
    assert_eq!(squeeze(&rects)[1], Rect::new(1920 + 192, 200, 1920, 1080));
    // A wide screen below covers the run across, so only the run down shrinks, to a tenth of it.
    let rects = [Rect::new(0, 0, 1920, 1080), Rect::new(10_000, 0, 1920, 1080), Rect::new(0, 9000, 12_000, 1000)];
    let s = squeeze(&rects);
    assert_eq!(&s[..2], &rects[..2]);
    assert_eq!(s[2], Rect::new(0, 1080 + 1200, 12_000, 1000));
}

#[test]
fn a_rounding_overlap_on_the_desk_layout_goes_to_the_first_screen() {
    let mut screens = desk();
    screens[0].mm = Some([0.0, 0.0, 300.4, 200.0]);
    screens[1].mm = Some([300.0, 0.0, 300.0, 200.0]);
    let p = lay_out(&screens, Layout::Desk, Frame::default(), (1600, 1200));
    let (a, b) = (p.thumbs[0].outer, p.thumbs[1].outer);
    assert!(a.right > b.left, "the layout overlaps by rounding: {a:?} {b:?}");
    assert_eq!(hit(&p.thumbs, (b.left, 10)), Some(0));
    assert_eq!(hit(&p.thumbs, (a.right, 10)), Some(1));
}

#[test]
fn a_mirrored_screen_number_goes_to_the_kept_screen_in_its_place() {
    let r = Rect::new(0, 0, 1920, 1080);
    let all = [r, r, Rect::new(1920, 0, 1920, 1080)];
    let kept = dedupe(vec![screen(1, all[0]), screen(2, all[1]), screen(3, all[2])]);
    assert_eq!(by_number(&kept, &all, 1), Some(0));
    assert_eq!(by_number(&kept, &all, 2), Some(0));
    assert_eq!(by_number(&kept, &all, 3), Some(1));
    assert_eq!(by_number(&kept, &all, 4), None);
    assert_eq!(by_number(&kept, &all, 0), None);
}

#[test]
fn a_gap_narrower_than_the_cut_stays_as_it_is() {
    let rects = [Rect::new(0, 0, 1920, 1080), Rect::new(1950, 0, 1920, 1080)];
    assert_eq!(squeeze(&rects), rects);
}

#[test]
fn the_desk_layout_falls_back_when_a_screen_has_no_place() {
    let mut screens = desk();
    screens[0].mm = Some([0.0, 0.0, 300.0, 530.0]);
    let p = lay_out(&screens, Layout::Desk, Frame::default(), (1600, 1200));
    assert!(p.fell_back);
    screens[1].mm = Some([310.0, 100.0, 600.0, 340.0]);
    let p = lay_out(&screens, Layout::Desk, Frame::default(), (1600, 1200));
    assert!(!p.fell_back);
    // The desk's mm: 910 wide, 530 tall, scaled alike.
    let (a, b) = (p.thumbs[0].outer, p.thumbs[1].outer);
    assert!(b.left > a.right, "the 10 mm between them shows");
    assert_eq!(p.size.0, 1600);
    assert!(p.size.1 <= 1200);
    // Windows' layout never says it fell back.
    assert!(!lay_out(&screens, Layout::Windows, Frame::default(), (1600, 1200)).fell_back);
}

#[test]
fn the_layout_fits_its_room_with_the_frame_and_keeps_the_shape() {
    let frame = Frame { border: 6, padding: 4, margin: 4, bezel: 15 };
    let p = lay_out(&desk(), Layout::Windows, frame, (1600, 1200));
    assert!(p.size.0 <= 1600 && p.size.1 <= 1200);
    // The desk is 3640 x 1920: wider than the room's shape, so the width fills it.
    assert_eq!(p.size.0, 1600);
    let content = |i: usize| p.thumbs[i].content;
    // The main screen's picture keeps its 16:9 within the rounding and the bezel.
    let (w, h) = (content(1).width() + 30, content(1).height() + 30);
    assert!((f64::from(w) / f64::from(h) - 2560.0 / 1440.0).abs() < 0.02, "{w}x{h}");
    // Each picture is inside its thumbnail by the bezel.
    assert_eq!(p.thumbs[1].content.left, p.thumbs[1].outer.left + 15);
    // Nothing reaches into the border and padding.
    assert!(p.thumbs.iter().all(|t| t.outer.left >= 10 && t.outer.top >= 10));
    assert!(p.thumbs.iter().all(|t| t.outer.right <= p.size.0 - 10 && t.outer.bottom <= p.size.1 - 10));
}

#[test]
fn the_room_is_the_preview_size_or_the_screen_less_a_margin() {
    assert_eq!(room((1600, 1200), Rect::new(0, 0, 3840, 2160)), (1600, 1200));
    assert_eq!(room((1600, 1200), Rect::new(0, 0, 1280, 720)), (1152, 648));
}

#[test]
fn the_window_centres_on_the_pointer_and_stays_on_its_screen() {
    let screen = Rect::new(-1080, -240, 1080, 1920);
    assert_eq!(place((400, 300), (-540, 720), screen), Rect::new(-740, 570, 400, 300));
    // Near the top left corner it moves in.
    assert_eq!(place((400, 300), (-1075, -235), screen), Rect::new(-1080, -240, 400, 300));
    assert_eq!(place((400, 300), (-2, 1675), screen), Rect::new(-400, 1380, 400, 300));
}

#[test]
fn a_pointer_in_a_gap_opens_on_the_nearest_screen() {
    let rects = [Rect::new(0, 0, 1920, 1080), Rect::new(2500, 0, 1920, 1080)];
    assert_eq!(nearest(&rects, (100, 100)), Some(0));
    assert_eq!(nearest(&rects, (2000, 500)), Some(0));
    assert_eq!(nearest(&rects, (2400, 500)), Some(1));
    assert_eq!(nearest(&rects, (3000, -5000)), Some(1));
    assert_eq!(nearest(&[], (0, 0)), None);
}

#[test]
fn a_rounding_overlap_goes_to_the_first_screen() {
    let a = Thumb { outer: Rect { left: 0, top: 0, right: 101, bottom: 50 }, content: Rect::new(0, 0, 101, 50) };
    let b = Thumb { outer: Rect { left: 100, top: 0, right: 200, bottom: 50 }, content: Rect::new(100, 0, 100, 50) };
    assert_eq!(hit(&[a, b], (100, 10)), Some(0));
    assert_eq!(hit(&[a, b], (101, 10)), Some(1));
    assert_eq!(hit(&[a, b], (200, 10)), None);
}

#[test]
fn a_click_maps_to_the_same_share_of_a_screen_with_negative_coordinates() {
    let content = Rect::new(10, 20, 108, 192);
    let screen = Rect::new(-1080, -240, 1080, 1920);
    // The middle of the picture is the middle of the screen.
    assert_eq!(to_desk(content, screen, (64, 116)), (-540, 720));
    // The corners stay 1 px inside.
    assert_eq!(to_desk(content, screen, (10, 20)), (-1079, -239));
    assert_eq!(to_desk(content, screen, (117, 211)), (-10, 1670));
    assert_eq!(to_desk(content, screen, (118, 212)), (-2, 1678));
    // A click on the bezel outside the picture is kept on the screen.
    assert_eq!(to_desk(content, screen, (0, 0)), (-1079, -239));
}

#[test]
fn a_click_on_a_squashed_picture_still_lands_by_share() {
    // A 4K screen whose picture the bezel left at 100x50, not 16:9.
    let content = Rect::new(0, 0, 100, 50);
    let screen = Rect::new(2560, 0, 3840, 2160);
    assert_eq!(to_desk(content, screen, (25, 25)), (2560 + 960, 1080));
}

#[test]
fn keys_pick_screens_by_number_main_and_order() {
    let screens = vec![
        screen(1, Rect::new(-1920, 0, 1920, 1080)),
        Screen { primary: true, ..screen(2, Rect::new(0, 0, 2560, 1440)) },
        screen(3, Rect::new(2560, 0, 1920, 1080)),
    ];
    let jump = |i: usize| Action::Jump { screen: i, to: centre(screens[i].rect) };
    let key = |here, k| on_key(&screens, &rects_of(&screens), here, None, k, false);
    assert_eq!(key(0, Key::Escape), Action::Cancel);
    assert_eq!(key(0, Key::Number(3)), jump(2));
    assert_eq!(key(0, Key::Number(4)), Action::Nothing);
    assert_eq!(key(0, Key::Main), jump(1));
    assert_eq!(key(0, Key::Right), jump(1));
    assert_eq!(key(2, Key::Right), jump(0));
    assert_eq!(key(0, Key::Left), jump(2));
    assert_eq!(key(1, Key::Left), jump(0));
    assert_eq!(key(1, Key::Home), jump(0));
    assert_eq!(key(1, Key::End), jump(2));
    assert_eq!(key(1, Key::Up), Action::Nothing);
    assert_eq!(key(1, Key::Enter), Action::Nothing);
    // A centre is a whole pixel.
    assert_eq!(centre(screens[0].rect), (-960, 540));
}

#[test]
fn a_mirrored_screen_number_key_goes_to_the_kept_screen() {
    let r = Rect::new(0, 0, 1920, 1080);
    let all = [r, Rect::new(1920, 0, 1920, 1080), r];
    let kept = dedupe(vec![screen(1, all[0]), screen(2, all[1]), screen(3, all[2])]);
    let jump = |i: usize| Action::Jump { screen: i, to: centre(kept[i].rect) };
    assert_eq!(on_key(&kept, &all, 1, None, Key::Number(3), false), jump(0));
    assert_eq!(on_key(&kept, &all, 0, None, Key::Number(2), false), jump(1));
    assert_eq!(on_key(&kept, &all, 0, None, Key::Number(4), false), Action::Nothing);
}

#[test]
fn a_desk_without_a_main_screen_ignores_p() {
    let screens = vec![screen(1, Rect::new(0, 0, 100, 100))];
    assert_eq!(on_key(&screens, &rects_of(&screens), 0, None, Key::Main, false), Action::Nothing);
    assert_eq!(on_key(&[], &[], 0, None, Key::Right, false), Action::Nothing);
    assert_eq!(on_key(&[], &[], 0, None, Key::Escape, false), Action::Cancel);
}

#[test]
fn shift_and_the_arrows_move_the_marker_within_its_screen() {
    let screens = desk();
    let r = screens[1].rect;
    let Action::Mark(m) = on_key(&screens, &rects_of(&screens), 1, None, Key::Right, true) else { panic!("no marker") };
    assert_eq!(m, Marker { screen: 1, at: (1280 + 320, 720) });
    let Action::Mark(m) = on_key(&screens, &rects_of(&screens), 1, Some(m), Key::Up, true) else { panic!("no marker") };
    assert_eq!(m.at, (1600, 720 - 180));
    // Far past the edge, it stays 1 px inside, on the same screen.
    let mut m = m;
    for _ in 0..20 {
        let Action::Mark(next) = on_key(&screens, &rects_of(&screens), 0, Some(m), Key::Right, true) else {
            panic!("no marker")
        };
        m = next;
    }
    assert_eq!(m, Marker { screen: 1, at: (r.right - 2, 540) });
    assert_eq!(
        on_key(&screens, &rects_of(&screens), 0, Some(m), Key::Enter, false),
        Action::Jump { screen: 1, to: m.at }
    );
}

#[test]
fn a_clip_short_of_the_desk_on_any_side_is_confined() {
    let rects: Vec<Rect> = desk().iter().map(|s| s.rect).collect();
    assert!(!confined(&clip(-1080, -240, 2560, 1680), &rects));
    assert!(!confined(&clip(-5000, -5000, 5000, 5000), &rects));
    assert!(confined(&clip(-1079, -240, 2560, 1680), &rects));
    assert!(confined(&clip(-1080, -239, 2560, 1680), &rects));
    assert!(confined(&clip(-1080, -240, 2559, 1680), &rects));
    assert!(confined(&clip(-1080, -240, 2560, 1679), &rects));
    assert!(confined(&clip(0, 0, 2560, 1440), &rects));
    assert!(!confined(&clip(0, 0, 1, 1), &[]));
}

#[test]
fn a_jump_lets_go_of_a_clip_only_to_leave_it() {
    let rects: Vec<Rect> = desk().iter().map(|s| s.rect).collect();
    let game = clip(0, 0, 2560, 1440);
    assert!(needs_release(&game, &rects, (-540, 720)));
    assert!(!needs_release(&game, &rects, (100, 100)));
    // A free pointer has nothing to let go of.
    assert!(!needs_release(&clip(-1080, -240, 2560, 1680), &rects, (-540, 720)));
}

#[test]
fn a_direct_jump_is_kept_on_the_nearest_screen() {
    let rects: Vec<Rect> = desk().iter().map(|s| s.rect).collect();
    assert_eq!(onto_screens(&rects, (100, 100)), Some((1, (100, 100))));
    assert_eq!(onto_screens(&rects, (5000, 100)), Some((1, (2558, 100))));
    assert_eq!(onto_screens(&rects, (-3000, -3000)), Some((0, (-1079, -239))));
    assert_eq!(onto_screens(&[], (0, 0)), None);
}

#[test]
fn screen_readers_hear_the_number_name_and_main() {
    let s = desk();
    assert_eq!(spoken(&s[0]), "Screen 1, Screen 1");
    let dell = Screen { name: "DELL U2723QE".into(), ..s[1].clone() };
    assert_eq!(spoken(&dell), "Screen 2, DELL U2723QE, main");
    assert_eq!(label(&dell), "2 (DELL U2723QE)");
    assert_eq!(label(&Screen { name: String::new(), ..dell }), "2");
}

#[test]
fn the_presets_and_custom_read_as_the_settings_say() {
    let compact = JumpStyle::preset("compact");
    assert_eq!(compact.background, ["#0D57D2", "#0344C0"]);
    assert_eq!(
        (compact.border_px, compact.border_color.as_str(), compact.padding_px, compact.margin_px),
        (6, "accent", 0, 0)
    );
    let bezelled = JumpStyle::preset("bezelled");
    assert_eq!((bezelled.padding_px, bezelled.margin_px, bezelled.bezel_px, bezelled.bezel_depth), (4, 4, 15, 3));
    assert_eq!(bezelled.bezel_color, "#222222");
    assert_eq!(JumpStyle::preset("nonsense"), compact);
    assert_eq!(JumpStyle::default(), compact);

    let mut settings = JumpSettings::default();
    assert_eq!(settings.preview_size(), (1600, 1200));
    assert_eq!((settings.layout_kind(), settings.style_kind()), (Layout::Windows, Style::Compact));
    assert!(settings.free_game_pointer);
    settings.preview_width_px = 10;
    settings.preview_height_px = 0;
    assert_eq!(settings.preview_size(), MIN_PREVIEW);
    settings.layout = "sideways".into();
    settings.style = "fancy".into();
    assert_eq!((settings.layout_kind(), settings.style_kind()), (Layout::Windows, Style::Compact));
    settings.style = "bezelled".into();
    assert_eq!(settings.look(), bezelled);

    settings.style = "custom".into();
    settings.custom = JumpStyle {
        background: vec!["#123456".into(), "teal".into(), "#FFFFFF".into()],
        border_px: 99,
        border_color: "not a colour".into(),
        screen_color: Vec::new(),
        bezel_color: "none".into(),
        ..compact
    };
    let look = settings.look();
    assert_eq!(look.background, ["#123456", "teal"]);
    assert_eq!(look.border_px, MAX_STYLE_PX);
    assert_eq!(look.border_color, "accent");
    assert_eq!(look.screen_color, compact.screen_color);
    assert_eq!(look.bezel_color, "#222222");
    // A single colour stays single: a solid fill.
    settings.custom.background = vec!["#abcdef".into()];
    assert_eq!(settings.look().background, ["#ABCDEF"]);
}

fn rect_strategy() -> impl Strategy<Value = Rect> {
    (-20_000i32..20_000, -20_000i32..20_000, 320i32..8000, 240i32..5000).prop_map(|(x, y, w, h)| Rect::new(x, y, w, h))
}

/// Screens that don't overlap: each to the right of the one before, by a gap that may be 0.
fn row_strategy() -> impl Strategy<Value = Vec<Rect>> {
    proptest::collection::vec((0i32..30_000, -10_000i32..10_000, 320i32..8000, 240i32..5000), 1..6).prop_map(|parts| {
        let mut x = -15_000;
        parts
            .into_iter()
            .map(|(gap, y, w, h)| {
                let r = Rect::new(x + gap, y, w, h);
                x = r.right;
                r
            })
            .collect()
    })
}

proptest! {
    #[test]
    fn the_norm_round_trips_to_the_same_pixel(
        v in rect_strategy(),
        fx in 0.0f64..1.0,
        fy in 0.0f64..1.0,
    ) {
        let px = v.left + (fx * f64::from(v.width())) as i32;
        let py = v.top + (fy * f64::from(v.height())) as i32;
        let (nx, ny) = virtual_desk_norm(px, py, v);
        prop_assert!((0..=65535).contains(&nx) && (0..=65535).contains(&ny));
        prop_assert_eq!(from_norm(nx, v.left, v.width()), px);
        prop_assert_eq!(from_norm(ny, v.top, v.height()), py);
    }

    #[test]
    fn squeezing_keeps_order_and_size_and_never_overlaps(rects in row_strategy()) {
        let s = squeeze(&rects);
        let gap = rects.iter().map(Rect::width).max().unwrap() / 10;
        for (a, b) in rects.iter().zip(&s) {
            prop_assert_eq!((a.width(), a.height()), (b.width(), b.height()));
        }
        for i in 1..s.len() {
            prop_assert!(s[i].left >= s[i - 1].right);
            prop_assert_eq!(s[i].left - s[i - 1].right, (rects[i].left - rects[i - 1].right).min(gap));
            prop_assert!(!s[i].intersects(&s[i - 1]));
        }
    }

    #[test]
    fn squeezing_any_desk_keeps_sizes_order_and_what_doesnt_overlap(
        rects in proptest::collection::vec(rect_strategy(), 1..7),
    ) {
        let s = squeeze(&rects);
        for (a, b) in rects.iter().zip(&s) {
            prop_assert_eq!((a.width(), a.height()), (b.width(), b.height()));
        }
        for i in 0..rects.len() {
            for j in 0..rects.len() {
                let (a, b, sa, sb) = (rects[i], rects[j], s[i], s[j]);
                if a.left <= b.left {
                    prop_assert!(sa.left <= sb.left);
                }
                if a.top <= b.top {
                    prop_assert!(sa.top <= sb.top);
                }
                if !a.intersects(&b) {
                    prop_assert!(!sa.intersects(&sb));
                }
            }
        }
    }

    #[test]
    fn a_click_anywhere_in_a_thumbnail_lands_on_its_screen(
        rects in row_strategy(),
        fx in 0.0f64..1.0,
        fy in 0.0f64..1.0,
        bezel in 0i32..25,
    ) {
        let screens: Vec<Screen> = rects.iter().enumerate().map(|(i, r)| screen(i as u32 + 1, *r)).collect();
        let frame = Frame { border: 6, padding: 4, margin: 4, bezel };
        let p = lay_out(&screens, Layout::Windows, frame, (1600, 1200));
        prop_assert!(p.size.0 <= 1600 && p.size.1 <= 1200);
        for (t, s) in p.thumbs.iter().zip(&screens) {
            let x = t.outer.left + (fx * f64::from(t.outer.width())) as i32;
            let y = t.outer.top + (fy * f64::from(t.outer.height())) as i32;
            let landed = to_desk(t.content, s.rect, (x, y));
            prop_assert!(s.rect.contains(landed.0, landed.1));
            prop_assert!(landed.0 > s.rect.left && landed.1 > s.rect.top);
            prop_assert!(landed.0 < s.rect.right - 1 && landed.1 < s.rect.bottom - 1);
        }
    }

    #[test]
    fn the_window_never_leaves_its_screen(
        screen in rect_strategy(),
        fx in -0.5f64..1.5,
        fy in -0.5f64..1.5,
    ) {
        let (w, h) = room((1600, 1200), screen);
        let pointer = (
            screen.left + (fx * f64::from(screen.width())) as i32,
            screen.top + (fy * f64::from(screen.height())) as i32,
        );
        let r = place((w, h), pointer, screen);
        prop_assert!(r.left >= screen.left && r.top >= screen.top);
        prop_assert!(r.right <= screen.right && r.bottom <= screen.bottom);
    }

    #[test]
    fn next_and_previous_wrap_through_every_screen(n in 1usize..9, start in 0usize..9) {
        let screens: Vec<Screen> = (0..n).map(|i| screen(i as u32 + 1, Rect::new(i as i32 * 100, 0, 100, 100))).collect();
        let start = start % n;
        let mut here = start;
        let mut seen = Vec::new();
        for _ in 0..n {
            let Action::Jump { screen, .. } = on_key(&screens, &rects_of(&screens), here, None, Key::Right, false) else {
                return Err(TestCaseError::fail("no jump"));
            };
            seen.push(screen);
            here = screen;
        }
        prop_assert_eq!(here, start);
        seen.sort_unstable();
        prop_assert_eq!(seen, (0..n).collect::<Vec<_>>());
        let Action::Jump { screen: back, .. } = on_key(&screens, &rects_of(&screens), (start + 1) % n, None, Key::Left, false) else {
            return Err(TestCaseError::fail("no jump"));
        };
        prop_assert_eq!(back, start);
    }

    #[test]
    fn the_marker_never_leaves_its_screen(
        moves in proptest::collection::vec(0u8..4, 1..40),
    ) {
        let screens = desk();
        let mut marker = None;
        for m in moves {
            let key = [Key::Left, Key::Right, Key::Up, Key::Down][usize::from(m)];
            let Action::Mark(next) = on_key(&screens, &rects_of(&screens), 0, marker, key, true) else {
                return Err(TestCaseError::fail("no marker"));
            };
            prop_assert_eq!(next.screen, 0);
            prop_assert!(screens[0].rect.contains(next.at.0, next.at.1));
            marker = Some(next);
        }
    }
}
