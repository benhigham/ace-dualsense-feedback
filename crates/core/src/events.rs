use crate::pages::{REVERSE, Values};

/// How far ACE's brake has to be pressed, from 0 to 1, for the car to count as braking.
const BRAKING: f32 = 0.02;
/// As for `BRAKING`, for the car to count as being on the throttle.
const ON_THROTTLE: f32 = 0.02;

/// The slip at which a wheel starts to lock, and the slip at which it's felt in full.
const WHEEL_LOCK_SLIP: [f32; 2] = [0.3, 0.8];
/// The speeds, in km/h, over which wheel lock fades in, because slip means little at low speed.
const WHEEL_LOCK_SPEED: [f32; 2] = [10.0, 20.0];

/// The slip at which wheelspin starts, and the slip at which it's felt in full.
const WHEELSPIN_SLIP: [f32; 2] = [0.2, 0.6];
/// How much faster than the car a spinning wheel has to turn, in m/s. Slip is a share of the car's
/// speed, so at low speed it's high even when the wheels grip.
const WHEELSPIN_FASTER_BY: f32 = 1.0;

/// How far below the redline the limiter starts to be felt, and where it's felt in full, in rpm.
const LIMITER_BELOW: [f32; 2] = [180.0, 35.0];
/// How close to the redline the rpm gets when the engine cuts. ACE's own limiter flag comes on 300
/// rpm early.
const CUT_BELOW: f32 = 30.0;

/// What is happening to the car. The numbers are how strongly, from 0 to 1.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Events {
    pub abs: f32,
    pub wheel_lock: f32,
    pub tc: f32,
    pub wheelspin: f32,
    /// How close the engine is to the redline while on the throttle. It takes an engine cut as well
    /// for the limiter to be felt, which `Limiter` sees to.
    pub near_redline: f32,
    /// Whether the engine is cutting right now while on the throttle. A downshift that over-revs
    /// off the throttle doesn't count.
    pub engine_cut: bool,
}

impl Events {
    /// The events in one physics frame. Any wheel counts, because ACE doesn't say which are driven.
    pub(crate) fn of(values: &Values) -> Self {
        let braking = one_if(values.brake > BRAKING);
        let on_throttle = one_if(values.gas > ON_THROTTLE);
        // Slip has the opposite sign in reverse: a locked wheel reads 1 instead of -1.
        let forwards = if values.gear == REVERSE { -1.0 } else { 1.0 };
        // The checks don't cover slip, so a wheel whose slip isn't a real number is left out.
        let slips = values.slip_ratio.map(|slip| match slip.is_finite() {
            true => slip * forwards,
            false => 0.0,
        });
        let lowest_slip = slips.into_iter().fold(0.0, f32::min);
        let highest_slip = slips.into_iter().fold(0.0, f32::max);
        let speed_kmh = values.speed_kmh.abs();
        // ACE doesn't give the tyre's radius, so the wheel's own speed can't be worked out.
        let wheel_faster_by = highest_slip * speed_kmh / 3.6;
        let below_redline = (values.max_rpm > 0 && !values.electric)
            .then_some(values.max_rpm as f32 - values.rpm as f32);
        Self {
            abs: one_if(values.abs > 0.0) * braking,
            wheel_lock: ramp(-lowest_slip, WHEEL_LOCK_SLIP)
                * smooth(ramp(speed_kmh, WHEEL_LOCK_SPEED))
                * braking,
            tc: one_if(values.tc > 0.0) * on_throttle,
            wheelspin: ramp(highest_slip, WHEELSPIN_SLIP)
                * one_if(wheel_faster_by >= WHEELSPIN_FASTER_BY)
                * on_throttle,
            near_redline: below_redline.map_or(0.0, |below| ramp(below, LIMITER_BELOW))
                * on_throttle,
            engine_cut: on_throttle > 0.0 && below_redline.is_some_and(|below| below <= CUT_BELOW),
        }
    }
}

/// 1 if the condition is met, otherwise 0.
fn one_if(condition: bool) -> f32 {
    f32::from(u8::from(condition))
}

/// How far a value is from the first number to the second, from 0 to 1.
fn ramp(value: f32, [from, full]: [f32; 2]) -> f32 {
    ((value - from) / (full - from)).clamp(0.0, 1.0)
}

/// Rounds off both ends of a ramp.
fn smooth(ramp: f32) -> f32 {
    ramp * ramp * (3.0 - 2.0 * ramp)
}
