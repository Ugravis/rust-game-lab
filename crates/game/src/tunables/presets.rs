//! Named presets of a tunable, as RON files kept next to the crate so they can be
//! committed and shared: `crates/game/tunable_presets/<TypeName>/<name>.ron`.
//!
//! A preset is a map of field name to value:
//!
//! ```ron
//! {
//!     "size": 600.0,
//!     "resolution": 301,
//! }
//! ```
//!
//! Loading starts from `Default` and applies the fields the file names, so presets
//! survive the struct evolving: a field added since keeps its default, a field removed or
//! retyped since is skipped with a warning. Files are only touched on a click: nothing
//! runs per frame but the widgets.

use std::any::TypeId;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::reflect::serde::{TypedReflectDeserializer, TypedReflectSerializer};
use bevy::reflect::{PartialReflect, ReflectMut, ReflectRef, TypeInfo, TypeRegistry};
use bevy_inspector_egui::egui;
use ron::value::RawValue;
use serde::de::DeserializeSeed;

use super::Tunable;

/// Dev builds only: the source tree is where presets belong.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tunable_presets");
const EXTENSION: &str = "ron";

/// Per-section UI state.
#[derive(Default)]
pub(super) struct Presets {
    /// Files found on disk; `None` until first listed.
    names: Option<Vec<String>>,
    /// Last loaded or saved preset.
    selected: Option<String>,
    /// Name field of "Save".
    new_name: String,
    /// Outcome of the last click, shown under the row.
    status: Option<String>,
}

/// Preset row: a list to load from, a name field to save to, a delete button.
/// Drawn only for structs and tuple structs: other shapes have no fields to store.
pub(super) fn presets_ui<T: Tunable>(
    world: &mut World,
    ui: &mut egui::Ui,
    registry: &TypeRegistry,
    state: &mut Presets,
) {
    let Some(dir) = preset_dir::<T>(registry) else {
        return;
    };
    let names = state.names.get_or_insert_with(|| list(&dir));
    let id = egui::Id::new((TypeId::of::<T>(), "presets"));

    let mut load = None;
    let mut delete = false;
    let mut save = false;
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(id)
            .selected_text(state.selected.as_deref().unwrap_or("preset…"))
            .show_ui(ui, |ui| {
                if names.is_empty() {
                    ui.weak("no preset yet");
                }
                for name in names.iter() {
                    let current = state.selected.as_ref() == Some(name);
                    if ui.selectable_label(current, name).clicked() {
                        load = Some(name.clone());
                    }
                }
            });
        delete = ui
            .add_enabled(
                state.selected.is_some(),
                egui::Button::new("Delete").small(),
            )
            .on_hover_text("Delete the selected preset's file")
            .clicked();
    });
    ui.horizontal(|ui| {
        let name = state.new_name.trim();
        let valid = is_valid_name(name);
        let overwrites = valid && names.iter().any(|existing| existing == name);
        save = ui
            .add_enabled(valid, egui::Button::new("Save as"))
            .on_hover_text(if overwrites {
                "Overwrites the preset with this name"
            } else {
                "Saves the current values (letters, digits, space, - and _)"
            })
            .clicked();
        ui.add(
            egui::TextEdit::singleline(&mut state.new_name)
                .hint_text("name")
                .desired_width(f32::INFINITY),
        );
    });

    let status = if let Some(name) = load {
        let result = load_preset::<T>(world, registry, &dir, &name);
        state.new_name.clone_from(&name);
        state.selected = Some(name.clone());
        Some(match result {
            Ok(0) => format!("Loaded \"{name}\""),
            Ok(skipped) => format!("Loaded \"{name}\", {skipped} field(s) skipped (see log)"),
            Err(error) => format!("Load failed: {error}"),
        })
    } else if save {
        let name = state.new_name.trim().to_owned();
        let result = save_preset::<T>(world, registry, &dir, &name);
        state.names = None;
        state.selected = Some(name.clone());
        Some(match result {
            Ok(()) => format!("Saved \"{name}\""),
            Err(error) => format!("Save failed: {error}"),
        })
    } else if delete && let Some(name) = state.selected.take() {
        state.names = None;
        Some(match fs::remove_file(file(&dir, &name)) {
            Ok(()) => format!("Deleted \"{name}\""),
            Err(error) => format!("Delete failed: {error}"),
        })
    } else {
        None
    };
    if let Some(status) = status {
        info!("{} preset: {status}", short_name::<T>(registry));
        state.status = Some(status);
    }
    if let Some(status) = &state.status {
        ui.small(status);
    }
}

/// `ROOT/<TypeName>`, or `None` for types without fields.
fn preset_dir<T: Tunable>(registry: &TypeRegistry) -> Option<PathBuf> {
    let info = registry.get(TypeId::of::<T>())?.type_info();
    matches!(info, TypeInfo::Struct(_) | TypeInfo::TupleStruct(_))
        .then(|| Path::new(ROOT).join(info.type_path_table().short_path()))
}

fn short_name<T: Tunable>(registry: &TypeRegistry) -> &'static str {
    registry.get(TypeId::of::<T>()).map_or("?", |registration| {
        registration.type_info().type_path_table().short_path()
    })
}

fn file(dir: &Path, name: &str) -> PathBuf {
    dir.join(name).with_extension(EXTENSION)
}

/// Rules out path separators and dots: a name is always a file inside `dir`.
fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
}

/// Preset names in `dir`, sorted. A missing directory is simply no preset.
fn list(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == EXTENSION)
                .then(|| path.file_stem()?.to_str().map(str::to_owned))?
        })
        .collect();
    names.sort();
    names
}

fn save_preset<T: Tunable>(
    world: &World,
    registry: &TypeRegistry,
    dir: &Path,
    name: &str,
) -> Result<(), String> {
    let value = world.resource::<T>().as_partial_reflect();
    // Written by hand rather than as one serialized map: one field per line diffs well.
    let mut text = String::from("{\n");
    for field_name in field_names(value) {
        let field = field(value, &field_name).ok_or("unreadable field")?;
        let ron = ron::to_string(&TypedReflectSerializer::new(field, registry))
            .map_err(|error| format!("{field_name}: {error}"))?;
        let _ = writeln!(text, "    {field_name:?}: {ron},");
    }
    text.push_str("}\n");
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    fs::write(file(dir, name), text).map_err(|error| error.to_string())
}

/// Replaces the resource with `Default` plus the preset's fields, in one write: dependent
/// systems see a single change. Returns how many fields were skipped.
fn load_preset<T: Tunable>(
    world: &mut World,
    registry: &TypeRegistry,
    dir: &Path,
    name: &str,
) -> Result<usize, String> {
    let text = fs::read_to_string(file(dir, name)).map_err(|error| error.to_string())?;
    let fields: BTreeMap<String, Box<RawValue>> =
        ron::from_str(&text).map_err(|error| error.to_string())?;
    let mut value = T::default();
    let mut skipped = 0;
    for (field_name, raw) in &fields {
        if let Err(error) = apply_field(value.as_partial_reflect_mut(), registry, field_name, raw) {
            warn!("Preset \"{name}\": field `{field_name}` skipped: {error}");
            skipped += 1;
        }
    }
    *world.resource_mut::<T>() = value;
    Ok(skipped)
}

fn apply_field(
    value: &mut dyn PartialReflect,
    registry: &TypeRegistry,
    field_name: &str,
    raw: &RawValue,
) -> Result<(), String> {
    let field = field_mut(value, field_name).ok_or("no such field anymore")?;
    let registration = field
        .get_represented_type_info()
        .and_then(|info| registry.get(info.type_id()))
        .ok_or("field type not registered")?;
    let mut deserializer =
        ron::Deserializer::from_str(raw.get_ron()).map_err(|error| error.to_string())?;
    let parsed = TypedReflectDeserializer::new(registration, registry)
        .deserialize(&mut deserializer)
        .map_err(|error| error.to_string())?;
    field.try_apply(&*parsed).map_err(|error| error.to_string())
}

/// Field names of a struct, or "0", "1"... of a tuple struct.
fn field_names(value: &dyn PartialReflect) -> Vec<String> {
    match value.reflect_ref() {
        ReflectRef::Struct(fields) => (0..fields.field_len())
            .filter_map(|i| fields.name_at(i).map(str::to_owned))
            .collect(),
        ReflectRef::TupleStruct(fields) => (0..fields.field_len()).map(|i| i.to_string()).collect(),
        _ => Vec::new(),
    }
}

fn field<'a>(value: &'a dyn PartialReflect, name: &str) -> Option<&'a dyn PartialReflect> {
    match value.reflect_ref() {
        ReflectRef::Struct(fields) => fields.field(name),
        ReflectRef::TupleStruct(fields) => fields.field(name.parse().ok()?),
        _ => None,
    }
}

fn field_mut<'a>(
    value: &'a mut dyn PartialReflect,
    name: &str,
) -> Option<&'a mut dyn PartialReflect> {
    match value.reflect_mut() {
        ReflectMut::Struct(fields) => fields.field_mut(name),
        ReflectMut::TupleStruct(fields) => fields.field_mut(name.parse().ok()?),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Reflect, PartialEq, Debug, Default, Clone, Copy)]
    enum Mode {
        #[default]
        Off,
        On,
    }

    #[derive(Resource, Reflect, PartialEq, Debug, Clone)]
    #[reflect(Resource)]
    struct Settings {
        speed: f32,
        count: u32,
        enabled: bool,
        mode: Mode,
        offset: Vec3,
    }

    impl Default for Settings {
        fn default() -> Self {
            Self {
                speed: 1.0,
                count: 3,
                enabled: false,
                mode: Mode::Off,
                offset: Vec3::ZERO,
            }
        }
    }

    fn setup(test: &str) -> (World, TypeRegistry, PathBuf) {
        let mut registry = TypeRegistry::default();
        registry.register::<Settings>();
        let dir =
            std::env::temp_dir().join(format!("tunable_presets_{test}_{}", std::process::id()));
        let mut world = World::new();
        world.init_resource::<Settings>();
        (world, registry, dir)
    }

    #[test]
    fn round_trip() {
        let (mut world, registry, dir) = setup("round_trip");
        let edited = Settings {
            speed: 2.5,
            count: 7,
            enabled: true,
            mode: Mode::On,
            offset: Vec3::new(1.0, -2.0, 3.0),
        };
        *world.resource_mut::<Settings>() = edited.clone();
        save_preset::<Settings>(&world, &registry, &dir, "a").unwrap();
        *world.resource_mut::<Settings>() = Settings::default();
        assert_eq!(
            load_preset::<Settings>(&mut world, &registry, &dir, "a"),
            Ok(0)
        );
        assert_eq!(*world.resource::<Settings>(), edited);
        assert_eq!(list(&dir), vec!["a".to_owned()]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tolerates_struct_changes() {
        let (mut world, registry, dir) = setup("changes");
        fs::create_dir_all(&dir).unwrap();
        // `count` missing (added since), `gone` removed since, `enabled` retyped.
        fs::write(
            file(&dir, "old"),
            "{ \"speed\": 4.0, \"gone\": 1, \"enabled\": \"yes\" }",
        )
        .unwrap();
        world.resource_mut::<Settings>().count = 99;
        assert_eq!(
            load_preset::<Settings>(&mut world, &registry, &dir, "old"),
            Ok(2)
        );
        let loaded = world.resource::<Settings>();
        assert_eq!(loaded.speed, 4.0);
        // Not in the file: back to the default, not the value before loading.
        assert_eq!(loaded.count, 3);
        assert!(!loaded.enabled);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn names_stay_inside_the_directory() {
        assert!(is_valid_name("Rally 4x4_v2-b"));
        assert!(!is_valid_name("../x"));
        assert!(!is_valid_name("a/b"));
        assert!(!is_valid_name(""));
    }
}
