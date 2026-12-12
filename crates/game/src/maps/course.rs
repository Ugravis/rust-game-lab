//! Hand-built courses: static obstacle bodies, dynamic props and ground paint, laid out in
//! station frames.
//!
//! A course is a tree: one root (the map's, carrying its despawn scope), one child per
//! station, obstacles and paint under their station. Station coordinates: `x` to the
//! right, `y` up, `d` the distance ahead. Ahead is -Z, as for any Bevy transform, so a
//! station faces where its transform looks ([`Transform::looking_to`]). See [`at`].
//!
//! Cost: obstacles are static bodies, free once in the broad phase. Repeated obstacles share
//! one [`Shape`] (one mesh, one collider behind an `Arc`), so they batch into few draw
//! calls. Paint (text included, see [`font`]) has no collider and merges into one mesh per
//! color and station. Dynamic props sleep once settled.

mod font;

use std::borrow::Cow;
use std::ops::Range;

use avian3d::prelude::*;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use super::grid::{GridMaterial, grid_material};
use crate::reset::ResetTo;

/// Height of each paint color above its surface: enough apart that crossing lines of
/// different colors do not z-fight, too thin to be seen.
const PAINT_LIFT: [f32; 2] = [0.004, 0.008];

/// Station point on the ground, `x` to the right and `d` ahead.
pub fn at(x: f32, d: f32) -> Vec3 {
    at_height(x, 0.0, d)
}

/// Station point at height `y`.
pub fn at_height(x: f32, y: f32, d: f32) -> Vec3 {
    Vec3::new(x, y, -d)
}

/// Profile (`d`, `y`) of a ramp up, a flat top and a ramp down, from `d` = 0, ground to
/// ground. Zero-length ramps make vertical faces: `trapezoid(0.0, l, 0.0, h)` is a block.
pub fn trapezoid(up: f32, top: f32, down: f32, height: f32) -> Vec<Vec2> {
    vec![
        Vec2::ZERO,
        Vec2::new(up, height),
        Vec2::new(up + top, height),
        Vec2::new(up + top + down, 0.0),
    ]
}

/// Profile (`d`, `y`) of a half sine bump from `d` = 0, ground to ground: convex, so its
/// hull is exact. Rows of them make sharp valleys, not a full sine.
pub fn half_sine(length: f32, height: f32, segments: u32) -> Vec<Vec2> {
    (0..=segments)
        .map(|i| {
            let t = i as f32 / segments as f32;
            Vec2::new(t * length, height * (t * std::f32::consts::PI).sin())
        })
        .collect()
}

/// Mesh and collider shared by every instance of an obstacle.
#[derive(Clone)]
pub struct Shape {
    pub mesh: Handle<Mesh>,
    pub collider: Collider,
}

#[derive(Clone, Copy)]
pub enum Surface {
    /// The current station's own color, with the metric grid.
    Accent,
    Rock,
    Wood,
}

/// Text anchor on its `x`.
#[derive(Clone, Copy)]
pub enum Align {
    #[expect(dead_code, reason = "no left-aligned text in the current courses")]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub enum Paint {
    White,
    Yellow,
}

impl Paint {
    const ALL: [Self; 2] = [Self::White, Self::Yellow];
}

enum Material {
    Standard(Handle<StandardMaterial>),
    Grid(Handle<GridMaterial>),
}

/// One material per surface and paint color, shared by the whole course.
struct Palette {
    /// Accent before the first station.
    concrete: Handle<GridMaterial>,
    rock: Handle<StandardMaterial>,
    wood: Handle<StandardMaterial>,
    paint: [Handle<StandardMaterial>; 2],
}

pub fn matte(color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: color,
        perceptual_roughness: 0.95,
        ..default()
    }
}

impl Palette {
    fn new(
        materials: &mut Assets<StandardMaterial>,
        grid_materials: &mut Assets<GridMaterial>,
    ) -> Self {
        Self {
            concrete: grid_materials.add(grid_material(matte(Color::srgb(0.74, 0.73, 0.7)))),
            rock: materials.add(matte(Color::srgb(0.46, 0.44, 0.41))),
            wood: materials.add(matte(Color::srgb(0.42, 0.33, 0.24))),
            paint: [
                materials.add(matte(Color::srgb(0.9, 0.9, 0.88))),
                materials.add(matte(Color::srgb(0.86, 0.76, 0.4))),
            ],
        }
    }
}

/// Paint of the current station, per color: triangles and their normals.
#[derive(Default)]
struct PaintBuffer {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
}

pub struct CourseBuilder<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    meshes: &'a mut Assets<Mesh>,
    materials: &'a mut Assets<StandardMaterial>,
    grid_materials: &'a mut Assets<GridMaterial>,
    palette: Palette,
    font: font::Font,
    root: Entity,
    /// Parent of what is placed: the current station, else the root.
    station: Entity,
    station_transform: Transform,
    /// The current station's [`Surface::Accent`].
    accent: Handle<GridMaterial>,
    /// Surface paint lies on, in station coordinates (see [`Self::paint_on`]).
    paint_frame: Transform,
    paint: [PaintBuffer; 2],
    /// Obstacles left out, their points being degenerate (see [`Self::convex_shape`]).
    skipped: usize,
}

impl<'a, 'w, 's> CourseBuilder<'a, 'w, 's> {
    pub fn new(
        commands: &'a mut Commands<'w, 's>,
        meshes: &'a mut Assets<Mesh>,
        materials: &'a mut Assets<StandardMaterial>,
        grid_materials: &'a mut Assets<GridMaterial>,
        root: Entity,
    ) -> Self {
        let palette = Palette::new(materials, grid_materials);
        Self {
            commands,
            meshes,
            materials,
            grid_materials,
            accent: palette.concrete.clone(),
            palette,
            font: font::Font::new(),
            root,
            station: root,
            station_transform: Transform::IDENTITY,
            paint_frame: Transform::IDENTITY,
            paint: default(),
            skipped: 0,
        }
    }

    /// Obstacles left out so far: a nonzero count is a course design bug.
    pub fn skipped(&self) -> usize {
        self.skipped
    }

    /// Builds a station under the root, at `transform`: what `build` places is in its frame,
    /// [`Surface::Accent`] is `accent`.
    pub fn station<R>(
        &mut self,
        name: impl Into<Cow<'static, str>>,
        transform: Transform,
        accent: Color,
        build: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.station_transform = transform;
        self.accent = self.grid_materials.add(grid_material(matte(accent)));
        self.station = self
            .commands
            .spawn((
                Name::new(name),
                transform,
                Visibility::default(),
                ChildOf(self.root),
            ))
            .id();
        let result = build(self);
        self.flush_paint();
        self.station = self.root;
        self.station_transform = Transform::IDENTITY;
        result
    }

    pub fn shape(&mut self, mesh: impl Into<Mesh>, collider: Collider) -> Shape {
        Shape {
            mesh: self.meshes.add(mesh),
            collider,
        }
    }

    /// Convex hull of `points`, flat shaded. `None` if the points are degenerate (flat).
    pub fn convex_shape(&mut self, points: &[Vec3]) -> Option<Shape> {
        let Some(collider) = Collider::convex_hull(points) else {
            self.skipped += 1;
            return None;
        };
        let Some(polyhedron) = collider.shape().as_convex_polyhedron() else {
            self.skipped += 1;
            return None;
        };
        let (vertices, triangles) = polyhedron.to_trimesh();
        let vertices: Vec<Vec3> = vertices.iter().map(|v| Vec3::new(v.x, v.y, v.z)).collect();
        let mesh = flat_mesh(&vertices, &triangles);
        Some(self.shape(mesh, collider))
    }

    /// Convex `profile` (`d`, `y` points) extruded across `width`, centered on `x` = 0.
    pub fn prism_shape(&mut self, profile: &[Vec2], width: f32) -> Option<Shape> {
        let half = width * 0.5;
        let points: Vec<Vec3> = profile
            .iter()
            .flat_map(|p| [at_height(-half, p.y, p.x), at_height(half, p.y, p.x)])
            .collect();
        self.convex_shape(&points)
    }

    /// Static body of `shape` at `transform`, in the current station.
    pub fn place(
        &mut self,
        name: &'static str,
        shape: &Shape,
        transform: Transform,
        surface: Surface,
    ) {
        let material = self.material(surface);
        let mut entity = self.commands.spawn((
            Name::new(name),
            ChildOf(self.station),
            Mesh3d(shape.mesh.clone()),
            transform,
            RigidBody::Static,
            shape.collider.clone(),
        ));
        match material {
            Material::Standard(handle) => entity.insert(MeshMaterial3d(handle)),
            Material::Grid(handle) => entity.insert(MeshMaterial3d(handle)),
        };
    }

    /// Dynamic body of `shape`, `transform` in the station frame, resettable. Spawned under
    /// the root (an identity frame): its transform is its world pose, as [`ResetTo`] needs.
    pub fn place_dynamic(
        &mut self,
        name: &'static str,
        shape: &Shape,
        transform: Transform,
        material: Handle<StandardMaterial>,
        mass: f32,
    ) {
        let transform = self.station_transform * transform;
        self.commands.spawn((
            Name::new(name),
            ChildOf(self.root),
            Mesh3d(shape.mesh.clone()),
            MeshMaterial3d(material),
            transform,
            ResetTo(transform),
            RigidBody::Dynamic,
            shape.collider.clone(),
            Mass(mass),
        ));
    }

    /// Plain material, for props: share the handle between props of a kind.
    pub fn prop_material(&mut self, color: Color) -> Handle<StandardMaterial> {
        self.materials.add(matte(color))
    }

    /// Static surface sampled on a grid of the station: `along` (`d` values, increasing,
    /// as uneven as the surface needs) by `across` (`x` values, increasing), `height(d, x)`.
    /// Smooth shaded, with vertical sides down to the ground along its two long edges (the
    /// ends are left open: ramps start there). Trimesh collider of the top surface: sample
    /// only where the shape changes and it stays cheap.
    pub fn grid_block(
        &mut self,
        name: &'static str,
        along: &[f32],
        across: &[f32],
        height: impl Fn(f32, f32) -> f32,
        surface: Surface,
    ) {
        let (rows, columns) = (along.len(), across.len());
        let mut positions: Vec<Vec3> = along
            .iter()
            .flat_map(|&d| across.iter().map(move |&x| (d, x)))
            .map(|(d, x)| at_height(x, height(d, x), d))
            .collect();
        let index = |row: usize, column: usize| (row * columns + column) as u32;
        let mut triangles = Vec::with_capacity((rows - 1) * (columns - 1) * 2);
        for row in 0..rows - 1 {
            for column in 0..columns - 1 {
                let (a, b) = (index(row, column), index(row, column + 1));
                let (c, d) = (index(row + 1, column + 1), index(row + 1, column));
                // Counterclockwise from above: ahead is -Z.
                triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
        let collider = Collider::trimesh(positions.clone(), triangles.clone());

        // Smooth normals: area-weighted face normals summed per vertex.
        let mut normals = vec![Vec3::ZERO; positions.len()];
        for &[a, b, c] in &triangles {
            let [pa, pb, pc] = [a, b, c].map(|i| positions[i as usize]);
            let normal = (pb - pa).cross(pc - pa);
            for i in [a, b, c] {
                normals[i as usize] += normal;
            }
        }
        let mut normals: Vec<Vec3> = normals
            .into_iter()
            .map(|n| n.normalize_or(Vec3::Y))
            .collect();
        let mut indices: Vec<u32> = triangles.into_iter().flatten().collect();

        // Sides: a strip per long edge, from the surface down to the ground.
        for (column, outward) in [(0, Vec3::NEG_X), (columns - 1, Vec3::X)] {
            let first = positions.len() as u32;
            for row in 0..rows {
                let top = positions[index(row, column) as usize];
                positions.extend([top, Vec3::new(top.x, 0.0, top.z)]);
                normals.extend([outward; 2]);
            }
            for row in 0..rows as u32 - 1 {
                let (top, bottom) = (first + 2 * row, first + 2 * row + 1);
                let (next_top, next_bottom) = (top + 2, bottom + 2);
                // Rows go towards -Z: the winding flips with the side.
                let quad = if outward.x > 0.0 {
                    [top, bottom, next_bottom, top, next_bottom, next_top]
                } else {
                    [top, next_bottom, bottom, top, next_top, next_bottom]
                };
                indices.extend(quad);
            }
        }
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            positions.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            normals.iter().map(|n| n.to_array()).collect::<Vec<_>>(),
        )
        .with_inserted_indices(Indices::U32(indices));
        let shape = self.shape(mesh, collider);
        self.place(name, &shape, Transform::IDENTITY, surface);
    }

    fn material(&self, surface: Surface) -> Material {
        match surface {
            Surface::Accent => Material::Grid(self.accent.clone()),
            Surface::Rock => Material::Standard(self.palette.rock.clone()),
            Surface::Wood => Material::Standard(self.palette.wood.clone()),
        }
    }

    /// One-off convex body, `points` in station coordinates.
    pub fn convex(&mut self, name: &'static str, points: &[Vec3], surface: Surface) {
        if let Some(shape) = self.convex_shape(points) {
            self.place(name, &shape, Transform::IDENTITY, surface);
        }
    }

    /// One-off prism (see [`Self::prism_shape`]) at `transform`.
    pub fn prism(
        &mut self,
        name: &'static str,
        profile: &[Vec2],
        width: f32,
        transform: Transform,
        surface: Surface,
    ) {
        if let Some(shape) = self.prism_shape(profile, width) {
            self.place(name, &shape, transform, surface);
        }
    }

    /// Paints with `paint` coordinates (`x`, `d`) on the plane `frame` (in station
    /// coordinates) instead of the ground: its local `x` and ahead, its `y` the normal.
    pub fn paint_on(&mut self, frame: Transform, paint: impl FnOnce(&mut Self)) {
        self.paint_frame = frame;
        paint(self);
        self.paint_frame = Transform::IDENTITY;
    }

    /// Paint rectangle centered on (`x`, `d`): `width` across, `length` along.
    pub fn paint_rect(&mut self, paint: Paint, x: f32, d: f32, width: f32, length: f32) {
        let (hw, hl) = (width * 0.5, length * 0.5);
        self.paint_quad(
            paint,
            [
                Vec2::new(x - hw, d - hl),
                Vec2::new(x + hw, d - hl),
                Vec2::new(x + hw, d + hl),
                Vec2::new(x - hw, d + hl),
            ],
        );
    }

    /// Paint quad, corners (`x`, `d`) in order around it.
    pub fn paint_quad(&mut self, paint: Paint, corners: [Vec2; 4]) {
        let [a, b, c, d] = corners;
        self.paint_triangle(paint, a, b, c);
        self.paint_triangle(paint, a, c, d);
    }

    /// Paint ring centered on (`x`, `d`), `width` straddling `radius`.
    pub fn paint_ring(&mut self, paint: Paint, x: f32, d: f32, radius: f32, width: f32) {
        let center = Vec2::new(x, d);
        // About one segment per 0.75 m: the ring looks round from the driver's seat.
        let segments = ((radius * 8.0) as u32).clamp(32, 256);
        let (inner, outer) = (radius - width * 0.5, radius + width * 0.5);
        for i in 0..segments {
            self.paint_quad(
                paint,
                [
                    ring_point(center, inner, i, segments),
                    ring_point(center, outer, i, segments),
                    ring_point(center, outer, i + 1, segments),
                    ring_point(center, inner, i + 1, segments),
                ],
            );
        }
    }

    /// Paints `text`, read facing ahead: capital letters `height` tall, baseline at `d`,
    /// anchored on `x` by `align`.
    pub fn paint_text(
        &mut self,
        paint: Paint,
        text: &str,
        x: f32,
        d: f32,
        height: f32,
        align: Align,
    ) {
        let (triangles, width) = self.font.layout(text, height);
        let left = match align {
            Align::Left => x,
            Align::Center => x - width * 0.5,
            Align::Right => x - width,
        };
        let origin = Vec2::new(left, d);
        for [a, b, c] in triangles {
            self.paint_triangle(paint, origin + a, origin + b, origin + c);
        }
    }

    fn paint_triangle(&mut self, paint: Paint, a: Vec2, b: Vec2, c: Vec2) {
        let lift = PAINT_LIFT[paint as usize];
        let frame = self.paint_frame;
        let [a, b, c] = [a, b, c].map(|p| frame.transform_point(at_height(p.x, lift, p.y)));
        let normal = frame.rotation * Vec3::Y;
        // Front faces counterclockwise seen from the normal side.
        let triangle = if (b - a).cross(c - a).dot(normal) >= 0.0 {
            [a, b, c]
        } else {
            [a, c, b]
        };
        let buffer = &mut self.paint[paint as usize];
        buffer.positions.extend(triangle);
        buffer.normals.extend([normal; 3]);
    }

    fn flush_paint(&mut self) {
        for paint in Paint::ALL {
            let buffer = std::mem::take(&mut self.paint[paint as usize]);
            if buffer.positions.is_empty() {
                continue;
            }
            let positions: Vec<[f32; 3]> = buffer.positions.iter().map(|p| p.to_array()).collect();
            let normals: Vec<[f32; 3]> = buffer.normals.iter().map(|n| n.to_array()).collect();
            let mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
            self.commands.spawn((
                Name::new("Paint"),
                ChildOf(self.station),
                Mesh3d(self.meshes.add(mesh)),
                MeshMaterial3d(self.palette.paint[paint as usize].clone()),
                Transform::IDENTITY,
            ));
        }
    }
}

fn ring_point(center: Vec2, radius: f32, i: u32, segments: u32) -> Vec2 {
    let angle = std::f32::consts::TAU * i as f32 / segments as f32;
    center + radius * Vec2::from_angle(angle)
}

/// Flat-shaded mesh of a convex triangle soup: each triangle is turned to face away from
/// the centroid, whatever its winding.
fn flat_mesh(vertices: &[Vec3], triangles: &[[u32; 3]]) -> Mesh {
    let centroid = vertices.iter().sum::<Vec3>() / vertices.len() as f32;
    let mut positions = Vec::with_capacity(triangles.len() * 3);
    let mut normals = Vec::with_capacity(triangles.len() * 3);
    for &[a, b, c] in triangles {
        let [a, mut b, mut c] = [a, b, c].map(|i| vertices[i as usize]);
        let mut normal = (b - a).cross(c - a);
        if normal.dot(a - centroid) < 0.0 {
            std::mem::swap(&mut b, &mut c);
            normal = -normal;
        }
        let normal = normal.normalize_or_zero().to_array();
        positions.extend([a, b, c].map(|p| p.to_array()));
        normals.extend([normal; 3]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
}

/// Small deterministic generator (SplitMix64): the same seed builds the same course.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, range: Range<f32>) -> f32 {
        range.start + (range.end - range.start) * self.unit()
    }

    pub fn pick<'t, T>(&mut self, items: &'t [T]) -> &'t T {
        &items[(self.next_u64() % items.len() as u64) as usize]
    }
}
