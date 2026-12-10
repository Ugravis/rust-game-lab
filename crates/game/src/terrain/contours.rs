//! Contour lines: where the render mesh crosses a regular series of altitudes, as a line
//! mesh. Pure (no ECS access), so it runs on the generation thread.
//!
//! Computed on the render triangles themselves (not the grid): the lines lie exactly on
//! the visible surface. The result is a single static mesh, drawn in one call.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;

/// Every Nth line is an index line, drawn in another color.
const INDEX_EVERY: i32 = 5;
/// Lines float slightly above the surface, so the depth test never hides them in it.
const LIFT: f32 = 0.05;
/// Linear colors.
const MINOR: [f32; 4] = [0.6, 0.6, 0.6, 1.0];
const INDEX: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

/// Lines every `interval` meters, starting from altitude `base` (the water level: the
/// shoreline is always a line). `terrain` is a non-indexed triangle list.
pub fn build(terrain: &Mesh, base: f32, interval: f32) -> Mesh {
    let interval = interval.max(0.1);
    // Positions were inserted as `Float32x3` and are never quantized.
    let positions = terrain
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(|values| values.as_float3())
        .unwrap_or(&[]);

    let mut points: Vec<[f32; 3]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let (triangles, _) = positions.as_chunks::<3>();
    for tri in triangles {
        let p = tri.map(Vec3::from_array);
        let lo = p[0].y.min(p[1].y).min(p[2].y);
        let hi = p[0].y.max(p[1].y).max(p[2].y);
        let first = ((lo - base) / interval).ceil() as i32;
        let last = ((hi - base) / interval).floor() as i32;
        for level in first..=last {
            let altitude = base + level as f32 * interval;
            let Some((a, b)) = crossing(p, altitude) else {
                continue;
            };
            let color = if level % INDEX_EVERY == 0 {
                INDEX
            } else {
                MINOR
            };
            for end in [a, b] {
                points.push((end + Vec3::Y * LIFT).to_array());
                colors.push(color);
            }
        }
    }

    Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

/// The segment where the plane `y = altitude` cuts the triangle, if it does. A vertex
/// exactly at the altitude counts as above: a line never degenerates to a point.
fn crossing(p: [Vec3; 3], altitude: f32) -> Option<(Vec3, Vec3)> {
    let mut ends = [Vec3::ZERO; 2];
    let mut count = 0;
    for (a, b) in [(0, 1), (1, 2), (2, 0)] {
        let (pa, pb) = (p[a], p[b]);
        if (pa.y >= altitude) != (pb.y >= altitude) {
            let t = (altitude - pa.y) / (pb.y - pa.y);
            ends[count] = pa.lerp(pb, t);
            count += 1;
        }
    }
    // Two vertices on one side and one on the other: always exactly two edges cross.
    (count == 2).then_some((ends[0], ends[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slope() -> Mesh {
        // One triangle rising from 0 to 12 m: levels 0, 5, 10 cross it.
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.0, 0.0, 0.0], [10.0, 12.0, 0.0], [0.0, 0.0, 10.0]],
        )
    }

    #[test]
    fn one_segment_per_level() {
        let lines = build(&slope(), 0.0, 5.0);
        // Level 0 is flush with two vertices (counted above): no crossing. 5 and 10: one each.
        assert_eq!(lines.count_vertices(), 4);
    }

    #[test]
    fn segments_lie_at_the_level_altitude() {
        let lines = build(&slope(), 0.0, 5.0);
        let ys = lines
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|v| v.as_float3())
            .unwrap();
        assert!(
            ys.iter()
                .all(|p| (p[1] - LIFT - 5.0).abs() < 1e-4 || (p[1] - LIFT - 10.0).abs() < 1e-4)
        );
    }
}
