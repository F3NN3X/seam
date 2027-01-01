//! Smart tiling: the windows tiled on one screen of one virtual desktop, as a zone
//! tree (`zones::Node`) and the window in each zone. Pure, so every family is
//! tested here, and the snapping only carries out what it decides. Smart splits
//! the largest tile along its longer side for a new window (dwindle by size);
//! Columns, Rows, Main + stack, Three columns and Grid lay every window out again by count. Scrolling keeps
//! its windows as columns on a strip (`crate::strip`), and its tree is the view.

use crate::groups;
use crate::zones::{self, Dir, LeafTag, Node, Rect};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// How a tiled screen lays its windows out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    #[default]
    Smart,
    Columns,
    MainStack,
    Grid,
    Scrolling,
    Rows,
    ThreeColumns,
}

impl Family {
    /// In the order the Windows page lists them and Next layout steps through them.
    pub const ALL: [Family; 7] = [
        Family::Smart,
        Family::Columns,
        Family::Rows,
        Family::MainStack,
        Family::ThreeColumns,
        Family::Grid,
        Family::Scrolling,
    ];

    /// The families Next layout steps through on a screen, in order. One taller than wide
    /// has no room for columns side by side, so it passes over those.
    pub fn round(tall: bool) -> Vec<Family> {
        let wide = |f: &Family| matches!(f, Family::Columns | Family::ThreeColumns);
        Family::ALL.into_iter().filter(|f| !tall || !wide(f)).collect()
    }

    /// The family after this one in that round, and round to the first.
    pub fn next(self, tall: bool) -> Family {
        let at = Family::ALL.iter().position(|f| *f == self).unwrap_or(0);
        let rest = Family::ALL.into_iter().cycle().skip(at + 1).take(Family::ALL.len());
        let round = Family::round(tall);
        rest.into_iter().find(|f| round.contains(f)).unwrap_or_default()
    }

    pub fn title(self) -> &'static str {
        match self {
            Family::Smart => "Smart",
            Family::Columns => "Columns",
            Family::MainStack => "Main + stack",
            Family::Grid => "Grid",
            Family::Scrolling => "Scrolling",
            Family::Rows => "Rows",
            Family::ThreeColumns => "Three columns",
        }
    }

    /// Its name in the config and the API.
    pub fn name(self) -> &'static str {
        match self {
            Family::Smart => "smart",
            Family::Columns => "columns",
            Family::MainStack => "main_stack",
            Family::Grid => "grid",
            Family::Scrolling => "scrolling",
            Family::Rows => "rows",
            Family::ThreeColumns => "three_columns",
        }
    }

    pub fn parse(name: &str) -> Option<Family> {
        Family::ALL.into_iter().find(|f| f.name() == name)
    }
}

/// Most tiles a screen gets. A window past them joins a stack, and the tree stays
/// inside `zones::MAX_DEPTH` whatever the family.
pub const MAX_TILES: usize = 12;
/// The main tile's share in Main + stack.
const MAIN_SHARE: f32 = 0.6;

/// A window's smallest visible frame, in pixels.
pub type Min = (i32, i32);

/// One zone of the tree. A tile whose window left by hand stays empty, so nothing
/// else moves for it, and the next window takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub hwnd: Option<isize>,
    pub min: Min,
}

/// Where a new window went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Put {
    /// Its own tile, by zone.
    Tile(usize),
    /// No share is big enough for it, or the screen is full: it joins a stack on this window.
    Stack(isize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    pub family: Family,
    /// None while nothing is tiled.
    pub node: Option<Node>,
    /// The tiles in zone order: zone i is `tiles[i]`.
    pub tiles: Vec<Tile>,
}

fn leaf() -> Node {
    Node::Leaf(LeafTag::Leaf)
}

fn split(dir: Dir, ratio: f32, a: Node, b: Node) -> Node {
    Node::Split { split: dir, ratio, a: Box::new(a), b: Box::new(b) }
}

/// `n` equal parts side by side (`Vertical`) or one above the other.
fn even(dir: Dir, n: usize) -> Node {
    match n {
        0 | 1 => leaf(),
        _ => split(dir, 1.0 / n as f32, leaf(), even(dir, n - 1)),
    }
}

/// The height a window on a tall screen has at least, as a share of its width, before two go
/// side by side.
const ROW_SHARE: f32 = 0.4;

/// `n` windows on a screen taller than wide: one above the other up to `alone` of them, then
/// two to a row, an odd one having the first row for itself.
fn rows(n: usize, alone: usize) -> Node {
    if n <= alone {
        return even(Dir::Horizontal, n);
    }
    let (first, rest) = if n.is_multiple_of(2) { (2, n - 2) } else { (1, n - 1) };
    let row = even(Dir::Vertical, first);
    if rest == 0 { row } else { split(Dir::Horizontal, 1.0 / n.div_ceil(2) as f32, row, rows(rest, 0)) }
}

/// Columns of rows, as square as `n` allows, filled column by column.
fn grid(n: usize) -> Node {
    let cols = (1..=n).find(|c| c * c >= n).unwrap_or(1);
    let rows: Vec<usize> = (0..cols).map(|c| n / cols + usize::from(c < n % cols)).collect();
    fn chain(rows: &[usize]) -> Node {
        match rows {
            [] => leaf(),
            [one] => even(Dir::Horizontal, *one),
            [first, rest @ ..] => {
                split(Dir::Vertical, 1.0 / rows.len() as f32, even(Dir::Horizontal, *first), chain(rest))
            }
        }
    }
    chain(&rows)
}

/// The way Main + stack cuts a screen: the main window on top on a portrait one, beside
/// the others on any other.
fn main_side(area: Rect) -> Dir {
    if area.h > area.w { Dir::Horizontal } else { Dir::Vertical }
}

/// A fixed family's tree for `n` windows. Main + stack keeps the main share a handle
/// gave `before`; Columns, Rows and Grid are even by count, which is what they promise
/// (D565). Main + stack and Grid go one above the other on a tall screen, which `side` says,
/// or else the way `before` cuts. `left` is how many of Three columns' windows
/// are left of the main one.
fn fixed(family: Family, n: usize, before: Option<&Node>, side: Option<Dir>, left: usize) -> Node {
    match family {
        // Scrolling's own tree is its view (`Strip::tree`); this is only its windows in a row.
        Family::Columns | Family::Smart | Family::Scrolling => even(Dir::Vertical, n),
        Family::Rows => even(Dir::Horizontal, n),
        Family::MainStack if n > 1 => {
            let (was, main) = match before {
                Some(Node::Split { split: dir, ratio, .. }) => (*dir, *ratio),
                _ => (Dir::Vertical, MAIN_SHARE),
            };
            let dir = side.unwrap_or(was);
            let rest = if dir == Dir::Horizontal { rows(n - 1, 3) } else { even(Dir::Horizontal, n - 1) };
            split(dir, main, leaf(), rest)
        }
        Family::MainStack => leaf(),
        Family::ThreeColumns => three(left, n.saturating_sub(left + 1), before),
        Family::Grid => {
            let was = before.and_then(|b| if let Node::Split { split: dir, .. } = b { Some(*dir) } else { None });
            if side.or(was) == Some(Dir::Horizontal) { rows(n, 4) } else { grid(n) }
        }
    }
}

/// The main window between `left` windows and `right` windows, each side one above the
/// other. With a side empty the main window has the rest of the screen, as Main + stack.
/// Widths a handle gave `before` stay while it has the same columns.
fn three(left: usize, right: usize, before: Option<&Node>) -> Node {
    let column = |n| even(Dir::Horizontal, n);
    let was = before.map(columns_of).filter(|w| (w.left > 0) == (left > 0) && (w.right > 0) == (right > 0));
    match (left, right) {
        (0, 0) => leaf(),
        (0, _) => split(Dir::Vertical, was.map_or(MAIN_SHARE, |w| w.outer), leaf(), column(right)),
        (_, 0) => split(Dir::Vertical, was.map_or(1.0 - MAIN_SHARE, |w| w.outer), column(left), leaf()),
        _ => {
            let (outer, inner) = was.map_or((0.25, 2.0 / 3.0), |w| (w.outer, w.inner));
            split(Dir::Vertical, outer, column(left), split(Dir::Vertical, inner, leaf(), column(right)))
        }
    }
}

/// Three columns as its tree has them: the windows beside the main one, and the shares of
/// its first split and of the one after it.
struct Columns {
    left: usize,
    right: usize,
    outer: f32,
    inner: f32,
}

fn columns_of(node: &Node) -> Columns {
    let n = zones::leaf_count(node);
    let even = |left: usize| Columns { left, right: n - 1 - left, outer: 0.25, inner: 2.0 / 3.0 };
    let Node::Split { split: Dir::Vertical, ratio, a, b } = node else { return even(0) };
    let one = |x: &Node| matches!(x, Node::Leaf(_));
    match (a.as_ref(), b.as_ref()) {
        (_, Node::Split { split: Dir::Vertical, ratio: inner, a: main, .. }) if one(main) => {
            Columns { inner: *inner, outer: *ratio, ..even(zones::leaf_count(a)) }
        }
        // Of two windows the wider one is the main one.
        (x, y) if one(x) && one(y) => Columns { outer: *ratio, ..even(usize::from(*ratio < 0.5)) },
        (x, _) if one(x) => Columns { outer: *ratio, ..even(0) },
        (_, y) if one(y) => Columns { outer: *ratio, ..even(n - 1) },
        // A drop split the main window or nested a column: as when it was laid out.
        _ => even((n - 1) / 2),
    }
}

/// What tiling knows of a tiled window just before it would move it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// Floated by hand: the Float key or a drag out.
    pub floated: bool,
    /// Off its tile since tiling put it there, without a drag: Win+arrow, the keyboard,
    /// its app or a workspace switch that moved it (`moved`). A capture or Quick save,
    /// which only stamps it, doesn't count.
    pub moved: bool,
    /// Maximized, minimized or on another desktop: left as it is, still tiled.
    pub away: bool,
    /// Closed, or moved to another desktop: it leaves the tree, and doesn't float.
    pub gone: bool,
}

/// The one rule before any move (D562, D564): tiling moves a window only when nobody
/// else placed it since. A float and a window moved off its tile never move; one away
/// or gone is left as it is.
pub fn may_move(s: &Seen) -> bool {
    !(s.floated || s.moved || s.away || s.gone)
}

/// A window that may not move because someone else placed it leaves the tree and
/// floats, and its neighbours fill the gap. One only away stays.
pub fn floats(s: &Seen) -> bool {
    (s.floated || s.moved) && !s.gone
}

/// The windows of `tree` tiling may move now, in zone order.
pub fn to_move(tree: &Tree, seen: impl Fn(isize) -> Seen) -> Vec<isize> {
    tree.windows().filter(|h| may_move(&seen(*h))).collect()
}

/// What tiling does with a tree just before it moves windows: the tree after, the
/// windows that left (gone) or float, each float a window stacked in its tile took
/// over from, the zones that closed in turn, and the windows that may move then. The snapping's `tiled_apply` runs
/// exactly this.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub tree: Tree,
    pub left: Vec<isize>,
    pub floated: Vec<isize>,
    /// (the float, the window that takes its tile).
    pub heirs: Vec<(isize, isize)>,
    /// Each zone that closed, as it closed, for the tiles that count zones.
    pub closed: Vec<usize>,
    pub moves: Vec<isize>,
}

/// Plan a move of `tree` by the one rule. A window gone leaves and the others close
/// up; a float leaves its tile to the window stacked in it (`heir`), or the others
/// close up; then the windows that may move are the ones to place.
pub fn plan_apply(tree: &Tree, seen: impl Fn(isize) -> Seen, heir: impl Fn(isize) -> Option<(isize, Min)>) -> Plan {
    let mut plan = Plan {
        tree: tree.clone(),
        left: Vec::new(),
        floated: Vec::new(),
        heirs: Vec::new(),
        closed: Vec::new(),
        moves: Vec::new(),
    };
    for h in tree.windows() {
        let s = seen(h);
        if s.gone {
            plan.left.push(h);
        } else if floats(&s) {
            plan.floated.push(h);
        }
    }
    let close = |plan: &mut Plan, h: isize| {
        if let (Some(z), Some(less)) = (plan.tree.zone_of(h), plan.tree.remove(h)) {
            plan.tree = less;
            plan.closed.push(z);
        }
    };
    for h in plan.left.clone() {
        close(&mut plan, h);
    }
    for h in plan.floated.clone() {
        let zone = plan.tree.zone_of(h);
        match (zone, heir(h).filter(|(k, _)| plan.tree.zone_of(*k).is_none())) {
            (Some(z), Some((k, min))) => {
                plan.tree.tiles[z] = Tile { hwnd: Some(k), min };
                plan.heirs.push((h, k));
            }
            _ => close(&mut plan, h),
        }
    }
    plan.moves = to_move(&plan.tree, &seen);
    plan
}

/// Minimized windows this close together came as one minimize all, such as Win+D.
pub const BURST: Duration = Duration::from_millis(250);
/// A burst keeps its tiles this long with no restore, then they close too (D567).
pub const BURST_KEEPS: Duration = Duration::from_secs(30);
/// A minimized window's tile waits this long, from its minimize or the tree's last
/// restore, whichever is later, before the others fill it (D567).
pub const GAP_AFTER: Duration = Duration::from_millis(600);

/// A minimized window's tile as `gaps_due` reads it: its zone, when it was minimized,
/// and whether it may count in a burst. One a workspace switch minimized never does.
pub type Resting = (usize, Instant, bool);

/// Which tiles of minimized windows close now. One that came in a burst with another
/// keeps its tile until it is restored or closed, so Win+D then a restore is exact
/// however long the restores take, or until `BURST_KEEPS` passes with no restore.
/// Another closes once `GAP_AFTER` has passed since its minimize and since the last
/// restore (`back`), so a run of restores is never cut short. Highest zone first, for
/// `remove_zone`.
pub fn gaps_due(resting: &[Resting], back: Option<Instant>, now: Instant) -> Vec<usize> {
    let due_at = due_times(resting, back);
    let mut due: Vec<usize> =
        resting.iter().zip(due_at).filter(|(_, at)| now >= *at).map(|((zone, ..), _)| *zone).collect();
    due.sort_unstable_by(|a, b| b.cmp(a));
    due.dedup();
    due
}

/// When the next of these tiles closes by `gaps_due`, so the timer wakes once, then.
/// None with no tile waiting.
pub fn next_gap(resting: &[Resting], back: Option<Instant>) -> Option<Instant> {
    due_times(resting, back).into_iter().min()
}

/// When each tile of `resting` closes: `BURST_KEEPS` after the later of its minimize and
/// the last restore for one in a burst, else `GAP_AFTER`.
fn due_times(resting: &[Resting], back: Option<Instant>) -> Vec<Instant> {
    let near = |a: Instant, b: Instant| a.max(b).duration_since(a.min(b)) <= BURST;
    let burst = |i: usize, at: Instant, may: bool| {
        may && resting.iter().enumerate().any(|(j, (_, other, counts))| j != i && *counts && near(at, *other))
    };
    let due = |(i, (_, at, may)): (usize, &Resting)| {
        let wait = if burst(i, *at, *may) { BURST_KEEPS } else { GAP_AFTER };
        back.map_or(*at, |b| b.max(*at)) + wait
    };
    resting.iter().enumerate().map(due).collect()
}

/// The arrivals kept during a pause (a workspace switch) to take once it ends, by
/// window: the latest of each, in the order they came, without the windows the switch
/// itself placed or moved.
pub fn after_pause<T>(pending: Vec<(isize, T)>, by_switch: impl Fn(isize) -> bool) -> Vec<(isize, T)> {
    let mut kept: Vec<(isize, T)> = Vec::new();
    for (h, item) in pending {
        kept.retain(|(k, _)| *k != h);
        kept.push((h, item));
    }
    kept.retain(|(h, _)| !by_switch(*h));
    kept
}

/// Whether the worker may tile a window that has a workspace stamp: a capture, Update,
/// Quick save or a switch put it there. Only when the Float or tile key asks for it, when
/// tiling had it before a restart (`asked` for both), or
/// when it was tiled and comes back from minimized (`resting`), but not while a switch
/// runs or ended a moment ago (`settling`): that restore may be the switch's own, late
/// from a slow app. The switch's pause and `moved` keep the rest of what a switch placed
/// out of its tiles (D564).
pub fn stamped_may_tile(asked: bool, restored: bool, resting: bool, settling: bool) -> bool {
    asked || (restored && resting && !settling)
}

/// Whether the trees of a virtual desktop are stale, the desktop deleted: Windows moved
/// its windows to a neighbour. `found` is each of their windows' desktop now, None for
/// one closed. Stale once a window reports another desktop and none reports this one.
/// Trees whose windows all closed can't tell, so they stay. A stale desktop's trees end;
/// its id stays in the settings, harmless, so a misfire turns nothing off (D644).
pub fn stale(desktop: &str, found: &[Option<String>]) -> bool {
    let live = || found.iter().flatten();
    live().any(|d| d != desktop) && !live().any(|d| d == desktop)
}

/// Who holds each of `n` zones after a drag, from the windows the snapping recorded
/// there as (zone, window, on top of its stack). Where several are, the window tiling
/// had there (`old`) wins, then a stack's top, then the lowest handle, so the choice
/// never depends on the order they came in. A zone none holds keeps `kept`, a
/// minimized window waiting for it, or is empty.
pub fn holders(
    n: usize,
    old: &[Option<isize>],
    kept: &[Option<isize>],
    held: &[(usize, isize, bool)],
) -> Vec<Option<isize>> {
    (0..n)
        .map(|z| {
            let here = held.iter().filter(|(at, ..)| *at == z);
            let rank =
                |&&(_, h, top): &&(usize, isize, bool)| (old.get(z) == Some(&Some(h)), top, std::cmp::Reverse(h));
            here.max_by_key(rank).map(|(_, h, _)| *h).or_else(|| kept.get(z).copied().flatten())
        })
        .collect()
}

/// The zones of `tree` a drag left empty, each with the window that had that place in `old`
/// and is in another tile now, or `stacked` in one. Last first, for `remove_zone`.
pub fn left_empty(old: &Tree, tree: &Tree, area: Rect, stacked: impl Fn(isize) -> bool) -> Vec<(usize, isize)> {
    let (was, now) = (old.rects(area, 0), tree.rects(area, 0));
    let from = |at: &Rect| {
        let holder = old.tiles.iter().zip(&was).find(|(_, r)| *r == at).and_then(|(t, _)| t.hwnd);
        holder.filter(|h| tree.zone_of(*h).is_some() || stacked(*h))
    };
    let empty = |z: &usize| tree.tiles[*z].hwnd.is_none();
    (0..tree.tiles.len().min(now.len())).rev().filter(empty).filter_map(|z| Some((z, from(&now[z])?))).collect()
}

/// A tiled window this far off its tile, or this much bigger, was moved since. One that
/// came out a little smaller, as a terminal that sizes itself by whole characters does,
/// wasn't, and neither was one that can't be resized.
pub const MOVED_PX: i32 = 4;
pub const SMALLER_PX: i32 = 48;

/// Whether a window whose frame is `now` was moved or resized off the tile `at`.
pub fn moved(now: Rect, at: Rect, resizable: bool) -> bool {
    let off = (now.x - at.x).abs() > MOVED_PX || (now.y - at.y).abs() > MOVED_PX;
    let bigger = now.w > at.w + MOVED_PX || now.h > at.h + MOVED_PX;
    let smaller = resizable && (now.w < at.w - SMALLER_PX || now.h < at.h - SMALLER_PX);
    off || bigger || smaller
}

/// Whether Undo of Free all may tile a window again: its frame `now` is still where Free
/// all left it (`left`, by `moved`), and it isn't minimized or maximized (`away`),
/// floated by hand, or tiled again elsewhere since.
pub fn untouched(
    left: Option<Rect>,
    now: Option<Rect>,
    resizable: bool,
    away: bool,
    floated: bool,
    tiled: bool,
) -> bool {
    let still = left.zip(now).is_some_and(|(at, now)| !moved(now, at, resizable));
    still && !away && !floated && !tiled
}

/// How much area a window gains going from `now` to `target`, below zero when it shrinks.
pub fn growth(now: Rect, target: Rect) -> i64 {
    area_of(&target) - area_of(&now)
}

fn area_of(r: &Rect) -> i64 {
    i64::from(r.w) * i64::from(r.h)
}

impl Tree {
    pub fn new(family: Family) -> Tree {
        Tree { family, node: None, tiles: Vec::new() }
    }

    /// The tree as zones: one zone, the whole screen, while nothing is tiled.
    pub fn layout(&self) -> Node {
        self.node.clone().unwrap_or_else(leaf)
    }

    /// The tiled windows, in zone order.
    pub fn windows(&self) -> impl Iterator<Item = isize> + '_ {
        self.tiles.iter().filter_map(|t| t.hwnd)
    }

    /// The zone a window holds.
    pub fn zone_of(&self, hwnd: isize) -> Option<usize> {
        self.tiles.iter().position(|t| t.hwnd == Some(hwnd))
    }

    /// Each zone's rect inside `area`, with `gap` as the zones have it.
    pub fn rects(&self, area: Rect, gap: i32) -> Vec<Rect> {
        zones::rects(&self.layout(), area, gap)
    }

    /// Every window's share is at least its smallest size.
    fn fits(&self, area: Rect, gap: i32) -> bool {
        let rects = self.rects(area, gap);
        self.tiles.iter().zip(&rects).all(|(t, r)| t.hwnd.is_none() || (r.w >= t.min.0 && r.h >= t.min.1))
    }

    /// The tree with every window at its smallest size or more. One that fits already is the
    /// same tree, so a handle's sizes stay; otherwise the tiles beside a window that is too
    /// small give it room. None when the smallest sizes don't all fit.
    pub fn fitted(&self, area: Rect, gap: i32) -> Option<Tree> {
        let Some(node) = self.node.as_ref().filter(|_| !self.fits(area, gap)) else { return Some(self.clone()) };
        let held = self.tiles.iter().enumerate().filter(|(_, t)| t.hwnd.is_some());
        let windows: Vec<(Vec<usize>, Min)> = held.map(|(i, t)| (vec![i], t.min)).collect();
        let node = groups::fit(node, area, &groups::leaf_mins(node, area, gap, &windows))?;
        Some(Tree { node: Some(node), ..self.clone() }).filter(|t| t.fits(area, gap))
    }

    /// The window to stack when the smallest sizes don't all fit: the last one too small in
    /// its tile, of those that `may`. None when they do fit, or for the only window.
    pub fn crowded(&self, area: Rect, gap: i32, may: impl Fn(isize) -> bool) -> Option<(isize, Min)> {
        if self.windows().count() < 2 || self.fitted(area, gap).is_some() {
            return None;
        }
        let rects = self.rects(area, gap);
        let small = |(t, r): (&Tile, &Rect)| t.hwnd.filter(|_| r.w < t.min.0 || r.h < t.min.1).map(|h| (h, t.min));
        self.tiles.iter().zip(&rects).filter_map(small).rfind(|(h, _)| may(*h))
    }

    /// The window of the largest tile that has one: where a window that fits nowhere stacks.
    pub fn largest_window(&self, area: Rect) -> Option<isize> {
        let rects = self.rects(area, 0);
        let filled = self.tiles.iter().zip(&rects).filter_map(|(t, r)| Some((t.hwnd?, area_of(r))));
        // The first of equals, so the choice doesn't depend on the order of a sort.
        filled
            .fold(None, |best: Option<(isize, i64)>, (h, a)| match best {
                Some((_, b)) if b >= a => best,
                _ => Some((h, a)),
            })
            .map(|(h, _)| h)
    }

    /// Where `hwnd` goes, and the tree after. The largest empty tile it fits first;
    /// then Smart splits the largest tile along its longer side, or into rows on a tall screen
    /// while they are high enough, and gives it the
    /// second half, and a fixed family lays every window out again with it last. A window
    /// that leaves below its smallest size gets room from the tiles beside it (`fitted`),
    /// and Smart tries the shorter side too. When the smallest sizes still don't fit, or
    /// the screen has `MAX_TILES`, it stacks on the largest tile's window. None when it is tiled already, or
    /// nothing is there to stack on.
    pub fn insert(&self, area: Rect, gap: i32, hwnd: isize, min: Min) -> Option<(Tree, Put)> {
        if self.zone_of(hwnd).is_some() {
            return None;
        }
        let rects = self.rects(area, gap);
        let empty = self
            .tiles
            .iter()
            .zip(&rects)
            .enumerate()
            .filter(|(_, (t, r))| t.hwnd.is_none() && r.w >= min.0 && r.h >= min.1);
        if let Some((i, _)) = empty.max_by_key(|(i, (_, r))| (area_of(r), std::cmp::Reverse(*i))) {
            let mut tree = self.clone();
            tree.tiles[i] = Tile { hwnd: Some(hwnd), min };
            return Some((tree, Put::Tile(i)));
        }
        let tile = Tile { hwnd: Some(hwnd), min };
        let grown = match (&self.node, self.family) {
            // The first window takes the screen whatever its size.
            (None, _) => Some(Tree { family: self.family, node: Some(leaf()), tiles: vec![tile] }),
            _ if self.tiles.len() >= MAX_TILES => None,
            (Some(node), Family::Smart) => {
                let cells = zones::rects(node, area, 0);
                let at = (0..cells.len())
                    .fold(0, |best, i| if area_of(&cells[i]) > area_of(&cells[best]) { i } else { best });
                // A tall screen's windows go one above the other for as long as that leaves a fair height.
                let cell = cells[at];
                let low = main_side(area) == Dir::Horizontal && cell.h as f32 >= 2.0 * ROW_SHARE * cell.w as f32;
                let (longer, shorter) = if cell.w >= cell.h && !low {
                    (Dir::Vertical, Dir::Horizontal)
                } else {
                    (Dir::Horizontal, Dir::Vertical)
                };
                let cut = |dir| {
                    let node = zones::split_leaf(node, at, dir)?;
                    let mut tiles = self.tiles.clone();
                    tiles.insert(at + 1, tile);
                    Tree { family: self.family, node: Some(node), tiles }.fitted(area, gap)
                };
                cut(longer).or_else(|| cut(shorter))
            }
            (Some(node), family) => {
                let mut tiles = self.tiles.clone();
                let mut left = 0;
                let mut at = tiles.len();
                if family == Family::ThreeColumns {
                    // The side with fewer windows, the right one first, so the main one stays between.
                    let was = columns_of(node);
                    left = was.left;
                    if was.left < was.right {
                        at = was.left;
                        left += 1;
                    }
                }
                tiles.insert(at, tile);
                let node = fixed(family, tiles.len(), self.node.as_ref(), Some(main_side(area)), left);
                Tree { family, node: Some(node), tiles }.fitted(area, gap)
            }
        };
        match grown {
            Some(tree) => {
                let at = tree.zone_of(hwnd)?;
                Some((tree, Put::Tile(at)))
            }
            None => self.largest_window(area).map(|onto| (self.clone(), Put::Stack(onto))),
        }
    }

    /// `hwnd` closed or was minimized: its tile goes and the others fill the gap,
    /// in Smart as the zones' own removal does (its sibling takes the space), in a
    /// fixed family by laying the rest out again. None when it isn't tiled here.
    pub fn remove(&self, hwnd: isize) -> Option<Tree> {
        self.remove_zone(self.zone_of(hwnd)?)
    }

    /// Zone `at` goes, whoever holds it, and the others fill the gap as `remove` says.
    /// A tree left with no window is empty.
    pub fn remove_zone(&self, at: usize) -> Option<Tree> {
        let mut tiles = self.tiles.clone();
        if at >= tiles.len() {
            return None;
        }
        tiles.remove(at);
        if tiles.iter().all(|t| t.hwnd.is_none()) {
            return Some(Tree::new(self.family));
        }
        let node = match self.family {
            Family::Smart => zones::remove_leaf(self.node.as_ref()?, at)?,
            Family::ThreeColumns => {
                let was = self.node.as_ref().map(columns_of)?;
                // The first window on the right takes over for the main one, or else the last on the left.
                let left = if at < was.left || at == was.left && was.right == 0 { was.left - 1 } else { was.left };
                fixed(self.family, tiles.len(), self.node.as_ref(), None, left)
            }
            family => fixed(family, tiles.len(), self.node.as_ref(), None, 0),
        };
        Some(Tree { family: self.family, node: Some(node), tiles })
    }

    /// `hwnd` left its tile and the tile stays, empty, so nothing moves for it: a window
    /// minimized, which may come back to it, or moved without a drag. Every tile may be
    /// empty, so Win+D keeps the shape for the windows to come back to.
    pub fn vacate(&self, hwnd: isize) -> Option<Tree> {
        let at = self.zone_of(hwnd)?;
        let mut tree = self.clone();
        tree.tiles[at].hwnd = None;
        Some(tree)
    }

    /// `hwnd` goes back to zone `at` if that tile is still empty.
    pub fn back_to(&self, at: usize, hwnd: isize, min: Min) -> Option<Tree> {
        if self.zone_of(hwnd).is_some() || self.tiles.get(at)?.hwnd.is_some() {
            return None;
        }
        let mut tree = self.clone();
        tree.tiles[at] = Tile { hwnd: Some(hwnd), min };
        Some(tree)
    }

    /// The same windows, in the same order, laid out by another family. Empty tiles go.
    pub fn with_family(&self, family: Family, area: Rect, gap: i32) -> Tree {
        let mut tiles = self.tiles.clone();
        // The main window comes first in every other family.
        if self.family == Family::ThreeColumns
            && let Some(was) = self.node.as_ref().map(columns_of).filter(|w| w.left < tiles.len())
        {
            tiles[..=was.left].rotate_right(1);
        }
        tiles.retain(|t| t.hwnd.is_some());
        if tiles.is_empty() {
            return Tree::new(family);
        }
        if family != Family::Smart {
            let left = if family == Family::ThreeColumns { (tiles.len() - 1) / 2 } else { 0 };
            tiles[..=left].rotate_left(1);
            return Tree { family, node: Some(fixed(family, tiles.len(), None, Some(main_side(area)), left)), tiles };
        }
        let mut tree = Tree::new(family);
        for t in &tiles {
            let Some(hwnd) = t.hwnd else { continue };
            // Every window was tiled before, so none of them ends up stacked by its size here.
            match tree.insert(area, gap, hwnd, (0, 0)) {
                Some((mut next, Put::Tile(at))) => {
                    next.tiles[at].min = t.min;
                    tree = next;
                }
                // Past what Smart can split, it is laid out as columns rather than lost.
                _ => return Tree { family, node: Some(fixed(Family::Columns, tiles.len(), None, None, 0)), tiles },
            }
        }
        tree
    }

    /// The same windows in the same tiles with every split even again, as Reset sizes
    /// asks. Smart goes back to halves; a fixed family is laid out as it is for a new
    /// window, Main + stack at its default main share.
    pub fn evened(&self) -> Tree {
        let Some(node) = &self.node else { return self.clone() };
        fn halved(node: &Node) -> Node {
            match node {
                Node::Split { split: dir, a, b, .. } => split(*dir, 0.5, halved(a), halved(b)),
                Node::Leaf(_) => leaf(),
            }
        }
        let node = match self.family {
            Family::Smart => halved(node),
            Family::ThreeColumns => fixed(self.family, self.tiles.len(), None, None, columns_of(node).left),
            Family::MainStack | Family::Grid => {
                let side = if let Node::Split { split: dir, .. } = node { Some(*dir) } else { None };
                fixed(self.family, self.tiles.len(), None, side, 0)
            }
            family => fixed(family, self.tiles.len(), None, None, 0),
        };
        Tree { node: Some(node), ..self.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TALL: Rect = Rect { x: 0, y: 0, w: 1080, h: 1920 };

    #[test]
    fn rows_share_the_height() {
        let tree = grow(Family::Rows, 3);
        covers(&tree);
        assert!(tree.rects(AREA, 0).iter().all(|r| r.w == 1920 && r.h == 360));
        assert_eq!(tree.windows().collect::<Vec<_>>(), [1, 2, 3], "top to bottom as they opened");
    }

    #[test]
    fn main_and_stack_puts_the_main_window_on_top_on_a_portrait_screen() {
        let tree = (1..=3).fold(Tree::new(Family::MainStack), |t, h| t.insert(TALL, 0, h, NONE).unwrap().0);
        let rects = tree.rects(TALL, 0);
        assert_eq!(rects[0], Rect { x: 0, y: 0, w: 1080, h: 1152 });
        assert!(rects[1..].iter().all(|r| r.w == 1080 && r.h == 384), "the others are one above the other");
        // It stays that way when one closes, when it is evened and from another family.
        assert_eq!(tree.remove(3).unwrap().rects(TALL, 0)[0], rects[0]);
        assert_eq!(tree.evened().rects(TALL, 0), rects);
        assert_eq!(grow(Family::Columns, 3).with_family(Family::MainStack, TALL, 0).rects(TALL, 0), rects);
    }

    #[test]
    fn a_tall_screen_puts_windows_one_above_the_other() {
        let tall = Rect { x: 0, y: 0, w: 1440, h: 3440 };
        let on = |family, n: isize| (1..=n).fold(Tree::new(family), |t, h| t.insert(tall, 0, h, NONE).unwrap().0);
        let widths = |t: &Tree| t.rects(tall, 0).iter().map(|r| r.w).collect::<Vec<_>>();
        for family in [Family::Smart, Family::Grid, Family::MainStack] {
            for n in 1..=4 {
                assert!(widths(&on(family, n)).iter().all(|w| *w == 1440), "{family:?} {n}");
            }
            // None is ever narrower than half the screen, and none is lost or overlaps.
            for n in 5..=MAX_TILES as isize {
                let tree = on(family, n);
                let rects = tree.rects(tall, 0);
                assert!(rects.iter().all(|r| r.w >= 720), "{family:?} {n}");
                assert_eq!(rects.iter().map(area_of).sum::<i64>(), area_of(&tall), "{family:?} {n}");
                assert!(zones::within_limits(&tree.layout()), "{family:?} {n}");
            }
        }
        // An odd one has a row for itself, and it stays so when one closes or it is evened.
        let five = on(Family::Grid, 5);
        assert_eq!(widths(&five), [1440, 720, 720, 720, 720]);
        assert_eq!(five.remove(5), Some(Tree { tiles: five.tiles[..4].to_vec(), ..on(Family::Grid, 4) }));
        assert_eq!(five.evened(), five);
    }

    /// The window in the middle column, and how many are on each side of it.
    fn middle(tree: &Tree) -> (isize, usize, usize) {
        let c = columns_of(tree.node.as_ref().unwrap());
        (tree.tiles[c.left].hwnd.unwrap(), c.left, c.right)
    }

    #[test]
    fn three_columns_keeps_the_first_window_in_the_middle() {
        for n in 1..=9 {
            let tree = grow(Family::ThreeColumns, n);
            covers(&tree);
            let beside = n as usize - 1;
            assert_eq!(middle(&tree), (1, beside / 2, beside.div_ceil(2)), "{n} windows");
        }
        let rects = grow(Family::ThreeColumns, 5).rects(AREA, 0);
        assert_eq!(rects[2], Rect { x: 480, y: 0, w: 960, h: 1080 });
    }

    #[test]
    fn three_columns_closes_up_without_moving_the_main_window() {
        let tree = grow(Family::ThreeColumns, 6);
        for h in 2..=6 {
            let less = tree.remove(h).unwrap();
            covers(&less);
            assert_eq!(middle(&less).0, 1, "without {h}");
        }
        // Both on the right close: the main window stays the main one, and the next goes right.
        let less = grow(Family::ThreeColumns, 3).remove(2).unwrap();
        assert_eq!(middle(&less), (1, 1, 0));
        assert_eq!(middle(&less.insert(AREA, 0, 9, NONE).unwrap().0), (1, 1, 1));
        // The main window closes, and another takes the middle.
        let next = tree.remove(1).unwrap();
        covers(&next);
        assert_ne!(middle(&next).0, 1);
    }

    #[test]
    fn the_main_window_stays_the_main_one_across_families() {
        for n in 1..=6 {
            let main = grow(Family::MainStack, n);
            let three = main.with_family(Family::ThreeColumns, AREA, 0);
            covers(&three);
            assert_eq!(middle(&three).0, 1, "{n} windows");
            let back = three.with_family(Family::MainStack, AREA, 0);
            assert_eq!(back.windows().next(), Some(1), "{n} windows");
        }
    }

    #[test]
    fn three_columns_keeps_dragged_widths() {
        let mut tree = grow(Family::ThreeColumns, 5);
        tree.node = Some(zones::set_ratio(tree.node.as_ref().unwrap(), &[], 0.35));
        let wide = tree.rects(AREA, 0)[0].w;
        assert_eq!(tree.insert(AREA, 0, 6, NONE).unwrap().0.rects(AREA, 0)[0].w, wide);
        assert_eq!(tree.remove(5).unwrap().rects(AREA, 0)[0].w, wide);
        assert_eq!(tree.evened().rects(AREA, 0)[0].w, 480);
    }

    #[test]
    fn next_layout_goes_round_every_family() {
        for tall in [false, true] {
            let mut seen = vec![Family::Smart];
            while let next = seen[seen.len() - 1].next(tall)
                && next != Family::Smart
            {
                seen.push(next);
            }
            assert_eq!(seen, Family::round(tall));
        }
        assert_eq!(Family::round(false), Family::ALL);
        // From one that a tall screen passes over, to the next it has.
        assert_eq!(Family::Columns.next(true), Family::Rows);
        assert_eq!(Family::ThreeColumns.next(true), Family::Grid);
    }

    #[test]
    fn windows_that_shrink_come_before_those_that_grow() {
        let r = |w, h| Rect { x: 0, y: 0, w, h };
        let mut moves = [(r(100, 100), r(200, 100)), (r(300, 100), r(300, 100)), (r(300, 100), r(100, 100))];
        moves.sort_by_key(|(now, target)| growth(*now, *target));
        assert_eq!(moves.map(|(now, to)| growth(now, to)), [-20_000, 0, 10_000]);
    }

    const AREA: Rect = Rect { x: 0, y: 0, w: 1920, h: 1080 };
    const NONE: Min = (0, 0);

    fn grow(family: Family, n: isize) -> Tree {
        let mut tree = Tree::new(family);
        for h in 1..=n {
            let (next, put) = tree.insert(AREA, 0, h, NONE).unwrap();
            assert!(matches!(put, Put::Tile(_)), "{family:?} window {h} wasn't tiled");
            tree = next;
        }
        tree
    }

    /// The tiles cover the area exactly, with no overlap.
    fn covers(tree: &Tree) {
        let rects = tree.rects(AREA, 0);
        assert_eq!(rects.len(), tree.tiles.len());
        assert_eq!(rects.iter().map(area_of).sum::<i64>(), area_of(&AREA));
    }

    fn rect_of(tree: &Tree, h: isize) -> Rect {
        tree.rects(AREA, 0)[tree.zone_of(h).unwrap()]
    }

    #[test]
    fn a_drop_on_another_tile_closes_the_one_it_left() {
        let old = grow(Family::Smart, 3);
        // 1 is dropped on an edge of 2, which splits that tile.
        let at = old.zone_of(2).unwrap();
        let mut split = old.clone();
        split.node = zones::split_leaf(old.node.as_ref().unwrap(), at, Dir::Horizontal);
        split.tiles.insert(at, Tile { hwnd: Some(1), min: NONE });
        split.tiles[0].hwnd = None;
        assert_eq!(left_empty(&old, &split, AREA, |_| false), vec![(0, 1)]);
        covers(&split.remove_zone(0).unwrap());
        // Or stacked on it with S.
        let stacked = old.vacate(1).unwrap();
        assert_eq!(left_empty(&old, &stacked, AREA, |h| h == 1), vec![(0, 1)]);
        // One that closed or floats is not this rule's, and a tile empty before stays.
        assert!(left_empty(&old, &stacked, AREA, |_| false).is_empty());
        assert!(left_empty(&stacked, &stacked, AREA, |_| true).is_empty());
    }

    #[test]
    fn a_layout_without_room_for_all_stacks_the_last_that_does_not_fit() {
        let grid = Tree { family: Family::Grid, ..grow(Family::Grid, 6) };
        let mut rows = grid.with_family(Family::MainStack, AREA, 0);
        assert_eq!(rows.crowded(AREA, 0, |_| true), None, "no window has a smallest size");
        for z in [2, 4] {
            rows.tiles[z].min = (300, 500);
        }
        // Two of 500 and three of `MIN_ZONE_PX` are more than 1080.
        assert_eq!(rows.crowded(AREA, 0, |_| true), Some((rows.tiles[4].hwnd.unwrap(), (300, 500))));
        assert_eq!(
            rows.crowded(AREA, 0, |h| Some(h) != rows.tiles[4].hwnd).map(|c| Some(c.0)),
            Some(rows.tiles[2].hwnd)
        );
        let rest = rows.remove(rows.tiles[4].hwnd.unwrap()).unwrap();
        assert_eq!(rest.crowded(AREA, 0, |_| true), None, "the other one has room then");
        let mut alone = grow(Family::Smart, 1);
        alone.tiles[0].min = (5000, 5000);
        assert_eq!(alone.crowded(AREA, 0, |_| true), None);
    }

    #[test]
    fn smart_splits_the_largest_tile_along_its_longer_side() {
        let one = grow(Family::Smart, 1);
        assert_eq!(rect_of(&one, 1), AREA);
        // Landscape: side by side, the new window second.
        let two = grow(Family::Smart, 2);
        assert_eq!(rect_of(&two, 1), Rect { x: 0, y: 0, w: 960, h: 1080 });
        assert_eq!(rect_of(&two, 2), Rect { x: 960, y: 0, w: 960, h: 1080 });
        // Both halves are as large: the first is split, and it is taller than wide.
        let three = grow(Family::Smart, 3);
        assert_eq!(rect_of(&three, 1), Rect { x: 0, y: 0, w: 960, h: 540 });
        assert_eq!(rect_of(&three, 3), Rect { x: 0, y: 540, w: 960, h: 540 });
        assert_eq!(rect_of(&three, 2), Rect { x: 960, y: 0, w: 960, h: 1080 });
        // The largest tile now is window 2's.
        let four = grow(Family::Smart, 4);
        assert_eq!(rect_of(&four, 2), Rect { x: 960, y: 0, w: 960, h: 540 });
        assert_eq!(rect_of(&four, 4), Rect { x: 960, y: 540, w: 960, h: 540 });
        for n in 1..=MAX_TILES as isize {
            covers(&grow(Family::Smart, n));
        }
    }

    #[test]
    fn fixed_families_lay_every_window_out_by_count() {
        let cols = grow(Family::Columns, 3);
        assert_eq!(cols.rects(AREA, 0).iter().map(|r| r.w).collect::<Vec<_>>(), vec![640, 640, 640]);
        let main = grow(Family::MainStack, 3);
        assert_eq!(rect_of(&main, 1), Rect { x: 0, y: 0, w: 1152, h: 1080 });
        assert_eq!(rect_of(&main, 2), Rect { x: 1152, y: 0, w: 768, h: 540 });
        assert_eq!(rect_of(&main, 3), Rect { x: 1152, y: 540, w: 768, h: 540 });
        let grid5 = grow(Family::Grid, 5);
        // Three columns: two rows, two rows, one.
        let widths: Vec<i32> = grid5.rects(AREA, 0).iter().map(|r| r.w).collect();
        assert_eq!(widths, vec![640, 640, 640, 640, 640]);
        assert_eq!(rect_of(&grid5, 5).h, 1080);
        for family in Family::ALL {
            for n in 1..=MAX_TILES as isize {
                let tree = grow(family, n);
                covers(&tree);
                assert!(zones::within_limits(&tree.layout()), "{family:?} {n}");
            }
        }
    }

    #[test]
    fn closing_a_window_lets_its_neighbours_fill_the_gap() {
        for family in Family::ALL {
            let tree = grow(family, 5);
            let less = tree.remove(3).unwrap();
            let mut left: Vec<isize> = less.windows().collect();
            left.sort_unstable();
            assert_eq!((left, less.tiles.len()), (vec![1, 2, 4, 5], 4), "{family:?}");
            covers(&less);
            assert_eq!(less.remove(3), None);
        }
        // Smart: the sibling of the tile that went takes its space, nothing else moves.
        let three = grow(Family::Smart, 3);
        let two = three.remove(3).unwrap();
        assert_eq!(rect_of(&two, 1), Rect { x: 0, y: 0, w: 960, h: 1080 });
        assert_eq!(rect_of(&two, 2), rect_of(&three, 2));
        // The last window going leaves an empty tree.
        assert_eq!(grow(Family::Smart, 1).remove(1), Some(Tree::new(Family::Smart)));
    }

    #[test]
    fn a_window_moved_by_hand_leaves_its_tile_empty_for_the_next() {
        let three = grow(Family::Smart, 3);
        let left = three.vacate(2).unwrap();
        assert_eq!(left.rects(AREA, 0), three.rects(AREA, 0));
        assert_eq!(left.zone_of(2), None);
        let (next, put) = left.insert(AREA, 0, 9, NONE).unwrap();
        assert_eq!(put, Put::Tile(three.zone_of(2).unwrap()));
        assert_eq!(next.rects(AREA, 0), three.rects(AREA, 0));
        // A window too big for the empty tile splits another instead.
        let (next, put) = left.insert(AREA, 0, 9, (1000, 100)).unwrap();
        assert_eq!((put, next.tiles.len()), (Put::Tile(3), 4));
        // And one no tile has room for stacks.
        let (_, put) = left.insert(AREA, 0, 9, (1900, 1000)).unwrap();
        assert_eq!(put, Put::Stack(1));
    }

    #[test]
    fn a_window_that_cant_shrink_to_its_share_stacks_on_the_largest() {
        let two = grow(Family::Smart, 2);
        // No share is big enough for it, whatever the others give up.
        let (same, put) = two.insert(AREA, 0, 3, (1900, 1000)).unwrap();
        assert_eq!((same, put), (two.clone(), Put::Stack(1)));
        // And when its own smallest size would leave too little for a window already tiled.
        let mut wide = Tree::new(Family::Columns);
        wide = wide.insert(AREA, 0, 1, (1200, 100)).unwrap().0;
        assert_eq!(wide.insert(AREA, 0, 2, (721, 100)).unwrap().1, Put::Stack(1));
        // A full screen stacks too.
        let full = grow(Family::Columns, MAX_TILES as isize);
        assert!(matches!(full.insert(AREA, 0, 99, NONE).unwrap().1, Put::Stack(_)));
        // Tiled already is no insert, and an empty tree takes any window.
        assert_eq!(two.insert(AREA, 0, 2, NONE), None);
        assert!(Tree::new(Family::Grid).insert(AREA, 0, 1, (5000, 5000)).is_some());
    }

    #[test]
    fn neighbours_make_room_before_a_window_stacks() {
        let widths = |t: &Tree| t.rects(AREA, 0).iter().map(|r| r.w).collect::<Vec<_>>();
        // 1200 and 720 share the screen, though an even half is too small for the first.
        let wide = Tree::new(Family::Columns).insert(AREA, 0, 1, (1200, 100)).unwrap().0;
        let (two, put) = wide.insert(AREA, 0, 2, (720, 100)).unwrap();
        assert_eq!((put, widths(&two)), (Put::Tile(1), vec![1200, 720]));
        // The others share what is left evenly.
        let (three, put) = wide.insert(AREA, 0, 2, NONE).unwrap().0.insert(AREA, 0, 3, NONE).unwrap();
        assert_eq!((put, widths(&three)), (Put::Tile(2), vec![1200, 360, 360]));
        // Wherever in the row the wide one is.
        let last = grow(Family::Columns, 2).insert(AREA, 0, 3, (1000, 100)).unwrap().0;
        assert_eq!(widths(&last), vec![460, 460, 1000]);
        // Smart splits the other way when side by side can't hold both.
        let smart = Tree::new(Family::Smart).insert(AREA, 0, 1, (1200, 100)).unwrap().0;
        let (two, put) = smart.insert(AREA, 0, 2, (1000, 300)).unwrap();
        assert_eq!(put, Put::Tile(1));
        assert_eq!(two.rects(AREA, 0), vec![Rect { h: 540, ..AREA }, Rect { y: 540, h: 540, ..AREA }]);
    }

    #[test]
    fn a_tree_that_fits_keeps_its_sizes() {
        let mut tree = grow(Family::MainStack, 3);
        tree.node = Some(zones::set_ratio(tree.node.as_ref().unwrap(), &[], 0.3));
        assert_eq!(tree.fitted(AREA, 8), Some(tree.clone()));
        // The main window's share goes up only as far as its smallest size.
        tree.tiles[0].min = (1000, 0);
        let fitted = tree.fitted(AREA, 8).unwrap();
        assert_eq!(fitted.rects(AREA, 8)[0].w, 1000);
        // Fitting twice is fitting once, which Undo of a reset relies on.
        assert_eq!(fitted.fitted(AREA, 8).as_ref(), Some(&fitted));
        tree.tiles[1].min = (1000, 0);
        assert_eq!(tree.fitted(AREA, 8), None);
    }

    /// No overlap, nothing outside the area, no zero-size zone, one zone per tile.
    fn sound(tree: &Tree, area: Rect, gap: i32) {
        if tree.node.is_none() {
            assert!(tree.tiles.is_empty());
            return;
        }
        let rects = tree.rects(area, gap);
        assert_eq!(rects.len(), tree.tiles.len());
        for (i, r) in rects.iter().enumerate() {
            assert!(r.w > 0 && r.h > 0, "{r:?}");
            assert!(r.x >= area.x && r.y >= area.y && r.x + r.w <= area.x + area.w && r.y + r.h <= area.y + area.h);
            for o in &rects[i + 1..] {
                let apart = r.x + r.w <= o.x || o.x + o.w <= r.x || r.y + r.h <= o.y || o.y + o.h <= r.y;
                assert!(apart, "{r:?} overlaps {o:?}");
            }
        }
        let mut seen: Vec<isize> = tree.windows().collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), tree.windows().count(), "a window is in two tiles");
        assert!(tree.tiles.len() <= MAX_TILES);
        assert!(zones::within_limits(&tree.layout()));
    }

    #[test]
    fn odd_areas_and_gaps_stay_sound_for_every_family() {
        let areas = [
            Rect { x: 0, y: 0, w: 1366, h: 728 },
            Rect { x: -2560, y: 40, w: 2560, h: 1392 },
            Rect { x: 7, y: 3, w: 1001, h: 997 },
            Rect { x: 0, y: 0, w: 800, h: 600 },
        ];
        for area in areas {
            for gap in [0, 8, 12] {
                for family in Family::ALL {
                    let mut tree = Tree::new(family);
                    for h in 1..=14 {
                        tree = tree.insert(area, gap, h, NONE).unwrap().0;
                        sound(&tree, area, gap);
                    }
                }
            }
        }
    }

    /// A small fixed-seed generator, so the walk is the same on every run.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self, below: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % below
        }
    }

    #[test]
    fn random_steps_keep_the_tree_sound() {
        for family in Family::ALL {
            let mut rng = Lcg(0x5eed ^ family as u64);
            let mut tree = Tree::new(family);
            let mut known: Vec<isize> = Vec::new();
            for step in 0..4000 {
                let next = step as isize + 100;
                match rng.next(10) {
                    0..=4 => {
                        let min = (rng.next(900) as i32, rng.next(600) as i32);
                        if let Some((t, put)) = tree.insert(AREA, 8, next, min) {
                            if let Put::Tile(_) = put {
                                known.push(next);
                                // One that took an empty tile changed no sizes, so others may be tight still.
                                let full = tree.tiles.iter().all(|t| t.hwnd.is_some());
                                assert!(!full || tree.node.is_none() || t.fits(AREA, 8), "{family:?} {step}");
                            }
                            if let Some(fitted) = t.fitted(AREA, 8) {
                                assert!(fitted.fits(AREA, 8));
                                assert_eq!(fitted.fitted(AREA, 8).as_ref(), Some(&fitted));
                            }
                            tree = t;
                        }
                    }
                    5..=6 if !known.is_empty() => {
                        let h = known.remove(rng.next(known.len() as u64) as usize);
                        tree = tree.remove(h).unwrap();
                    }
                    7 if !known.is_empty() => {
                        let h = known.remove(rng.next(known.len() as u64) as usize);
                        tree = tree.vacate(h).unwrap();
                    }
                    8 => {
                        let to = Family::ALL[rng.next(Family::ALL.len() as u64) as usize];
                        tree = tree.with_family(to, AREA, 8);
                        // An empty tile goes with another family.
                        assert_eq!(tree.windows().count(), known.len());
                    }
                    _ => {}
                }
                sound(&tree, AREA, 8);
                let mut have: Vec<isize> = tree.windows().collect();
                let mut want = known.clone();
                have.sort_unstable();
                want.sort_unstable();
                assert_eq!(have, want, "{family:?} step {step}");
            }
        }
    }

    #[test]
    fn smart_removes_with_empty_tiles_about() {
        let three = grow(Family::Smart, 3);
        let holed = three.vacate(2).unwrap();
        let less = holed.remove(1).unwrap();
        assert_eq!((less.tiles.len(), less.windows().collect::<Vec<_>>()), (2, vec![3]));
        covers(&less);
        // The last window going, with only empty tiles left, leaves an empty tree.
        assert_eq!(less.remove(3), Some(Tree::new(Family::Smart)));
        // Every tile empty keeps the shape, and each window can go back to its own.
        let rested = three.vacate(1).unwrap().vacate(2).unwrap().vacate(3).unwrap();
        assert_eq!(rested.rects(AREA, 0), three.rects(AREA, 0));
        let back = rested.back_to(2, 2, NONE).unwrap();
        assert_eq!(back.zone_of(2), three.zone_of(2));
        assert_eq!(back.back_to(2, 9, NONE), None);
    }

    #[test]
    fn fixed_families_fill_an_empty_tile_first_then_close_up() {
        for family in [Family::Columns, Family::MainStack, Family::Grid] {
            let four = grow(family, 4);
            let holed = four.vacate(2).unwrap();
            let (filled, put) = holed.insert(AREA, 0, 9, NONE).unwrap();
            assert_eq!((put, filled.rects(AREA, 0)), (Put::Tile(four.zone_of(2).unwrap()), four.rects(AREA, 0)));
            let less = filled.remove(9).unwrap();
            assert_eq!(less.tiles.len(), 3, "{family:?}");
            covers(&less);
        }
    }

    #[test]
    fn counts_and_shapes_by_family() {
        for n in 1..=MAX_TILES {
            let cols = (1..=n).find(|c| c * c >= n).unwrap();
            let grid = grow(Family::Grid, n as isize);
            covers(&grid);
            let mut lefts: Vec<i32> = grid.rects(AREA, 0).iter().map(|r| r.x).collect();
            lefts.dedup();
            assert_eq!((grid.tiles.len(), lefts.len()), (n, cols), "grid of {n}");
        }
        let main = grow(Family::MainStack, 2);
        assert_eq!(main.rects(AREA, 0).iter().map(|r| r.w).collect::<Vec<_>>(), vec![1152, 768]);
        assert_eq!(grow(Family::Columns, 1).rects(AREA, 0), vec![AREA]);
    }

    #[test]
    fn main_stack_keeps_a_handle_dragged_main_share() {
        let mut three = grow(Family::MainStack, 3);
        three.node = Some(zones::set_ratio(&three.layout(), &[], 0.75));
        let four = three.insert(AREA, 0, 4, NONE).unwrap().0;
        assert_eq!(four.rects(AREA, 0)[0].w, 1440);
        assert_eq!(four.remove(4).unwrap().rects(AREA, 0)[0].w, 1440);
    }

    #[test]
    fn smart_with_a_window_past_its_share_loses_none() {
        let mut tree = Tree::new(Family::Columns);
        for h in 1..=MAX_TILES as isize {
            tree = tree.insert(AREA, 0, h, NONE).unwrap().0;
        }
        tree.tiles[0].min = (1900, 1000);
        let smart = tree.with_family(Family::Smart, AREA, 0);
        assert_eq!(smart.windows().count(), MAX_TILES);
        assert_eq!(smart.tiles[smart.zone_of(1).unwrap()].min, (1900, 1000));
    }

    #[test]
    fn a_window_counts_as_moved_off_its_tile() {
        let at = Rect { x: 0, y: 0, w: 960, h: 1080 };
        assert!(!moved(at, at, true));
        // A terminal a few characters short of its tile stays.
        assert!(!moved(Rect { w: 930, h: 1050, ..at }, at, true));
        assert!(moved(Rect { w: 900, ..at }, at, true));
        assert!(!moved(Rect { w: 900, ..at }, at, false));
        assert!(moved(Rect { x: 5, ..at }, at, true));
        assert!(moved(Rect { w: 965, ..at }, at, true));
        assert!(!moved(Rect { x: 4, w: 964, ..at }, at, true));
    }

    #[test]
    fn only_a_window_nobody_else_placed_moves() {
        assert!(may_move(&Seen::default()));
        for s in [
            Seen { floated: true, ..Seen::default() },
            Seen { moved: true, ..Seen::default() },
            Seen { away: true, ..Seen::default() },
            Seen { gone: true, ..Seen::default() },
        ] {
            assert!(!may_move(&s), "{s:?}");
        }
        assert!(!floats(&Seen { away: true, ..Seen::default() }));
        assert!(!floats(&Seen { moved: true, gone: true, ..Seen::default() }));
        assert!(floats(&Seen { moved: true, away: true, ..Seen::default() }));
    }

    #[test]
    fn the_plan_floats_and_closes_up_before_anything_moves() {
        let four = grow(Family::Smart, 4);
        // 1 moved by hand, 2 closed unseen, 3 floated with a stacked window 9 under it.
        let seen = |h: isize| Seen { moved: h == 1, gone: h == 2, floated: h == 3, ..Seen::default() };
        let heir = |h: isize| (h == 3).then_some((9, (0, 0)));
        let plan = plan_apply(&four, seen, heir);
        let mut floated = plan.floated.clone();
        floated.sort_unstable();
        assert_eq!((plan.left, floated, plan.heirs), (vec![2], vec![1, 3], vec![(3, 9)]));
        let mut moves = plan.moves.clone();
        moves.sort_unstable();
        assert_eq!(moves, vec![4, 9]);
        assert_eq!(plan.tree.tiles.len(), 2);
        sound(&plan.tree, AREA, 0);
        // A capture or Quick save stamps windows but moves none: nothing floats.
        let quiet = plan_apply(&four, |_| Seen::default(), |_| None);
        assert_eq!((&quiet.tree, quiet.moves), (&four, four.windows().collect::<Vec<_>>()));
    }

    #[test]
    fn closing_a_minimized_tile_never_moves_a_hand_moved_window() {
        // Three windows; 2 was minimized, and 1 was moved by Win+Left since.
        let three = grow(Family::Smart, 3);
        let at = Instant::now();
        let rested = three.vacate(2).unwrap();
        let due = gaps_due(&[(three.zone_of(2).unwrap(), at, true)], None, at + GAP_AFTER);
        assert_eq!(due, vec![three.zone_of(2).unwrap()]);
        let mut tree = rested;
        for z in due {
            tree = tree.remove_zone(z).unwrap();
        }
        // The gap closing goes through the same plan as every move: the hand-moved window floats.
        let plan = plan_apply(&tree, |h| Seen { moved: h == 1, ..Seen::default() }, |_| None);
        assert_eq!((plan.floated, plan.moves), (vec![1], vec![3]));
    }

    #[test]
    fn win_d_keeps_every_tile_and_a_lone_minimize_closes() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        // Win+D: three minimized within a burst keep their tiles while restores keep coming.
        let burst = [(0, t0, true), (1, ms(40), true), (2, ms(90), true)];
        assert!(gaps_due(&burst, None, ms(29_000)).is_empty());
        assert!(gaps_due(&burst[1..], Some(ms(5000)), ms(34_000)).is_empty());
        // A burst with no restore for 30 s closes after all.
        assert_eq!(gaps_due(&burst, None, ms(30_100)), vec![2, 1, 0]);
        assert_eq!(gaps_due(&burst[1..], Some(ms(5000)), ms(35_000)), vec![2, 1]);
        // One minimize alone closes after the wait, not before.
        assert!(gaps_due(&[(1, t0, true)], None, ms(599)).is_empty());
        assert_eq!(gaps_due(&[(1, t0, true)], None, ms(600)), vec![1]);
        // A restore just now holds the others a moment longer.
        assert!(gaps_due(&[(1, t0, true)], Some(ms(900)), ms(1000)).is_empty());
        assert_eq!(gaps_due(&[(3, t0, true), (1, ms(2000), true)], None, ms(3000)), vec![3, 1]);
        // Windows a switch minimized together are no burst: they close at the normal wait.
        assert_eq!(gaps_due(&[(0, t0, false), (1, t0, false)], None, ms(600)), vec![1, 0]);
    }

    #[test]
    fn the_gap_timer_wakes_when_the_next_tile_is_due_and_never_without_one() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        assert_eq!(next_gap(&[], None), None);
        // A lone minimize wakes it at the normal wait, a later restore pushes that back.
        assert_eq!(next_gap(&[(1, t0, true)], None), Some(ms(600)));
        assert_eq!(next_gap(&[(1, t0, true)], Some(ms(900))), Some(ms(1500)));
        // Win+D: a burst wakes it only once its tiles may close, not every 600 ms.
        let burst = [(0, t0, true), (1, ms(40), true)];
        assert_eq!(next_gap(&burst, None), Some(t0 + BURST_KEEPS));
        // The soonest of several, and it matches what `gaps_due` closes then.
        let mixed = [(0, t0, true), (1, ms(40), true), (2, ms(5000), false)];
        let next = next_gap(&mixed, None).unwrap();
        assert_eq!(next, ms(5600));
        assert_eq!(gaps_due(&mixed, None, next), vec![2]);
        assert!(gaps_due(&mixed, None, next - Duration::from_millis(1)).is_empty());
    }

    #[test]
    fn a_stamped_window_is_tiled_only_when_asked_or_back_from_its_rest() {
        assert!(stamped_may_tile(true, false, false, false));
        assert!(stamped_may_tile(true, false, false, true));
        // A captured window, tiled, minimized and restored, takes a tile again.
        assert!(stamped_may_tile(false, true, true, false));
        // Not a restore during a switch or its grace, which may be the switch's own.
        assert!(!stamped_may_tile(false, true, true, true));
        // A window a workspace placed: a new one, or a restore of one tiling never held.
        assert!(!stamped_may_tile(false, false, false, false));
        assert!(!stamped_may_tile(false, true, false, false));
        assert!(!stamped_may_tile(false, false, true, false));
    }

    #[test]
    fn a_tree_is_stale_once_its_windows_report_only_another_desktop() {
        let (a, b) = (Some("A".to_string()), Some("B".to_string()));
        // Its desktop deleted: every window went to the neighbour, or closed. Only its trees
        // end on this; its id stays in the settings (D644).
        assert!(stale("A", &[b.clone(), b.clone()]));
        assert!(stale("A", &[b.clone(), None]));
        // One still there keeps it.
        assert!(!stale("A", &[b, a.clone()]));
        assert!(!stale("A", &[a]));
        // All closed, or none: it can't tell, so it stays.
        assert!(!stale("A", &[None, None]));
        assert!(!stale("A", &[]));
    }

    #[test]
    fn undo_of_free_all_tiles_again_only_the_windows_left_where_it_put_them() {
        let three = grow(Family::Smart, 3);
        // 2 was moved by hand since the free, 3 closed: 1 takes the whole screen back.
        let seen = |h: isize| Seen { moved: h == 2, gone: h == 3, ..Seen::default() };
        let plan = plan_apply(&three, seen, |_| None);
        assert_eq!((plan.left, plan.floated, plan.moves.clone()), (vec![3], vec![2], vec![1]));
        assert_eq!(plan.tree.rects(AREA, 0), vec![AREA]);
        // None moved: the tree comes back as it was.
        assert_eq!(plan_apply(&three, |_| Seen::default(), |_| None).tree, three);
    }

    #[test]
    fn undo_of_free_all_takes_only_a_window_still_where_it_was_left() {
        let at = Rect { x: 100, y: 100, w: 800, h: 600 };
        let here = |now: Rect, resizable: bool| untouched(Some(at), Some(now), resizable, false, false, false);
        assert!(here(at, true));
        // A few pixels off, as an app that settles does, still counts.
        assert!(here(Rect { x: 104, w: 796, ..at }, true));
        // Moved more than 4 px, bigger, or resized 48 px smaller: moved by hand.
        assert!(!here(Rect { x: 105, ..at }, true));
        assert!(!here(Rect { w: 805, ..at }, true));
        assert!(!here(Rect { w: 751, ..at }, true));
        // A window that can't be resized may come out smaller.
        assert!(here(Rect { w: 751, ..at }, false));
        // No frame now, or none recorded at the free.
        assert!(!untouched(Some(at), None, true, false, false, false));
        assert!(!untouched(None, Some(at), true, false, false, false));
        // Minimized or maximized, floated by hand, or tiled elsewhere since.
        assert!(!untouched(Some(at), Some(at), true, true, false, false));
        assert!(!untouched(Some(at), Some(at), true, false, true, false));
        assert!(!untouched(Some(at), Some(at), true, false, false, true));
    }

    #[test]
    fn after_a_pause_the_latest_of_each_arrival_is_taken_but_not_the_switchs() {
        let pending = vec![(1, "open"), (2, "restore"), (1, "again"), (3, "open")];
        let taken = after_pause(pending, |h| h == 3);
        assert_eq!(taken, vec![(2, "restore"), (1, "again")]);
        assert!(after_pause(Vec::<(isize, ())>::new(), |_| false).is_empty());
    }

    #[test]
    fn a_drag_decides_who_holds_each_zone() {
        // A swap: each window is recorded in the other's zone.
        let swapped = holders(2, &[Some(1), Some(2)], &[None, None], &[(0, 2, true), (1, 1, true)]);
        assert_eq!(swapped, vec![Some(2), Some(1)]);
        // A stack by S: the window tiling had there keeps the tile, whoever is on top.
        assert_eq!(holders(1, &[Some(1)], &[None], &[(0, 9, true), (0, 1, false)]), vec![Some(1)]);
        // A drop from elsewhere into an empty tile; else a stack's top, else the lowest handle.
        assert_eq!(holders(1, &[None], &[None], &[(0, 7, false), (0, 8, true)]), vec![Some(8)]);
        assert_eq!(holders(1, &[None], &[None], &[(0, 8, false), (0, 7, false)]), vec![Some(7)]);
        // Dragged out: its zone is empty, unless a minimized window waits for it.
        assert_eq!(holders(2, &[Some(1), Some(2)], &[None, Some(2)], &[(0, 1, true)]), vec![Some(1), Some(2)]);
        assert_eq!(holders(2, &[Some(1), Some(2)], &[None, None], &[(0, 1, true)]), vec![Some(1), None]);
    }

    #[test]
    fn another_family_keeps_the_windows_and_their_order() {
        let smart = grow(Family::Smart, 4);
        let order: Vec<isize> = smart.windows().collect();
        let cols = smart.vacate(order[1]).unwrap().with_family(Family::Columns, AREA, 0);
        let kept: Vec<isize> = order.iter().copied().filter(|h| *h != order[1]).collect();
        assert_eq!(cols.windows().collect::<Vec<_>>(), kept);
        assert_eq!(cols.tiles.len(), 3);
        let back = cols.with_family(Family::Smart, AREA, 0);
        assert_eq!(back.windows().count(), 3);
        covers(&back);
        assert_eq!(Family::parse("main_stack"), Some(Family::MainStack));
        assert_eq!(Family::parse("dwindle"), None);
    }

    #[test]
    fn evening_out_gives_every_family_its_proportions_back() {
        let ratio_of = |tree: &Tree| match tree.layout() {
            Node::Split { ratio, .. } => ratio,
            Node::Leaf(_) => panic!("no split"),
        };
        for family in Family::ALL {
            let tree = grow(family, 4);
            // Fresh from tiling a family is even already.
            assert_eq!(tree.evened(), tree, "{family:?}");
            let dragged = Tree { node: Some(zones::set_ratio(&tree.layout(), &[], 0.8)), ..tree.clone() };
            let even = dragged.evened();
            assert_eq!(even.tiles, tree.tiles, "{family:?} keeps the windows in their tiles");
            assert_eq!(even.layout(), tree.layout(), "{family:?}");
            covers(&even);
        }
        // Main + stack goes back to its default main share, whatever a handle gave it.
        let main = grow(Family::MainStack, 3);
        let dragged = Tree { node: Some(zones::set_ratio(&main.layout(), &[], 0.8)), ..main };
        assert_eq!(ratio_of(&dragged), 0.8);
        assert_eq!(ratio_of(&dragged.evened()), MAIN_SHARE);
        // Smart: every split back to halves, deep ones too, with the same shape.
        let smart = grow(Family::Smart, 4);
        let deep = Tree { node: Some(zones::set_ratio(&smart.layout(), &[true], 0.3)), ..smart.clone() };
        assert_ne!(deep.layout(), smart.layout());
        assert_eq!(deep.evened().layout(), smart.layout());
        // An empty tile keeps its place, and the splits even out around it.
        let gap = Tree { node: Some(zones::set_ratio(&smart.layout(), &[], 0.7)), ..smart.vacate(2).unwrap() };
        let even = gap.evened();
        assert_eq!(even.tiles, gap.tiles);
        assert_eq!(even.layout(), smart.layout());
        // Nothing tiled, nothing to even.
        assert_eq!(Tree::new(Family::Grid).evened(), Tree::new(Family::Grid));
    }
}
