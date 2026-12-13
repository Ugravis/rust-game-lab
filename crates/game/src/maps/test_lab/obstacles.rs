//! Obstacle stations: branches & logs, rocks. Scattered with a fixed seed: the same course
//! on every load, so runs compare.

use std::f32::consts::{FRAC_PI_2, PI};
use std::ops::Range;

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{OBSTACLE_WIDTH, cm, level};
use crate::maps::course::{CourseBuilder, Rng, Shape, Surface, at, at_height};

const SEED: u64 = 0x7E57_1AB0;
const GAP: f32 = 12.0;

/// Scattered branches lying in any direction.
struct BranchZone {
    label: &'static str,
    radii: &'static [f32],
    lengths: &'static [f32],
    /// Along the lane, meters.
    length: f32,
    /// Branches per square meter.
    density: f32,
}

const BRANCH_ZONES: [BranchZone; 2] = [
    BranchZone {
        label: "thin branches",
        radii: &[0.025, 0.04],
        lengths: &[1.0, 1.8, 2.6],
        length: 50.0,
        density: 0.25,
    },
    BranchZone {
        label: "thick branches",
        radii: &[0.06, 0.08],
        lengths: &[1.2, 2.0, 3.0],
        length: 40.0,
        density: 0.15,
    },
];
/// Logs square across the lane, meters.
const LOG_RADII: [f32; 8] = [0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6];
const LOG_LENGTH: f32 = 7.0;
/// Logs at an angle: wheels meet them one at a time.
const ANGLED_LOG_RADII: [f32; 3] = [0.2, 0.3, 0.4];
const ANGLED_LOG_ANGLE: f32 = 30.0;
const LOG_PITCH: f32 = 14.0;

pub(super) fn branches_and_logs(c: &mut CourseBuilder) -> f32 {
    let mut rng = Rng::new(SEED);
    let mut d = super::LANE_RUN_UP;
    for zone in &BRANCH_ZONES {
        level(c, d - 3.0, zone.label);
        let mut shapes = Vec::new();
        for &radius in zone.radii {
            for &length in zone.lengths {
                shapes.push((log_shape(c, radius, length), radius));
            }
        }
        let count = (zone.length * OBSTACLE_WIDTH * zone.density) as u32;
        let half = OBSTACLE_WIDTH * 0.5;
        for _ in 0..count {
            let (shape, radius) = rng.pick(&shapes);
            let x = rng.range(-half..half);
            let along = d + rng.range(0.0..zone.length);
            let transform = log_transform(x, along, *radius, rng.range(0.0..PI));
            c.place("Branch", shape, transform, Surface::Wood);
        }
        d += zone.length + GAP;
    }
    for radius in LOG_RADII {
        level(c, d - 3.0, &format!("log · {}", cm(2.0 * radius)));
        let shape = log_shape(c, radius, LOG_LENGTH);
        c.place(
            "Log",
            &shape,
            log_transform(0.0, d, radius, 0.0),
            Surface::Wood,
        );
        d += LOG_PITCH;
    }
    d += GAP;
    for (index, radius) in ANGLED_LOG_RADII.into_iter().enumerate() {
        let label = format!("{ANGLED_LOG_ANGLE}° log · {}", cm(2.0 * radius));
        level(c, d - 3.0, &label);
        let shape = log_shape(c, radius, LOG_LENGTH / ANGLED_LOG_ANGLE.to_radians().cos());
        // Alternate sides: left wheels first, then right wheels first.
        let yaw = ANGLED_LOG_ANGLE.to_radians() * if index % 2 == 0 { 1.0 } else { -1.0 };
        c.place(
            "Log",
            &shape,
            log_transform(0.0, d, radius, yaw),
            Surface::Wood,
        );
        d += LOG_PITCH;
    }
    d
}

fn log_shape(c: &mut CourseBuilder, radius: f32, length: f32) -> Shape {
    let resolution = if radius < 0.1 { 6 } else { 16 };
    c.shape(
        Cylinder::new(radius, length).mesh().resolution(resolution),
        Collider::cylinder(radius, length),
    )
}

/// Lying on the ground at (`x`, `d`), across the lane when `yaw` is 0.
fn log_transform(x: f32, d: f32, radius: f32, yaw: f32) -> Transform {
    Transform::from_translation(at_height(x, radius, d))
        .with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_z(FRAC_PI_2))
}

/// Rock field: rocks sized in `radius` (horizontal, meters), `density` per square meter.
struct RockZone {
    radius: Range<f32>,
    density: f32,
}

/// Gravel to boulders past the pickup's clearance.
const ROCK_ZONES: [RockZone; 6] = [
    RockZone {
        radius: 0.05..0.1,
        density: 0.6,
    },
    RockZone {
        radius: 0.1..0.18,
        density: 0.4,
    },
    RockZone {
        radius: 0.18..0.28,
        density: 0.25,
    },
    RockZone {
        radius: 0.28..0.45,
        density: 0.15,
    },
    RockZone {
        radius: 0.45..0.7,
        density: 0.08,
    },
    RockZone {
        radius: 0.7..1.0,
        density: 0.05,
    },
];
const ROCK_ZONE_LENGTH: f32 = 40.0;
/// Shared rock shapes; each rock is one of them, scaled and turned.
const ROCK_VARIANTS: usize = 8;
/// Points per rock hull: enough facets to read as a rock, few enough to stay cheap.
const ROCK_POINTS: u32 = 28;
/// Share of a rock's height above the ground.
const ROCK_EXPOSED: f32 = 0.65;

pub(super) fn rocks(c: &mut CourseBuilder) -> f32 {
    let mut rng = Rng::new(SEED ^ 0x0C0C);
    let variants: Vec<(Shape, f32)> = (0..ROCK_VARIANTS)
        .filter_map(|_| rock_variant(c, &mut rng))
        .collect();
    let half = OBSTACLE_WIDTH * 0.5;
    let mut d = super::LANE_RUN_UP;
    for zone in &ROCK_ZONES {
        let (low, high) = (2.0 * zone.radius.start, 2.0 * zone.radius.end);
        level(
            c,
            d,
            &format!("rocks · {}–{}", (low * 100.0).round(), cm(high)),
        );
        let count = (ROCK_ZONE_LENGTH * OBSTACLE_WIDTH * zone.density) as u32;
        for _ in 0..count {
            let (shape, squash) = rng.pick(&variants);
            let scale = rng.range(zone.radius.clone());
            let height = (2.0 * ROCK_EXPOSED - 1.0) * squash * scale;
            let position = at(rng.range(-half..half), d + rng.range(0.0..ROCK_ZONE_LENGTH));
            let transform = Transform::from_translation(position + Vec3::Y * height)
                .with_rotation(Quat::from_rotation_y(rng.range(0.0..2.0 * PI)))
                .with_scale(Vec3::splat(scale));
            c.place("Rock", shape, transform, Surface::Rock);
        }
        d += ROCK_ZONE_LENGTH;
    }
    d
}

/// Unit rock: hull of jittered points on a squashed ellipsoid (horizontal radius about 1).
/// Returns it with its vertical radius.
fn rock_variant(c: &mut CourseBuilder, rng: &mut Rng) -> Option<(Shape, f32)> {
    let squash = rng.range(0.55..0.8);
    let stretch = rng.range(0.75..1.0);
    // Fibonacci sphere: evenly spread directions.
    let golden_angle = PI * (3.0 - 5.0_f32.sqrt());
    let points: Vec<Vec3> = (0..ROCK_POINTS)
        .map(|i| {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / ROCK_POINTS as f32;
            let ring = (1.0 - y * y).sqrt();
            let angle = i as f32 * golden_angle;
            let direction = Vec3::new(ring * angle.cos(), y, ring * angle.sin());
            direction * rng.range(0.8..1.0) * Vec3::new(1.0, squash, stretch)
        })
        .collect();
    Some((c.convex_shape(&points)?, squash))
}
