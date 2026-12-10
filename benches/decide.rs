//! `layout::decide` runs in the low-level mouse hook on every pointer move, so
//! its cost is paid by every mouse event on the desktop.

use divan::{AllocProfiler, black_box};
use seam::geom::{EdgeMap, Rect, Side};
use seam::layout::{Link, Live, decide};

#[global_allocator]
static ALLOC: AllocProfiler = AllocProfiler::system();

fn main() {
    divan::main();
}

/// A 27" 1440p screen in the middle, a 24" 1080p screen to its right that sits
/// lower on the desk, and a portrait screen to the left across a gap, glued.
fn desk() -> Live {
    let main = Rect::new(0, 0, 2560, 1440);
    let right = Rect::new(2560, 180, 1920, 1080);
    let left = Rect::new(-1130, -240, 1080, 1920);
    let to_right = EdgeMap::from_pairs(0.0, 180.0, 1440.0, 1260.0).expect("valid map");
    let to_left = EdgeMap { s: 1.0, o: 0.0 };
    Live {
        rects: vec![main, right, left],
        links: vec![
            Link { a: 0, b: 1, side: Side::Right, map: to_right, glued: false, not_on_desk: false },
            Link { a: 0, b: 2, side: Side::Left, map: to_left, glued: true, not_on_desk: false },
        ],
        ..Live::default()
    }
}

/// Most moves stay on one screen.
#[divan::bench]
fn move_within_screen(b: divan::Bencher) {
    let live = desk();
    b.bench(|| decide(black_box(&live), black_box((1000, 700)), black_box((1003, 701))));
}

#[divan::bench]
fn cross_to_lower_screen(b: divan::Bencher) {
    let live = desk();
    b.bench(|| decide(black_box(&live), black_box((2559, 700)), black_box((2562, 700))));
}

#[divan::bench]
fn cross_glued_gap(b: divan::Bencher) {
    let live = desk();
    b.bench(|| decide(black_box(&live), black_box((0, 500)), black_box((-3, 500))));
}
