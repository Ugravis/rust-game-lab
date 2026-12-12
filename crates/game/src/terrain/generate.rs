//! Pure generation: settings in, render mesh and physics collider out.
//! No ECS access, so it runs on a background thread (see the plugin in `terrain.rs`).

use std::collections::VecDeque;

use avian3d::prelude::Collider;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{AttributeQuantization, PrimitiveTopology};
use bevy::prelude::*;
use fastnoise_lite::{FastNoiseLite, FractalType, NoiseType};

use super::contours;
use super::spawn::{self, Spawn};
use super::view::{self, BiomeWeights, ColorMode, ViewLegend};
use super::{TerrainSettings, TerrainView};

/// Independent noise layers: same seed, different streams.
const SEED_BIOME: u32 = 0x1000;
const SEED_PLAINS: u32 = 0x2000;
const SEED_HILLS: u32 = 0x3000;
const SEED_RIDGES: u32 = 0x4000;
const SEED_LAKES: u32 = 0x5000;
const SEED_ROUNDED: u32 = 0x6000;
const SEED_DETAIL: u32 = 0x7000;
const SEED_JITTER: u32 = 0x8000;
const SEED_TINT: u32 = 0x9000;

/// Low-frequency masks need few octaves: their detail would be erased by the blend anyway.
const BIOME_OCTAVES: u32 = 3;
const LAKE_OCTAVES: u32 = 3;
/// Surface detail: two octaves are enough at a few meters wide.
const DETAIL_OCTAVES: u32 = 2;
/// Half-width of a biome transition, in mask-noise units (the noise spans about ±1).
/// Too narrow and mountains rise as walls from the plains.
const BIOME_BLEND: f32 = 0.18;
/// Wide enough for gentle banks: steep ones zigzag (see `color_at`).
const LAKE_BLEND: f32 = 0.2;
/// Ridged octaves are damped where the previous one was far from a crest:
/// detail gathers on the ridges, valleys stay smooth (eroded look).
const RIDGE_WEIGHTING: f32 = 0.6;
/// Larger jitter, in cells, can fold neighbouring triangles over each other.
const MAX_JITTER: f32 = 0.4;
/// Beach: faces below this height above the water are sand.
const BEACH_HEIGHT: f32 = 1.0;

pub struct TerrainData {
    pub mesh: Mesh,
    /// Elevation lines, when [`TerrainView::contours`] was on.
    pub contours: Option<Mesh>,
    /// What the vertex colors mean.
    pub legend: ViewLegend,
    /// Whether the terrain material must ignore lighting (see [`ColorMode::unlit`]).
    pub unlit: bool,
    pub collider: Collider,
    /// Copied from the settings used: the water must match this terrain, not newer settings.
    pub water_level: f32,
    pub size: f32,
    pub spawn: Spawn,
    /// Spawn area (x across the facing, y along it), m.
    pub spawn_size: Vec2,
}

/// Grid samples, row-major with z outer: `[z * n + x]`.
pub(super) struct Grid {
    pub n: usize,
    pub cell: f32,
    pub size: f32,
    pub heights: Vec<f32>,
    /// Biome weights, 0..1: hills (or higher), mountains and lakes.
    pub hills: Vec<f32>,
    pub mountains: Vec<f32>,
    pub lakes: Vec<f32>,
}

impl Grid {
    pub fn world(&self, i: usize) -> f32 {
        i as f32 * self.cell - self.size * 0.5
    }
}

/// `footprint`: spawn area to keep flat (x across the facing, y along it), m.
pub fn generate(s: &TerrainSettings, view: &TerrainView, footprint: Vec2) -> TerrainData {
    let mut grid = build_grid(s);
    // Edits the heights: must run before the mesh and collider are built.
    let spawn = spawn::place(s, &mut grid, footprint);
    let top = grid.heights.iter().copied().fold(f32::MIN, f32::max) - s.water_level;
    let mesh = build_mesh(s, &grid, view, top);
    let contours = view
        .contours
        .then(|| contours::build(&mesh, s.water_level, view.contour_interval));
    TerrainData {
        mesh,
        contours,
        legend: view::legend(view, top),
        unlit: view.color_mode.unlit(),
        collider: build_collider(&grid),
        water_level: s.water_level,
        size: grid.size,
        spawn,
        spawn_size: footprint,
    }
}

/// One configured noise layer. OpenSimplex2: no axis-aligned artifacts, unlike Perlin.
/// Output is about [-1, 1]; `scale` is the feature width in meters.
fn layer(seed: u32, stream: u32, scale: f32, fractal: FractalType, octaves: u32) -> FastNoiseLite {
    let mut noise = FastNoiseLite::with_seed((seed ^ stream) as i32);
    noise.set_noise_type(Some(NoiseType::OpenSimplex2));
    noise.set_frequency(Some(1.0 / scale.max(1.0)));
    noise.set_fractal_type(Some(fractal));
    noise.set_fractal_octaves(Some(octaves as i32));
    noise
}

/// Four biomes from two masks:
/// - biome mask: one large-scale noise, cut into plains < hills < mountains by thresholds;
/// - lake mask: basins carved only in the plains.
///
/// Thresholds are quantiles of the mask over the grid, so coverages are exact fractions
/// of the map (lakes: of the plains, before small lakes are removed), whatever the seed.
fn build_grid(s: &TerrainSettings) -> Grid {
    let n = s.resolution.clamp(2, 2049) as usize;
    let size = s.size.max(1.0);
    let cell = size / (n - 1) as f32;
    let coord = |i: usize| i as f32 * cell - size * 0.5;

    let biome_noise = layer(
        s.seed,
        SEED_BIOME,
        s.biome_scale,
        FractalType::FBm,
        BIOME_OCTAVES,
    );
    let lake_noise = layer(
        s.seed,
        SEED_LAKES,
        s.lake_scale,
        FractalType::FBm,
        LAKE_OCTAVES,
    );
    let plains_noise = layer(
        s.seed,
        SEED_PLAINS,
        s.plains_scale,
        FractalType::FBm,
        s.octaves,
    );
    let hills_noise = layer(
        s.seed,
        SEED_HILLS,
        s.hills_scale,
        FractalType::FBm,
        s.octaves,
    );
    let mut ridge_noise = layer(
        s.seed,
        SEED_RIDGES,
        s.mountain_scale,
        FractalType::Ridged,
        s.octaves,
    );
    ridge_noise.set_fractal_weighted_strength(Some(RIDGE_WEIGHTING));
    let rounded_noise = layer(
        s.seed,
        SEED_ROUNDED,
        s.mountain_scale,
        FractalType::FBm,
        s.octaves,
    );
    let detail_noise = layer(
        s.seed,
        SEED_DETAIL,
        s.detail_scale,
        FractalType::FBm,
        DETAIL_OCTAVES,
    );

    // Pass 1: masks only, to find the thresholds.
    let mut biome = Vec::with_capacity(n * n);
    let mut lake = Vec::with_capacity(n * n);
    for iz in 0..n {
        for ix in 0..n {
            let (x, z) = (coord(ix), coord(iz));
            biome.push(biome_noise.get_noise_2d(x, z));
            lake.push(lake_noise.get_noise_2d(x, z));
        }
    }
    let mountain_t = quantile(&biome, 1.0 - s.mountain_coverage / 100.0);
    let hills_t = quantile(
        &biome,
        1.0 - (s.mountain_coverage + s.hills_coverage) / 100.0,
    );
    let plains_lakes: Vec<f32> = biome
        .iter()
        .zip(&lake)
        .filter(|(b, _)| **b < hills_t)
        .map(|(_, l)| *l)
        .collect();
    let lake_t = quantile(&plains_lakes, 1.0 - s.lake_coverage / 100.0);

    // Pass 2: biome and lake weights.
    let w_hills: Vec<f32> = biome
        .iter()
        .map(|b| smoothstep(hills_t - BIOME_BLEND, hills_t + BIOME_BLEND, *b))
        .collect();
    // Mountains rise progressively from the zone edge to its core (highest mask values),
    // instead of over the narrow biome transition: a 80 m rise over ~50 m was a cliff.
    let biome_max = biome.iter().copied().fold(f32::MIN, f32::max);
    let ramp = (biome_max - mountain_t).max(BIOME_BLEND) * s.mountain_foothills;
    let w_mountains: Vec<f32> = biome
        .iter()
        .map(|b| {
            smoothstep(
                mountain_t - BIOME_BLEND,
                mountain_t + ramp.max(BIOME_BLEND),
                *b,
            )
        })
        .collect();
    let mut w_lake: Vec<f32> = lake
        .iter()
        .zip(&w_hills)
        .map(|(l, h)| smoothstep(lake_t - LAKE_BLEND, lake_t + LAKE_BLEND, *l) * (1.0 - h))
        .collect();
    let min_cells = (s.lake_min_area / (cell * cell)).ceil() as usize;
    remove_small_regions(&mut w_lake, n, min_cells);

    // Pass 3: heights.
    let floor = s.water_level - s.lake_depth;
    let mut heights = Vec::with_capacity(n * n);
    for iz in 0..n {
        for ix in 0..n {
            let i = iz * n + ix;
            let (x, z) = (coord(ix), coord(iz));
            let plains = s.water_level
                + s.plains_height
                + s.plains_amplitude * plains_noise.get_noise_2d(x, z);
            // Lakes are carved in the plains only, before hills and mountains are added:
            // near a hill, the hill simply rises from the lake instead of being cut into a pit.
            let ground = plains + (floor - plains) * w_lake[i];
            // Hills: shifted to 0..1 so they only raise the ground.
            let hill = hills_noise.get_noise_2d(x, z) * 0.5 + 0.5;
            // Mountains: rounded massifs (fbm) blended with crests (ridged), both in 0..1.
            let rounded = rounded_noise.get_noise_2d(x, z) * 0.5 + 0.5;
            let ridged = ridge_noise.get_noise_2d(x, z) * 0.5 + 0.5;
            let mountain = rounded + (ridged - rounded) * s.mountain_sharpness;
            // Fine undulation everywhere, plains included.
            let detail = s.detail_amplitude * detail_noise.get_noise_2d(x, z);
            // Mountains keep the hills underneath: foothills come for free.
            heights.push(
                ground
                    + detail
                    + w_hills[i] * hill * s.hills_height
                    + w_mountains[i] * mountain * s.mountain_height,
            );
        }
    }

    Grid {
        n,
        cell,
        size,
        heights,
        hills: w_hills,
        mountains: w_mountains,
        lakes: w_lake,
    }
}

/// Zeroes every connected region (4-neighbour) of non-zero `weights` smaller than
/// `min_cells`: removes scattered ponds, keeps the big lakes. Flood fill, O(n²).
fn remove_small_regions(weights: &mut [f32], n: usize, min_cells: usize) {
    let mut visited = vec![false; weights.len()];
    let mut queue = VecDeque::new();
    let mut region = Vec::new();
    for start in 0..weights.len() {
        if visited[start] || weights[start] <= 0.0 {
            continue;
        }
        region.clear();
        visited[start] = true;
        queue.push_back(start);
        while let Some(i) = queue.pop_front() {
            region.push(i);
            let (x, z) = (i % n, i / n);
            let neighbours = [
                (x > 0).then(|| i - 1),
                (x + 1 < n).then(|| i + 1),
                (z > 0).then(|| i - n),
                (z + 1 < n).then(|| i + n),
            ];
            for j in neighbours.into_iter().flatten() {
                if !visited[j] && weights[j] > 0.0 {
                    visited[j] = true;
                    queue.push_back(j);
                }
            }
        }
        if region.len() < min_cells {
            for &i in &region {
                weights[i] = 0.0;
            }
        }
    }
}

/// past every value, so a 0 % coverage really gives nothing.
fn quantile(values: &[f32], fraction: f32) -> f32 {
    let (min, max) = values
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    if values.is_empty() || fraction >= 1.0 {
        return max + 1.0;
    }
    if fraction <= 0.0 {
        return min - 1.0;
    }
    // O(n) selection, no full sort.
    let mut copy = values.to_vec();
    let k = ((copy.len() - 1) as f32 * fraction) as usize;
    *copy.select_nth_unstable_by(k, f32::total_cmp).1
}

pub(super) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Flat shading: every triangle has its own 3 vertices, sharing one normal and one color.
/// Each face is then visible as such (easy to debug), at the cost of ~6 vertices per cell
/// instead of ~1. Colors and normals are quantized to keep the vertex at 20 bytes.
///
/// Grid jitter: each vertex is shifted horizontally by a random fraction of a cell, so the
/// triangles look irregular instead of a visible grid. Its height is read back on the
/// physics surface, so every vertex lies exactly on the collider.
fn build_mesh(s: &TerrainSettings, g: &Grid, view: &TerrainView, top: f32) -> Mesh {
    let n = g.n;
    let snow_line = s.water_level + s.plains_height + s.hills_height + s.mountain_height * 0.5;
    let jitter = s.grid_jitter.clamp(0.0, MAX_JITTER) * g.cell;
    let verts: Vec<Vec3> = (0..n * n)
        .map(|i| {
            let (ix, iz) = (i % n, i / n);
            let (mut x, mut z) = (g.world(ix), g.world(iz));
            // Border vertices stay on their border: the map keeps straight edges.
            if ix > 0 && ix < n - 1 {
                x += jitter * signed_unit(hash(ix, iz, s.seed ^ SEED_JITTER));
            }
            if iz > 0 && iz < n - 1 {
                z += jitter * signed_unit(hash(iz, ix, s.seed ^ SEED_JITTER));
            }
            Vec3::new(x, surface_height(g, x, z), z)
        })
        .collect();

    let smooth = view
        .color_mode
        .smooth_normals()
        .then(|| vertex_normals(&verts, n));

    let vertex_count = (n - 1) * (n - 1) * 6;
    let mut positions = Vec::with_capacity(vertex_count);
    let mut normals = Vec::with_capacity(vertex_count);
    let mut colors = Vec::with_capacity(vertex_count);

    for (triangle, corners) in triangles(n).enumerate() {
        let p = corners.map(|i| verts[i]);
        let face_normal = face_normal(p);
        let face_colors = match view.color_mode {
            ColorMode::Natural => {
                let avg = |v: &[f32]| corners.iter().map(|i| v[*i]).sum::<f32>() / 3.0;
                let biome = Biome {
                    hills: avg(&g.hills),
                    mountains: avg(&g.mountains),
                };
                let y = (p[0].y + p[1].y + p[2].y) / 3.0;
                // Per-face brightness noise: breaks large flat areas into visible facets.
                let tint =
                    1.0 + s.color_variation * signed_unit(hash(triangle, 0, s.seed ^ SEED_TINT));
                [color_at(y, face_normal.y, biome, s.water_level, snow_line, tint); 3]
            }
            // One color per face, no mix: the borders are sharp (cell-sized steps).
            ColorMode::Solid => {
                let mean = BiomeWeights::mean(corners.map(|i| biome_at(g, i)));
                [view::biome_color(mean.dominant()); 3]
            }
            // The flat-shaded faces blend into each other.
            ColorMode::Gradient => corners.map(|i| view::biome_color(biome_at(g, i))),
            ColorMode::Slope => [view::slope_color(face_normal.y, view.slope_limit); 3],
            ColorMode::Altitude => p.map(|c| view::altitude_color(c.y - s.water_level, top)),
        };
        for (k, corner) in p.into_iter().enumerate() {
            positions.push(corner.to_array());
            normals.push(
                smooth
                    .as_ref()
                    .map_or(face_normal, |n| n[corners[k]])
                    .to_array(),
            );
            colors.push(face_colors[k]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    // Attributes were just inserted with the expected formats: these cannot fail.
    mesh.compress_normals().expect("normals present");
    mesh.quantize_colors(AttributeQuantization::Unorm8)
        .expect("colors present");
    mesh
}

fn biome_at(g: &Grid, i: usize) -> BiomeWeights {
    BiomeWeights::new(g.hills[i], g.mountains[i], g.lakes[i])
}

/// Two triangles per cell, counter-clockwise seen from above, split along the same
/// diagonal as the physics heightfield. Vertex indices into the `n` x `n` grid.
fn triangles(n: usize) -> impl Iterator<Item = [usize; 3]> {
    (0..n - 1).flat_map(move |iz| {
        (0..n - 1).flat_map(move |ix| {
            let a = iz * n + ix;
            let (b, c) = (a + 1, a + n);
            let d = c + 1;
            [[a, c, b], [b, c, d]]
        })
    })
}

fn face_normal(p: [Vec3; 3]) -> Vec3 {
    (p[1] - p[0]).cross(p[2] - p[0]).normalize()
}

/// Per-vertex normals: the sum of the (area-weighted) normals of the faces around it.
fn vertex_normals(verts: &[Vec3], n: usize) -> Vec<Vec3> {
    let mut sums = vec![Vec3::ZERO; verts.len()];
    for corners in triangles(n) {
        let p = corners.map(|i| verts[i]);
        let area_normal = (p[1] - p[0]).cross(p[2] - p[0]);
        for i in corners {
            sums[i] += area_normal;
        }
    }
    sums.into_iter()
        .map(|v| v.try_normalize().unwrap_or(Vec3::Y))
        .collect()
}

#[derive(Clone, Copy)]
struct Biome {
    hills: f32,
    mountains: f32,
}

/// Face color from altitude, steepness (`up` = normal's y: 1 flat, 0 vertical) and biome.
fn color_at(
    y: f32,
    up: f32,
    biome: Biome,
    water_level: f32,
    snow_line: f32,
    tint: f32,
) -> [f32; 4] {
    const SAND: Vec3 = Vec3::new(0.76, 0.70, 0.50);
    const PLAINS: Vec3 = Vec3::new(0.45, 0.62, 0.28);
    const HILLS: Vec3 = Vec3::new(0.28, 0.47, 0.20);
    const ALPINE: Vec3 = Vec3::new(0.40, 0.45, 0.30);
    const ROCK: Vec3 = Vec3::new(0.45, 0.42, 0.40);
    const SNOW: Vec3 = Vec3::new(0.95, 0.95, 0.97);

    let c = if y < water_level + BEACH_HEIGHT {
        SAND
    } else {
        let ground = PLAINS
            .lerp(HILLS, biome.hills)
            .lerp(ALPINE, biome.mountains);
        // Rock on steep faces, only in hills and mountains: a steep lake bank in the
        // plains stays grass, otherwise its faces zigzag between grass and rock.
        let rock = smoothstep(0.85, 0.70, up) * smoothstep(0.0, 0.5, biome.hills);
        let snow = smoothstep(snow_line, snow_line + 8.0, y) * smoothstep(0.55, 0.75, up);
        ground.lerp(ROCK, rock).lerp(SNOW, snow)
    };
    let c = c * tint;
    // Colors above are sRGB: vertex colors are read as linear.
    let c = Color::srgb(c.x, c.y, c.z).to_linear();
    [c.red, c.green, c.blue, 1.0]
}

/// Parry's heightfield is indexed `[x][z]` (outer x), spans `[-size/2, size/2]` on x and z,
/// and heights are multiplied by `scale.y`.
fn build_collider(g: &Grid) -> Collider {
    let n = g.n;
    let columns = (0..n)
        .map(|ix| (0..n).map(|iz| g.heights[iz * n + ix]).collect())
        .collect();
    Collider::heightfield(columns, Vec3::new(g.size, 1.0, g.size))
}

/// Altitude on the physics surface: same triangles as the heightfield collider.
fn surface_height(g: &Grid, x: f32, z: f32) -> f32 {
    let n = g.n;
    let last = (n - 1) as f32;
    let fx = ((x + g.size * 0.5) / g.cell).clamp(0.0, last);
    let fz = ((z + g.size * 0.5) / g.cell).clamp(0.0, last);
    let (ix, iz) = ((fx as usize).min(n - 2), (fz as usize).min(n - 2));
    let (tx, tz) = (fx - ix as f32, fz - iz as f32);
    let h = |dx: usize, dz: usize| g.heights[(iz + dz) * n + ix + dx];
    // Cell split along the b-c diagonal: triangle (a, b, c) below it, (b, c, d) above.
    if tx + tz <= 1.0 {
        h(0, 0) + (h(1, 0) - h(0, 0)) * tx + (h(0, 1) - h(0, 0)) * tz
    } else {
        h(1, 1) + (h(0, 1) - h(1, 1)) * (1.0 - tx) + (h(1, 0) - h(1, 1)) * (1.0 - tz)
    }
}

/// Stateless integer hash: same inputs, same output, in any order.
fn hash(a: usize, b: usize, seed: u32) -> u32 {
    let mut h = seed ^ (a as u32).wrapping_mul(0x27d4_eb2d) ^ (b as u32).wrapping_mul(0x1656_67b1);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

/// Hash to [-1, 1].
fn signed_unit(h: u32) -> f32 {
    h as f32 / u32::MAX as f32 * 2.0 - 1.0
}
