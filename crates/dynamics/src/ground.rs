//! Ground under a contact, as answered by the ground query of the engine side.

use glam::Vec3;

/// Ground under one contact for the duration of a physics step: a plane through the hit
/// point. Material and support velocity will join it with terramechanics and moving
/// supports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundPlane {
    pub point: Vec3,
    /// Unit normal, pointing out of the ground.
    pub normal: Vec3,
}

impl GroundPlane {
    /// Signed distance from the plane to `point`, positive above the ground.
    pub fn height_of(&self, point: Vec3) -> f32 {
        (point - self.point).dot(self.normal)
    }
}
