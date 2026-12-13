//! Gradient stations: hill climb, side slope.

use bevy::prelude::*;

use super::{LABEL_HEIGHT, OBSTACLE_WIDTH, grade, level};
use crate::maps::course::{Align, CourseBuilder, Paint, Surface, at, at_height};

/// One climb getting steeper, degrees: each angle held over [`CLIMB_SEGMENT`] of slope.
const CLIMB_ANGLES: [f32; 8] = [10.0, 15.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0];
/// Slope length per angle: several vehicle lengths.
const CLIMB_SEGMENT: f32 = 15.0;
const CLIMB_TOP: f32 = 10.0;
/// Way down, past the top.
const DESCENT_ANGLE: f32 = 25.0;

pub(super) fn hill_climb(c: &mut CourseBuilder) -> f32 {
    let half = OBSTACLE_WIDTH * 0.5;
    // One convex block per segment, end to end: the profile is concave, a single hull
    // would flatten it. Shared faces face each other, culled.
    let block = |c: &mut CourseBuilder, start: (f32, f32), end: (f32, f32)| {
        let points: Vec<Vec3> = [start, end]
            .into_iter()
            .flat_map(|(d, y)| {
                [-half, half]
                    .into_iter()
                    .flat_map(move |x| [at(x, d), at_height(x, y, d)])
            })
            .collect();
        c.convex("Hill", &points, Surface::Accent);
    };
    let mut d = super::LANE_RUN_UP;
    let mut height = 0.0;
    for angle in CLIMB_ANGLES {
        let radians = angle.to_radians();
        let (run, rise) = (CLIMB_SEGMENT * radians.cos(), CLIMB_SEGMENT * radians.sin());
        level(c, d, &grade(angle));
        block(c, (d, height), (d + run, height + rise));
        // Marks on the slope itself: a bar where it starts, its angle in the middle.
        let frame = Transform::from_translation(at_height(0.0, height, d))
            .with_rotation(Quat::from_rotation_x(radians));
        c.paint_on(frame, |c| {
            c.paint_rect(Paint::White, 0.0, 0.0, OBSTACLE_WIDTH, 0.25);
            let text_d = CLIMB_SEGMENT * 0.5 - LABEL_HEIGHT * 0.5;
            c.paint_text(
                Paint::White,
                &grade(angle),
                0.0,
                text_d,
                LABEL_HEIGHT,
                Align::Center,
            );
        });
        d += run;
        height += rise;
    }
    block(c, (d, height), (d + CLIMB_TOP, height));
    d += CLIMB_TOP;
    level(c, d, &format!("descent · {}", grade(DESCENT_ANGLE)));
    let length = height / DESCENT_ANGLE.to_radians().tan();
    let descent = [Vec2::ZERO, Vec2::new(0.0, height), Vec2::new(length, 0.0)];
    let transform = Transform::from_translation(at(0.0, d));
    c.prism("Hill", &descent, OBSTACLE_WIDTH, transform, Surface::Accent);
    d + length
}

/// Side slope angles, degrees, rising to the right: well past the pickup's static rollover
/// (about 43°) and its grip (about 45°).
const SLOPE_ANGLES: [f32; 11] = [
    10.0, 15.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 55.0, 60.0,
];
/// Length held at each angle.
const SLOPE_HOLD: f32 = 20.0;
/// Twisted length between two angles.
const SLOPE_TRANSITION: f32 = 10.0;
/// Angle at both ends: almost flat, but a hull needs a volume.
const SLOPE_END_ANGLE: f32 = 0.5;
/// Length of the final twist back down.
const SLOPE_EXIT: f32 = 30.0;

pub(super) fn side_slope(c: &mut CourseBuilder) -> f32 {
    let mut d = super::LANE_RUN_UP;
    let mut previous = SLOPE_END_ANGLE;
    for angle in SLOPE_ANGLES {
        slope_block(c, (d, previous), (d + SLOPE_TRANSITION, angle));
        d += SLOPE_TRANSITION;
        level(c, d, &grade(angle));
        slope_block(c, (d, angle), (d + SLOPE_HOLD, angle));
        d += SLOPE_HOLD;
        previous = angle;
    }
    slope_block(c, (d, previous), (d + SLOPE_EXIT, SLOPE_END_ANGLE));
    d + SLOPE_EXIT
}

/// Slope between two (`d`, angle °) sections: low edge on the ground at the left, high edge
/// at the right. Different angles twist the surface.
fn slope_block(c: &mut CourseBuilder, start: (f32, f32), end: (f32, f32)) {
    let half = OBSTACLE_WIDTH * 0.5;
    let points: Vec<Vec3> = [start, end]
        .into_iter()
        .flat_map(|(d, angle)| {
            let top = OBSTACLE_WIDTH * angle.to_radians().tan();
            [at(-half, d), at(half, d), at_height(half, top, d)]
        })
        .collect();
    c.convex("Side slope", &points, Surface::Accent);
}
