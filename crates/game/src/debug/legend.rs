//! Legend window: what the terrain's debug colors mean (see `terrain::ViewLegend`).
//! Hidden in the natural view, and with the rest of the debug UI (`F1`).

use bevy::prelude::*;
use bevy_inspector_egui::bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use bevy_inspector_egui::egui;

use crate::terrain::ViewLegend;
use crate::tunables::DebugUiVisible;

const SWATCH: egui::Vec2 = egui::vec2(16.0, 16.0);
/// Startup position only: bottom left corner, over any other window.
const MARGIN: f32 = 8.0;
const START_HEIGHT: f32 = 130.0;
const RAMP_WIDTH: f32 = 220.0;
const RAMP_HEIGHT: f32 = 16.0;
/// Gradient resolution: one rect per step.
const RAMP_STEPS: usize = 64;

pub struct LegendPlugin;

impl Plugin for LegendPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            draw_legend
                .run_if(resource_equals(DebugUiVisible(true)))
                .run_if(|legend: Res<ViewLegend>| !legend.title.is_empty()),
        );
    }
}

fn draw_legend(mut contexts: EguiContexts, legend: Res<ViewLegend>) -> Result {
    let ctx = contexts.ctx_mut()?;
    let screen = ctx.content_rect();
    // Fixed id: the title changes with the mode, the window must keep its place and size.
    egui::Window::new(&legend.title)
        .id(egui::Id::new("terrain legend"))
        // No pivot: a pivoted window re-anchors on its corner, so resizing moved it.
        .default_pos(screen.left_bottom() + egui::vec2(MARGIN, -(START_HEIGHT + MARGIN)))
        .default_width(RAMP_WIDTH)
        // Width only: the height follows the content, resizing it fought the auto-fit.
        .resizable([true, false])
        .show(ctx, |ui| {
            if let Some(ramp) = &legend.ramp {
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), RAMP_HEIGHT),
                    egui::Sense::hover(),
                );
                let step = rect.width() / RAMP_STEPS as f32;
                for i in 0..RAMP_STEPS {
                    let t = (i as f32 + 0.5) / RAMP_STEPS as f32;
                    let x = rect.left() + i as f32 * step;
                    let cell = egui::Rect::from_min_size(
                        egui::pos2(x, rect.top()),
                        egui::vec2(step + 0.5, rect.height()),
                    );
                    ui.painter().rect_filled(cell, 0.0, sample(&ramp.stops, t));
                }
                ui.horizontal(|ui| {
                    ui.label(&ramp.from);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(&ramp.to);
                    });
                });
            }
            for swatch in &legend.swatches {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(SWATCH, egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2.0, color(swatch.color));
                    ui.label(&swatch.label);
                });
            }
        });
    Ok(())
}

fn color(c: [f32; 3]) -> egui::Color32 {
    let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    egui::Color32::from_rgb(r, g, b)
}

/// Piecewise-linear gradient through `stops`, `t` in 0..1.
fn sample(stops: &[[f32; 3]], t: f32) -> egui::Color32 {
    let x = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let i = (x as usize).min(stops.len() - 2);
    let f = x - i as f32;
    color(std::array::from_fn(|k| {
        stops[i][k] + (stops[i + 1][k] - stops[i][k]) * f
    }))
}
