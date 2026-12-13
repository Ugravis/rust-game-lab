//! Ground text: glyph outlines of a real font (Inter Bold, SIL OFL, see
//! `assets/fonts/Inter-LICENSE.txt`) tessellated into triangles once per character and
//! merged into the paint mesh. Crisp at any distance, no texture, no text pipeline, no
//! per-frame cost. No kerning.

use std::collections::HashMap;

use bevy::math::Vec2;
use lyon_tessellation::math::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::path::builder::NoAttributes;
use lyon_tessellation::path::path::BuilderImpl;
use lyon_tessellation::{BuffersBuilder, FillOptions, FillTessellator, FillVertex, VertexBuffers};
use ttf_parser::{Face, OutlineBuilder};

static FONT_DATA: &[u8] = include_bytes!("../../../assets/fonts/Inter-Bold.ttf");

/// Curve flattening tolerance, in ems: about 4 mm on a 1 m text.
const TOLERANCE: f32 = 0.004;

struct Glyph {
    /// Triangles in font units, y up from the baseline.
    triangles: Vec<[Vec2; 3]>,
    advance: f32,
}

pub struct Font {
    face: Face<'static>,
    /// Capital letter height, font units: text heights are cap heights.
    cap_height: f32,
    glyphs: HashMap<char, Glyph>,
}

impl Font {
    pub fn new() -> Self {
        let face = Face::parse(FONT_DATA, 0).expect("embedded font parses");
        let cap_height = face
            .capital_height()
            .map_or(0.7 * face.units_per_em() as f32, f32::from);
        Self {
            face,
            cap_height,
            glyphs: HashMap::new(),
        }
    }

    /// Triangles of `text`, capital letters `height` tall, from (0, 0) on the baseline, x
    /// right and y up; and the text width. Characters missing from the font are skipped.
    pub fn layout(&mut self, text: &str, height: f32) -> (Vec<[Vec2; 3]>, f32) {
        let scale = height / self.cap_height;
        let mut triangles = Vec::new();
        let mut cursor = 0.0;
        for c in text.chars() {
            let Some(glyph) = self.glyph(c) else {
                continue;
            };
            let offset = Vec2::new(cursor, 0.0);
            triangles.extend(
                glyph
                    .triangles
                    .iter()
                    .map(|triangle| triangle.map(|p| (p + offset) * scale)),
            );
            cursor += glyph.advance;
        }
        (triangles, cursor * scale)
    }

    fn glyph(&mut self, c: char) -> Option<&Glyph> {
        if !self.glyphs.contains_key(&c) {
            let glyph = tessellate(&self.face, c)?;
            self.glyphs.insert(c, glyph);
        }
        self.glyphs.get(&c)
    }
}

fn tessellate(face: &Face, c: char) -> Option<Glyph> {
    let id = face.glyph_index(c)?;
    let advance = face.glyph_hor_advance(id)? as f32;
    let mut outline = Outline {
        path: Path::builder(),
        open: false,
    };
    // Spaces have no outline but an advance.
    let triangles = if face.outline_glyph(id, &mut outline).is_some() {
        outline.close();
        let path = outline.path.build();
        let mut buffers: VertexBuffers<Vec2, u32> = VertexBuffers::new();
        let tolerance = TOLERANCE * face.units_per_em() as f32;
        FillTessellator::new()
            .tessellate_path(
                &path,
                &FillOptions::tolerance(tolerance),
                &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| {
                    Vec2::new(v.position().x, v.position().y)
                }),
            )
            .ok()?;
        buffers
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| t.map(|i| buffers.vertices[i as usize]))
            .collect()
    } else {
        Vec::new()
    };
    Some(Glyph { triangles, advance })
}

/// Glyph outline into a lyon path: one subpath per contour.
struct Outline {
    path: NoAttributes<BuilderImpl>,
    open: bool,
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.path.begin(point(x, y));
        self.open = true;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(point(x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.path.quadratic_bezier_to(point(x1, y1), point(x, y));
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.path
            .cubic_bezier_to(point(x1, y1), point(x2, y2), point(x, y));
    }

    fn close(&mut self) {
        if self.open {
            self.path.end(true);
            self.open = false;
        }
    }
}
