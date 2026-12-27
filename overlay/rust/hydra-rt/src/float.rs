use std::cmp::Ordering;
use std::fmt;

// Floats with a total order, so that they can be map keys and set members. Two
// consequences differ from `f64`: a NaN equals any other and is greater than
// every number, and `-0.0` is less than, not equal to, `0.0`.
macro_rules! total_float {
    ($name:ident, $inner:ty) => {
        #[derive(Clone, Copy, Default)]
        pub struct $name(pub $inner);

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Debug::fmt(&self.0, f)
            }
        }

        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                self.cmp(other) == Ordering::Equal
            }
        }

        impl Eq for $name {}

        impl PartialOrd for $name {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        impl Ord for $name {
            fn cmp(&self, other: &Self) -> Ordering {
                match (self.0.is_nan(), other.0.is_nan()) {
                    (false, false) => self.0.total_cmp(&other.0),
                    (a, b) => a.cmp(&b),
                }
            }
        }

        impl From<$inner> for $name {
            fn from(x: $inner) -> Self {
                $name(x)
            }
        }
    };
}

total_float!(F32, f32);
total_float!(F64, f64);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_is_total() {
        assert_eq!(F64(f64::NAN), F64(f64::NAN));
        assert_eq!(F64(f64::NAN), F64(-f64::NAN));
        assert!(F64(-0.0) < F64(0.0));
        assert!(F64(f64::INFINITY) < F64(f64::NAN));
        assert!(F32(1.0) < F32(2.0));
    }
}
