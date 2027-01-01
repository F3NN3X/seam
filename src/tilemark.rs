//! Where a tiled window is in its arrangement, packed into the one number Windows keeps on
//! a window for an app. A restart of Seam, or a screen that comes back, reads the marks of
//! all the windows and has the same tiles and sizes again. Pure, so it is tested here.
//!
//! A tree of `n` tiles has `n - 1` splits, and read left to right each split falls between
//! two neighbouring tiles. So each window keeps the split before it and the one after it:
//! that is the whole tree, and it still is when one window has closed.

use crate::strip::Width;
use crate::tiling::Family;
use crate::zones::{Dir, LeafTag, Node, Rect};

/// The most tiles a mark can number. An arrangement past it isn't kept.
pub const MAX_TILES: usize = 15;
/// What a split's share is counted in.
const SHARES: f32 = 4095.0;

/// How a window holds its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The tile, or the column, is its own.
    Tile,
    /// Stacked on the tile's window because there was no room, until there is.
    Waiting,
    /// Stacked there by hand.
    Stacked,
}

/// One split: how deep in the tree it is, which way it cuts and the first part's share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    depth: u8,
    dir: Dir,
    share: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Tile `at` of `of`, and the splits before and after it.
    Tile { at: usize, of: usize, before: Option<Cut>, after: Option<Cut> },
    /// Column `at` of a strip, and whether the view starts at it.
    Column { at: usize, width: Width, first: bool },
}

impl Place {
    /// Its number, left to right.
    pub fn at(&self) -> usize {
        match self {
            Place::Tile { at, .. } | Place::Column { at, .. } => *at,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub family: Family,
    /// Which arrangement, by `tree_id`.
    pub tree: u16,
    pub hold: Hold,
    pub place: Place,
}

/// A rect in one number, for a window property. Windows' own coordinates are 16 bits wide.
pub fn pack_rect(r: Rect) -> u64 {
    let part = |v: i32, at: u32| u64::from(v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16 as u16) << at;
    part(r.x, 0) | part(r.y, 16) | part(r.w, 32) | part(r.h, 48)
}

/// None for a number that is no rect, as 0 is.
pub fn unpack_rect(bits: u64) -> Option<Rect> {
    let part = |at: u32| i32::from((bits >> at) as u16 as i16);
    let r = Rect { x: part(0), y: part(16), w: part(32), h: part(48) };
    (r.w > 0 && r.h > 0).then_some(r)
}

/// A short number for a screen on a virtual desktop, the same on every run.
pub fn tree_id(screen: &str, desktop: &str) -> u16 {
    let bytes = screen.bytes().chain(std::iter::once(0)).chain(desktop.bytes());
    let hash = bytes.fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    (hash ^ (hash >> 16)) as u16
}

/// The splits of a tree, left to right.
pub fn cuts(node: &Node) -> Vec<Cut> {
    fn walk(node: &Node, depth: u8, out: &mut Vec<Cut>) {
        if let Node::Split { split, ratio, a, b } = node {
            walk(a, depth + 1, out);
            out.push(Cut { depth, dir: *split, share: (ratio.clamp(0.0, 1.0) * SHARES).round() as u16 });
            walk(b, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(node, 0, &mut out);
    out
}

/// The tree these splits came from, or None when they are no one tree's.
fn join(cuts: &[Cut], depth: u8) -> Option<Node> {
    if cuts.is_empty() {
        return Some(Node::Leaf(LeafTag::Leaf));
    }
    let mut here = (0..cuts.len()).filter(|i| cuts[*i].depth == depth);
    let (at, None) = (here.next()?, here.next()) else { return None };
    Some(Node::Split {
        split: cuts[at].dir,
        ratio: f32::from(cuts[at].share) / SHARES,
        a: Box::new(join(&cuts[..at], depth + 1)?),
        b: Box::new(join(&cuts[at + 1..], depth + 1)?),
    })
}

/// The place of tile `at` in a tree of `of` tiles whose splits are `cuts`. None when it
/// has more than a mark can number.
pub fn tile(cuts: &[Cut], at: usize, of: usize) -> Option<Place> {
    let fits = (1..=MAX_TILES).contains(&of) && at < of && cuts.len() + 1 == of && cuts.iter().all(|c| c.depth < 16);
    let before = at.checked_sub(1).and_then(|i| cuts.get(i).copied());
    fits.then(|| Place::Tile { at, of, before, after: cuts.get(at).copied() })
}

/// The tree the marked tiles were in, and which of `places` has each of its zones, None for
/// one whose window is gone. None when they don't make one tree: two claim a tile, or a
/// split is missing because both windows beside it are gone.
pub fn rebuild(places: &[Place]) -> Option<(Node, Vec<Option<usize>>)> {
    let Some(Place::Tile { of, .. }) = places.first().copied() else { return None };
    let mut zones: Vec<Option<usize>> = vec![None; of];
    let mut cuts: Vec<Option<Cut>> = vec![None; of.checked_sub(1)?];
    for (i, place) in places.iter().enumerate() {
        let Place::Tile { at, of: n, before, after } = *place else { return None };
        if n != of || zones.get_mut(at)?.replace(i).is_some() {
            return None;
        }
        let beside = [(at.checked_sub(1), before), (Some(at), after)];
        for (slot, cut) in beside.into_iter().filter_map(|(slot, cut)| Some((slot?, cut?))) {
            if cuts.get_mut(slot)?.replace(cut).is_some_and(|other| other != cut) {
                return None;
            }
        }
    }
    let cuts: Vec<Cut> = cuts.into_iter().collect::<Option<_>>()?;
    Some((join(&cuts, 0)?, zones))
}

fn family_code(family: Family) -> u64 {
    match family {
        Family::Smart => 1,
        Family::Columns => 2,
        Family::MainStack => 3,
        Family::Grid => 4,
        Family::Scrolling => 5,
        Family::Rows => 6,
        Family::ThreeColumns => 7,
    }
}

fn pack_cut(cut: Option<Cut>) -> u64 {
    cut.map_or(0, |c| u64::from(c.depth) | u64::from(c.dir == Dir::Horizontal) << 4 | u64::from(c.share) << 5)
}

fn unpack_cut(bits: u64) -> Cut {
    let dir = if bits >> 4 & 1 == 1 { Dir::Horizontal } else { Dir::Vertical };
    Cut { depth: (bits & 15) as u8, dir, share: (bits >> 5 & 0xfff) as u16 }
}

impl Mark {
    /// The mark as the number kept on the window. Never 0, which is no mark.
    pub fn pack(&self) -> u64 {
        let hold = match self.hold {
            Hold::Tile => 0,
            Hold::Waiting => 1,
            Hold::Stacked => 2,
        };
        let head = family_code(self.family) | hold << 3 | u64::from(self.tree) << 5;
        let place = match self.place {
            Place::Tile { at, of, before, after } => {
                at as u64 | (of as u64) << 4 | pack_cut(before) << 8 | pack_cut(after) << 25
            }
            Place::Column { at, width, first } => {
                let width = Width::ALL.iter().position(|w| *w == width).unwrap_or(0) as u64;
                at as u64 & 0xff | width << 8 | u64::from(first) << 10
            }
        };
        head | place << 21
    }

    pub fn unpack(bits: u64) -> Option<Mark> {
        let family = Family::ALL.into_iter().find(|f| family_code(*f) == bits & 7)?;
        let hold = match bits >> 3 & 3 {
            0 => Hold::Tile,
            1 => Hold::Waiting,
            2 => Hold::Stacked,
            _ => return None,
        };
        let p = bits >> 21;
        let place = if family == Family::Scrolling {
            let width = *Width::ALL.get((p >> 8 & 3) as usize)?;
            Place::Column { at: (p & 0xff) as usize, width, first: p >> 10 & 1 == 1 }
        } else {
            let (at, of) = ((p & 15) as usize, (p >> 4 & 15) as usize);
            if at >= of {
                return None;
            }
            let before = (at > 0).then(|| unpack_cut(p >> 8));
            let after = (at + 1 < of).then(|| unpack_cut(p >> 25));
            Place::Tile { at, of, before, after }
        };
        Some(Mark { family, tree: (bits >> 5) as u16, hold, place })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiling::{Put, Tree};
    use crate::zones;

    const AREA: Rect = Rect { x: 0, y: 0, w: 3840, h: 2160 };

    fn grown(family: Family, n: isize) -> Tree {
        (1..=n).fold(Tree::new(family), |tree, h| match tree.insert(AREA, 8, h, (0, 0)) {
            Some((tree, Put::Tile(_))) => tree,
            other => panic!("{family:?} window {h}: {other:?}"),
        })
    }

    /// What each window of the tree keeps, through the number and back.
    fn kept(tree: &Tree) -> Vec<Place> {
        let cuts = cuts(&tree.layout());
        (0..tree.tiles.len())
            .map(|at| {
                let place = tile(&cuts, at, tree.tiles.len()).unwrap();
                let mark = Mark { family: tree.family, tree: 0xbeef, hold: Hold::Tile, place };
                assert_eq!(Mark::unpack(mark.pack()), Some(mark));
                mark.place
            })
            .collect()
    }

    /// The same rects to within the pixel a share is rounded by.
    fn same(a: &Node, b: &Node) {
        for (a, b) in zones::rects(a, AREA, 8).iter().zip(zones::rects(b, AREA, 8)) {
            let off = [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h];
            assert!(off.iter().all(|d| d.abs() <= 2), "{a:?} came back as {b:?}");
        }
    }

    #[test]
    fn every_family_comes_back_from_its_windows_in_any_order() {
        for family in Family::ALL.into_iter().filter(|f| *f != Family::Scrolling) {
            for n in 1..=12 {
                let mut tree = grown(family, n);
                if let Some(node) = tree.node.as_mut().filter(|_| n > 1) {
                    *node = zones::set_ratio(node, &[], 0.37);
                }
                let mut places = kept(&tree);
                places.reverse();
                let (node, zones) = rebuild(&places).unwrap();
                same(&node, &tree.layout());
                assert_eq!(zones, (0..n as usize).rev().map(Some).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn one_closed_window_leaves_its_tile_and_the_tree_whole() {
        let tree = grown(Family::Smart, 6);
        for gone in 0..6 {
            let mut places = kept(&tree);
            places.remove(gone);
            let (node, zones) = rebuild(&places).unwrap();
            same(&node, &tree.layout());
            assert_eq!(zones.iter().position(Option::is_none), Some(gone));
        }
    }

    #[test]
    fn places_that_are_no_one_tree_make_none() {
        let places = kept(&grown(Family::Smart, 5));
        assert!(rebuild(&[]).is_none());
        assert!(rebuild(&[places[0], places[3], places[4]]).is_none(), "the split between two closed ones is lost");
        assert!(rebuild(&[places[0], places[0], places[1]]).is_none(), "two windows claim a tile");
        let other = kept(&grown(Family::Smart, 4));
        assert!(rebuild(&[places[0], other[1]]).is_none(), "from two trees");
    }

    #[test]
    fn a_column_keeps_its_place_and_width() {
        for (at, width) in Width::ALL.into_iter().enumerate() {
            let place = Place::Column { at: at + 28, width, first: at == 1 };
            let mark = Mark { family: Family::Scrolling, tree: 7, hold: Hold::Waiting, place };
            assert_eq!(Mark::unpack(mark.pack()), Some(mark));
        }
        assert_eq!(Mark::unpack(0), None, "no mark");
    }

    #[test]
    fn a_tree_past_what_a_mark_numbers_is_not_kept() {
        let node = (0..15).fold(Node::Leaf(LeafTag::Leaf), |b, _| Node::Split {
            split: Dir::Vertical,
            ratio: 0.5,
            a: Box::new(Node::Leaf(LeafTag::Leaf)),
            b: Box::new(b),
        });
        assert_eq!(tile(&cuts(&node), 0, 16), None);
    }

    #[test]
    fn a_rect_left_of_the_main_screen_comes_back() {
        let r = Rect { x: -3840, y: -120, w: 1912, h: 2144 };
        assert_eq!(unpack_rect(pack_rect(r)), Some(r));
        assert_eq!(unpack_rect(0), None);
    }

    #[test]
    fn screens_and_desktops_have_their_own_ids() {
        assert_ne!(tree_id("A", "1"), tree_id("B", "1"));
        assert_ne!(tree_id("A", "1"), tree_id("A", "2"));
        assert_ne!(tree_id("A1", ""), tree_id("A", "1"));
    }
}
