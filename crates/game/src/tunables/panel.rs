//! Debug panel window: one collapsible section per tunable, one row per field.
//!
//! Rows are laid out here (label, widget, reset button), but each widget comes from
//! bevy-inspector-egui's reflection UI, so field types and `InspectorOptions` ranges
//! are handled for free.

use std::any::{Any, TypeId};
use std::ops::Range;

use bevy::prelude::*;
use bevy::reflect::structs::StructInfo;
use bevy::reflect::{PartialReflect, ReflectMut, ReflectRef, TypeRegistry};
use bevy_inspector_egui::bevy_egui::{EguiContext, EguiPrimaryContextPass, PrimaryEguiContext};
use bevy_inspector_egui::egui;
use bevy_inspector_egui::inspector_options::{InspectorOptions, ReflectInspectorOptions, Target};
use bevy_inspector_egui::reflect_inspector::{Context, InspectorUi};

use super::presets::{self, Presets};
use super::{Group, Tunable};
use crate::egui_anchor::anchored;

/// Default width; the window is resizable.
const PANEL_WIDTH: f32 = 340.0;
/// Default height, as a share of the screen: leaves room for windows stacked above it.
const START_HEIGHT_RATIO: f32 = 0.7;

pub struct DebugPanelPlugin;

impl Plugin for DebugPanelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Sections>()
            .insert_resource(DebugUiVisible(true))
            .add_systems(
                EguiPrimaryContextPass,
                draw_panel
                    .in_set(DebugPanelSystems)
                    .run_if(resource_equals(DebugUiVisible(true))),
            );
    }
}

/// The panel's drawing, in `EguiPrimaryContextPass`. Windows anchored to the same corner
/// stack in drawing order: order against this set to sit above the panel.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct DebugPanelSystems;

/// Whether debug windows (this panel, and any other that follows it) are drawn. Hidden,
/// they cost nothing: their systems are skipped.
#[derive(Resource, PartialEq)]
pub struct DebugUiVisible(pub bool);

/// Panel content, in registration order.
#[derive(Resource, Default)]
pub(super) struct Sections {
    pub(super) sections: Vec<Section>,
    pub(super) actions: Vec<Action>,
    /// Categories unfolded at startup (see `expand_tunable_category`).
    pub(super) expanded: Vec<&'static str>,
    /// Search box text, as typed.
    query: String,
}

/// What the search box keeps: a section whose category matches is shown whole, a group
/// whose title matches too, otherwise only the matching fields and actions.
/// Case-insensitive, and `_` matches a space, so "lake depth" finds `lake_depth`.
/// Empty, it matches everything.
#[derive(Default)]
pub(super) struct Filter(String);

impl Filter {
    fn new(query: &str) -> Self {
        Self(normalize(query.trim()))
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn matches(&self, text: &str) -> bool {
        self.is_empty() || normalize(text).contains(&self.0)
    }
}

fn normalize(text: &str) -> String {
    text.to_lowercase().replace('_', " ")
}

/// A button drawn at the top of the sections sharing its category.
pub(super) struct Action {
    pub(super) category: &'static str,
    pub(super) label: &'static str,
    pub(super) run: fn(&mut World),
}

/// One tunable resource. Plain fn pointers, monomorphized per type at registration:
/// the panel itself never needs to know the concrete types.
pub(super) struct Section {
    category: &'static str,
    ui: fn(&mut World, &mut egui::Ui, &TypeRegistry, &Filter),
    /// Whether `ui` would draw at least one row for this filter.
    has_rows: fn(&TypeRegistry, &Filter) -> bool,
    presets_ui: fn(&mut World, &mut egui::Ui, &TypeRegistry, &mut Presets),
    presets: Presets,
    reset: fn(&mut World),
}

impl Sections {
    /// Adds a section. One resource per category: the section's fold state, presets and
    /// actions are keyed by its category, and egui ids by its title.
    pub(super) fn push(&mut self, section: Section) {
        assert!(
            self.sections.iter().all(|s| s.category != section.category),
            "tunable category \"{}\" already used: give each resource its own",
            section.category
        );
        self.sections.push(section);
    }
}

impl Section {
    pub(super) fn new<T: Tunable>(category: &'static str) -> Self {
        Self {
            category,
            ui: section_ui::<T>,
            has_rows: |registry, filter| {
                filter.is_empty() || !visible_groups::<T>(registry, filter).is_empty()
            },
            presets_ui: presets::presets_ui::<T>,
            presets: Presets::default(),
            reset: |world| *world.resource_mut::<T>() = T::default(),
        }
    }
}

/// Exclusive system: editing arbitrary resources needs `&mut World`.
/// Only runs in `dev` builds; the cost is a handful of egui widgets per frame.
fn draw_panel(world: &mut World) {
    let Ok(ctx) = world
        .query_filtered::<&mut EguiContext, With<PrimaryEguiContext>>()
        .single(world)
    else {
        return;
    };
    // Cheap handle clone (Arc): releases the borrow on `world`.
    let mut ctx = ctx.clone();
    let registry = world.resource::<AppTypeRegistry>().0.clone();
    let registry = registry.read();

    // Taken out of the world while drawing, so each section can borrow `world` mutably.
    world.resource_scope(|world, mut sections: Mut<Sections>| {
        let ctx = ctx.get_mut();
        let screen = ctx.content_rect();
        // Like the world inspector: movable, resizable, collapsible from its title bar, and
        // folded at startup. Defaults only apply on the first frame: afterwards egui keeps
        // the user's layout, and the anchor keeps it at its corner on resize.
        let window = egui::Window::new("Debug panel")
            .default_open(false)
            .default_size([PANEL_WIDTH, screen.height() * START_HEIGHT_RATIO])
            .resizable(true)
            // Scrolls whenever the content is taller than the window.
            .vscroll(true);
        anchored(
            ctx,
            window,
            egui::Id::new("Debug panel"),
            egui::Align2::RIGHT_TOP,
        )
        .show(ctx, |ui| {
            let Sections {
                sections,
                actions,
                expanded,
                query,
            } = &mut *sections;
            ui.horizontal(|ui| {
                if ui.button("Reset all").clicked() {
                    for section in sections.iter() {
                        (section.reset)(world);
                    }
                }
                let search = ui.add(
                    egui::TextEdit::singleline(query)
                        .hint_text("Search (Esc clears)")
                        .desired_width(f32::INFINITY),
                );
                // egui drops the focus on Escape: that frame is the one to catch.
                if search.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                    query.clear();
                }
            });
            let filter = Filter::new(query);
            let everything = Filter::default();
            for section in sections.iter_mut() {
                let category_match = !filter.is_empty() && filter.matches(section.category);
                // Inside a matching category, everything is shown.
                let inner = if category_match { &everything } else { &filter };
                let section_actions = actions.iter().filter(|action| {
                    action.category == section.category && inner.matches(action.label)
                });
                if !filter.is_empty()
                    && !category_match
                    && section_actions.clone().next().is_none()
                    && !(section.has_rows)(&registry, inner)
                {
                    continue;
                }
                let header =
                    egui::CollapsingHeader::new(egui::RichText::new(section.category).strong());
                // While searching: own fold state, all open, so the user's layout is back
                // untouched once the search is cleared.
                let header = if filter.is_empty() {
                    header.default_open(expanded.contains(&section.category))
                } else {
                    header
                        .id_salt((section.category, "search"))
                        .default_open(true)
                };
                let (draw, presets_ui) = (section.ui, section.presets_ui);
                header.show(ui, |ui| {
                    // Skipped when empty: an empty row still takes spacing.
                    if section_actions.clone().next().is_some() {
                        ui.horizontal_wrapped(|ui| {
                            for action in section_actions {
                                if ui.button(action.label).clicked() {
                                    (action.run)(world);
                                }
                            }
                        });
                    }
                    // Presets are about the whole section: hidden when only a few of its
                    // fields match.
                    if inner.is_empty() {
                        presets_ui(world, ui, &registry, &mut section.presets);
                    }
                    draw(world, ui, &registry, inner);
                });
            }
        });
    });
}

/// Draws `T` as a grid: one row per field (tuple structs and plain values: a single row).
fn section_ui<T: Tunable>(
    world: &mut World,
    ui: &mut egui::Ui,
    registry: &TypeRegistry,
    filter: &Filter,
) {
    let defaults = T::default();
    let options = registry
        .get_type_data::<ReflectInspectorOptions>(TypeId::of::<T>())
        .map(|data| &data.0);
    // No world access: tunables are plain values, not entities or asset handles.
    let mut cx = Context::default();
    let mut env = InspectorUi::for_bevy(registry, &mut cx);
    let mut value = world.resource_mut::<T>();
    let id = egui::Id::new(TypeId::of::<T>());

    // Bypass: only flag the resource as changed if a widget actually edited it, so
    // systems using `resource_changed` do not rerun every frame while the panel is open.
    let mut changed = false;
    let target = value.bypass_change_detection();
    // Shape read from the defaults: same type as `target`, so the `let else` never fails.
    match defaults.reflect_ref() {
        ReflectRef::Struct(default_fields) => {
            let ReflectMut::Struct(fields) = target.reflect_mut() else {
                return;
            };
            let searching = !filter.is_empty();
            for (group, indices) in visible_groups::<T>(registry, filter) {
                let rows = |ui: &mut egui::Ui| {
                    egui::Grid::new(id.with(("grid", group)))
                        .num_columns(3)
                        .show(ui, |ui| {
                            for i in indices {
                                let name = fields.name_at(i).unwrap_or("?").to_owned();
                                changed |= row(
                                    ui,
                                    &mut env,
                                    &name,
                                    fields.field_at_mut(i).unwrap(),
                                    default_fields.field_at(i).unwrap(),
                                    id.with(i),
                                    field_options(options, i),
                                );
                            }
                        });
                };
                match group {
                    Some(name) => {
                        // Own fold state while searching, like the sections.
                        egui::CollapsingHeader::new(name)
                            .id_salt(id.with(("group", name, searching)))
                            .default_open(true)
                            .show(ui, rows);
                    }
                    None => rows(ui),
                }
            }
        }
        // Newtypes like Avian's `Gravity(Vec3)`: the category title already names it.
        // Single "value" rows: only found through their category.
        _ if !filter.is_empty() => {}
        ReflectRef::TupleStruct(default_fields) if default_fields.field_len() == 1 => {
            let ReflectMut::TupleStruct(fields) = target.reflect_mut() else {
                return;
            };
            egui::Grid::new(id).num_columns(3).show(ui, |ui| {
                changed |= row(
                    ui,
                    &mut env,
                    "value",
                    fields.field_mut(0).unwrap(),
                    default_fields.field(0).unwrap(),
                    id,
                    field_options(options, 0),
                );
            });
        }
        _ => {
            egui::Grid::new(id).num_columns(3).show(ui, |ui| {
                changed |= row(
                    ui,
                    &mut env,
                    "value",
                    target.as_partial_reflect_mut(),
                    defaults.as_partial_reflect(),
                    id,
                    &(),
                );
            });
        }
    }
    if changed {
        value.set_changed();
    }
}

/// Label, widget, reset button. The reset button is greyed out while the value is the default.
fn row(
    ui: &mut egui::Ui,
    env: &mut InspectorUi,
    label: &str,
    value: &mut dyn PartialReflect,
    default: &dyn PartialReflect,
    id: egui::Id,
    options: &dyn Any,
) -> bool {
    ui.label(label);
    let mut changed = env.ui_for_reflect_with_options(value, ui, id, options);
    let is_default = value.reflect_partial_eq(default).unwrap_or(false);
    if ui
        .add_enabled(!is_default, egui::Button::new("↺").small())
        .on_hover_text("Reset to default")
        .clicked()
    {
        value.apply(default);
        changed = true;
    }
    ui.end_row();
    changed
}

/// Per-field `InspectorOptions` (slider ranges...), or `()` for the widget's defaults.
fn field_options(options: Option<&InspectorOptions>, field: usize) -> &dyn Any {
    options
        .and_then(|options| options.get(Target::Field(field)))
        .unwrap_or(&())
}

/// `field_groups` of `T`, keeping what `filter` matches: a whole group when its title
/// matches, else its matching fields. Empty groups are dropped; not a struct: none.
fn visible_groups<T: Tunable>(
    registry: &TypeRegistry,
    filter: &Filter,
) -> Vec<(Option<&'static str>, Vec<usize>)> {
    let Some(info) = registry
        .get(TypeId::of::<T>())
        .and_then(|registration| registration.type_info().as_struct().ok())
    else {
        return Vec::new();
    };
    field_groups(info)
        .into_iter()
        .filter_map(|(group, range)| {
            let indices: Vec<usize> = if group.is_some_and(|title| filter.matches(title)) {
                range.collect()
            } else {
                range
                    .filter(|&i| info.field_at(i).is_some_and(|f| filter.matches(f.name())))
                    .collect()
            };
            (!indices.is_empty()).then_some((group, indices))
        })
        .collect()
}

/// Splits a struct's fields into consecutive groups: a field marked with
/// `#[reflect(@Group("..."))]` starts a group, the following unmarked fields join it.
/// Fields before the first mark form an untitled group.
fn field_groups(info: &StructInfo) -> Vec<(Option<&'static str>, Range<usize>)> {
    let mut groups: Vec<(Option<&'static str>, Range<usize>)> = Vec::new();
    for i in 0..info.field_len() {
        let mark = info
            .field_at(i)
            .and_then(|field| field.get_attribute::<Group>())
            .map(|group| group.0);
        match groups.last_mut() {
            Some(last) if mark.is_none() => last.1.end = i + 1,
            _ => groups.push((mark, i..i + 1)),
        }
    }
    groups
}
