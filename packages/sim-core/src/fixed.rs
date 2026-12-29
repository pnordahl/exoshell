//! Q16.16 signed fixed-point arithmetic primitives (zero floats).

use penance_contracts::{FIXED_FRAC_BITS, FIXED_ONE, Vec2Fixed};

/// Signed Q16.16 fixed-point scalar (`1.0 == 65_536`).
#[repr(transparent)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct FixedQ16(pub i32);

impl FixedQ16 {
    /// `0.0` in Q16.16.
    pub const ZERO: Self = Self(0);
    /// `1.0` in Q16.16.
    pub const ONE: Self = Self(FIXED_ONE);

    /// Construct from a raw Q16.16 integer value.
    #[inline]
    pub const fn from_raw(raw: i32) -> Self {
        Self(raw)
    }

    /// Construct from an integer world unit.
    #[inline]
    pub const fn from_int(v: i32) -> Self {
        Self(v.saturating_mul(FIXED_ONE))
    }

    /// Return the underlying raw `i32`.
    #[inline]
    pub const fn raw(self) -> i32 {
        self.0
    }

    /// Saturating addition.
    #[inline]
    pub const fn saturating_add(self, rhs: Self) -> Self {
        Self(self.0.saturating_add(rhs.0))
    }

    /// Saturating subtraction.
    #[inline]
    pub const fn saturating_sub(self, rhs: Self) -> Self {
        Self(self.0.saturating_sub(rhs.0))
    }

    /// Deterministic Q16.16 multiplication using widened `i64` arithmetic.
    #[inline]
    pub const fn saturating_mul(self, rhs: Self) -> Self {
        let wide = (self.0 as i64) * (rhs.0 as i64);
        let shifted = wide >> FIXED_FRAC_BITS;
        if shifted > i32::MAX as i64 {
            Self(i32::MAX)
        } else if shifted < i32::MIN as i64 {
            Self(i32::MIN)
        } else {
            Self(shifted as i32)
        }
    }

    /// Deterministic Q16.16 division using widened `i64` arithmetic.
    /// Returns `ZERO` on division by zero to keep simulation panic-free.
    #[inline]
    pub const fn checked_div(self, rhs: Self) -> Option<Self> {
        if rhs.0 == 0 {
            return None;
        }
        let num = (self.0 as i64) << FIXED_FRAC_BITS;
        let q = num / (rhs.0 as i64);
        if q > i32::MAX as i64 {
            Some(Self(i32::MAX))
        } else if q < i32::MIN as i64 {
            Some(Self(i32::MIN))
        } else {
            Some(Self(q as i32))
        }
    }

    /// Clamp value into `[min, max]`.
    #[inline]
    pub const fn clamp(self, min: Self, max: Self) -> Self {
        if self.0 < min.0 {
            min
        } else if self.0 > max.0 {
            max
        } else {
            self
        }
    }
}

/// Saturating fixed-point vector addition.
#[inline]
pub const fn vec2_add(a: Vec2Fixed, b: Vec2Fixed) -> Vec2Fixed {
    Vec2Fixed {
        x: a.x.saturating_add(b.x),
        y: a.y.saturating_add(b.y),
    }
}

/// Clamp `v.x` into `[min_x, max_x]` and `v.y` into `[min_y, max_y]`.
#[inline]
pub const fn vec2_clamp(v: Vec2Fixed, min_x: i32, max_x: i32, min_y: i32, max_y: i32) -> Vec2Fixed {
    Vec2Fixed {
        x: FixedQ16(v.x).clamp(FixedQ16(min_x), FixedQ16(max_x)).raw(),
        y: FixedQ16(v.y).clamp(FixedQ16(min_y), FixedQ16(max_y)).raw(),
    }
}
