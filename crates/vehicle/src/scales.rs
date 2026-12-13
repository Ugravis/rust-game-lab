//! Scales on the definitions' physics values, for every vehicle, live. The definitions stay
//! the reference: at 1, a scale changes nothing. A change applies at once to every
//! vehicle, keeping its state (motion, suspension travel, engine speed).

use ::dynamics::RunningGearSpec;
use bevy::prelude::*;
use tunables_meta::Group;

use crate::VehicleSystems;
use crate::sim::VehicleSimulation;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<PhysicsScales>().add_systems(
        Update,
        retune
            .run_if(resource_changed::<PhysicsScales>)
            .in_set(VehicleSystems::Input),
    );
}

#[derive(Resource, Reflect, Clone, Debug, PartialEq)]
#[reflect(Resource)]
#[cfg_attr(feature = "inspector", derive(bevy_inspector_egui::InspectorOptions))]
#[cfg_attr(
    feature = "inspector",
    reflect(bevy_inspector_egui::prelude::InspectorOptions)
)]
pub struct PhysicsScales {
    #[reflect(@Group("Tires"))]
    /// Scale on the tires' friction.
    #[cfg_attr(feature = "inspector", inspector(min = 0.1, max = 3.0))]
    pub grip: f32,
    /// Scale on the tires' load sensitivity (0: grip per newton independent of the load).
    #[cfg_attr(feature = "inspector", inspector(min = 0.0, max = 3.0))]
    pub load_sensitivity: f32,
    #[reflect(@Group("Suspension"))]
    /// Scale on the spring rates (preloads kept: the ride height moves).
    #[cfg_attr(feature = "inspector", inspector(min = 0.25, max = 4.0))]
    pub spring_rate: f32,
    /// Scale on the shock absorbers' damping.
    #[cfg_attr(feature = "inspector", inspector(min = 0.0, max = 4.0))]
    pub damping: f32,
    /// Scale on the friction between the leaves of leaf springs.
    #[cfg_attr(feature = "inspector", inspector(min = 0.0, max = 4.0))]
    pub leaf_friction: f32,
    /// Scale on the anti-roll bars.
    #[cfg_attr(feature = "inspector", inspector(min = 0.0, max = 4.0))]
    pub anti_roll: f32,
    /// Scale on the roll center heights (0: at the ground).
    #[cfg_attr(feature = "inspector", inspector(min = 0.0, max = 3.0))]
    pub roll_center_height: f32,
    #[reflect(@Group("Brakes"))]
    /// Scale on the service brakes.
    #[cfg_attr(feature = "inspector", inspector(min = 0.0, max = 3.0))]
    pub brake_torque: f32,
    /// Scale on the parking brake while the wheels turn.
    #[cfg_attr(feature = "inspector", inspector(min = 0.0, max = 5.0))]
    pub handbrake_torque: f32,
    #[reflect(@Group("Engine"))]
    /// Scale on the engines' torque curve.
    #[cfg_attr(feature = "inspector", inspector(min = 0.1, max = 4.0))]
    pub engine_torque: f32,
    /// Scale on the engines' rotating inertia.
    #[cfg_attr(feature = "inspector", inspector(min = 0.1, max = 10.0))]
    pub engine_inertia: f32,
    /// Scale on the engines' drag (engine braking).
    #[cfg_attr(feature = "inspector", inspector(min = 0.0, max = 5.0))]
    pub engine_drag: f32,
    #[reflect(@Group("Steering"))]
    /// Scale on the steering speeds.
    #[cfg_attr(feature = "inspector", inspector(min = 0.1, max = 5.0))]
    pub steering_rate: f32,
    /// Scale on the lock left at high speed (capped at the full lock).
    #[cfg_attr(feature = "inspector", inspector(min = 0.1, max = 5.0))]
    pub high_speed_lock: f32,
    #[reflect(@Group("Body"))]
    /// Scale on the aerodynamic drag.
    #[cfg_attr(feature = "inspector", inspector(min = 0.0, max = 5.0))]
    pub drag_area: f32,
}

impl Default for PhysicsScales {
    fn default() -> Self {
        Self {
            grip: 1.0,
            load_sensitivity: 1.0,
            spring_rate: 1.0,
            damping: 1.0,
            leaf_friction: 1.0,
            anti_roll: 1.0,
            roll_center_height: 1.0,
            brake_torque: 1.0,
            handbrake_torque: 1.0,
            engine_torque: 1.0,
            engine_inertia: 1.0,
            engine_drag: 1.0,
            steering_rate: 1.0,
            high_speed_lock: 1.0,
            drag_area: 1.0,
        }
    }
}

impl PhysicsScales {
    /// `base` (from a definition) with the scales applied.
    pub fn apply(&self, base: &RunningGearSpec) -> RunningGearSpec {
        let mut spec = base.clone();
        for axle in &mut spec.axles {
            let tire = &mut axle.wheel.tire;
            tire.friction *= self.grip;
            tire.load_sensitivity *= self.load_sensitivity;
            axle.brake_torque *= self.brake_torque;
            axle.handbrake_torque *= self.handbrake_torque;
            axle.anti_roll_rate *= self.anti_roll;
            axle.roll_center_height *= self.roll_center_height;
            let spring = axle.suspension.spring_mut();
            spring.rate *= self.spring_rate;
            spring.bump_damping *= self.damping;
            spring.rebound_damping *= self.damping;
            spring.friction *= self.leaf_friction;
        }
        let steering = &mut spec.steering;
        steering.rate *= self.steering_rate;
        steering.return_rate *= self.steering_rate;
        steering.high_speed_lock = (steering.high_speed_lock * self.high_speed_lock).min(1.0);
        let engine = &mut spec.driveline.engine;
        for point in &mut engine.torque_curve {
            point.1 *= self.engine_torque;
        }
        engine.inertia *= self.engine_inertia;
        engine.drag_torque *= self.engine_drag;
        engine.drag_per_rpm *= self.engine_drag;
        spec.drag_area *= self.drag_area;
        spec
    }
}

fn retune(scales: Res<PhysicsScales>, mut sims: Query<&mut VehicleSimulation>) {
    for mut sim in &mut sims {
        let spec = scales.apply(&sim.base);
        sim.gear.set_spec(spec);
    }
}
