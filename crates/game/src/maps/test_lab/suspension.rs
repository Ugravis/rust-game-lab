//! Suspension stations: steps & bumps, whoops & washboard, jumps.

use bevy::prelude::*;

use super::{OBSTACLE_WIDTH, TRACK, cm, level};
use crate::maps::course::{CourseBuilder, Surface, at, half_sine, trapezoid};

/// Full-width square steps (up, then down after [`STEP_LENGTH`]), meters.
const STEP_HEIGHTS: [f32; 7] = [0.05, 0.1, 0.15, 0.2, 0.3, 0.4, 0.5];
const STEP_LENGTH: f32 = 4.0;
/// Full-width round bumps (speed bumps), meters.
const BUMP_HEIGHTS: [f32; 5] = [0.05, 0.1, 0.15, 0.2, 0.3];
/// Bumps under the left wheels only: a roll impulse.
const SIDE_BUMP_HEIGHTS: [f32; 3] = [0.1, 0.2, 0.3];
const SIDE_BUMP_WIDTH: f32 = 1.0;
/// Staircase up then down, in the middle of the station: steps, rise and tread, meters.
const STAIR_STEPS: u32 = 5;
const STAIR_RISE: f32 = 0.25;
const STAIR_TREAD: f32 = 2.0;
/// Landing at the top.
const STAIR_LANDING: f32 = 4.0;
/// Distance between two single obstacles.
const PITCH: f32 = 15.0;
/// Distance between two groups of a lane.
const GROUP_GAP: f32 = 15.0;

pub(super) fn steps_and_bumps(c: &mut CourseBuilder) -> f32 {
    let mut d = super::LANE_RUN_UP;
    for height in STEP_HEIGHTS {
        level(c, d - 3.0, &format!("step · {}", cm(height)));
        let profile = trapezoid(0.0, STEP_LENGTH, 0.0, height);
        c.prism(
            "Step",
            &profile,
            OBSTACLE_WIDTH,
            Transform::from_translation(at(0.0, d)),
            Surface::Accent,
        );
        d += PITCH;
    }
    d += GROUP_GAP;
    d = stairs(c, d) + GROUP_GAP;
    for height in BUMP_HEIGHTS {
        level(c, d - 3.0, &format!("bump · {}", cm(height)));
        let profile = half_sine(bump_length(height), height, 10);
        c.prism(
            "Bump",
            &profile,
            OBSTACLE_WIDTH,
            Transform::from_translation(at(0.0, d)),
            Surface::Accent,
        );
        d += PITCH;
    }
    d += GROUP_GAP;
    for height in SIDE_BUMP_HEIGHTS {
        level(c, d - 3.0, &format!("left wheels · {}", cm(height)));
        let profile = half_sine(bump_length(height), height, 10);
        let transform = Transform::from_translation(at(-TRACK * 0.5, d));
        c.prism(
            "Side bump",
            &profile,
            SIDE_BUMP_WIDTH,
            transform,
            Surface::Accent,
        );
        d += PITCH;
    }
    d
}

/// Staircase from `d`: one block per tread, up, landing, down. Blocks touch without
/// overlapping: no coplanar faces to z-fight. Returns its far end.
fn stairs(c: &mut CourseBuilder, d: f32) -> f32 {
    level(
        c,
        d - 3.0,
        &format!("stairs · {STAIR_STEPS} × {}", cm(STAIR_RISE)),
    );
    let steps = STAIR_STEPS as f32;
    let length = 2.0 * STAIR_TREAD * steps + STAIR_LANDING;
    let mut block = |start: f32, length: f32, height: f32| {
        let profile = trapezoid(0.0, length, 0.0, height);
        let transform = Transform::from_translation(at(0.0, d + start));
        c.prism(
            "Stair",
            &profile,
            OBSTACLE_WIDTH,
            transform,
            Surface::Accent,
        );
    };
    for step in 0..STAIR_STEPS {
        let (offset, height) = (step as f32 * STAIR_TREAD, (step + 1) as f32 * STAIR_RISE);
        block(offset, STAIR_TREAD, height);
        block(length - offset - STAIR_TREAD, STAIR_TREAD, height);
    }
    block(
        steps * STAIR_TREAD,
        STAIR_LANDING,
        (steps + 1.0) * STAIR_RISE,
    );
    d + length
}

/// Length of a round bump: longer as it rises, like real speed bumps.
fn bump_length(height: f32) -> f32 {
    1.2 + 4.0 * height
}

/// Rows of adjacent half sine humps: (wavelength, height, row length), meters. Washboard
/// first (high frequency, small amplitude), then whoops.
const WAVES: [(f32, f32, f32); 5] = [
    (0.5, 0.03, 40.0),
    (1.0, 0.06, 40.0),
    (3.0, 0.15, 45.0),
    (5.0, 0.3, 60.0),
    (8.0, 0.5, 80.0),
];

pub(super) fn whoops(c: &mut CourseBuilder) -> f32 {
    let mut d = super::LANE_RUN_UP;
    for (wavelength, height, length) in WAVES {
        level(c, d - 3.0, &format!("{wavelength} m · {}", cm(height)));
        let Some(hump) = c.prism_shape(&half_sine(wavelength, height, 8), OBSTACLE_WIDTH) else {
            continue;
        };
        let count = (length / wavelength) as u32;
        for i in 0..count {
            let transform = Transform::from_translation(at(0.0, d + i as f32 * wavelength));
            c.place("Hump", &hump, transform, Surface::Accent);
        }
        d += count as f32 * wavelength + GROUP_GAP;
    }
    d
}

/// Kickers: (height m, ramp angle °), vertical back face after a short lip.
const KICKERS: [(f32, f32); 3] = [(0.4, 12.0), (0.8, 16.0), (1.2, 20.0)];
const KICKER_LIP: f32 = 0.5;
/// Tabletops: (height m, ramp angle °, top length m), landing on the down ramp.
const TABLETOPS: [(f32, f32, f32); 2] = [(1.5, 18.0, 10.0), (2.5, 22.0, 14.0)];
/// Drop-offs: height, m, reached by a gentle ramp, left by a vertical drop.
const DROPS: [f32; 2] = [1.0, 2.0];
const DROP_RAMP_ANGLE: f32 = 8.0;
const DROP_TOP: f32 = 12.0;
/// Free landing zone after each jump.
const LANDING: f32 = 40.0;

pub(super) fn jumps(c: &mut CourseBuilder) -> f32 {
    let mut d = super::LANE_RUN_UP;
    for (height, angle) in KICKERS {
        let up = height / angle.to_radians().tan();
        let label = format!("kicker · {height} m");
        d = jump(c, d, &label, trapezoid(up, KICKER_LIP, 0.0, height));
    }
    for (height, angle, top) in TABLETOPS {
        let ramp = height / angle.to_radians().tan();
        let label = format!("tabletop · {height} m");
        d = jump(c, d, &label, trapezoid(ramp, top, ramp, height));
    }
    for height in DROPS {
        let up = height / DROP_RAMP_ANGLE.to_radians().tan();
        d = jump(
            c,
            d,
            &format!("drop · {height} m"),
            trapezoid(up, DROP_TOP, 0.0, height),
        );
    }
    d
}

/// One jump at `d`, then its landing zone: returns where the next one starts.
fn jump(c: &mut CourseBuilder, d: f32, label: &str, profile: Vec<Vec2>) -> f32 {
    level(c, d - 3.0, label);
    let length = profile.last().map_or(0.0, |p| p.x);
    c.prism(
        "Jump",
        &profile,
        OBSTACLE_WIDTH,
        Transform::from_translation(at(0.0, d)),
        Surface::Accent,
    );
    d + length + LANDING
}
