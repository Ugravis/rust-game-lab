//! Vehicle definitions: data assets (`*.vehicle.ron`), not code.
//!
//! A definition can inherit from another with `extends: "other.vehicle.ron"` (path relative
//! to the file) and override only part of it. Maps merge key by key, recursively; any other
//! value (numbers, lists) replaces the parent's. A map whose `kind` differs from the
//! parent's (a suspension of another type) replaces it whole. Parents are tracked: editing
//! one hot-reloads its children.
//!
//! A parent does not have to be complete: only the files actually spawned must be.
//!
//! Components (engines, transmissions, wheels) are data files of their own, shared between
//! vehicles: `engine: "engines/v6.engine.ron"`. Any string ending in `.ron` is such a
//! reference, relative to the file that writes it. Each file is resolved (its own `extends`,
//! its references) before it is merged, so a child can swap a component for another file,
//! or override a few of its values in place: `engine: (max_rpm: 5800)`. A component can
//! extend another one too. Every file read is tracked for hot reload.
//!
//! Units: SI; angles in degrees where named `_deg`; engine speeds in rpm.

use std::collections::BTreeMap;
use std::fmt;

use ::dynamics::{
    AxleSpec, ConverterParams, DrivelineParams, EngineParams, GearboxParams, RunningGearSpec,
    SpringKind, SpringParams, SteeringParams, SuspensionSpec, TireParams, WheelSpec,
};
use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, AssetPath, LoadContext, ReadAssetBytesError};
use bevy::prelude::*;
use bevy::tasks::{BoxedFuture, ConditionalSendFuture};
use ron::Value;
use serde::Deserialize;

/// Deepest nesting of files (`extends` chains and component references) accepted:
/// guards against cycles.
const MAX_INHERITANCE_DEPTH: usize = 8;
/// Suffix of a string that references another data file.
const REFERENCE_SUFFIX: &str = ".ron";
/// Key naming a map's variant: maps of different kinds never merge.
const KIND_KEY: &str = "kind";
const EXTENDS_KEY: &str = "extends";

#[derive(Asset, TypePath, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct VehicleDefinition {
    pub name: String,
    pub chassis: ChassisDef,
    /// Driver's eye in the chassis frame: first-person camera.
    pub driver_eye: [f32; 3],
    /// By name: children override an axle by its name. Order does not matter.
    pub axles: BTreeMap<String, AxleDef>,
    pub steering: SteeringDef,
    /// Usually a reference to a `*.engine.ron` file.
    pub engine: EngineDef,
    /// Usually a reference to a `*.transmission.ron` file.
    pub transmission: TransmissionDef,
}

/// The sprung part: one rigid body.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct ChassisDef {
    /// Sprung mass, kg (the running gear's masses come on top).
    pub mass: f32,
    /// Principal inertia around the chassis axes (x: pitch, y: yaw, z: roll), kg·m².
    pub inertia: [f32; 3],
    /// Chassis frame. Will be computed from the parts once loads and fuel exist.
    pub center_of_mass: [f32; 3],
    /// Drag coefficient × frontal area, m².
    pub drag_area: f32,
    /// Boxes: collision volume and transparent shell.
    pub body: Vec<BoxDef>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct BoxDef {
    pub center: [f32; 3],
    /// Full lengths, m.
    pub size: [f32; 3],
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct AxleDef {
    /// Longitudinal position, chassis frame (negative: front), m.
    pub position: f32,
    pub track: f32,
    /// Wheel center height at full bump, chassis frame, m.
    pub bump_height: f32,
    pub steered: bool,
    pub driven: bool,
    /// Per wheel, N·m.
    pub brake_torque: f32,
    /// Per wheel while the wheel turns, N·m. Stopped, the wheel locks.
    pub handbrake_torque: f32,
    /// Usually a reference to a `*.wheel.ron` file.
    pub wheel: WheelDef,
    pub suspension: SuspensionDef,
}

/// Rim and tire, mounted.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct WheelDef {
    pub mass: f32,
    pub inertia: f32,
    pub tire: TireDef,
}

/// See [`TireParams`].
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct TireDef {
    pub radius: f32,
    pub width: f32,
    pub vertical_rate: f32,
    pub vertical_damping: f32,
    pub slip_stiffness: f32,
    pub cornering_stiffness: f32,
    pub longitudinal_relaxation: f32,
    pub lateral_relaxation: f32,
    pub carcass_damping: f32,
    pub friction: f32,
    /// N.
    pub reference_load: f32,
    pub load_sensitivity: f32,
    pub rolling_resistance: f32,
}

/// See [`SpringParams`].
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct SpringDef {
    pub travel: f32,
    pub rate: f32,
    pub preload: f32,
    pub bump_damping: f32,
    pub rebound_damping: f32,
    pub stop_rate: f32,
    pub stop_damping: f32,
}

/// See [`SuspensionSpec`]. Written `(kind: "Independent", ...)`.
///
/// Every kind gives its roll center height above the ground (m) and its anti-roll bar
/// rate (N/m of travel difference, 0: none), see [`AxleSpec`].
#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "kind")]
pub enum SuspensionDef {
    /// Coil springs, one wheel each.
    Independent {
        spring: SpringDef,
        unsprung_mass: f32,
        roll_center_height: f32,
        anti_roll_rate: f32,
    },
    /// Rigid axle on coil springs, located by links (Panhard rod: the roll center).
    Rigid {
        spring: SpringDef,
        spring_track: f32,
        axle_mass: f32,
        roll_inertia: f32,
        roll_center_height: f32,
        anti_roll_rate: f32,
    },
    /// Rigid axle on leaf springs: the packs carry and locate the axle (roll center near
    /// the spring seats). `spring` is the pack's rate and the shock absorbers' damping;
    /// `interleaf_friction`, N per pack, the dry friction between its leaves.
    Leaf {
        spring: SpringDef,
        interleaf_friction: f32,
        spring_track: f32,
        axle_mass: f32,
        roll_inertia: f32,
        roll_center_height: f32,
        anti_roll_rate: f32,
    },
}

impl SuspensionDef {
    /// (roll center height, anti-roll rate).
    fn roll(&self) -> (f32, f32) {
        match *self {
            Self::Independent {
                roll_center_height,
                anti_roll_rate,
                ..
            }
            | Self::Rigid {
                roll_center_height,
                anti_roll_rate,
                ..
            }
            | Self::Leaf {
                roll_center_height,
                anti_roll_rate,
                ..
            } => (roll_center_height, anti_roll_rate),
        }
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct SteeringDef {
    pub max_angle_deg: f32,
    pub rate: f32,
    pub return_rate: f32,
    /// m/s; 0: lock never reduced.
    pub high_speed: f32,
    pub high_speed_lock: f32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct EngineDef {
    /// Full-throttle curve: [rpm, N·m], sorted by rpm.
    pub torque_curve: Vec<[f32; 2]>,
    pub idle_rpm: f32,
    pub max_rpm: f32,
    pub drag_torque: f32,
    pub drag_per_rpm: f32,
    /// kg·m².
    pub inertia: f32,
}

/// Everything between the engine and the axles' differentials.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct TransmissionDef {
    pub converter: ConverterDef,
    pub gearbox: GearboxDef,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct ConverterDef {
    pub stall_rpm: f32,
    pub max_torque_ratio: f32,
    pub coupling_speed_ratio: f32,
    /// 1: first gear; 0: no lock-up clutch.
    pub lockup_gear: usize,
    pub lockup_rpm: f32,
    pub lockup_torque: f32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct GearboxDef {
    pub forward: Vec<f32>,
    pub reverse: f32,
    pub final_drive: f32,
    pub efficiency: f32,
    /// [light throttle, full throttle], rpm.
    pub upshift_rpm: [f32; 2],
    /// [light throttle, full throttle], rpm.
    pub downshift_rpm: [f32; 2],
    pub shift_delay: f32,
}

impl VehicleDefinition {
    /// The running gear's parameters, for [`dynamics::RunningGear`].
    pub fn running_gear(&self) -> RunningGearSpec {
        let tire = |t: &TireDef| TireParams {
            radius: t.radius,
            width: t.width,
            vertical_rate: t.vertical_rate,
            vertical_damping: t.vertical_damping,
            slip_stiffness: t.slip_stiffness,
            cornering_stiffness: t.cornering_stiffness,
            longitudinal_relaxation: t.longitudinal_relaxation,
            lateral_relaxation: t.lateral_relaxation,
            carcass_damping: t.carcass_damping,
            friction: t.friction,
            reference_load: t.reference_load,
            load_sensitivity: t.load_sensitivity,
            rolling_resistance: t.rolling_resistance,
        };
        let spring = |s: &SpringDef, friction: f32, kind: SpringKind| SpringParams {
            travel: s.travel,
            rate: s.rate,
            preload: s.preload,
            bump_damping: s.bump_damping,
            rebound_damping: s.rebound_damping,
            stop_rate: s.stop_rate,
            stop_damping: s.stop_damping,
            friction,
            kind,
        };
        let coil = |s: &SpringDef| spring(s, 0.0, SpringKind::Coil);
        let mut axles: Vec<AxleSpec> = self
            .axles
            .values()
            .map(|axle| AxleSpec {
                position: axle.position,
                track: axle.track,
                bump_height: axle.bump_height,
                steered: axle.steered,
                driven: axle.driven,
                brake_torque: axle.brake_torque,
                handbrake_torque: axle.handbrake_torque,
                roll_center_height: axle.suspension.roll().0,
                anti_roll_rate: axle.suspension.roll().1,
                wheel: WheelSpec {
                    tire: tire(&axle.wheel.tire),
                    mass: axle.wheel.mass,
                    inertia: axle.wheel.inertia,
                },
                suspension: match &axle.suspension {
                    SuspensionDef::Independent {
                        spring: s,
                        unsprung_mass,
                        ..
                    } => SuspensionSpec::Independent {
                        spring: coil(s),
                        unsprung_mass: *unsprung_mass,
                    },
                    SuspensionDef::Rigid {
                        spring: s,
                        spring_track,
                        axle_mass,
                        roll_inertia,
                        ..
                    } => SuspensionSpec::Rigid {
                        spring: coil(s),
                        spring_track: *spring_track,
                        axle_mass: *axle_mass,
                        roll_inertia: *roll_inertia,
                    },
                    SuspensionDef::Leaf {
                        spring: s,
                        interleaf_friction,
                        spring_track,
                        axle_mass,
                        roll_inertia,
                        ..
                    } => SuspensionSpec::Rigid {
                        spring: spring(s, *interleaf_friction, SpringKind::Leaf),
                        spring_track: *spring_track,
                        axle_mass: *axle_mass,
                        roll_inertia: *roll_inertia,
                    },
                },
            })
            .collect();
        // Front to rear: a stable order for wheels, probes and display.
        axles.sort_by(|a, b| a.position.total_cmp(&b.position));

        let (converter, gearbox) = (&self.transmission.converter, &self.transmission.gearbox);
        RunningGearSpec {
            axles,
            steering: SteeringParams {
                max_angle: self.steering.max_angle_deg.to_radians(),
                rate: self.steering.rate,
                return_rate: self.steering.return_rate,
                high_speed: self.steering.high_speed,
                high_speed_lock: self.steering.high_speed_lock,
            },
            driveline: DrivelineParams {
                engine: EngineParams {
                    torque_curve: self
                        .engine
                        .torque_curve
                        .iter()
                        .map(|[rpm, torque]| (*rpm, *torque))
                        .collect(),
                    idle_rpm: self.engine.idle_rpm,
                    max_rpm: self.engine.max_rpm,
                    drag_torque: self.engine.drag_torque,
                    drag_per_rpm: self.engine.drag_per_rpm,
                    inertia: self.engine.inertia,
                },
                converter: ConverterParams {
                    stall_rpm: converter.stall_rpm,
                    max_torque_ratio: converter.max_torque_ratio,
                    coupling_speed_ratio: converter.coupling_speed_ratio,
                    lockup_gear: converter.lockup_gear,
                    lockup_rpm: converter.lockup_rpm,
                    lockup_torque: converter.lockup_torque,
                },
                gearbox: GearboxParams {
                    forward: gearbox.forward.clone(),
                    reverse: gearbox.reverse,
                    final_drive: gearbox.final_drive,
                    efficiency: gearbox.efficiency,
                    upshift_rpm: gearbox.upshift_rpm.into(),
                    downshift_rpm: gearbox.downshift_rpm.into(),
                    shift_delay: gearbox.shift_delay,
                },
            },
            drag_area: self.chassis.drag_area,
        }
    }
}

/// Loads `*.vehicle.ron` files, resolving `extends` and component references.
#[derive(Default, TypePath)]
pub struct VehicleDefinitionLoader;

impl AssetLoader for VehicleDefinitionLoader {
    type Asset = VehicleDefinition;
    type Settings = ();
    type Error = DefinitionError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &(),
        load_context: &mut LoadContext<'_>,
    ) -> Result<VehicleDefinition, DefinitionError> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let path = load_context.path().clone_owned();
        let value = resolve_value(load_context, path, parse(&bytes)?, 0).await?;
        Ok(value.into_rust()?)
    }

    fn extensions(&self) -> &[&str] {
        &["vehicle.ron"]
    }
}

/// Where definition files are read from: the asset loader, or a folder in tests.
trait DataSource: Send {
    fn read(
        &mut self,
        path: AssetPath<'static>,
    ) -> impl ConditionalSendFuture<Output = Result<Vec<u8>, DefinitionError>>;
}

impl DataSource for LoadContext<'_> {
    async fn read(&mut self, path: AssetPath<'static>) -> Result<Vec<u8>, DefinitionError> {
        // Registers the file as a dependency: hot reload follows it.
        Ok(self.read_asset_bytes(path).await?)
    }
}

/// The file at `path`, fully resolved.
fn resolve<'a, S: DataSource>(
    source: &'a mut S,
    path: AssetPath<'static>,
    depth: usize,
) -> BoxedFuture<'a, Result<Value, DefinitionError>> {
    Box::pin(async move {
        if depth > MAX_INHERITANCE_DEPTH {
            return Err(DefinitionError::TooDeep(path.to_string()));
        }
        let bytes = source.read(path.clone()).await?;
        resolve_value(source, path, parse(&bytes)?, depth).await
    })
}

/// `value`, read from `path`: its references resolved, then merged over its parent.
fn resolve_value<'a, S: DataSource>(
    source: &'a mut S,
    path: AssetPath<'static>,
    mut value: Value,
    depth: usize,
) -> BoxedFuture<'a, Result<Value, DefinitionError>> {
    Box::pin(async move {
        let parent = take_extends(&mut value)?;
        resolve_references(source, &mut value, &path, depth).await?;
        let Some(parent) = parent else {
            return Ok(value);
        };
        let parent = path
            .resolve_embed_str(&parent)
            .map_err(|error| DefinitionError::Parent(format!("{parent}: {error}")))?;
        let mut base = resolve(source, parent, depth + 1).await?;
        merge(&mut base, value);
        Ok(base)
    })
}

/// Replaces every reference in `value` by the file it names, resolved.
fn resolve_references<'a, S: DataSource>(
    source: &'a mut S,
    value: &'a mut Value,
    file: &'a AssetPath<'static>,
    depth: usize,
) -> BoxedFuture<'a, Result<(), DefinitionError>> {
    Box::pin(async move {
        match value {
            Value::String(reference) if reference.ends_with(REFERENCE_SUFFIX) => {
                let path = file
                    .resolve_embed_str(reference)
                    .map_err(|error| DefinitionError::Reference(format!("{reference}: {error}")))?;
                *value = resolve(source, path, depth + 1).await?;
            }
            Value::Map(map) => {
                for child in map.values_mut() {
                    resolve_references(source, child, file, depth).await?;
                }
            }
            Value::Seq(items) => {
                for item in items {
                    resolve_references(source, item, file, depth).await?;
                }
            }
            _ => {}
        }
        Ok(())
    })
}

fn parse(bytes: &[u8]) -> Result<Value, DefinitionError> {
    Ok(ron::de::from_bytes(bytes)?)
}

/// Removes and returns the `extends` entry of a definition.
fn take_extends(value: &mut Value) -> Result<Option<String>, DefinitionError> {
    let Value::Map(map) = value else {
        return Err(DefinitionError::Parent("a definition must be a map".into()));
    };
    match map.remove(&Value::String(EXTENDS_KEY.into())) {
        None => Ok(None),
        Some(Value::String(path)) => Ok(Some(path)),
        Some(_) => Err(DefinitionError::Parent("`extends` must be a path".into())),
    }
}

/// Overrides `base` with `over`: maps merge recursively, everything else is replaced.
fn merge(base: &mut Value, over: Value) {
    match (base, over) {
        (Value::Map(base), Value::Map(over)) if same_kind(base, &over) => {
            for (key, value) in over {
                match base.get_mut(&key) {
                    Some(existing) => merge(existing, value),
                    None => {
                        base.insert(key, value);
                    }
                }
            }
        }
        (base, over) => *base = over,
    }
}

fn same_kind(a: &ron::Map, b: &ron::Map) -> bool {
    let key = Value::String(KIND_KEY.into());
    match (a.get(&key), b.get(&key)) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    }
}

#[derive(Debug)]
pub enum DefinitionError {
    Io(std::io::Error),
    Read(ReadAssetBytesError),
    Syntax(ron::error::SpannedError),
    Content(ron::Error),
    Parent(String),
    Reference(String),
    TooDeep(String),
}

impl fmt::Display for DefinitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "vehicle definition: {error}"),
            Self::Read(error) => write!(f, "vehicle definition file: {error}"),
            Self::Syntax(error) => write!(f, "vehicle definition syntax: {error}"),
            Self::Content(error) => write!(f, "vehicle definition content: {error}"),
            Self::Parent(error) => write!(f, "vehicle definition `extends`: {error}"),
            Self::Reference(error) => write!(f, "vehicle definition reference: {error}"),
            Self::TooDeep(path) => write!(
                f,
                "vehicle definition files nested deeper than {MAX_INHERITANCE_DEPTH} at {path} (cycle?)"
            ),
        }
    }
}

impl std::error::Error for DefinitionError {}

impl From<std::io::Error> for DefinitionError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<ReadAssetBytesError> for DefinitionError {
    fn from(error: ReadAssetBytesError) -> Self {
        Self::Read(error)
    }
}

impl From<ron::error::SpannedError> for DefinitionError {
    fn from(error: ron::error::SpannedError) -> Self {
        Self::Syntax(error)
    }
}

impl From<ron::Error> for DefinitionError {
    fn from(error: ron::Error) -> Self {
        Self::Content(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str) -> Value {
        ron::from_str(text).unwrap()
    }

    #[test]
    fn child_overrides_nested_keys_only() {
        let mut base = value("(a: 1, nested: (x: 1, y: 2), list: [1, 2])");
        merge(&mut base, value("(nested: (y: 3), list: [4])"));
        assert_eq!(base, value("(a: 1, nested: (x: 1, y: 3), list: [4])"));
    }

    #[test]
    fn another_kind_replaces_the_whole_map() {
        let mut base = value(r#"(s: (kind: "A", only_a: 1))"#);
        merge(&mut base, value(r#"(s: (kind: "B", only_b: 2))"#));
        assert_eq!(base, value(r#"(s: (kind: "B", only_b: 2))"#));
    }

    #[test]
    fn tagged_suspension_deserializes_from_a_value() {
        let spring = "(travel: 0.2, rate: 1, preload: 1, bump_damping: 1, rebound_damping: 1, stop_rate: 1, stop_damping: 1)";
        let text = format!(
            r#"(kind: "Rigid", spring: {spring}, spring_track: 1.1, axle_mass: 100, roll_inertia: 30, roll_center_height: 0.4, anti_roll_rate: 0)"#
        );
        let parsed: SuspensionDef = value(&text).into_rust().unwrap();
        assert!(matches!(parsed, SuspensionDef::Rigid { spring_track, .. } if spring_track == 1.1));
    }

    /// Files from a folder, as the asset server would serve them.
    struct Folder(std::path::PathBuf);

    impl DataSource for Folder {
        async fn read(&mut self, path: AssetPath<'static>) -> Result<Vec<u8>, DefinitionError> {
            Ok(std::fs::read(self.0.join(path.path()))?)
        }
    }

    /// In-memory files, by path.
    struct Files(Vec<(&'static str, &'static str)>);

    impl DataSource for Files {
        async fn read(&mut self, path: AssetPath<'static>) -> Result<Vec<u8>, DefinitionError> {
            let wanted = path.path().to_string_lossy().replace('\\', "/");
            self.0
                .iter()
                .find(|(name, _)| *name == wanted)
                .map(|(_, text)| text.as_bytes().to_vec())
                .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound).into())
        }
    }

    fn resolve_in<S: DataSource>(source: &mut S, path: &str) -> Result<Value, DefinitionError> {
        bevy::tasks::block_on(resolve(source, AssetPath::from(path.to_owned()), 0))
    }

    /// Same resolution as the loader, from the game's asset folder.
    fn load_game_definition(file: &str) -> VehicleDefinition {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../game/assets");
        resolve_in(&mut Folder(root), &format!("vehicles/{file}"))
            .unwrap()
            .into_rust()
            .unwrap()
    }

    #[test]
    fn references_resolve_relative_to_their_file_then_merge() {
        let mut files = Files(vec![
            (
                "v/base.vehicle.ron",
                r#"(engine: "parts/a.engine.ron", name: "base")"#,
            ),
            (
                "v/parts/a.engine.ron",
                r#"(extends: "b.engine.ron", rpm: 1)"#,
            ),
            ("v/parts/b.engine.ron", "(rpm: 0, torque: 2)"),
            (
                "v/child.vehicle.ron",
                r#"(extends: "base.vehicle.ron", engine: (torque: 3))"#,
            ),
        ]);
        assert_eq!(
            resolve_in(&mut files, "v/child.vehicle.ron").unwrap(),
            value(r#"(name: "base", engine: (rpm: 1, torque: 3))"#)
        );
    }

    #[test]
    fn reference_cycles_are_refused() {
        let mut files = Files(vec![("a.engine.ron", r#"(inner: "a.engine.ron")"#)]);
        assert!(matches!(
            resolve_in(&mut files, "a.engine.ron"),
            Err(DefinitionError::TooDeep(_))
        ));
    }

    #[test]
    fn test_pickups_resolve() {
        // Suspension of each axle, front then rear: independent, rigid on coils, on leaves.
        #[derive(Debug, PartialEq)]
        enum Kind {
            Independent,
            Coil,
            Leaf,
        }
        let kind = |suspension: &SuspensionSpec| match suspension {
            SuspensionSpec::Independent { .. } => Kind::Independent,
            SuspensionSpec::Rigid { spring, .. } => match spring.kind {
                SpringKind::Coil => Kind::Coil,
                SpringKind::Leaf => Kind::Leaf,
            },
        };
        for (file, expected) in [
            ("pickup_independent", [Kind::Independent, Kind::Independent]),
            ("pickup_rigid", [Kind::Coil, Kind::Coil]),
            ("pickup_independent_leaf", [Kind::Independent, Kind::Leaf]),
            ("pickup_rigid_leaf", [Kind::Coil, Kind::Leaf]),
            ("pickup_leaf", [Kind::Leaf, Kind::Leaf]),
        ] {
            let file = format!("{file}.vehicle.ron");
            let spec = load_game_definition(&file).running_gear();
            assert_eq!(
                spec.driveline.gearbox.forward.len(),
                8,
                "shared transmission"
            );
            assert_eq!(spec.axles.len(), 2);
            assert!(
                spec.axles[0].position < spec.axles[1].position,
                "front first"
            );
            assert!(spec.axles[0].steered && spec.axles[1].driven);
            for (axle, expected) in spec.axles.iter().zip(&expected) {
                assert_eq!(&kind(&axle.suspension), expected, "{file}");
                if *expected == Kind::Leaf {
                    assert!(axle.suspension.spring().friction > 0.0);
                }
                assert_eq!(axle.wheel.tire.radius, 0.39, "inherited from the base");
            }
        }
    }

    #[test]
    fn extends_is_taken_out() {
        let mut child = value(r#"(extends: "base.vehicle.ron", name: "x")"#);
        assert_eq!(
            take_extends(&mut child).unwrap().as_deref(),
            Some("base.vehicle.ron")
        );
        assert_eq!(child, value(r#"(name: "x")"#));
    }
}
