//! `hydra.core.lib.math`

use crate::{BigInt, List, Value, F32, F64};

/// The class constraint `numeric`. Fixed-width integers wrap.
pub trait Numeric: Value {
    fn negated(self) -> Self;
    fn plus(self, other: Self) -> Self;
    fn minus(self, other: Self) -> Self;
    fn times(self, other: Self) -> Self;
}

/// The class constraint `integral`.
pub trait Integral: Numeric {
    /// The quotient rounded toward negative infinity, and the remainder, which
    /// has the sign of the divisor. None if the divisor is zero.
    fn div_mod(self, other: Self) -> Option<(Self, Self)>;
}

macro_rules! integers {
    ($($t:ty)*) => {$(
        impl Numeric for $t {
            fn negated(self) -> Self { self.wrapping_neg() }
            fn plus(self, other: Self) -> Self {
                self.wrapping_add(other)
            }
            fn minus(self, other: Self) -> Self {
                self.wrapping_sub(other)
            }
            fn times(self, other: Self) -> Self {
                self.wrapping_mul(other)
            }
        }

        #[allow(unused_comparisons)] // for the unsigned types
        impl Integral for $t {
            fn div_mod(self, other: Self) -> Option<(Self, Self)> {
                if other == 0 {
                    return None;
                }
                let (q, r) = (self.wrapping_div(other), self.wrapping_rem(other));
                let floors = r == 0 || (r < 0) == (other < 0);
                Some(if floors { (q, r) } else { (q - 1, r + other) })
            }
        }
    )*};
}
integers!(i8 i16 i32 i64 u8 u16 u32 u64);

macro_rules! floats {
    ($($t:ident)*) => {$(
        impl Numeric for $t {
            fn negated(self) -> Self { Self(-self.0) }
            fn plus(self, other: Self) -> Self {
                $t(self.0 + other.0)
            }
            fn minus(self, other: Self) -> Self {
                $t(self.0 - other.0)
            }
            fn times(self, other: Self) -> Self {
                $t(self.0 * other.0)
            }
        }
    )*};
}
floats!(F32 F64);

impl Numeric for BigInt {
    fn negated(self) -> Self {
        BigInt::from(0).minus(self)
    }
    fn plus(self, other: Self) -> Self {
        BigInt::plus(&self, &other)
    }
    fn minus(self, other: Self) -> Self {
        BigInt::minus(&self, &other)
    }
    fn times(self, other: Self) -> Self {
        BigInt::times(&self, &other)
    }
}

impl Integral for BigInt {
    fn div_mod(self, other: Self) -> Option<(Self, Self)> {
        BigInt::div_mod(&self, &other)
    }
}

pub fn add<X: Numeric>(a: X, b: X) -> X {
    a.plus(b)
}

pub fn div<X: Integral>(a: X, b: X) -> Option<X> {
    a.div_mod(b).map(|(q, _)| q)
}

pub fn r#mod<X: Integral>(a: X, b: X) -> Option<X> {
    a.div_mod(b).map(|(_, r)| r)
}

pub fn mul<X: Numeric>(a: X, b: X) -> X {
    a.times(b)
}

/// From `a` up to, not including, `b`.
pub fn range(a: i32, b: i32) -> List<i32> {
    (a..b).collect()
}

pub fn sub<X: Numeric>(a: X, b: X) -> X {
    a.minus(b)
}

pub fn negate<X: Numeric>(x: X) -> X {
    x.negated()
}
