//! Props station: cones laid out for a slalom and a double lane change, then heavier and
//! heavier bodies to push through. All dynamic, resettable ([`crate::reset::ResetTo`]) and
//! asleep once settled, so idle props cost nothing.

use std::f32::consts::FRAC_PI_2;

use avian3d::prelude::*;
use bevy::prelude::*;

use super::level;
use crate::maps::course::{CourseBuilder, Shape, at_height};

/// Clearance under each prop at spawn: they drop onto the ground instead of starting in it.
const DROP: f32 = 0.01;
/// Run from one group to the next.
const PITCH: f32 = 18.0;

const CONE_RADIUS: f32 = 0.18;
const CONE_HEIGHT: f32 = 0.7;
const CONE_MASS: f32 = 4.0;
/// Slalom on the lane's center line.
const SLALOM_SPACING: f32 = 12.0;
const SLALOM_CONES: u32 = 8;
/// Test pickup width, sizing the double lane change gates.
const VEHICLE_WIDTH: f32 = 1.85;
/// Cones per gate side: start, middle, end.
const GATE_CONES: u32 = 3;
const BARREL_RADIUS: f32 = 0.3;
const BARREL_HEIGHT: f32 = 0.9;
const EMPTY_BARREL_MASS: f32 = 15.0;
const FULL_BARREL_MASS: f32 = 200.0;
const CRATE: f32 = 0.8;
const CRATE_MASS: f32 = 30.0;
/// Crate wall: columns × rows.
const CRATE_WALL: (u32, u32) = (6, 3);
const LOG_RADIUS: f32 = 0.2;
const LOG_LENGTH: f32 = 3.0;
const LOG_MASS: f32 = 200.0;
const LOG_COUNT: u32 = 3;
const LOG_SPACING: f32 = 4.0;
/// Concrete barrier: length, height, thickness.
const BARRIER: Vec3 = Vec3::new(2.6, 0.8, 0.6);
const BARRIER_MASS: f32 = 1500.0;
const BLOCK: f32 = 1.3;
const BLOCK_MASS: f32 = 5000.0;

pub(super) fn props(c: &mut CourseBuilder) -> f32 {
    let orange = c.prop_material(Color::srgb(0.82, 0.4, 0.22));
    let steel = c.prop_material(Color::srgb(0.42, 0.52, 0.62));
    let wood = c.prop_material(Color::srgb(0.6, 0.48, 0.34));
    let concrete = c.prop_material(Color::srgb(0.72, 0.71, 0.68));
    let mut d = super::LANE_RUN_UP;

    let cone = c.shape(
        Cone::new(CONE_RADIUS, CONE_HEIGHT),
        Collider::cone(CONE_RADIUS, CONE_HEIGHT),
    );
    level(c, d - 3.0, &format!("slalom · {SLALOM_SPACING} m"));
    for i in 0..SLALOM_CONES {
        let along = d + i as f32 * SLALOM_SPACING;
        standing(
            c,
            "Cone",
            &cone,
            0.0,
            along,
            CONE_HEIGHT,
            &orange,
            CONE_MASS,
        );
    }
    d += (SLALOM_CONES - 1) as f32 * SLALOM_SPACING + PITCH;

    level(c, d - 3.0, "double lane change");
    for (start, length, width, center) in lane_change_gates() {
        for side in [-1.0, 1.0] {
            let x = center + side * (width * 0.5 + CONE_RADIUS);
            for i in 0..GATE_CONES {
                let along = d + start + length * i as f32 / (GATE_CONES - 1) as f32;
                standing(c, "Cone", &cone, x, along, CONE_HEIGHT, &orange, CONE_MASS);
            }
        }
    }
    let (start, length, ..) = lane_change_gates()[2];
    d += start + length + PITCH;

    let barrel = c.shape(
        Cylinder::new(BARREL_RADIUS, BARREL_HEIGHT),
        Collider::cylinder(BARREL_RADIUS, BARREL_HEIGHT),
    );
    level(
        c,
        d - 3.0,
        &format!("empty barrels · {EMPTY_BARREL_MASS} kg"),
    );
    let pitch = 2.0 * BARREL_RADIUS + 0.2;
    for row in 0..3 {
        for x in spread(4, pitch) {
            let along = d + row as f32 * pitch;
            standing(
                c,
                "Barrel",
                &barrel,
                x,
                along,
                BARREL_HEIGHT,
                &steel,
                EMPTY_BARREL_MASS,
            );
        }
    }
    d += PITCH;

    level(c, d - 3.0, &format!("crates · {CRATE_MASS} kg"));
    let crate_shape = c.shape(
        Cuboid::from_length(CRATE),
        Collider::cuboid(CRATE, CRATE, CRATE),
    );
    let (columns, rows) = CRATE_WALL;
    for row in 0..rows {
        for x in spread(columns, CRATE + 0.01) {
            let position = at_height(x, (row as f32 + 0.5) * CRATE + DROP, d);
            let transform = Transform::from_translation(position);
            c.place_dynamic("Crate", &crate_shape, transform, wood.clone(), CRATE_MASS);
        }
    }
    d += PITCH;

    level(c, d - 3.0, &format!("logs · {LOG_MASS} kg"));
    let log = c.shape(
        Cylinder::new(LOG_RADIUS, LOG_LENGTH),
        Collider::cylinder(LOG_RADIUS, LOG_LENGTH),
    );
    for i in 0..LOG_COUNT {
        let position = at_height(0.0, LOG_RADIUS + DROP, d + i as f32 * LOG_SPACING);
        let transform =
            Transform::from_translation(position).with_rotation(Quat::from_rotation_z(FRAC_PI_2));
        c.place_dynamic("Log", &log, transform, wood.clone(), LOG_MASS);
    }
    d += (LOG_COUNT - 1) as f32 * LOG_SPACING + PITCH;

    level(c, d - 3.0, &format!("full barrels · {FULL_BARREL_MASS} kg"));
    for x in spread(6, 1.2) {
        standing(
            c,
            "Full barrel",
            &barrel,
            x,
            d,
            BARREL_HEIGHT,
            &steel,
            FULL_BARREL_MASS,
        );
    }
    d += PITCH;

    level(
        c,
        d - 3.0,
        &format!("barriers · {} t", BARRIER_MASS / 1000.0),
    );
    let barrier = c.shape(
        Cuboid::from_size(BARRIER),
        Collider::cuboid(BARRIER.x, BARRIER.y, BARRIER.z),
    );
    for x in spread(3, BARRIER.x + 0.05) {
        standing(
            c,
            "Barrier",
            &barrier,
            x,
            d,
            BARRIER.y,
            &concrete,
            BARRIER_MASS,
        );
    }
    d += PITCH;

    level(c, d - 3.0, &format!("block · {} t", BLOCK_MASS / 1000.0));
    let block = c.shape(
        Cuboid::from_length(BLOCK),
        Collider::cuboid(BLOCK, BLOCK, BLOCK),
    );
    standing(c, "Block", &block, 0.0, d, BLOCK, &concrete, BLOCK_MASS);
    d + BLOCK
}

/// Gates after ISO 3888-1, sized for the test pickup: (start, length, width, center offset
/// to the right), meters. The gaps between gates are free.
fn lane_change_gates() -> [(f32, f32, f32, f32); 3] {
    let b = VEHICLE_WIDTH;
    let (w1, w3, w5) = (1.1 * b + 0.25, 1.2 * b + 0.25, 1.3 * b + 0.25);
    // Right edges: section 3's lies 3.5 m left of section 1's, section 5's in line with it.
    let offset3 = w1 * 0.5 - 3.5 - w3 * 0.5;
    let offset5 = w1 * 0.5 - w5 * 0.5;
    [
        (0.0, 15.0, w1, 0.0),
        (45.0, 25.0, w3, offset3),
        (95.0, 15.0, w5, offset5),
    ]
}

/// `count` positions across the lane, `pitch` apart, centered.
fn spread(count: u32, pitch: f32) -> impl Iterator<Item = f32> {
    (0..count).map(move |i| (i as f32 - (count - 1) as f32 * 0.5) * pitch)
}

/// Prop centered on its height, standing on the ground at (`x`, `d`).
fn standing(
    c: &mut CourseBuilder,
    name: &'static str,
    shape: &Shape,
    x: f32,
    d: f32,
    height: f32,
    material: &Handle<StandardMaterial>,
    mass: f32,
) {
    let transform = Transform::from_translation(at_height(x, height * 0.5 + DROP, d));
    c.place_dynamic(name, shape, transform, material.clone(), mass);
}
