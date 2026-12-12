//! Spawn placement: find a flat, dry spot in the plains near the map center, then shape
//! the terrain around it. Runs on the grid, before the mesh and collider are built.
//!
//! Deterministic: same seed, same terrain, same spot (no randomness of its own).

use bevy::prelude::*;

use super::TerrainSettings;
use super::generate::{Grid, smoothstep};

/// Distance between two candidates, in cells.
const SEARCH_STEP: usize = 2;
/// Fraction of the half-map searched around the center.
const SEARCH_EXTENT: f32 = 0.8;
/// Ground kept at least this high above the water, in meters.
const DRY_MARGIN: f32 = 0.5;

pub struct Spawn {
    /// Ground point at the center of the spawn square.
    pub position: Vec3,
    /// Horizontal unit vector the player initially faces.
    pub facing: Vec3,
}

/// Spawn radii, in meters, derived from the settings.
struct Radii {
    /// Plateau: perfectly flat, holds the whole spawn square.
    flat: f32,
    /// End of the fade from the plateau back to the natural terrain.
    blend: f32,
    /// No water closer than this to the center.
    dry: f32,
}

impl Radii {
    fn new(s: &TerrainSettings, footprint: Vec2) -> Self {
        // Half-diagonal of the area, plus a margin: it never touches a slope, whatever
        // direction it faces.
        let flat = s.spawn_flat_radius.max(footprint.length() * 0.55);
        Self {
            flat,
            blend: flat + s.spawn_blend,
            dry: flat + s.spawn_lake_distance,
        }
    }

    /// Everything the spawn reads or edits lies within this radius.
    fn reach(&self) -> f32 {
        self.blend.max(self.dry)
    }
}

pub(super) fn place(s: &TerrainSettings, g: &mut Grid, footprint: Vec2) -> Spawn {
    let radii = Radii::new(s, footprint);
    let center = find_site(s, g, &radii);
    let height = shape(s, g, &radii, center);

    let position = Vec3::new(center.x, height, center.y);
    // Toward the map center; straight "north" (-Z) when already on it.
    let to_center = Vec3::new(-center.x, 0.0, -center.y);
    let facing = to_center.try_normalize().unwrap_or(Vec3::NEG_Z);
    Spawn { position, facing }
}

/// Square spiral from the center, ring by ring: the first acceptable site is the closest
/// one. Sites whose spawn zone would leave the map are skipped. If none is acceptable,
/// the lowest-cost site wins (flatness first, then dryness, then plains).
fn find_site(s: &TerrainSettings, g: &Grid, radii: &Radii) -> Vec2 {
    let n = g.n as isize;
    let mid = n / 2;
    let rings = ((n as f32 * 0.5 * SEARCH_EXTENT) as isize) / SEARCH_STEP as isize;
    let step = SEARCH_STEP as isize;

    let mut best = (f32::MAX, Vec2::ZERO);
    for ring in 0..=rings {
        let r = ring * step;
        for (dx, dz) in ring_offsets(r, step) {
            let (ix, iz) = (mid + dx, mid + dz);
            if ix < 0 || iz < 0 || ix >= n || iz >= n {
                continue;
            }
            let site = Vec2::new(g.world(ix as usize), g.world(iz as usize));
            if !fits(g, site, radii.reach()) {
                continue;
            }
            let eval = evaluate(s, g, radii, site);
            if eval.relief <= s.spawn_max_relief && !eval.wet && eval.hills < 0.5 {
                return site;
            }
            let cost = eval.relief + if eval.wet { 50.0 } else { 0.0 } + eval.hills * 10.0;
            if cost < best.0 {
                best = (cost, site);
            }
        }
    }
    best.1
}

/// Grid offsets on the square ring of half-side `r`, every `step` cells. Ring 0: the center.
fn ring_offsets(r: isize, step: isize) -> Vec<(isize, isize)> {
    if r == 0 {
        return vec![(0, 0)];
    }
    // Four sides, each without its last corner (the next side starts there).
    (-r..r)
        .step_by(step as usize)
        .flat_map(|t| [(t, -r), (r, t), (-t, r), (-r, -t)])
        .collect()
}

/// The whole zone the spawn touches stays inside the map.
fn fits(g: &Grid, site: Vec2, reach: f32) -> bool {
    let half = g.size * 0.5;
    site.x.abs() + reach <= half && site.y.abs() + reach <= half
}

struct Evaluation {
    /// Height difference over the plateau, in meters.
    relief: f32,
    /// Water within the dry radius.
    wet: bool,
    /// Mean hills weight over the plateau (0 = plains).
    hills: f32,
}

fn evaluate(s: &TerrainSettings, g: &Grid, radii: &Radii, site: Vec2) -> Evaluation {
    let (mut lo, mut hi, mut hills, mut count) = (f32::MAX, f32::MIN, 0.0, 0.0);
    for_each_in_disk(g, site, radii.flat, 1, |i, _| {
        lo = lo.min(g.heights[i]);
        hi = hi.max(g.heights[i]);
        hills += g.hills[i];
        count += 1.0;
    });
    let mut wet = false;
    // Coarser stride: a lake is much wider than a cell.
    for_each_in_disk(g, site, radii.dry, 2, |i, _| {
        wet |= g.heights[i] < s.water_level + DRY_MARGIN;
    });
    Evaluation {
        relief: hi - lo,
        wet,
        hills: hills / f32::max(count, 1.0),
    }
}

/// Flattens the plateau, fades it into the terrain, then frames the surroundings:
/// slopes limited by a cone around the plateau, water pushed beyond the dry radius.
/// Returns the plateau height.
fn shape(s: &TerrainSettings, g: &mut Grid, radii: &Radii, site: Vec2) -> f32 {
    let mut sum = 0.0;
    let mut count = 0.0;
    for_each_in_disk(g, site, radii.flat, 1, |i, _| {
        sum += g.heights[i];
        count += 1.0;
    });
    let dry_level = s.water_level + DRY_MARGIN;
    let plateau = (sum / f32::max(count, 1.0)).max(dry_level);

    let slope = s.spawn_max_slope.to_radians().tan();
    let reach = radii.reach();
    let mut heights = std::mem::take(&mut g.heights);
    for_each_in_disk(g, site, reach, 1, |i, d| {
        // Fade from the plateau to the natural height.
        let natural = heights[i];
        let h = plateau + (natural - plateau) * smoothstep(radii.flat, radii.blend, d);

        // Frame: no steeper than `slope` from the plateau edge, no water near it.
        let rise = (d - radii.flat).max(0.0) * slope;
        let lower = (plateau - rise).max(dry_level - (d - radii.dry).max(0.0) * slope);
        let framed = h.clamp(lower.min(plateau + rise), plateau + rise);

        // The frame fades out at the edge of the zone, so it leaves no seam.
        heights[i] = framed + (natural - framed) * smoothstep(reach * 0.75, reach, d);
    });
    g.heights = heights;
    plateau
}

/// Calls `f(index, distance)` for grid points within `radius` of `site`, every `stride` cells.
fn for_each_in_disk(
    g: &Grid,
    site: Vec2,
    radius: f32,
    stride: usize,
    mut f: impl FnMut(usize, f32),
) {
    let to_index = |w: f32| ((w + g.size * 0.5) / g.cell).round() as isize;
    let r = (radius / g.cell).ceil() as isize;
    let (cx, cz) = (to_index(site.x), to_index(site.y));
    let n = g.n as isize;
    for iz in ((cz - r).max(0)..=(cz + r).min(n - 1)).step_by(stride) {
        for ix in ((cx - r).max(0)..=(cx + r).min(n - 1)).step_by(stride) {
            let p = Vec2::new(g.world(ix as usize), g.world(iz as usize));
            let d = p.distance(site);
            if d <= radius {
                f(iz as usize * g.n + ix as usize, d);
            }
        }
    }
}
