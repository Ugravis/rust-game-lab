//! Lighting and atmosphere: sun, ambient light, sky color, distance fog.
//!
//! One tunable resource ("Environment" in the debug panel) drives everything; a system
//! copies it to Bevy's light components and resources when it changes. Everything here
//! is cheap: no shadow maps, a flat clear color for the sky, fog computed in the material
//! shader (a few instructions per pixel).
//!
//! No fog in the orbit overview: it is far above the map, the fog would hide it.

use bevy::prelude::*;

use crate::camera::{ActiveCameraMode, CameraMode};
use crate::tunables::{Group, TunablesAppExt};

pub struct EnvironmentPlugin;

impl Plugin for EnvironmentPlugin {
    fn build(&self, app: &mut App) {
        app.register_tunable::<EnvironmentSettings>("Environment")
            .add_systems(Startup, spawn_sun)
            // Also true on the first frame (resource just added): initial setup.
            .add_systems(
                Update,
                apply_settings.run_if(
                    resource_changed::<EnvironmentSettings>
                        .or_eager(resource_changed::<ActiveCameraMode>),
                ),
            );
    }
}

#[derive(Resource, Reflect, Clone)]
#[reflect(Resource)]
#[cfg_attr(feature = "dev", derive(bevy_inspector_egui::InspectorOptions))]
#[cfg_attr(
    feature = "dev",
    reflect(bevy_inspector_egui::prelude::InspectorOptions)
)]
pub struct EnvironmentSettings {
    #[reflect(@Group("Sun"))]
    /// Sun height above the horizon. Low sun: stronger relief shading.
    #[cfg_attr(feature = "dev", inspector(min = 1.0, max = 90.0, suffix = "°"))]
    pub sun_elevation: f32,
    /// Sun compass direction (0° = north, i.e. -Z, clockwise).
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 360.0, suffix = "°"))]
    pub sun_azimuth: f32,
    /// 10 000 lux: overcast daylight. A clear midday sun is about 100 000.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 100000.0, suffix = " lux"))]
    pub sun_illuminance: f32,
    pub sun_color: Color,
    /// Light reaching faces turned away from the sun. Too low and they turn black.
    #[cfg_attr(
        feature = "dev",
        inspector(min = 0.0, max = 10000.0, suffix = " cd/m²")
    )]
    #[reflect(@Group("Ambient light"))]
    pub ambient_brightness: f32,
    pub ambient_color: Color,
    #[reflect(@Group("Sky & fog"))]
    /// Background color, also used as the fog color so the horizon blends into the sky.
    pub sky_color: Color,
    pub fog_enabled: bool,
    /// Distance where the fog starts.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 2000.0, suffix = " m"))]
    pub fog_start: f32,
    /// Distance where the fog fully hides the scene.
    #[cfg_attr(feature = "dev", inspector(min = 1.0, max = 4000.0, suffix = " m"))]
    pub fog_end: f32,
}

impl Default for EnvironmentSettings {
    fn default() -> Self {
        Self {
            sun_elevation: 35.0,
            sun_azimuth: 240.0,
            sun_illuminance: 10_000.0,
            sun_color: Color::srgb(1.0, 0.97, 0.9),
            ambient_brightness: 1500.0,
            ambient_color: Color::srgb(0.85, 0.9, 1.0),
            sky_color: Color::srgb(0.73, 0.83, 0.92),
            fog_enabled: true,
            fog_start: 150.0,
            fog_end: 700.0,
        }
    }
}

#[derive(Component)]
struct Sun;

fn spawn_sun(mut commands: Commands) {
    commands.spawn((
        Name::new("Sun"),
        Sun,
        DirectionalLight {
            // No shadow maps: saves a depth pass over the scene per cascade.
            shadow_maps_enabled: false,
            ..default()
        },
    ));
}

fn apply_settings(
    settings: Res<EnvironmentSettings>,
    sun: Single<(&mut DirectionalLight, &mut Transform), With<Sun>>,
    cameras: Query<Entity, With<Camera3d>>,
    camera_mode: Res<ActiveCameraMode>,
    mut commands: Commands,
) {
    let s = &*settings;
    let (mut light, mut transform) = sun.into_inner();
    light.illuminance = s.sun_illuminance;
    light.color = s.sun_color;
    // A directional light shines along its forward axis (-Z): yaw by the azimuth (clockwise
    // from -Z, hence the minus), then pitch down by the elevation.
    transform.rotation = Quat::from_euler(
        EulerRot::YXZ,
        -s.sun_azimuth.to_radians(),
        -s.sun_elevation.to_radians(),
        0.0,
    );

    commands.insert_resource(GlobalAmbientLight {
        color: s.ambient_color,
        brightness: s.ambient_brightness,
        ..default()
    });
    commands.insert_resource(ClearColor(s.sky_color));

    for camera in &cameras {
        if s.fog_enabled && camera_mode.0 != CameraMode::Orbit {
            commands.entity(camera).insert(DistanceFog {
                color: s.sky_color,
                falloff: FogFalloff::Linear {
                    start: s.fog_start,
                    end: s.fog_end.max(s.fog_start + 1.0),
                },
                ..default()
            });
        } else {
            commands.entity(camera).remove::<DistanceFog>();
        }
    }
}
