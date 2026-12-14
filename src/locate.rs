//! Find the pointer: the rules of the locator and the click ripple. When the pointer is
//! shaken, how a ring or a dimmed screen with a bright circle comes and goes, how a ripple
//! spreads, and how a ring's pixels are covered. The windows are the tray app's
//! (`locate_win`); everything here is pure.

use serde::{Deserialize, Serialize};

/// The most samples the shake detector keeps, newest last. A fixed ring, so a move allocates
/// nothing. Samples are at least `SAMPLE_GAP_MS` apart, so this covers `SAMPLES * SAMPLE_GAP_MS`
/// milliseconds, longer than any window, at any polling rate of a mouse.
pub const SAMPLES: usize = 128;
/// Moves closer in time than this share one sample, which keeps the newest place. A mouse
/// reports 125 to 1000 times a second, and the window is told by the clock, not by a count.
pub const SAMPLE_GAP_MS: u32 = 8;
/// After a shake is found, the next is looked for this many milliseconds later, so one shake is one cue.
pub const COOLDOWN_MS: u32 = 1500;
/// How long a ripple spreads and fades, in milliseconds.
pub const RIPPLE_MS: u32 = 450;
/// How long a ripple stays as it is, with Animation effects off.
pub const STATIC_RIPPLE_MS: u32 = 300;
/// How long the locator takes to come in and, at its end, to go out, in milliseconds.
const EASE_IN_MS: u32 = 150;
const EASE_OUT_MS: u32 = 300;
/// How dark the dim is at its darkest, out of 1.
pub const DIM_ALPHA: f32 = 0.6;

/// How easily a shake is found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sensitivity {
    Low,
    Medium,
    High,
}

/// What a shake takes at one sensitivity, in physical pixels and milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// All of a shake happens inside this long.
    pub window_ms: u32,
    /// Turns along one axis.
    pub turns: u32,
    /// A turn is this far back from the last far point.
    pub step_px: i32,
    /// The path of the moves together, at least.
    pub path_px: i32,
}

impl Sensitivity {
    /// "low", "medium" or "high". Anything else reads as "medium".
    pub fn parse(name: &str) -> Sensitivity {
        match name {
            "low" => Sensitivity::Low,
            "high" => Sensitivity::High,
            _ => Sensitivity::Medium,
        }
    }

    /// The hook keeps it as a number: 1 to 3, with 0 for off.
    pub fn code(self) -> u8 {
        match self {
            Sensitivity::Low => 1,
            Sensitivity::Medium => 2,
            Sensitivity::High => 3,
        }
    }

    pub fn from_code(code: u8) -> Option<Sensitivity> {
        match code {
            1 => Some(Sensitivity::Low),
            2 => Some(Sensitivity::Medium),
            3 => Some(Sensitivity::High),
            _ => None,
        }
    }

    pub fn params(self) -> Params {
        match self {
            Sensitivity::Low => Params { window_ms: 700, turns: 5, step_px: 60, path_px: 1200 },
            Sensitivity::Medium => Params { window_ms: 600, turns: 4, step_px: 40, path_px: 800 },
            Sensitivity::High => Params { window_ms: 500, turns: 3, step_px: 25, path_px: 400 },
        }
    }
}

/// What the locator shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Ring,
    /// The screen dims, with a bright circle at the pointer.
    Dim,
}

impl Look {
    /// "ring" or "dim". Anything else reads as "ring".
    pub fn parse(name: &str) -> Look {
        if name == "dim" { Look::Dim } else { Look::Ring }
    }
}

/// "Find the pointer": the locator and the click ripple. Each part is off until it is turned on.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LocateSettings {
    /// Shaking the pointer shows the locator.
    pub shake: bool,
    /// "low", "medium" or "high". Anything else reads as "medium".
    pub sensitivity: String,
    /// The locator shows where the pointer landed after a jump.
    pub after_jump: bool,
    /// "ring" or "dim". Anything else reads as "ring".
    pub look: String,
    /// "small", "medium" or "large". Anything else reads as "medium".
    pub size: String,
    /// `#RRGGBB` or a swatch name, "accent" being Windows' accent colour.
    pub color: String,
    /// The cues show in screen recordings and streams. Off, they are kept out of captures.
    pub show_in_recordings: bool,
    /// How long it stays: "short", "medium" or "long". Anything else reads as "medium".
    pub time: String,
    /// A ripple at every left or right click.
    pub ripple: bool,
    pub ripple_left_color: String,
    pub ripple_right_color: String,
}

impl Default for LocateSettings {
    fn default() -> Self {
        LocateSettings {
            shake: false,
            sensitivity: "medium".into(),
            after_jump: false,
            look: "ring".into(),
            size: "medium".into(),
            color: "accent".into(),
            show_in_recordings: false,
            time: "medium".into(),
            ripple: false,
            ripple_left_color: "accent".into(),
            ripple_right_color: "#F2F2F2".into(),
        }
    }
}

impl LocateSettings {
    pub fn sensitivity_kind(&self) -> Sensitivity {
        Sensitivity::parse(&self.sensitivity)
    }

    pub fn look_kind(&self) -> Look {
        Look::parse(&self.look)
    }

    /// The locator's circle across, in pixels at 100% scale.
    pub fn diameter_px(&self) -> u32 {
        match self.size.as_str() {
            "small" => 96,
            "large" => 256,
            _ => 160,
        }
    }

    /// How long the locator stays, in milliseconds.
    pub fn show_ms(&self) -> u32 {
        match self.time.as_str() {
            "short" => 700,
            "long" => 3000,
            _ => 1500,
        }
    }

    /// The shake the hook looks for, or `None` while it is off.
    pub fn watching_shake(&self) -> Option<Sensitivity> {
        self.shake.then(|| self.sensitivity_kind())
    }
}

/// One move of the pointer, in physical pixels and the hook's milliseconds.
#[derive(Clone, Copy)]
struct Sample {
    x: i32,
    y: i32,
    t: u32,
}

/// Finds a shake in the stream of the pointer's moves: quick turns back and forth along one
/// axis, over a long enough path, inside a short time. A slow drag, a straight sweep and a
/// wiggle spread over seconds are not one.
pub struct Shake {
    ring: [Sample; SAMPLES],
    start: usize,
    len: usize,
    /// When the last shake was found, for the cooldown.
    found: Option<u32>,
}

impl Default for Shake {
    fn default() -> Self {
        Shake::new()
    }
}

impl Shake {
    pub const fn new() -> Shake {
        Shake { ring: [Sample { x: 0, y: 0, t: 0 }; SAMPLES], start: 0, len: 0, found: None }
    }

    fn clear(&mut self) {
        self.start = 0;
        self.len = 0;
    }

    fn at(&self, i: usize) -> Sample {
        self.ring[(self.start + i) % SAMPLES]
    }

    /// One move of the pointer at `time`. `own` is a move Seam made itself, and `dragging` one
    /// with a button held: both are left out and start the look over. Whether this move
    /// completes a shake.
    pub fn feed(&mut self, params: Params, (x, y): (i32, i32), time: u32, own: bool, dragging: bool) -> bool {
        if own || dragging {
            self.clear();
            return false;
        }
        if let Some(at) = self.found {
            if time.wrapping_sub(at) < COOLDOWN_MS {
                return false;
            }
            self.found = None;
        }
        while self.len > 0 && time.wrapping_sub(self.at(0).t) > params.window_ms {
            self.start = (self.start + 1) % SAMPLES;
            self.len -= 1;
        }
        // A move soon after the last one only carries its place on; the sample keeps its time.
        if self.len > 0 && time.wrapping_sub(self.at(self.len - 1).t) < SAMPLE_GAP_MS {
            let last = (self.start + self.len - 1) % SAMPLES;
            self.ring[last].x = x;
            self.ring[last].y = y;
        } else {
            if self.len == SAMPLES {
                self.start = (self.start + 1) % SAMPLES;
                self.len -= 1;
            }
            self.ring[(self.start + self.len) % SAMPLES] = Sample { x, y, t: time };
            self.len += 1;
        }
        if self.len < 4 {
            return false;
        }
        let path: i32 = (1..self.len)
            .map(|i| {
                let (a, b) = (self.at(i - 1), self.at(i));
                (f64::from(b.x - a.x).hypot(f64::from(b.y - a.y))) as i32
            })
            .sum();
        let along_x = turns((0..self.len).map(|i| self.at(i).x), params.step_px);
        let along_y = turns((0..self.len).map(|i| self.at(i).y), params.step_px);
        if path < params.path_px || along_x.max(along_y) < params.turns {
            return false;
        }
        self.clear();
        self.found = Some(time);
        true
    }
}

/// How many times a run of positions turns back, each turn at least `step` back from the
/// farthest point reached the other way.
fn turns(values: impl Iterator<Item = i32>, step: i32) -> u32 {
    let (mut dir, mut far, mut count) = (0, None, 0);
    for v in values {
        let Some(f) = far else {
            far = Some(v);
            continue;
        };
        if dir == 0 {
            if (v - f).abs() >= step {
                dir = (v - f).signum();
                far = Some(v);
            }
        } else if (v - f) * dir > 0 {
            far = Some(v);
        } else if (f - v) * dir >= step {
            count += 1;
            dir = -dir;
            far = Some(v);
        }
    }
    count
}

/// How a cue looks at one moment: its size as a fraction of full, and its opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub scale: f32,
    pub alpha: f32,
}

fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// The locator `elapsed_ms` into its `total_ms`, or `None` once it is over. It closes in on the
/// pointer and fades in, stays, then fades out. With `animate` off it is there whole, then gone.
pub fn locator_frame(elapsed_ms: u32, total_ms: u32, animate: bool) -> Option<Frame> {
    if elapsed_ms >= total_ms {
        return None;
    }
    if !animate {
        return Some(Frame { scale: 1.0, alpha: 1.0 });
    }
    let come = ease_out(elapsed_ms as f32 / EASE_IN_MS as f32);
    let out = EASE_OUT_MS.min(total_ms / 2).max(1);
    let go = (total_ms - elapsed_ms) as f32 / out as f32;
    Some(Frame { scale: 1.5 - 0.5 * come, alpha: come.min(go.clamp(0.0, 1.0)) })
}

/// A ripple `elapsed_ms` after the click, or `None` once it is over. It spreads and fades; with
/// `animate` off it is one ring of a middle size for a moment.
pub fn ripple_frame(elapsed_ms: u32, animate: bool) -> Option<Frame> {
    if !animate {
        return (elapsed_ms < STATIC_RIPPLE_MS).then_some(Frame { scale: 0.6, alpha: 1.0 });
    }
    if elapsed_ms >= RIPPLE_MS {
        return None;
    }
    let t = elapsed_ms as f32 / RIPPLE_MS as f32;
    Some(Frame { scale: 0.25 + 0.75 * ease_out(t), alpha: 1.0 - t })
}

/// How much of a pixel `dist` from the middle a ring of `radius` and `thickness` covers, 0 to 1,
/// with a soft one-pixel edge.
pub fn ring_coverage(dist: f32, radius: f32, thickness: f32) -> f32 {
    (thickness / 2.0 + 0.5 - (dist - radius).abs()).clamp(0.0, 1.0)
}

/// How much of a pixel `dist` from the middle a disc of `radius` covers, 0 to 1.
pub fn disc_coverage(dist: f32, radius: f32) -> f32 {
    (radius + 0.5 - dist).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests;
