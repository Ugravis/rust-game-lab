//! Articulation stations: cross axle (diagonal humps) and ditches.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::{OBSTACLE_WIDTH, TRACK, WHEELBASE, cm, level};
use crate::maps::course::{CourseBuilder, Paint, Surface, at, half_sine};

/// Diagonal humps, meters: left, right, left... one wheelbase apart, so diagonal wheels
/// climb together and the other two hang.
const HUMP_HEIGHTS: [f32; 4] = [0.2, 0.4, 0.6, 0.8];
const HUMPS_PER_LEVEL: u32 = 12;
const HUMP_WIDTH: f32 = 1.6;
/// Flat run between two levels.
const PAUSE: f32 = 20.0;

pub(super) fn cross_axle(c: &mut CourseBuilder) -> f32 {
    let mut d = super::LANE_RUN_UP;
    for height in HUMP_HEIGHTS {
        level(c, d - 3.0, &format!("humps · {}", cm(height)));
        let length = 2.0 + 2.0 * height;
        let Some(hump) = c.prism_shape(&half_sine(length, height, 10), HUMP_WIDTH) else {
            continue;
        };
        for i in 0..HUMPS_PER_LEVEL {
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let position = at(side * TRACK * 0.5, d + i as f32 * WHEELBASE);
            c.place(
                "Cross axle hump",
                &hump,
                Transform::from_translation(position),
                Surface::Accent,
            );
        }
        d += (HUMPS_PER_LEVEL - 1) as f32 * WHEELBASE + length + PAUSE;
    }
    d
}

/// Ditches are dug in a deck over the whole lane, as thick as the deepest ditch plus a
/// floor, reached by ramps at both ends.
const DECK_FLOOR: f32 = 0.2;
const DECK_RAMP_ANGLE: f32 = 10.0;
/// Flat deck between a ramp and the nearest ditch (between two levels: [`PAUSE`]).
const DECK_LANDING: f32 = 10.0;
/// Width of the blend between a dug side and an intact side, across the lane center.
const SIDE_BLEND: f32 = 0.25;
/// Sample spacing along a rounded ditch.
const SAMPLE: f32 = 0.25;
/// Run of a trench's steep edge.
const TRENCH_EDGE: f32 = 0.15;

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Both,
    /// Left then right, ditch after ditch: diagonal wheels drop together.
    Alternate,
}

#[derive(Clone, Copy, PartialEq)]
enum Profile {
    /// Rounded: a full cosine period along the lane.
    Rounded,
    /// Flat bottom, steep edges.
    Trench,
}

struct DitchLevel {
    label: &'static str,
    profile: Profile,
    side: Side,
    depth: f32,
    /// Along the lane.
    length: f32,
    count: u32,
    /// Flat deck between two ditches of the level.
    gap: f32,
}

const DITCH_LEVELS: [DitchLevel; 5] = [
    DitchLevel {
        label: "ditches",
        profile: Profile::Rounded,
        side: Side::Both,
        depth: 0.3,
        length: 1.6,
        count: 6,
        gap: 1.5,
    },
    DitchLevel {
        label: "ditches",
        profile: Profile::Rounded,
        side: Side::Both,
        depth: 0.5,
        length: 2.4,
        count: 6,
        gap: 1.5,
    },
    DitchLevel {
        label: "ditches",
        profile: Profile::Rounded,
        side: Side::Both,
        depth: 0.8,
        length: 3.2,
        count: 6,
        gap: 1.5,
    },
    DitchLevel {
        label: "cross ditches",
        profile: Profile::Rounded,
        side: Side::Alternate,
        depth: 0.6,
        length: 3.2,
        count: 8,
        gap: 0.0,
    },
    DitchLevel {
        label: "trenches",
        profile: Profile::Trench,
        side: Side::Both,
        depth: 1.0,
        length: 2.0,
        count: 4,
        gap: 4.0,
    },
];

/// A ditch placed on the lane: from `start`, `level` sets its shape.
struct Ditch {
    start: f32,
    level: usize,
    /// Dug side when alternating: the left one, else the right one.
    left: bool,
}

impl Ditch {
    /// Depth at `u` meters into the ditch, before the share across the lane.
    fn dip(&self, u: f32) -> f32 {
        let level = &DITCH_LEVELS[self.level];
        if u <= 0.0 || u >= level.length {
            return 0.0;
        }
        match level.profile {
            Profile::Rounded => level.depth * 0.5 * (1.0 - (TAU * u / level.length).cos()),
            Profile::Trench => {
                let edge = (u.min(level.length - u) / TRENCH_EDGE).min(1.0);
                level.depth * edge
            }
        }
    }

    /// Share of the depth at `x` across the lane.
    fn share(&self, x: f32) -> f32 {
        match DITCH_LEVELS[self.level].side {
            Side::Both => 1.0,
            Side::Alternate => {
                let toward_dug = if self.left { -x } else { x };
                (0.5 + 0.5 * toward_dug / SIDE_BLEND).clamp(0.0, 1.0)
            }
        }
    }

    /// Samples along the ditch, both ends included.
    fn samples(&self) -> Vec<f32> {
        let level = &DITCH_LEVELS[self.level];
        match level.profile {
            Profile::Trench => [0.0, TRENCH_EDGE, level.length - TRENCH_EDGE, level.length]
                .map(|u| self.start + u)
                .to_vec(),
            Profile::Rounded => {
                let step = SAMPLE.min(level.length / 4.0);
                let count = (level.length / step).ceil() as u32;
                (0..=count)
                    .map(|i| self.start + level.length * i as f32 / count as f32)
                    .collect()
            }
        }
    }
}

pub(super) fn ditches(c: &mut CourseBuilder) -> f32 {
    let deck = DITCH_LEVELS.iter().map(|l| l.depth).fold(0.0, f32::max) + DECK_FLOOR;
    let ramp = deck / DECK_RAMP_ANGLE.to_radians().tan();
    let start = super::LANE_RUN_UP;

    let mut ditches = Vec::new();
    let mut d = start + ramp + DECK_LANDING;
    for (index, level) in DITCH_LEVELS.iter().enumerate() {
        let label = format!("{} · {}", level.label, cm(level.depth));
        super::level(c, d - 3.0, &label);
        // The level bar again, on the deck.
        c.paint_on(Transform::from_xyz(0.0, deck, 0.0), |c| {
            c.paint_rect(Paint::White, 0.0, d - 3.0, OBSTACLE_WIDTH, 0.25);
        });
        for i in 0..level.count {
            ditches.push(Ditch {
                start: d,
                level: index,
                left: i % 2 == 0,
            });
            d += level.length + level.gap;
        }
        d += PAUSE - level.gap;
    }
    let down = d - PAUSE + DECK_LANDING;
    let end = down + ramp;

    let mut along = vec![start, start + ramp];
    along.extend(ditches.iter().flat_map(Ditch::samples));
    along.extend([down, end]);
    along.sort_by(f32::total_cmp);
    along.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    let half = OBSTACLE_WIDTH * 0.5;
    let across = [-half, -SIDE_BLEND, SIDE_BLEND, half];

    let deck_at = |d: f32| {
        if d < start + ramp {
            deck * (d - start) / ramp
        } else if d > down {
            deck * (end - d) / ramp
        } else {
            deck
        }
    };
    let height = |d: f32, x: f32| {
        // Ditches are sorted: the last one starting at or before `d` is the only candidate.
        let last = ditches.partition_point(|ditch| ditch.start <= d);
        let dip = last.checked_sub(1).map_or(0.0, |k| {
            ditches[k].dip(d - ditches[k].start) * ditches[k].share(x)
        });
        deck_at(d).max(0.0) - dip
    };
    c.grid_block("Ditches", &along, &across, height, Surface::Accent);
    end
}
