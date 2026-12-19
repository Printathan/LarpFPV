//! Live frame identification for model selection and guard probes.
//! A missing drawable must not affect the flight geometry or camera.
use crate::bridge::Props;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Airframe {
    #[default]
    Stock,
    Five,
    Air65,
    Meteor75,
    Chupito,
    MojitoGT,
}

impl Airframe {
    pub fn wing(self) -> bool {
        matches!(self, Self::Chupito | Self::MojitoGT)
    }

    /// Check live geometry first. An old preset on disk can briefly lag a change
    /// in the flight menu, and another ducted aircraft can use the same prop.
    pub fn candidate(p: &Props) -> Self {
        // Both wings have one pusher. Bit 30 disambiguates their live and
        // recorded samples, including older recordings where it was clear.
        if p.wing() {
            return if p.mojito() { Self::MojitoGT } else { Self::Chupito };
        }
        if p.five_inch() {
            return Self::Five;
        }
        if !p.ducted || p.blades != 3 {
            return Self::Stock;
        }
        let kind = if (p.radius - 0.015494).abs() <= 0.0002 {
            Self::Air65
        } else if (p.radius - 0.022479).abs() <= 0.0002 {
            Self::Meteor75
        } else {
            return Self::Stock;
        };
        let (spacing, _) = kind.hub();
        let mut seen = 0u8;
        for i in 0..4 {
            let [x, y, z] = p.motor_offset(i);
            if !x.is_finite() || !y.is_finite() || !z.is_finite()
                || (x.abs() - spacing).abs() > 0.0002 || (y.abs() - spacing).abs() > 0.0002
            {
                return Self::Stock;
            }
            seen |= 1 << ((x > 0.0) as u8 + 2 * (y < 0.0) as u8);
        }
        if seen == 15 { kind } else { Self::Stock }
    }

    /// Both pilot tracking and glass inspection use the same native frames.
    /// A whoop must match the confirmed preset and the live motor geometry.
    pub fn supports_los(self, p: &Props) -> bool {
        p.five_inch() || (self.wing() && Self::candidate(p) == self)
            || (matches!(self, Self::Air65 | Self::Meteor75) && Self::candidate(p) == self)
    }

    pub fn preset_key(self) -> Option<&'static str> {
        match self {
            Self::Air65 => Some("betafpv-air65-ii"),
            Self::Meteor75 => Some("betafpv-meteor75-pro"),
            _ => None,
        }
    }

    /// Half the lateral motor span and shaft height from the mesh origin, metres.
    pub fn hub(self) -> (f32, f32) {
        match self {
            Self::Five => (0.079549514, 0.0303),
            Self::Air65 => (0.023, 0.026),
            Self::Meteor75 => (0.0286, 0.032),
            Self::Stock | Self::Chupito | Self::MojitoGT => (0.0, 0.0),
        }
    }

    /// Frame the guards from each preset's canopy centre. The stock camera's
    /// 20 mm minimum forward offset can crop the Air65 rims at 30 degrees.
    /// Only the movie's copy moves. The simulator, game camera, probes and
    /// glass clearance must keep using the unmodified flight sample.
    /// Returns outer and inner radii, crown height and skirt depth, in metres.
    pub fn fpv_guards(self, p: &mut Props) -> Option<[f32; 4]> {
        // collision.canopy.offset (Z forward, Y up) and tools/whoops/whoops.py::pod.
        let (forward, up, section) = match self {
            Self::Air65 => (0.014, 0.016, [0.017, 0.01610, 0.0032, 0.0055]),
            Self::Meteor75 => (0.017, 0.020, [0.0245, 0.02332, 0.0041, 0.0073]),
            _ => return None,
        };
        if Self::candidate(p) != self { return None; }
        // Use the live tilt and keep libfpv's relative hub positions and RPM.
        for k in 0..3 {
            let centre = -forward * p.axes[k + 3] - up * p.axes[k + 6];
            let shift = centre - p.center[k];
            p.center[k] = centre;
            for i in 0..4 { p.hubs[4 * i + k] += shift; }
        }
        Some(section)
    }

    /// Initial display height until the existing resting-height calibration completes.
    pub fn drop_m(self) -> f32 {
        match self {
            Self::Stock => 0.085,
            Self::Five => 0.047,
            Self::Air65 => 0.038,
            Self::Meteor75 => 0.043,
            // The wing mesh is authored about the centre of gravity.
            Self::Chupito | Self::MojitoGT => 0.0,
        }
    }
}
