//! Debug color modes of the terrain: what each color means, and the matching legend.
//! Pure functions and plain data (no ECS access): used by the generation thread, and the
//! legend is drawn by the debug UI.

use bevy::prelude::*;

use super::TerrainView;

/// How the terrain faces are colored.
#[derive(Reflect, Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum ColorMode {
    /// Altitude, slope and biome blended into a natural look.
    #[default]
    Natural,
    /// Biomes (lakes, plains, hills, mountains), one flat unlit color each, sharp borders.
    Solid,
    /// Biomes, blended across the transitions.
    Gradient,
    /// Green to red up to `TerrainView::slope_limit`, another color beyond.
    Slope,
    /// Continuous ramp from the water level to the highest point.
    Altitude,
}

impl ColorMode {
    #[cfg_attr(not(feature = "dev"), allow(dead_code))]
    pub fn next(self) -> Self {
        match self {
            Self::Natural => Self::Solid,
            Self::Solid => Self::Gradient,
            Self::Gradient => Self::Slope,
            Self::Slope => Self::Altitude,
            Self::Altitude => Self::Natural,
        }
    }

    /// Smooth normals hide the facets. `Slope` keeps flat faces: its color is per face,
    /// like the physics triangles.
    pub fn smooth_normals(self) -> bool {
        matches!(self, Self::Gradient | Self::Altitude)
    }

    /// No lighting: flat colors, relief readable only through perspective and fog.
    pub fn unlit(self) -> bool {
        self == Self::Solid
    }
}

/// Share of each biome at a point, summing to 1. Plains, hills and mountains come from the
/// zone masks (mountains rise on hills, hills on plains); lakes replace plains only.
#[derive(Clone, Copy)]
pub struct BiomeWeights {
    plains: f32,
    hills: f32,
    mountains: f32,
    lakes: f32,
}

impl BiomeWeights {
    /// From the raw masks: `hills` (hills or higher), `mountains` and `lakes`, all 0..1.
    pub fn new(hills: f32, mountains: f32, lakes: f32) -> Self {
        let plains = (1.0 - mountains) * (1.0 - hills);
        Self {
            plains: plains * (1.0 - lakes),
            hills: (1.0 - mountains) * hills,
            mountains,
            lakes: plains * lakes,
        }
    }

    pub fn mean(w: [Self; 3]) -> Self {
        let avg = |f: fn(&Self) -> f32| w.iter().map(f).sum::<f32>() / 3.0;
        Self {
            plains: avg(|w| w.plains),
            hills: avg(|w| w.hills),
            mountains: avg(|w| w.mountains),
            lakes: avg(|w| w.lakes),
        }
    }

    /// The same weights with the largest one at 1 and the others at 0.
    pub fn dominant(self) -> Self {
        let max = self
            .plains
            .max(self.hills)
            .max(self.mountains)
            .max(self.lakes);
        // Ties go to the first biome in this order: never two at 1.
        let mut found = false;
        let mut pick = |v: f32| {
            let hit = !found && v >= max;
            found |= hit;
            f32::from(hit)
        };
        Self {
            plains: pick(self.plains),
            hills: pick(self.hills),
            mountains: pick(self.mountains),
            lakes: pick(self.lakes),
        }
    }
}

// Colors below are sRGB; `linear` converts for the vertex colors.
const PLAINS: Vec3 = Vec3::new(0.87, 0.82, 0.40);
const HILLS: Vec3 = Vec3::new(0.93, 0.60, 0.22);
const MOUNTAINS: Vec3 = Vec3::new(0.78, 0.30, 0.20);
const LAKES: Vec3 = Vec3::new(0.27, 0.55, 0.82);

const SLOPE_RAMP: [Vec3; 3] = [
    Vec3::new(0.20, 0.70, 0.25),
    Vec3::new(0.95, 0.85, 0.20),
    Vec3::new(0.85, 0.15, 0.15),
];
const SLOPE_OVER: Vec3 = Vec3::new(0.40, 0.08, 0.45);

const ALTITUDE_RAMP: [Vec3; 4] = [
    Vec3::new(0.20, 0.60, 0.25),
    Vec3::new(0.90, 0.85, 0.30),
    Vec3::new(0.60, 0.38, 0.20),
    Vec3::new(1.00, 1.00, 1.00),
];
const UNDERWATER: Vec3 = Vec3::new(0.15, 0.30, 0.60);

/// sRGB color to the linear RGBA vertex color. Colors are mixed in sRGB: what is on screen
/// is what is written here.
pub fn linear(c: Vec3) -> [f32; 4] {
    let c = Color::srgb(c.x, c.y, c.z).to_linear();
    [c.red, c.green, c.blue, 1.0]
}

pub fn biome_color(w: BiomeWeights) -> [f32; 4] {
    linear(PLAINS * w.plains + HILLS * w.hills + MOUNTAINS * w.mountains + LAKES * w.lakes)
}

/// `up`: the face normal's y (1 flat, 0 vertical).
pub fn slope_color(up: f32, limit_degrees: f32) -> [f32; 4] {
    let angle = up.clamp(-1.0, 1.0).acos().to_degrees();
    if angle > limit_degrees {
        return linear(SLOPE_OVER);
    }
    linear(sample(&SLOPE_RAMP, angle / limit_degrees.max(0.1)))
}

/// `height`: above the water, in meters. `top`: height of the highest point.
pub fn altitude_color(height: f32, top: f32) -> [f32; 4] {
    if height < 0.0 {
        return linear(UNDERWATER);
    }
    linear(sample(&ALTITUDE_RAMP, height / top.max(0.1)))
}

/// Piecewise-linear gradient through `stops`, `t` in 0..1.
fn sample(stops: &[Vec3], t: f32) -> Vec3 {
    let x = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let i = (x as usize).min(stops.len() - 2);
    stops[i].lerp(stops[i + 1], x - i as f32)
}

/// What the colors mean, for the debug UI. Empty (no title) in the natural view.
/// Read by the debug UI only (`dev` builds).
#[cfg_attr(not(feature = "dev"), allow(dead_code))]
#[derive(Resource, Default, Clone)]
pub struct ViewLegend {
    pub title: String,
    /// A continuous gradient: its stops (sRGB), and the labels at both ends.
    pub ramp: Option<Ramp>,
    pub swatches: Vec<Swatch>,
}

#[cfg_attr(not(feature = "dev"), allow(dead_code))]
#[derive(Clone)]
pub struct Ramp {
    pub stops: Vec<[f32; 3]>,
    pub from: String,
    pub to: String,
}

#[cfg_attr(not(feature = "dev"), allow(dead_code))]
#[derive(Clone)]
pub struct Swatch {
    pub color: [f32; 3],
    pub label: String,
}

fn swatch(color: Vec3, label: &str) -> Swatch {
    Swatch {
        color: color.to_array(),
        label: label.to_owned(),
    }
}

fn stops(colors: &[Vec3]) -> Vec<[f32; 3]> {
    colors.iter().map(|c| c.to_array()).collect()
}

/// `top`: height of the highest point above the water, in meters.
pub fn legend(view: &TerrainView, top: f32) -> ViewLegend {
    match view.color_mode {
        ColorMode::Natural => ViewLegend::default(),
        ColorMode::Solid | ColorMode::Gradient => ViewLegend {
            title: format!("Biomes ({:?})", view.color_mode),
            ramp: None,
            swatches: vec![
                swatch(LAKES, "Lakes"),
                swatch(PLAINS, "Plains"),
                swatch(HILLS, "Hills"),
                swatch(MOUNTAINS, "Mountains"),
            ],
        },
        ColorMode::Slope => ViewLegend {
            title: "Slope".to_owned(),
            ramp: Some(Ramp {
                stops: stops(&SLOPE_RAMP),
                from: "0°".to_owned(),
                to: format!("{:.0}°", view.slope_limit),
            }),
            swatches: vec![swatch(
                SLOPE_OVER,
                &format!("Over {:.0}°: not drivable", view.slope_limit),
            )],
        },
        ColorMode::Altitude => ViewLegend {
            title: "Altitude".to_owned(),
            ramp: Some(Ramp {
                stops: stops(&ALTITUDE_RAMP),
                from: "0 m (water)".to_owned(),
                to: format!("{top:.0} m"),
            }),
            swatches: vec![swatch(UNDERWATER, "Below water")],
        },
    }
}
