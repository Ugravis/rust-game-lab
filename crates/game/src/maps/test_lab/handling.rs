//! Handling area behind the spawn, paint only: long straight, skid pad.

use bevy::prelude::*;

use super::{LABEL_HEIGHT, LINE, NAME_HEIGHT};
use crate::maps::course::{Align, CourseBuilder, Paint};

/// Farthest distance behind the spawn used by the area, for the map bounds.
pub(super) const NEAR_EXTENT: f32 = 160.0;

/// Straight along +X, behind the spawn: acceleration, braking, top speed.
const STRAIGHT_LENGTH: f32 = 1400.0;
const STRAIGHT_Z: f32 = 40.0;
const STRAIGHT_HALF_WIDTH: f32 = 6.0;
/// Skid pad: concentric circles, steady-state cornering. Centered behind the spawn, past
/// the straight.
const SKID_PAD_CENTER: Vec3 = Vec3::new(0.0, 0.0, 110.0);
const SKID_PAD_RADII: [f32; 4] = [10.0, 20.0, 30.0, 40.0];
/// Paint only: the stations' color is unused.
const NO_ACCENT: Color = Color::WHITE;

pub(super) fn spawn(c: &mut CourseBuilder) {
    let straight_start = Vec3::new(-STRAIGHT_LENGTH * 0.5, 0.0, STRAIGHT_Z);
    let along_x = Transform::from_translation(straight_start).looking_to(Vec3::X, Vec3::Y);
    c.station("Long straight", along_x, NO_ACCENT, straight);
    // Faces away from the spawn: its text, painted on its near side, reads from there.
    let skid_pad_frame = Transform::from_translation(SKID_PAD_CENTER).looking_to(Vec3::Z, Vec3::Y);
    c.station("Skid pad", skid_pad_frame, NO_ACCENT, skid_pad);
}

/// Name, borders, start and finish lines, a tick every 10 m and a bar every 100 m.
fn straight(c: &mut CourseBuilder) {
    let width = 2.0 * STRAIGHT_HALF_WIDTH;
    c.paint_text(
        Paint::White,
        "STRAIGHT",
        0.0,
        -1.5 - NAME_HEIGHT,
        NAME_HEIGHT,
        Align::Center,
    );
    for side in [-1.0, 1.0] {
        let x = side * STRAIGHT_HALF_WIDTH;
        c.paint_rect(
            Paint::White,
            x,
            STRAIGHT_LENGTH * 0.5,
            LINE,
            STRAIGHT_LENGTH,
        );
    }
    for d in [0.0, STRAIGHT_LENGTH] {
        c.paint_rect(Paint::Yellow, 0.0, d, width, 0.5);
    }
    for tick in 1..(STRAIGHT_LENGTH / 10.0) as u32 {
        let d = tick as f32 * 10.0;
        if tick % 10 == 0 {
            c.paint_rect(Paint::White, 0.0, d, width, 0.3);
            let x = -STRAIGHT_HALF_WIDTH - 0.6;
            let label = format!("{d} m");
            c.paint_text(
                Paint::Yellow,
                &label,
                x,
                d - LABEL_HEIGHT * 0.5,
                LABEL_HEIGHT,
                Align::Right,
            );
        } else {
            for side in [-1.0, 1.0] {
                let x = side * (STRAIGHT_HALF_WIDTH - 0.4);
                c.paint_rect(Paint::White, x, d, 0.8, LINE);
            }
        }
    }
}

/// Rings, their radii on the near side, a cross at the center, the name before it all.
fn skid_pad(c: &mut CourseBuilder) {
    for radius in SKID_PAD_RADII {
        c.paint_ring(Paint::White, 0.0, 0.0, radius, 0.2);
        let label = format!("R{radius}");
        c.paint_text(
            Paint::Yellow,
            &label,
            0.0,
            -radius + 0.5,
            LABEL_HEIGHT,
            Align::Center,
        );
    }
    c.paint_rect(Paint::Yellow, 0.0, 0.0, 2.0, 0.2);
    c.paint_rect(Paint::Yellow, 0.0, 0.0, 0.2, 2.0);
    let outer = SKID_PAD_RADII[SKID_PAD_RADII.len() - 1];
    c.paint_text(
        Paint::White,
        "SKID PAD",
        0.0,
        -outer - 1.5 - NAME_HEIGHT,
        NAME_HEIGHT,
        Align::Center,
    );
}
