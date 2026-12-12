//! Tire: vertical spring, and horizontal force from a deflecting contact patch.
//!
//! Horizontal model: the contact patch is a point tied to the rim by a spring (the carcass)
//! of stiffness `slip_stiffness / relaxation_length` per direction. It deflects with the
//! patch's slip velocity and relaxes as the tire rolls (one relaxation length). In steady
//! rolling this gives force = stiffness × slip (linear region); at rest it holds the
//! vehicle like a spring, without the 0/0 of slip ratios at standstill. The force follows
//! the brush model curve of the deflection force up to the friction limit, where the patch
//! slides.
//!
//! Contact frame: x along the wheel's heading (forward), y lateral.

use glam::Vec2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TireParams {
    /// Unloaded radius, m.
    pub radius: f32,
    pub width: f32,
    /// Vertical stiffness, N/m (depends on the pressure, fixed for now).
    pub vertical_rate: f32,
    /// Vertical damping, N·s/m.
    pub vertical_damping: f32,
    /// Longitudinal force per unit of slip ratio, N.
    pub slip_stiffness: f32,
    /// Lateral force per radian of slip angle, N/rad.
    pub cornering_stiffness: f32,
    /// Rolling distance for the longitudinal force to build up, m.
    pub longitudinal_relaxation: f32,
    /// Rolling distance for the lateral force to build up, m.
    pub lateral_relaxation: f32,
    /// Damping of the patch deflection, N·s/m. Settles the carcass spring at rest.
    pub carcass_damping: f32,
    /// Peak friction coefficient on the reference ground, at the reference load.
    pub friction: f32,
    /// Load at which the tire grips with `friction`, N.
    pub reference_load: f32,
    /// Grip lost per unit of load above the reference: the friction coefficient is
    /// `friction × (1 − load_sensitivity × (load / reference_load − 1))`, within bounds.
    /// A heavier loaded tire grips more in total, but less per newton: the axle carrying
    /// the most load transfer loses grip first.
    pub load_sensitivity: f32,
    /// Rolling resistance coefficient: resisting torque = coefficient × load × radius.
    pub rolling_resistance: f32,
}

/// Bounds of the load sensitivity's factor on the friction coefficient.
const LOAD_FACTOR_RANGE: (f32, f32) = (0.5, 1.5);

impl TireParams {
    /// Friction coefficient under `load` (N).
    pub fn friction_at(&self, load: f32) -> f32 {
        let excess = load / self.reference_load - 1.0;
        let (low, high) = LOAD_FACTOR_RANGE;
        self.friction * (1.0 - self.load_sensitivity * excess).clamp(low, high)
    }

    /// Carcass stiffness of the patch, N/m: (longitudinal, lateral).
    pub fn patch_stiffness(&self) -> Vec2 {
        Vec2::new(
            self.slip_stiffness / self.longitudinal_relaxation,
            self.cornering_stiffness / self.lateral_relaxation,
        )
    }

    /// Vertical force for a penetration (m) and its rate (m/s), N. Never pulls.
    pub fn vertical_force(&self, penetration: f32, rate: f32) -> f32 {
        if penetration <= 0.0 {
            return 0.0;
        }
        (self.vertical_rate * penetration + self.vertical_damping * rate).max(0.0)
    }
}

/// Per-tire state: the patch deflection.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TireState {
    /// Deflection of the contact patch relative to the rim, m, contact frame.
    pub deflection: Vec2,
    /// The patch slid during the last step: the force sits at the friction limit.
    pub sliding: bool,
}

impl TireState {
    /// Advances the patch by `dt` and returns the horizontal force of the ground on the
    /// tire, contact frame, N.
    ///
    /// `slip_velocity`: velocity of the patch relative to the ground (x: forward speed minus
    /// rim speed, y: lateral speed). `rolling_speed`: forward speed, m/s. `load`: vertical
    /// force, N.
    pub fn step(
        &mut self,
        params: &TireParams,
        slip_velocity: Vec2,
        rolling_speed: f32,
        load: f32,
        dt: f32,
    ) -> Vec2 {
        let limit = params.friction_at(load) * load;
        self.sliding = false;
        if limit <= 0.0 {
            self.deflection = Vec2::ZERO;
            return Vec2::ZERO;
        }
        let previous = self.deflection;
        // Relaxation, implicit: stable at any speed.
        let leak = Vec2::new(
            rolling_speed.abs() / params.longitudinal_relaxation,
            rolling_speed.abs() / params.lateral_relaxation,
        );
        self.deflection = (previous + slip_velocity * dt) / (Vec2::ONE + leak * dt);

        let stiffness = params.patch_stiffness();
        let elastic = stiffness * self.deflection;
        let magnitude = elastic.length();
        if magnitude <= f32::EPSILON {
            return Vec2::ZERO;
        }
        let direction = elastic / magnitude;
        // Brush curve: slope `stiffness` at the origin, full friction at 3 × limit of
        // linear force.
        let x = magnitude / (3.0 * limit);
        if x >= 1.0 {
            // Sliding: the patch slips, its deflection stays at the limit.
            self.deflection /= x;
            self.sliding = true;
            return -direction * limit;
        }
        let shaped = limit * x * (3.0 - 3.0 * x + x * x);
        let damping = params.carcass_damping * (self.deflection - previous) / dt;
        let force = -direction * shaped - damping;
        force.clamp_length_max(limit)
    }

    /// How fast the longitudinal force of the next [`Self::step`] drops as the slip
    /// velocity rises, N per m/s (linear region; 0 while sliding). Lets the wheel spin be
    /// integrated implicitly against its tire: a stiff, well damped carcass on a light
    /// wheel stays stable at any substep.
    pub fn longitudinal_slip_rate(&self, params: &TireParams, rolling_speed: f32, dt: f32) -> f32 {
        if self.sliding {
            return 0.0;
        }
        let leak = rolling_speed.abs() / params.longitudinal_relaxation;
        (params.patch_stiffness().x * dt + params.carcass_damping) / (1.0 + leak * dt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIRE: TireParams = TireParams {
        radius: 0.39,
        width: 0.27,
        vertical_rate: 240_000.0,
        vertical_damping: 400.0,
        slip_stiffness: 75_000.0,
        cornering_stiffness: 60_000.0,
        longitudinal_relaxation: 0.15,
        lateral_relaxation: 0.4,
        carcass_damping: 1_000.0,
        friction: 1.0,
        reference_load: 5_000.0,
        load_sensitivity: 0.12,
        rolling_resistance: 0.015,
    };
    const DT: f32 = 1.0 / 512.0;

    #[test]
    fn steady_rolling_gives_linear_force_for_small_slip() {
        let mut tire = TireState::default();
        let speed = 20.0;
        // Slip angle of 1°: lateral velocity = speed × tan(1°).
        let lateral = speed * 1.0_f32.to_radians().tan();
        let mut force = Vec2::ZERO;
        for _ in 0..2_000 {
            force = tire.step(&TIRE, Vec2::new(0.0, lateral), speed, 5_000.0, DT);
        }
        let linear = TIRE.cornering_stiffness * 1.0_f32.to_radians();
        // Brush curve slightly below linear, never above.
        assert!(
            -force.y <= linear * 1.001 && -force.y > linear * 0.8,
            "{force}"
        );
    }

    #[test]
    fn force_is_bounded_by_friction() {
        let mut tire = TireState::default();
        for _ in 0..2_000 {
            let force = tire.step(&TIRE, Vec2::new(-5.0, 3.0), 10.0, 5_000.0, DT);
            assert!(force.length() <= 5_000.0 * 1.0001);
        }
    }

    #[test]
    fn holds_at_rest_like_a_spring() {
        let mut tire = TireState::default();
        // The patch creeps 1 mm: the carcass pushes back, no slip ratio involved.
        let force = tire.step(&TIRE, Vec2::new(0.001 / DT, 0.0), 0.0, 5_000.0, DT);
        assert!(force.x < 0.0);
        let still = tire.step(&TIRE, Vec2::ZERO, 0.0, 5_000.0, DT);
        assert!(still.x < 0.0, "deflection kept at rest: {still}");
    }

    #[test]
    fn grip_per_newton_drops_with_load() {
        assert_eq!(TIRE.friction_at(5_000.0), 1.0);
        assert!(TIRE.friction_at(10_000.0) < 0.9);
        assert!(TIRE.friction_at(2_500.0) > 1.05);
        // Total grip still grows with load.
        assert!(TIRE.friction_at(10_000.0) * 10_000.0 > 5_000.0);
    }

    #[test]
    fn unloaded_tire_has_no_force() {
        let mut tire = TireState::default();
        assert_eq!(
            tire.step(&TIRE, Vec2::new(3.0, 1.0), 5.0, 0.0, DT),
            Vec2::ZERO
        );
        assert_eq!(tire.deflection, Vec2::ZERO);
    }
}
