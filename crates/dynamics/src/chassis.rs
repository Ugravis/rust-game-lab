//! The chassis as seen by the running gear: a rigid body frozen in velocity over one
//! physics step, and the loads the running gear sends back to it.

use glam::{Quat, Vec3};

/// Chassis state at the start of a physics step. During the step's substeps the chassis
/// is assumed to move at constant velocity: positions are extrapolated, velocities fixed.
#[derive(Clone, Copy, Debug)]
pub struct ChassisState {
    /// Origin of the chassis frame, world space.
    pub position: Vec3,
    pub rotation: Quat,
    /// Center of mass, world space.
    pub center_of_mass: Vec3,
    pub linear_velocity: Vec3,
    pub angular_velocity: Vec3,
}

impl ChassisState {
    /// Velocity of a world point attached to the chassis.
    pub fn velocity_at(&self, point: Vec3) -> Vec3 {
        self.linear_velocity + self.angular_velocity.cross(point - self.center_of_mass)
    }

    /// World position of a chassis-local point, `t` seconds into the step.
    pub fn point_at(&self, local: Vec3, t: f32) -> Vec3 {
        let point = self.position + self.rotation * local;
        point + self.velocity_at(point) * t
    }

    /// World direction of a chassis-local direction (rotation over the step ignored).
    pub fn direction(&self, local: Vec3) -> Vec3 {
        self.rotation * local
    }
}

/// Sum of the running gear's loads on the chassis over one step: a force through the
/// center of mass and a torque around it, both world space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChassisLoad {
    pub force: Vec3,
    pub torque: Vec3,
}

impl ChassisLoad {
    /// Adds `force` applied at world `point`, `weight` being its share of the step.
    pub fn add_at(&mut self, force: Vec3, point: Vec3, center_of_mass: Vec3, weight: f32) {
        let force = force * weight;
        self.force += force;
        self.torque += (point - center_of_mass).cross(force);
    }
}
