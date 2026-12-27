//! `hydra.core.lib.ordering`

use crate::{Comparison, Value};

pub fn compare<X: Value>(a: X, b: X) -> Comparison {
    a.cmp(&b).into()
}

pub fn gt<X: Value>(a: X, b: X) -> bool {
    a > b
}

pub fn gte<X: Value>(a: X, b: X) -> bool {
    a >= b
}

pub fn lt<X: Value>(a: X, b: X) -> bool {
    a < b
}

pub fn lte<X: Value>(a: X, b: X) -> bool {
    a <= b
}

pub fn max<X: Value>(a: X, b: X) -> X {
    a.max(b)
}

pub fn min<X: Value>(a: X, b: X) -> X {
    a.min(b)
}
