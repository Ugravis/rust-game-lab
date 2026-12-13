//! Shared look of the HUD: sizes, fonts and colors. Panels use these, never their own values.
//!
//! Sizes are design pixels at zoom 1, turned into `rem` by [`u`] and the font helpers: the
//! HUD zoom ([`crate::zoom`]) scales the whole HUD by changing [`RemSize`] alone. Nothing
//! else in the app may size itself in `rem`.

use bevy::color::{Mix, Oklaba};
use bevy::prelude::*;
use bevy::text::{FontFeatureTag, FontFeatures, FontSize};

/// Design pixels per `rem` at zoom 1.
pub const REM_PX: f32 = 16.0;

/// Gap between the HUD and the screen edges.
pub const MARGIN: f32 = 10.0;
/// Gap between stacked panels.
pub const GAP: f32 = 6.0;
pub const SIDEBAR_WIDTH: f32 = 210.0;
pub const PADDING: f32 = 8.0;
pub const RADIUS: f32 = 6.0;

pub const FONT_SMALL: f32 = 10.0;
pub const FONT_BODY: f32 = 12.0;
pub const FONT_VALUE: f32 = 15.0;

pub const PANEL: Color = Color::srgba(0.13, 0.14, 0.15, 0.82);
/// Empty part of a bar, separators.
pub const TRACK: Color = Color::srgba(1.0, 1.0, 1.0, 0.14);
pub const TEXT: Color = Color::srgb(0.93, 0.93, 0.91);
pub const TEXT_DIM: Color = Color::srgb(0.62, 0.63, 0.64);
/// A lamp that is off.
pub const UNLIT: Color = Color::srgba(1.0, 1.0, 1.0, 0.28);

/// Levels, from low to critical: gradient stops.
pub const LOW: Color = Color::srgb(0.36, 0.58, 0.80);
pub const GOOD: Color = Color::srgb(0.38, 0.72, 0.42);
pub const WARN: Color = Color::srgb(0.93, 0.62, 0.22);
pub const BAD: Color = Color::srgb(0.82, 0.28, 0.23);
/// Nothing to measure (a wheel in the air).
pub const NONE: Color = Color::srgb(0.45, 0.46, 0.47);
/// Silhouettes and neutral shapes.
pub const SHAPE: Color = Color::srgb(0.90, 0.88, 0.82);

/// Lucide icons (font codepoints, `Lucide.ttf`).
pub mod icon {
    pub const CHEVRON_DOWN: &str = "\u{e06d}";
    pub const CHEVRON_RIGHT: &str = "\u{e06f}";
    pub const ENGINE: &str = "\u{e758}";
    pub const PARKING: &str = "\u{e3c9}";
}

/// A design size in `rem`.
pub fn u(px: f32) -> Val {
    Val::Rem(px / REM_PX)
}

/// The HUD fonts, set by the app (asset paths are its own). Default: Bevy's built-in font,
/// ASCII only, no icons. Texts spawned with [`font`], [`strong`] or [`icon`] follow them,
/// changes included.
#[derive(Resource, Default, Clone, PartialEq)]
pub struct HudFonts {
    pub regular: Handle<Font>,
    pub strong: Handle<Font>,
    pub icons: Handle<Font>,
}

/// Which of the [`HudFonts`] a text uses.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum HudText {
    Regular,
    Strong,
    Icon,
}

fn text_font(size: f32) -> TextFont {
    TextFont {
        font_size: FontSize::Rem(size / REM_PX),
        // Same width for every digit: values do not jitter.
        font_features: FontFeatures::from([FontFeatureTag::TABULAR_FIGURES]),
        ..default()
    }
}

/// Body text of `size`.
pub fn font(size: f32) -> impl Bundle {
    (text_font(size), HudText::Regular)
}

/// Titles and emphasis.
pub fn strong(size: f32) -> impl Bundle {
    (text_font(size), HudText::Strong)
}

/// An [`icon`] glyph of `size`.
pub fn icon(size: f32) -> impl Bundle {
    (text_font(size), HudText::Icon)
}

pub(crate) fn apply_fonts(fonts: Res<HudFonts>, mut texts: Query<(&mut TextFont, Ref<HudText>)>) {
    let all = fonts.is_changed();
    for (mut text, role) in &mut texts {
        if all || role.is_added() {
            let handle = match *role {
                HudText::Regular => &fonts.regular,
                HudText::Strong => &fonts.strong,
                HudText::Icon => &fonts.icons,
            };
            text.font = FontSource::Handle(handle.clone());
        }
    }
}

/// Color at `t` along a gradient of `(position, color)` stops, sorted by position. Flat
/// before the first stop and after the last. Mixed in Oklab: even perceived steps.
pub fn ramp(stops: &[(f32, Color)], t: f32) -> Color {
    let Some(&(first, first_color)) = stops.first() else {
        return NONE;
    };
    if t <= first {
        return first_color;
    }
    for pair in stops.windows(2) {
        let ((a, from), (b, to)) = (pair[0], pair[1]);
        if t <= b {
            let share = if b > a { (t - a) / (b - a) } else { 1.0 };
            return Oklaba::from(from).mix(&Oklaba::from(to), share).into();
        }
    }
    stops[stops.len() - 1].1
}

/// Color of a share of a limit: good, warning at `warn`, bad at `bad`, blended between.
pub fn level(share: f32, warn: f32, bad: f32) -> Color {
    ramp(
        &[((warn - 0.25).max(0.0), GOOD), (warn, WARN), (bad, BAD)],
        share,
    )
}
